/// Edge Server Admin Endpoints
///
/// Handles edge server health reporting, file distribution, and management

use actix_web::{web, HttpRequest, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use serde::Deserialize;
use std::sync::Arc;
use tracing::{error, info};

use crate::auth::UserAuth;
use crate::edge_manager::{EdgeManager, HealthReport};
use crate::logging::LogCategory;
use crate::models::File;
use crate::schema::files;

/// Receive health report from edge server
pub async fn edge_health_report(
    req: HttpRequest,
    payload: web::Json<HealthReport>,
    edge_manager: web::Data<Arc<EdgeManager>>,
    config: web::Data<crate::types::AppConfig>,
) -> impl Responder {
    let peer_addr = req.peer_addr().map(|a| a.to_string()).unwrap_or_else(|| "unknown".to_string());

    crate::cdn_log_debug!(LogCategory::Edge, "Edge health report received from {}", peer_addr);

    // Verify admin token
    let auth_header = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok());

    let expected_auth = format!("Bearer {}", config.admin_token.as_ref().unwrap_or(&String::new()));
    if auth_header != Some(&expected_auth) {
        crate::cdn_log_warn!(LogCategory::Edge, "Unauthorized edge health report from {} - invalid token", peer_addr);
        return HttpResponse::Unauthorized().finish();
    }

    // Use edge_id from payload
    let edge_id = payload.edge_id.clone();

    info!("Received health report from edge: {}", edge_id);
    crate::cdn_log_info!(
        LogCategory::Edge,
        "Edge {} health: cache_hits={}, cache_misses={}, hit_rate={:.2}%, uptime={}s",
        edge_id,
        payload.cache_hits,
        payload.cache_misses,
        payload.cache_hit_rate * 100.0,
        payload.uptime_seconds
    );

    // Parse geo_location string if present
    let geo_location = payload.geo_location.as_ref()
        .and_then(|s| crate::edge_manager::GeoLocation::from_string(s));

    let health_report = crate::edge_manager::HealthReport {
        edge_id: payload.edge_id.clone(),
        cache_hits: payload.cache_hits,
        cache_misses: payload.cache_misses,
        cache_hit_rate: payload.cache_hit_rate,
        uptime_seconds: payload.uptime_seconds,
        geo_location: payload.geo_location.clone(),
        status: payload.status.clone(),
    };

    edge_manager.update_health(edge_id.clone(), health_report);

    crate::cdn_log_debug!(LogCategory::Edge, "Edge {} health status updated successfully", edge_id);

    HttpResponse::Ok().json(serde_json::json!({
        "status": "ok"
    }))
}

