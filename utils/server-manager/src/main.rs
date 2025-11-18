use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use colored::*;
use prettytable::{row, Table};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use sysinfo::System;

#[derive(Parser)]
#[command(name = "server-manager")]
#[command(about = "Manage CDN services (backend, frontend, edge, storage)", long_about = None)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show status of all services
    Status,
    /// Start a service
    Start {
        #[arg(value_enum)]
        service: Service,
    },
    /// Stop a service
    Stop {
        #[arg(value_enum)]
        service: Service,
    },
    /// Restart a service
    Restart {
        #[arg(value_enum)]
        service: Service,
    },
    /// Show service registry information
    Registry,
    /// Show health status of all services
    Health,
    /// Stop all services
    StopAll,
    /// Start all services
    StartAll,
}

#[derive(clap::ValueEnum, Clone, Debug)]
enum Service {
    Backend,
    Frontend,
    Edge,
    Storage,
}

#[derive(Debug, Serialize, Deserialize)]
struct RegistryResponse {
    services: std::collections::HashMap<String, ServiceInfo>,
    count: usize,
}

#[derive(Debug, Serialize, Deserialize)]
struct ServiceInfo {
    service_type: String,
    url: String,
    hostname: String,
    port: u16,
    status: String,
    last_heartbeat: String,
    metadata: std::collections::HashMap<String, String>,
}

#[derive(Debug)]
struct ProcessInfo {
    name: String,
    pid: Option<u32>,
    running: bool,
    port: Option<u16>,
    binary_path: String,
    work_dir: String,
}

struct ServiceManager {
    base_dir: PathBuf,
    api_url: String,
}

impl ServiceManager {
    fn new() -> Self {
        let base_dir = PathBuf::from("/media/jason/Array21/Development/gemini/cdn");
        Self {
            base_dir,
            api_url: "http://127.0.0.1:8080".to_string(),
        }
    }

    fn get_process_info(&self, service: &Service) -> ProcessInfo {
        let (name, binary_name, port, binary_path, work_dir) = match service {
            Service::Backend => (
                "Backend API",
                "cdn",
                Some(8080),
                self.base_dir.join("cdn/target/release/cdn"),
                self.base_dir.join("cdn"),
            ),
            Service::Frontend => (
                "Frontend",
                "node",
                Some(3000),
                PathBuf::from("/usr/bin/node"),
                self.base_dir.join("frontend"),
            ),
            Service::Edge => (
                "Edge Server",
                "cdn-edge",
                Some(8081),
                self.base_dir.join("cdn-edge/target/release/cdn-edge"),
                self.base_dir.join("cdn-edge"),
            ),
            Service::Storage => (
                "Storage Server",
                "cdn-storage",
                Some(8083),
                self.base_dir.join("cdn-storage/target/release/cdn-storage"),
                self.base_dir.join("cdn-storage"),
            ),
        };

        let mut system = System::new_all();
        system.refresh_all();

        let pid = self.find_process_by_name(&system, binary_name, port);

        ProcessInfo {
            name: name.to_string(),
            pid,
            running: pid.is_some(),
            port,
            binary_path: binary_path.to_string_lossy().to_string(),
            work_dir: work_dir.to_string_lossy().to_string(),
        }
    }

    fn find_process_by_name(&self, system: &System, name: &str, port: Option<u16>) -> Option<u32> {
        // For frontend, check for npm/node processes in the frontend directory
        if name == "node" {
            for (pid, process) in system.processes() {
                let cmd_str = process.cmd().join(" ");
                if cmd_str.contains("next") && (cmd_str.contains("dev") || cmd_str.contains("start")) {
                    return Some(u32::from(pid.as_u32()));
                }
            }
            return None;
        }

        // For other services, check by binary name
        for (pid, process) in system.processes() {
            if process.name().contains(name) {
                return Some(u32::from(pid.as_u32()));
            }
        }

        // Fallback: check by port if available
        if let Some(port) = port {
            if let Ok(output) = Command::new("lsof")
                .args(["-i", &format!(":{}", port), "-t"])
                .output()
            {
                if let Ok(pid_str) = String::from_utf8(output.stdout) {
                    if let Ok(pid) = pid_str.trim().parse::<u32>() {
                        return Some(pid);
                    }
                }
            }
        }

        None
    }

