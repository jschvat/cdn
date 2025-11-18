/// Edge Server Admin Endpoints
///
/// Handles edge server health reporting, file distribution, and management

use actix_web::{web, HttpRequest, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use tracing::{error, info};

use crate::edge_manager::{EdgeManager, HealthReport};
use crate::models::File;
use crate::schema::files;

/// Receive health report from edge server
pub async fn edge_health_report(
    req: HttpRequest,
    payload: web::Json<HealthReport>,
    edge_manager: web::Data<Arc<EdgeManager>>,
    config: web::Data<crate::types::AppConfig>,
) -> impl Responder {
    // Verify admin token
    let auth_header = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok());

    let expected_auth = format!("Bearer {}", config.admin_token.as_ref().unwrap_or(&String::new()));
    if auth_header != Some(&expected_auth) {
        return HttpResponse::Unauthorized().finish();
    }

    // Extract edge ID from payload or use a default
    let edge_id = req
        .headers()
        .get("X-Edge-ID")
        .and_then(|h| h.to_str().ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| {
            req.peer_addr()
                .map(|addr| addr.to_string())
                .unwrap_or_else(|| "unknown".to_string())
        });

    info!("Received health report from edge: {}", edge_id);

    edge_manager.update_health(edge_id, payload.into_inner());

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
    // Verify admin token
    let auth_header = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok());

    let expected_auth = format!("Bearer {}", config.admin_token.as_ref().unwrap_or(&String::new()));
    if auth_header != Some(&expected_auth) {
        return HttpResponse::Unauthorized().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    // Get recently uploaded files (last 24 hours, up to 100 files)
    let cutoff = chrono::Utc::now() - chrono::Duration::hours(24);

    let recent_files: Vec<File> = match files::table
        .filter(files::created_at.gt(cutoff.naive_utc()))
        .order(files::created_at.desc())
        .limit(100)
        .select(File::as_select())
        .load(&mut conn)
    {
        Ok(files) => files,
        Err(e) => {
            error!("Failed to query recent files: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    // Return list of file paths for prefetching
    let file_paths: Vec<String> = recent_files
        .into_iter()
        .map(|f| f.filepath)
        .collect();

    HttpResponse::Ok().json(file_paths)
}

/// Push file to specific edge server
pub async fn push_file_to_edge(
    req: HttpRequest,
    file_id: web::Path<i32>,
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    config: web::Data<crate::types::AppConfig>,
    edge_manager: web::Data<Arc<EdgeManager>>,
) -> impl Responder {
    // Verify admin token
    let auth_header = req
        .headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok());

    let expected_auth = format!("Bearer {}", config.admin_token.as_ref().unwrap_or(&String::new()));
    if auth_header != Some(&expected_auth) {
        return HttpResponse::Unauthorized().finish();
    }

    let mut conn = match pool.get() {
        Ok(c) => c,
        Err(e) => {
            error!("Could not get DB connection: {}", e);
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
        Err(_) => return HttpResponse::NotFound().finish(),
    };

    // Get file content from storage
    let file_path = std::path::Path::new(&config.upload_root).join(&file.filepath);
    let file_bytes = match tokio::fs::read(&file_path).await {
        Ok(bytes) => bytes,
        Err(e) => {
            error!("Failed to read file: {}", e);
            return HttpResponse::InternalServerError().finish();
        }
    };

    // Push to all healthy edges
    let healthy_edges = edge_manager.get_healthy_edges();
    let client = crate::http_client::get_client();
    let admin_token = config.admin_token.as_ref().unwrap();

    let mut success_count = 0;
    let mut errors = Vec::new();

    for edge in healthy_edges {
        let push_url = format!("{}/push-file/{}", edge.base_url, file.filepath);

        match client
            .put(&push_url)
            .header("Authorization", format!("Bearer {}", admin_token))
            .body(file_bytes.clone())
            .send()
            .await
        {
            Ok(response) if response.status().is_success() => {
                success_count += 1;
            }
            Ok(response) => {
                errors.push(format!("{}: HTTP {}", edge.edge_id, response.status()));
            }
            Err(e) => {
                errors.push(format!("{}: {}", edge.edge_id, e));
            }
        }
    }

    HttpResponse::Ok().json(serde_json::json!({
        "file_id": file.id,
        "filename": file.filename,
        "pushed_to": success_count,
        "errors": errors,
    }))
}

/// Get edge server status
pub async fn get_edge_status(
    edge_manager: web::Data<Arc<EdgeManager>>,
) -> impl Responder {
    let edges = edge_manager.get_all_edges();

    HttpResponse::Ok().json(serde_json::json!({
        "total_edges": edges.len(),
        "healthy_edges": edges.iter().filter(|e| e.is_healthy()).count(),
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
    let location = crate::edge_manager::GeoLocation {
        latitude: query.latitude,
        longitude: query.longitude,
    };

    match edge_manager.get_nearest_edge(&location) {
        Some(edge) => HttpResponse::Ok().json(serde_json::json!({
            "edge_id": edge.edge_id,
            "base_url": edge.base_url,
            "geo_location": edge.geo_location,
            "distance_km": edge.geo_location.as_ref().map(|geo| geo.distance_to(&location)),
        })),
        None => {
            // Return fallback edge if no geolocation-aware edges
            match edge_manager.get_any_healthy_edge() {
                Some(edge) => HttpResponse::Ok().json(serde_json::json!({
                    "edge_id": edge.edge_id,
                    "base_url": edge.base_url,
                    "fallback": true,
                })),
                None => HttpResponse::ServiceUnavailable().json(serde_json::json!({
                    "error": "No edge servers available"
                })),
            }
        }
    }
}
