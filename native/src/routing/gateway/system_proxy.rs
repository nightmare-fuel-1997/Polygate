//! Follow the Windows system proxy for proxy routes whose address is `system://...`.
//!
//! Residential clients often pick a fresh local port on every launch and update the
//! Windows system proxy (`HKCU\...\Internet Settings`). Resolving at request time
//! keeps `system://auto` pointing at whatever port is current.

pub fn is_system_proxy_url(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u == "system" || u.starts_with("system:")
}

/// Pass ordinary proxy URLs through; resolve `system://` against current system settings.
pub fn resolve_proxy_url(url: &str) -> Result<String, String> {
    if !is_system_proxy_url(url) {
        return Ok(url.to_string());
    }
    system_proxy_url()
}

#[cfg(windows)]
fn system_proxy_url() -> Result<String, String> {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings")
        .map_err(|e| format!("Cannot read Windows Internet Settings: {e}"))?;
    let enabled: u32 = key.get_value("ProxyEnable").unwrap_or(0);
    if enabled != 1 {
        return Err("Windows system proxy is turned off; nothing to follow.".to_string());
    }
    let raw: String = key
        .get_value("ProxyServer")
        .map_err(|_| "Windows system proxy has no ProxyServer value.".to_string())?;
    system_proxy_from_raw(&raw)
}

#[cfg(not(windows))]
fn system_proxy_url() -> Result<String, String> {
    Err("System proxy routes are only supported on Windows.".to_string())
}

fn normalize_scheme(v: &str, default_scheme: &str) -> String {
    let v = v.trim();
    if v.contains("://") {
        v.to_string()
    } else {
        format!("{default_scheme}://{v}")
    }
}

fn system_proxy_from_raw(raw: &str) -> Result<String, String> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("Windows system proxy has no server set.".to_string());
    }
    if s.contains('=') {
        // Per-protocol form: http=host:port;https=host:port;socks=host:port
        let mut http: Option<String> = None;
        let mut socks: Option<String> = None;
        for part in s.split(';') {
            let Some((k, v)) = part.trim().split_once('=') else { continue };
            let k = k.trim().to_ascii_lowercase();
            let v = v.trim();
            if v.is_empty() {
                continue;
            }
            match k.as_str() {
                "http" | "https" if http.is_none() => http = Some(v.to_string()),
                "socks" if socks.is_none() => socks = Some(v.to_string()),
                _ => {}
            }
        }
        if let Some(v) = http {
            return Ok(normalize_scheme(&v, "http"));
        }
        if let Some(v) = socks {
            return Ok(normalize_scheme(&v, "socks5h"));
        }
        return Err("Windows system proxy has no usable proxy entry.".to_string());
    }
    Ok(normalize_scheme(s, "http"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_plain_and_per_protocol_system_proxy_values() {
        assert_eq!(
            system_proxy_from_raw("127.0.0.1:4460").unwrap(),
            "http://127.0.0.1:4460"
        );
        assert_eq!(
            system_proxy_from_raw("http://127.0.0.1:4460").unwrap(),
            "http://127.0.0.1:4460"
        );
        assert_eq!(
            system_proxy_from_raw("http=127.0.0.1:8000;https=127.0.0.1:8001;socks=127.0.0.1:1080")
                .unwrap(),
            "http://127.0.0.1:8000"
        );
        assert_eq!(
            system_proxy_from_raw("socks=127.0.0.1:1080").unwrap(),
            "socks5h://127.0.0.1:1080"
        );
        assert!(system_proxy_from_raw("").is_err());
        assert!(is_system_proxy_url("system://auto"));
        assert!(is_system_proxy_url("SYSTEM://auto"));
        assert!(!is_system_proxy_url("http://127.0.0.1:8080"));
        assert_eq!(
            resolve_proxy_url("http://127.0.0.1:8080").unwrap(),
            "http://127.0.0.1:8080"
        );
    }
}
