//! 100% offline GeoIP country/ASN resolver and local threat-list matcher (zero telemetry).
//!
//! Ships with a curated built-in IPv4 CIDR table covering major global clouds, CDNs, DNS
//! providers, and regional RIR allocations, plus hostname-region fallbacks and optional
//! external CSV (`geoip-country.csv`) & local blocklist (`threat-list.txt`) loading.

use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr};
use std::path::Path;

use netpane_core_model::is_lan_ip;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeoResult {
    pub country_code: Option<String>,
    pub asn: Option<String>,
}

#[derive(Debug, Clone)]
struct CidrEntry {
    network: u32,
    mask: u32,
    prefix_len: u8,
    country_code: String,
    asn: Option<String>,
}

/// Offline IP-to-country & ASN resolver.
#[derive(Debug)]
pub struct OfflineGeoResolver {
    entries: Vec<CidrEntry>,
}

impl Default for OfflineGeoResolver {
    fn default() -> Self {
        Self::new()
    }
}

impl OfflineGeoResolver {
    #[must_use]
    pub fn new() -> Self {
        Self::load_optional(None)
    }

    /// Creates a resolver pre-seeded with built-in CIDR blocks plus optional external
    /// `cidr,CC[,ASN]` CSV entries from `csv_path`.
    #[must_use]
    pub fn load_optional(csv_path: Option<&Path>) -> Self {
        let mut entries = Vec::with_capacity(BUILTIN_CIDRS.len() + 64);

        // External user-provided overrides take priority via longest-prefix matching
        if let Some(path) = csv_path {
            if let Ok(text) = std::fs::read_to_string(path) {
                for line in text.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') {
                        continue;
                    }
                    let mut parts = trimmed.split(',');
                    let Some(cidr_raw) = parts.next() else {
                        continue;
                    };
                    let Some(cc_raw) = parts.next() else {
                        continue;
                    };
                    let asn_raw = parts
                        .next()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string);
                    let cc = cc_raw.trim().to_ascii_uppercase();
                    if cc.len() != 2 {
                        continue;
                    }
                    if let Some((net, mask, prefix)) = parse_ipv4_cidr(cidr_raw.trim()) {
                        entries.push(CidrEntry {
                            network: net,
                            mask,
                            prefix_len: prefix,
                            country_code: cc,
                            asn: asn_raw,
                        });
                    }
                }
            }
        }

        for &(cidr, cc, asn) in BUILTIN_CIDRS {
            if let Some((net, mask, prefix)) = parse_ipv4_cidr(cidr) {
                entries.push(CidrEntry {
                    network: net,
                    mask,
                    prefix_len: prefix,
                    country_code: cc.to_string(),
                    asn: Some(asn.to_string()),
                });
            }
        }

        // Longest prefix first so specific ranges (e.g. /24) win over broad /8 allocations
        entries.sort_by_key(|e| std::cmp::Reverse(e.prefix_len));
        Self { entries }
    }

    #[must_use]
    pub fn lookup(&self, ip: IpAddr) -> GeoResult {
        self.lookup_with_host(ip, None)
    }

    /// Resolves country & ASN using the offline CIDR table, falling back to hostname ccTLD /
    /// CDN edge-region hints for IPv6 or unmapped edge IPs.
    #[must_use]
    pub fn lookup_with_host(&self, ip: IpAddr, hostname: Option<&str>) -> GeoResult {
        if is_lan_ip(ip) {
            return GeoResult {
                country_code: None,
                asn: Some("LAN".to_string()),
            };
        }

        if let IpAddr::V4(v4) = ip {
            let addr = u32::from(v4);
            for entry in &self.entries {
                if (addr & entry.mask) == entry.network {
                    return GeoResult {
                        country_code: Some(entry.country_code.clone()),
                        asn: entry.asn.clone(),
                    };
                }
            }
        }

        if let Some(host) = hostname {
            if let Some(cc) = infer_country_from_hostname(host) {
                return GeoResult {
                    country_code: Some(cc.to_string()),
                    asn: None,
                };
            }
        }

        GeoResult {
            country_code: None,
            asn: None,
        }
    }
}

