use actix_files::Files;
use actix_web::{web, App, HttpResponse, HttpServer, Responder};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use sysinfo::System;

#[derive(Debug, Serialize, Clone)]
struct ServiceStatus {
    name: String,
    service_key: String,
    running: bool,
    pid: Option<u32>,
    port: Option<u16>,
    binary_path: String,
    health: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct RegistryResponse {
    services: HashMap<String, RegistryServiceInfo>,
    count: usize,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct RegistryServiceInfo {
    service_type: String,
    url: String,
    hostname: String,
    port: u16,
    status: String,
    last_heartbeat: String,
    metadata: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct ServiceAction {
    service: String,
}

struct AppState {
    base_dir: PathBuf,
    api_url: String,
}

impl AppState {
    fn new() -> Self {
        Self {
            base_dir: PathBuf::from("/media/jason/Array21/Development/gemini/cdn"),
            api_url: "http://127.0.0.1:8080".to_string(),
        }
    }

    fn get_service_info(&self, service_key: &str) -> Option<(String, String, u16, PathBuf, PathBuf)> {
        match service_key {
            "backend" => Some((
                "Backend API".to_string(),
                "cdn".to_string(),
                8080,
                self.base_dir.join("cdn/target/release/cdn"),
                self.base_dir.join("cdn"),
            )),
            "frontend" => Some((
                "Frontend".to_string(),
                "node".to_string(),
                3000,
                PathBuf::from("/usr/bin/node"),
                self.base_dir.join("frontend"),
            )),
            "edge" => Some((
                "Edge Server".to_string(),
                "cdn-edge".to_string(),
                8081,
                self.base_dir.join("cdn-edge/target/release/cdn-edge"),
                self.base_dir.join("cdn-edge"),
            )),
            "storage" => Some((
                "Storage Server".to_string(),
                "cdn-storage".to_string(),
                8083,
                self.base_dir.join("cdn-storage/target/release/cdn-storage"),
                self.base_dir.join("cdn-storage"),
            )),
            _ => None,
        }
    }

    fn find_process(&self, binary_name: &str, service_key: &str) -> Option<u32> {
        let mut system = System::new_all();
        system.refresh_all();

        if service_key == "frontend" {
            for (pid, process) in system.processes() {
                let cmd_str = process.cmd().join(" ");
                if cmd_str.contains("next") && (cmd_str.contains("dev") || cmd_str.contains("start")) {
                    return Some(u32::from(pid.as_u32()));
                }
            }
            return None;
        }

        for (pid, process) in system.processes() {
            if process.name().contains(binary_name) {
                return Some(u32::from(pid.as_u32()));
            }
        }

        None
    }

    async fn check_health(&self, url: &str) -> String {
        match reqwest::get(url).await {
            Ok(resp) if resp.status().is_success() => "Healthy".to_string(),
            Ok(resp) => format!("Error ({})", resp.status()),
            Err(_) => "Unreachable".to_string(),
        }
    }

    async fn get_service_status(&self, service_key: &str) -> Option<ServiceStatus> {
        let (name, binary_name, port, binary_path, _work_dir) = self.get_service_info(service_key)?;

        let pid = self.find_process(&binary_name, service_key);
        let running = pid.is_some();

        let health = if running {
            match service_key {
                "backend" => self.check_health("http://127.0.0.1:8080/health").await,
                "edge" => self.check_health("http://127.0.0.1:8081/health").await,
                "storage" => self.check_health("http://127.0.0.1:8083/health").await,
                "frontend" => "Running".to_string(),
                _ => "Unknown".to_string(),
            }
        } else {
            "Stopped".to_string()
        };

        Some(ServiceStatus {
            name,
            service_key: service_key.to_string(),
            running,
            pid,
            port: Some(port),
            binary_path: binary_path.to_string_lossy().to_string(),
            health,
        })
    }

    fn start_service(&self, service_key: &str) -> Result<String, String> {
        let (name, _binary_name, _port, binary_path, work_dir) = self
            .get_service_info(service_key)
            .ok_or_else(|| "Unknown service".to_string())?;

        let pid = self.find_process(_binary_name.as_str(), service_key);
        if pid.is_some() {
            return Err(format!("{} is already running", name));
        }

        let log_file = format!("/tmp/{}.log", service_key);

        let result = match service_key {
            "frontend" => Command::new("npm")
                .args(["run", "dev"])
                .current_dir(&work_dir)
                .stdout(Stdio::from(std::fs::File::create(&log_file).unwrap()))
                .stderr(Stdio::from(
                    std::fs::OpenOptions::new()
                        .append(true)
                        .open(&log_file)
                        .unwrap(),
                ))
                .spawn(),
            _ => Command::new("nohup")
                .arg(&binary_path)
                .current_dir(&work_dir)
                .stdout(Stdio::from(std::fs::File::create(&log_file).unwrap()))
                .stderr(Stdio::from(
                    std::fs::OpenOptions::new()
                        .append(true)
                        .open(&log_file)
                        .unwrap(),
                ))
                .spawn(),
        };

        match result {
            Ok(_) => {
                std::thread::sleep(std::time::Duration::from_secs(2));
                let new_pid = self.find_process(_binary_name.as_str(), service_key);
                if new_pid.is_some() {
                    Ok(format!("{} started successfully", name))
                } else {
                    Err(format!("Failed to start {}", name))
                }
            }
            Err(e) => Err(format!("Failed to start {}: {}", name, e)),
        }
    }

    fn stop_service(&self, service_key: &str) -> Result<String, String> {
        let (name, binary_name, _port, _binary_path, _work_dir) = self
            .get_service_info(service_key)
            .ok_or_else(|| "Unknown service".to_string())?;

        let pid = self.find_process(&binary_name, service_key);
        if pid.is_none() {
            return Err(format!("{} is not running", name));
        }

        let pid = pid.unwrap();
        let result = Command::new("kill").arg(pid.to_string()).status();

        match result {
            Ok(_) => {
                std::thread::sleep(std::time::Duration::from_secs(1));
                let still_running = self.find_process(&binary_name, service_key);
                if still_running.is_none() {
                    Ok(format!("{} stopped successfully", name))
                } else {
                    // Force kill
                    let _ = Command::new("kill")
                        .args(["-9", &pid.to_string()])
                        .status();
                    Ok(format!("{} stopped (force killed)", name))
                }
            }
            Err(e) => Err(format!("Failed to stop {}: {}", name, e)),
        }
    }
}

async fn get_all_status(state: web::Data<AppState>) -> impl Responder {
    let mut statuses = Vec::new();

    for service in &["backend", "frontend", "edge", "storage"] {
        if let Some(status) = state.get_service_status(service).await {
            statuses.push(status);
        }
    }

    HttpResponse::Ok().json(statuses)
}

async fn get_registry(state: web::Data<AppState>) -> impl Responder {
    let url = format!("{}/api/registry/services", state.api_url);

    match reqwest::get(&url).await {
        Ok(response) if response.status().is_success() => {
            match response.json::<RegistryResponse>().await {
                Ok(registry) => HttpResponse::Ok().json(registry),
                Err(_) => HttpResponse::InternalServerError().json(serde_json::json!({
                    "error": "Failed to parse registry response"
                })),
            }
        }
        Ok(response) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": format!("Registry returned error: {}", response.status())
        })),
        Err(e) => HttpResponse::InternalServerError().json(serde_json::json!({
            "error": format!("Failed to fetch registry: {}", e)
        })),
    }
}

