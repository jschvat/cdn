//! Comprehensive logging infrastructure for CDN
//!
//! Provides configurable logging with:
//! - In-memory ring buffer for recent logs
//! - Categorized logs (edge, storage, backend, auth, files)
//! - Runtime log level control
//! - API access for admin panel

use chrono::{DateTime, Utc};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;

/// Maximum number of log entries to keep in memory per category
const MAX_LOG_ENTRIES: usize = 1000;

/// Log severity levels
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub enum LogLevel {
    Trace = 0,
    Debug = 1,
    Info = 2,
    Warn = 3,
    Error = 4,
}

impl std::fmt::Display for LogLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LogLevel::Trace => write!(f, "TRACE"),
            LogLevel::Debug => write!(f, "DEBUG"),
            LogLevel::Info => write!(f, "INFO"),
            LogLevel::Warn => write!(f, "WARN"),
            LogLevel::Error => write!(f, "ERROR"),
        }
    }
}

impl From<&str> for LogLevel {
    fn from(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "trace" => LogLevel::Trace,
            "debug" => LogLevel::Debug,
            "info" => LogLevel::Info,
            "warn" | "warning" => LogLevel::Warn,
            "error" => LogLevel::Error,
            _ => LogLevel::Info,
        }
    }
}

/// Log categories for filtering
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LogCategory {
    Edge,
    Storage,
    Backend,
    Auth,
    Files,
    Database,
    Cache,
    Jobs,
    Registry,
    All,
}

impl std::fmt::Display for LogCategory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LogCategory::Edge => write!(f, "edge"),
            LogCategory::Storage => write!(f, "storage"),
            LogCategory::Backend => write!(f, "backend"),
            LogCategory::Auth => write!(f, "auth"),
            LogCategory::Files => write!(f, "files"),
            LogCategory::Database => write!(f, "database"),
            LogCategory::Cache => write!(f, "cache"),
            LogCategory::Jobs => write!(f, "jobs"),
            LogCategory::Registry => write!(f, "registry"),
            LogCategory::All => write!(f, "all"),
        }
    }
}

impl From<&str> for LogCategory {
    fn from(s: &str) -> Self {
        match s.to_lowercase().as_str() {
            "edge" => LogCategory::Edge,
            "storage" => LogCategory::Storage,
            "backend" => LogCategory::Backend,
            "auth" => LogCategory::Auth,
            "files" => LogCategory::Files,
            "database" | "db" => LogCategory::Database,
            "cache" => LogCategory::Cache,
            "jobs" | "job" => LogCategory::Jobs,
            "registry" => LogCategory::Registry,
            _ => LogCategory::All,
        }
    }
}

/// A single log entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry {
    pub id: u64,
    pub timestamp: DateTime<Utc>,
    pub level: LogLevel,
    pub category: LogCategory,
    pub message: String,
    pub source: Option<String>,
    pub request_id: Option<String>,
    pub user_id: Option<i32>,
    pub metadata: Option<serde_json::Value>,
}

/// Thread-safe log storage with ring buffer
pub struct LogStore {
    entries: RwLock<VecDeque<LogEntry>>,
    next_id: AtomicUsize,
    min_level: RwLock<LogLevel>,
    enabled_categories: RwLock<Vec<LogCategory>>,
    verbose_mode: AtomicBool,
}

impl LogStore {
    pub fn new() -> Self {
        Self {
            entries: RwLock::new(VecDeque::with_capacity(MAX_LOG_ENTRIES)),
            next_id: AtomicUsize::new(1),
            min_level: RwLock::new(LogLevel::Info),
            enabled_categories: RwLock::new(vec![LogCategory::All]),
            verbose_mode: AtomicBool::new(false),
        }
    }

    /// Initialize from environment variables
    pub fn from_env() -> Self {
        let store = Self::new();

        // LOG_LEVEL env var
        if let Ok(level) = std::env::var("LOG_LEVEL") {
            *store.min_level.write() = LogLevel::from(level.as_str());
        }

        // VERBOSE_LOGGING env var
        if let Ok(verbose) = std::env::var("VERBOSE_LOGGING") {
            store.verbose_mode.store(
                verbose == "1" || verbose.to_lowercase() == "true",
                Ordering::SeqCst
            );
        }

        // LOG_CATEGORIES env var (comma-separated)
        if let Ok(categories) = std::env::var("LOG_CATEGORIES") {
            let cats: Vec<LogCategory> = categories
                .split(',')
                .map(|s| LogCategory::from(s.trim()))
                .collect();
            if !cats.is_empty() {
                *store.enabled_categories.write() = cats;
            }
        }

        store
    }

