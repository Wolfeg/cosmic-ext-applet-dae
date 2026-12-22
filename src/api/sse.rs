// SPDX-License-Identifier: GPL-3.0-only

use std::future::Future;
use std::time::Duration;

use futures::StreamExt;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue};
use reqwest::redirect;

use super::types::{LogRecord, NoticeItem};
use crate::config::validate_http_url;

const MAX_SSE_BUFFER_BYTES: usize = 64 * 1024;
const LAST_EVENT_ID_HEADER: &str = "Last-Event-ID";

/// Incremental Server-Sent Events parser tuned for `daeuniverse/native` streams.
#[derive(Debug, Default)]
pub struct SseParser {
    buffer: String,
    current_id: Option<String>,
    current_event: Option<String>,
    current_data: Vec<String>,
    current_data_bytes: usize,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SseEvent {
    pub id: Option<String>,
    pub event: String,
    pub data: String,
}

impl SseParser {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, chunk: &str) -> Vec<SseEvent> {
        self.buffer.push_str(chunk);
        if self.buffer.len() > MAX_SSE_BUFFER_BYTES {
            tracing::warn!("SSE line buffer exceeded limit, resetting parser state");
            self.reset_frame();
            self.buffer.clear();
            return Vec::new();
        }
        let mut events = Vec::new();

        while let Some(pos) = self.buffer.find('\n') {
            let line = self.buffer[..pos].trim_end_matches('\r').to_string();
            self.buffer.drain(..=pos);

            if line.is_empty() {
                if self.current_data.is_empty() {
                    self.reset_frame();
                } else {
                    events.push(SseEvent {
                        id: self.current_id.take(),
                        event: self
                            .current_event
                            .take()
                            .unwrap_or_else(|| "message".to_string()),
                        data: self.current_data.join("\n"),
                    });
                    self.current_data.clear();
                    self.current_data_bytes = 0;
                }
                continue;
            }

            if line.starts_with(':') {
                continue;
            }

            if let Some(rest) = line.strip_prefix("id:") {
                let value = rest.trim();
                if !value.is_empty() && !value.contains('\0') {
                    self.current_id = Some(value.to_string());
                }
            } else if let Some(rest) = line.strip_prefix("event:") {
                self.current_event = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("data:") {
                let value = rest.strip_prefix(' ').unwrap_or(rest);
                self.current_data_bytes = self.current_data_bytes.saturating_add(value.len());
                if self.current_data_bytes > MAX_SSE_BUFFER_BYTES {
                    tracing::warn!("SSE event payload exceeded limit, dropping frame");
                    self.reset_frame();
                } else {
                    self.current_data.push(value.to_string());
                }
            }
        }

        events
    }

