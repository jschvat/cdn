use actix_web::web;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::OptionalExtension;
use std::path::Path;
use tracing::warn;

use crate::models::File;
use crate::schema::files;
use crate::types::AppConfig;

pub async fn find_existing_file_by_checksum(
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

pub fn sanitize_filename(filename: &str) -> String {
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

pub async fn invalidate_edge_caches(config: &AppConfig, file_path: &str) {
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