    /// Add a log entry
    pub fn log(&self, entry: LogEntry) {
        // Check minimum level
        if entry.level < *self.min_level.read() {
            return;
        }

        // Check category filter
        let enabled = self.enabled_categories.read();
        if !enabled.contains(&LogCategory::All) && !enabled.contains(&entry.category) {
            return;
        }

        // Also output to tracing if verbose
        if self.verbose_mode.load(Ordering::SeqCst) {
            match entry.level {
                LogLevel::Trace => tracing::trace!("[{}] {}", entry.category, entry.message),
                LogLevel::Debug => tracing::debug!("[{}] {}", entry.category, entry.message),
                LogLevel::Info => tracing::info!("[{}] {}", entry.category, entry.message),
                LogLevel::Warn => tracing::warn!("[{}] {}", entry.category, entry.message),
                LogLevel::Error => tracing::error!("[{}] {}", entry.category, entry.message),
            }
        }

        let mut entries = self.entries.write();

        // Remove oldest if at capacity
        if entries.len() >= MAX_LOG_ENTRIES {
            entries.pop_front();
        }

        entries.push_back(entry);
    }

    /// Create and add a log entry with builder pattern
    pub fn add(
        &self,
        level: LogLevel,
        category: LogCategory,
        message: impl Into<String>,
    ) -> LogEntryBuilder {
        LogEntryBuilder {
            store: self,
            id: self.next_id.fetch_add(1, Ordering::SeqCst) as u64,
            level,
            category,
            message: message.into(),
            source: None,
            request_id: None,
            user_id: None,
            metadata: None,
        }
    }

    /// Get logs with optional filtering
    pub fn get_logs(&self, filter: LogFilter) -> Vec<LogEntry> {
        let entries = self.entries.read();

        entries
            .iter()
            .filter(|e| {
                // Level filter
                if let Some(min_level) = filter.min_level {
                    if e.level < min_level {
                        return false;
                    }
                }

                // Category filter
                if let Some(ref category) = filter.category {
                    if *category != LogCategory::All && e.category != *category {
                        return false;
                    }
                }

                // Time range filter
                if let Some(since) = filter.since {
                    if e.timestamp < since {
                        return false;
                    }
                }

                if let Some(until) = filter.until {
                    if e.timestamp > until {
                        return false;
                    }
                }

                // Search filter
                if let Some(ref search) = filter.search {
                    if !e.message.to_lowercase().contains(&search.to_lowercase()) {
                        return false;
                    }
                }

                // User ID filter
                if let Some(user_id) = filter.user_id {
                    if e.user_id != Some(user_id) {
                        return false;
                    }
                }

                // Server URL filter (in metadata)
                if let Some(ref server_url) = filter.server_url {
                    if let Some(ref metadata) = e.metadata {
                        if let Some(entry_server_url) = metadata.get("server_url").and_then(|v| v.as_str()) {
                            if entry_server_url != server_url {
                                return false;
                            }
                        } else {
                            return false;
                        }
                    } else {
                        return false;
                    }
                }

                true
            })
            .skip(filter.offset.unwrap_or(0))
            .take(filter.limit.unwrap_or(100))
            .cloned()
            .collect()
    }

    /// Get log counts by category
    pub fn get_counts(&self) -> LogCounts {
        let entries = self.entries.read();

        let mut counts = LogCounts::default();

        for entry in entries.iter() {
            counts.total += 1;
            match entry.category {
                LogCategory::Edge => counts.edge += 1,
                LogCategory::Storage => counts.storage += 1,
                LogCategory::Backend => counts.backend += 1,
                LogCategory::Auth => counts.auth += 1,
                LogCategory::Files => counts.files += 1,
                LogCategory::Database => counts.database += 1,
                LogCategory::Cache => counts.cache += 1,
                LogCategory::Jobs => counts.jobs += 1,
                LogCategory::Registry => counts.registry += 1,
                LogCategory::All => {}
            }

            match entry.level {
                LogLevel::Error => counts.errors += 1,
                LogLevel::Warn => counts.warnings += 1,
                _ => {}
            }
        }

        counts
    }

    /// Clear all logs
    pub fn clear(&self) {
        self.entries.write().clear();
    }

    /// Set minimum log level
    pub fn set_level(&self, level: LogLevel) {
        *self.min_level.write() = level;
    }

    /// Get current minimum log level
    pub fn get_level(&self) -> LogLevel {
        *self.min_level.read()
    }

    /// Enable/disable verbose mode
    pub fn set_verbose(&self, verbose: bool) {
        self.verbose_mode.store(verbose, Ordering::SeqCst);
    }

    /// Check if verbose mode is enabled
    pub fn is_verbose(&self) -> bool {
        self.verbose_mode.load(Ordering::SeqCst)
    }

