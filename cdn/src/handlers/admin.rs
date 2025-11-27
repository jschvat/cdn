/// Admin Endpoints for Infrastructure Management
///
/// Provides endpoints for managing storage nodes and edge servers

use actix_web::{web, HttpResponse, Responder};
use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::sql_types::{Text, BigInt};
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

/// File distribution per storage node
#[derive(Serialize, QueryableByName)]
pub struct FileDistribution {
    #[diesel(sql_type = Text)]
    pub storage_node_url: String,
    #[diesel(sql_type = BigInt)]
    pub file_count: i64,
    #[diesel(sql_type = BigInt)]
    pub total_size_bytes: i64,
}

#[derive(Serialize)]
pub struct FileDistributionResponse {
    pub distributions: Vec<FileDistribution>,
    pub total_files: i64,
    pub total_size_bytes: i64,
}

/// Get file distribution across storage nodes
pub async fn get_file_distribution(
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
) -> impl Responder {
    let pool_clone = pool.clone();

    let result = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        // Query file distribution per storage node
        let distributions: Vec<FileDistribution> = diesel::sql_query(
            r#"
            SELECT
                fl.storage_node_url,
                CAST(COUNT(DISTINCT f.id) AS BIGINT) as file_count,
                CAST(COALESCE(SUM(f.file_size), 0) AS BIGINT) as total_size_bytes
            FROM file_locations fl
            LEFT JOIN files f ON fl.file_checksum = f.checksum
            GROUP BY fl.storage_node_url
            ORDER BY COUNT(DISTINCT f.id) DESC
            "#
        )
        .load(&mut conn)
        .map_err(|e| e.to_string())?;

        // Get totals
        let total_files: i64 = distributions.iter().map(|d| d.file_count).sum();
        let total_size: i64 = distributions.iter().map(|d| d.total_size_bytes).sum();

        Ok::<_, String>(FileDistributionResponse {
            distributions,
            total_files,
            total_size_bytes: total_size,
        })
    })
    .await;

    match result {
        Ok(Ok(response)) => HttpResponse::Ok().json(response),
        Ok(Err(e)) => HttpResponse::InternalServerError().body(format!("Database error: {}", e)),
        Err(_) => HttpResponse::InternalServerError().body("Blocking error"),
    }
}

/// File detail for a specific storage node
#[derive(Serialize, QueryableByName)]
pub struct StorageNodeFile {
    #[diesel(sql_type = diesel::sql_types::Integer)]
    pub id: i32,
    #[diesel(sql_type = Text)]
    pub filename: String,
    #[diesel(sql_type = Text)]
    pub checksum: String,
    #[diesel(sql_type = diesel::sql_types::Nullable<Text>)]
    pub content_type: Option<String>,
    #[diesel(sql_type = diesel::sql_types::Nullable<BigInt>)]
    pub file_size: Option<i64>,
}

#[derive(Serialize)]
pub struct StorageNodeFilesResponse {
    pub storage_node_url: String,
    pub files: Vec<StorageNodeFile>,
    pub total_count: usize,
}

/// Get files stored on a specific storage node
pub async fn get_storage_node_files(
    pool: web::Data<Pool<ConnectionManager<PgConnection>>>,
    path: web::Path<String>,
) -> impl Responder {
    // Actix-web already decodes URL path parameters
    let storage_url = path.into_inner();

    let pool_clone = pool.clone();
    let storage_url_clone = storage_url.clone();

    let result = web::block(move || {
        let mut conn = pool_clone.get().map_err(|e| e.to_string())?;

        let files: Vec<StorageNodeFile> = diesel::sql_query(
            r#"
            SELECT
                f.id,
                f.filename,
                f.checksum,
                f.content_type,
                f.file_size
            FROM files f
            INNER JOIN file_locations fl ON f.checksum = fl.file_checksum
            WHERE fl.storage_node_url = $1
            ORDER BY f.id DESC
            LIMIT 100
            "#
        )
        .bind::<Text, _>(&storage_url_clone)
        .load(&mut conn)
        .map_err(|e| e.to_string())?;

        let count = files.len();
        Ok::<_, String>(StorageNodeFilesResponse {
            storage_node_url: storage_url_clone,
            files,
            total_count: count,
        })
    })
    .await;

    match result {
        Ok(Ok(response)) => HttpResponse::Ok().json(response),
        Ok(Err(e)) => HttpResponse::InternalServerError().body(format!("Database error: {}", e)),
        Err(_) => HttpResponse::InternalServerError().body("Blocking error"),
    }
}
