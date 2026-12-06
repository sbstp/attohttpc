use crate::tls::{Certificate, TlsHandshaker, TlsProvider, TlsStream};
use crate::{ErrorKind, Result};

/// TLS provider used when no TLS support is compiled in.
///
/// Every handshake fails with [`ErrorKind::TlsDisabled`].
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTlsProvider;

impl TlsProvider for NoTlsProvider {
    fn handshaker(&self) -> Box<dyn TlsHandshaker> {
        Box::new(NoTlsHandshaker)
    }

    fn parse_certificate_pem(&self, _pem: &[u8]) -> Result<Certificate> {
        Err(ErrorKind::TlsDisabled.into())
    }

    fn parse_certificates_pem(&self, _pem: &[u8]) -> Result<Vec<Certificate>> {
        Err(ErrorKind::TlsDisabled.into())
    }

    fn parse_certificate_der(&self, _der: &[u8]) -> Result<Certificate> {
        Err(ErrorKind::TlsDisabled.into())
    }
}

/// Handshaker used when no TLS support is compiled in.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoTlsHandshaker;

impl TlsHandshaker for NoTlsHandshaker {
    fn danger_accept_invalid_certs(&mut self, _accept_invalid_certs: bool) {}

    fn danger_accept_invalid_hostnames(&mut self, _accept_invalid_hostnames: bool) {}

    fn add_root_certificate(&mut self, _certificate: &Certificate) -> Result<()> {
        Ok(())
    }

    fn handshake(&self, _domain: &str, _stream: Box<dyn TlsStream>) -> Result<Box<dyn TlsStream>> {
        Err(ErrorKind::TlsDisabled.into())
    }
}