    /// Set enabled categories
    pub fn set_categories(&self, categories: Vec<LogCategory>) {
        *self.enabled_categories.write() = categories;
    }

    /// Get enabled categories
    pub fn get_categories(&self) -> Vec<LogCategory> {
        self.enabled_categories.read().clone()
    }
}

impl Default for LogStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Builder for creating log entries
pub struct LogEntryBuilder<'a> {
    store: &'a LogStore,
    id: u64,
    level: LogLevel,
    category: LogCategory,
    message: String,
    source: Option<String>,
    request_id: Option<String>,
    user_id: Option<i32>,
    metadata: Option<serde_json::Value>,
}

impl<'a> LogEntryBuilder<'a> {
    pub fn source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }

    pub fn request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }

    pub fn user_id(mut self, user_id: i32) -> Self {
        self.user_id = Some(user_id);
        self
    }

    pub fn metadata(mut self, metadata: serde_json::Value) -> Self {
        self.metadata = Some(metadata);
        self
    }

    pub fn send(self) {
        let entry = LogEntry {
            id: self.id,
            timestamp: Utc::now(),
            level: self.level,
            category: self.category,
            message: self.message,
            source: self.source,
            request_id: self.request_id,
            user_id: self.user_id,
            metadata: self.metadata,
        };
        self.store.log(entry);
    }
}

/// Filter options for querying logs
#[derive(Debug, Default, Clone, Deserialize)]
pub struct LogFilter {
    pub min_level: Option<LogLevel>,
    pub category: Option<LogCategory>,
    pub since: Option<DateTime<Utc>>,
    pub until: Option<DateTime<Utc>>,
    pub search: Option<String>,
    pub user_id: Option<i32>,
    pub server_url: Option<String>,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

/// Log counts by category
#[derive(Debug, Default, Clone, Serialize)]
pub struct LogCounts {
    pub total: usize,
    pub edge: usize,
    pub storage: usize,
    pub backend: usize,
    pub auth: usize,
    pub files: usize,
    pub database: usize,
    pub cache: usize,
    pub jobs: usize,
    pub registry: usize,
    pub errors: usize,
    pub warnings: usize,
}

/// Response for log configuration
#[derive(Debug, Serialize)]
pub struct LogConfig {
    pub min_level: LogLevel,
    pub verbose: bool,
    pub categories: Vec<LogCategory>,
    pub max_entries: usize,
}

/// Global log store instance
lazy_static::lazy_static! {
    pub static ref LOGS: Arc<LogStore> = Arc::new(LogStore::from_env());
}

// Convenience macros for logging
#[macro_export]
macro_rules! cdn_log {
    ($level:expr, $category:expr, $($arg:tt)*) => {
        $crate::logging::LOGS.add($level, $category, format!($($arg)*)).send()
    };
}

#[macro_export]
macro_rules! cdn_log_trace {
    ($category:expr, $($arg:tt)*) => {
        $crate::cdn_log!($crate::logging::LogLevel::Trace, $category, $($arg)*)
    };
}

#[macro_export]
macro_rules! cdn_log_debug {
    ($category:expr, $($arg:tt)*) => {
        $crate::cdn_log!($crate::logging::LogLevel::Debug, $category, $($arg)*)
    };
}

#[macro_export]
macro_rules! cdn_log_info {
    ($category:expr, $($arg:tt)*) => {
        $crate::cdn_log!($crate::logging::LogLevel::Info, $category, $($arg)*)
    };
}

#[macro_export]
macro_rules! cdn_log_warn {
    ($category:expr, $($arg:tt)*) => {
        $crate::cdn_log!($crate::logging::LogLevel::Warn, $category, $($arg)*)
    };
}

#[macro_export]
macro_rules! cdn_log_error {
    ($category:expr, $($arg:tt)*) => {
        $crate::cdn_log!($crate::logging::LogLevel::Error, $category, $($arg)*)
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_log_store() {
        let store = LogStore::new();
        store.set_level(LogLevel::Debug);

        store.add(LogLevel::Info, LogCategory::Backend, "Test message").send();

        let logs = store.get_logs(LogFilter::default());
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].message, "Test message");
    }

    #[test]
    fn test_log_filtering() {
        let store = LogStore::new();
        store.set_level(LogLevel::Debug);

        store.add(LogLevel::Info, LogCategory::Edge, "Edge log").send();
        store.add(LogLevel::Warn, LogCategory::Storage, "Storage warning").send();
        store.add(LogLevel::Error, LogCategory::Backend, "Backend error").send();

        let filter = LogFilter {
            category: Some(LogCategory::Edge),
            ..Default::default()
        };

        let logs = store.get_logs(filter);
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].category, LogCategory::Edge);
    }
}
