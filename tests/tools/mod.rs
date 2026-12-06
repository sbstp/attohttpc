// The tools module is compiled separately for each test binary, and not every
// binary uses every server, so allow dead code instead of sprinkling allows.
#![allow(dead_code)]
#![allow(unused_imports)]

mod proxy;
mod servers;

pub use proxy::*;
pub use servers::*;

use std::sync::Once;

static INSTALL_CRYPTO_PROVIDER: Once = Once::new();

/// Installs a process-default rustls crypto provider for the test servers.
///
/// The test servers are built on `tokio-rustls`/`axum-server`, which resolve the
/// process-default crypto provider. That resolution fails when several rustls
/// crypto provider features are enabled at once, so install one explicitly,
/// preferring whichever is compiled in.
pub fn install_crypto_provider() {
    INSTALL_CRYPTO_PROVIDER.call_once(|| {
        #[cfg(any(feature = "__rustls", feature = "__rustls-ring", feature = "__rustls-graviola"))]
        {
            #[cfg(feature = "__rustls")]
            let provider = rustls::crypto::aws_lc_rs::default_provider();

            #[cfg(all(not(feature = "__rustls"), feature = "__rustls-ring"))]
            let provider = rustls::crypto::ring::default_provider();

            #[cfg(all(
                not(feature = "__rustls"),
                not(feature = "__rustls-ring"),
                feature = "__rustls-graviola"
            ))]
            let provider = rustls_graviola::default_provider();

            let _ = provider.install_default();
        }
    });
}
