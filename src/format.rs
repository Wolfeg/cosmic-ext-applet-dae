// SPDX-License-Identifier: GPL-3.0-only

/// Formats bytes per second as a human-readable rate with a KB/s floor (e.g. `0.0 KB/s`, `790.7 KB/s`, `1.50 MB/s`).
#[must_use]
pub fn format_rate(bytes_per_sec: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;

    #[allow(clippy::cast_precision_loss)]
    let value = bytes_per_sec as f64;
    if value < MIB && (value / KIB) < 1023.95 {
        format!("{:.1} KB/s", value / KIB)
    } else if value < GIB && (value / MIB) < 1023.995 {
        format!("{:.2} MB/s", value / MIB)
    } else {
        format!("{:.2} GB/s", value / GIB)
    }
}

/// Formats bytes per second compactly for the panel with a KB/s floor (e.g. `0.0K`, `790K`, `1.2M`, `15M`).
#[must_use]
pub fn format_rate_compact(bytes_per_sec: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;

    #[allow(clippy::cast_precision_loss)]
    let value = bytes_per_sec as f64;
    let kb = value / KIB;
    if kb < 9.95 {
        format!("{kb:.1}K")
    } else if kb < 999.5 {
        format!("{kb:.0}K")
    } else {
        let mb = value / MIB;
        if mb < 9.95 {
            format!("{mb:.1}M")
        } else if mb < 999.5 {
            format!("{mb:.0}M")
        } else {
            let gb = value / GIB;
            if gb < 9.95 {
                format!("{gb:.1}G")
            } else {
                format!("{gb:.0}G")
            }
        }
    }
}

/// Formats byte counts using binary prefixes (e.g. `98.7 MB`, `1.32 GB`).
#[must_use]
pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    const TIB: f64 = GIB * 1024.0;

    #[allow(clippy::cast_precision_loss)]
    let value = bytes as f64;
    if value < KIB {
        format!("{bytes} B")
    } else if value < MIB && (value / KIB) < 1023.95 {
        format!("{:.1} KB", value / KIB)
    } else if value < GIB && (value / MIB) < 1023.995 {
        format!("{:.2} MB", value / MIB)
    } else if value < TIB && (value / GIB) < 1023.995 {
        format!("{:.2} GB", value / GIB)
    } else {
        format!("{:.2} TB", value / TIB)
    }
}

/// Formats uptime seconds compactly (e.g. `42s`, `36m`, `2h 14m`, `3d 4h`).
#[must_use]
pub fn format_uptime(seconds: u64) -> String {
    if seconds < 60 {
        format!("{seconds}s")
    } else if seconds < 3600 {
        format!("{}m", seconds / 60)
    } else if seconds < 86_400 {
        let hours = seconds / 3600;
        let mins = (seconds % 3600) / 60;
        if mins == 0 {
            format!("{hours}h")
        } else {
            format!("{hours}h {mins}m")
        }
    } else {
        let days = seconds / 86_400;
        let hours = (seconds % 86_400) / 3600;
        if hours == 0 {
            format!("{days}d")
        } else {
            format!("{days}d {hours}h")
        }
    }
}

/// Formats latency in milliseconds (e.g. `332 ms`, or em-dash when unavailable).
#[must_use]
pub fn format_latency(ms: Option<f64>) -> String {
    match ms {
        Some(v) if v.is_finite() && v >= 0.0 => format!("{v:.0} ms"),
        _ => "—".to_string(),
    }
}

/// Formats latency compactly for the panel (e.g. `42 ms`, `1.2 s`, or `—`).
#[must_use]
pub fn format_latency_compact(ms: Option<f64>) -> String {
    match ms {
        Some(v) if v.is_finite() && v >= 0.0 => {
            if v < 999.5 {
                format!("{v:.0} ms")
            } else {
                format!("{:.1} s", v / 1000.0)
            }
        }
        _ => "—".to_string(),
    }
}

/// Extracts up to 8 characters of time from an RFC3339 timestamp without byte-slicing.
#[must_use]
pub fn format_time_short(ts: &str) -> String {
    if let Some((_, time_part)) = ts.split_once('T') {
        let trimmed = time_part.trim_end_matches('Z');
        if !trimmed.is_empty() {
            return trimmed.chars().take(8).collect();
        }
    }
    ts.chars().take(8).collect()
}

