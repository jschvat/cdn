use serde::Deserialize;
use std::net::Ipv4Addr;

#[derive(Debug, Clone, Deserialize)]
pub struct GeoDnsConfig {
    /// Enable GeoDNS (set to false in development)
    pub enabled: bool,

    /// Port to listen on (default 53 for production, 5354 for dev)
    pub port: u16,

    /// Bind address (default 0.0.0.0 for production, 127.0.0.1 for dev)
    pub bind_address: String,

    /// Domain to serve (e.g., "cdn.example.com")
    pub domain: String,

    /// Default fallback IP when no geo routing applies
    pub default_ip: String,

    /// Geographic regions configuration (static fallback)
    pub regions: Vec<GeoRegion>,

    /// Log level (trace, debug, info, warn, error)
    pub log_level: String,

    /// Registry URL for dynamic service discovery (optional)
    pub registry_url: Option<String>,

    /// Registry sync interval in seconds (default: 30)
    pub registry_sync_interval: u64,

    /// Enable dynamic registry sync (default: true if registry_url is set)
    pub registry_sync_enabled: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GeoRegion {
    /// Region identifier (e.g., "us-east", "eu-west")
    pub name: String,

    /// Edge server IP for this region
    pub ip: String,

    /// Countries that should use this region (ISO 3166-1 alpha-2 codes)
    /// Examples: ["US", "CA", "MX"] for North America
    pub countries: Vec<String>,

    /// Optional: specific cities for fine-grained routing
    pub cities: Option<Vec<String>>,

    /// Priority (higher = preferred when multiple regions match)
    pub priority: u8,
}

impl GeoDnsConfig {
    pub fn from_env() -> Result<Self, String> {
        dotenv::dotenv().ok();

        let enabled = std::env::var("GEODNS_ENABLED")
            .unwrap_or_else(|_| "false".to_string())
            .parse()
            .unwrap_or(false);

        let port = std::env::var("GEODNS_PORT")
            .unwrap_or_else(|_| "5354".to_string())
            .parse()
            .unwrap_or(5354);

        let bind_address = std::env::var("GEODNS_BIND_ADDRESS")
            .unwrap_or_else(|_| "127.0.0.1".to_string());

        let domain = std::env::var("GEODNS_DOMAIN")
            .unwrap_or_else(|_| "cdn.example.com".to_string());

        let default_ip = std::env::var("GEODNS_DEFAULT_IP")
            .unwrap_or_else(|_| "127.0.0.1".to_string());

        let log_level = std::env::var("GEODNS_LOG_LEVEL")
            .unwrap_or_else(|_| "info".to_string());

        // Parse region configuration from environment
        let regions = Self::parse_regions_from_env()?;

        // Registry sync configuration
        let registry_url = std::env::var("GEODNS_REGISTRY_URL").ok();

        let registry_sync_interval = std::env::var("GEODNS_REGISTRY_SYNC_INTERVAL")
            .unwrap_or_else(|_| "30".to_string())
            .parse()
            .unwrap_or(30);

        let registry_sync_enabled = std::env::var("GEODNS_REGISTRY_SYNC_ENABLED")
            .unwrap_or_else(|_| if registry_url.is_some() { "true" } else { "false" }.to_string())
            .parse()
            .unwrap_or(registry_url.is_some());

        Ok(Self {
            enabled,
            port,
            bind_address,
            domain,
            default_ip,
            regions,
            log_level,
            registry_url,
            registry_sync_interval,
            registry_sync_enabled,
        })
    }

    fn parse_regions_from_env() -> Result<Vec<GeoRegion>, String> {
        // Example format:
        // GEODNS_REGIONS=us-east:1.2.3.4:US,CA:10;eu-west:5.6.7.8:GB,FR,DE:20

        let regions_str = match std::env::var("GEODNS_REGIONS") {
            Ok(s) if !s.is_empty() => s,
            _ => return Ok(Vec::new()),
        };

        let mut regions = Vec::new();

        for region_def in regions_str.split(';') {
            let parts: Vec<&str> = region_def.split(':').collect();
            if parts.len() < 3 {
                return Err(format!("Invalid region definition: {}", region_def));
            }

            let name = parts[0].to_string();
            let ip = parts[1].to_string();

            // Validate IP
            if ip.parse::<Ipv4Addr>().is_err() {
                return Err(format!("Invalid IP address for region {}: {}", name, ip));
            }

            let countries: Vec<String> = parts[2]
                .split(',')
                .map(|s| s.trim().to_uppercase())
                .collect();

            let priority = if parts.len() > 3 {
                parts[3].parse().unwrap_or(10)
            } else {
                10
            };

            regions.push(GeoRegion {
                name,
                ip,
                countries,
                cities: None,
                priority,
            });
        }

        // Sort by priority (descending)
        regions.sort_by(|a, b| b.priority.cmp(&a.priority));

        Ok(regions)
    }

    /// Find best region for a given country code
    pub fn find_region_for_country(&self, country_code: &str) -> Option<&GeoRegion> {
        self.regions
            .iter()
            .find(|r| r.countries.contains(&country_code.to_uppercase()))
    }

    /// Get IP address for a country, or default
    pub fn get_ip_for_country(&self, country_code: &str) -> Ipv4Addr {
        self.find_region_for_country(country_code)
            .map(|r| r.ip.parse().unwrap_or_else(|_| self.parse_default_ip()))
            .unwrap_or_else(|| self.parse_default_ip())
    }

    fn parse_default_ip(&self) -> Ipv4Addr {
        self.default_ip
            .parse()
            .unwrap_or_else(|_| Ipv4Addr::new(127, 0, 0, 1))
    }

    pub fn validate(&self) -> Result<(), String> {
        // Validate domain format
        if !self.domain.ends_with('.') {
            return Err(format!("Domain must end with '.': {}", self.domain));
        }

        // Validate default IP
        if self.default_ip.parse::<Ipv4Addr>().is_err() {
            return Err(format!("Invalid default IP: {}", self.default_ip));
        }

        // Validate all region IPs
        for region in &self.regions {
            if region.ip.parse::<Ipv4Addr>().is_err() {
                return Err(format!("Invalid IP for region {}: {}", region.name, region.ip));
            }

            if region.countries.is_empty() {
                return Err(format!("Region {} has no countries defined", region.name));
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_regions() {
        std::env::set_var("GEODNS_REGIONS", "us-east:1.2.3.4:US,CA:20;eu-west:5.6.7.8:GB,FR:10");

        let regions = GeoDnsConfig::parse_regions_from_env().unwrap();
        assert_eq!(regions.len(), 2);

        // Should be sorted by priority (descending)
        assert_eq!(regions[0].name, "us-east");
        assert_eq!(regions[0].priority, 20);
        assert_eq!(regions[1].name, "eu-west");
        assert_eq!(regions[1].priority, 10);
    }
}
