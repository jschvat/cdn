use actix_web::{web, HttpResponse, Responder};
use chrono::Utc;
use serde::Serialize;
use tracing::warn;
use crate::disk::{count_files, get_disk_stats};
use crate::AppConfig;

#[derive(Serialize)]
struct HealthResponse {
    status: String,
    uptime_seconds: i64,
    disk_total_bytes: u64,
    disk_available_bytes: u64,
    disk_used_bytes: u64,
    disk_usage_percent: f64,
    file_count: u64,
}

pub async fn health(config: web::Data<AppConfig>) -> impl Responder {
    // Get disk stats
    let (disk_total, disk_available, disk_used, disk_usage_percent) =
        match get_disk_stats(&config.storage_dir) {
            Ok(stats) => stats,
            Err(e) => {
                tracing::error!("Failed to get disk stats: {}", e);
                return HttpResponse::InternalServerError()
                    .json(serde_json::json!({"error": "Failed to get disk stats"}));
            }
        };

    // Count files
    let file_count = match count_files(&config.storage_dir).await {
        Ok(count) => count,
        Err(e) => {
            warn!("Failed to count files: {}", e);
            0
        }
    };

    // Determine health status
    let status = if disk_usage_percent > 95.0 {
        "unhealthy"
    } else if disk_usage_percent > 85.0 {
        "degraded"
    } else {
        "healthy"
    };

    let uptime = Utc::now().signed_duration_since(config.start_time);

    let response = HealthResponse {
        status: status.to_string(),
        uptime_seconds: uptime.num_seconds(),
        disk_total_bytes: disk_total,
        disk_available_bytes: disk_available,
        disk_used_bytes: disk_used,
        disk_usage_percent,
        file_count,
    };

    // Return 507 if insufficient storage
    if disk_usage_percent > 95.0 {
        HttpResponse::InsufficientStorage().json(response)
    } else {
        HttpResponse::Ok().json(response)
    }
}
