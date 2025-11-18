use crate::config::AppConfig;
use std::sync::Arc;
use std::time::Duration;
use tokio::fs;
use tokio::io::AsyncWriteExt;
use tracing::{error, info};

pub struct PrefetchWorker {
    config: Arc<AppConfig>,
}

impl PrefetchWorker {
    pub fn new(config: Arc<AppConfig>) -> Self {
        Self { config }
    }

    pub async fn run(&self) {
        info!("Prefetch worker started, checking for new files every {} seconds", self.config.prefetch_interval_s);

        loop {
            tokio::time::sleep(Duration::from_secs(self.config.prefetch_interval_s)).await;

            if let Err(e) = self.fetch_popular_files().await {
                error!("Failed to prefetch files: {}", e);
            }
        }
    }

    async fn fetch_popular_files(&self) -> Result<(), String> {
        // Request list of popular/recent files from origin
        let url = format!("{}/admin/popular-files", self.config.origin_url);
        let client = self.config.get_http_client();

        let response = client
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.config.admin_token))
            .send()
            .await
            .map_err(|e| format!("Failed to fetch popular files list: {}", e))?;

        if !response.status().is_success() {
            return Err(format!("Origin returned status: {}", response.status()));
        }

        let files: Vec<String> = response
            .json()
            .await
            .map_err(|e| format!("Failed to parse response: {}", e))?;

        info!("Prefetching {} files", files.len());

        for file_path in files {
            // Check if already cached
            let cache_path = self.config.cache_dir.join(&file_path);
            if cache_path.exists() {
                continue;
            }

            // Fetch and cache the file
            if let Err(e) = self.prefetch_file(&file_path).await {
                error!("Failed to prefetch {}: {}", file_path, e);
            }
        }

        Ok(())
    }

    async fn prefetch_file(&self, file_path: &str) -> Result<(), String> {
        let url = format!("{}/media/{}", self.config.origin_url, file_path);
        let client = self.config.get_http_client();

        let response = client
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("HTTP request failed: {}", e))?;

        if !response.status().is_success() {
            return Err(format!("Origin returned status: {}", response.status()));
        }

        let cache_path = self.config.cache_dir.join(file_path);

        // Create parent directories
        if let Some(parent) = cache_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|e| format!("Failed to create directory: {}", e))?;
        }

        // Write file to cache
        let bytes = response
            .bytes()
            .await
            .map_err(|e| format!("Failed to read response body: {}", e))?;

        fs::write(&cache_path, &bytes)
            .await
            .map_err(|e| format!("Failed to write file: {}", e))?;

        info!("Prefetched: {}", file_path);
        Ok(())
    }
}
