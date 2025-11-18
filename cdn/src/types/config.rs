use std::env;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use mime::Mime;

#[derive(Clone, Debug)]
pub struct ResizePreset {
    pub(crate) label: String,
    pub(crate) max_width: u32,
    pub(crate) max_height: u32,
    pub(crate) quality: u8,
}

pub fn thumbnail_preset() -> ResizePreset {
    ResizePreset {
        label: "thumb-128".to_string(),
        max_width: 128,
        max_height: 128,
        quality: 90,
    }
}

pub(crate) fn default_web_presets() -> Vec<ResizePreset> {
    vec![
        ResizePreset {
            label: "web-1920".to_string(),
            max_width: 1920,
            max_height: 1080,
            quality: 82,
        },
        ResizePreset {
            label: "web-1280".to_string(),
            max_width: 1280,
            max_height: 720,
            quality: 80,
        },
        ResizePreset {
            label: "web-800".to_string(),
            max_width: 800,
            max_height: 600,
            quality: 78,
        },
        ResizePreset {
            label: "web-640".to_string(),
            max_width: 640,
            max_height: 480,
            quality: 75,
        },
        ResizePreset {
            label: "web-480".to_string(),
            max_width: 480,
            max_height: 360,
            quality: 72,
        },
    ]
}

#[derive(Clone, Debug)]
pub struct VideoPreset {
    pub(crate) label: String,
    pub(crate) width: u32,
    pub(crate) max_height: u32,
    pub(crate) crf: u8,
    pub(crate) audio_bitrate_kbps: u32,
}

pub(crate) fn default_video_presets() -> Vec<VideoPreset> {
    vec![
        VideoPreset {
            label: "video-1080p".to_string(),
            width: 1920,
            max_height: 1080,
            crf: 22,
            audio_bitrate_kbps: 160,
        },
        VideoPreset {
            label: "video-720p".to_string(),
            width: 1280,
            max_height: 720,
            crf: 23,
            audio_bitrate_kbps: 128,
        },
    ]
}

#[derive(Clone, Debug)]
pub struct AudioPreset {
    pub(crate) label: String,
    pub(crate) bitrate_kbps: u32,
}

pub(crate) fn default_audio_presets() -> Vec<AudioPreset> {
    vec![AudioPreset {
        label: "audio-192k".to_string(),
        bitrate_kbps: 192,
    }]
}

pub(crate) fn parse_resize_presets(raw: &str) -> Option<Vec<ResizePreset>> {
    let mut presets = Vec::new();
    for chunk in raw.split(',') {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }

        // Expected format: label:WIDTHxHEIGHT@QUALITY
        let (label_part, rest) = chunk.split_once(':')?;
        let (dim_part, quality_part) = rest.split_once('@').unwrap_or((rest, "80"));
        let (w_str, h_str) = dim_part.split_once('x')?;

        let max_width: u32 = w_str.trim().parse().ok()?;
        let max_height: u32 = h_str.trim().parse().ok()?;
        if max_width == 0 || max_height == 0 {
            return None;
        }

        let quality: u8 = quality_part.trim().parse().ok()?;
        presets.push(ResizePreset {
            label: label_part.trim().to_owned(),
            max_width,
            max_height,
            quality,
        });
    }

    if presets.is_empty() {
        None
    } else {
        Some(presets)
    }
}

pub(crate) fn parse_video_presets(raw: &str) -> Option<Vec<VideoPreset>> {
    let mut presets = Vec::new();
    for chunk in raw.split(',') {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }

        let (label_part, rest) = chunk.split_once(':')?;
        let (dim_part, tail) = rest.split_once('@').unwrap_or((rest, "22"));
        let (width_str, height_str) = dim_part.split_once('x')?;
        let (crf_part, audio_part) = tail.split_once(':').unwrap_or((tail, "160"));

        let width: u32 = width_str.trim().parse().ok()?;
        let max_height: u32 = height_str.trim().parse().ok()?;
        if width == 0 || max_height == 0 {
            return None;
        }
        let crf: u8 = crf_part.trim().parse().ok()?;
        let audio_bitrate_kbps: u32 = audio_part.trim().parse().ok()?;

        presets.push(VideoPreset {
            label: label_part.trim().to_owned(),
            width,
            max_height,
            crf,
            audio_bitrate_kbps,
        });
    }

    if presets.is_empty() {
        None
    } else {
        Some(presets)
    }
}

