use std::collections::HashSet;
use std::net::{Ipv4Addr, Ipv6Addr};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginDecision {
    Allowed,
    RequiresApproval,
    Blocked,
}

/// Grants bridge access to loopback and explicitly approved HTTP(S) origins.
/// Internationalized hostnames must use their ASCII (Punycode) form.
#[derive(Debug, Default)]
pub struct OriginPolicy {
    approved: HashSet<Origin>,
}

impl OriginPolicy {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn check(&self, url: &str) -> OriginDecision {
        match Origin::parse(url) {
            Some(origin) if origin.is_loopback() || self.approved.contains(&origin) => {
                OriginDecision::Allowed
            }
            Some(_) => OriginDecision::RequiresApproval,
            None => OriginDecision::Blocked,
        }
    }

    /// Records explicit user approval. Returns false for blocked URLs.
    pub fn approve(&mut self, url: &str) -> bool {
        let Some(origin) = Origin::parse(url) else {
            return false;
        };
        if !origin.is_loopback() {
            self.approved.insert(origin);
        }
        true
    }

    /// Removes an external origin's approval, returning whether it was present.
    pub fn revoke(&mut self, url: &str) -> bool {
        Origin::parse(url).is_some_and(|origin| self.approved.remove(&origin))
    }
}

#[derive(Debug, PartialEq, Eq, Hash)]
struct Origin {
    https: bool,
    host: String,
    port: u16,
}

impl Origin {
    fn parse(url: &str) -> Option<Self> {
        // Reject characters that browsers may strip or treat as separators.
        if url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
        {
            return None;
        }
        let (scheme, rest) = url.split_once("://")?;
        let https = scheme.eq_ignore_ascii_case("https");
        if !https && !scheme.eq_ignore_ascii_case("http") {
            return None;
        }
        let authority = rest.split(['/', '?', '#']).next()?;
        if authority.contains(['@', '%']) {
            return None;
        }

        let (host, port) = if let Some(address) = authority.strip_prefix('[') {
            let (address, suffix) = address.split_once(']')?;
            let address: Ipv6Addr = address.parse().ok()?;
            let port = if suffix.is_empty() {
                None
            } else {
                Some(suffix.strip_prefix(':')?)
            };
            (format!("[{address}]"), port)
        } else {
            let (host, port) = match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, None),
            };
            (parse_host(host)?, port)
        };

        let port = match port {
            Some(port) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => {
                port.parse().ok()?
            }
            Some(_) => return None,
            None if https => 443,
            None => 80,
        };
        Some(Self { https, host, port })
    }

    fn is_loopback(&self) -> bool {
        matches!(self.host.as_str(), "localhost" | "127.0.0.1" | "[::1]")
    }
}

fn parse_host(host: &str) -> Option<String> {
    if let Ok(address) = host.parse::<Ipv4Addr>() {
        return Some(address.to_string());
    }
    let host = host.to_ascii_lowercase();
    let domain = host.strip_suffix('.').unwrap_or(&host);
    let valid_label = |label: &str| {
        !label.is_empty()
            && label.len() <= 63
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if domain.len() > 253 || !domain.split('.').all(valid_label) {
        return None;
    }
    if (host != "localhost" && domain.split('.').any(|label| label == "localhost"))
        || domain.starts_with("127.0.0.1.")
    {
        return None;
    }

    // Browsers interpret domains ending in a number as IPv4. Canonical IPv4
    // literals were handled above, so reject alternate or ambiguous spellings.
    let last = domain.rsplit('.').next()?;
    if last.bytes().all(|b| b.is_ascii_digit())
        || last
            .strip_prefix("0x")
            .is_some_and(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    Some(host)
}
