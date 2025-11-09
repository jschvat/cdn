use actix_files::NamedFile;
use actix_multipart::Multipart;
use actix_web::http::header::{
    ContentDisposition, ContentEncoding, DispositionParam, DispositionType,
};
use actix_web::{error, web, HttpRequest, HttpResponse, Responder};
use chrono::{Duration as ChronoDuration, Utc};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::result::{DatabaseErrorKind, Error as DieselError};
use diesel::OptionalExtension;
use flate2::write::GzEncoder;
use flate2::Compression;
use futures_util::stream::StreamExt;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::codecs::webp::WebPEncoder;
use image::imageops::FilterType;
use image::{ColorType, DynamicImage, GenericImageView, ImageEncoder, ImageReader};
use mime::Mime;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::env;
use std::io::{Cursor, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use tokio::{
    fs::{self},
    task,
};
use tracing::{error, info, instrument, warn};
use uuid::Uuid;

use crate::auth::{self, UserAuth};
use crate::job_processor::{Job, JobProcessor};
use crate::models::{
    File, FileLocation, ImageVariantRecord, NewFile, NewFileLocation, NewShortLink, RefreshToken, NewRefreshToken, ShortLink, User, NewUser,
};
use crate::notification::{self, NotificationService};
use crate::schema::{files, image_variants, short_links};

#[derive(Deserialize)]
pub struct SubscribeRequest {
    pub url: String,
}


#[derive(Debug, Default, Deserialize)]
pub struct UploadQuery {
    variants: Option<String>,
}

#[derive(Deserialize)]
pub struct RegisterRequest { email: String, password: String }
#[derive(Deserialize)]
pub struct LoginRequest { email: String, password: String }
#[derive(Deserialize)]
pub struct RefreshRequest { refresh_token: String }
#[derive(Serialize)]
pub struct AuthResponse { access_token: String, refresh_token: String }

fn can_read_file(rec: &File, user_id: Option<i32>) -> bool {
    // visibility: 0 private, 1 unlisted, 2 public
    if rec.owner_user_id.is_none() {
        return true; // legacy public
    }
    match rec.visibility {
        0 => rec.owner_user_id == user_id, // private - owner only
        1 | 2 => true, // unlisted or public - anyone can read
        _ => rec.owner_user_id == user_id, // unknown visibility - default to private (secure by default)
    }
}

fn is_owner(rec: &File, user_id: Option<i32>) -> bool {
    rec.owner_user_id.is_some() && rec.owner_user_id == user_id
}

fn auth_user_id(req: &HttpRequest) -> Option<i32> {
    req.headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|hv| hv.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .and_then(|t| crate::auth::verify_access(t).ok())
        .map(|c| c.sub)
}

#[derive(Clone)]
pub struct AppConfig {
    uploads_root: PathBuf,
    images_path: PathBuf,
    videos_path: PathBuf,
    audio_path: PathBuf,
    documents_path: PathBuf,
    code_path: PathBuf,
    archives_path: PathBuf,
    pdfs_path: PathBuf,
    others_path: PathBuf,
    max_upload_bytes: usize,
    rate_limit_per_second: u32,
    rate_limit_burst: u32,
    cache_max_age_seconds: u32,
    object_storage: Option<Arc<ObjectStorageConfig>>,
    cors_allowed_origin: String,
    object_storage_queue_dir: Option<PathBuf>,
    public_base_url: Option<String>,
    admin_token: Option<String>,
    image_web_presets: Vec<ResizePreset>,
    enable_webp_lossy: bool,
    webp_quality: u8,
    enable_avif: bool,
    avif_quality: u8,
    video_presets: Vec<VideoPreset>,
    audio_presets: Vec<AudioPreset>,
    ffmpeg_path: PathBuf,
    storage_nodes: Vec<String>,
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
            env::var("CORS_ALLOW_ORIGIN").unwrap_or_else(|_| "http://localhost:5173".to_string());
        let object_storage_queue_dir = env::var("OBJECT_STORAGE_QUEUE_DIR").ok().map(PathBuf::from);
        let public_base_url = env::var("PUBLIC_BASE_URL").ok();
        let admin_token = env::var("ADMIN_TOKEN").ok();
        let image_web_presets = env::var("IMAGE_WEB_PRESETS")
            .ok()
            .and_then(|raw| parse_resize_presets(&raw))
            .unwrap_or_else(default_web_presets);
        let video_presets = env::var("VIDEO_PRESETS")
            .ok()
            .and_then(|raw| parse_video_presets(&raw))
            .unwrap_or_else(default_video_presets);
        let audio_presets = env::var("AUDIO_PRESETS")
            .ok()
            .and_then(|raw| parse_audio_presets(&raw))
            .unwrap_or_else(default_audio_presets);
        let ffmpeg_path =
            PathBuf::from(env::var("FFMPEG_PATH").unwrap_or_else(|_| "ffmpeg".to_string()));
        let enable_webp_lossy = env::var("ENABLE_WEBP_LOSSY")
            .ok()
            .and_then(|v| v.parse::<bool>().ok())
            .unwrap_or(true);
        let webp_quality = env::var("WEBP_QUALITY")
            .ok()
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(80);
        let enable_avif = env::var("ENABLE_AVIF")
            .ok()
            .and_then(|v| v.parse::<bool>().ok())
            .unwrap_or(true);
        let avif_quality = env::var("AVIF_QUALITY")
            .ok()
            .and_then(|v| v.parse::<u8>().ok())
            .unwrap_or(50);

        let storage_nodes = env::var("STORAGE_NODES")
            .map(|s| s.split(',').map(|s| s.trim().to_string()).collect())
            .unwrap_or_else(|_| Vec::new());

        let object_storage = ObjectStorageConfig::from_env().map(Arc::new);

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

    fn image_web_presets(&self) -> &[ResizePreset] {
        &self.image_web_presets
    }
    fn enable_webp_lossy(&self) -> bool {
        self.enable_webp_lossy
    }
    fn webp_quality(&self) -> u8 {
        self.webp_quality
    }
    fn enable_avif(&self) -> bool {
        self.enable_avif
    }
    fn avif_quality(&self) -> u8 {
        self.avif_quality
    }

    fn video_presets(&self) -> &[VideoPreset] {
        &self.video_presets
    }

    fn audio_presets(&self) -> &[AudioPreset] {
        &self.audio_presets
    }

    fn ffmpeg_path(&self) -> &Path {
        &self.ffmpeg_path
    }

    fn object_storage_queue_dir(&self) -> Option<&Path> {
        self.object_storage_queue_dir.as_deref()
    }

    fn public_base_url(&self) -> Option<&str> {
        self.public_base_url.as_deref()
    }

    fn admin_token(&self) -> Option<&str> {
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
    fn from_env() -> Option<Self> {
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
}

pub fn uploads_root() -> PathBuf {
    PathBuf::from(env::var("UPLOAD_ROOT").unwrap_or_else(|_| "./uploads".to_string()))
}

fn hashed_subdirectory(base: &Path, key: &str) -> PathBuf {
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

type DynError = Box<dyn std::error::Error + Send + Sync>;
type DynResult<T> = Result<T, DynError>;

pub async fn register(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    payload: web::Json<RegisterRequest>,
) -> impl Responder {
    let email = payload.email.trim().to_lowercase();
    info!(email=%email, "register attempt");

    // Validate email
    if let Err(e) = auth::validate_email(&email) {
        warn!(email=%email, error=%e, "registration rejected: invalid email");
        return HttpResponse::BadRequest().body(e);
    }

    // Validate password
    if let Err(e) = auth::validate_password(&payload.password) {
        warn!(email=%email, error=%e, "registration rejected: invalid password");
        return HttpResponse::BadRequest().body(e);
    }

    let hashed = match auth::hash_password(&payload.password) {
        Ok(h) => h,
        Err(e) => {
            error!(email=%email, error=%e, "registration failed while hashing password");
            return HttpResponse::InternalServerError().body(e);
        }
    };

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!(email=%email, error=%e, "registration failed: unable to get DB connection");
            return HttpResponse::InternalServerError().body(e.to_string());
        }
    };

    let email_for_insert = email.clone();
    let hashed_for_insert = hashed.clone();
    let user_res = web::block(move || {
        diesel::insert_into(crate::schema::users::table)
            .values(NewUser { email: &email_for_insert, password_hash: &hashed_for_insert })
            .returning(User::as_returning())
            .get_result::<User>(&mut conn)
    })
    .await;

    let user = match user_res {
        Ok(Ok(user)) => user,
        Ok(Err(DieselError::DatabaseError(DatabaseErrorKind::UniqueViolation, _))) => {
            warn!(email=%email, "registration failed: email already exists");
            return HttpResponse::Conflict().body("Email already exists");
        }
        Ok(Err(err)) => {
            error!(email=%email, error=%err, "registration failed: database error");
            return HttpResponse::InternalServerError().body("Failed to create user");
        }
        Err(err) => {
            error!(email=%email, error=%err, "registration failed: blocking error");
            return HttpResponse::InternalServerError().body("Blocking error creating user");
        }
    };

    let (refresh_raw, _jti, exp) = match auth::mint_refresh(user.id) { Ok(v) => v, Err(e) => return HttpResponse::InternalServerError().body(e) };
    let access = match auth::mint_access(user.id) { Ok(t) => t, Err(e) => return HttpResponse::InternalServerError().body(e) };
    let token_hash = format!("{:x}", sha2::Sha256::digest(refresh_raw.as_bytes()));
    let user_agent = auth::extract_user_agent(&req);
    let token_hash_clone = token_hash.clone();
    let user_id_val = user.id;
    let mut conn2 = pool.get().unwrap();
    let _ = web::block(move || {
        diesel::insert_into(crate::schema::refresh_tokens::table)
            .values(NewRefreshToken {
                user_id: user_id_val,
                token_hash: &token_hash_clone,
                user_agent: user_agent.as_deref(),
                expires_at: exp
            })
            .execute(&mut conn2)
    }).await;

    info!(user_id=user.id, email=%email, "registration successful");

    HttpResponse::Ok().json(AuthResponse { access_token: access, refresh_token: refresh_raw })
}

pub async fn login(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    payload: web::Json<LoginRequest>,
) -> impl Responder {
    let email = payload.email.trim().to_lowercase();
    info!(email=%email, "login attempt");

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!(email=%email, error=%e, "login failed: unable to get DB connection");
            return HttpResponse::InternalServerError().body(e.to_string());
        }
    };
    let email_for_lookup = email.clone();
    let user_res = web::block(move || {
        crate::schema::users::table
            .filter(crate::schema::users::email.eq(&email_for_lookup))
            .select(User::as_select())
            .first::<User>(&mut conn)
    })
    .await;

    let user = match user_res {
        Ok(Ok(user)) => user,
        Ok(Err(DieselError::NotFound)) => {
            warn!(email=%email, "login failed: user not found");
            return HttpResponse::Unauthorized().body("Invalid credentials");
        }
        Ok(Err(err)) => {
            error!(email=%email, error=%err, "login failed: database error");
            return HttpResponse::InternalServerError().body("Failed to load user");
        }
        Err(err) => {
            error!(email=%email, error=%err, "login failed: blocking error");
            return HttpResponse::InternalServerError().body("Blocking error loading user");
        }
    };

    if !auth::verify_password(&payload.password, &user.password_hash) {
        warn!(email=%email, user_id=user.id, "login failed: invalid password");
        return HttpResponse::Unauthorized().body("Invalid credentials");
    }

    let access = match auth::mint_access(user.id) {
        Ok(t) => t,
        Err(e) => {
            error!(user_id=user.id, email=%email, error=%e, "login failed: unable to mint access token");
            return HttpResponse::InternalServerError().body(e);
        }
    };
    let (refresh_raw, _jti, exp) = match auth::mint_refresh(user.id) {
        Ok(v) => v,
        Err(e) => {
            error!(user_id=user.id, email=%email, error=%e, "login failed: unable to mint refresh token");
            return HttpResponse::InternalServerError().body(e);
        }
    };
    let token_hash = format!("{:x}", sha2::Sha256::digest(refresh_raw.as_bytes()));
    let user_agent = auth::extract_user_agent(&req);
    let token_hash_clone = token_hash.clone();
    let user_id_val = user.id;
    let mut conn2 = pool.get().unwrap();
    let _ = web::block(move || {
        diesel::insert_into(crate::schema::refresh_tokens::table)
            .values(NewRefreshToken {
                user_id: user_id_val,
                token_hash: &token_hash_clone,
                user_agent: user_agent.as_deref(),
                expires_at: exp
            })
            .execute(&mut conn2)
    }).await;

    info!(user_id=user.id, email=%email, "login successful");

    HttpResponse::Ok().json(AuthResponse { access_token: access, refresh_token: refresh_raw })
}

