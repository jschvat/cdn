use actix_web::{web, HttpResponse, Responder};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

use crate::service_registry::{ServiceInfo, ServiceRegistry, ServiceStatus, ServiceType};

#[derive(Debug, Deserialize)]
pub struct RegisterRequest {
    pub service_type: ServiceType,
    pub url: String,
    pub hostname: String,
    pub port: u16,
    #[serde(default)]
    pub metadata: HashMap<String, String>,
}

#[derive(Debug, Serialize)]
pub struct RegisterResponse {
    pub success: bool,
    pub service_id: String,
    pub message: String,
}

#[derive(Debug, Deserialize)]
pub struct HeartbeatRequest {
    pub service_id: String,
}

#[derive(Debug, Serialize)]
pub struct HeartbeatResponse {
    pub success: bool,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct ServicesResponse {
    pub services: Vec<ServiceInfo>,
    pub count: usize,
}

#[derive(Debug, Serialize)]
pub struct AllServicesResponse {
    pub services: HashMap<String, ServiceInfo>,
    pub count: usize,
}

/// Register a new service or update existing one
pub async fn register_service(
    req: web::Json<RegisterRequest>,
    registry: web::Data<Arc<ServiceRegistry>>,
) -> impl Responder {
    // Generate service ID based on type and URL
    let service_id = format!("{}:{}", req.hostname, req.port);

    let service_info = ServiceInfo {
        service_type: req.service_type.clone(),
        url: req.url.clone(),
        hostname: req.hostname.clone(),
        port: req.port,
        status: ServiceStatus::Healthy,
        last_heartbeat: Utc::now(),
        metadata: req.metadata.clone(),
    };

    registry.register(service_id.clone(), service_info);

    HttpResponse::Ok().json(RegisterResponse {
        success: true,
        service_id,
        message: "Service registered successfully".to_string(),
    })
}

/// Handle heartbeat from a service
pub async fn heartbeat(
    req: web::Json<HeartbeatRequest>,
    registry: web::Data<Arc<ServiceRegistry>>,
) -> impl Responder {
    let success = registry.heartbeat(&req.service_id);

    if success {
        HttpResponse::Ok().json(HeartbeatResponse {
            success: true,
            message: "Heartbeat recorded".to_string(),
        })
    } else {
        HttpResponse::NotFound().json(HeartbeatResponse {
            success: false,
            message: "Service not found. Please register first.".to_string(),
        })
    }
}

/// Deregister a service
pub async fn deregister_service(
    service_id: web::Path<String>,
    registry: web::Data<Arc<ServiceRegistry>>,
) -> impl Responder {
    let success = registry.deregister(&service_id);

    if success {
        HttpResponse::Ok().json(serde_json::json!({
            "success": true,
            "message": "Service deregistered successfully"
        }))
    } else {
        HttpResponse::NotFound().json(serde_json::json!({
            "success": false,
            "message": "Service not found"
        }))
    }
}

/// Get all services of a specific type
pub async fn get_services(
    service_type: web::Path<String>,
    registry: web::Data<Arc<ServiceRegistry>>,
) -> impl Responder {
    let svc_type = match service_type.as_str() {
        "storage" => ServiceType::Storage,
        "edge" => ServiceType::Edge,
        _ => {
            return HttpResponse::BadRequest().json(serde_json::json!({
                "error": "Invalid service type. Use 'storage' or 'edge'"
            }));
        }
    };

    let services = registry.get_services_by_type(svc_type);
    let count = services.len();

    HttpResponse::Ok().json(ServicesResponse { services, count })
}

/// Get all healthy services of a specific type
pub async fn get_healthy_services(
    service_type: web::Path<String>,
    registry: web::Data<Arc<ServiceRegistry>>,
) -> impl Responder {
    let svc_type = match service_type.as_str() {
        "storage" => ServiceType::Storage,
        "edge" => ServiceType::Edge,
        _ => {
            return HttpResponse::BadRequest().json(serde_json::json!({
                "error": "Invalid service type. Use 'storage' or 'edge'"
            }));
        }
    };

    let services = registry.get_healthy_services(svc_type);
    let count = services.len();

    HttpResponse::Ok().json(ServicesResponse { services, count })
}

/// Get all registered services
pub async fn get_all_services(
    registry: web::Data<Arc<ServiceRegistry>>,
) -> impl Responder {
    let services = registry.get_all_services();
    let count = services.len();

    HttpResponse::Ok().json(AllServicesResponse { services, count })
}

/// Get a specific service info
pub async fn get_service(
    service_id: web::Path<String>,
    registry: web::Data<Arc<ServiceRegistry>>,
) -> impl Responder {
    match registry.get_service(&service_id) {
        Some(service) => HttpResponse::Ok().json(service),
        None => HttpResponse::NotFound().json(serde_json::json!({
            "error": "Service not found"
        })),
    }
}
