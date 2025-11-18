/// Request signing for storage node operations
///
/// Provides HMAC-SHA256 based request signing to authenticate requests
/// between the CDN origin and storage nodes, preventing unauthorized access
/// and tampering.

use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::env;
use once_cell::sync::Lazy;

type HmacSha256 = Hmac<Sha256>;

/// Shared secret for signing requests (should be same on origin and storage nodes)
static STORAGE_SECRET: Lazy<String> = Lazy::new(|| {
    env::var("STORAGE_SIGNING_SECRET")
        .expect("STORAGE_SIGNING_SECRET must be set in environment")
});

/// Generate a signature for a storage request
///
/// The signature is computed as: HMAC-SHA256(secret, method + path + timestamp + body_hash)
pub fn sign_request(
    method: &str,
    path: &str,
    timestamp: i64,
    body_hash: &str,
) -> String {
    let message = format!("{method}{path}{timestamp}{body_hash}");

    let mut mac = HmacSha256::new_from_slice(STORAGE_SECRET.as_bytes())
        .expect("HMAC can take key of any size");
    mac.update(message.as_bytes());

    let result = mac.finalize();
    hex::encode(result.into_bytes())
}

/// Verify a request signature
pub fn verify_signature(
    signature: &str,
    method: &str,
    path: &str,
    timestamp: i64,
    body_hash: &str,
) -> Result<(), String> {
    // Check timestamp to prevent replay attacks (5 minute window)
    let now = chrono::Utc::now().timestamp();
    let time_diff = (now - timestamp).abs();
    if time_diff > 300 {
        return Err("Request timestamp too old or in future".to_string());
    }

    let expected_signature = sign_request(method, path, timestamp, body_hash);

    if signature != expected_signature {
        return Err("Invalid signature".to_string());
    }

    Ok(())
}

/// Hash request body for signing
pub fn hash_body(body: &[u8]) -> String {
    use sha2::Digest;
    let hash = Sha256::digest(body);
    hex::encode(hash)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sign_and_verify() {
        std::env::set_var("STORAGE_SIGNING_SECRET", "test-secret-key-12345");

        let method = "PUT";
        let path = "/chunks/abc123";
        let timestamp = chrono::Utc::now().timestamp();
        let body = b"test data";
        let body_hash = hash_body(body);

        let signature = sign_request(method, path, timestamp, &body_hash);
        assert!(verify_signature(&signature, method, path, timestamp, &body_hash).is_ok());
    }

    #[test]
    fn test_reject_old_timestamp() {
        std::env::set_var("STORAGE_SIGNING_SECRET", "test-secret-key-12345");

        let method = "PUT";
        let path = "/chunks/abc123";
        let old_timestamp = chrono::Utc::now().timestamp() - 400; // 6+ minutes ago
        let body_hash = hash_body(b"test");

        let signature = sign_request(method, path, old_timestamp, &body_hash);
        assert!(verify_signature(&signature, method, path, old_timestamp, &body_hash).is_err());
    }
}