pub async fn refresh_token(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    payload: web::Json<RefreshRequest>,
) -> impl Responder {
    let claims = match auth::verify_refresh(&payload.refresh_token) { Ok(c) => c, Err(_) => return HttpResponse::Unauthorized().finish() };
    let token_hash = format!("{:x}", sha2::Sha256::digest(payload.refresh_token.as_bytes()));
    let mut conn = match pool.get() { Ok(c) => c, Err(e) => return HttpResponse::InternalServerError().body(e.to_string()) };
    let found = web::block(move || {
        crate::schema::refresh_tokens::table
            .filter(crate::schema::refresh_tokens::user_id.eq(claims.sub))
            .filter(crate::schema::refresh_tokens::token_hash.eq(&token_hash))
            .filter(crate::schema::refresh_tokens::revoked_at.is_null())
            .select(RefreshToken::as_select())
            .first::<RefreshToken>(&mut conn)
            .optional()
    }).await;
    let Ok(Ok(Some(existing))) = found else { return HttpResponse::Unauthorized().finish() };
    if existing.expires_at < chrono::Utc::now() { return HttpResponse::Unauthorized().finish(); }

    // rotate: revoke old and insert new
    let (new_refresh_raw, _jti, exp) = match auth::mint_refresh(claims.sub) { Ok(v) => v, Err(e) => return HttpResponse::InternalServerError().body(e) };
    let new_hash = format!("{:x}", sha2::Sha256::digest(new_refresh_raw.as_bytes()));
    let user_agent = auth::extract_user_agent(&req);
    let new_hash_clone = new_hash.clone();
    let user_id_val = claims.sub;
    let existing_id = existing.id;
    let mut conn2 = pool.get().unwrap();
    let _ = web::block(move || {
        let _ = diesel::update(crate::schema::refresh_tokens::table.find(existing_id))
            .set(crate::schema::refresh_tokens::revoked_at.eq(chrono::Utc::now()))
            .execute(&mut conn2)?;
        diesel::insert_into(crate::schema::refresh_tokens::table)
            .values(NewRefreshToken {
                user_id: user_id_val,
                token_hash: &new_hash_clone,
                user_agent: user_agent.as_deref(),
                expires_at: exp
            })
            .execute(&mut conn2)
    }).await;
    let access = match auth::mint_access(claims.sub) {
        Ok(t) => t,
        Err(e) => {
            error!(user_id=claims.sub, error=%e, "refresh failed: unable to mint access token");
            return HttpResponse::InternalServerError().body("Failed to mint access token");
        }
    };
    HttpResponse::Ok().json(AuthResponse { access_token: access, refresh_token: new_refresh_raw })
}

pub async fn logout(
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    payload: web::Json<RefreshRequest>,
) -> impl Responder {
    let token_hash = format!("{:x}", sha2::Sha256::digest(payload.refresh_token.as_bytes()));
    let mut conn = match pool.get() { Ok(c) => c, Err(e) => return HttpResponse::InternalServerError().body(e.to_string()) };
    let _ = web::block(move || {
        diesel::update(crate::schema::refresh_tokens::table)
            .filter(crate::schema::refresh_tokens::token_hash.eq(&token_hash))
            .filter(crate::schema::refresh_tokens::revoked_at.is_null())
            .set(crate::schema::refresh_tokens::revoked_at.eq(chrono::Utc::now()))
            .execute(&mut conn)
    }).await;
    HttpResponse::Ok().finish()
}

pub async fn me(_auth: UserAuth, pool: web::Data<Pool<ConnectionManager<PgConnection>>>) -> impl Responder {
    let user_id = _auth.0;
    let mut conn = match pool.get() { Ok(c) => c, Err(e) => return HttpResponse::InternalServerError().body(e.to_string()) };
    let res = web::block(move || {
        crate::schema::users::table
            .find(user_id)
            .select(User::as_select())
            .first::<User>(&mut conn)
    }).await;
    match res {
        Ok(Ok(user)) => HttpResponse::Ok().json(serde_json::json!({"id": user.id, "email": user.email, "created_at": user.created_at})),
        _ => HttpResponse::NotFound().finish(),
    }
}

#[derive(Clone, Debug)]
struct ResizePreset {
    label: String,
    max_width: u32,
    max_height: u32,
    quality: u8,
}

fn thumbnail_preset() -> ResizePreset {
    ResizePreset {
        label: "thumb-128".to_string(),
        max_width: 128,
        max_height: 128,
        quality: 90,
    }
}

fn default_web_presets() -> Vec<ResizePreset> {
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
    ]
}

#[derive(Clone, Debug)]
struct VideoPreset {
    label: String,
    width: u32,
    max_height: u32,
    crf: u8,
    audio_bitrate_kbps: u32,
}

