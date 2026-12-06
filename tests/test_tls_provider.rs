//! Tests for runtime TLS provider selection.
//!
//! Each built-in provider is exercised against the local TLS server when its
//! feature is enabled, a custom provider implementation is plugged in, and the
//! provider is switched between requests on the same session when several
//! providers are compiled in.
#![cfg(any(
    feature = "tls-native",
    feature = "__rustls",
    feature = "__rustls-ring",
    feature = "__rustls-graviola"
))]

mod tools;

use attohttpc::{Session, TlsProvider};

/// A custom provider wrapping a built-in one, to prove that the `TlsProvider`
/// trait can be implemented outside the crate using only the public API.
#[cfg(feature = "tls-native")]
#[derive(Debug)]
struct CustomProvider(attohttpc::NativeTlsProvider);

#[cfg(feature = "tls-native")]
impl attohttpc::TlsProvider for CustomProvider {
    fn handshaker(&self) -> Box<dyn attohttpc::TlsHandshaker> {
        self.0.handshaker()
    }

    fn parse_certificate_pem(&self, pem: &[u8]) -> attohttpc::Result<attohttpc::Certificate> {
        self.0.parse_certificate_pem(pem)
    }

    fn parse_certificates_pem(&self, pem: &[u8]) -> attohttpc::Result<Vec<attohttpc::Certificate>> {
        self.0.parse_certificates_pem(pem)
    }

    fn parse_certificate_der(&self, der: &[u8]) -> attohttpc::Result<attohttpc::Certificate> {
        self.0.parse_certificate_der(der)
    }
}

async fn hello_world_with(session: &Session) -> Result<String, anyhow::Error> {
    let port = tools::start_hello_world_server(true).await?;

    // The test server presents a self-signed certificate for localhost.
    let resp = session
        .get(format!("https://localhost:{port}"))
        .danger_accept_invalid_certs(true)
        .send()?;
    assert!(resp.is_success());

    Ok(resp.text()?)
}

#[cfg(feature = "tls-native")]
#[tokio::test(flavor = "multi_thread")]
async fn test_native_tls_provider() -> Result<(), anyhow::Error> {
    let mut session = Session::new();
    session.tls_provider(attohttpc::NativeTlsProvider);

    assert_eq!(hello_world_with(&session).await?, "hello");

    Ok(())
}

#[cfg(feature = "__rustls")]
#[tokio::test(flavor = "multi_thread")]
async fn test_rustls_aws_lc_rs_provider() -> Result<(), anyhow::Error> {
    let mut session = Session::new();
    session.tls_provider(attohttpc::RustlsAwsLcRsProvider);

    assert_eq!(hello_world_with(&session).await?, "hello");

    Ok(())
}

#[cfg(feature = "__rustls-ring")]
#[tokio::test(flavor = "multi_thread")]
async fn test_rustls_ring_provider() -> Result<(), anyhow::Error> {
    let mut session = Session::new();
    session.tls_provider(attohttpc::RustlsRingProvider);

    assert_eq!(hello_world_with(&session).await?, "hello");

    Ok(())
}

#[cfg(feature = "__rustls-graviola")]
#[tokio::test(flavor = "multi_thread")]
async fn test_rustls_graviola_provider() -> Result<(), anyhow::Error> {
    let mut session = Session::new();
    session.tls_provider(attohttpc::RustlsGraviolaProvider);

    assert_eq!(hello_world_with(&session).await?, "hello");

    Ok(())
}

#[cfg(feature = "tls-native")]
#[tokio::test(flavor = "multi_thread")]
async fn test_custom_provider() -> Result<(), anyhow::Error> {
    let mut session = Session::new();
    session.tls_provider(CustomProvider(attohttpc::NativeTlsProvider));

    assert_eq!(hello_world_with(&session).await?, "hello");

    Ok(())
}

#[cfg(feature = "tls-native")]
#[tokio::test(flavor = "multi_thread")]
async fn test_request_builder_provider() -> Result<(), anyhow::Error> {
    let port = tools::start_hello_world_server(true).await?;

    let resp = attohttpc::get(format!("https://localhost:{port}"))
        .tls_provider(attohttpc::NativeTlsProvider)
        .danger_accept_invalid_certs(true)
        .send()?;

    assert_eq!(resp.text()?, "hello");

    Ok(())
}

#[cfg(all(
    feature = "tls-native",
    any(feature = "__rustls", feature = "__rustls-ring", feature = "__rustls-graviola")
))]
#[tokio::test(flavor = "multi_thread")]
async fn test_switch_provider_between_requests() -> Result<(), anyhow::Error> {
    let mut session = Session::new();

    session.tls_provider(attohttpc::NativeTlsProvider);
    assert_eq!(hello_world_with(&session).await?, "hello");

    #[cfg(feature = "__rustls")]
    session.tls_provider(attohttpc::RustlsAwsLcRsProvider);
    #[cfg(all(not(feature = "__rustls"), feature = "__rustls-ring"))]
    session.tls_provider(attohttpc::RustlsRingProvider);
    #[cfg(all(
        not(feature = "__rustls"),
        not(feature = "__rustls-ring"),
        feature = "__rustls-graviola"
    ))]
    session.tls_provider(attohttpc::RustlsGraviolaProvider);
    assert_eq!(hello_world_with(&session).await?, "hello");

    Ok(())
}