pub(crate) fn parse_audio_presets(raw: &str) -> Option<Vec<AudioPreset>> {
    let mut presets = Vec::new();
    for chunk in raw.split(',') {
        let chunk = chunk.trim();
        if chunk.is_empty() {
            continue;
        }

        let (label_part, bitrate_part) = chunk.split_once(':').unwrap_or((chunk, "192"));
        let bitrate_kbps: u32 = bitrate_part.trim().parse().ok()?;
        if bitrate_kbps == 0 {
            return None;
        }

        presets.push(AudioPreset {
            label: label_part.trim().to_owned(),
            bitrate_kbps,
        });
    }

    if presets.is_empty() {
        None
    } else {
        Some(presets)
    }
}

#[derive(Clone)]
pub struct ObjectStorageConfig {
    bucket: String,
    endpoint: Option<String>,
    region: Option<String>,
    access_key: Option<String>,
    secret_key: Option<String>,
    prefix: Option<String>,
}

impl ObjectStorageConfig {
    pub(crate) fn from_env() -> Option<Self> {
        let bucket = env::var("OBJECT_STORAGE_BUCKET").ok()?;
        Some(Self {
            bucket,
            endpoint: env::var("OBJECT_STORAGE_ENDPOINT").ok(),
            region: env::var("OBJECT_STORAGE_REGION").ok(),
            access_key: env::var("OBJECT_STORAGE_ACCESS_KEY").ok(),
            secret_key: env::var("OBJECT_STORAGE_SECRET_KEY").ok(),
            prefix: env::var("OBJECT_STORAGE_PREFIX").ok(),
        })
    }

    pub fn bucket(&self) -> &str {
        &self.bucket
    }

    pub fn endpoint(&self) -> Option<&str> {
        self.endpoint.as_deref()
    }

    pub fn region(&self) -> Option<&str> {
        self.region.as_deref()
    }

    pub fn access_key(&self) -> Option<&str> {
        self.access_key.as_deref()
    }

    pub fn secret_key(&self) -> Option<&str> {
        self.secret_key.as_deref()
    }

    pub fn prefix(&self) -> Option<&str> {
        self.prefix.as_deref()
    }
}

#[derive(Clone)]
pub struct AppConfig {
    pub(crate) uploads_root: PathBuf,
    pub(crate) images_path: PathBuf,
    pub(crate) videos_path: PathBuf,
    pub(crate) audio_path: PathBuf,
    pub(crate) documents_path: PathBuf,
    pub(crate) code_path: PathBuf,
    pub(crate) archives_path: PathBuf,
    pub(crate) pdfs_path: PathBuf,
    pub(crate) others_path: PathBuf,
    pub(crate) max_upload_bytes: usize,
    pub(crate) rate_limit_per_second: u32,
    pub(crate) rate_limit_burst: u32,
    pub(crate) cache_max_age_seconds: u32,
    pub(crate) object_storage: Option<Arc<ObjectStorageConfig>>,
    pub(crate) cors_allowed_origin: String,
    pub(crate) object_storage_queue_dir: Option<PathBuf>,
    pub(crate) public_base_url: Option<String>,
    pub(crate) admin_token: Option<String>,
    pub(crate) image_web_presets: Vec<ResizePreset>,
    pub(crate) enable_webp_lossy: bool,
    pub(crate) webp_quality: u8,
    pub(crate) enable_avif: bool,
    pub(crate) avif_quality: u8,
    pub(crate) video_presets: Vec<VideoPreset>,
    pub(crate) audio_presets: Vec<AudioPreset>,
    pub(crate) ffmpeg_path: PathBuf,
    pub(crate) storage_nodes: Vec<String>,
    pub edge_servers: Vec<String>,
}

