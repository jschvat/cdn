use image::{DynamicImage, ImageFormat, ImageReader, imageops::FilterType};
use serde::{Deserialize, Serialize};
use std::io::Cursor;
use tracing::{error, info};

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct TransformParams {
    /// Width in pixels
    pub w: Option<u32>,
    /// Height in pixels
    pub h: Option<u32>,
    /// Format: webp, avif, jpeg, png
    pub f: Option<String>,
    /// Quality: 1-100
    pub q: Option<u8>,
    /// Fit mode: crop, contain, cover, fill
    pub fit: Option<String>,
    /// Aspect ratio: 16:9, 4:3, 1:1, etc.
    pub ar: Option<String>,
}

impl TransformParams {
    pub fn from_query(query: &str) -> Self {
        let params: Vec<&str> = query.split('&').collect();
        let mut transform = TransformParams {
            w: None,
            h: None,
            f: None,
            q: None,
            fit: None,
            ar: None,
        };

        for param in params {
            if let Some((key, value)) = param.split_once('=') {
                match key {
                    "w" => transform.w = value.parse().ok(),
                    "h" => transform.h = value.parse().ok(),
                    "f" => transform.f = Some(value.to_string()),
                    "q" => transform.q = value.parse().ok(),
                    "fit" => transform.fit = Some(value.to_string()),
                    "ar" => transform.ar = Some(value.to_string()),
                    _ => {}
                }
            }
        }

        transform
    }

    pub fn cache_key(&self) -> String {
        format!(
            "w{}_h{}_f{}_q{}_fit{}_ar{}",
            self.w.map(|v| v.to_string()).unwrap_or_else(|| "orig".to_string()),
            self.h.map(|v| v.to_string()).unwrap_or_else(|| "orig".to_string()),
            self.f.as_ref().map(|v| v.as_str()).unwrap_or("orig"),
            self.q.map(|v| v.to_string()).unwrap_or_else(|| "auto".to_string()),
            self.fit.as_ref().map(|v| v.as_str()).unwrap_or("contain"),
            self.ar.as_ref().map(|v| v.as_str()).unwrap_or("auto")
        )
    }

    pub fn has_transformations(&self) -> bool {
        self.w.is_some() || self.h.is_some() || self.f.is_some() ||
        self.q.is_some() || self.fit.is_some() || self.ar.is_some()
    }
}

pub struct ImageProcessor;

impl ImageProcessor {
    pub fn process(
        original_bytes: &[u8],
        params: &TransformParams,
        original_format: Option<ImageFormat>,
    ) -> Result<Vec<u8>, String> {
        info!("Processing image with params: {:?}", params);

        // Load image
        let img = ImageReader::new(Cursor::new(original_bytes))
            .with_guessed_format()
            .map_err(|e| format!("Failed to guess format: {}", e))?
            .decode()
            .map_err(|e| format!("Failed to decode image: {}", e))?;

        let mut processed = img;

        // Apply aspect ratio if specified
        if let Some(ref ar) = params.ar {
            processed = Self::apply_aspect_ratio(processed, ar)?;
        }

        // Apply resizing
        if params.w.is_some() || params.h.is_some() {
            processed = Self::resize_image(
                processed,
                params.w,
                params.h,
                params.fit.as_ref().map(|s| s.as_str()).unwrap_or("contain"),
            )?;
        }

        // Determine output format
        let output_format = Self::determine_format(&params.f, original_format);
        let quality = params.q.unwrap_or(Self::default_quality_for_format(output_format));

        // Encode to output format
        Self::encode_image(&processed, output_format, quality)
    }

    fn apply_aspect_ratio(img: DynamicImage, ar: &str) -> Result<DynamicImage, String> {
        let parts: Vec<&str> = ar.split(':').collect();
        if parts.len() != 2 {
            return Ok(img);
        }

        let width_ratio: f32 = parts[0].parse().map_err(|_| "Invalid aspect ratio")?;
        let height_ratio: f32 = parts[1].parse().map_err(|_| "Invalid aspect ratio")?;
        let target_ratio = width_ratio / height_ratio;

        let (w, h) = (img.width(), img.height());
        let current_ratio = w as f32 / h as f32;

        if (current_ratio - target_ratio).abs() < 0.01 {
            return Ok(img);
        }

        // Crop to aspect ratio
        let (crop_w, crop_h) = if current_ratio > target_ratio {
            // Too wide, crop width
            ((h as f32 * target_ratio) as u32, h)
        } else {
            // Too tall, crop height
            (w, (w as f32 / target_ratio) as u32)
        };

        let x = (w - crop_w) / 2;
        let y = (h - crop_h) / 2;

        Ok(img.crop_imm(x, y, crop_w, crop_h))
    }

