//! Log management API endpoints
//!
//! Provides admin access to view and manage logs

use actix_web::{web, HttpResponse, Responder};
use serde::{Deserialize, Serialize};

use crate::auth::UserAuth;
use crate::logging::{LogCategory, LogConfig, LogCounts, LogEntry, LogFilter, LogLevel, LOGS};

/// Query parameters for fetching logs
#[derive(Debug, Deserialize)]
pub struct LogQueryParams {
    pub level: Option<String>,
    pub category: Option<String>,
    pub since: Option<String>,
    pub until: Option<String>,
    pub search: Option<String>,
    pub user_id: Option<i32>,
    pub server_url: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// Response for log listing
#[derive(Debug, Serialize)]
pub struct LogsResponse {
    pub logs: Vec<LogEntry>,
    pub total: usize,
    pub counts: LogCounts,
}

/// Request to update log configuration
#[derive(Debug, Deserialize)]
pub struct UpdateLogConfigRequest {
    pub level: Option<String>,
    pub verbose: Option<bool>,
    pub categories: Option<Vec<String>>,
}

/// Get logs with optional filtering
pub async fn get_logs(
    query: web::Query<LogQueryParams>,
    _auth: UserAuth,
) -> impl Responder {
    let filter = LogFilter {
        min_level: query.level.as_ref().map(|s| LogLevel::from(s.as_str())),
        category: query.category.as_ref().map(|s| LogCategory::from(s.as_str())),
        since: query.since.as_ref().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|dt| dt.with_timezone(&chrono::Utc)),
        until: query.until.as_ref().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|dt| dt.with_timezone(&chrono::Utc)),
        search: query.search.clone(),
        user_id: query.user_id,
        server_url: query.server_url.clone(),
        limit: query.limit,
        offset: query.offset,
    };

    let logs = LOGS.get_logs(filter);
    let counts = LOGS.get_counts();

    HttpResponse::Ok().json(LogsResponse {
        total: logs.len(),
        logs,
        counts,
    })
}

/// Get logs for a specific category
pub async fn get_logs_by_category(
    category: web::Path<String>,
    query: web::Query<LogQueryParams>,
    _auth: UserAuth,
) -> impl Responder {
    let cat = LogCategory::from(category.as_str());

    let filter = LogFilter {
        min_level: query.level.as_ref().map(|s| LogLevel::from(s.as_str())),
        category: Some(cat),
        since: query.since.as_ref().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|dt| dt.with_timezone(&chrono::Utc)),
        until: query.until.as_ref().and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|dt| dt.with_timezone(&chrono::Utc)),
        search: query.search.clone(),
        user_id: query.user_id,
        server_url: query.server_url.clone(),
        limit: query.limit,
        offset: query.offset,
    };

    let logs = LOGS.get_logs(filter);
    let counts = LOGS.get_counts();

    HttpResponse::Ok().json(LogsResponse {
        total: logs.len(),
        logs,
        counts,
    })
}

/// Get log counts/summary
pub async fn get_log_counts(_auth: UserAuth) -> impl Responder {
    let counts = LOGS.get_counts();
    HttpResponse::Ok().json(counts)
}

/// Get current log configuration
pub async fn get_log_config(_auth: UserAuth) -> impl Responder {
    let config = LogConfig {
        min_level: LOGS.get_level(),
        verbose: LOGS.is_verbose(),
        categories: LOGS.get_categories(),
        max_entries: 1000,
    };

    HttpResponse::Ok().json(config)
}

/// Update log configuration
pub async fn update_log_config(
    body: web::Json<UpdateLogConfigRequest>,
    _auth: UserAuth,
) -> impl Responder {
    if let Some(ref level) = body.level {
        LOGS.set_level(LogLevel::from(level.as_str()));
        crate::cdn_log_info!(LogCategory::Backend, "Log level changed to: {}", level);
    }

    if let Some(verbose) = body.verbose {
        LOGS.set_verbose(verbose);
        crate::cdn_log_info!(LogCategory::Backend, "Verbose logging set to: {}", verbose);
    }

    if let Some(ref categories) = body.categories {
        let cats: Vec<LogCategory> = categories
            .iter()
            .map(|s| LogCategory::from(s.as_str()))
            .collect();
        LOGS.set_categories(cats);
        crate::cdn_log_info!(LogCategory::Backend, "Log categories updated: {:?}", categories);
    }

    let config = LogConfig {
        min_level: LOGS.get_level(),
        verbose: LOGS.is_verbose(),
        categories: LOGS.get_categories(),
        max_entries: 1000,
    };

    HttpResponse::Ok().json(config)
}

/// Clear all logs
pub async fn clear_logs(_auth: UserAuth) -> impl Responder {
    LOGS.clear();
    crate::cdn_log_info!(LogCategory::Backend, "Logs cleared by admin");

    HttpResponse::Ok().json(serde_json::json!({
        "success": true,
        "message": "Logs cleared"
    }))
}

/// Stream logs (Server-Sent Events) - placeholder for future implementation
pub async fn stream_logs(_auth: UserAuth) -> impl Responder {
    // For now, return a simple response
    // In the future, this could be implemented with actix-web-actors for SSE
    HttpResponse::Ok().json(serde_json::json!({
        "message": "Log streaming not yet implemented. Use polling with GET /admin/logs instead."
    }))
}