/// Strips Go `net/http` verb+URL prefixes and redacts embedded URLs/proxy URIs so
/// subscription tokens and node credentials never appear in the UI.
#[must_use]
pub fn sanitize_error_message(raw: &str) -> String {
    let mut text = raw.trim();
    for prefix in [
        "Get \"",
        "Post \"",
        "Put \"",
        "Delete \"",
        "Head \"",
        "Patch \"",
    ] {
        if let Some(rest) = text.strip_prefix(prefix)
            && let Some((_, after)) = rest.split_once("\": ")
        {
            text = after.trim();
            break;
        }
    }

    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(sep_idx) = rest.find("://") {
        let prefix = &rest[..sep_idx];
        let scheme_start = prefix
            .rfind(|c: char| !c.is_ascii_alphanumeric() && c != '+' && c != '-' && c != '.')
            .map_or(0, |i| i + 1);
        let scheme = &prefix[scheme_start..];
        if scheme.is_empty() || !scheme.as_bytes()[0].is_ascii_alphabetic() {
            out.push_str(&rest[..sep_idx + 3]);
            rest = &rest[sep_idx + 3..];
            continue;
        }

        out.push_str(&prefix[..scheme_start]);
        let after_sep = &rest[sep_idx + 3..];
        let uri_end = after_sep
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ')' | ']' | ',' | ';'))
            .unwrap_or(after_sep.len());
        let full_uri = &rest[scheme_start..sep_idx + 3 + uri_end];
        let scheme_lower = scheme.to_ascii_lowercase();

        if matches!(scheme_lower.as_str(), "http" | "https") {
            if let Ok(url) = reqwest::Url::parse(full_uri)
                && let Some(host) = url.host_str()
                && !host.is_empty()
            {
                out.push_str(&scheme_lower);
                out.push_str("://");
                out.push_str(host);
                out.push_str("/…");
            } else {
                out.push_str(&scheme_lower);
                out.push_str("://<redacted>");
            }
        } else {
            out.push_str(&scheme_lower);
            out.push_str("://<redacted>");
        }

        rest = &after_sep[uri_end..];
    }
    out.push_str(rest);
    out.trim().to_string()
}

fn is_regional_indicator(c: char) -> bool {
    ('\u{1F1E6}'..='\u{1F1FF}').contains(&c)
}

/// Extracts the first Unicode country flag emoji (two consecutive Regional Indicator symbols),
/// if present anywhere in `s`.
#[must_use]
pub fn extract_flag(s: &str) -> Option<String> {
    let mut prev: Option<char> = None;
    for c in s.chars() {
        if is_regional_indicator(c) {
            if let Some(first) = prev {
                let mut flag = String::with_capacity(8);
                flag.push(first);
                flag.push(c);
                return Some(flag);
            }
            prev = Some(c);
        } else {
            prev = None;
        }
    }
    None
}

