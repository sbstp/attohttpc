#[cfg(feature = "tls-native")]
mod native_tls_impl;

#[cfg(any(feature = "__rustls", feature = "__rustls-ring", feature = "__rustls-graviola"))]
mod rustls_impl;

#[cfg(not(any(
    feature = "tls-native",
    feature = "__rustls",
    feature = "__rustls-ring",
    feature = "__rustls-graviola"
)))]
mod no_tls_impl;

use std::fmt;
use std::io;
use std::sync::Arc;

use crate::{ErrorKind, Result};

#[cfg(feature = "tls-native")]
pub use native_tls_impl::NativeTlsProvider;

#[cfg(feature = "__rustls")]
pub use rustls_impl::RustlsAwsLcRsProvider;

#[cfg(feature = "__rustls-graviola")]
pub use rustls_impl::RustlsGraviolaProvider;

#[cfg(feature = "__rustls-ring")]
pub use rustls_impl::RustlsRingProvider;

#[cfg(not(any(
    feature = "tls-native",
    feature = "__rustls",
    feature = "__rustls-ring",
    feature = "__rustls-graviola"
)))]
pub use no_tls_impl::NoTlsProvider;

/// A certificate in DER-encoded X.509 format.
///
/// This type is shared by every TLS provider: the same certificate can be used
/// no matter which provider is selected at runtime.
#[derive(Clone, PartialEq, Eq)]
pub struct Certificate(Vec<u8>);

impl Certificate {
    /// Creates a certificate from DER-encoded X.509 data.
    ///
    /// This is a plain constructor: the data is not parsed or validated. Use
    /// [`TlsProvider::parse_certificate_der`] to parse and validate DER-encoded
    /// certificates with the TLS implementation selected at runtime, or
    /// [`TlsProvider::parse_certificate_pem`] for PEM-encoded certificates.
    pub fn from_der(der: impl Into<Vec<u8>>) -> Result<Certificate> {
        let der = der.into();

        if der.is_empty() {
            return Err(ErrorKind::InvalidCertificate("empty DER data".to_string()).into());
        }

        Ok(Certificate(der))
    }

    /// Returns the DER-encoded X.509 data of this certificate.
    pub fn as_der(&self) -> &[u8] {
        &self.0
    }
}

impl fmt::Debug for Certificate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Certificate").field("len", &self.0.len()).finish()
    }
}

/// Provides TLS handshakers for requests.
///
/// The provider is selectable at runtime through
/// [`Session::tls_provider`](crate::Session::tls_provider) and
/// [`RequestBuilder::tls_provider`](crate::RequestBuilder::tls_provider).
///
/// Implement this trait to plug a custom TLS implementation into the client.
/// The built-in implementations are:
/// * [`NativeTlsProvider`], backed by the `native-tls` crate.
/// * [`RustlsAwsLcRsProvider`], backed by `rustls` with the `aws-lc-rs` cryptography provider.
/// * [`RustlsRingProvider`], backed by `rustls` with the `ring` cryptography provider.
/// * [`RustlsGraviolaProvider`], backed by `rustls` with the `graviola` cryptography provider.
pub trait TlsProvider: fmt::Debug + Send + Sync + 'static {
    /// Creates a new handshaker.
    ///
    /// This is called once per connection, right before the settings
    /// (danger flags, root certificates) are applied to the handshaker.
    fn handshaker(&self) -> Box<dyn TlsHandshaker>;

    /// Parses the first PEM-encoded X.509 certificate found in the input.
    ///
    /// Parsing is delegated to the underlying TLS implementation, and the
    /// result is converted to the provider-agnostic [`Certificate`] type, so
    /// a certificate parsed by one provider can be used with any other.
    fn parse_certificate_pem(&self, pem: &[u8]) -> Result<Certificate>;

    /// Parses every PEM-encoded X.509 certificate found in the input.
    ///
    /// This is useful to load CA bundles. See [`TlsProvider::parse_certificate_pem`].
    fn parse_certificates_pem(&self, pem: &[u8]) -> Result<Vec<Certificate>>;

    /// Parses a DER-encoded X.509 certificate.
    ///
    /// Parsing is delegated to the underlying TLS implementation, and the
    /// result is converted to the provider-agnostic [`Certificate`] type, so
    /// a certificate parsed by one provider can be used with any other.
    fn parse_certificate_der(&self, der: &[u8]) -> Result<Certificate>;
}

/// Configures and performs TLS handshakes.
///
/// A new handshaker is created for every connection by a [`TlsProvider`], then
/// configured by the client before [`TlsHandshaker::handshake`] is called.
pub trait TlsHandshaker {
    /// Sets if invalid TLS certificates are accepted.
    ///
    /// Accepting invalid certificates implies that invalid hostnames are accepted as well.
    fn danger_accept_invalid_certs(&mut self, accept_invalid_certs: bool);

    /// Sets if an invalid hostname in a TLS certificate is accepted.
    fn danger_accept_invalid_hostnames(&mut self, accept_invalid_hostnames: bool);

    /// Adds a root certificate that will be trusted.
    fn add_root_certificate(&mut self, certificate: &Certificate) -> Result<()>;

    /// Performs the TLS handshake over the given stream.
    ///
    /// On success, the stream is consumed and wrapped in a TLS stream.
    fn handshake(&self, domain: &str, stream: Box<dyn TlsStream>) -> Result<Box<dyn TlsStream>>;
}

/// A stream wrapped in TLS.
///
/// This trait is automatically implemented for every type that implements
/// [`std::io::Read`], [`std::io::Write`], [`std::fmt::Debug`] and [`Send`].
pub trait TlsStream: fmt::Debug + Send + io::Read + io::Write {}

impl<T: fmt::Debug + Send + io::Read + io::Write> TlsStream for T {}

/// Returns the default TLS provider for this build.
///
/// The provider is determined by the features the crate was compiled with:
/// `native-tls` when the `tls-native` feature is enabled, otherwise the first
/// enabled rustls crypto provider (`aws-lc-rs`, then `ring`, then `graviola`).
pub(crate) fn default_provider() -> Arc<dyn TlsProvider> {
    #[cfg(feature = "tls-native")]
    return Arc::new(native_tls_impl::NativeTlsProvider);

    #[cfg(all(not(feature = "tls-native"), feature = "__rustls"))]
    return Arc::new(rustls_impl::RustlsAwsLcRsProvider);

    #[cfg(all(not(feature = "tls-native"), not(feature = "__rustls"), feature = "__rustls-ring"))]
    return Arc::new(rustls_impl::RustlsRingProvider);

    #[cfg(all(
        not(feature = "tls-native"),
        not(feature = "__rustls"),
        not(feature = "__rustls-ring"),
        feature = "__rustls-graviola"
    ))]
    return Arc::new(rustls_impl::RustlsGraviolaProvider);

    #[cfg(not(any(
        feature = "tls-native",
        feature = "__rustls",
        feature = "__rustls-ring",
        feature = "__rustls-graviola"
    )))]
    Arc::new(no_tls_impl::NoTlsProvider)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_from_der() {
        let cert = Certificate::from_der(vec![1, 2, 3]).unwrap();
        assert_eq!(cert.as_der(), &[1, 2, 3]);
    }

    #[test]
    fn test_from_der_empty() {
        assert!(Certificate::from_der(Vec::new()).is_err());
    }
}