/// Optional 100% local threat-feed matcher (IPs, IPv4 CIDRs, and hostnames loaded from disk).
#[derive(Debug, Default)]
pub struct LocalThreatList {
    blocked_ips: HashSet<IpAddr>,
    blocked_cidrs: Vec<(u32, u32, String)>,
    blocked_domains: HashSet<String>,
}

impl LocalThreatList {
    /// Loads local threat indicators from `path` (if present) plus a harmless built-in RFC 5737
    /// test indicator (`198.51.100.66` / `test-malware.netpane.invalid`) for self-testing.
    #[must_use]
    pub fn load_optional(path: Option<&Path>) -> Self {
        let mut list = Self::default();
        if let Ok(test_ip) = "198.51.100.66".parse::<IpAddr>() {
            list.blocked_ips.insert(test_ip);
        }
        list.blocked_domains
            .insert("test-malware.netpane.invalid".to_string());

        if let Some(p) = path {
            if let Ok(text) = std::fs::read_to_string(p) {
                list.ingest_text(&text);
            }
        }
        list
    }

    pub fn ingest_text(&mut self, text: &str) {
        for raw_line in text.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if let Some((net, mask, _)) = parse_ipv4_cidr(line) {
                self.blocked_cidrs.push((net, mask, line.to_string()));
            } else if let Ok(ip) = line.parse::<IpAddr>() {
                self.blocked_ips.insert(ip);
            } else {
                self.blocked_domains.insert(line.to_ascii_lowercase());
            }
        }
    }

    #[must_use]
    pub fn entry_count(&self) -> usize {
        self.blocked_ips.len() + self.blocked_cidrs.len() + self.blocked_domains.len()
    }

    #[must_use]
    pub fn check(&self, ip: Option<IpAddr>, hostname: Option<&str>) -> Option<String> {
        if let Some(addr) = ip {
            if self.blocked_ips.contains(&addr) {
                return Some(format!("Matched local threat IP {addr}"));
            }
            if let IpAddr::V4(v4) = addr {
                let bits = u32::from(v4);
                for (net, mask, label) in &self.blocked_cidrs {
                    if (bits & *mask) == *net {
                        return Some(format!("Matched local threat CIDR {label}"));
                    }
                }
            }
        }

        if let Some(host) = hostname {
            let lower = host.trim().to_ascii_lowercase();
            if self.blocked_domains.contains(&lower) {
                return Some(format!("Matched local threat domain {lower}"));
            }
            // Suffix check for subdomains (e.g. a.bad.example matching bad.example)
            for (idx, _) in lower.match_indices('.') {
                let parent = &lower[idx + 1..];
                if self.blocked_domains.contains(parent) {
                    return Some(format!("Matched local threat domain {parent}"));
                }
            }
        }

        None
    }
}

fn parse_ipv4_cidr(raw: &str) -> Option<(u32, u32, u8)> {
    let (ip_part, prefix_part) = raw.split_once('/')?;
    let ip: Ipv4Addr = ip_part.trim().parse().ok()?;
    let prefix: u8 = prefix_part.trim().parse().ok()?;
    if prefix > 32 {
        return None;
    }
    let mask = if prefix == 0 {
        0u32
    } else {
        !0u32 << (32 - prefix)
    };
    Some((u32::from(ip) & mask, mask, prefix))
}

