//! Operating-system static proxy detection and per-target bypass matching.
//!
//! Resolves only static OS proxy settings (Windows `Internet Settings`, macOS
//! `scutil --proxy`).
//! PAC / WPAD scripts are intentionally not executed. Loopback targets
//! (`localhost`, `*.localhost`, `127.0.0.0/8`, `::1`) always connect directly.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
#[cfg(target_os = "macos")]
use std::sync::{Mutex, OnceLock};
#[cfg(target_os = "macos")]
use std::time::{Duration, Instant};

use crate::accounts::types::ProxyKind;
use crate::net::ProxyRoute;
use crate::secrets::SecretValue;

#[cfg(target_os = "macos")]
const CACHE_TTL: Duration = Duration::from_secs(2);

#[cfg(target_os = "macos")]
type CachedSnapshot = (Instant, Option<SystemProxyConfig>);

#[cfg(target_os = "macos")]
fn cache() -> &'static Mutex<Option<CachedSnapshot>> {
    static CACHE: OnceLock<Mutex<Option<CachedSnapshot>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// Clears any short-lived OS proxy cache immediately (for example after the
/// user updates network settings).
pub(crate) fn invalidate_cache() {
    #[cfg(target_os = "macos")]
    if let Ok(mut guard) = cache().lock() {
        *guard = None;
    }
}

#[derive(Clone, Debug)]
pub(crate) struct SystemProxyEntry {
    pub kind: ProxyKind,
    pub host: String,
    pub port: u16,
    pub auth: Option<(String, SecretValue)>,
}

