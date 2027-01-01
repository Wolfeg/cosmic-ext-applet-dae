// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;
use std::net::IpAddr;

use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
use reqwest::Url;
use serde::{Deserialize, Serialize};

pub const DEFAULT_API_URL: &str = "http://127.0.0.1:9527";
pub const DEFAULT_POLL_INTERVAL_SECS: u64 = 2;
pub const TOKEN_ENV_VAR: &str = "DAE_API_TOKEN";

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub enum PanelDisplayMode {
    #[default]
    Speed,
    ActiveNode,
    IconOnly,
}

impl PanelDisplayMode {
    pub const ALL: [Self; 3] = [Self::Speed, Self::ActiveNode, Self::IconOnly];
}

#[derive(Debug, Default, Clone, Copy, Eq, PartialEq, Serialize, Deserialize)]
pub enum PanelLayout {
    #[default]
    Stacked,
    OneLine,
}

impl PanelLayout {
    pub const ALL: [Self; 2] = [Self::Stacked, Self::OneLine];
}

#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, CosmicConfigEntry, Eq, PartialEq)]
#[version = 1]
pub struct Config {
    pub api_url: String,
    pub api_token: String,
    pub web_ui_url: String,
    pub poll_interval_secs: u64,
    pub panel_mode: PanelDisplayMode,
    pub panel_layout: PanelLayout,
    pub panel_flag_only: bool,
    pub panel_show_latency: bool,
    pub selected_group_id: String,
    pub show_traffic: bool,
    pub show_resources: bool,
    pub show_groups: bool,
    pub show_availability: bool,
    pub show_outbounds: bool,
    pub show_providers: bool,
    pub show_notices: bool,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let token_dbg = if self.api_token.trim().is_empty() {
            ""
        } else {
            "<redacted>"
        };
        f.debug_struct("Config")
            .field("api_url", &self.api_url)
            .field("api_token", &token_dbg)
            .field("web_ui_url", &self.web_ui_url)
            .field("poll_interval_secs", &self.poll_interval_secs)
            .field("panel_mode", &self.panel_mode)
            .field("panel_layout", &self.panel_layout)
            .field("panel_flag_only", &self.panel_flag_only)
            .field("panel_show_latency", &self.panel_show_latency)
            .field("selected_group_id", &self.selected_group_id)
            .field("show_traffic", &self.show_traffic)
            .field("show_resources", &self.show_resources)
            .field("show_groups", &self.show_groups)
            .field("show_availability", &self.show_availability)
            .field("show_outbounds", &self.show_outbounds)
            .field("show_providers", &self.show_providers)
            .field("show_notices", &self.show_notices)
            .finish()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            api_url: DEFAULT_API_URL.to_string(),
            api_token: String::new(),
            web_ui_url: String::new(),
            poll_interval_secs: DEFAULT_POLL_INTERVAL_SECS,
            panel_mode: PanelDisplayMode::Speed,
            panel_layout: PanelLayout::Stacked,
            panel_flag_only: false,
            panel_show_latency: true,
            selected_group_id: String::new(),
            show_traffic: true,
            show_resources: true,
            show_groups: true,
            show_availability: true,
            show_outbounds: true,
            show_providers: true,
            show_notices: true,
        }
    }
}

