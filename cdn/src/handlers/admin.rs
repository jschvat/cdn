/// Admin Endpoints for Infrastructure Management
///
/// Provides endpoints for managing storage nodes and edge servers

use actix_web::{web, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use serde::Serialize;

use crate::models::StorageNode;
use crate::schema::storage_nodes;

/// Get all storage nodes with health and disk usage info
pub async fn get_storage_nodes(
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
) -> impl Responder {
    let pool_clone = pool.clone();

    let result = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        storage_nodes::table
            .select(StorageNode::as_select())
            .load::<StorageNode>(&mut conn)
            .map_err(|e| e.to_string())
    })
    .await;

    match result {
        Ok(Ok(nodes)) => HttpResponse::Ok().json(nodes),
        Ok(Err(e)) => HttpResponse::InternalServerError().body(format!("Database error: {}", e)),
        Err(_) => HttpResponse::InternalServerError().body("Blocking error"),
    }
}

#[derive(Serialize)]
struct EdgeServer {
    edge_id: String,
    base_url: String,
    geo_location: Option<GeoLocation>,
    last_heartbeat: String,
    cache_hits: i64,
    cache_misses: i64,
    cache_hit_rate: f64,
    uptime_seconds: i64,
    status: String,
}

#[derive(Serialize)]
struct GeoLocation {
    latitude: f64,
    longitude: f64,
}

#[derive(Serialize)]
struct EdgeStatusResponse {
    total_edges: usize,
    healthy_edges: usize,
    edges: Vec<EdgeServer>,
}

/// Get edge server status
/// Note: Since edge_manager is temporarily disabled, this returns stub data
pub async fn get_edge_status() -> impl Responder {
    // TODO: Once edge_manager is re-enabled, fetch real edge server data
    // For now, return empty list to prevent 404 errors
    let response = EdgeStatusResponse {
        total_edges: 0,
        healthy_edges: 0,
        edges: vec![],
    };

    HttpResponse::Ok().json(response)
}