impl AppConfig {
    pub fn from_env() -> Self {
        fn env_path(key: &str, default: PathBuf) -> PathBuf {
            env::var(key).map(PathBuf::from).unwrap_or(default)
        }

        let uploads_root = uploads_root();
        let max_upload_bytes = env::var("MAX_UPLOAD_BYTES")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(50 * 1024 * 1024); // 50 MiB default
        let rate_limit_per_second = env::var("RATE_LIMIT_PER_SECOND")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(20);
        let rate_limit_burst = env::var("RATE_LIMIT_BURST")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(rate_limit_per_second * 2);
        let cache_max_age_seconds = env::var("CACHE_MAX_AGE_SECONDS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(604_800); // one week
        let cors_allowed_origin =
            env::var("CORS_ALLOW_ORIGIN").unwrap_or_else(|_| "http://localhost:3000".to_string());
        let object_storage_queue_dir = env::var("OBJECT_STORAGE_QUEUE_DIR").ok().map(PathBuf::from);
        let object_storage = ObjectStorageConfig::from_env().map(Arc::new);
        let public_base_url = env::var("PUBLIC_BASE_URL").ok();
        let admin_token = env::var("ADMIN_TOKEN").ok();

        let image_web_presets = env::var("IMAGE_WEB_PRESETS")
            .ok()
            .and_then(|s| parse_resize_presets(&s))
            .unwrap_or_else(default_web_presets);

        let enable_webp_lossy = env::var("ENABLE_WEBP_LOSSY")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(true);
        let webp_quality = env::var("WEBP_QUALITY")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(80);
        let enable_avif = env::var("ENABLE_AVIF")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(false);
        let avif_quality = env::var("AVIF_QUALITY")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(60);

        let video_presets = env::var("VIDEO_PRESETS")
            .ok()
            .and_then(|s| parse_video_presets(&s))
            .unwrap_or_else(default_video_presets);

        let audio_presets = env::var("AUDIO_PRESETS")
            .ok()
            .and_then(|s| parse_audio_presets(&s))
            .unwrap_or_else(default_audio_presets);

        let ffmpeg_path = env::var("FFMPEG_PATH")
            .ok()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("ffmpeg"));

        let storage_nodes = env::var("STORAGE_NODES")
            .ok()
            .map(|s| {
                s.split(',')
                    .map(|url| url.trim().to_string())
                    .filter(|url| !url.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let edge_servers = env::var("EDGE_SERVERS")
            .ok()
            .map(|s| {
                s.split(',')
                    .map(|url| url.trim().to_string())
                    .filter(|url| !url.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        Self {
            uploads_root: uploads_root.clone(),
            images_path: env_path("UPLOAD_PATH_IMAGES", uploads_root.join("images")),
            videos_path: env_path("UPLOAD_PATH_VIDEOS", uploads_root.join("videos")),
            audio_path: env_path("UPLOAD_PATH_AUDIO", uploads_root.join("audio")),
            documents_path: env_path("UPLOAD_PATH_DOCUMENTS", uploads_root.join("documents")),
            code_path: env_path("UPLOAD_PATH_CODE", uploads_root.join("code")),
            archives_path: env_path("UPLOAD_PATH_ARCHIVES", uploads_root.join("archives")),
            pdfs_path: env_path("UPLOAD_PATH_PDFS", uploads_root.join("pdfs")),
            others_path: env_path("UPLOAD_PATH_OTHERS", uploads_root.join("others")),
            max_upload_bytes,
            rate_limit_per_second,
            rate_limit_burst,
            cache_max_age_seconds,
            object_storage,
            cors_allowed_origin,
            object_storage_queue_dir,
            public_base_url,
            admin_token,
            image_web_presets,
            video_presets,
            audio_presets,
            ffmpeg_path,
            enable_webp_lossy,
            webp_quality,
            enable_avif,
            avif_quality,
            storage_nodes,
            edge_servers,
        }
    }

    pub fn uploads_root(&self) -> &Path {
        &self.uploads_root
    }

    pub fn ensure_base_dirs(&self) -> std::io::Result<()> {
        for path in [
            &self.uploads_root,
            &self.images_path,
            &self.videos_path,
            &self.audio_path,
            &self.documents_path,
            &self.code_path,
            &self.archives_path,
            &self.pdfs_path,
            &self.others_path,
        ] {
            std::fs::create_dir_all(path)?;
        }

        for path in [
            self.images_path.join("thumbnails"),
            self.images_path.join("web_optimized"),
            self.images_path.join("webp"),
            self.images_path.join("avif"),
        ] {
            std::fs::create_dir_all(path)?;
        }

        if let Some(queue_dir) = &self.object_storage_queue_dir {
            std::fs::create_dir_all(queue_dir)?;
        }

        Ok(())
    }

    pub fn max_upload_bytes(&self) -> usize {
        self.max_upload_bytes
    }

    pub fn rate_limit_per_second(&self) -> u32 {
        self.rate_limit_per_second
    }

    pub fn rate_limit_burst(&self) -> u32 {
        self.rate_limit_burst
    }

    pub fn object_storage_handle(&self) -> Option<Arc<ObjectStorageConfig>> {
        self.object_storage.as_ref().cloned()
    }

    pub fn cache_control_value(&self) -> String {
        format!("public, max-age={}, immutable", self.cache_max_age_seconds)
    }

    pub fn cors_allowed_origin(&self) -> &str {
        &self.cors_allowed_origin
    }

    pub(crate) fn image_web_presets(&self) -> &[ResizePreset] {
        &self.image_web_presets
    }
    pub(crate) fn enable_webp_lossy(&self) -> bool {
        self.enable_webp_lossy
    }
    pub(crate) fn webp_quality(&self) -> u8 {
        self.webp_quality
    }
    pub(crate) fn enable_avif(&self) -> bool {
        self.enable_avif
    }
    pub(crate) fn avif_quality(&self) -> u8 {
        self.avif_quality
    }

    pub(crate) fn video_presets(&self) -> &[VideoPreset] {
        &self.video_presets
    }

    pub(crate) fn audio_presets(&self) -> &[AudioPreset] {
        &self.audio_presets
    }

    pub(crate) fn ffmpeg_path(&self) -> &Path {
        &self.ffmpeg_path
    }

    pub(crate) fn object_storage_queue_dir(&self) -> Option<&Path> {
        self.object_storage_queue_dir.as_deref()
    }

    pub(crate) fn public_base_url(&self) -> Option<&str> {
        self.public_base_url.as_deref()
    }

    pub(crate) fn admin_token(&self) -> Option<&str> {
        self.admin_token.as_deref()
    }

    pub fn storage_dir_for(&self, mime_type: Option<&Mime>, key: &str) -> PathBuf {
        let base = self.base_path_for(mime_type);
        hashed_subdirectory(base, key)
    }

    pub fn image_derivative_dirs(&self, key: &str) -> (PathBuf, PathBuf, PathBuf, PathBuf) {
        let thumb = hashed_subdirectory(&self.images_path.join("thumbnails"), key);
        let web = hashed_subdirectory(&self.images_path.join("web_optimized"), key);
        let webp = hashed_subdirectory(&self.images_path.join("webp"), key);
        let avif = hashed_subdirectory(&self.images_path.join("avif"), key);
        (thumb, web, webp, avif)
    }

    fn base_path_for(&self, mime_type: Option<&Mime>) -> &PathBuf {
        match mime_type {
            Some(mime) => {
                let type_str = mime.type_().as_str();
                let subtype_str = mime.subtype().as_str();

                match type_str {
                    "image" => &self.images_path,
                    "video" => &self.videos_path,
                    "audio" => &self.audio_path,
                    "text" => {
                        if subtype_str.starts_with("x-") {
                            &self.code_path
                        } else {
                            &self.documents_path
                        }
                    }
                    "application" => {
                        if subtype_str == "pdf" {
                            &self.pdfs_path
                        } else if matches!(
                            subtype_str,
                            "zip"
                                | "x-7z-compressed"
                                | "x-tar"
                                | "x-rar-compressed"
                                | "gzip"
                                | "x-bzip2"
                                | "x-bzip"
                                | "x-xz"
                        ) {
                            &self.archives_path
                        } else if matches!(
                            subtype_str,
                            "javascript"
                                | "x-javascript"
                                | "x-python"
                                | "x-python-code"
                                | "x-rust"
                                | "x-rustsrc"
                                | "x-go"
                                | "x-java"
                                | "x-java-source"
                                | "x-c"
                                | "x-c++"
                                | "x-shellscript"
                                | "x-sh"
                        ) || subtype_str.starts_with("x-code")
                        {
                            &self.code_path
                        } else {
                            &self.others_path
                        }
                    }
                    _ => &self.others_path,
                }
            }
            None => &self.others_path,
        }
    }
}

pub fn uploads_root() -> PathBuf {
    PathBuf::from(env::var("UPLOAD_ROOT").unwrap_or_else(|_| "./uploads".to_string()))
}

pub(crate) fn hashed_subdirectory(base: &Path, key: &str) -> PathBuf {
    let mut result = base.to_path_buf();
    let mut filtered = key.chars().filter(|c| c.is_ascii_hexdigit());
    let bucket_one: String = filtered.by_ref().take(2).collect();
    let bucket_two: String = filtered.by_ref().take(2).collect();

    if bucket_one.len() == 2 {
        result.push(bucket_one);
    }
    if bucket_two.len() == 2 {
        result.push(bucket_two);
    }

    result
}