    fn resize_image(
        img: DynamicImage,
        width: Option<u32>,
        height: Option<u32>,
        fit: &str,
    ) -> Result<DynamicImage, String> {
        let (orig_w, orig_h) = (img.width(), img.height());

        let (target_w, target_h) = match (width, height) {
            (Some(w), Some(h)) => (w, h),
            (Some(w), None) => {
                let ratio = orig_h as f32 / orig_w as f32;
                (w, (w as f32 * ratio) as u32)
            }
            (None, Some(h)) => {
                let ratio = orig_w as f32 / orig_h as f32;
                ((h as f32 * ratio) as u32, h)
            }
            (None, None) => return Ok(img),
        };

        let resized = match fit {
            "crop" | "cover" => {
                // Resize to fill and crop
                img.resize_to_fill(target_w, target_h, FilterType::Lanczos3)
            }
            "fill" => {
                // Stretch to exact dimensions
                img.resize_exact(target_w, target_h, FilterType::Lanczos3)
            }
            "contain" | _ => {
                // Resize to fit within dimensions (maintain aspect ratio)
                img.resize(target_w, target_h, FilterType::Lanczos3)
            }
        };

        info!("Resized from {}x{} to {}x{}", orig_w, orig_h, resized.width(), resized.height());
        Ok(resized)
    }

    fn determine_format(requested: &Option<String>, original: Option<ImageFormat>) -> ImageFormat {
        if let Some(ref fmt) = requested {
            return match fmt.to_lowercase().as_str() {
                "webp" => ImageFormat::WebP,
                "avif" => ImageFormat::Avif,
                "jpeg" | "jpg" => ImageFormat::Jpeg,
                "png" => ImageFormat::Png,
                _ => original.unwrap_or(ImageFormat::Jpeg),
            };
        }
        original.unwrap_or(ImageFormat::Jpeg)
    }

    fn default_quality_for_format(format: ImageFormat) -> u8 {
        match format {
            ImageFormat::WebP => 80,
            ImageFormat::Avif => 50,
            ImageFormat::Jpeg => 85,
            ImageFormat::Png => 100,
            _ => 80,
        }
    }

    fn encode_image(img: &DynamicImage, format: ImageFormat, quality: u8) -> Result<Vec<u8>, String> {
        let mut buffer = Vec::new();
        let mut cursor = Cursor::new(&mut buffer);

        // For formats that support quality
        match format {
            ImageFormat::Jpeg => {
                let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut cursor, quality);
                img.write_with_encoder(encoder)
                    .map_err(|e| format!("Failed to encode JPEG: {}", e))?;
            }
            ImageFormat::WebP => {
                img.write_to(&mut cursor, format)
                    .map_err(|e| format!("Failed to encode WebP: {}", e))?;
            }
            ImageFormat::Avif => {
                img.write_to(&mut cursor, format)
                    .map_err(|e| format!("Failed to encode AVIF: {}", e))?;
            }
            ImageFormat::Png => {
                img.write_to(&mut cursor, format)
                    .map_err(|e| format!("Failed to encode PNG: {}", e))?;
            }
            _ => {
                img.write_to(&mut cursor, format)
                    .map_err(|e| format!("Failed to encode image: {}", e))?;
            }
        }

        Ok(buffer)
    }

    pub fn mime_type_for_format(format: &Option<String>) -> &'static str {
        match format.as_ref().map(|s| s.as_str()) {
            Some("webp") => "image/webp",
            Some("avif") => "image/avif",
            Some("jpeg") | Some("jpg") => "image/jpeg",
            Some("png") => "image/png",
            _ => "image/jpeg",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_param_parsing() {
        let params = TransformParams::from_query("w=800&h=600&f=webp&q=80");
        assert_eq!(params.w, Some(800));
        assert_eq!(params.h, Some(600));
        assert_eq!(params.f, Some("webp".to_string()));
        assert_eq!(params.q, Some(80));
    }

    #[test]
    fn test_cache_key() {
        let params = TransformParams {
            w: Some(800),
            h: Some(600),
            f: Some("webp".to_string()),
            q: Some(80),
            fit: Some("crop".to_string()),
            ar: None,
        };
        let key = params.cache_key();
        assert!(key.contains("w800"));
        assert!(key.contains("h600"));
        assert!(key.contains("fwebp"));
    }
}
