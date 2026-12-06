//! Tests for the behavior of the client when no TLS support is compiled in.
//!
//! The https requests below are aimed at a plain HTTP server: the client fails
//! with `TlsDisabled` before writing anything to the connection, so the peer
//! does not need to speak TLS.
#![cfg(not(any(
    feature = "tls-native",
    feature = "__rustls",
    feature = "__rustls-ring",
    feature = "__rustls-graviola"
)))]

mod tools;

use attohttpc::ErrorKind;

/// Every request gets an explicit timeout so that an unexpected hang fails the
/// test with a clear error instead of blocking the CI job.
const REQUEST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

#[tokio::test(flavor = "multi_thread")]
async fn test_https_fails_when_tls_disabled() -> Result<(), anyhow::Error> {
    let port = tools::start_hello_world_server(false).await?;

    let err = attohttpc::get(format!("https://localhost:{port}"))
        .timeout(REQUEST_TIMEOUT)
        .send()
        .err()
        .expect("https request should have failed");
    println!("{err:?}");

    match err.kind() {
        ErrorKind::TlsDisabled => (),
        _ => panic!("wrong error returned: {err:?}"),
    }

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificate_pem_fails_when_tls_disabled() -> Result<(), anyhow::Error> {
    let mut session = attohttpc::Session::new();

    let err = session
        .add_root_certificate_pem(include_bytes!("assets/ca.pem"))
        .expect_err("parsing should have failed");

    match err.kind() {
        ErrorKind::TlsDisabled => (),
        _ => panic!("wrong error returned: {err:?}"),
    }

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn test_add_root_certificate_der_fails_when_tls_disabled() -> Result<(), anyhow::Error> {
    let mut session = attohttpc::Session::new();

    let err = session
        .add_root_certificate_der(include_bytes!("assets/ca.pem"))
        .expect_err("parsing should have failed");

    match err.kind() {
        ErrorKind::TlsDisabled => (),
        _ => panic!("wrong error returned: {err:?}"),
    }

    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn test_http_works_when_tls_disabled() -> Result<(), anyhow::Error> {
    let port = tools::start_hello_world_server(false).await?;

    let resp = attohttpc::get(format!("http://localhost:{port}"))
        .timeout(REQUEST_TIMEOUT)
        .send()?;

    assert_eq!(resp.text()?, "hello");

    Ok(())
}
