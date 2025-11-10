use actix_web::{web, HttpResponse, Responder};
use chrono::Utc;
use crate::metrics::MetricsResponse;
use crate::AppConfig;

pub async fn metrics(config: web::Data<AppConfig>) -> impl Responder {
    let metrics = config.metrics.lock().unwrap().clone();
    let uptime = Utc::now().signed_duration_since(config.start_time);

    let response = MetricsResponse {
        total_requests: metrics.total_requests,
        total_bytes_stored: metrics.total_bytes_stored,
        total_bytes_served: metrics.total_bytes_served,
        put_requests: metrics.put_requests,
        get_requests: metrics.get_requests,
        delete_requests: metrics.delete_requests,
        errors: metrics.errors,
        uptime_seconds: uptime.num_seconds(),
    };

    HttpResponse::Ok().json(response)
}