/// Connects to the wrong-host server, trusting the test CA. The certificate is
/// validly signed by the CA, so the request only succeeds if the CA was parsed
/// and trusted, and hostname validation is relaxed.
async fn hello_world_trusting_ca(session: &Session) -> Result<String, anyhow::Error> {
    let port = tools::start_wrong_host_server().await?;

    let resp = session
        .get(format!("https://localhost:{port}"))
        .danger_accept_invalid_hostnames(true)
        .timeout(REQUEST_TIMEOUT)
        .send()?;
    assert!(resp.is_success());

    Ok(resp.text()?)
}

/// Every request gets an explicit timeout so that an unexpected hang fails the
/// test with a clear error instead of blocking the CI job.
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificate_pem() -> Result<(), anyhow::Error> {
    let mut session = Session::new();
    session.add_root_certificate_pem(include_bytes!("assets/ca.pem"))?;

    assert_eq!(hello_world_trusting_ca(&session).await?, "hello");

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificates_pem_bundle() -> Result<(), anyhow::Error> {
    let mut bundle = Vec::new();
    bundle.extend_from_slice(include_bytes!("assets/ca.pem"));
    bundle.extend_from_slice(include_bytes!("assets/ca.pem"));

    let mut session = Session::new();
    session.add_root_certificates_pem(&bundle)?;

    assert_eq!(hello_world_trusting_ca(&session).await?, "hello");

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificate_pem_invalid() -> Result<(), anyhow::Error> {
    let mut session = Session::new();

    let err = session
        .add_root_certificate_pem(b"this is not a certificate")
        .expect_err("parsing should have failed");
    println!("{err:?}");

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificate_der_invalid() -> Result<(), anyhow::Error> {
    let mut session = Session::new();

    let err = session
        .add_root_certificate_der(b"this is not a certificate")
        .expect_err("parsing should have failed");
    println!("{err:?}");

    Ok(())
}

/// Trusts the given certificate and connects to the wrong-host server, whose
/// certificate is signed by the test CA. The request only succeeds if the
/// certificate was parsed and trusted, and hostname validation is relaxed.
async fn hello_world_trusting(cert: &attohttpc::Certificate) -> Result<String, anyhow::Error> {
    let mut session = Session::new();
    session.add_root_certificate(cert.clone());

    let port = tools::start_wrong_host_server().await?;

    let resp = session
        .get(format!("https://localhost:{port}"))
        .danger_accept_invalid_hostnames(true)
        .timeout(REQUEST_TIMEOUT)
        .send()?;
    assert!(resp.is_success());

    Ok(resp.text()?)
}

#[cfg(feature = "tls-native")]
#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificate_der_native_tls() -> Result<(), anyhow::Error> {
    let cert = attohttpc::NativeTlsProvider.parse_certificate_pem(include_bytes!("assets/ca.pem"))?;

    assert_eq!(hello_world_trusting(&cert).await?, "hello");

    Ok(())
}

#[cfg(feature = "__rustls")]
#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificate_der_aws_lc_rs() -> Result<(), anyhow::Error> {
    let cert = attohttpc::RustlsAwsLcRsProvider.parse_certificate_pem(include_bytes!("assets/ca.pem"))?;

    assert_eq!(hello_world_trusting(&cert).await?, "hello");

    Ok(())
}

#[cfg(feature = "__rustls-ring")]
#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificate_der_ring() -> Result<(), anyhow::Error> {
    let cert = attohttpc::RustlsRingProvider.parse_certificate_pem(include_bytes!("assets/ca.pem"))?;

    assert_eq!(hello_world_trusting(&cert).await?, "hello");

    Ok(())
}

#[cfg(feature = "__rustls-graviola")]
#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificate_der_graviola() -> Result<(), anyhow::Error> {
    let cert = attohttpc::RustlsGraviolaProvider.parse_certificate_pem(include_bytes!("assets/ca.pem"))?;

    assert_eq!(hello_world_trusting(&cert).await?, "hello");

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn test_request_builder_add_root_certificate_pem() -> Result<(), anyhow::Error> {
    let port = tools::start_wrong_host_server().await?;

    let resp = attohttpc::get(format!("https://localhost:{port}"))
        .add_root_certificate_pem(include_bytes!("assets/ca.pem"))?
        .danger_accept_invalid_hostnames(true)
        .timeout(REQUEST_TIMEOUT)
        .send()?;

    assert_eq!(resp.text()?, "hello");

    Ok(())
}

#[cfg(feature = "tls-native")]
#[tokio::test(flavor = "multi_thread")]
async fn test_request_builder_add_root_certificate_der() -> Result<(), anyhow::Error> {
    let cert = attohttpc::NativeTlsProvider.parse_certificate_pem(include_bytes!("assets/ca.pem"))?;

    let port = tools::start_wrong_host_server().await?;

    let resp = attohttpc::get(format!("https://localhost:{port}"))
        .add_root_certificate_der(cert.as_der())?
        .danger_accept_invalid_hostnames(true)
        .timeout(REQUEST_TIMEOUT)
        .send()?;

    assert_eq!(resp.text()?, "hello");

    Ok(())
}
