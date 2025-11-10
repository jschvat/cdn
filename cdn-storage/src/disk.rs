use std::path::Path;
use tokio::fs;

/// Get disk statistics for the given path
pub fn get_disk_stats(_path: &Path) -> Result<(u64, u64, u64, f64), String> {
    let disk_info = sys_info::disk_info().map_err(|e| e.to_string())?;

    let total = disk_info.total * 1024; // Convert from KB to bytes
    let free = disk_info.free * 1024;
    let used = total - free;
    let usage_percent = (used as f64 / total as f64) * 100.0;

    Ok((total, free, used, usage_percent))
}

/// Count the number of files in a directory
pub async fn count_files(dir: &Path) -> Result<u64, std::io::Error> {
    let mut count = 0u64;
    let mut entries = fs::read_dir(dir).await?;

    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        if path.is_file() {
            count += 1;
        }
    }

    Ok(count)
}
