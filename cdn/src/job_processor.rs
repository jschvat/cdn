use crate::types::{AppConfig, thumbnail_preset};
use crate::models::{File, NewImageVariantRecord};
use crate::schema::image_variants;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use image::{ImageFormat, DynamicImage, ImageReader, imageops::FilterType};
use std::sync::Arc;
use std::path::{Path, PathBuf};
use tokio::sync::mpsc::{Receiver, Sender};
use tokio::task;
use tracing::{error, info};

#[derive(Debug)]
pub enum Job {
    ProcessImage { file: File },
    // Future jobs can be added here, e.g.:
    // ProcessVideo { file: File },
}

#[derive(Clone)]
pub struct JobProcessor {
    sender: Sender<Job>,
}

impl JobProcessor {
    pub fn new(pool: Pool<ConnectionManager<PgConnection>>, config: Arc<AppConfig>) -> Self {
        let (sender, receiver) = tokio::sync::mpsc::channel(100);
        let worker = Worker {
            receiver,
            pool,
            config,
        };

        // Spawn a worker task
        tokio::spawn(async move {
            worker.run().await;
        });

        Self { sender }
    }

    pub async fn submit(&self, job: Job) {
        info!("Submitting job to processor: {:?}", job);
        if let Err(e) = self.sender.send(job).await {
            error!("Failed to submit job: {}", e);
        } else {
            info!("Job successfully submitted to queue");
        }
    }
}

struct Worker {
    receiver: Receiver<Job>,
    pool: Pool<ConnectionManager<PgConnection>>,
    config: Arc<AppConfig>,
}

impl Worker {
    async fn run(mut self) {
        info!("Job worker started");
        while let Some(job) = self.receiver.recv().await {
            info!("Processing job: {:?}", job);
            match job {
                Job::ProcessImage { file } => {
                    if let Err(e) = self.process_image(file).await {
                        error!("Failed to process image: {}", e);
                    }
                }
            }
        }
    }

    async fn process_image(&self, file: File) -> Result<(), String> {
        info!("Processing image: {} (ID: {})", file.filename, file.id);

        // Construct full path: uploads_root/images/filepath
        let file_path = self.config.uploads_root().join("images").join(&file.filepath);

        // Check file existence using async I/O
        let file_exists = tokio::fs::try_exists(&file_path)
            .await
            .unwrap_or(false);

        if !file_exists {
            return Err(format!("File not found: {}", file.filepath));
        }

        // Detect if file is an image by file extension
        let is_image = file.filename
            .to_lowercase()
            .ends_with(".jpg") || file.filename.to_lowercase().ends_with(".jpeg") ||
            file.filename.to_lowercase().ends_with(".png") ||
            file.filename.to_lowercase().ends_with(".gif") ||
            file.filename.to_lowercase().ends_with(".webp") ||
            file.filename.to_lowercase().ends_with(".bmp") ||
            file.filename.to_lowercase().ends_with(".tiff");

        if !is_image {
            info!("File {} is not an image (by extension), skipping processing", file.filename);
            return Ok(());
        }

        let config = self.config.clone();
        let pool = self.pool.clone();
        let file_id = file.id;
        let checksum = file.checksum.clone();
        let file_path_clone = file_path.clone();

        // Process image in blocking task (CPU-intensive work)
        info!("Spawning blocking task to process image at path: {:?}", file_path_clone);
        let result = task::spawn_blocking(move || {
            Self::process_image_sync(&config, &file_path_clone, &checksum)
        }).await;

        match result {
            Ok(Ok(variants_info)) => {
                // Update database with generated variants
                if let Err(e) = self.save_variants_to_db(file_id, variants_info).await {
                    error!("Failed to save variants to database: {}", e);
                    return Err(e);
                }
                info!("Successfully processed image: {}", file.filename);
                Ok(())
            }
            Ok(Err(e)) => {
                error!("Image processing failed: {}", e);
                Err(e)
            }
            Err(e) => {
                error!("Image processing task panicked: {}", e);
                Err(format!("Task panicked: {}", e))
            }
        }
    }

