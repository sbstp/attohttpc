use std::fmt;
use std::io;
use std::io::prelude::*;

use native_tls::HandshakeError;

use crate::tls::{Certificate, TlsHandshaker, TlsProvider, TlsStream};
use crate::Result;

/// TLS provider backed by the `native-tls` crate.
#[derive(Debug, Clone, Copy, Default)]
pub struct NativeTlsProvider;

impl TlsProvider for NativeTlsProvider {
    fn handshaker(&self) -> Box<dyn TlsHandshaker> {
        Box::new(NativeTlsHandshaker::new())
    }

    fn parse_certificate_pem(&self, pem: &[u8]) -> Result<Certificate> {
        let cert = native_tls::Certificate::from_pem(pem)?;
        Certificate::from_der(cert.to_der()?)
    }

    fn parse_certificates_pem(&self, pem: &[u8]) -> Result<Vec<Certificate>> {
        let certs = native_tls::Certificate::stack_from_pem(pem)?;
        let mut parsed = Vec::with_capacity(certs.len());
        for cert in &certs {
            parsed.push(Certificate::from_der(cert.to_der()?)?);
        }
        Ok(parsed)
    }

    fn parse_certificate_der(&self, der: &[u8]) -> Result<Certificate> {
        // Validate by parsing with native-tls, then keep the original DER bytes.
        native_tls::Certificate::from_der(der)?;
        Certificate::from_der(der.to_vec())
    }
}

/// Handshaker backed by the `native-tls` crate.
pub struct NativeTlsHandshaker {
    inner: native_tls::TlsConnectorBuilder,
}

impl NativeTlsHandshaker {
    pub fn new() -> NativeTlsHandshaker {
        NativeTlsHandshaker {
            inner: native_tls::TlsConnector::builder(),
        }
    }
}

impl Default for NativeTlsHandshaker {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for NativeTlsHandshaker {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeTlsHandshaker").finish()
    }
}

impl TlsHandshaker for NativeTlsHandshaker {
    fn danger_accept_invalid_certs(&mut self, accept_invalid_certs: bool) {
        self.inner.danger_accept_invalid_certs(accept_invalid_certs);
    }

    fn danger_accept_invalid_hostnames(&mut self, accept_invalid_hostnames: bool) {
        self.inner.danger_accept_invalid_hostnames(accept_invalid_hostnames);
    }

    fn add_root_certificate(&mut self, certificate: &Certificate) -> Result<()> {
        let cert = native_tls::Certificate::from_der(certificate.as_der())?;
        self.inner.add_root_certificate(cert);
        Ok(())
    }

    fn handshake(&self, domain: &str, stream: Box<dyn TlsStream>) -> Result<Box<dyn TlsStream>> {
        let connector = self.inner.build()?;
        let stream = match connector.connect(domain, stream) {
            Ok(stream) => stream,
            Err(HandshakeError::Failure(err)) => return Err(err.into()),
            Err(HandshakeError::WouldBlock(mut stream)) => loop {
                match stream.handshake() {
                    Ok(stream) => break stream,
                    Err(HandshakeError::Failure(err)) => return Err(err.into()),
                    Err(HandshakeError::WouldBlock(mid_stream)) => stream = mid_stream,
                }
            },
        };
        Ok(Box::new(NativeTlsStream { inner: stream }))
    }
}

pub struct NativeTlsStream<S>
where
    S: Read + Write,
{
    inner: native_tls::TlsStream<S>,
}

impl<S> Read for NativeTlsStream<S>
where
    S: Read + Write,
{
    #[inline]
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf)
    }
}

impl<S> Write for NativeTlsStream<S>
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

impl<S> fmt::Debug for NativeTlsStream<S>
where
    S: Read + Write,
{
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "NativeTlsStream[native_tls]")
    }
}
