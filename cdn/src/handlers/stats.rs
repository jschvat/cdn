use actix_web::{web, HttpRequest, HttpResponse, Responder};
use chrono::Utc;
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use serde::Serialize;
use serde_json::json;
use std::path::Path;

use crate::models::ImageVariantRecord;
use crate::schema::{files, image_variants, short_links};
use crate::types::config::AppConfig;

#[derive(Serialize)]
struct CleanupReport {
    removed_variant_records: usize,
    removed_expired_short_links: usize,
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
        "total_size_bytes": total_bytes,
        "storage_bytes": total_bytes,
        "total_bandwidth_bytes": 0, // Would require request logging infrastructure
        "bandwidth": "N/A",
        "unique_visitors": 0, // Would require analytics infrastructure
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
        "cache_sizes": {
            "file_metadata": stats.file_metadata_size,
            "checksums": stats.checksum_cache_size,
            "slugs": stats.slug_cache_size,
        },
        "performance": {
            "total_hits": stats.total_hits,
            "total_misses": stats.total_misses,
            "hit_rate_percent": format!("{:.2}", stats.hit_rate),
        },
        "breakdown": {
            "file_cache": {
                "hits": stats.file_hits,
                "misses": stats.file_misses,
            },
            "checksum_cache": {
                "hits": stats.checksum_hits,
                "misses": stats.checksum_misses,
            },
            "slug_cache": {
                "hits": stats.slug_hits,
                "misses": stats.slug_misses,
            },
        },
        "operations": {
            "invalidations": stats.invalidations,
            "warmups": stats.warmups,
        },
        "status": "healthy",
    }))
}

pub async fn health_check(pool: web::Data<Pool<ConnectionManager<PgConnection>>>) -> impl Responder {
    // Check database connectivity
    let db_ok = match pool.get() {
        Ok(mut conn) => {
            // Try a simple query
            diesel::sql_query("SELECT 1")
                .execute(&mut conn)
                .is_ok()
        }
        Err(_) => false,
    };

    if db_ok {
        HttpResponse::Ok().json(json!({
            "status": "healthy",
            "database": "ok"
        }))
    } else {
        HttpResponse::ServiceUnavailable().json(json!({
            "status": "unhealthy",
            "database": "error"
        }))
    }
}
