use std::convert::TryFrom;
use std::fmt;
use std::io;
use std::io::prelude::*;
use std::sync::Arc;

use rustls::{
    client::{
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        WebPkiServerVerifier,
    },
    pki_types::{pem::PemObject, CertificateDer, ServerName, UnixTime},
    ClientConfig, ClientConnection, DigitallySignedStruct, RootCertStore, SignatureScheme, StreamOwned,
};
#[cfg(feature = "tls-rustls-native-roots")]
use rustls_native_certs::load_native_certs;
#[cfg(feature = "__rustls-webpki-roots")]
use webpki_roots::TLS_SERVER_ROOTS;

use crate::tls::{Certificate, TlsHandshaker, TlsProvider, TlsStream};
use crate::{Error, ErrorKind, Result};

/// Parses the first PEM-encoded certificate using `rustls-pki-types`.
fn parse_certificate_pem(pem: &[u8]) -> Result<Certificate> {
    let cert = CertificateDer::from_pem_slice(pem).map_err(|e| ErrorKind::InvalidCertificate(e.to_string()))?;
    Certificate::from_der(cert.as_ref().to_vec())
}

/// Parses every PEM-encoded certificate using `rustls-pki-types`.
fn parse_certificates_pem(pem: &[u8]) -> Result<Vec<Certificate>> {
    CertificateDer::pem_slice_iter(pem)
        .map(|cert| {
            let cert = cert.map_err(|e| ErrorKind::InvalidCertificate(e.to_string()))?;
            Certificate::from_der(cert.as_ref().to_vec())
        })
        .collect()
}

/// Parses a DER-encoded certificate.
///
/// `rustls-pki-types` does not parse certificates, so the certificate is
/// validated by parsing it as a trust anchor, the same check that runs when
/// it is added to the root store.
fn parse_certificate_der(der: &[u8]) -> Result<Certificate> {
    let mut store = RootCertStore::empty();
    store.add(CertificateDer::from(der.to_vec()))?;
    Certificate::from_der(der.to_vec())
}

/// TLS provider backed by `rustls` using the `aws-lc-rs` cryptography provider.
#[cfg(feature = "__rustls")]
#[derive(Debug, Clone, Copy, Default)]
pub struct RustlsAwsLcRsProvider;

#[cfg(feature = "__rustls")]
impl TlsProvider for RustlsAwsLcRsProvider {
    fn handshaker(&self) -> Box<dyn TlsHandshaker> {
        Box::new(RustlsHandshaker::new(Arc::new(
            rustls::crypto::aws_lc_rs::default_provider(),
        )))
    }

    fn parse_certificate_pem(&self, pem: &[u8]) -> Result<Certificate> {
        parse_certificate_pem(pem)
    }

    fn parse_certificates_pem(&self, pem: &[u8]) -> Result<Vec<Certificate>> {
        parse_certificates_pem(pem)
    }

    fn parse_certificate_der(&self, der: &[u8]) -> Result<Certificate> {
        parse_certificate_der(der)
    }
}

/// TLS provider backed by `rustls` using the `ring` cryptography provider.
#[cfg(feature = "__rustls-ring")]
#[derive(Debug, Clone, Copy, Default)]
pub struct RustlsRingProvider;

#[cfg(feature = "__rustls-ring")]
impl TlsProvider for RustlsRingProvider {
    fn handshaker(&self) -> Box<dyn TlsHandshaker> {
        Box::new(RustlsHandshaker::new(
            Arc::new(rustls::crypto::ring::default_provider()),
        ))
    }

    fn parse_certificate_pem(&self, pem: &[u8]) -> Result<Certificate> {
        parse_certificate_pem(pem)
    }

    fn parse_certificates_pem(&self, pem: &[u8]) -> Result<Vec<Certificate>> {
        parse_certificates_pem(pem)
    }

    fn parse_certificate_der(&self, der: &[u8]) -> Result<Certificate> {
        parse_certificate_der(der)
    }
}

/// TLS provider backed by `rustls` using the `graviola` cryptography provider.
#[cfg(feature = "__rustls-graviola")]
#[derive(Debug, Clone, Copy, Default)]
pub struct RustlsGraviolaProvider;

#[cfg(feature = "__rustls-graviola")]
impl TlsProvider for RustlsGraviolaProvider {
    fn handshaker(&self) -> Box<dyn TlsHandshaker> {
        Box::new(RustlsHandshaker::new(Arc::new(rustls_graviola::default_provider())))
    }

    fn parse_certificate_pem(&self, pem: &[u8]) -> Result<Certificate> {
        parse_certificate_pem(pem)
    }

    fn parse_certificates_pem(&self, pem: &[u8]) -> Result<Vec<Certificate>> {
        parse_certificates_pem(pem)
    }

    fn parse_certificate_der(&self, der: &[u8]) -> Result<Certificate> {
        parse_certificate_der(der)
    }
}

pub struct RustlsHandshaker {
    provider: Arc<rustls::crypto::CryptoProvider>,
    accept_invalid_certs: bool,
    accept_invalid_hostnames: bool,
    additional_certs: Vec<CertificateDer<'static>>,
}

impl RustlsHandshaker {
    pub fn new(provider: Arc<rustls::crypto::CryptoProvider>) -> RustlsHandshaker {
        RustlsHandshaker {
            provider,
            accept_invalid_hostnames: false,
            accept_invalid_certs: false,
            additional_certs: Vec::new(),
        }
    }

