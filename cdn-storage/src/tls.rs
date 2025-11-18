/// TLS configuration for storage node
///
/// Provides secure HTTPS communication between the CDN origin and storage nodes.
/// Supports both self-signed certificates (development) and CA-signed certificates (production).

use rustls::{Certificate, PrivateKey, ServerConfig};
use rustls_pemfile::{certs, pkcs8_private_keys};
use std::env;
use std::fs::File;
use std::io::BufReader;
use tracing::info;

/// Load TLS configuration from certificate and key files
///
/// Reads PEM-encoded certificate and private key files specified in environment variables:
/// - TLS_CERT_PATH: Path to certificate file (PEM format)
/// - TLS_KEY_PATH: Path to private key file (PKCS8 PEM format)
pub fn load_tls_config() -> std::io::Result<ServerConfig> {
    let cert_path = env::var("TLS_CERT_PATH")
        .unwrap_or_else(|_| "./certs/cert.pem".to_string());
    let key_path = env::var("TLS_KEY_PATH")
        .unwrap_or_else(|_| "./certs/key.pem".to_string());

    info!("Loading TLS certificate from: {}", cert_path);
    info!("Loading TLS private key from: {}", key_path);

    // Load certificate chain
    let cert_file = File::open(&cert_path)
        .map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Failed to open certificate file {}: {}. Generate certificates with: openssl req -x509 -newkey rsa:4096 -nodes -keyout certs/key.pem -out certs/cert.pem -days 365 -subj '/CN=localhost'", cert_path, e)
            )
        })?;
    let mut cert_reader = BufReader::new(cert_file);
    let cert_chain = certs(&mut cert_reader)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("Failed to parse certificate: {}", e)))?
        .into_iter()
        .map(Certificate)
        .collect();

    // Load private key
    let key_file = File::open(&key_path)
        .map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Failed to open private key file {}: {}", key_path, e)
            )
        })?;
    let mut key_reader = BufReader::new(key_file);
    let mut keys = pkcs8_private_keys(&mut key_reader)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("Failed to parse private key: {}", e)))?;

    if keys.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            "No private keys found in key file"
        ));
    }

    let private_key = PrivateKey(keys.remove(0));

    // Build TLS configuration
    let config = ServerConfig::builder()
        .with_safe_defaults()
        .with_no_client_auth()
        .with_single_cert(cert_chain, private_key)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("Invalid TLS configuration: {}", e)))?;

    info!("TLS configuration loaded successfully");
    Ok(config)
}
