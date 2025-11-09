use crate::models::{File, NewFileAccessLog};
use crate::schema::{file_access_logs, files};
use chrono::Utc;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use tracing::warn;

pub async fn log_file_access(
    pool: &Pool<ConnectionManager<PgConnection>>,
    file: &File,
    access_type: &str,
    bytes_served: i64,
    ip_address: Option<String>,
    user_agent: Option<String>,
    referer: Option<String>,
    user_id: Option<i32>,
) {
    let pool = pool.clone();
    let file_id = file.id;
    let access_type = access_type.to_string();

    // Spawn blocking task to log access
    tokio::task::spawn(async move {
        let result = tokio::task::spawn_blocking(move || {
            let mut conn = pool.get().ok()?;

            // Insert access log
            let new_log = NewFileAccessLog {
                file_id,
                user_id,
                access_type: &access_type,
                bytes_served,
                ip_address: ip_address.as_deref(),
                user_agent: user_agent.as_deref(),
                referer: referer.as_deref(),
            };

            diesel::insert_into(file_access_logs::table)
                .values(&new_log)
                .execute(&mut conn)
                .ok()?;

            // Update file counters
            let (view_increment, download_increment) = match access_type.as_str() {
                "download" => (0, 1),
                "view" | "thumbnail" => (1, 0),
                _ => (0, 0),
            };

            diesel::update(files::table.find(file_id))
                .set((
                    files::view_count.eq(files::view_count + view_increment),
                    files::download_count.eq(files::download_count + download_increment),
                    files::total_bytes_served.eq(files::total_bytes_served + bytes_served),
                ))
                .execute(&mut conn)
                .ok()?;

            Some(())
        })
        .await;

        if result.is_err() || result.ok().flatten().is_none() {
            warn!("Failed to log file access for file_id {}", file_id);
        }
    });
}