impl SystemProxyEntry {
    fn into_proxy_route(self) -> ProxyRoute {
        ProxyRoute {
            kind: self.kind,
            host: self.host,
            port: self.port,
            auth: self.auth,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct SystemProxyConfig {
    pub socks: Option<SystemProxyEntry>,
    pub https: Option<SystemProxyEntry>,
    pub http: Option<SystemProxyEntry>,
    pub bypass: Vec<String>,
    pub bypass_simple_hostnames: bool,
}

impl SystemProxyConfig {
    pub(crate) fn is_empty(&self) -> bool {
        self.socks.is_none() && self.https.is_none() && self.http.is_none()
    }

    pub(crate) fn resolve_for_target(&self, host: &str, port: u16) -> Option<ProxyRoute> {
        if is_loopback_host(host) || self.is_bypassed(host, port) {
            return None;
        }
        let chosen = if let Some(socks) = &self.socks {
            Some(socks)
        } else if port == 80 {
            self.http.as_ref().or(self.https.as_ref())
        } else {
            self.https.as_ref().or(self.http.as_ref())
        };
        chosen.cloned().map(SystemProxyEntry::into_proxy_route)
    }

    fn is_bypassed(&self, host: &str, port: u16) -> bool {
        let host = clean_host(host);
        if host.is_empty() {
            return false;
        }
        if self.bypass_simple_hostnames && !host.contains('.') && host.parse::<IpAddr>().is_err() {
            return true;
        }
        for rule in &self.bypass {
            if matches_bypass_rule(rule, host, port) {
                return true;
            }
        }
        false
    }
}

/// Returns `true` for loopback hostnames and IP literals (`localhost`,
/// `*.localhost`, `127.0.0.0/8`, `::1`, IPv4-mapped `::ffff:127.0.0.0/8`).
pub(crate) fn is_loopback_host(host: &str) -> bool {
    let bare = clean_host(host);
    if bare.eq_ignore_ascii_case("localhost") || bare.to_ascii_lowercase().ends_with(".localhost") {
        return true;
    }
    bare.parse::<IpAddr>()
        .is_ok_and(|ip| ip.to_canonical().is_loopback())
}

fn clean_host(host: &str) -> &str {
    host.trim().trim_matches(['[', ']']).trim_end_matches('.')
}

/// Resolves the active OS static proxy for `(host, port)`, returning `None`
/// when no static proxy is enabled or when the target should bypass it.
pub(crate) fn resolve_for_target(host: &str, port: u16) -> Option<ProxyRoute> {
    if is_loopback_host(host) {
        return None;
    }
    let config = current_config()?;
    config.resolve_for_target(host, port)
}

fn current_config() -> Option<SystemProxyConfig> {
    #[cfg(target_os = "windows")]
    {
        detect_windows()
    }
    #[cfg(target_os = "macos")]
    {
        cached_detect(detect_macos)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        None
    }
}

#[cfg(target_os = "macos")]
fn cached_detect(fetch: fn() -> Option<SystemProxyConfig>) -> Option<SystemProxyConfig> {
    if let Ok(guard) = cache().lock()
        && let Some((captured_at, ref snapshot)) = *guard
        && captured_at.elapsed() < CACHE_TTL
    {
        return snapshot.clone();
    }
    let snapshot = fetch();
    if let Ok(mut guard) = cache().lock() {
        *guard = Some((Instant::now(), snapshot.clone()));
    }
    snapshot
}

#[cfg(target_os = "windows")]
fn detect_windows() -> Option<SystemProxyConfig> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Internet Settings")
        .ok()?;
    let enabled: u32 = key.get_value("ProxyEnable").ok()?;
    if enabled == 0 {
        return None;
    }
    let server: String = key.get_value("ProxyServer").ok()?;
    let override_list: Option<String> = key.get_value("ProxyOverride").ok();
    parse_windows_proxy(&server, override_list.as_deref())
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
fn parse_windows_proxy(server: &str, override_list: Option<&str>) -> Option<SystemProxyConfig> {
    let trimmed = server.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut config = SystemProxyConfig::default();

    if trimmed.contains('=') {
        for part in trimmed.split(';').map(str::trim).filter(|s| !s.is_empty()) {
            let Some((scheme, value)) = part.split_once('=') else {
                continue;
            };
            let scheme = scheme.trim().to_ascii_lowercase();
            match scheme.as_str() {
                "socks" | "socks5" | "socks5h" => {
                    if let Some(entry) = parse_proxy_spec(value, ProxyKind::Socks5) {
                        config.socks = Some(entry);
                    }
                }
                "https" => {
                    if let Some(entry) = parse_proxy_spec(value, ProxyKind::HttpConnect) {
                        config.https = Some(entry);
                    }
                }
                "http" => {
                    if let Some(entry) = parse_proxy_spec(value, ProxyKind::HttpConnect) {
                        config.http = Some(entry);
                    }
                }
                _ => {}
            }
        }
    } else if let Some(entry) = parse_proxy_spec(trimmed, ProxyKind::HttpConnect) {
        match entry.kind {
            ProxyKind::Socks5 => config.socks = Some(entry),
            ProxyKind::HttpConnect => {
                config.https = Some(entry.clone());
                config.http = Some(entry);
            }
        }
    }

    if config.is_empty() {
        return None;
    }

    if let Some(raw_override) = override_list {
        for item in raw_override
            .split(';')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if item.eq_ignore_ascii_case("<local>") {
                config.bypass_simple_hostnames = true;
            } else {
                config.bypass.push(item.to_owned());
            }
        }
    }

    Some(config)
}

#[cfg(target_os = "macos")]
fn detect_macos() -> Option<SystemProxyConfig> {
    let output = std::process::Command::new("/usr/sbin/scutil")
        .arg("--proxy")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_macos_scutil(&text)
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn parse_macos_scutil(output: &str) -> Option<SystemProxyConfig> {
    let mut socks_enable = false;
    let mut socks_host: Option<String> = None;
    let mut socks_port: Option<u16> = None;

    let mut https_enable = false;
    let mut https_host: Option<String> = None;
    let mut https_port: Option<u16> = None;

    let mut http_enable = false;
    let mut http_host: Option<String> = None;
    let mut http_port: Option<u16> = None;

    let mut exclude_simple = false;
    let mut bypass = Vec::new();
    let mut in_exceptions = false;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if in_exceptions {
            if line == "}" {
                in_exceptions = false;
                continue;
            }
            if let Some((_, val)) = line.split_once(':') {
                let item = val.trim();
                if !item.is_empty() {
                    bypass.push(item.to_owned());
                }
            }
            continue;
        }
        if line.starts_with("ExceptionsList") && line.contains('{') {
            in_exceptions = true;
            continue;
        }
        let Some((key, val)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        let val = val.trim();
        match key {
            "SOCKSEnable" => socks_enable = val == "1",
            "SOCKSProxy" if !val.is_empty() => socks_host = Some(val.to_owned()),
            "SOCKSPort" => socks_port = val.parse::<u16>().ok().filter(|p| *p > 0),
            "HTTPSEnable" => https_enable = val == "1",
            "HTTPSProxy" if !val.is_empty() => https_host = Some(val.to_owned()),
            "HTTPSPort" => https_port = val.parse::<u16>().ok().filter(|p| *p > 0),
            "HTTPEnable" => http_enable = val == "1",
            "HTTPProxy" if !val.is_empty() => http_host = Some(val.to_owned()),
            "HTTPPort" => http_port = val.parse::<u16>().ok().filter(|p| *p > 0),
            "ExcludeSimpleHostnames" => exclude_simple = val == "1",
            _ => {}
        }
    }

    let mut config = SystemProxyConfig {
        bypass,
        bypass_simple_hostnames: exclude_simple,
        ..SystemProxyConfig::default()
    };
    if socks_enable && let (Some(host), Some(port)) = (socks_host, socks_port) {
        config.socks = Some(SystemProxyEntry {
            kind: ProxyKind::Socks5,
            host,
            port,
            auth: None,
        });
    }
    if https_enable && let (Some(host), Some(port)) = (https_host, https_port) {
        config.https = Some(SystemProxyEntry {
            kind: ProxyKind::HttpConnect,
            host,
            port,
            auth: None,
        });
    }
    if http_enable && let (Some(host), Some(port)) = (http_host, http_port) {
        config.http = Some(SystemProxyEntry {
            kind: ProxyKind::HttpConnect,
            host,
            port,
            auth: None,
        });
    }

    (!config.is_empty()).then_some(config)
}

/// Parses a proxy specification such as `127.0.0.1:7890`, `http://127.0.0.1:7890`,
/// `socks5://user:pass@127.0.0.1:7891`, or `[::1]:7890`.
pub(crate) fn parse_proxy_spec(raw: &str, default_kind: ProxyKind) -> Option<SystemProxyEntry> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let (kind, url_str) = if let Some((scheme, _)) = trimmed.split_once("://") {
        let scheme = scheme.to_ascii_lowercase();
        let kind = match scheme.as_str() {
            "socks" | "socks5" | "socks5h" => ProxyKind::Socks5,
            "http" | "https" => ProxyKind::HttpConnect,
            _ => return None,
        };
        (kind, trimmed.to_owned())
    } else {
        (default_kind, format!("http://{trimmed}"))
    };

    let parsed = url::Url::parse(&url_str).ok()?;
    let host = parsed.host_str()?.trim_matches(['[', ']']).to_owned();
    if host.is_empty() {
        return None;
    }
    let port = parsed.port().or_else(|| match parsed.scheme() {
        "http" => Some(80),
        "https" => Some(443),
        "socks" | "socks5" | "socks5h" => Some(1080),
        _ => None,
    })?;
    if port == 0 {
        return None;
    }
    let username = percent_encoding::percent_decode_str(parsed.username())
        .decode_utf8_lossy()
        .into_owned();
    let auth = if username.is_empty() {
        None
    } else {
        let password = parsed
            .password()
            .map(|p| {
                percent_encoding::percent_decode_str(p)
                    .decode_utf8_lossy()
                    .into_owned()
            })
            .unwrap_or_default();
        Some((username, SecretValue::new(password)))
    };

    Some(SystemProxyEntry {
        kind,
        host,
        port,
        auth,
    })
}

fn matches_bypass_rule(raw_rule: &str, host: &str, port: u16) -> bool {
    let rule = raw_rule.trim();
    if rule.is_empty() {
        return false;
    }
    if rule == "*" {
        return true;
    }

    // Strip optional scheme prefix (e.g., `http://*.corp.local` in Windows ProxyOverride).
    let rule = rule.split_once("://").map(|(_, rest)| rest).unwrap_or(rule);

    // Optional CIDR match (e.g., `10.0.0.0/8`, `192.168.0.0/16`, `fc00::/7`).
    if let Some((net_str, prefix_str)) = rule.split_once('/') {
        if let (Ok(ip), Ok(net), Ok(prefix)) = (
            host.parse::<IpAddr>(),
            clean_host(net_str).parse::<IpAddr>(),
            prefix_str.parse::<u8>(),
        ) {
            return ip_in_cidr(ip, net, prefix);
        }
        return false;
    }

    // Split optional `:port` suffix when not an unbracketed IPv6 address.
    let (pattern, rule_port) = split_rule_host_port(rule);
    if let Some(expected_port) = rule_port
        && expected_port != port
    {
        return false;
    }

    let pattern = clean_host(pattern).to_ascii_lowercase();
    let target = host.to_ascii_lowercase();
    if pattern.is_empty() {
        return false;
    }

    // Wildcard patterns (`*.example.com`, `*.corp.*`, `10.*`, `192.168.*`).
    if pattern.contains('*') {
        if let Some(suffix) = pattern.strip_prefix("*.")
            && !suffix.contains('*')
        {
            return target == suffix || target.ends_with(&format!(".{suffix}"));
        }
        return wildcard_match(&pattern, &target);
    }

    // Leading dot (`.example.com`): matches domain and all subdomains.
    if let Some(suffix) = pattern.strip_prefix('.') {
        return target == suffix || target.ends_with(&format!(".{suffix}"));
    }

    // Exact match or NO_PROXY domain suffix match (`example.com` matches `api.example.com`).
    if target == pattern {
        return true;
    }
    if target.parse::<IpAddr>().is_err() && pattern.parse::<IpAddr>().is_err() {
        return target.ends_with(&format!(".{pattern}"));
    }
    false
}

fn split_rule_host_port(rule: &str) -> (&str, Option<u16>) {
    if let Some(rest) = rule.strip_prefix('[')
        && let Some((addr, after)) = rest.split_once(']')
    {
        let port = after.strip_prefix(':').and_then(|p| p.parse::<u16>().ok());
        return (addr, port);
    }
    if rule.matches(':').count() == 1
        && let Some((host, port_str)) = rule.split_once(':')
        && let Ok(port) = port_str.parse::<u16>()
    {
        return (host, Some(port));
    }
    (rule, None)
}

fn ip_in_cidr(ip: IpAddr, net: IpAddr, prefix: u8) -> bool {
    match (ip.to_canonical(), net.to_canonical()) {
        (IpAddr::V4(ip), IpAddr::V4(net)) => {
            if prefix > 32 {
                return false;
            }
            let mask = if prefix == 0 {
                0
            } else {
                u32::MAX.checked_shl(32 - u32::from(prefix)).unwrap_or(0)
            };
            (u32::from(ip) & mask) == (u32::from(net) & mask)
        }
        (IpAddr::V6(ip), IpAddr::V6(net)) => {
            if prefix > 128 {
                return false;
            }
            let mask = if prefix == 0 {
                0
            } else {
                u128::MAX.checked_shl(128 - u32::from(prefix)).unwrap_or(0)
            };
            (u128::from(ip) & mask) == (u128::from(net) & mask)
        }
        _ => false,
    }
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut star_idx, mut match_idx) = (None, 0);

    while ti < t.len() {
        if pi < p.len() && p[pi] == t[ti] {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

// Unused import suppression on platforms where Ipv4Addr/Ipv6Addr are only used in tests.
const _: Option<(Ipv4Addr, Ipv6Addr)> = None;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_single_proxy_and_override_parsing() {
        let cfg = parse_windows_proxy(
            "127.0.0.1:7890",
            Some("localhost;127.*;10.*;*.corp.local;<local>"),
        )
        .unwrap();
        assert_eq!(cfg.https.as_ref().unwrap().kind, ProxyKind::HttpConnect);
        assert_eq!(cfg.https.as_ref().unwrap().host, "127.0.0.1");
        assert_eq!(cfg.https.as_ref().unwrap().port, 7890);
        assert!(cfg.bypass_simple_hostnames);

        // External domain uses HTTP CONNECT proxy.
        let external = cfg.resolve_for_target("imap.gmail.com", 993).unwrap();
        assert_eq!(external.kind, ProxyKind::HttpConnect);
        assert_eq!(external.port, 7890);

        // Bypassed patterns and simple hostnames resolve directly.
        assert!(cfg.resolve_for_target("intranet", 443).is_none());
        assert!(cfg.resolve_for_target("mail.corp.local", 993).is_none());
        assert!(cfg.resolve_for_target("10.20.30.40", 993).is_none());
        assert!(cfg.resolve_for_target("127.0.0.1", 11434).is_none());
        assert!(cfg.resolve_for_target("localhost", 11434).is_none());
    }

    #[test]
    fn windows_per_scheme_prefers_socks_then_https_then_http() {
        let cfg = parse_windows_proxy(
            "http=127.0.0.1:7890;https=127.0.0.1:7891;socks=127.0.0.1:7892",
            None,
        )
        .unwrap();
        let route = cfg.resolve_for_target("imap.example.com", 993).unwrap();
        assert_eq!(route.kind, ProxyKind::Socks5);
        assert_eq!(route.port, 7892);

        let no_socks =
            parse_windows_proxy("http=127.0.0.1:7890;https=127.0.0.1:7891", None).unwrap();
        assert_eq!(
            no_socks
                .resolve_for_target("imap.example.com", 993)
                .unwrap()
                .port,
            7891
        );
        assert_eq!(
            no_socks
                .resolve_for_target("images.example.com", 80)
                .unwrap()
                .port,
            7890
        );
    }

    #[test]
    fn macos_scutil_proxy_output_parsing() {
        let sample = r#"
<dictionary> {
  ExceptionsList : <array> {
    0 : *.local
    1 : 169.254/16
    2 : corp.example.com
  }
  ExcludeSimpleHostnames : 1
  HTTPEnable : 1
  HTTPPort : 7890
  HTTPProxy : 127.0.0.1
  HTTPSEnable : 1
  HTTPSPort : 7890
  HTTPSProxy : 127.0.0.1
  SOCKSEnable : 1
  SOCKSPort : 7891
  SOCKSProxy : 127.0.0.1
}
"#;
        let cfg = parse_macos_scutil(sample).unwrap();
        let route = cfg.resolve_for_target("api.openai.com", 443).unwrap();
        assert_eq!(route.kind, ProxyKind::Socks5);
        assert_eq!(route.host, "127.0.0.1");
        assert_eq!(route.port, 7891);

        assert!(cfg.resolve_for_target("printer.local", 443).is_none());
        assert!(
            cfg.resolve_for_target("mail.corp.example.com", 993)
                .is_none()
        );
        assert!(cfg.resolve_for_target("myserver", 443).is_none());
    }

    #[test]
    fn loopback_is_always_bypassed_even_without_bypass_rules() {
        let cfg = SystemProxyConfig {
            socks: Some(SystemProxyEntry {
                kind: ProxyKind::Socks5,
                host: "127.0.0.1".into(),
                port: 7891,
                auth: None,
            }),
            ..SystemProxyConfig::default()
        };
        for host in [
            "localhost",
            "LOCALHOST",
            "api.localhost",
            "127.0.0.1",
            "127.0.0.2",
            "::1",
            "[::1]",
            "::ffff:127.0.0.1",
        ] {
            assert!(
                cfg.resolve_for_target(host, 11434).is_none(),
                "expected loopback bypass for {host}"
            );
        }
        assert!(cfg.resolve_for_target("api.openai.com", 443).is_some());
    }

    #[test]
    fn multi_wildcard_bypass_patterns_use_wildcard_matcher() {
        let cfg = SystemProxyConfig {
            socks: Some(SystemProxyEntry {
                kind: ProxyKind::Socks5,
                host: "127.0.0.1".into(),
                port: 7891,
                auth: None,
            }),
            bypass: vec!["*.corp.*".into()],
            ..SystemProxyConfig::default()
        };
        assert!(cfg.resolve_for_target("mail.corp.internal", 443).is_none());
        assert!(cfg.resolve_for_target("a.corp.example", 443).is_none());
        assert!(cfg.resolve_for_target("example.com", 443).is_some());
    }
}