fn default_video_presets() -> Vec<VideoPreset> {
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
struct AudioPreset {
    label: String,
    bitrate_kbps: u32,
}

fn default_audio_presets() -> Vec<AudioPreset> {
    vec![AudioPreset {
        label: "audio-192k".to_string(),
        bitrate_kbps: 192,
    }]
}

fn parse_resize_presets(raw: &str) -> Option<Vec<ResizePreset>> {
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

fn parse_video_presets(raw: &str) -> Option<Vec<VideoPreset>> {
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

fn parse_audio_presets(raw: &str) -> Option<Vec<AudioPreset>> {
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

#[derive(Debug, Clone)]
struct ImageVariant {
    label: String,
    width: u32,
    height: u32,
    bytes: Vec<u8>,
    extension: &'static str,
    mime: &'static str,
}

#[derive(Debug, Clone)]
struct ImageDerivatives {
    thumbnails: Vec<ImageVariant>,
    web_variants: Vec<ImageVariant>,
    full_res: ImageVariant,
}

#[derive(Debug, Clone)]
struct PrecompressedPaths {
    brotli: Option<PathBuf>,
    gzip: Option<PathBuf>,
}

#[derive(Clone, Debug)]
struct StoredVariant {
    kind: String,
    label: String,
    filepath: String,
    width: u32,
    height: u32,
    mime: String,
}

struct DerivativeArtifacts {
    variants: Vec<StoredVariant>,
    created_paths: Vec<PathBuf>,
}

struct PendingUpload {
    record: NewFile,
    variants: Vec<StoredVariant>,
    object_job: Option<ObjectUploadJob>,
}

#[derive(Clone)]
struct ObjectUploadJob {
    local_path: PathBuf,
    checksum: String,
    remote_key: String,
    queue_dir: Option<PathBuf>,
}

fn sanitize_filename(filename: &str) -> String {
    let candidate = Path::new(filename)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();

    let cleaned: String = candidate
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();

    let trimmed = cleaned.trim_matches(|c| c == '.' || c == '_');
    trimmed.chars().take(255).collect()
}

async fn generate_image_derivatives(
    original_path: PathBuf,
    web_presets: Vec<ResizePreset>,
) -> DynResult<ImageDerivatives> {
    task::spawn_blocking(move || -> DynResult<ImageDerivatives> {
        let image = ImageReader::open(&original_path)?.decode()?;

        let thumbnail_preset = thumbnail_preset();
        let thumbnail_variant = create_png_variant(&image, &thumbnail_preset)?;

        let mut web_variants = Vec::new();
        for preset in &web_presets {
            web_variants.push(create_jpeg_variant(&image, preset)?);
        }

        let full_res_variant = create_webp_variant(&image)?;

        Ok(ImageDerivatives {
            thumbnails: vec![thumbnail_variant],
            web_variants,
            full_res: full_res_variant,
        })
    })
    .await
    .map_err(|join_err| -> DynError { Box::new(join_err) })?
}

fn create_webp_lossy_variant(image: &DynamicImage, quality: u8) -> DynResult<ImageVariant> {
    use std::env;

    let (width, height) = image.dimensions();

    // Create temporary files for FFmpeg processing
    let temp_dir = env::temp_dir();
    let temp_id = uuid::Uuid::new_v4();
    let temp_input = temp_dir.join(format!("webp_input_{}.png", temp_id));
    let temp_output = temp_dir.join(format!("webp_output_{}.webp", temp_id));

    // Save image as PNG for FFmpeg input
    image.save(&temp_input)?;

    // Use FFmpeg to create lossy WebP with proper quality control
    let ffmpeg_path = Path::new("ffmpeg"); // Use system FFmpeg
    let result = ffmpeg_encode_webp_lossy(ffmpeg_path, &temp_input, &temp_output, quality);

    // Clean up input file
    let _ = std::fs::remove_file(&temp_input);

    // Handle FFmpeg result
    result?;

    // Read the encoded WebP bytes
    let bytes = std::fs::read(&temp_output)?;

    // Clean up output file
    let _ = std::fs::remove_file(&temp_output);

    Ok(ImageVariant {
        label: format!("webp-q{}", quality),
        width,
        height,
        bytes,
        extension: "webp",
        mime: "image/webp",
    })
}

fn ffmpeg_encode_webp_lossy(ffmpeg_path: &Path, input: &Path, output: &Path, quality: u8) -> DynResult<()> {
    // WebP quality: 0-100, where higher is better quality
    let args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().into_owned(),
        "-c:v".to_string(),
        "libwebp".to_string(),
        "-quality".to_string(),
        quality.to_string(),
        "-compression_level".to_string(),
        "4".to_string(), // Balanced encoding speed/compression
        output.to_string_lossy().into_owned(),
    ];
    run_ffmpeg(ffmpeg_path, &args)
}

fn ffmpeg_encode_avif(ffmpeg_path: &Path, input: &Path, output: &Path, quality: u8) -> DynResult<()> {
    // Map 0-100 quality to CRF where lower is better; typical AVIF uses 18-35 range.
    let crf = (100u8.saturating_sub(quality) as u32 * 35 / 100).max(18);
    let args = vec![
        "-y".to_string(),
        "-i".to_string(),
        input.to_string_lossy().into_owned(),
        "-frames:v".to_string(),
        "1".to_string(),
        "-c:v".to_string(),
        "libaom-av1".to_string(),
        "-still_picture".to_string(),
        "1".to_string(),
        "-crf".to_string(),
        crf.to_string(),
        output.to_string_lossy().into_owned(),
    ];
    run_ffmpeg(ffmpeg_path, &args)
}

async fn generate_video_derivatives(
    ffmpeg_path: PathBuf,
    presets: Vec<VideoPreset>,
    original_path: PathBuf,
    storage_dir: PathBuf,
    derivative_stem: String,
) -> DynResult<DerivativeArtifacts> {
    let poster_dir = storage_dir.join("posters");
    let storage_for_task = storage_dir.clone();
    task::spawn_blocking(move || {
        process_video_derivatives(
            ffmpeg_path,
            presets,
            original_path,
            storage_for_task,
            derivative_stem,
            poster_dir,
        )
    })
    .await
    .map_err(|join_err| -> DynError { Box::new(join_err) })?
}

async fn generate_audio_derivatives(
    ffmpeg_path: PathBuf,
    presets: Vec<AudioPreset>,
    original_path: PathBuf,
    storage_dir: PathBuf,
    derivative_stem: String,
) -> DynResult<DerivativeArtifacts> {
    let waveform_dir = storage_dir.join("waveforms");
    let storage_for_task = storage_dir.clone();
    task::spawn_blocking(move || {
        process_audio_derivatives(
            ffmpeg_path,
            presets,
            original_path,
            storage_for_task,
            derivative_stem,
            waveform_dir,
        )
    })
    .await
    .map_err(|join_err| -> DynError { Box::new(join_err) })?
}

fn resize_within_bounds(image: &DynamicImage, preset: &ResizePreset) -> DynamicImage {
    let (width, height) = image.dimensions();
    if width <= preset.max_width && height <= preset.max_height {
        return image.clone();
    }

    let width_ratio = preset.max_width as f32 / width as f32;
    let height_ratio = preset.max_height as f32 / height as f32;
    let ratio = width_ratio.min(height_ratio);

    let new_width = (width as f32 * ratio).round().max(1.0) as u32;
    let new_height = (height as f32 * ratio).round().max(1.0) as u32;

    image.resize(new_width, new_height, FilterType::Lanczos3)
}

fn create_png_variant(image: &DynamicImage, preset: &ResizePreset) -> DynResult<ImageVariant> {
    let resized = resize_within_bounds(image, preset);
    let rgba = resized.to_rgba8();
    let (width, height) = rgba.dimensions();
    let mut buffer = Cursor::new(Vec::new());
    PngEncoder::new(&mut buffer).write_image(
        rgba.as_raw(),
        width,
        height,
        ColorType::Rgba8.into(),
    )?;

    Ok(ImageVariant {
        label: preset.label.clone(),
        width,
        height,
        bytes: buffer.into_inner(),
        extension: "png",
        mime: "image/png",
    })
}

fn create_jpeg_variant(image: &DynamicImage, preset: &ResizePreset) -> DynResult<ImageVariant> {
    let resized = resize_within_bounds(image, preset);
    let rgb = resized.to_rgb8();
    let (width, height) = rgb.dimensions();
    let mut buffer = Cursor::new(Vec::new());
    {
        let mut encoder = JpegEncoder::new_with_quality(&mut buffer, preset.quality);
        encoder.encode(rgb.as_raw(), width, height, ColorType::Rgb8.into())?;
    }

    Ok(ImageVariant {
        label: preset.label.clone(),
        width,
        height,
        bytes: buffer.into_inner(),
        extension: "jpg",
        mime: "image/jpeg",
    })
}

fn create_webp_variant(image: &DynamicImage) -> DynResult<ImageVariant> {
    let rgba = image.to_rgba8();
    let (width, height) = rgba.dimensions();
    let mut buffer = Cursor::new(Vec::new());
    WebPEncoder::new_lossless(&mut buffer).write_image(
        rgba.as_raw(),
        width,
        height,
        ColorType::Rgba8.into(),
    )?;

    Ok(ImageVariant {
        label: "webp-lossless".to_string(),
        width,
        height,
        bytes: buffer.into_inner(),
        extension: "webp",
        mime: "image/webp",
    })
}

fn run_ffmpeg(ffmpeg_path: &Path, args: &[String]) -> DynResult<()> {
    let status = match Command::new(ffmpeg_path).args(args).status() {
        Ok(status) => status,
        Err(err) => {
            if err.kind() == ErrorKind::NotFound {
                return Err(std::io::Error::new(
                    ErrorKind::NotFound,
                    format!("ffmpeg binary not found at '{}'", ffmpeg_path.display()),
                )
                .into());
            }

            return Err(std::io::Error::new(
                ErrorKind::Other,
                format!("failed to spawn ffmpeg: {err}"),
            )
            .into());
        }
    };
    if status.success() {
        Ok(())
    } else {
        Err(std::io::Error::new(
            ErrorKind::Other,
            format!(
                "ffmpeg exited with status {status} while running {:?}",
                args
            ),
        )
        .into())
    }
}

fn process_video_derivatives(
    ffmpeg_path: PathBuf,
    presets: Vec<VideoPreset>,
    original_path: PathBuf,
    storage_dir: PathBuf,
    derivative_stem: String,
    poster_dir: PathBuf,
) -> DynResult<DerivativeArtifacts> {
    let mut produced = Vec::new();
    let mut created_paths = Vec::new();

    std::fs::create_dir_all(&poster_dir)?;
    let poster_path = poster_dir.join(format!("poster-{}.jpg", derivative_stem));
    let poster_args = vec![
        "-y".into(),
        "-ss".into(),
        "00:00:01".into(),
        "-i".into(),
        original_path.display().to_string(),
        "-frames:v".into(),
        "1".into(),
        "-vf".into(),
        "scale=640:-2".into(),
        "-q:v".into(),
        "2".into(),
        poster_path.display().to_string(),
    ];
    if let Err(err) = run_ffmpeg(&ffmpeg_path, &poster_args) {
        let _ = std::fs::remove_file(&poster_path);
        return Err(err);
    }

    let poster_image = ImageReader::open(&poster_path)?.decode()?;
    let (poster_width, poster_height) = poster_image.dimensions();
    let poster_string = poster_path.to_string_lossy().into_owned();
    created_paths.push(poster_path);
    produced.push(StoredVariant {
        kind: "video_poster".to_string(),
        label: "poster".to_string(),
        filepath: poster_string,
        width: poster_width,
        height: poster_height,
        mime: "image/jpeg".to_string(),
    });

    if !presets.is_empty() {
        let variants_root = storage_dir.join("video");
        std::fs::create_dir_all(&variants_root)?;

        for preset in presets {
            let variant_dir = variants_root.join(&preset.label);
            std::fs::create_dir_all(&variant_dir)?;
            let output_path = variant_dir.join(format!("{}-{}.mp4", preset.label, derivative_stem));
            let mut args = Vec::<String>::new();
            args.push("-y".into());
            args.push("-i".into());
            args.push(original_path.display().to_string());
            args.push("-vf".into());
            args.push(format!("scale={}:-2", preset.width));
            args.extend([
                "-c:v".to_string(),
                "libx264".to_string(),
                "-preset".to_string(),
                "veryfast".to_string(),
                "-crf".to_string(),
                preset.crf.to_string(),
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                format!("{}k", preset.audio_bitrate_kbps),
                "-movflags".to_string(),
                "+faststart".to_string(),
                output_path.display().to_string(),
            ]);

            if let Err(err) = run_ffmpeg(&ffmpeg_path, &args) {
                let _ = std::fs::remove_file(&output_path);
                return Err(err);
            }

            let path_string = output_path.to_string_lossy().into_owned();
            created_paths.push(output_path);
            produced.push(StoredVariant {
                kind: "video_transcode".to_string(),
                label: preset.label.clone(),
                filepath: path_string,
                width: preset.width,
                height: preset.max_height,
                mime: "video/mp4".to_string(),
            });
        }
    }

    Ok(DerivativeArtifacts {
        variants: produced,
        created_paths,
    })
}

fn process_audio_derivatives(
    ffmpeg_path: PathBuf,
    presets: Vec<AudioPreset>,
    original_path: PathBuf,
    storage_dir: PathBuf,
    derivative_stem: String,
    waveform_dir: PathBuf,
) -> DynResult<DerivativeArtifacts> {
    let mut produced = Vec::new();
    let mut created_paths = Vec::new();

    std::fs::create_dir_all(&waveform_dir)?;
    let waveform_path = waveform_dir.join(format!("waveform-{}.png", derivative_stem));
    let waveform_args = vec![
        "-y".into(),
        "-i".into(),
        original_path.display().to_string(),
        "-filter_complex".into(),
        "showwavespic=s=1200x300".into(),
        "-frames:v".into(),
        "1".into(),
        waveform_path.display().to_string(),
    ];
    if let Err(err) = run_ffmpeg(&ffmpeg_path, &waveform_args) {
        let _ = std::fs::remove_file(&waveform_path);
        return Err(err);
    }

    let waveform_string = waveform_path.to_string_lossy().into_owned();
    created_paths.push(waveform_path);
    produced.push(StoredVariant {
        kind: "audio_waveform".to_string(),
        label: "waveform".to_string(),
        filepath: waveform_string,
        width: 1200,
        height: 300,
        mime: "image/png".to_string(),
    });

    if !presets.is_empty() {
        let variants_root = storage_dir.join("audio");
        std::fs::create_dir_all(&variants_root)?;

        for preset in presets {
            let variant_dir = variants_root.join(&preset.label);
            std::fs::create_dir_all(&variant_dir)?;
            let output_path = variant_dir.join(format!("{}-{}.m4a", preset.label, derivative_stem));
            let mut args = Vec::<String>::new();
            args.extend(["-y", "-i"].iter().map(|s| s.to_string()));
            args.push(original_path.display().to_string());
            args.extend([
                "-c:a".to_string(),
                "aac".to_string(),
                "-b:a".to_string(),
                format!("{}k", preset.bitrate_kbps),
                output_path.display().to_string(),
            ]);

            if let Err(err) = run_ffmpeg(&ffmpeg_path, &args) {
                let _ = std::fs::remove_file(&output_path);
                return Err(err);
            }

            let path_string = output_path.to_string_lossy().into_owned();
            created_paths.push(output_path);
            produced.push(StoredVariant {
                kind: "audio_transcode".to_string(),
                label: preset.label.clone(),
                filepath: path_string,
                width: 0,
                height: 0,
                mime: "audio/mp4".to_string(),
            });
        }
    }

    Ok(DerivativeArtifacts {
        variants: produced,
        created_paths,
    })
}

fn is_compressible(mime: Option<&Mime>) -> bool {
    match mime {
        Some(m) => match m.type_().as_str() {
            "text" => true,
            "application" => matches!(
                m.subtype().as_str(),
                "javascript"
                    | "json"
                    | "xml"
                    | "xhtml+xml"
                    | "wasm"
                    | "rss"
                    | "atom+xml"
                    | "x-www-form-urlencoded"
                    | "graphql"
            ),
            _ => false,
        },
        None => false,
    }
}

async fn generate_precompressed_variants(path: PathBuf) -> DynResult<PrecompressedPaths> {
    task::spawn_blocking(move || -> DynResult<PrecompressedPaths> {
        let data = std::fs::read(&path)?;
        let file_name = path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| std::io::Error::new(ErrorKind::InvalidInput, "invalid filename"))?;

        let brotli_path = path.with_file_name(format!("{file_name}.br"));
        let gzip_path = path.with_file_name(format!("{file_name}.gz"));

        // Brotli
        let brotli_bytes = {
            let mut writer = Vec::new();
            {
                let mut compressor = brotli::CompressorWriter::new(&mut writer, 4096, 5, 22);
                compressor.write_all(&data)?;
            }
            writer
        };
        std::fs::write(&brotli_path, &brotli_bytes)?;

        // Gzip
        let gzip_bytes = {
            let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
            encoder.write_all(&data)?;
            encoder.finish()?
        };
        std::fs::write(&gzip_path, &gzip_bytes)?;

        Ok(PrecompressedPaths {
            brotli: Some(brotli_path),
            gzip: Some(gzip_path),
        })
    })
    .await
    .map_err(|join_err| -> DynError { Box::new(join_err) })?
}

async fn find_existing_file_by_checksum(
    pool: &Pool<ConnectionManager<PgConnection>>,
    checksum: &str,
) -> Result<Option<File>, String> {
    let pool = pool.clone();
    let checksum_owned = checksum.to_string();
    web::block(move || {
        let mut conn = pool
            .get()
            .map_err(|e| format!("Error getting DB connection: {e}"))?;
        files::table
            .filter(files::checksum.eq(checksum_owned))
            .select(File::as_select())
            .first::<File>(&mut conn)
            .optional()
            .map_err(|e| format!("Error querying duplicates: {e}"))
    })
    .await
    .map_err(|_| "Blocking error querying duplicates".to_string())?
}

fn compute_remote_key(config: &AppConfig, path: &Path) -> String {
    path.strip_prefix(config.uploads_root())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| {
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        })
}

async fn select_precompressed_variant(
    req: &HttpRequest,
    original_path: &Path,
) -> Option<(PathBuf, ContentEncoding)> {
    let header = req
        .headers()
        .get(actix_web::http::header::ACCEPT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");

    let mut encodings: Vec<&str> = header
        .split(',')
        .map(|part| part.trim().split(';').next().unwrap_or("").trim())
        .collect();
    encodings.retain(|enc| !enc.is_empty());

    let candidates = [
        ("br", ContentEncoding::Brotli, ".br"),
        ("gzip", ContentEncoding::Gzip, ".gz"),
    ];

    for (encoding, header_value, suffix) in candidates {
        if encodings.iter().any(|enc| *enc == encoding) {
            let candidate_path = original_path.with_file_name(format!(
                "{}{suffix}",
                original_path.file_name().unwrap().to_string_lossy()
            ));
            if fs::try_exists(&candidate_path).await.unwrap_or(false) {
                return Some((candidate_path, header_value));
            }
        }
    }

    None
}

async fn remove_path_if_exists(path: &Path) {
    if let Err(err) = fs::remove_file(path).await {
        if err.kind() != ErrorKind::NotFound {
            warn!("Failed to remove file {:?}: {}", path, err);
        }
    }
}

#[allow(clippy::unused_async)]
async fn spawn_object_storage_upload(
    storage: Arc<ObjectStorageConfig>,
    job: ObjectUploadJob,
) -> DynResult<()> {
    if let Some(queue_dir) = job.queue_dir.clone() {
        if let Err(err) = fs::create_dir_all(&queue_dir).await {
            warn!(
                error = %err,
                path = %queue_dir.display(),
                "Failed to create object storage queue directory"
            );
            return Ok(());
        }

        let job_id = Uuid::new_v4();
        let payload = json!({
            "bucket": storage.bucket(),
            "endpoint": storage.endpoint.as_deref(),
            "region": storage.region.as_deref(),
            "prefix": storage.prefix.as_deref(),
            "access_key": storage.access_key.as_deref(),
            "checksum": job.checksum,
            "remote_key": job.remote_key,
            "local_path": job.local_path.display().to_string(),
            "queued_at": Utc::now().to_rfc3339(),
        });

        match serde_json::to_vec_pretty(&payload) {
            Ok(bytes) => {
                let temp_path = queue_dir.join(format!("{job_id}.json.part"));
                let final_path = queue_dir.join(format!("{job_id}.json"));
                if let Err(err) = fs::write(&temp_path, bytes).await {
                    warn!(error = %err, path = %temp_path.display(), "Failed to write queued job file");
                } else if let Err(err) = fs::rename(&temp_path, &final_path).await {
                    warn!(error = %err, path = %final_path.display(), "Failed to finalise queued job file");
                } else {
                    info!(path = %final_path.display(), "Queued object storage upload job");
                }
            }
            Err(err) => {
                warn!(error = %err, "Failed to serialise object storage job payload");
            }
        }

        return Ok(());
    }

    info!(
        bucket = storage.bucket(),
        endpoint = storage.endpoint.as_deref().unwrap_or_default(),
        region = storage.region.as_deref().unwrap_or_default(),
        prefix = storage.prefix.as_deref().unwrap_or_default(),
        access_key = storage.access_key.as_deref().unwrap_or_default(),
        has_secret = storage.secret_key.as_ref().map(|_| true).unwrap_or(false),
        key = %job.remote_key,
        path = %job.local_path.display(),
        checksum = %job.checksum,
        "object storage upload hook invoked"
    );
    // Placeholder: integrate with actual object storage client here.
    Ok(())
}

#[derive(Serialize)]
struct UploadSummary {
    inserted: Vec<File>,
    deduplicated: Vec<File>,
    errors: Vec<String>,
    variants: Vec<VariantSummary>,
}

#[derive(Deserialize)]
pub struct FileListQuery {
    mine: Option<bool>,
}

#[derive(Serialize)]
struct FileSummary {
    id: i32,
    filename: String,
    uploaded_at: chrono::DateTime<Utc>,
    visibility: i16,
    thumbnail_filepath: Option<String>,
    web_optimized_filepath: Option<String>,
    compressed_filepath: Option<String>,
}

#[derive(Serialize)]
struct VariantSummary {
    file_id: i32,
    kind: String,
    label: String,
    filepath: String,
    width: u32,
    height: u32,
    mime: String,
}

#[derive(Deserialize)]
pub struct CreateShortLinkRequest {
    variant_label: Option<String>,
    variant_id: Option<i32>,
    expires_in_seconds: Option<u64>,
}

#[derive(Serialize)]
struct ShortLinkResponse {
    slug: String,
    url: String,
    target_kind: String,
    target_label: Option<String>,
    expires_at: Option<chrono::DateTime<Utc>>,
}

#[derive(Deserialize)]
pub struct UpdateFileRequest {
    filename: Option<String>,
    visibility: Option<i16>,
}

#[derive(AsChangeset, Default, Clone)]
#[diesel(table_name = files)]
struct FileChanges<'a> {
    filename: Option<&'a str>,
    visibility: Option<i16>,
}

#[derive(Serialize)]
struct CleanupReport {
    removed_variant_records: usize,
    removed_expired_short_links: usize,
}

#[instrument(skip(query, payload, pool, config, notification_service, job_processor))]
pub async fn upload_file(
    req: HttpRequest,
    query: web::Query<UploadQuery>,
    mut payload: Multipart,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    notification_service: web::Data<NotificationService>,
    job_processor: web::Data<JobProcessor>,
) -> impl Responder {
    // Support both authenticated and anonymous uploads
    // Anonymous uploads will have owner_id = None and default to private visibility
    let owner_id = auth_user_id(&req);

    if config.storage_nodes.is_empty() {
        error!("No storage nodes configured");
        return HttpResponse::InternalServerError().body("Storage not configured");
    }

    let mut pending_uploads = Vec::new();
    let mut deduplicated_records = Vec::new();
    let mut errors = Vec::new();

    while let Some(Ok(mut field)) = payload.next().await {
        let content_disposition = field.content_disposition().cloned().unwrap();
        let filename = content_disposition.get_filename().map(sanitize_filename).unwrap_or_else(|| Uuid::new_v4().to_string());
        let mime_type = field.content_type().cloned();

        let mut hasher = Sha256::new();
        let mut file_bytes = Vec::new();
        let max_size = config.max_upload_bytes();

        while let Some(chunk) = field.next().await {
            match chunk {
                Ok(data) => {
                    // Check if adding this chunk would exceed the limit
                    if file_bytes.len() + data.len() > max_size {
                        errors.push(format!("File '{}' exceeds maximum size of {} bytes", filename, max_size));
                        break;
                    }
                    hasher.update(&data);
                    file_bytes.extend_from_slice(&data);
                }
                Err(e) => {
                    errors.push(format!("Error reading chunk for file '{}': {}", filename, e));
                    break;
                }
            }
        }

        // Skip this file if it was too large
        if file_bytes.len() > max_size {
            continue;
        }

        let checksum = format!("{:x}", hasher.finalize());

        if let Ok(Some(existing)) = find_existing_file_by_checksum(&pool, &checksum).await {
            deduplicated_records.push(existing);
            continue;
        }

        let storage_node = config.storage_nodes.get(rand::random::<usize>() % config.storage_nodes.len()).unwrap();
        let upload_url = format!("{}/chunks/{}", storage_node, checksum);

        let client = reqwest::Client::new();
        let res = client.put(&upload_url).body(file_bytes).send().await;

        match res {
            Ok(response) if response.status().is_success() => {
                let new_file = NewFile {
                    filename,
                    filepath: checksum.clone(), // Filepath is now the checksum
                    checksum: checksum.clone(),
                    thumbnail_filepath: None, // These will be handled by a separate processing service
                    web_optimized_filepath: None,
                    compressed_filepath: None,
                    owner_user_id: owner_id,
                    visibility: if owner_id.is_some() { 1 } else { 0 }, // Unlisted for authenticated, private for anonymous
                };
                pending_uploads.push((new_file, storage_node.clone(), mime_type));
            }
            Ok(response) => {
                let status = response.status();
                let text = response.text().await.unwrap_or_default();
                errors.push(format!("Storage node upload failed with status {}: {}", status, text));
            }
            Err(e) => {
                errors.push(format!("Failed to contact storage node: {}", e));
            }
        }
    }

    let mut inserted_files = Vec::new();
    for (new_file, storage_node_url, mime_type) in pending_uploads {
        let mut conn = match pool.get() {
            Ok(c) => c,
            Err(e) => {
                errors.push(format!("Could not get DB connection: {}", e));
                continue;
            }
        };

        let storage_node_url_clone = storage_node_url.clone();
        let inserted_file: Result<File, _> = web::block(move || {
            conn.transaction(|c| {
                let file = diesel::insert_into(files::table)
                    .values(&new_file)
                    .get_result::<File>(c)?;

                let new_location = NewFileLocation {
                    file_checksum: &file.checksum,
                    storage_node_url: &storage_node_url_clone,
                };

                diesel::insert_into(crate::schema::file_locations::table)
                    .values(&new_location)
                    .execute(c)?;

                Ok(file)
            })
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

        match inserted_file {
            Ok(file) => {
                let checksum = file.checksum.clone();
                let storage_node = storage_node_url.clone();
                let file_clone = file.clone();
                let job_processor_clone = job_processor.clone();
                let notification_service_clone = notification_service.clone();

                tokio::spawn(async move {
                    notification_service_clone.publish(notification::Event::FileUploaded { checksum, storage_node }).await;

                    if let Some(mime) = mime_type {
                        if mime.type_() == "image" {
                            job_processor_clone.submit(Job::ProcessImage { file: file_clone }).await;
                        }
                    }
                });
                inserted_files.push(file);
            }
            Err(e) => {
                errors.push(format!("Failed to insert file metadata: {}", e));
            }
        }
    }

    HttpResponse::Ok().json(json!({
        "inserted": inserted_files,
        "deduplicated": deduplicated_records,
        "errors": errors,
    }))
}

pub async fn list_files(
    req: HttpRequest,
    query: web::Query<FileListQuery>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
) -> impl Responder {
    let params = query.into_inner();
    let mine = params.mine.unwrap_or(false);

    if mine {
        let Some(user_id) = auth_user_id(&req) else {
            return HttpResponse::Unauthorized().finish();
        };
        let pool_clone = pool.clone();
        let result = web::block(move || {
            let mut conn = pool_clone.get().map_err(|e| e.to_string())?;
            let files = files::table
                .filter(files::owner_user_id.eq(Some(user_id)))
                .order(files::uploaded_at.desc())
                .select(File::as_select())
                .load::<File>(&mut conn)
                .map_err(|e| e.to_string())?;
            Ok::<Vec<File>, String>(files)
        })
        .await;

        match result {
            Ok(Ok(records)) => {
                let summaries: Vec<FileSummary> = records
                    .into_iter()
                    .map(|file| FileSummary {
                        id: file.id,
                        filename: file.filename,
                        uploaded_at: file.uploaded_at,
                        visibility: file.visibility,
                        thumbnail_filepath: file.thumbnail_filepath,
                        web_optimized_filepath: file.web_optimized_filepath,
                        compressed_filepath: file.compressed_filepath,
                    })
                    .collect();
                HttpResponse::Ok().json(summaries)
            }
            Ok(Err(message)) => HttpResponse::InternalServerError().body(message),
            Err(_) => HttpResponse::InternalServerError().body("Blocking error listing files"),
        }
    } else {
        HttpResponse::BadRequest().body("Specify mine=1 to list your files")
    }
}



#[instrument(skip(pool, config, req))]
pub async fn internal_get_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    req: HttpRequest,
) -> impl Responder {
    // Authenticate the request from the edge server
    let admin_token = match config.admin_token() {
        Some(token) => token,
        None => {
            error!("internal_get_file: ADMIN_TOKEN is not set on the origin server.");
            return HttpResponse::InternalServerError().finish();
        }
    };

    let auth_header = req.headers().get("Authorization").and_then(|h| h.to_str().ok());
    if auth_header != Some(&format!("Bearer {}", admin_token)) {
        warn!("internal_get_file: Invalid or missing token from edge server.");
        return HttpResponse::Unauthorized().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("internal_get_file: Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    // Get storage locations for this file
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("internal_get_file: Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let locations: Result<Vec<FileLocation>, _> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

    let locations = match locations {
        Ok(locs) if !locs.is_empty() => locs,
        _ => {
            error!("internal_get_file: No storage locations found for file checksum: {}", file_record.checksum);
            return HttpResponse::NotFound().body("File not found on any storage node");
        }
    };

    // Fetch from a random storage node and stream to client
    let location = locations.get(rand::random::<usize>() % locations.len()).unwrap();
    let storage_url = format!("{}/chunks/{}", location.storage_node_url, file_record.checksum);

    let client = reqwest::Client::new();
    match client.get(&storage_url).send().await {
        Ok(response) if response.status().is_success() => {
            let mut http_response = HttpResponse::Ok();

            // Forward content-type if available
            if let Some(content_type) = response.headers().get("content-type") {
                http_response.insert_header(("content-type", content_type.clone()));
            }

            // Convert reqwest response to actix-web body
            use futures_util::TryStreamExt;
            let stream = response.bytes_stream().map_err(|e| {
                std::io::Error::new(std::io::ErrorKind::Other, e)
            });
            http_response.streaming(stream)
        }
        Ok(response) => {
            error!("internal_get_file: Storage node returned status {}", response.status());
            HttpResponse::BadGateway().body("Failed to fetch from storage node")
        }
        Err(e) => {
            error!("internal_get_file: Failed to contact storage node: {}", e);
            HttpResponse::BadGateway().body("Failed to contact storage node")
        }
    }
}


#[instrument(skip(pool, auth))]
pub async fn download_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    auth: Option<UserAuth>,
) -> impl Responder {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    let user_id = auth.map(|u| u.0);
    if !can_read_file(&file_record, user_id) {
        return HttpResponse::Forbidden().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let locations: Result<Vec<FileLocation>, _> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res.map_err(|e: DieselError| e.to_string()));

    match locations {
        Ok(locs) if !locs.is_empty() => {
            let location = locs.get(rand::random::<usize>() % locs.len()).unwrap();
            let redirect_url = format!("{}/chunks/{}", location.storage_node_url, file_record.checksum);
            HttpResponse::Found()
                .append_header(("Location", redirect_url))
                .finish()
        }
        _ => {
            error!("No storage locations found for file checksum: {}", file_record.checksum);
            HttpResponse::NotFound().body("File not found on any storage node")
        }
    }
}


pub async fn update_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    auth: UserAuth,
    payload: web::Json<UpdateFileRequest>,
) -> impl Responder {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    if !is_owner(&file_record, Some(auth.0)) {
        return HttpResponse::Forbidden().finish();
    }

    let filename_to_update = payload.filename.clone();
    let visibility_to_update = payload.visibility;

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let config_clone = config.clone();
    let file_record_clone = file_record.clone();
    let visibility_changed = visibility_to_update.is_some();
    match web::block(move || {
        let mut changes = FileChanges::default();
        if let Some(ref filename) = filename_to_update {
            changes.filename = Some(filename.as_str());
        }
        if let Some(visibility) = visibility_to_update {
            changes.visibility = Some(visibility);
        }

        diesel::update(files::table.find(file_id))
            .set(&changes)
            .execute(&mut conn)
    })
    .await
    {
        Ok(_) => {
            // If visibility changed, invalidate edge caches
            if visibility_changed {
                tokio::spawn(async move {
                    invalidate_edge_caches(&config_clone, &file_record_clone.filepath).await;
                    if let Some(thumb) = &file_record_clone.thumbnail_filepath {
                        invalidate_edge_caches(&config_clone, thumb).await;
                    }
                    if let Some(web) = &file_record_clone.web_optimized_filepath {
                        invalidate_edge_caches(&config_clone, web).await;
                    }
                    if let Some(comp) = &file_record_clone.compressed_filepath {
                        invalidate_edge_caches(&config_clone, comp).await;
                    }
                });
            }
            HttpResponse::Ok().finish()
        }
        Err(_) => HttpResponse::InternalServerError().finish(),
    }
}

pub async fn list_variants(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
) -> impl Responder {
    let id = *file_id;
    let pool_clone = pool.clone();

    let result = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        let file_exists = files::table
            .filter(files::id.eq(id))
            .select(files::id)
            .first::<i32>(&mut conn)
            .optional()
            .map_err(|e| e.to_string())?;

        if file_exists.is_none() {
            return Ok::<(bool, Vec<ImageVariantRecord>), String>((false, Vec::new()));
        }

        let variants = image_variants::table
            .filter(image_variants::file_id.eq(id))
            .order(image_variants::created_at.asc())
            .select(ImageVariantRecord::as_select())
            .load::<ImageVariantRecord>(&mut conn)
            .map_err(|e| e.to_string())?;

        Ok((true, variants))
    })
    .await;

    match result {
        Ok(Ok((exists, variants))) => {
            if !exists {
                HttpResponse::NotFound().finish()
            } else {
                let summaries: Vec<VariantSummary> = variants
                    .into_iter()
                    .map(|variant| VariantSummary {
                        file_id: variant.file_id,
                        kind: variant.kind,
                        label: variant.label,
                        filepath: variant.filepath,
                        width: variant.width as u32,
                        height: variant.height as u32,
                        mime: variant.mime,
                    })
                    .collect();
                HttpResponse::Ok().json(summaries)
            }
        }
        Ok(Err(message)) => HttpResponse::InternalServerError().body(message),
        Err(_) => HttpResponse::InternalServerError().body("Blocking error retrieving variants"),
    }
}

#[derive(Deserialize)]
pub struct ResolveQuery {
    format: Option<String>,
    size: Option<String>,
}

pub async fn resolve_best_variant(
    req: HttpRequest,
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    query: web::Query<ResolveQuery>,
) -> impl Responder {
    let id = *file_id;
    let accept = req
        .headers()
        .get(actix_web::http::header::ACCEPT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();

    let prefer_format = query
        .format
        .as_ref()
        .map(|s| s.as_str())
        .unwrap_or("");
    let prefer_size = query
        .size
        .as_ref()
        .map(|s| s.as_str())
        .unwrap_or("web");

    let pool2 = pool.clone();
    let result = web::block(move || {
        let mut conn = pool2.get().map_err(|e| e.to_string())?;
        let variants = image_variants::table
            .filter(image_variants::file_id.eq(id))
            .select(ImageVariantRecord::as_select())
            .load::<ImageVariantRecord>(&mut conn)
            .map_err(|e| e.to_string())?;
        Ok::<Vec<ImageVariantRecord>, String>(variants)
    })
    .await;

    let Ok(Ok(variants)) = result else {
        return HttpResponse::InternalServerError().body("Error loading variants");
    };

    // Load file for visibility
    let pool3 = pool.clone();
    let file_fetch = web::block(move || {
        let mut conn = pool3.get().map_err(|e| e.to_string())?;
        files::table.find(id).select(File::as_select()).first::<File>(&mut conn).map_err(|e| e.to_string())
    }).await;
    let Ok(Ok(file)) = file_fetch else { return HttpResponse::NotFound().finish() };
    let user_id = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|hv| hv.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .and_then(|t| crate::auth::verify_access(t).ok())
        .map(|c| c.sub);
    if !can_read_file(&file, user_id) { return HttpResponse::Forbidden().finish(); }

    let mut candidates = variants;
    // size filtering
    candidates.retain(|v| match prefer_size {
        "thumbnail" => v.kind == "thumbnail",
        "web" => v.kind == "web",
        "full" => v.kind == "full",
        _ => true,
    });

    // format preference or Accept negotiation
    let pick = |mime: &str| candidates.iter().find(|v| v.mime == mime);
    let chosen = if matches!(prefer_format, "avif" | "webp" | "jpeg" | "png") {
        match prefer_format {
            "avif" => pick("image/avif"),
            "webp" => pick("image/webp"),
            "jpeg" => pick("image/jpeg"),
            "png" => pick("image/png"),
            _ => None,
        }
    } else {
        if accept.contains("image/avif") {
            pick("image/avif")
        } else if accept.contains("image/webp") {
            pick("image/webp")
        } else if accept.contains("image/jpeg") {
            pick("image/jpeg")
        } else if accept.contains("image/png") {
            pick("image/png")
        } else {
            candidates.first()
        }
    };

    if let Some(v) = chosen {
        return HttpResponse::Ok().json(VariantSummary {
            file_id: v.file_id,
            kind: v.kind.clone(),
            label: v.label.clone(),
            filepath: v.filepath.clone(),
            width: v.width as u32,
            height: v.height as u32,
            mime: v.mime.clone(),
        });
    }

    HttpResponse::NotFound().body("No matching variant")
}

pub async fn create_short_link(
    req: HttpRequest,
    file_id: web::Path<i32>,
    payload: web::Json<CreateShortLinkRequest>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
) -> impl Responder {
    // Owner-only (replaces admin-only behavior)
    let user_id = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|hv| hv.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .and_then(|t| crate::auth::verify_access(t).ok())
        .map(|c| c.sub);

    let request = payload.into_inner();
    let id = *file_id;
    let pool_clone = pool.clone();

    let expires_at = request
        .expires_in_seconds
        .map(|seconds| Utc::now() + ChronoDuration::seconds(seconds as i64));

    let result = web::block(
        move || -> Result<(ShortLink, Option<ImageVariantRecord>), String> {
            use diesel::prelude::*;

            let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

            let file = files::table
                .filter(files::id.eq(id))
                .select(File::as_select())
                .first::<File>(&mut conn)
                .optional()
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "NOT_FOUND".to_string())?;

            if !is_owner(&file, user_id) { return Err("FORBIDDEN".into()); }

            let target_variant = if let Some(variant_id) = request.variant_id {
                let variant = image_variants::table
                    .filter(image_variants::id.eq(variant_id))
                    .filter(image_variants::file_id.eq(id))
                    .select(ImageVariantRecord::as_select())
                    .first::<ImageVariantRecord>(&mut conn)
                    .optional()
                    .map_err(|e| e.to_string())?;
                variant
            } else if let Some(label) = request.variant_label.as_ref() {
                let variant = image_variants::table
                    .filter(image_variants::file_id.eq(id))
                    .filter(image_variants::label.eq(label))
                    .select(ImageVariantRecord::as_select())
                    .first::<ImageVariantRecord>(&mut conn)
                    .optional()
                    .map_err(|e| e.to_string())?;
                variant
            } else {
                None
            };

            if (request.variant_id.is_some() || request.variant_label.is_some())
                && target_variant.is_none()
            {
                return Err("VARIANT_NOT_FOUND".into());
            }

            let mut slug = generate_slug();
            let mut attempts = 0;
            let inserted_link;
            let target_variant_id = target_variant.as_ref().map(|variant| variant.id);

            loop {
                let new_link = NewShortLink {
                    slug: slug.clone(),
                    file_id: Some(file.id),
                    variant_id: target_variant_id,
                    expires_at,
                };

                match diesel::insert_into(short_links::table)
                    .values(&new_link)
                    .returning(ShortLink::as_select())
                    .get_result::<ShortLink>(&mut conn)
                {
                    Ok(link) => {
                        inserted_link = link;
                        break;
                    }
                    Err(diesel::result::Error::DatabaseError(
                        diesel::result::DatabaseErrorKind::UniqueViolation,
                        _,
                    )) => {
                        attempts += 1;
                        if attempts > 5 {
                            return Err("CONFLICT".into());
                        }
                        slug = generate_slug();
                    }
                    Err(e) => return Err(e.to_string()),
                };
            }

            Ok((inserted_link, target_variant))
        },
    )
    .await;

    match result {
        Ok(Ok((short_link, variant))) => {
            let base = config
                .public_base_url()
                .map(|base| base.trim_end_matches('/').to_string());
            let url = match base {
                Some(base) if !base.is_empty() => format!("{}/s/{}", base, short_link.slug),
                _ => format!("/s/{}", short_link.slug),
            };

            let response = ShortLinkResponse {
                slug: short_link.slug.clone(),
                url,
                target_kind: if variant.is_some() { "variant" } else { "file" }.to_string(),
                target_label: variant.as_ref().map(|v| v.label.clone()),
                expires_at: short_link.expires_at,
            };

            HttpResponse::Ok().json(response)
        }
        Ok(Err(message)) if message == "NOT_FOUND" => HttpResponse::NotFound().finish(),
        Ok(Err(message)) if message == "FORBIDDEN" => HttpResponse::Forbidden().finish(),
        Ok(Err(message)) if message == "VARIANT_NOT_FOUND" => {
            HttpResponse::BadRequest().body("Variant not found for this file")
        }
        Ok(Err(message)) if message == "CONFLICT" => {
            HttpResponse::Conflict().body("Unable to generate a unique slug")
        }
        Ok(Err(message)) => HttpResponse::InternalServerError().body(message),
        Err(_) => HttpResponse::InternalServerError().body("Blocking error creating short link"),
    }
}

pub async fn resolve_short_link(
    req: HttpRequest,
    slug: web::Path<String>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
) -> Result<HttpResponse, actix_web::Error> {
    let slug_value = slug.into_inner();
    let pool_clone = pool.clone();

    let result = web::block(
        move || -> Result<(ShortLink, Option<ImageVariantRecord>, Option<File>), String> {
            let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

            let link = short_links::table
                .filter(short_links::slug.eq(&slug_value))
                .select(ShortLink::as_select())
                .first::<ShortLink>(&mut conn)
                .optional()
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "NOT_FOUND".to_string())?;

            if let Some(expires_at) = link.expires_at {
                if expires_at < Utc::now() {
                    let _ = diesel::delete(short_links::table.filter(short_links::id.eq(link.id)))
                        .execute(&mut conn);
                    return Err("GONE".into());
                }
            }

            let variant = if let Some(variant_id) = link.variant_id {
                image_variants::table
                    .filter(image_variants::id.eq(variant_id))
                    .select(ImageVariantRecord::as_select())
                    .first::<ImageVariantRecord>(&mut conn)
                    .optional()
                    .map_err(|e| e.to_string())?
            } else {
                None
            };

            let file = if variant.is_none() {
                let file_id_value = link.file_id.ok_or_else(|| "NOT_FOUND".to_string())?;
                files::table
                    .filter(files::id.eq(file_id_value))
                    .select(File::as_select())
                    .first::<File>(&mut conn)
                    .optional()
                    .map_err(|e| e.to_string())?
            } else {
                None
            };

            Ok((link, variant, file))
        },
    )
    .await;

    let (_short_link, variant, file) = match result {
        Ok(Ok(data)) => data,
        Ok(Err(message)) if message == "NOT_FOUND" => return Ok(HttpResponse::NotFound().finish()),
        Ok(Err(message)) if message == "GONE" => return Ok(HttpResponse::Gone().finish()),
        Ok(Err(message)) => return Ok(HttpResponse::InternalServerError().body(message)),
        Err(_) => {
            return Ok(
                HttpResponse::InternalServerError().body("Blocking error resolving short link")
            )
        }
    };

    // Visibility enforcement
    let user_id = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|hv| hv.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .and_then(|t| crate::auth::verify_access(t).ok())
        .map(|c| c.sub);

    if let Some(file) = &file {
        if !can_read_file(file, user_id) { return Err(error::ErrorForbidden("Forbidden")); }
    }

    if let Some(variant) = variant {
        let path = PathBuf::from(&variant.filepath);
        let mut named_file = NamedFile::open_async(path)
            .await
            .map_err(|_| error::ErrorNotFound("Variant file not found"))?;

        if let Ok(mime) = variant.mime.parse::<mime::Mime>() {
            named_file = named_file.set_content_type(mime);
        }

        let disposition = ContentDisposition {
            disposition: DispositionType::Inline,
            parameters: vec![DispositionParam::Filename(variant.label.clone())],
        };

        let response = named_file
            .set_content_disposition(disposition)
            .use_last_modified(true)
            .use_etag(true)
            .respond_to(&req)
            .map_into_boxed_body();

        return Ok(response);
    }

    let file = file.ok_or_else(|| error::ErrorNotFound("File not found"))?;

    // Query file locations from storage nodes
    let checksum = file.checksum.clone();
    let pool_clone = pool.clone();
    let locations: Result<Vec<FileLocation>, _> = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())
    .and_then(|res| res);

    match locations {
        Ok(locs) if !locs.is_empty() => {
            let location = locs.get(rand::random::<usize>() % locs.len()).unwrap();
            let storage_url = format!("{}/chunks/{}", location.storage_node_url, file.checksum);

            // Proxy the file from storage node with proper MIME type and inline disposition
            let client = reqwest::Client::new();
            let response = client.get(&storage_url)
                .send()
                .await
                .map_err(|e| error::ErrorInternalServerError(format!("Failed to fetch from storage node: {}", e)))?;

            if !response.status().is_success() {
                return Ok(HttpResponse::NotFound().body("File not found on storage node"));
            }

            // Determine MIME type from filename
            let mime_type = mime_guess::from_path(&file.filename)
                .first_or_octet_stream()
                .to_string();

            // Stream the response with proper headers
            let mut http_response = HttpResponse::Ok();
            http_response.content_type(mime_type);
            http_response.insert_header(("Content-Disposition", format!("inline; filename=\"{}\"", file.filename)));

            let bytes = response.bytes()
                .await
                .map_err(|e| error::ErrorInternalServerError(format!("Failed to read response: {}", e)))?;

            Ok(http_response.body(bytes))
        }
        _ => {
            error!("No storage locations found for file checksum: {}", file.checksum);
            Ok(HttpResponse::NotFound().body("File not found on any storage node"))
        }
    }
}

