pub mod admin;
pub mod auth;
// pub mod edge;  // Temporarily disabled - needs edge_manager module fixes
pub mod files;
pub mod registry;
pub mod short_links;
pub mod stats;

// Re-export handler functions
pub use admin::{get_storage_nodes, get_edge_status};
pub use auth::{register, login, refresh_token, logout, me};
// pub use edge::{edge_health_report, get_popular_files, push_file_to_edge, get_edge_status, get_nearest_edge};
pub use files::{upload_file, list_files, internal_get_file, download_file, update_file, delete_file, list_variants, resolve_best_variant, reprocess_image};
pub use short_links::{create_short_link, resolve_short_link, list_short_links, resolve_short_link_for_edge};
pub use stats::{cleanup, get_user_stats, cache_stats, health_check};

// Keep utility functions here for shared use
use crate::auth::UserAuth;
use crate::models::File;
use actix_web::HttpRequest;

pub fn can_read_file(rec: &File, user_id: Option<i32>) -> bool {
    // visibility: 0 private, 1 unlisted, 2 public
    if rec.owner_user_id.is_none() {
        return true; // legacy public
    }
    match rec.visibility {
        0 => rec.owner_user_id == user_id, // private - owner only
        1 | 2 => true, // unlisted or public - anyone can read
        _ => rec.owner_user_id == user_id, // unknown visibility - default to private (secure by default)
    }
}

pub fn is_owner(rec: &File, user_id: Option<i32>) -> bool {
    rec.owner_user_id.is_some() && rec.owner_user_id == user_id
}

pub fn auth_user_id(req: &HttpRequest) -> Option<i32> {
    req.headers()
        .get(actix_web::http::header::AUTHORIZATION)
        .and_then(|hv| hv.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .and_then(|t| crate::auth::verify_access(t).ok())
        .map(|c| c.sub)
}