    fn client_config(&self) -> Result<Arc<ClientConfig>> {
        let mut root_store = RootCertStore::empty();

        #[cfg(feature = "__rustls-webpki-roots")]
        root_store.extend(TLS_SERVER_ROOTS.iter().cloned());

        #[cfg(feature = "__rustls-native-roots")]
        for cert in load_native_certs().certs {
            // Inspired by https://github.com/seanmonstar/reqwest/blob/231b18f83572836c674404b33cb1ca8b35ca3e36/src/async_impl/client.rs#L363-L365
            // Native certificate stores often include certificates with invalid formats,
            // but we don't want those invalid entries to invalidate the entire process of
            // loading native root certificates
            if let Err(e) = root_store.add(cert) {
                warn!("Could not load native root certificate: {}", e);
            }
        }

        for cert in self.additional_certs.iter().cloned() {
            root_store.add(cert)?;
        }

        // The provider is passed explicitly so that the crypto provider used to verify
        // certificates matches the one selected at runtime, even when several providers
        // are compiled in.
        let config = ClientConfig::builder_with_provider(Arc::clone(&self.provider))
            .with_safe_default_protocol_versions()
            .map_err(Error::from)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(CustomCertVerifier {
                upstream: WebPkiServerVerifier::builder_with_provider(root_store.into(), Arc::clone(&self.provider))
                    .build()?,
                accept_invalid_certs: self.accept_invalid_certs,
                accept_invalid_hostnames: self.accept_invalid_hostnames,
            }))
            .with_no_client_auth();

        Ok(Arc::new(config))
    }
}

impl fmt::Debug for RustlsHandshaker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RustlsHandshaker").finish()
    }
}

impl TlsHandshaker for RustlsHandshaker {
    fn danger_accept_invalid_certs(&mut self, accept_invalid_certs: bool) {
        self.accept_invalid_certs = accept_invalid_certs;
    }

    fn danger_accept_invalid_hostnames(&mut self, accept_invalid_hostnames: bool) {
        self.accept_invalid_hostnames = accept_invalid_hostnames;
    }

    fn add_root_certificate(&mut self, certificate: &Certificate) -> Result<()> {
        self.additional_certs
            .push(CertificateDer::from(certificate.as_der().to_vec()));
        Ok(())
    }

    fn handshake(&self, domain: &str, mut stream: Box<dyn TlsStream>) -> Result<Box<dyn TlsStream>> {
        let domain = ServerName::try_from(domain)
            .map_err(|_| Error(Box::new(ErrorKind::InvalidDNSName(domain.to_owned()))))?
            .to_owned();
        let config = self.client_config()?;
        let mut session = ClientConnection::new(config, domain)?;

        while let Err(err) = session.complete_io(&mut stream) {
            if err.kind() != io::ErrorKind::WouldBlock || !session.is_handshaking() {
                return Err(err.into());
            }
        }

        Ok(Box::new(RustlsStream {
            inner: StreamOwned::new(session, stream),
        }))
    }
}

pub struct RustlsStream<S>
where
    S: Read + Write,
{
    inner: StreamOwned<ClientConnection, S>,
}

impl<S> RustlsStream<S>
where
    S: Read + Write,
{
    fn handle_close_notify(&mut self, res: io::Result<usize>) -> io::Result<usize> {
        match res {
            Err(err) if err.kind() == io::ErrorKind::ConnectionAborted => {
                self.inner.conn.send_close_notify();
                self.inner.conn.complete_io(&mut self.inner.sock)?;

                Ok(0)
            }
            Err(err) if err.kind() == io::ErrorKind::UnexpectedEof => {
                // In some cases the server does not terminate the connection cleanly
                // We just turn that error into EOF.
                Ok(0)
            }
            res => res,
        }
    }
}

impl<S> Read for RustlsStream<S>
where
    S: Read + Write,
{
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let res = self.inner.read(buf);
        self.handle_close_notify(res)
    }
}

impl<S> Write for RustlsStream<S>
where
    S: Read + Write,
{
    #[inline]
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.inner.write(buf)
    }

    #[inline]
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

impl<S> fmt::Debug for RustlsStream<S>
where
    S: Read + Write,
{
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "RustlsStream[rustls]")
    }
}

struct CustomCertVerifier {
    upstream: Arc<WebPkiServerVerifier>,
    accept_invalid_certs: bool,
    accept_invalid_hostnames: bool,
}

impl fmt::Debug for CustomCertVerifier {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("CustomCertVerifier").finish()
    }
}

impl ServerCertVerifier for CustomCertVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer,
        intermediates: &[CertificateDer],
        server_name: &ServerName,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        match self
            .upstream
            .verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
        {
            Err(rustls::Error::NoCertificatesPresented | rustls::Error::InvalidCertificate(_))
                if self.accept_invalid_certs =>
            {
                Ok(ServerCertVerified::assertion())
            }

            Err(
                rustls::Error::InvalidCertificate(rustls::CertificateError::NotValidForName)
                | rustls::Error::InvalidCertificate(rustls::CertificateError::NotValidForNameContext { .. }),
            ) if self.accept_invalid_hostnames => Ok(ServerCertVerified::assertion()),

            upstream => upstream,
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.upstream.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        self.upstream.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.upstream.supported_verify_schemes()
    }
}
