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