    fn reset_frame(&mut self) {
        self.current_id = None;
        self.current_event = None;
        self.current_data.clear();
        self.current_data_bytes = 0;
    }
}

/// Decodes the longest valid UTF-8 prefix from `pending`, retaining incomplete trailing bytes.
pub fn drain_valid_utf8(pending: &mut Vec<u8>) -> String {
    let valid = match std::str::from_utf8(pending) {
        Ok(s) => s.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        Err(_) => pending.len(),
    };
    if valid == 0 {
        return String::new();
    }
    let text = String::from_utf8_lossy(&pending[..valid]).into_owned();
    pending.drain(..valid);
    text
}

/// Continuously streams `warn`+ logs from `/api/v1/logs?level=warn` with exponential backoff.
pub async fn stream_warn_logs<F, Fut>(base_url: String, token: Option<String>, mut on_notice: F)
where
    F: FnMut(NoticeItem) -> Fut + Send,
    Fut: Future<Output = ()> + Send,
{
    let Ok(mut url) = validate_http_url(&base_url) else {
        tracing::warn!("SSE skipped: invalid API base URL");
        return;
    };
    if let Ok(mut path) = url.path_segments_mut() {
        path.pop_if_empty();
        path.push("api").push("v1").push("logs");
    }
    url.query_pairs_mut().append_pair("level", "warn");

    let mut headers = HeaderMap::new();
    headers.insert(ACCEPT, HeaderValue::from_static("text/event-stream"));
    if let Some(tok) = token {
        let trimmed = tok.trim();
        if !trimmed.is_empty() {
            match HeaderValue::from_str(&format!("Bearer {trimmed}")) {
                Ok(mut val) => {
                    val.set_sensitive(true);
                    headers.insert(AUTHORIZATION, val);
                }
                Err(err) => {
                    tracing::warn!(%err, "SSE API token contains invalid HTTP header characters");
                    return;
                }
            }
        }
    }

    let Ok(client) = reqwest::Client::builder()
        .no_proxy()
        .redirect(redirect::Policy::none())
        .default_headers(headers)
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(Duration::from_secs(45))
        .build()
    else {
        tracing::warn!("failed to build SSE HTTP client");
        return;
    };

    let backoffs = [2_u64, 5, 15, 30];
    let mut attempt = 0_usize;
    let mut last_event_id: Option<String> = None;

    loop {
        let mut req = client.get(url.clone());
        if let Some(ref id) = last_event_id
            && let Ok(val) = HeaderValue::from_str(id)
        {
            req = req.header(LAST_EVENT_ID_HEADER, val);
        }

        match req.send().await {
            Ok(resp) if resp.status().is_success() => {
                let mut parser = SseParser::new();
                let mut pending = Vec::new();
                let mut stream = resp.bytes_stream();
                let mut got_event = false;

                while let Some(chunk_res) = stream.next().await {
                    let Ok(bytes) = chunk_res else {
                        break;
                    };
                    pending.extend_from_slice(&bytes);
                    if pending.len() > MAX_SSE_BUFFER_BYTES {
                        pending.clear();
                        break;
                    }
                    let text = drain_valid_utf8(&mut pending);
                    for ev in parser.feed(&text) {
                        got_event = true;
                        if let Some(id) = ev.id {
                            last_event_id = Some(id);
                        }
                        if ev.event == "log"
                            && let Ok(record) = serde_json::from_str::<LogRecord>(&ev.data)
                        {
                            on_notice(NoticeItem::from_log(record)).await;
                        }
                    }
                }
                if got_event {
                    attempt = 0;
                }
            }
            Ok(resp) if resp.status().as_u16() == 409 => {
                last_event_id = None;
                continue;
            }
            Ok(resp) if matches!(resp.status().as_u16(), 401 | 403 | 404) => {
                tokio::time::sleep(Duration::from_secs(30)).await;
                continue;
            }
            _ => {}
        }

        let delay = backoffs[attempt.min(backoffs.len() - 1)];
        attempt = attempt.saturating_add(1);
        tokio::time::sleep(Duration::from_secs(delay)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chunked_sse_with_heartbeats_and_id() {
        let mut parser = SseParser::new();
        let part1 = ": heartbeat\n\nid: evt-1\nevent: stream.ready\ndata: {\"ok\":true}\n";
        assert_eq!(parser.feed(part1), Vec::<SseEvent>::new());

        let part2 = "\nid: evt-2\nevent: log\r\ndata: {\"ts\":\"2026-12-22T17:53:23Z\",\"level\":\"warn\",\"message\":\"probe timeout\",\"fields\":{\"dialer\":\"nl\"}}\r\n\r\n";
        let events = parser.feed(part2);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].id.as_deref(), Some("evt-1"));
        assert_eq!(events[1].id.as_deref(), Some("evt-2"));
        assert_eq!(events[1].event, "log");

        let rec: LogRecord = serde_json::from_str(&events[1].data).unwrap();
        let notice = NoticeItem::from_log(rec);
        assert_eq!(notice.level, "warn");
        assert!(notice.message.contains("probe timeout"));
        assert!(notice.message.contains("dialer=nl"));
    }

    #[test]
    fn preserves_split_utf8_across_chunks_and_multiline_data() {
        let sample = "🇯🇵 Япония".as_bytes();
        let mut pending = sample[..5].to_vec();
        let first = drain_valid_utf8(&mut pending);
        assert_eq!(first, "🇯");
        pending.extend_from_slice(&sample[5..]);
        let second = drain_valid_utf8(&mut pending);
        assert_eq!(format!("{first}{second}"), "🇯🇵 Япония");
        assert_eq!(pending, [] as [u8; 0]);

        let mut parser = SseParser::new();
        assert_eq!(
            parser.feed("event: log\ndata: line1\ndata: line2\n"),
            Vec::<SseEvent>::new()
        );
        let events = parser.feed("\n");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, "line1\nline2");
    }

    #[test]
    fn drops_oversized_sse_buffer() {
        let mut parser = SseParser::new();
        let big = "a".repeat(MAX_SSE_BUFFER_BYTES + 10);
        assert_eq!(parser.feed(&big), Vec::<SseEvent>::new());
        let events = parser.feed("event: log\ndata: ok\n\n");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].data, "ok");
    }
}
