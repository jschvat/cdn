use actix_web::{
    body::EitherBody,
    dev::{forward_ready, Service, ServiceRequest, ServiceResponse, Transform},
    Error, HttpResponse,
};
use futures_util::future::LocalBoxFuture;
use std::future::{ready, Ready};
use std::rc::Rc;

/// CSRF Protection Middleware
///
/// Protects against Cross-Site Request Forgery attacks by validating
/// a custom header on state-changing requests (POST, PUT, PATCH, DELETE).
///
/// This is a double-submit cookie pattern alternative that uses a custom header.
/// Since JavaScript running in the browser can read and set custom headers, but
/// attackers from other domains cannot, this provides CSRF protection.
pub struct CsrfProtection;

impl<S, B> Transform<S, ServiceRequest> for CsrfProtection
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<EitherBody<B>>;
    type Error = Error;
    type InitError = ();
    type Transform = CsrfMiddleware<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(CsrfMiddleware {
            service: Rc::new(service),
        }))
    }
}

pub struct CsrfMiddleware<S> {
    service: Rc<S>,
}

impl<S, B> Service<ServiceRequest> for CsrfMiddleware<S>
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
            // Only check state-changing methods
            let method = req.method();
            if method == actix_web::http::Method::POST
                || method == actix_web::http::Method::PUT
                || method == actix_web::http::Method::PATCH
                || method == actix_web::http::Method::DELETE
            {
                // Skip CSRF check for specific paths (like auth endpoints that are already protected)
                let path = req.path();
                let skip_paths = [
                    "/auth/login",
                    "/auth/register",
                    "/auth/refresh",
                    "/api/login",
                    "/api/register",
                    "/api/refresh",
                    "/api/registry/register",
                    "/api/registry/heartbeat",
                    "/admin/edge-health",
                    "/admin/storage-health",
                    "/admin/popular-files",
                ];

                if !skip_paths.iter().any(|&p| path.starts_with(p)) {
                    // Check for custom CSRF header
                    // Common patterns: X-Requested-With, X-CSRF-Token, X-XSRF-TOKEN
                    let has_csrf_header = req
                        .headers()
                        .get("X-Requested-With")
                        .is_some_and(|v| v == "XMLHttpRequest")
                        || req.headers().get("X-CSRF-Token").is_some()
                        || req.headers().get("X-XSRF-TOKEN").is_some();

                    if !has_csrf_header {
                        let (http_req, _) = req.into_parts();
                        let response = HttpResponse::Forbidden()
                            .json(serde_json::json!({
                                "error": "CSRF protection: missing required header"
                            }))
                            .map_into_right_body();
                        return Ok(ServiceResponse::new(http_req, response));
                    }
                }
            }

            service.call(req).await.map(ServiceResponse::map_into_left_body)
        })
    }
}