pub async fn list_short_links(
    req: HttpRequest,
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
) -> impl Responder {
    let Some(user_id) = auth_user_id(&req) else {
        return HttpResponse::Unauthorized().finish();
    };

    let id = *file_id;
    let pool_clone = pool.clone();
    let result = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        let file = files::table
            .filter(files::id.eq(id))
            .select(File::as_select())
            .first::<File>(&mut conn)
            .optional()
            .map_err(|e| e.to_string())?;

        let Some(file) = file else { return Ok::<Option<(File, Vec<(ShortLink, Option<ImageVariantRecord>)>)>, String>(None); };

        let links = short_links::table
            .filter(short_links::file_id.eq(id))
            .order(short_links::created_at.desc())
            .select(ShortLink::as_select())
            .load::<ShortLink>(&mut conn)
            .map_err(|e| e.to_string())?;

        let variant_ids: Vec<i32> = links.iter().filter_map(|l| l.variant_id).collect();
        let mut variant_map: HashMap<i32, ImageVariantRecord> = HashMap::new();
        if !variant_ids.is_empty() {
            let variants = image_variants::table
                .filter(image_variants::id.eq_any(&variant_ids))
                .select(ImageVariantRecord::as_select())
                .load::<ImageVariantRecord>(&mut conn)
                .map_err(|e| e.to_string())?;
            for variant in variants {
                variant_map.insert(variant.id, variant);
            }
        }

        let combined = links
            .into_iter()
            .map(|link| {
                let variant = link.variant_id.and_then(|id| variant_map.remove(&id));
                (link, variant)
            })
            .collect();

        Ok(Some((file, combined)))
    })
    .await;

    let (file, links) = match result {
        Ok(Ok(Some(data))) => data,
        Ok(Ok(None)) => return HttpResponse::NotFound().finish(),
        Ok(Err(message)) => return HttpResponse::InternalServerError().body(message),
        Err(_) => return HttpResponse::InternalServerError().body("Blocking error loading short links"),
    };

    if !is_owner(&file, Some(user_id)) {
        return HttpResponse::Forbidden().finish();
    }

    let base = config
        .public_base_url()
        .map(|base| base.trim_end_matches('/').to_string());

    let responses: Vec<ShortLinkResponse> = links
        .into_iter()
        .map(|(link, variant)| {
            let url = match base.as_ref() {
                Some(base) if !base.is_empty() => format!("{}/s/{}", base, link.slug),
                _ => format!("/s/{}", link.slug),
            };
            ShortLinkResponse {
                slug: link.slug,
                url,
                target_kind: if variant.is_some() { "variant".to_string() } else { "file".to_string() },
                target_label: variant.as_ref().map(|v| v.label.clone()),
                expires_at: link.expires_at,
            }
        })
        .collect();

    HttpResponse::Ok().json(responses)
}

