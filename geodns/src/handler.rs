use async_trait::async_trait;
use maxminddb::geoip2;
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Arc;
use tracing::{debug, info, warn};
use trust_dns_server::authority::MessageResponseBuilder;
use trust_dns_server::proto::op::{Header, ResponseCode};
use trust_dns_server::proto::rr::rdata::A;
use trust_dns_server::proto::rr::{RData, Record, RecordType};
use trust_dns_server::server::{Request, RequestHandler, ResponseHandler, ResponseInfo};

use crate::config::{GeoDnsConfig, GeoRegion};
use crate::registry_sync::RegistrySync;

#[derive(Clone)]
pub struct GeoDnsHandler {
    pub reader: Arc<maxminddb::Reader<Vec<u8>>>,
    pub config: Arc<GeoDnsConfig>,
    pub registry_sync: Option<Arc<RegistrySync>>,
}

impl GeoDnsHandler {
    /// Get current regions (dynamic if available, otherwise static)
    fn get_regions(&self) -> Vec<GeoRegion> {
        if let Some(ref sync) = self.registry_sync {
            sync.get_regions()
        } else {
            self.config.regions.clone()
        }
    }

    /// Find best region for a given country code from current regions
    fn find_region_for_country(&self, country_code: &str) -> Option<GeoRegion> {
        let regions = self.get_regions();
        regions
            .into_iter()
            .find(|r| r.countries.contains(&country_code.to_uppercase()))
    }

    /// Determine which IP to return based on client's geographic location
    fn get_geo_ip(&self, client_ip: IpAddr) -> Ipv4Addr {
        // Lookup client location in GeoIP database
        let city: Option<geoip2::City> = self.reader.lookup(client_ip).ok().and_then(|c| c);

        if let Some(city_data) = city {
            // Extract country code
            let country_code = city_data
                .country
                .as_ref()
                .and_then(|c| c.iso_code)
                .unwrap_or("XX");

            // Extract city and country names for logging
            let city_name = city_data
                .city
                .as_ref()
                .and_then(|c| c.names.as_ref())
                .and_then(|n| n.get("en"))
                .map(|s| s.to_string())
                .unwrap_or_else(|| "Unknown".to_string());

            let country_name = city_data
                .country
                .as_ref()
                .and_then(|c| c.names.as_ref())
                .and_then(|n| n.get("en"))
                .map(|s| s.to_string())
                .unwrap_or_else(|| "Unknown".to_string());

            // Find matching region based on country code (uses dynamic regions if available)
            let region = self.find_region_for_country(country_code);

            let (selected_ip, region_name, is_dynamic) = if let Some(ref r) = region {
                let ip = r.ip.parse().unwrap_or_else(|_| {
                    self.config
                        .default_ip
                        .parse()
                        .unwrap_or_else(|_| Ipv4Addr::new(127, 0, 0, 1))
                });
                let is_dynamic = self.registry_sync.is_some();
                (ip, r.name.as_str(), is_dynamic)
            } else {
                // No matching region - use default
                let ip = self
                    .config
                    .default_ip
                    .parse()
                    .unwrap_or_else(|_| Ipv4Addr::new(127, 0, 0, 1));
                (ip, "default", false)
            };

            let source = if is_dynamic { "dynamic" } else { "static" };

            info!(
                "Client {} ({}, {}) -> region '{}' ({}) [{}]",
                client_ip, city_name, country_name, region_name, selected_ip, source
            );

            selected_ip
        } else {
            // No geolocation data found - use default
            warn!("No geo data for {}, using default IP", client_ip);
            self.config
                .default_ip
                .parse()
                .unwrap_or_else(|_| Ipv4Addr::new(127, 0, 0, 1))
        }
    }

    /// Check if the queried domain matches our configured domain
    fn matches_domain(&self, query_name: &str) -> bool {
        let query_lower = query_name.to_lowercase();
        let config_domain = self.config.domain.to_lowercase();

        // Exact match
        if query_lower == config_domain {
            return true;
        }

        // Wildcard subdomain match (*.cdn.example.com.)
        if config_domain.starts_with("*.") {
            let base_domain = &config_domain[2..]; // Remove "*."
            return query_lower.ends_with(base_domain);
        }

        false
    }
}

#[async_trait]
impl RequestHandler for GeoDnsHandler {
    async fn handle_request<R: ResponseHandler>(
        &self,
        request: &Request,
        mut response_handle: R,
    ) -> ResponseInfo {
        let client_ip = request.src().ip();
        let query_name = request.query().name().to_string();
        let query_type = request.query().query_type();

        debug!(
            "DNS query: {} {} from {}",
            query_name, query_type, client_ip
        );

        // Build response
        let builder = MessageResponseBuilder::from_message_request(request);
        let mut header = Header::response_from_request(request.header());
        header.set_authoritative(true);

        // Handle A record queries for our domain
        let result = if query_type == RecordType::A && self.matches_domain(&query_name) {
            // Get geo-routed IP for this client
            let target_ip = self.get_geo_ip(client_ip);

            // Create DNS A record
            let record = Record::from_rdata(
                request.query().name().into(),
                60, // TTL: 60 seconds (low for testing, increase to 300+ in production)
                RData::A(A::from(target_ip)),
            );

            header.set_response_code(ResponseCode::NoError);

            let response = builder.build(
                header,
                std::iter::once(&record),
                std::iter::empty(),
                std::iter::empty(),
                std::iter::empty(),
            );

            info!(
                "✓ Resolved {} for {} -> {}",
                query_name.trim_end_matches('.'),
                client_ip,
                target_ip
            );

            response_handle.send_response(response).await
        } else if query_type != RecordType::A && self.matches_domain(&query_name) {
            // Query for our domain but not A record (e.g., AAAA, MX, etc.)
            warn!(
                "Unsupported query type {} for {} from {}",
                query_type, query_name, client_ip
            );
            header.set_response_code(ResponseCode::NotImp); // Not Implemented
            let response = builder.build(
                header,
                std::iter::empty(),
                std::iter::empty(),
                std::iter::empty(),
                std::iter::empty(),
            );
            response_handle.send_response(response).await
        } else {
            // Query for different domain
            debug!("NXDomain: {} (not our domain)", query_name);
            header.set_response_code(ResponseCode::NXDomain);
            let response = builder.build(
                header,
                std::iter::empty(),
                std::iter::empty(),
                std::iter::empty(),
                std::iter::empty(),
            );
            response_handle.send_response(response).await
        };

        match result {
            Ok(info) => info,
            Err(e) => {
                warn!("Failed to send DNS response: {}", e);
                ResponseInfo::from(Header::new())
            }
        }
    }
}
