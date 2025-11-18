use chrono::{DateTime, Utc};
use serde::Serialize;

#[derive(Serialize)]
pub struct AuthResponse {
    pub(crate) access_token: String,
    pub(crate) refresh_token: String,
}

#[derive(Serialize)]
pub struct FileSummary {
    pub(crate) id: i32,
    pub(crate) filename: String,
    pub(crate) content_type: String,
    pub(crate) size: i64,
    pub(crate) upload_date: DateTime<Utc>,
    pub(crate) cdn_url: String,
    pub(crate) thumbnail_url: Option<String>,
    pub(crate) visibility: i16,
    pub(crate) thumbnail_filepath: Option<String>,
    pub(crate) web_optimized_filepath: Option<String>,
    pub(crate) compressed_filepath: Option<String>,
}

#[derive(Serialize)]
pub struct VariantSummary {
    pub(crate) file_id: i32,
    pub(crate) kind: String,
    pub(crate) label: String,
    pub(crate) filepath: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) mime: String,
}

#[derive(Serialize)]
pub struct ShortLinkResponse {
    pub(crate) slug: String,
    pub(crate) url: String,
    pub(crate) target_kind: String,
    pub(crate) target_label: Option<String>,
    pub(crate) expires_at: Option<DateTime<Utc>>,
}