pub async fn cleanup(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
) -> impl Responder {
    if let Err(resp) = authorize_admin(&req, &config) {
        return resp;
    }

    let pool_clone = pool.clone();

    let result = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        let variants = image_variants::table
            .select(ImageVariantRecord::as_select())
            .load::<ImageVariantRecord>(&mut conn)
            .map_err(|e| e.to_string())?;

        let mut removed_variant_records = 0usize;
        for variant in variants {
            if !Path::new(&variant.filepath).exists() {
                diesel::delete(image_variants::table.filter(image_variants::id.eq(variant.id)))
                    .execute(&mut conn)
                    .map_err(|e| e.to_string())?;
                removed_variant_records += 1;
            }
        }

        let now = Utc::now();
        let removed_expired_short_links =
            diesel::delete(short_links::table.filter(short_links::expires_at.lt(now)))
                .execute(&mut conn)
                .map_err(|e| e.to_string())?;

        Ok::<CleanupReport, String>(CleanupReport {
            removed_variant_records,
            removed_expired_short_links: removed_expired_short_links as usize,
        })
    })
    .await;

    match result {
        Ok(Ok(report)) => HttpResponse::Ok().json(report),
        Ok(Err(message)) => HttpResponse::InternalServerError().body(message),
        Err(_) => HttpResponse::InternalServerError().body("Blocking error running cleanup"),
    }
}