fn resolve_token(env_val: Option<&str>, cfg_val: &str) -> Option<String> {
    if let Some(env_token) = env_val {
        let trimmed = env_token.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let trimmed = cfg_val.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Validates that a URL uses `http` or `https`, has a non-empty host, and has no
/// embedded credentials, query string, or fragment.
pub fn validate_http_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    let url = Url::parse(trimmed).map_err(|e| format!("Invalid URL: {e}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(format!("Unsupported URL scheme: {}", url.scheme()));
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err("URL host is required".to_string());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("URL must not contain embedded credentials".to_string());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("URL must not contain query or fragment".to_string());
    }
    Ok(url)
}

/// Returns true when the URL host is `localhost` or a loopback IP address.
#[must_use]
pub fn is_loopback_url(url: &Url) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let clean = host.trim_start_matches('[').trim_end_matches(']');
    if clean.eq_ignore_ascii_case("localhost") {
        return true;
    }
    clean.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Returns true when a bearer token would be sent over plain HTTP to a non-loopback host.
#[must_use]
pub fn is_insecure_remote_token(api_url: &str, has_token: bool) -> bool {
    if !has_token {
        return false;
    }
    let Ok(url) = Url::parse(api_url.trim()) else {
        return false;
    };
    url.scheme() == "http" && !is_loopback_url(&url)
}

impl Config {
    /// Returns the bearer token from `DAE_API_TOKEN` if set and non-empty, otherwise from config.
    #[must_use]
    pub fn effective_token(&self) -> Option<String> {
        let env_token = std::env::var(TOKEN_ENV_VAR).ok();
        resolve_token(env_token.as_deref(), &self.api_token)
    }

    #[must_use]
    pub fn env_token_active() -> bool {
        std::env::var(TOKEN_ENV_VAR).is_ok_and(|v| !v.trim().is_empty())
    }

    #[must_use]
    pub fn normalized_api_url(&self) -> String {
        let trimmed = self.api_url.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            DEFAULT_API_URL.to_string()
        } else {
            trimmed.to_string()
        }
    }

    #[must_use]
    pub fn effective_web_ui_url(&self) -> String {
        let trimmed = self.web_ui_url.trim();
        if trimmed.is_empty() {
            format!("{}/", self.normalized_api_url())
        } else {
            trimmed.to_string()
        }
    }

    /// Validates the Web UI URL before launching an external browser handler.
    pub fn validated_web_ui_url(&self) -> Result<String, String> {
        let candidate = self.effective_web_ui_url();
        let url = Url::parse(candidate.trim()).map_err(|e| format!("Invalid URL: {e}"))?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err(format!("Unsupported URL scheme: {}", url.scheme()));
        }
        if url.host_str().is_none_or(str::is_empty) {
            return Err("URL host is required".to_string());
        }
        Ok(url.to_string())
    }

    #[must_use]
    pub fn clamped_poll_interval(&self) -> u64 {
        self.poll_interval_secs.clamp(1, 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panel_mode_serde_roundtrip() {
        for mode in PanelDisplayMode::ALL {
            let encoded = serde_json::to_string(&mode).expect("serialize mode");
            let decoded: PanelDisplayMode =
                serde_json::from_str(&encoded).expect("deserialize mode");
            assert_eq!(decoded, mode);
        }
        for layout in PanelLayout::ALL {
            let encoded = serde_json::to_string(&layout).expect("serialize layout");
            let decoded: PanelLayout = serde_json::from_str(&encoded).expect("deserialize layout");
            assert_eq!(decoded, layout);
        }
    }

    #[test]
    fn config_url_and_interval_helpers() {
        let mut cfg = Config {
            api_url: "  http://10.0.0.1:9527/  ".to_string(),
            web_ui_url: String::new(),
            poll_interval_secs: 0,
            ..Config::default()
        };
        assert_eq!(cfg.normalized_api_url(), "http://10.0.0.1:9527");
        assert_eq!(cfg.effective_web_ui_url(), "http://10.0.0.1:9527/");
        assert_eq!(cfg.clamped_poll_interval(), 1);

        cfg.api_url = "   ".to_string();
        cfg.web_ui_url = " https://dae.example.local/ ".to_string();
        cfg.poll_interval_secs = 120;
        assert_eq!(cfg.normalized_api_url(), DEFAULT_API_URL);
        assert_eq!(cfg.effective_web_ui_url(), "https://dae.example.local/");
        assert_eq!(cfg.clamped_poll_interval(), 60);
    }

    #[test]
    fn resolves_token_with_env_priority() {
        assert_eq!(resolve_token(None, ""), None);
        assert_eq!(resolve_token(Some("   "), "  "), None);
        assert_eq!(
            resolve_token(None, "  cfg-secret  ").as_deref(),
            Some("cfg-secret")
        );
        assert_eq!(
            resolve_token(Some("   "), "cfg-secret").as_deref(),
            Some("cfg-secret")
        );
        assert_eq!(
            resolve_token(Some("  env-secret "), "cfg-secret").as_deref(),
            Some("env-secret")
        );
    }

    #[test]
    fn debug_redacts_api_token() {
        let cfg = Config {
            api_token: "super-secret-value".to_string(),
            ..Config::default()
        };
        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains("super-secret-value"));
        assert!(dbg.contains("<redacted>"));
    }

    #[test]
    fn validates_http_urls_and_detects_insecure_remote_token() {
        assert!(validate_http_url("http://127.0.0.1:9527").is_ok());
        assert!(validate_http_url("https://dae.example.com/prefix").is_ok());
        assert!(validate_http_url("file:///etc/passwd").is_err());
        assert!(validate_http_url("127.0.0.1:9527").is_err());
        assert!(validate_http_url("http://user:pass@127.0.0.1:9527").is_err());
        assert!(validate_http_url("http://127.0.0.1:9527?foo=1").is_err());

        let cfg_bad = Config {
            web_ui_url: "file:///etc/passwd".to_string(),
            ..Config::default()
        };
        assert!(cfg_bad.validated_web_ui_url().is_err());

        assert!(!is_insecure_remote_token("http://127.0.0.1:9527", true));
        assert!(!is_insecure_remote_token("http://[::1]:9527", true));
        assert!(!is_insecure_remote_token("http://localhost:9527", true));
        assert!(!is_insecure_remote_token("https://10.0.0.2:9527", true));
        assert!(!is_insecure_remote_token("http://10.0.0.2:9527", false));
        assert!(is_insecure_remote_token("http://10.0.0.2:9527", true));
    }
}
