#[cfg(feature = "tls-native")]
mod native_tls_impl;

#[cfg(all(any(feature = "__rustls", feature = "__rustls-ring"), not(feature = "tls-native")))]
mod rustls_impl;

#[cfg(all(
    not(feature = "tls-native"),
    not(feature = "__rustls"),
    not(feature = "__rustls-ring")
))]
mod no_tls_impl;

#[cfg(feature = "tls-native")]
pub use native_tls_impl::*;

#[cfg(all(any(feature = "__rustls", feature = "__rustls-ring"), not(feature = "tls-native")))]
pub use rustls_impl::*;

#[cfg(all(
    not(feature = "tls-native"),
    not(feature = "__rustls"),
    not(feature = "__rustls-ring")
))]
pub use no_tls_impl::*;

pub trait TlsStream2: std::io::Read + std::io::Write {}

impl<T: std::io::Read + std::io::Write> TlsStream2 for T {}

pub trait TlsHandshaker2 {
    type Certificate;

    fn danger_accept_invalid_certs(&mut self, accept_invalid_certs: bool);

    fn danger_accept_invalid_hostnames(&mut self, accept_invalid_hostnames: bool);

    fn add_root_certificate(&mut self, cert: Self::Certificate);

    fn handshake<S>(&self, domain: &str, stream: S) -> crate::Result<Box<dyn TlsStream2>>
    where
        S: 'static + std::io::Read + std::io::Write;
}

pub trait TlsProvider2 {
    type Certificate;
    type Handshaker: TlsHandshaker2<Certificate = Self::Certificate>;
    fn handshaker() -> Self::Handshaker;
}