async fn invalidate_edge_caches(config: &AppConfig, file_path: &str) {
    if config.storage_nodes.is_empty() {
        return;
    }

    let client = reqwest::Client::new();
    let token = config.admin_token.as_deref().unwrap_or("");

    for edge_server in &config.storage_nodes {
        let url = format!("{}/cache-invalidate", edge_server);
        let res = client
            .post(&url)
            .header("Authorization", format!("Bearer {}", token))
            .json(&file_path)
            .send()
            .await;

        if let Err(e) = res {
            warn!("Failed to send invalidation to edge {}: {}", edge_server, e);
        }
    }
}

#[instrument(skip(pool, config, auth, notification_service))]
pub async fn delete_file(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<AppConfig>,
    auth: UserAuth,
    notification_service: web::Data<NotificationService>,
) -> impl Responder {
    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let file_id = file_id.into_inner();
    let file_record = match web::block(move || {
        files::table
            .find(file_id)
            .select(File::as_select())
            .first::<File>(&mut conn)
    })
    .await
    {
        Ok(Ok(file)) => file,
        Ok(Err(DieselError::NotFound)) => return HttpResponse::NotFound().finish(),
        _ => return HttpResponse::InternalServerError().finish(),
    };

    if !is_owner(&file_record, Some(auth.0)) {
        return HttpResponse::Forbidden().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let locations: Vec<FileLocation> = web::block(move || {
        crate::schema::file_locations::table
            .filter(crate::schema::file_locations::file_checksum.eq(&checksum))
            .select(FileLocation::as_select())
            .load::<FileLocation>(&mut conn)
    })
    .await
    .unwrap_or_else(|_| Ok(Vec::new()))
    .unwrap_or_default();

    let client = reqwest::Client::new();
    for location in locations {
        let url = format!("{}/chunks/{}", location.storage_node_url, file_record.checksum);
        if let Err(e) = client.delete(&url).send().await {
            warn!("Failed to delete chunk from storage node {}: {}", location.storage_node_url, e);
        }
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    let checksum = file_record.checksum.clone();
    let _ = web::block(move || {
        conn.transaction(|c| {
            diesel::delete(crate::schema::file_locations::table
                .filter(crate::schema::file_locations::file_checksum.eq(&checksum)))
                .execute(c)?;

            diesel::delete(files::table.find(file_id)).execute(c)
        })
    }).await;

    let checksum = file_record.checksum.clone();
    tokio::spawn(async move {
        notification_service.publish(notification::Event::FileDeleted { checksum }).await;
    });

    HttpResponse::Ok().finish()
}

fn authorize_admin(req: &HttpRequest, config: &AppConfig) -> Result<(), HttpResponse> {
    let expected = match config.admin_token() {
        Some(token) => token,
        None => return Err(HttpResponse::Forbidden().body("ADMIN_TOKEN not configured")),
    };

    let provided = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    match provided {
        Some(token) if token == expected => Ok(()),
        _ => Err(HttpResponse::Unauthorized().finish()),
    }
}

pub async fn get_user_stats(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
) -> impl Responder {
    // Require authentication
    let user_id = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|hv| hv.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .and_then(|t| crate::auth::verify_access(t).ok())
        .map(|c| c.sub);

    let user_id = match user_id {
        Some(id) => id,
        None => return HttpResponse::Unauthorized().body("Authentication required"),
    };

    let pool_clone = pool.clone();

    // Get user's files from database
    let files_result = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        files::table
            .filter(files::owner_user_id.eq(user_id))
            .select((files::id, files::filepath))
            .load::<(i32, String)>(&mut conn)
            .map_err(|e| e.to_string())
    })
    .await;

    let file_paths = match files_result {
        Ok(Ok(paths)) => paths,
        Ok(Err(e)) => return HttpResponse::InternalServerError().body(e),
        Err(_) => return HttpResponse::InternalServerError().body("Database error"),
    };

    // Calculate storage used by reading file sizes
    let mut total_bytes: u64 = 0;
    for (_id, filepath) in file_paths {
        if let Ok(metadata) = tokio::fs::metadata(&filepath).await {
            total_bytes += metadata.len();
        }
    }

    // Format storage size
    let storage_used = format_bytes(total_bytes);

    // Count files
    let pool_clone2 = pool.clone();
    let counts_result = web::block(move || {
        let mut conn = pool_clone2.get().map_err(|e| e.to_string())?;

        let total = files::table
            .filter(files::owner_user_id.eq(user_id))
            .count()
            .get_result::<i64>(&mut conn)
            .map_err(|e| e.to_string())?;

        let public = files::table
            .filter(files::owner_user_id.eq(user_id))
            .filter(files::visibility.eq(2))
            .count()
            .get_result::<i64>(&mut conn)
            .map_err(|e| e.to_string())?;

        Ok::<(i64, i64), String>((total, public))
    })
    .await;

    let (total_files, public_files) = match counts_result {
        Ok(Ok(counts)) => counts,
        Ok(Err(e)) => return HttpResponse::InternalServerError().body(e),
        Err(_) => return HttpResponse::InternalServerError().body("Database error"),
    };

    HttpResponse::Ok().json(serde_json::json!({
        "total_files": total_files,
        "public_files": public_files,
        "storage_used": storage_used,
        "storage_bytes": total_bytes,
        "bandwidth": "N/A", // Would require request logging infrastructure
    }))
}

fn format_bytes(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    const TB: u64 = GB * 1024;

    if bytes >= TB {
        format!("{:.2} TB", bytes as f64 / TB as f64)
    } else if bytes >= GB {
        format!("{:.2} GB", bytes as f64 / GB as f64)
    } else if bytes >= MB {
        format!("{:.2} MB", bytes as f64 / MB as f64)
    } else if bytes >= KB {
        format!("{:.2} KB", bytes as f64 / KB as f64)
    } else {
        format!("{} bytes", bytes)
    }
}

pub async fn cache_stats(cache: web::Data<crate::cache::FileCache>) -> impl Responder {
    let stats = cache.stats();
    HttpResponse::Ok().json(serde_json::json!({
        "file_metadata_cached": stats.file_metadata_size,
        "checksum_cache_size": stats.checksum_cache_size,
        "slug_cache_size": stats.slug_cache_size,
        "status": "healthy",
    }))
}

fn generate_slug() -> String {
    let mut slug = Uuid::new_v4().to_string().replace('-', "");
    slug.truncate(12);
    slug
}
