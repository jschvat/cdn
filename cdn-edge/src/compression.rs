/// Smart Compression Module
///
/// Provides intelligent content compression based on:
/// - Client Accept-Encoding headers (Brotli, Gzip)
/// - Content type (don't compress already-compressed formats)
/// - File size (skip tiny files)

use actix_web::http::header::{HeaderMap, ACCEPT_ENCODING};
use std::io::Write;
use tracing::debug;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CompressionType {
    None,
    Brotli,
    Gzip,
}

impl CompressionType {
    pub fn as_str(&self) -> &'static str {
        match self {
            CompressionType::None => "identity",
            CompressionType::Brotli => "br",
            CompressionType::Gzip => "gzip",
        }
    }
}

/// Determine best compression type based on client headers and content
pub fn select_compression(
    headers: &HeaderMap,
    content_type: Option<&str>,
    content_size: usize,
) -> CompressionType {
    // Don't compress tiny files (< 1KB)
    if content_size < 1024 {
        return CompressionType::None;
    }

    // Don't compress already-compressed formats
    if let Some(ct) = content_type {
        let ct_lower = ct.to_lowercase();
        if is_precompressed(&ct_lower) {
            return CompressionType::None;
        }
    }

    // Check Accept-Encoding header
    let accept_encoding = headers
        .get(ACCEPT_ENCODING)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");

    // Prefer Brotli (better compression)
    if accept_encoding.contains("br") {
        return CompressionType::Brotli;
    }

    // Fallback to Gzip (universal support)
    if accept_encoding.contains("gzip") {
        return CompressionType::Gzip;
    }

    CompressionType::None
}

/// Check if content type is already compressed
fn is_precompressed(content_type: &str) -> bool {
    // Images
    if content_type.contains("image/jpeg")
        || content_type.contains("image/jpg")
        || content_type.contains("image/png")
        || content_type.contains("image/webp")
        || content_type.contains("image/avif")
        || content_type.contains("image/gif")
    {
        return true;
    }

    // Video
    if content_type.contains("video/") {
        return true;
    }

    // Audio
    if content_type.contains("audio/mp3")
        || content_type.contains("audio/mpeg")
        || content_type.contains("audio/ogg")
        || content_type.contains("audio/aac")
    {
        return true;
    }

    // Archives
    if content_type.contains("application/zip")
        || content_type.contains("application/gzip")
        || content_type.contains("application/x-brotli")
        || content_type.contains("application/x-7z-compressed")
        || content_type.contains("application/x-rar-compressed")
    {
        return true;
    }

    // PDFs are already compressed internally
    if content_type.contains("application/pdf") {
        return true;
    }

    false
}

/// Compress data using Brotli
pub fn compress_brotli(data: &[u8], quality: u32) -> Result<Vec<u8>, String> {
    let mut compressed = Vec::new();
    let mut compressor = brotli::CompressorWriter::new(&mut compressed, 4096, quality, 22);

    compressor
        .write_all(data)
        .map_err(|e| format!("Brotli compression failed: {}", e))?;

    compressor
        .flush()
        .map_err(|e| format!("Brotli flush failed: {}", e))?;

    drop(compressor);

    debug!(
        "Brotli compressed {} bytes -> {} bytes ({:.1}% reduction)",
        data.len(),
        compressed.len(),
        (1.0 - (compressed.len() as f64 / data.len() as f64)) * 100.0
    );

    Ok(compressed)
}

/// Compress data using Gzip
pub fn compress_gzip(data: &[u8], level: u32) -> Result<Vec<u8>, String> {
    use flate2::write::GzEncoder;
    use flate2::Compression;

    let mut encoder = GzEncoder::new(Vec::new(), Compression::new(level));

    encoder
        .write_all(data)
        .map_err(|e| format!("Gzip compression failed: {}", e))?;

    let compressed = encoder
        .finish()
        .map_err(|e| format!("Gzip finalize failed: {}", e))?;

    debug!(
        "Gzip compressed {} bytes -> {} bytes ({:.1}% reduction)",
        data.len(),
        compressed.len(),
        (1.0 - (compressed.len() as f64 / data.len() as f64)) * 100.0
    );

    Ok(compressed)
}

/// Apply compression if beneficial
///
/// Returns (compressed_data, compression_type, was_compressed)
pub fn compress_if_beneficial(
    data: &[u8],
    compression: CompressionType,
) -> (Vec<u8>, CompressionType, bool) {
    match compression {
        CompressionType::None => (data.to_vec(), CompressionType::None, false),

        CompressionType::Brotli => {
            match compress_brotli(data, 6) {
                // Quality 6 is a good balance
                Ok(compressed) => {
                    // Only use if we achieved >10% compression
                    if compressed.len() < (data.len() * 9 / 10) {
                        (compressed, CompressionType::Brotli, true)
                    } else {
                        debug!("Brotli compression not beneficial, using uncompressed");
                        (data.to_vec(), CompressionType::None, false)
                    }
                }
                Err(e) => {
                    debug!("Brotli compression failed: {}, using uncompressed", e);
                    (data.to_vec(), CompressionType::None, false)
                }
            }
        }

        CompressionType::Gzip => {
            match compress_gzip(data, 6) {
                // Level 6 is default
                Ok(compressed) => {
                    // Only use if we achieved >10% compression
                    if compressed.len() < (data.len() * 9 / 10) {
                        (compressed, CompressionType::Gzip, true)
                    } else {
                        debug!("Gzip compression not beneficial, using uncompressed");
                        (data.to_vec(), CompressionType::None, false)
                    }
                }
                Err(e) => {
                    debug!("Gzip compression failed: {}, using uncompressed", e);
                    (data.to_vec(), CompressionType::None, false)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_precompressed() {
        assert!(is_precompressed("image/jpeg"));
        assert!(is_precompressed("image/png"));
        assert!(is_precompressed("video/mp4"));
        assert!(is_precompressed("application/zip"));
        assert!(!is_precompressed("text/html"));
        assert!(!is_precompressed("application/json"));
    }

    #[test]
    fn test_compression_selection() {
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("br, gzip, deflate"));

        // Should prefer Brotli
        assert_eq!(
            select_compression(&headers, Some("text/html"), 10000),
            CompressionType::Brotli
        );

        // Gzip only
        let mut headers = HeaderMap::new();
        headers.insert(ACCEPT_ENCODING, HeaderValue::from_static("gzip"));
        assert_eq!(
            select_compression(&headers, Some("text/html"), 10000),
            CompressionType::Gzip
        );

        // Already compressed
        assert_eq!(
            select_compression(&headers, Some("image/jpeg"), 10000),
            CompressionType::None
        );

        // Too small
        assert_eq!(
            select_compression(&headers, Some("text/html"), 500),
            CompressionType::None
        );
    }

    #[test]
    fn test_gzip_compression() {
        let data = b"Hello, World! ".repeat(100);
        let result = compress_gzip(&data, 6);
        assert!(result.is_ok());

        let compressed = result.unwrap();
        assert!(compressed.len() < data.len());
    }
}