    fn check_port_status(&self, port: u16) -> bool {
        Command::new("lsof")
            .args(["-i", &format!(":{}", port)])
            .stdout(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    async fn get_registry_info(&self) -> Result<Vec<(String, ServiceInfo)>> {
        let url = format!("{}/api/registry/services", self.api_url);
        let response = reqwest::get(&url)
            .await
            .context("Failed to fetch service registry")?;

        if !response.status().is_success() {
            anyhow::bail!("API returned error: {}", response.status());
        }

        let registry_response = response
            .json::<RegistryResponse>()
            .await
            .context("Failed to parse service registry response")?;

        let services: Vec<(String, ServiceInfo)> = registry_response
            .services
            .into_iter()
            .collect();

        Ok(services)
    }

    fn show_status(&self) {
        println!("\n{}", "=== CDN Services Status ===".bold().cyan());
        println!();

        let mut table = Table::new();
        table.add_row(row![
            "Service".bold(),
            "Status".bold(),
            "PID".bold(),
            "Port".bold(),
            "Binary Path".bold()
        ]);

        for service in &[
            Service::Backend,
            Service::Frontend,
            Service::Edge,
            Service::Storage,
        ] {
            let info = self.get_process_info(service);
            let status = if info.running {
                "Running".green()
            } else {
                "Stopped".red()
            };
            let pid = info
                .pid
                .map(|p| p.to_string())
                .unwrap_or_else(|| "-".to_string());
            let port = info
                .port
                .map(|p| p.to_string())
                .unwrap_or_else(|| "-".to_string());

            table.add_row(row![info.name, status, pid, port, info.binary_path]);
        }

        table.printstd();
        println!();
    }

    async fn show_registry(&self) -> Result<()> {
        println!("\n{}", "=== Service Registry ===".bold().cyan());
        println!();

        match self.get_registry_info().await {
            Ok(services) => {
                if services.is_empty() {
                    println!("{}", "No services registered".yellow());
                    return Ok(());
                }

                let mut table = Table::new();
                table.add_row(row![
                    "Service ID".bold(),
                    "Type".bold(),
                    "URL".bold(),
                    "Port".bold(),
                    "Status".bold(),
                    "Last Heartbeat".bold(),
                    "Metadata".bold()
                ]);

                for (service_id, service) in services {
                    let health = if service.status == "Healthy" {
                        "Healthy".green()
                    } else {
                        "Unhealthy".red()
                    };

                    let metadata = if service.metadata.is_empty() {
                        "-".to_string()
                    } else {
                        service
                            .metadata
                            .iter()
                            .map(|(k, v)| format!("{}: {}", k, v))
                            .collect::<Vec<_>>()
                            .join("\n")
                    };

                    table.add_row(row![
                        service_id,
                        service.service_type,
                        service.url,
                        service.port,
                        health,
                        service.last_heartbeat,
                        metadata
                    ]);
                }

                table.printstd();
            }
            Err(e) => {
                println!("{}", format!("Failed to fetch registry: {}", e).red());
            }
        }

        println!();
        Ok(())
    }

    async fn show_health(&self) -> Result<()> {
        println!("\n{}", "=== Health Status ===".bold().cyan());
        println!();

        let mut table = Table::new();
        table.add_row(row![
            "Service".bold(),
            "Process".bold(),
            "Port".bold(),
            "Health".bold()
        ]);

        // Check each service
        for service in &[
            Service::Backend,
            Service::Frontend,
            Service::Edge,
            Service::Storage,
        ] {
            let info = self.get_process_info(service);
            let process_status = if info.running {
                "Running".green()
            } else {
                "Stopped".red()
            };

            let port_status = if let Some(port) = info.port {
                if self.check_port_status(port) {
                    format!("{} ✓", port).green()
                } else {
                    format!("{} ✗", port).red()
                }
            } else {
                "-".normal()
            };

            // Check HTTP health endpoint if applicable
            let health = match service {
                Service::Backend => {
                    self.check_http_health("http://127.0.0.1:8080/health")
                        .await
                }
                Service::Edge => {
                    self.check_http_health("http://127.0.0.1:8081/health")
                        .await
                }
                Service::Storage => {
                    self.check_http_health("http://127.0.0.1:8083/health")
                        .await
                }
                Service::Frontend => {
                    if info.running {
                        "Running".green()
                    } else {
                        "Down".red()
                    }
                }
            };

            table.add_row(row![info.name, process_status, port_status, health]);
        }

        table.printstd();
        println!();
        Ok(())
    }

    async fn check_http_health(&self, url: &str) -> colored::ColoredString {
        match reqwest::get(url).await {
            Ok(resp) if resp.status().is_success() => "Healthy".green(),
            Ok(resp) => format!("Error ({})", resp.status()).red(),
            Err(_) => "Unreachable".red(),
        }
    }

    fn start_service(&self, service: &Service) -> Result<()> {
        let info = self.get_process_info(service);

        if info.running {
            println!(
                "{}",
                format!("{} is already running (PID: {})", info.name, info.pid.unwrap()).yellow()
            );
            return Ok(());
        }

        println!("{}", format!("Starting {}...", info.name).cyan());

        match service {
            Service::Backend => {
                Command::new("nohup")
                    .arg(&info.binary_path)
                    .current_dir(&info.work_dir)
                    .stdout(Stdio::from(
                        std::fs::File::create("/tmp/cdn.log").unwrap(),
                    ))
                    .stderr(Stdio::from(
                        std::fs::OpenOptions::new()
                            .append(true)
                            .open("/tmp/cdn.log")
                            .unwrap(),
                    ))
                    .spawn()
                    .context("Failed to start backend")?;
            }
            Service::Frontend => {
                Command::new("npm")
                    .args(["run", "dev"])
                    .current_dir(&info.work_dir)
                    .stdout(Stdio::from(
                        std::fs::File::create("/tmp/frontend.log").unwrap(),
                    ))
                    .stderr(Stdio::from(
                        std::fs::OpenOptions::new()
                            .append(true)
                            .open("/tmp/frontend.log")
                            .unwrap(),
                    ))
                    .spawn()
                    .context("Failed to start frontend")?;
            }
            Service::Edge => {
                Command::new("nohup")
                    .arg(&info.binary_path)
                    .current_dir(&info.work_dir)
                    .stdout(Stdio::from(
                        std::fs::File::create("/tmp/edge.log").unwrap(),
                    ))
                    .stderr(Stdio::from(
                        std::fs::OpenOptions::new()
                            .append(true)
                            .open("/tmp/edge.log")
                            .unwrap(),
                    ))
                    .spawn()
                    .context("Failed to start edge server")?;
            }
            Service::Storage => {
                Command::new("nohup")
                    .arg(&info.binary_path)
                    .current_dir(&info.work_dir)
                    .stdout(Stdio::from(
                        std::fs::File::create("/tmp/storage.log").unwrap(),
                    ))
                    .stderr(Stdio::from(
                        std::fs::OpenOptions::new()
                            .append(true)
                            .open("/tmp/storage.log")
                            .unwrap(),
                    ))
                    .spawn()
                    .context("Failed to start storage server")?;
            }
        }

        std::thread::sleep(std::time::Duration::from_secs(2));
        let new_info = self.get_process_info(service);
        if new_info.running {
            println!(
                "{}",
                format!(
                    "✓ {} started successfully (PID: {})",
                    info.name,
                    new_info.pid.unwrap()
                )
                .green()
            );
        } else {
            println!("{}", format!("✗ Failed to start {}", info.name).red());
        }

        Ok(())
    }

    fn stop_service(&self, service: &Service) -> Result<()> {
        let info = self.get_process_info(service);

        if !info.running {
            println!(
                "{}",
                format!("{} is not running", info.name).yellow()
            );
            return Ok(());
        }

        println!("{}", format!("Stopping {}...", info.name).cyan());

        let pid = info.pid.unwrap();
        Command::new("kill")
            .arg(pid.to_string())
            .status()
            .context("Failed to stop service")?;

        std::thread::sleep(std::time::Duration::from_secs(1));

        let new_info = self.get_process_info(service);
        if !new_info.running {
            println!(
                "{}",
                format!("✓ {} stopped successfully", info.name).green()
            );
        } else {
            println!(
                "{}",
                format!("✗ Failed to stop {} gracefully, trying SIGKILL...", info.name).yellow()
            );
            Command::new("kill")
                .args(["-9", &pid.to_string()])
                .status()
                .context("Failed to force stop service")?;
        }

        Ok(())
    }

    fn restart_service(&self, service: &Service) -> Result<()> {
        println!(
            "{}",
            format!("Restarting {}...", self.get_process_info(service).name).cyan()
        );
        self.stop_service(service)?;
        std::thread::sleep(std::time::Duration::from_secs(1));
        self.start_service(service)?;
        Ok(())
    }

    fn stop_all(&self) -> Result<()> {
        println!("\n{}", "Stopping all services...".bold().cyan());
        for service in &[
            Service::Frontend,
            Service::Edge,
            Service::Storage,
            Service::Backend,
        ] {
            let _ = self.stop_service(service);
        }
        Ok(())
    }

    fn start_all(&self) -> Result<()> {
        println!("\n{}", "Starting all services...".bold().cyan());
        for service in &[
            Service::Backend,
            Service::Storage,
            Service::Edge,
            Service::Frontend,
        ] {
            let _ = self.start_service(service);
            std::thread::sleep(std::time::Duration::from_secs(2));
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let manager = ServiceManager::new();

    match cli.command {
        Commands::Status => {
            manager.show_status();
        }
        Commands::Start { service } => {
            manager.start_service(&service)?;
        }
        Commands::Stop { service } => {
            manager.stop_service(&service)?;
        }
        Commands::Restart { service } => {
            manager.restart_service(&service)?;
        }
        Commands::Registry => {
            manager.show_registry().await?;
        }
        Commands::Health => {
            manager.show_health().await?;
        }
        Commands::StopAll => {
            manager.stop_all()?;
        }
        Commands::StartAll => {
            manager.start_all()?;
        }
    }

    Ok(())
}