/// Safely truncates a UTF-8 label (including emoji/CJK/Cyrillic) to `max_chars` scalar values
/// without splitting Regional Indicator flag pairs or leaving trailing spaces before `…`.
#[must_use]
pub fn truncate_label(s: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let mut take = max_chars - 1;
    if take > 0 && is_regional_indicator(chars[take - 1]) && is_regional_indicator(chars[take]) {
        let preceding = chars[..take]
            .iter()
            .rev()
            .take_while(|c| is_regional_indicator(**c))
            .count();
        if preceding % 2 == 1 {
            take -= 1;
        }
    }
    let mut out: String = chars[..take].iter().collect();
    while out.ends_with(char::is_whitespace) {
        out.pop();
    }
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_formatting() {
        assert_eq!(format_rate(0), "0.0 KB/s");
        assert_eq!(format_rate(50), "0.0 KB/s");
        assert_eq!(format_rate(512), "0.5 KB/s");
        assert_eq!(format_rate(2048), "2.0 KB/s");
        assert_eq!(format_rate(1_048_575), "1.00 MB/s");
        assert_eq!(format_rate(1_572_864), "1.50 MB/s");
    }

    #[test]
    fn compact_rate_formatting() {
        assert_eq!(format_rate_compact(0), "0.0K");
        assert_eq!(format_rate_compact(25), "0.0K");
        assert_eq!(format_rate_compact(512), "0.5K");
        assert_eq!(format_rate_compact(1536), "1.5K");
        assert_eq!(format_rate_compact(10_188), "9.9K");
        assert_eq!(format_rate_compact(10_189), "10K");
        assert_eq!(format_rate_compact(790 * 1024), "790K");
        assert_eq!(format_rate_compact(1_023_488), "1.0M");
        assert_eq!(format_rate_compact(1_048_575), "1.0M");
        assert_eq!(format_rate_compact(2 * 1024 * 1024), "2.0M");
        assert_eq!(format_rate_compact(15 * 1024 * 1024), "15M");
        assert_eq!(format_rate_compact(1024 * 1024 * 1024), "1.0G");
    }

    #[test]
    fn bytes_and_uptime() {
        assert_eq!(format_bytes(999), "999 B");
        assert_eq!(format_bytes(1_048_575), "1.00 MB");
        assert_eq!(format_bytes(103_530_496), "98.73 MB");
        assert_eq!(format_bytes(1_319_496_798), "1.23 GB");
        assert_eq!(format_uptime(45), "45s");
        assert_eq!(format_uptime(2175), "36m");
        assert_eq!(format_uptime(3600 + 840), "1h 14m");
        assert_eq!(format_uptime(86_400 * 2 + 3600 * 5), "2d 5h");
    }

    #[test]
    fn latency_time_and_truncate() {
        assert_eq!(format_latency(Some(332.18)), "332 ms");
        assert_eq!(format_latency(None), "—");
        assert_eq!(format_latency_compact(Some(42.3)), "42 ms");
        assert_eq!(format_latency_compact(Some(999.6)), "1.0 s");
        assert_eq!(format_latency_compact(Some(1460.0)), "1.5 s");
        assert_eq!(format_latency_compact(None), "—");
        assert_eq!(extract_flag("🇵🇱 DISP Hy2").as_deref(), Some("🇵🇱"));
        assert_eq!(extract_flag("DISP hysteria 🇵🇱-wolfeg").as_deref(), Some("🇵🇱"));
        assert_eq!(extract_flag("Frankfurt-01"), None);
        assert_eq!(extract_flag("\u{1F1F5}abc"), None);
        assert_eq!(format_time_short("2026-12-22T17:53:23.694Z"), "17:53:23");
        assert_eq!(format_time_short("2026-12-22T12:34Z"), "12:34");
        assert_eq!(format_time_short("2026-12-22TМосква"), "Москва");
        assert_eq!(format_time_short("T12:34:5ж"), "12:34:5ж");
        assert_eq!(truncate_label("DISP hysteria 🇵🇱-wolfeg", 14), "DISP hysteria…");
        assert_eq!(truncate_label("DISP hysteria 🇵🇱-wolfeg", 16), "DISP hysteria…");
        assert_eq!(
            truncate_label("DISP hysteria 🇵🇱-wolfeg", 28),
            "DISP hysteria 🇵🇱-wolfeg"
        );
        assert_eq!(truncate_label("🇯🇵 Япония", 20), "🇯🇵 Япония");
        assert_eq!(truncate_label("Привет мир", 7), "Привет…");
    }

    #[test]
    fn sanitizes_urls_and_proxy_uris_in_errors() {
        assert_eq!(
            sanitize_error_message(
                r#"Get "https://sub.example.com/secret-token": context deadline exceeded"#
            ),
            "context deadline exceeded"
        );
        assert_eq!(
            sanitize_error_message(
                r#"failed to refresh subscription "https://sub.example.com/tok123?a=1": EOF"#
            ),
            r#"failed to refresh subscription "https://sub.example.com/…": EOF"#
        );
        assert_eq!(
            sanitize_error_message("failed to parse node: create vless://uuid@1.2.3.4:443?pbk=abc"),
            "failed to parse node: create vless://<redacted>"
        );
        assert_eq!(
            sanitize_error_message("plain error without urls"),
            "plain error without urls"
        );
    }
}