    fn process_image_sync(config: &AppConfig, source_path: &Path, checksum: &str) -> Result<Vec<VariantInfo>, String> {
        // Load the image with format guessing
        info!("Attempting to open image at path: {:?}", source_path);
        info!("Path exists: {}", source_path.exists());
        info!("Path is file: {}", source_path.is_file());

        let reader = ImageReader::open(source_path)
            .map_err(|e| format!("Failed to open image: {}", e))?;

        info!("Successfully opened image, attempting to guess format...");
        let reader_with_format = reader.with_guessed_format()
            .map_err(|e| format!("Failed to guess image format: {}", e))?;

        info!("Format guessed: {:?}", reader_with_format.format());
        let img = reader_with_format.decode()
            .map_err(|e| format!("Failed to decode image: {}", e))?;

        info!("Successfully decoded image: {}x{}", img.width(), img.height());

        let original_width = img.width();
        let original_height = img.height();
        let mut variants = Vec::new();

        info!("Original image size: {}x{}", original_width, original_height);

        // Generate thumbnail (128x128)
        let thumb_preset = thumbnail_preset();
        if let Some(variant) = Self::generate_thumbnail(config, &img, checksum, &thumb_preset)? {
            variants.push(variant);
        }

        // Generate web-optimized variants
        for preset in config.image_web_presets() {
            // Only generate if original is larger than the preset
            if original_width > preset.max_width || original_height > preset.max_height {
                if let Some(variant) = Self::generate_resized_variant(config, &img, checksum, preset)? {
                    variants.push(variant);
                }
            }
        }

        // Generate modern format variants (WebP and AVIF)
        if config.enable_webp_lossy() {
            // Generate WebP variants for all presets
            if let Some(variant) = Self::generate_modern_format(config, &img, checksum, "webp", original_width, original_height)? {
                variants.push(variant);
            }

            for preset in config.image_web_presets() {
                if original_width > preset.max_width || original_height > preset.max_height {
                    if let Some(variant) = Self::generate_modern_format_resized(config, &img, checksum, "webp", preset)? {
                        variants.push(variant);
                    }
                }
            }
        }

        // Generate AVIF variants (even more efficient than WebP)
        if config.enable_avif() {
            if let Some(variant) = Self::generate_modern_format(config, &img, checksum, "avif", original_width, original_height)? {
                variants.push(variant);
            }

            for preset in config.image_web_presets() {
                if original_width > preset.max_width || original_height > preset.max_height {
                    if let Some(variant) = Self::generate_modern_format_resized(config, &img, checksum, "avif", preset)? {
                        variants.push(variant);
                    }
                }
            }
        }

        Ok(variants)
    }

    fn generate_thumbnail(
        config: &AppConfig,
        img: &DynamicImage,
        checksum: &str,
        preset: &crate::types::ResizePreset,
    ) -> Result<Option<VariantInfo>, String> {
        let (thumb_dir, _, _, _) = config.image_derivative_dirs(checksum);
        std::fs::create_dir_all(&thumb_dir)
            .map_err(|e| format!("Failed to create thumbnail directory: {}", e))?;

        let thumb_filename = format!("{}.jpg", checksum);
        let thumb_path = thumb_dir.join(&thumb_filename);

        // Generate thumbnail with crop to square
        let thumbnail = img.resize_to_fill(
            preset.max_width,
            preset.max_height,
            FilterType::Lanczos3
        );

        thumbnail.save_with_format(&thumb_path, ImageFormat::Jpeg)
            .map_err(|e| format!("Failed to save thumbnail: {}", e))?;

        let relative_path = format!(
            "images/thumbnails/{}/{}/{}",
            &checksum[0..2],
            &checksum[2..4],
            thumb_filename
        );

        info!("Generated thumbnail: {}", relative_path);

        Ok(Some(VariantInfo {
            kind: "thumbnail".to_string(),
            label: preset.label.clone(),
            filepath: relative_path,
            width: thumbnail.width(),
            height: thumbnail.height(),
            mime: "image/jpeg".to_string(),
        }))
    }

    fn generate_resized_variant(
        config: &AppConfig,
        img: &DynamicImage,
        checksum: &str,
        preset: &crate::types::ResizePreset,
    ) -> Result<Option<VariantInfo>, String> {
        let (_, web_dir, _, _) = config.image_derivative_dirs(checksum);
        std::fs::create_dir_all(&web_dir)
            .map_err(|e| format!("Failed to create web directory: {}", e))?;

        let filename = format!("{}_{}.jpg", checksum, preset.label);
        let output_path = web_dir.join(&filename);

        // Resize maintaining aspect ratio
        let resized = img.resize(
            preset.max_width,
            preset.max_height,
            FilterType::Lanczos3
        );

        resized.save_with_format(&output_path, ImageFormat::Jpeg)
            .map_err(|e| format!("Failed to save resized variant: {}", e))?;

        let relative_path = format!(
            "images/web_optimized/{}/{}/{}",
            &checksum[0..2],
            &checksum[2..4],
            filename
        );

        info!("Generated web variant {}: {}", preset.label, relative_path);

        Ok(Some(VariantInfo {
            kind: "web_optimized".to_string(),
            label: preset.label.clone(),
            filepath: relative_path,
            width: resized.width(),
            height: resized.height(),
            mime: "image/jpeg".to_string(),
        }))
    }