async fn start_service(
    state: web::Data<AppState>,
    action: web::Json<ServiceAction>,
) -> impl Responder {
    match state.start_service(&action.service) {
        Ok(msg) => HttpResponse::Ok().json(serde_json::json!({"success": true, "message": msg})),
        Err(e) => {
            HttpResponse::BadRequest().json(serde_json::json!({"success": false, "error": e}))
        }
    }
}

async fn stop_service(
    state: web::Data<AppState>,
    action: web::Json<ServiceAction>,
) -> impl Responder {
    match state.stop_service(&action.service) {
        Ok(msg) => HttpResponse::Ok().json(serde_json::json!({"success": true, "message": msg})),
        Err(e) => {
            HttpResponse::BadRequest().json(serde_json::json!({"success": false, "error": e}))
        }
    }
}

async fn restart_service(
    state: web::Data<AppState>,
    action: web::Json<ServiceAction>,
) -> impl Responder {
    // Stop first
    let _ = state.stop_service(&action.service);
    std::thread::sleep(std::time::Duration::from_secs(1));

    // Then start
    match state.start_service(&action.service) {
        Ok(msg) => HttpResponse::Ok().json(serde_json::json!({"success": true, "message": msg})),
        Err(e) => {
            HttpResponse::BadRequest().json(serde_json::json!({"success": false, "error": e}))
        }
    }
}

async fn get_logs(path: web::Path<String>) -> impl Responder {
    let service = path.into_inner();
    let log_file = format!("/tmp/{}.log", service);

    match std::fs::read_to_string(&log_file) {
        Ok(content) => {
            let lines: Vec<&str> = content.lines().rev().take(100).collect();
            let recent_logs = lines.into_iter().rev().collect::<Vec<&str>>().join("\n");
            HttpResponse::Ok().json(serde_json::json!({"logs": recent_logs}))
        }
        Err(_) => HttpResponse::NotFound().json(serde_json::json!({"error": "Log file not found"})),
    }
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt::init();

    let state = web::Data::new(AppState::new());

    println!("🚀 Server Manager GUI starting on http://127.0.0.1:7001");
    println!("📊 Open http://127.0.0.1:7001 in your browser");

    HttpServer::new(move || {
        App::new()
            .app_data(state.clone())
            .route("/api/status", web::get().to(get_all_status))
            .route("/api/registry", web::get().to(get_registry))
            .route("/api/start", web::post().to(start_service))
            .route("/api/stop", web::post().to(stop_service))
            .route("/api/restart", web::post().to(restart_service))
            .route("/api/logs/{service}", web::get().to(get_logs))
            .service(Files::new("/", "./static").index_file("index.html"))
    })
    .bind(("127.0.0.1", 7001))?
    .run()
    .await
}