/// Get list of popular/recent files for edge prefetching
pub async fn get_popular_files(
    req: HttpRequest,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<crate::types::AppConfig>,
) -> impl Responder {
    let peer_addr = req.peer_addr().map(|a| a.to_string()).unwrap_or_else(|| "unknown".to_string());

    crate::cdn_log_debug!(LogCategory::Edge, "Popular files request from {}", peer_addr);

    // Verify admin token
    let auth_header = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok());

    let expected_auth = format!("Bearer {}", config.admin_token.as_ref().unwrap_or(&String::new()));
    if auth_header != Some(&expected_auth) {
        crate::cdn_log_warn!(LogCategory::Edge, "Unauthorized popular files request from {}", peer_addr);
        return HttpResponse::Unauthorized().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            crate::cdn_log_error!(LogCategory::Edge, "Database connection failed for popular files: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    // Get recently uploaded files (last 24 hours, up to 100 files)
    let cutoff = chrono::Utc::now() - chrono::Duration::hours(24);
    crate::cdn_log_debug!(LogCategory::Edge, "Querying files since {}", cutoff);

    let recent_files: Vec<File> = match files::table
        .filter(files::uploaded_at.gt(cutoff.naive_utc()))
        .order(files::uploaded_at.desc())
        .limit(100)
        .select(File::as_select())
        .load(&mut conn)
    {
        Ok(files) => files,
        Err(e) => {
            error!("Failed to query recent files: {}", e);
            crate::cdn_log_error!(LogCategory::Edge, "Failed to query popular files: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    // Return list of file paths for prefetching
    let file_paths: Vec<String> = recent_files
        .iter()
        .map(|f| f.filepath.clone())
        .collect();

    crate::cdn_log_info!(
        LogCategory::Edge,
        "Returning {} popular files for edge prefetching to {}",
        file_paths.len(),
        peer_addr
    );

    HttpResponse::Ok().json(file_paths)
}

/// Push file to specific edge server
pub async fn push_file_to_edge(
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<crate::types::AppConfig>,
    edge_manager: web::Data<Arc<EdgeManager>>,
    auth: UserAuth,
) -> impl Responder {
    let user_id = auth.0;
    crate::cdn_log_info!(LogCategory::Edge, "User {} requesting push for file_id={}", user_id, *file_id);

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            crate::cdn_log_error!(LogCategory::Edge, "Database connection failed for push file: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    // Get file info
    let file = match files::table
        .find(*file_id)
        .select(File::as_select())
        .first::<File>(&mut conn)
    {
        Ok(f) => f,
        Err(e) => {
            crate::cdn_log_warn!(LogCategory::Edge, "File {} not found for push: {}", *file_id, e);
            return HttpResponse::NotFound().finish();
        }
    };

    crate::cdn_log_debug!(
        LogCategory::Edge,
        "Found file: id={}, filename={}, path={}, size={}",
        file.id, file.filename, file.filepath, file.file_size.unwrap_or(0)
    );

    // Get file content from storage
    let file_path = config.uploads_root().join(&file.filepath);
    crate::cdn_log_trace!(LogCategory::Edge, "Reading file from: {}", file_path.display());

    let file_bytes = match tokio::fs::read(&file_path).await {
        Ok(bytes) => {
            crate::cdn_log_debug!(LogCategory::Edge, "Read {} bytes from file {}", bytes.len(), file.id);
            bytes
        }
        Err(e) => {
            error!("Failed to read file: {}", e);
            crate::cdn_log_error!(LogCategory::Edge, "Failed to read file {} at {}: {}", file.id, file_path.display(), e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    // Push to all healthy edges
    let healthy_edges = edge_manager.get_healthy_edges();
    let edge_count = healthy_edges.len();

    crate::cdn_log_info!(
        LogCategory::Edge,
        "Pushing file {} ({} bytes) to {} healthy edge servers",
        file.id, file_bytes.len(), edge_count
    );

    if edge_count == 0 {
        crate::cdn_log_warn!(LogCategory::Edge, "No healthy edge servers available for file push");
    }

    let client = crate::http_client::get_client();
    let admin_token = config.admin_token.as_ref().unwrap();

    let mut success_count = 0;
    let mut errors = Vec::new();

    for edge in healthy_edges {
        let push_url = format!("{}/push-file/{}", edge.base_url, file.filepath);
        crate::cdn_log_trace!(LogCategory::Edge, "Pushing to edge {}: {}", edge.edge_id, push_url);

        let start = std::time::Instant::now();
        match client
            .put(&push_url)
            .header("Authorization", format!("Bearer {}", admin_token))
            .body(file_bytes.clone())
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                let elapsed = start.elapsed();
                success_count += 1;
                crate::cdn_log_info!(
                    LogCategory::Edge,
                    "Successfully pushed file {} to edge {} in {:?}",
                    file.id, edge.edge_id, elapsed
                );
            }
            Ok(response) => {
                let status = response.status();
                let error_msg = format!("{}: HTTP {}", edge.edge_id, status);
                crate::cdn_log_warn!(
                    LogCategory::Edge,
                    "Failed to push file {} to edge {}: HTTP {}",
                    file.id, edge.edge_id, status
                );
                errors.push(error_msg);
            }
            Err(e) => {
                let error_msg = format!("{}: {}", edge.edge_id, e);
                crate::cdn_log_error!(
                    LogCategory::Edge,
                    "Error pushing file {} to edge {}: {}",
                    file.id, edge.edge_id, e
                );
                errors.push(error_msg);
            }
        }
    }

    crate::cdn_log_info!(
        LogCategory::Edge,
        "Push complete for file {}: {}/{} edges successful, {} errors",
        file.id, success_count, edge_count, errors.len()
    );

    HttpResponse::Ok().json(serde_json::json!({
        "file_id": file.id,
        "filename": file.filename,
        "pushed_to": success_count,
        "total_edges": edge_count,
        "errors": errors,
    }))
}

/// Get edge server status
pub async fn get_edge_status(
    edge_manager: web::Data<Arc<EdgeManager>>,
) -> impl Responder {
    crate::cdn_log_debug!(LogCategory::Edge, "Edge status request");

    let edges = edge_manager.get_all_edges();
    let total = edges.len();
    let healthy = edges.iter().filter(|e| e.is_healthy()).count();

    crate::cdn_log_info!(
        LogCategory::Edge,
        "Edge status: {}/{} healthy ({:.1}%)",
        healthy, total,
        if total > 0 { (healthy as f64 / total as f64) * 100.0 } else { 0.0 }
    );

    for edge in &edges {
        crate::cdn_log_trace!(
            LogCategory::Edge,
            "Edge {}: status={:?}, cache_hit_rate={:.2}%, uptime={}s",
            edge.edge_id, edge.status, edge.cache_hit_rate * 100.0, edge.uptime_seconds
        );
    }

    HttpResponse::Ok().json(serde_json::json!({
        "total_edges": total,
        "healthy_edges": healthy,
        "edges": edges,
    }))
}

#[derive(Deserialize)]
pub struct GeolocationQuery {
    pub latitude: f64,
    pub longitude: f64,
}

/// Get nearest edge server for a given location
pub async fn get_nearest_edge(
    query: web::Query<GeolocationQuery>,
    edge_manager: web::Data<Arc<EdgeManager>>,
) -> impl Responder {
    crate::cdn_log_debug!(
        LogCategory::Edge,
        "Nearest edge request for location: ({}, {})",
        query.latitude, query.longitude
    );

    let location = crate::edge_manager::GeoLocation {
        latitude: query.latitude,
        longitude: query.longitude,
    };

    match edge_manager.get_nearest_edge(&location) {
        Some(edge) => {
            let distance = edge.geo_location.as_ref().map(|geo| geo.distance_to(&location));
            crate::cdn_log_info!(
                LogCategory::Edge,
                "Nearest edge for ({}, {}): {} at {:.1}km",
                query.latitude, query.longitude, edge.edge_id,
                distance.unwrap_or(0.0)
            );

            HttpResponse::Ok().json(serde_json::json!({
                "edge_id": edge.edge_id,
                "base_url": edge.base_url,
                "geo_location": edge.geo_location,
                "distance_km": distance,
            }))
        }
        None => {
            // Return fallback edge if no geolocation-aware edges
            match edge_manager.get_any_healthy_edge() {
                Some(edge) => {
                    crate::cdn_log_info!(
                        LogCategory::Edge,
                        "Using fallback edge {} for ({}, {}) - no geo-aware edges",
                        edge.edge_id, query.latitude, query.longitude
                    );

                    HttpResponse::Ok().json(serde_json::json!({
                        "edge_id": edge.edge_id,
                        "base_url": edge.base_url,
                        "fallback": true,
                    }))
                }
                None => {
                    crate::cdn_log_warn!(
                        LogCategory::Edge,
                        "No edge servers available for location ({}, {})",
                        query.latitude, query.longitude
                    );

                    HttpResponse::ServiceUnavailable().json(serde_json::json!({
                        "error": "No edge servers available"
                    }))
                }
            }
        }
    }
}

/// Receive health report from storage server
#[derive(Deserialize)]
pub struct StorageHealthReport {
    pub service_url: String,
    pub status: String,
    pub disk_total_bytes: u64,
    pub disk_available_bytes: u64,
    pub disk_used_bytes: u64,
    pub disk_usage_percent: f64,
    pub total_requests: u64,
    pub total_bytes_stored: u64,
    pub total_bytes_served: u64,
    pub put_requests: u64,
    pub get_requests: u64,
    pub delete_requests: u64,
    pub errors: u64,
    pub uptime_seconds: i64,
}

pub async fn storage_health_report(
    req: HttpRequest,
    payload: web::Json<StorageHealthReport>,
) -> impl Responder {
    let peer_addr = req.peer_addr().map(|a| a.to_string()).unwrap_or_else(|| "unknown".to_string());

    crate::cdn_log_info!(
        LogCategory::Storage,
        "Storage health report from {}: status={}, disk_usage={:.1}%, requests={}",
        payload.service_url,
        payload.status,
        payload.disk_usage_percent,
        payload.total_requests
    );

    // Log the report details
    crate::cdn_log_debug!(
        LogCategory::Storage,
        "Storage {} metrics: disk={}/{} GB, put={}, get={}, delete={}, errors={}",
        payload.service_url,
        payload.disk_used_bytes / (1024 * 1024 * 1024),
        payload.disk_total_bytes / (1024 * 1024 * 1024),
        payload.put_requests,
        payload.get_requests,
        payload.delete_requests,
        payload.errors
    );

    HttpResponse::Ok().json(serde_json::json!({
        "status": "ok"
    }))
}