fn infer_country_from_hostname(hostname: &str) -> Option<&'static str> {
    let lower = hostname.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }

    // Explicit country-code TLDs
    if let Some(tld) = lower.rsplit('.').next() {
        let cc = match tld {
            "uk" => Some("GB"),
            "de" => Some("DE"),
            "fr" => Some("FR"),
            "nl" => Some("NL"),
            "jp" => Some("JP"),
            "sg" => Some("SG"),
            "in" => Some("IN"),
            "lk" => Some("LK"),
            "au" => Some("AU"),
            "ca" => Some("CA"),
            "ch" => Some("CH"),
            "se" => Some("SE"),
            "ie" => Some("IE"),
            "fi" => Some("FI"),
            "kr" => Some("KR"),
            "br" => Some("BR"),
            "hk" => Some("HK"),
            "tw" => Some("TW"),
            "cn" => Some("CN"),
            "eu" => Some("EU"),
            _ => None,
        };
        if cc.is_some() {
            return cc;
        }
    }

    // Common CDN airport / edge region tags (WhatsApp, Google, AWS, Azure, Cloudflare)
    if lower.contains("-sin") || lower.contains(".sin") || lower.contains("ap-southeast-1") {
        return Some("SG");
    }
    if lower.contains("-bom") || lower.contains("-maa") || lower.contains("ap-south-1") {
        return Some("IN");
    }
    if lower.contains("-fra") || lower.contains("eu-central-1") || lower.contains("germanywest") {
        return Some("DE");
    }
    if lower.contains("-lhr") || lower.contains("eu-west-2") || lower.contains("uksouth") {
        return Some("GB");
    }
    if lower.contains("eu-west-1") || lower.contains("northeurope") {
        return Some("IE");
    }
    if lower.contains("-ams") || lower.contains("westeurope") {
        return Some("NL");
    }
    if lower.contains("-nrt") || lower.contains("ap-northeast-1") {
        return Some("JP");
    }
    if lower.contains("-syd") || lower.contains("ap-southeast-2") {
        return Some("AU");
    }
    if lower.contains("us-east")
        || lower.contains("us-west")
        || lower.contains("westus")
        || lower.contains("eastus")
        || lower.ends_with(".googleapis.com")
        || lower.ends_with(".github.com")
        || lower.ends_with(".githubusercontent.com")
        || lower.ends_with(".microsoft.com")
        || lower.ends_with(".trafficmanager.net")
        || lower.ends_with(".icloud.com")
        || lower.ends_with(".apple.com")
    {
        return Some("US");
    }

    None
}

