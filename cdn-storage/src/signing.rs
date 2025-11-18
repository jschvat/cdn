/// Request signature verification for storage node
///
/// Verifies HMAC-SHA256 signatures on incoming requests to prevent
/// unauthorized access to storage operations.

use actix_web::{
    body::EitherBody,
    dev::{forward_ready, Service, ServiceRequest, ServiceResponse, Transform},
    Error, HttpResponse,
};
use futures_util::future::LocalBoxFuture;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::env;
use std::future::{ready, Ready};
use std::rc::Rc;
use once_cell::sync::Lazy;

type HmacSha256 = Hmac<Sha256>;

static STORAGE_SECRET: Lazy<String> = Lazy::new(|| {
    env::var("STORAGE_SIGNING_SECRET")
        .unwrap_or_else(|_| {
            eprintln!("WARNING: STORAGE_SIGNING_SECRET not set, using insecure default");
            "INSECURE_DEFAULT_SECRET".to_string()
        })
});

/// Verify signature middleware
pub struct SignatureVerification;

impl<S, B> Transform<S, ServiceRequest> for SignatureVerification
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<EitherBody<B>>;
    type Error = Error;
    type InitError = ();
    type Transform = SignatureMiddleware<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(SignatureMiddleware {
            service: Rc::new(service),
        }))
    }
}

pub struct SignatureMiddleware<S> {
    service: Rc<S>,
}

impl<S, B> Service<ServiceRequest> for SignatureMiddleware<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<EitherBody<B>>;
    type Error = Error;
    type Future = LocalBoxFuture<'static, Result<Self::Response, Self::Error>>;

    forward_ready!(service);

    fn call(&self, req: ServiceRequest) -> Self::Future {
        let service = self.service.clone();

        Box::pin(async move {
            // Skip signature check for health/metrics endpoints
            let path = req.path();
            if path == "/health" || path == "/metrics" {
                return service.call(req).await.map(ServiceResponse::map_into_left_body);
            }

            // Extract signature headers
            let signature = req
                .headers()
                .get("X-Storage-Signature")
                .and_then(|v| v.to_str().ok());

            let timestamp = req
                .headers()
                .get("X-Storage-Timestamp")
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.parse::<i64>().ok());

            let body_hash = req
                .headers()
                .get("X-Storage-Body-Hash")
                .and_then(|v| v.to_str().ok());

            // Verify all required headers present
            if signature.is_none() || timestamp.is_none() || body_hash.is_none() {
                let (http_req, _) = req.into_parts();
                let response = HttpResponse::Unauthorized()
                    .json(serde_json::json!({
                        "error": "Missing signature headers"
                    }))
                    .map_into_right_body();
                return Ok(ServiceResponse::new(http_req, response));
            }

            let signature = signature.unwrap();
            let timestamp = timestamp.unwrap();
            let body_hash = body_hash.unwrap();

            // Verify timestamp (5 minute window)
            let now = chrono::Utc::now().timestamp();
            if (now - timestamp).abs() > 300 {
                let (http_req, _) = req.into_parts();
                let response = HttpResponse::Unauthorized()
                    .json(serde_json::json!({
                        "error": "Request timestamp too old or in future"
                    }))
                    .map_into_right_body();
                return Ok(ServiceResponse::new(http_req, response));
            }

            // Compute expected signature
            let method = req.method().as_str();
            let message = format!("{method}{path}{timestamp}{body_hash}");

            let mut mac = match HmacSha256::new_from_slice(STORAGE_SECRET.as_bytes()) {
                Ok(m) => m,
                Err(_) => {
                    let (http_req, _) = req.into_parts();
                    let response = HttpResponse::InternalServerError()
                        .json(serde_json::json!({
                            "error": "Signature verification error"
                        }))
                        .map_into_right_body();
                    return Ok(ServiceResponse::new(http_req, response));
                }
            };

            mac.update(message.as_bytes());
            let result = mac.finalize();
            let expected_signature = hex::encode(result.into_bytes());

            // Verify signature
            if signature != expected_signature {
                let (http_req, _) = req.into_parts();
                let response = HttpResponse::Unauthorized()
                    .json(serde_json::json!({
                        "error": "Invalid signature"
                    }))
                    .map_into_right_body();
                return Ok(ServiceResponse::new(http_req, response));
            }

            // Signature valid, proceed with request
            service.call(req).await.map(ServiceResponse::map_into_left_body)
        })
    }
}
