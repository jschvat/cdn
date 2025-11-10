use diesel::prelude::*;
use diesel::r2d2::{ConnectionManager, Pool};
use diesel::OptionalExtension;

use crate::models::StorageNode;
use crate::schema::storage_nodes;
use crate::types::AppConfig;

/// Select the best storage node based on available disk space
pub async fn select_storage_node(
    pool: &Pool<ConnectionManager<PgConnection>>,
    config: &AppConfig,
) -> Option<String> {
    // Try to get healthy storage nodes from database
    let pool_clone = pool.clone();
    let result = tokio::task::spawn_blocking(move || {
        let mut conn = pool_clone.get().ok()?;

        storage_nodes::table
            .filter(storage_nodes::is_healthy.eq(true))
            .order_by(storage_nodes::disk_available_bytes.desc())
            .first::<StorageNode>(&mut conn)
            .optional()
            .ok()
            .flatten()
    })
    .await
    .ok()
    .flatten();

    if let Some(node) = result {
        tracing::info!("Selected storage node {} with {} bytes available",
            node.url, node.disk_available_bytes.unwrap_or(0));
        return Some(node.url);
    }

    // Fallback to random selection from config if no healthy nodes in database
    if !config.storage_nodes.is_empty() {
        let random_node = config.storage_nodes
            .get(rand::random::<usize>() % config.storage_nodes.len())
            .cloned();
        if let Some(ref node) = random_node {
            tracing::warn!("No healthy storage nodes in database, using random fallback: {}", node);
        }
        return random_node;
    }

    None
}
