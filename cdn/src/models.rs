use chrono::{Utc, DateTime};
use diesel::prelude::*;
use diesel::AsChangeset;
use serde::{Deserialize, Serialize};

#[derive(Queryable, Selectable, Debug, PartialEq, Serialize, Deserialize, AsChangeset, Clone)]
#[diesel(table_name = crate::schema::files)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct File {
    pub id: i32,
    pub filename: String,
    pub filepath: String,
    pub checksum: String,
    #[diesel(column_name = uploaded_at)]
    pub uploaded_at: chrono::DateTime<Utc>,
    pub thumbnail_filepath: Option<String>,
    pub web_optimized_filepath: Option<String>,
    pub compressed_filepath: Option<String>,
    pub owner_user_id: Option<i32>,
    pub visibility: i16,
    pub view_count: i64,
    pub download_count: i64,
    pub total_bytes_served: i64,
    pub content_type: Option<String>,
    pub file_size: Option<i64>,
}

#[derive(Insertable, Debug, Deserialize, Clone)]
#[diesel(table_name = crate::schema::files)]
pub struct NewFile {
    pub filename: String,
    pub filepath: String,
    pub checksum: String,
    pub thumbnail_filepath: Option<String>,
    pub web_optimized_filepath: Option<String>,
    pub compressed_filepath: Option<String>,
    pub owner_user_id: Option<i32>,
    pub visibility: i16,
    pub content_type: Option<String>,
    pub file_size: Option<i64>,
}

#[derive(Queryable, Selectable, Debug, Serialize, Clone)]
#[diesel(table_name = crate::schema::image_variants)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct ImageVariantRecord {
    pub id: i32,
    pub file_id: i32,
    pub kind: String,
    pub label: String,
    pub filepath: String,
    pub width: i32,
    pub height: i32,
    pub mime: String,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Insertable, Debug, Clone)]
#[diesel(table_name = crate::schema::image_variants)]
pub struct NewImageVariantRecord {
    pub file_id: i32,
    pub kind: String,
    pub label: String,
    pub filepath: String,
    pub width: i32,
    pub height: i32,
    pub mime: String,
}

#[derive(Queryable, Selectable, Debug, Serialize, Clone)]
#[diesel(table_name = crate::schema::short_links)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct ShortLink {
    pub id: i32,
    pub slug: String,
    pub file_id: Option<i32>,
    pub variant_id: Option<i32>,
    pub expires_at: Option<chrono::DateTime<Utc>>,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Insertable, Debug, Clone)]
#[diesel(table_name = crate::schema::short_links)]
pub struct NewShortLink {
    pub slug: String,
    pub file_id: Option<i32>,
    pub variant_id: Option<i32>,
    pub expires_at: Option<chrono::DateTime<Utc>>,
}

#[derive(Queryable, Selectable, Debug, Serialize, Clone)]
#[diesel(table_name = crate::schema::file_locations)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct FileLocation {
    pub id: i32,
    pub file_checksum: String,
    pub storage_node_url: String,
    pub created_at: chrono::DateTime<Utc>,
}

#[derive(Insertable, Debug, Clone)]
#[diesel(table_name = crate::schema::file_locations)]
pub struct NewFileLocation<'a> {
    pub file_checksum: &'a str,
    pub storage_node_url: &'a str,
}

#[derive(Queryable, Selectable, Identifiable, Serialize, Debug)]
#[diesel(table_name = crate::schema::users)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct User {
    pub id: i32,
    pub email: String,
    pub password_hash: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Insertable)]
#[diesel(table_name = crate::schema::users)]
pub struct NewUser<'a> {
    pub email: &'a str,
    pub password_hash: &'a str,
}

#[derive(Queryable, Selectable, Identifiable, Associations, Debug)]
#[diesel(table_name = crate::schema::refresh_tokens)]
#[diesel(belongs_to(User))]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct RefreshToken {
    pub id: i32,
    pub user_id: i32,
    pub token_hash: String,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub expires_at: DateTime<Utc>,
    pub revoked_at: Option<DateTime<Utc>>,
}

#[derive(Insertable)]
#[diesel(table_name = crate::schema::refresh_tokens)]
pub struct NewRefreshToken<'a> {
    pub user_id: i32,
    pub token_hash: &'a str,
    pub user_agent: Option<&'a str>,
    pub expires_at: DateTime<Utc>,
}

// Storage Nodes for health monitoring
#[derive(Queryable, Selectable, Identifiable, Debug, Clone, Serialize)]
#[diesel(table_name = crate::schema::storage_nodes)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct StorageNode {
    pub id: i32,
    pub url: String,
    pub name: Option<String>,
    pub is_healthy: bool,
    pub last_health_check: Option<DateTime<Utc>>,
    pub disk_total_bytes: Option<i64>,
    pub disk_available_bytes: Option<i64>,
    pub disk_usage_percent: Option<f32>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Insertable)]
#[diesel(table_name = crate::schema::storage_nodes)]
pub struct NewStorageNode<'a> {
    pub url: &'a str,
    pub name: Option<&'a str>,
}

// File Access Logs for analytics
#[derive(Queryable, Selectable, Identifiable, Debug, Serialize)]
#[diesel(table_name = crate::schema::file_access_logs)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct FileAccessLog {
    pub id: i64,
    pub file_id: i32,
    pub user_id: Option<i32>,
    pub access_type: String,
    pub bytes_served: i64,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub referer: Option<String>,
    pub accessed_at: DateTime<Utc>,
}

#[derive(Insertable)]
#[diesel(table_name = crate::schema::file_access_logs)]
pub struct NewFileAccessLog<'a> {
    pub file_id: i32,
    pub user_id: Option<i32>,
    pub access_type: &'a str,
    pub bytes_served: i64,
    pub ip_address: Option<&'a str>,
    pub user_agent: Option<&'a str>,
    pub referer: Option<&'a str>,
}

// User Quotas for storage/bandwidth limits
#[derive(Queryable, Selectable, Identifiable, Debug, Serialize, AsChangeset)]
#[diesel(table_name = crate::schema::user_quotas)]
#[diesel(primary_key(user_id))]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct UserQuota {
    pub user_id: i32,
    pub storage_limit_bytes: i64,
    pub storage_used_bytes: i64,
    pub bandwidth_limit_bytes: i64,
    pub bandwidth_used_bytes: i64,
    pub bandwidth_reset_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Insertable)]
#[diesel(table_name = crate::schema::user_quotas)]
pub struct NewUserQuota {
    pub user_id: i32,
    pub storage_limit_bytes: Option<i64>,
    pub bandwidth_limit_bytes: Option<i64>,
}

#[derive(Queryable, Selectable, Debug)]
#[diesel(table_name = crate::schema::token_blacklist)]
#[diesel(check_for_backend(diesel::pg::Pg))]
pub struct TokenBlacklist {
    pub id: i32,
    pub jti: String,
    pub user_id: i32,
    pub token_type: String,
    pub revoked_at: chrono::NaiveDateTime,
    pub expires_at: chrono::NaiveDateTime,
    pub reason: Option<String>,
}

#[derive(Insertable)]
#[diesel(table_name = crate::schema::token_blacklist)]
pub struct NewTokenBlacklist {
    pub jti: String,
    pub user_id: i32,
    pub token_type: String,
    pub expires_at: chrono::NaiveDateTime,
    pub reason: Option<String>,
}