    fn generate_modern_format(
        config: &AppConfig,
        img: &DynamicImage,
        checksum: &str,
        format: &str, // "webp" or "avif"
        width: u32,
        height: u32,
    ) -> Result<Option<VariantInfo>, String> {
        let (format_dir, file_ext, image_format, mime_type) = match format {
            "webp" => {
                let (_, _, webp_dir, _) = config.image_derivative_dirs(checksum);
                (webp_dir, "webp", ImageFormat::WebP, "image/webp")
            }
            "avif" => {
                let (_, _, _, avif_dir) = config.image_derivative_dirs(checksum);
                (avif_dir, "avif", ImageFormat::Avif, "image/avif")
            }
            _ => return Err(format!("Unsupported format: {}", format)),
        };

        std::fs::create_dir_all(&format_dir)
            .map_err(|e| format!("Failed to create {} directory: {}", format, e))?;

        let filename = format!("{}.{}", checksum, file_ext);
        let output_path = format_dir.join(&filename);

        // Save in the specified format
        img.save_with_format(&output_path, image_format)
            .map_err(|e| format!("Failed to save {}: {}", format, e))?;

        let relative_path = format!(
            "images/{}/{}/{}/{}",
            format,
            &checksum[0..2],
            &checksum[2..4],
            filename
        );

        info!("Generated {} variant: {}", format, relative_path);

        Ok(Some(VariantInfo {
            kind: format.to_string(),
            label: format!("{}-original", format),
            filepath: relative_path,
            width,
            height,
            mime: mime_type.to_string(),
        }))
    }

    fn generate_modern_format_resized(
        config: &AppConfig,
        img: &DynamicImage,
        checksum: &str,
        format: &str, // "webp" or "avif"
        preset: &crate::types::ResizePreset,
    ) -> Result<Option<VariantInfo>, String> {
        let (format_dir, file_ext, image_format, mime_type) = match format {
            "webp" => {
                let (_, _, webp_dir, _) = config.image_derivative_dirs(checksum);
                (webp_dir, "webp", ImageFormat::WebP, "image/webp")
            }
            "avif" => {
                let (_, _, _, avif_dir) = config.image_derivative_dirs(checksum);
                (avif_dir, "avif", ImageFormat::Avif, "image/avif")
            }
            _ => return Err(format!("Unsupported format: {}", format)),
        };

        std::fs::create_dir_all(&format_dir)
            .map_err(|e| format!("Failed to create {} directory: {}", format, e))?;

        let filename = format!("{}_{}.{}", checksum, preset.label, file_ext);
        let output_path = format_dir.join(&filename);

        // Resize maintaining aspect ratio
        let resized = img.resize(
            preset.max_width,
            preset.max_height,
            FilterType::Lanczos3
        );

        resized.save_with_format(&output_path, image_format)
            .map_err(|e| format!("Failed to save resized {}: {}", format, e))?;

        let relative_path = format!(
            "images/{}/{}/{}/{}",
            format,
            &checksum[0..2],
            &checksum[2..4],
            filename
        );

        info!("Generated {} variant {}: {}", format, preset.label, relative_path);

        Ok(Some(VariantInfo {
            kind: format.to_string(),
            label: format!("{}-{}", format, preset.label),
            filepath: relative_path,
            width: resized.width(),
            height: resized.height(),
            mime: mime_type.to_string(),
        }))
    }

    async fn save_variants_to_db(&self, file_id: i32, variants: Vec<VariantInfo>) -> Result<(), String> {
        if variants.is_empty() {
            info!("No variants to save for file_id {}", file_id);
            return Ok(());
        }

        info!("Saving {} variants to database for file_id {}", variants.len(), file_id);
        let pool = self.pool.clone();
        task::spawn_blocking(move || {
            let mut conn = pool.get()
                .map_err(|e| format!("Failed to get DB connection: {}", e))?;

            for variant in variants {
                info!("Inserting variant: {} - {} ({}x{})", variant.kind, variant.label, variant.width, variant.height);
                let new_variant = NewImageVariantRecord {
                    file_id,
                    kind: variant.kind.clone(),
                    label: variant.label.clone(),
                    filepath: variant.filepath.clone(),
                    width: variant.width as i32,
                    height: variant.height as i32,
                    mime: variant.mime.clone(),
                };

                diesel::insert_into(image_variants::table)
                    .values(&new_variant)
                    .execute(&mut conn)
                    .map_err(|e| format!("Failed to insert variant: {}", e))?;
            }

            Ok::<(), String>(())
        })
        .await
        .map_err(|e| format!("Task panicked: {}", e))?;

        info!("Successfully saved all variants to database");
        Ok(())
    }
}

#[derive(Debug)]
struct VariantInfo {
    kind: String,
    label: String,
    filepath: String,
    width: u32,
    height: u32,
    mime: String,
}
