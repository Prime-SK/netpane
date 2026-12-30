//! Offline GeoIP country/ASN lookup and local threat-list matcher (Phase 3).

use std::net::IpAddr;

use netpane_core_model::is_lan_ip;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoResult {
    pub country_code: Option<String>,
    pub asn: Option<String>,
}

/// Offline lookup provider (full DB-IP / GeoLite2 reader lands in Phase 3).
#[derive(Debug, Default)]
pub struct OfflineGeoResolver;

impl OfflineGeoResolver {
    #[must_use]
    pub fn lookup(&self, ip: IpAddr) -> GeoResult {
        if is_lan_ip(ip) {
            return GeoResult {
                country_code: None,
                asn: Some("LAN".to_string()),
            };
        }
        GeoResult {
            country_code: None,
            asn: None,
        }
    }
}
