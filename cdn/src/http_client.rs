/// HTTP client configuration for storage node communication
///
/// Provides a configured reqwest client with TLS support for communicating
/// with storage nodes over HTTPS.

use once_cell::sync::Lazy;
use std::env;
use std::time::Duration;
use tracing::warn;

/// Global HTTP client instance with TLS configuration
pub static HTTP_CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    build_http_client().expect("Failed to build HTTP client")
});

/// Build an HTTP client with appropriate TLS configuration
///
/// In development, can be configured to accept self-signed certificates.
/// In production, enforces strict certificate validation.
fn build_http_client() -> Result<reqwest::Client, reqwest::Error> {
    let accept_invalid_certs = env::var("ACCEPT_INVALID_TLS_CERTS")
        .unwrap_or_else(|_| "false".to_string())
        .parse::<bool>()
        .unwrap_or(false);

    if accept_invalid_certs {
        warn!("⚠️  WARNING: Accepting invalid TLS certificates. This should ONLY be used in development!");
    }

    reqwest::Client::builder()
        .danger_accept_invalid_certs(accept_invalid_certs)
        .timeout(Duration::from_secs(30))
        .connect_timeout(Duration::from_secs(10))
        .build()
}

/// Get a reference to the global HTTP client
pub fn get_client() -> &'static reqwest::Client {
    &HTTP_CLIENT
}