/// Curated offline IPv4 CIDR country + ASN table covering widely hit internet services & regions.
const BUILTIN_CIDRS: &[(&str, &str, &str)] = &[
    // Major DNS / Anycast / CDNs
    ("1.1.1.0/24", "US", "Cloudflare"),
    ("1.0.0.0/24", "US", "Cloudflare"),
    ("8.8.8.0/24", "US", "Google DNS"),
    ("8.8.4.0/24", "US", "Google DNS"),
    ("9.9.9.0/24", "CH", "Quad9"),
    ("104.16.0.0/12", "US", "Cloudflare"),
    ("172.64.0.0/13", "US", "Cloudflare"),
    ("162.158.0.0/15", "US", "Cloudflare"),
    ("198.41.128.0/17", "US", "Cloudflare"),
    ("151.101.0.0/16", "US", "Fastly"),
    ("23.0.0.0/12", "US", "Akamai"),
    ("23.192.0.0/11", "US", "Akamai"),
    ("104.64.0.0/10", "US", "Akamai"),
    // Google & YouTube
    ("34.64.0.0/10", "US", "Google Cloud"),
    ("35.184.0.0/13", "US", "Google Cloud"),
    ("35.192.0.0/12", "US", "Google Cloud"),
    ("35.208.0.0/12", "US", "Google Cloud"),
    ("35.224.0.0/12", "US", "Google Cloud"),
    ("35.240.0.0/13", "US", "Google Cloud"),
    ("64.233.160.0/19", "US", "Google"),
    ("66.102.0.0/20", "US", "Google"),
    ("74.125.0.0/16", "US", "Google"),
    ("142.250.0.0/15", "US", "Google"),
    ("172.217.0.0/16", "US", "Google"),
    ("173.194.0.0/16", "US", "Google"),
    ("209.85.128.0/17", "US", "Google"),
    ("216.58.192.0/19", "US", "Google"),
    ("216.239.32.0/19", "US", "Google"),
    // Microsoft / Azure / GitHub
    ("13.64.0.0/11", "US", "Microsoft Azure"),
    ("20.0.0.0/10", "US", "Microsoft Azure"),
    ("40.64.0.0/10", "US", "Microsoft Azure"),
    ("52.96.0.0/12", "US", "Microsoft"),
    ("52.112.0.0/14", "US", "Microsoft Teams"),
    ("52.136.0.0/13", "US", "Microsoft Azure"),
    ("52.148.0.0/14", "US", "Microsoft Azure"),
    ("52.160.0.0/11", "US", "Microsoft Azure"),
    ("204.79.197.0/24", "US", "Microsoft"),
    ("140.82.112.0/20", "US", "GitHub"),
    ("185.199.108.0/22", "US", "GitHub Pages"),
    ("192.30.252.0/22", "US", "GitHub"),
    // Amazon AWS
    ("3.0.0.0/9", "US", "Amazon AWS"),
    ("13.32.0.0/15", "US", "Amazon CloudFront"),
    ("13.224.0.0/14", "US", "Amazon CloudFront"),
    ("13.228.0.0/15", "SG", "Amazon AWS Singapore"),
    ("13.250.0.0/15", "SG", "Amazon AWS Singapore"),
    ("13.126.0.0/15", "IN", "Amazon AWS Mumbai"),
    ("18.128.0.0/9", "US", "Amazon AWS"),
    ("34.192.0.0/10", "US", "Amazon AWS"),
    ("34.240.0.0/12", "IE", "Amazon AWS Ireland"),
    ("35.156.0.0/14", "DE", "Amazon AWS Frankfurt"),
    ("52.0.0.0/11", "US", "Amazon AWS"),
    ("52.16.0.0/14", "IE", "Amazon AWS Ireland"),
    ("52.74.0.0/15", "SG", "Amazon AWS Singapore"),
    ("54.64.0.0/11", "US", "Amazon AWS"),
    ("54.72.0.0/13", "IE", "Amazon AWS Ireland"),
    ("54.169.0.0/16", "SG", "Amazon AWS Singapore"),
    ("54.251.0.0/16", "SG", "Amazon AWS Singapore"),
    ("99.84.0.0/16", "US", "Amazon CloudFront"),
    // Meta / WhatsApp / Instagram
    ("31.13.24.0/21", "IE", "Meta"),
    ("31.13.64.0/18", "US", "Meta"),
    ("157.240.0.0/16", "US", "Meta"),
    ("157.240.13.0/24", "SG", "Meta Singapore"),
    ("179.60.192.0/22", "US", "Meta"),
    // Apple / Valve / DigitalOcean / Oracle / Netflix
    ("17.0.0.0/8", "US", "Apple"),
    ("155.133.224.0/19", "US", "Valve / Steam"),
    ("162.254.192.0/21", "US", "Valve / Steam"),
    ("104.248.0.0/16", "US", "DigitalOcean"),
    ("138.68.0.0/16", "US", "DigitalOcean"),
    ("159.65.0.0/16", "SG", "DigitalOcean"),
    ("167.99.0.0/16", "US", "DigitalOcean"),
    ("198.38.96.0/19", "US", "Netflix"),
    ("45.57.0.0/17", "US", "Netflix"),
    // Europe (Germany, Finland, France, UK, Netherlands, Switzerland, Sweden, Ireland)
    ("5.9.0.0/16", "DE", "Hetzner"),
    ("46.4.0.0/16", "DE", "Hetzner"),
    ("49.12.0.0/15", "DE", "Hetzner"),
    ("78.46.0.0/15", "DE", "Hetzner"),
    ("88.198.0.0/16", "DE", "Hetzner"),
    ("95.216.0.0/15", "FI", "Hetzner Finland"),
    ("116.202.0.0/16", "DE", "Hetzner"),
    ("135.181.0.0/16", "FI", "Hetzner Finland"),
    ("51.38.0.0/16", "FR", "OVHcloud"),
    ("51.68.0.0/16", "FR", "OVHcloud"),
    ("54.36.0.0/14", "FR", "OVHcloud"),
    ("51.140.0.0/14", "GB", "Azure UK"),
    ("81.128.0.0/10", "GB", "UK"),
    ("86.0.0.0/11", "GB", "UK"),
    ("77.160.0.0/12", "NL", "Netherlands"),
    ("145.0.0.0/8", "NL", "Netherlands"),
    ("79.192.0.0/10", "DE", "Germany"),
    ("84.128.0.0/10", "DE", "Germany"),
    ("91.0.0.0/10", "DE", "Germany"),
    ("80.8.0.0/13", "FR", "France"),
    ("86.192.0.0/10", "FR", "France"),
    ("90.0.0.0/10", "FR", "France"),
    ("78.64.0.0/12", "SE", "Sweden"),
    ("85.0.0.0/13", "CH", "Switzerland"),
    ("178.192.0.0/12", "CH", "Switzerland"),
    // Asia-Pacific (Sri Lanka, India, Singapore, Japan, Korea, Australia, HK, TW, CN)
    ("112.134.0.0/15", "LK", "SLT Sri Lanka"),
    ("123.231.0.0/16", "LK", "Dialog Sri Lanka"),
    ("124.43.0.0/16", "LK", "SLT Sri Lanka"),
    ("175.157.0.0/16", "LK", "Dialog Sri Lanka"),
    ("220.247.192.0/18", "LK", "Mobitel Sri Lanka"),
    ("49.32.0.0/11", "IN", "India"),
    ("106.192.0.0/10", "IN", "India"),
    ("117.192.0.0/10", "IN", "India"),
    ("103.21.244.0/22", "SG", "Singapore"),
    ("118.200.0.0/15", "SG", "Singtel"),
    ("126.0.0.0/8", "JP", "Japan"),
    ("133.0.0.0/8", "JP", "Japan"),
    ("153.120.0.0/13", "JP", "Japan"),
    ("210.128.0.0/11", "JP", "Japan"),
    ("1.208.0.0/12", "KR", "South Korea"),
    ("121.128.0.0/10", "KR", "South Korea"),
    ("1.120.0.0/13", "AU", "Australia"),
    ("101.160.0.0/11", "AU", "Australia"),
    ("113.252.0.0/14", "HK", "Hong Kong"),
    ("111.240.0.0/12", "TW", "Taiwan"),
    ("114.114.114.0/24", "CN", "China"),
    ("223.5.5.0/24", "CN", "Alibaba DNS"),
    ("47.88.0.0/13", "CN", "Alibaba Cloud"),
    // Americas (Canada, Brazil)
    ("70.24.0.0/13", "CA", "Canada"),
    ("99.224.0.0/11", "CA", "Canada"),
    ("177.0.0.0/8", "BR", "Brazil"),
    ("187.0.0.0/9", "BR", "Brazil"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_major_ipv4_and_hostname_countries_offline() {
        let geo = OfflineGeoResolver::new();
        assert_eq!(
            geo.lookup("1.1.1.1".parse().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST)))
                .country_code
                .as_deref(),
            Some("US")
        );
        assert_eq!(
            geo.lookup("9.9.9.9".parse().unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST)))
                .country_code
                .as_deref(),
            Some("CH")
        );
        assert_eq!(
            geo.lookup(
                "112.134.10.5"
                    .parse()
                    .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST))
            )
            .country_code
            .as_deref(),
            Some("LK")
        );
        assert_eq!(
            geo.lookup_with_host(
                IpAddr::V4(Ipv4Addr::new(198, 51, 100, 1)),
                Some("media-sin6-2.cdn.whatsapp.net"),
            )
            .country_code
            .as_deref(),
            Some("SG")
        );
        assert_eq!(
            geo.lookup(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)))
                .country_code,
            None
        );
    }

    #[test]
    fn matches_local_threat_ips_cidrs_and_subdomains() {
        let mut list = LocalThreatList::load_optional(None);
        list.ingest_text("# demo\n203.0.113.0/24\nbad-c2.example\n");
        assert!(list
            .check(Some(IpAddr::V4(Ipv4Addr::new(198, 51, 100, 66))), None)
            .is_some());
        assert!(list
            .check(Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 42))), None)
            .is_some());
        assert!(list.check(None, Some("dropper.bad-c2.example")).is_some());
        assert!(list
            .check(
                Some(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))),
                Some("github.com")
            )
            .is_none());
    }
}
