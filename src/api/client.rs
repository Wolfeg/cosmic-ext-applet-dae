// SPDX-License-Identifier: GPL-3.0-only

use std::fmt;
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE, HeaderMap, HeaderValue, LOCATION, RETRY_AFTER};
use reqwest::{RequestBuilder, Url, redirect};
use serde::de::DeserializeOwned;

use super::types::{
    ApiErrorEnvelope, CapabilitiesResponse, GroupDetail, GroupSelectionRequest, GroupSummary,
    NodeItem, NodesResponse, Operation, OperationAccepted, ProviderItem, ProvidersResponse,
    RuntimeMemoryResponse, RuntimeOutboundsResponse, RuntimeResponse, TrafficHistoryResponse,
    VersionResponse,
};
use crate::config::validate_http_url;

const MAX_PAGES: usize = 20;
const MAX_TRANSIENT_POLL_RETRIES: u8 = 3;

#[derive(Debug, Clone)]
pub enum ApiError {
    InvalidConfig(String),
    Unauthorized,
    Unreachable(String),
    HttpStatus(u16, String),
    OperationFailed(String),
    Decode(String),
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(msg) => write!(f, "Invalid configuration: {msg}"),
            Self::Unauthorized => write!(f, "Unauthorized (check API token)"),
            Self::Unreachable(msg) => write!(f, "API unreachable: {msg}"),
            Self::HttpStatus(code, body) => {
                if body.is_empty() {
                    write!(f, "HTTP {code}")
                } else {
                    write!(f, "HTTP {code}: {body}")
                }
            }
            Self::OperationFailed(msg) => write!(f, "{msg}"),
            Self::Decode(msg) => write!(f, "Invalid API response: {msg}"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DaeClient {
    base_url: Option<Url>,
    http: Option<reqwest::Client>,
    init_error: Option<String>,
}

impl DaeClient {
    /// Creates an HTTP client for the `daeuniverse/native` v1 API.
    ///
    /// Proxy env vars and HTTP redirects are disabled, and invalid URLs/tokens fail loudly
    /// via `ApiError::InvalidConfig` rather than silently sending unauthenticated requests.
    #[must_use]
    pub fn new(base_url: &str, token: Option<&str>) -> Self {
        let parsed_url = match validate_http_url(base_url) {
            Ok(u) => u,
            Err(err) => {
                return Self {
                    base_url: None,
                    http: None,
                    init_error: Some(err),
                };
            }
        };

        let mut headers = HeaderMap::new();
        if let Some(tok) = token {
            let trimmed = tok.trim();
            if !trimmed.is_empty() {
                match HeaderValue::from_str(&format!("Bearer {trimmed}")) {
                    Ok(mut val) => {
                        val.set_sensitive(true);
                        headers.insert(AUTHORIZATION, val);
                    }
                    Err(err) => {
                        tracing::warn!(%err, "API token contains invalid HTTP header characters");
                        return Self {
                            base_url: Some(parsed_url),
                            http: None,
                            init_error: Some("API token contains invalid characters".to_string()),
                        };
                    }
                }
            }
        }

        let http = match reqwest::Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .default_headers(headers)
            .connect_timeout(Duration::from_secs(3))
            .timeout(Duration::from_secs(5))
            .build()
        {
            Ok(client) => client,
            Err(err) => {
                tracing::warn!(%err, "failed to build HTTP client");
                return Self {
                    base_url: Some(parsed_url),
                    http: None,
                    init_error: Some(format!("HTTP client init failed: {err}")),
                };
            }
        };

        Self {
            base_url: Some(parsed_url),
            http: Some(http),
            init_error: None,
        }
    }

    fn client(&self) -> Result<&reqwest::Client, ApiError> {
        if let Some(err) = &self.init_error {
            return Err(ApiError::InvalidConfig(err.clone()));
        }
        self.http
            .as_ref()
            .ok_or_else(|| ApiError::InvalidConfig("HTTP client unavailable".to_string()))
    }

    fn endpoint(&self, segments: &[&str], query: &[(&str, &str)]) -> Result<Url, ApiError> {
        if let Some(err) = &self.init_error {
            return Err(ApiError::InvalidConfig(err.clone()));
        }
        let mut url = self
            .base_url
            .clone()
            .ok_or_else(|| ApiError::InvalidConfig("API URL unavailable".to_string()))?;
        {
            let mut path = url
                .path_segments_mut()
                .map_err(|()| ApiError::InvalidConfig("API URL cannot be a base".to_string()))?;
            path.pop_if_empty();
            for seg in segments {
                path.push(seg);
            }
        }
        if !query.is_empty() {
            let mut pairs = url.query_pairs_mut();
            for (k, v) in query {
                pairs.append_pair(k, v);
            }
        }
        Ok(url)
    }

    async fn send_json<T: DeserializeOwned>(&self, req: RequestBuilder) -> Result<T, ApiError> {
        let resp = req
            .send()
            .await
            .map_err(|e| ApiError::Unreachable(e.to_string()))?;

        let status = resp.status();
        if status.as_u16() == 401 {
            return Err(ApiError::Unauthorized);
        }
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(ApiError::HttpStatus(
                status.as_u16(),
                format_error_body(&body),
            ));
        }

        resp.json::<T>()
            .await
            .map_err(|e| ApiError::Decode(e.to_string()))
    }

    async fn get_json<T: DeserializeOwned>(
        &self,
        segments: &[&str],
        query: &[(&str, &str)],
    ) -> Result<T, ApiError> {
        let url = self.endpoint(segments, query)?;
        let req = self.client()?.get(url);
        self.send_json(req).await
    }
}

impl DaeClient {
    pub async fn test_connection(&self) -> Result<VersionResponse, ApiError> {
        self.get_json(&["api", "v1", "version"], &[]).await
    }

    pub async fn get_capabilities(&self) -> Result<CapabilitiesResponse, ApiError> {
        self.get_json(&["api", "v1", "capabilities"], &[]).await
    }

    pub async fn get_runtime(&self) -> Result<RuntimeResponse, ApiError> {
        self.get_json(&["api", "v1", "runtime"], &[]).await
    }

    pub async fn get_traffic_history(
        &self,
        window_seconds: u32,
        max_points: u32,
    ) -> Result<TrafficHistoryResponse, ApiError> {
        let win = window_seconds.to_string();
        let pts = max_points.to_string();
        self.get_json(
            &["api", "v1", "runtime", "traffic", "history"],
            &[("window_seconds", &win), ("max_points", &pts)],
        )
        .await
    }

    pub async fn get_memory(&self) -> Result<RuntimeMemoryResponse, ApiError> {
        self.get_json(&["api", "v1", "runtime", "memory"], &[]).await
    }

    pub async fn get_outbounds(&self) -> Result<RuntimeOutboundsResponse, ApiError> {
        self.get_json(&["api", "v1", "runtime", "outbounds"], &[])
            .await
    }

    pub async fn get_groups(&self) -> Result<Vec<GroupSummary>, ApiError> {
        self.get_json(&["api", "v1", "groups"], &[]).await
    }

    pub async fn get_group_detail(&self, group_id: &str) -> Result<GroupDetail, ApiError> {
        self.get_json(&["api", "v1", "groups", group_id], &[]).await
    }

    pub async fn get_nodes(&self) -> Result<Vec<NodeItem>, ApiError> {
        let mut restarted = false;
        'walk: loop {
            let mut out = Vec::new();
            let mut cursor: Option<String> = None;
            for _ in 0..MAX_PAGES {
                let page_res: Result<NodesResponse, ApiError> = if let Some(ref c) = cursor {
                    self.get_json(&["api", "v1", "nodes"], &[("limit", "1000"), ("cursor", c)])
                        .await
                } else {
                    self.get_json(&["api", "v1", "nodes"], &[("limit", "1000")])
                        .await
                };
                match page_res {
                    Ok(page) => {
                        out.extend(page.nodes);
                        match page.next_cursor.filter(|c| !c.is_empty()) {
                            Some(next) => cursor = Some(next),
                            None => return Ok(out),
                        }
                    }
                    Err(ApiError::HttpStatus(410, _)) if !restarted => {
                        restarted = true;
                        continue 'walk;
                    }
                    Err(err) => return Err(err),
                }
            }
            return Ok(out);
        }
    }

    pub async fn get_providers(&self) -> Result<Vec<ProviderItem>, ApiError> {
        let mut restarted = false;
        'walk: loop {
            let mut out = Vec::new();
            let mut cursor: Option<String> = None;
            for _ in 0..MAX_PAGES {
                let page_res: Result<ProvidersResponse, ApiError> = if let Some(ref c) = cursor {
                    self.get_json(
                        &["api", "v1", "providers"],
                        &[("limit", "1000"), ("cursor", c)],
                    )
                    .await
                } else {
                    self.get_json(&["api", "v1", "providers"], &[("limit", "1000")])
                        .await
                };
                match page_res {
                    Ok(page) => {
                        out.extend(page.providers);
                        match page.next_cursor.filter(|c| !c.is_empty()) {
                            Some(next) => cursor = Some(next),
                            None => return Ok(out),
                        }
                    }
                    Err(ApiError::HttpStatus(410, _)) if !restarted => {
                        restarted = true;
                        continue 'walk;
                    }
                    Err(err) => return Err(err),
                }
            }
            return Ok(out);
        }
    }

    pub async fn set_group_selection(
        &self,
        group_id: &str,
        member_id: &str,
        network: &str,
    ) -> Result<(), ApiError> {
        let url = self.endpoint(&["api", "v1", "groups", group_id, "selection"], &[])?;
        let payload = GroupSelectionRequest { member_id, network };
        let resp = self
            .client()?
            .put(url)
            .header(CONTENT_TYPE, "application/json")
            .json(&payload)
            .send()
            .await
            .map_err(|e| ApiError::Unreachable(e.to_string()))?;
        check_empty_ok(resp).await
    }

    pub async fn clear_group_selection(
        &self,
        group_id: &str,
        network: &str,
    ) -> Result<(), ApiError> {
        let url = self.endpoint(
            &["api", "v1", "groups", group_id, "selection"],
            &[("network", network)],
        )?;
        let resp = self
            .client()?
            .delete(url)
            .send()
            .await
            .map_err(|e| ApiError::Unreachable(e.to_string()))?;
        check_empty_ok(resp).await
    }

    pub async fn get_operation(&self, operation_id: &str) -> Result<Operation, ApiError> {
        self.get_json(&["api", "v1", "operations", operation_id], &[])
            .await
    }

    pub async fn wait_operation(
        &self,
        operation_id: &str,
        max_wait: Duration,
        poll_interval: Duration,
    ) -> Result<(), ApiError> {
        let start = tokio::time::Instant::now();
        let mut transient_failures = 0_u8;
        loop {
            match self.get_operation(operation_id).await {
                Ok(op) => {
                    transient_failures = 0;
                    match op.status.as_str() {
                        "succeeded" => return Ok(()),
                        "failed" => {
                            let msg = op.error.map_or_else(
                                || format!("Operation {} failed", op.kind),
                                |e| {
                                    if e.code.is_empty() {
                                        e.message
                                    } else {
                                        format!("{} ({})", e.message, e.code)
                                    }
                                },
                            );
                            return Err(ApiError::OperationFailed(msg));
                        }
                        "queued" | "running" => {}
                        other => {
                            return Err(ApiError::OperationFailed(format!(
                                "Unexpected operation status: {other}"
                            )));
                        }
                    }
                }
                Err(ApiError::Unreachable(msg)) => {
                    transient_failures = transient_failures.saturating_add(1);
                    if transient_failures >= MAX_TRANSIENT_POLL_RETRIES {
                        return Err(ApiError::Unreachable(msg));
                    }
                }
                Err(ApiError::HttpStatus(code, body)) if code >= 500 => {
                    transient_failures = transient_failures.saturating_add(1);
                    if transient_failures >= MAX_TRANSIENT_POLL_RETRIES {
                        return Err(ApiError::HttpStatus(code, body));
                    }
                }
                Err(err) => return Err(err),
            }

            if start.elapsed() >= max_wait {
                return Err(ApiError::OperationFailed("Operation timed out".to_string()));
            }
            tokio::time::sleep(poll_interval).await;
        }
    }

    async fn handle_operation_response(&self, resp: reqwest::Response) -> Result<(), ApiError> {
        let status = resp.status();
        if status.as_u16() == 401 {
            return Err(ApiError::Unauthorized);
        }
        let retry_after = parse_retry_after(resp.headers().get(RETRY_AFTER));
        let location_op_id = resp
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|loc| loc.trim_end_matches('/').rsplit('/').next())
            .filter(|seg| !seg.is_empty())
            .map(str::to_string);
        let body = resp.text().await.unwrap_or_default();

        if status.as_u16() == 409 {
            if let Ok(env) = serde_json::from_str::<ApiErrorEnvelope>(&body)
                && let Some(op_id) = env
                    .error
                    .details
                    .and_then(|d| d.operation_id)
                    .filter(|s| !s.is_empty())
            {
                return self
                    .wait_operation(&op_id, Duration::from_secs(60), retry_after)
                    .await;
            }
            return Err(ApiError::HttpStatus(409, format_error_body(&body)));
        }

        if !status.is_success() {
            return Err(ApiError::HttpStatus(
                status.as_u16(),
                format_error_body(&body),
            ));
        }

        if status.as_u16() == 202 {
            let op_id = serde_json::from_str::<OperationAccepted>(&body)
                .ok()
                .map(|a| a.operation_id)
                .filter(|s| !s.is_empty())
                .or(location_op_id)
                .ok_or_else(|| {
                    ApiError::Decode("202 response missing operation_id".to_string())
                })?;
            return self
                .wait_operation(&op_id, Duration::from_secs(60), retry_after)
                .await;
        }

        if let Ok(accepted) = serde_json::from_str::<OperationAccepted>(&body)
            && !accepted.operation_id.is_empty()
        {
            return self
                .wait_operation(&accepted.operation_id, Duration::from_secs(60), retry_after)
                .await;
        }
        Ok(())
    }

    pub async fn refresh_provider(&self, provider_id: &str) -> Result<(), ApiError> {
        let url = self.endpoint(&["api", "v1", "providers", provider_id, "refresh"], &[])?;
        let resp = self
            .client()?
            .post(url)
            .header(CONTENT_TYPE, "application/json")
            .body("{}")
            .send()
            .await
            .map_err(|e| ApiError::Unreachable(e.to_string()))?;
        self.handle_operation_response(resp).await
    }

    pub async fn reload(&self) -> Result<(), ApiError> {
        let url = self.endpoint(&["api", "v1", "operations", "reload"], &[])?;
        let resp = self
            .client()?
            .post(url)
            .header(CONTENT_TYPE, "application/json")
            .body("{}")
            .send()
            .await
            .map_err(|e| ApiError::Unreachable(e.to_string()))?;
        self.handle_operation_response(resp).await
    }
}

fn parse_retry_after(header: Option<&HeaderValue>) -> Duration {
    let secs = header
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(1)
        .clamp(1, 5);
    Duration::from_secs(secs)
}

async fn check_empty_ok(resp: reqwest::Response) -> Result<(), ApiError> {
    let status = resp.status();
    if status.as_u16() == 401 {
        return Err(ApiError::Unauthorized);
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(ApiError::HttpStatus(
            status.as_u16(),
            format_error_body(&body),
        ));
    }
    Ok(())
}

fn format_error_body(body: &str) -> String {
    if let Ok(env) = serde_json::from_str::<ApiErrorEnvelope>(body) {
        let msg = env.error.message.trim();
        let code = env.error.code.trim();
        if !msg.is_empty() {
            let formatted = if code.is_empty() {
                msg.to_string()
            } else {
                format!("{msg} ({code})")
            };
            return truncate_err_body(&formatted);
        }
    }
    truncate_err_body(body)
}

fn truncate_err_body(body: &str) -> String {
    let trimmed = body.trim();
    if trimmed.chars().count() <= 140 {
        trimmed.to_string()
    } else {
        let mut s: String = trimmed.chars().take(139).collect();
        s.push('…');
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_json_error_envelope_and_plain_text() {
        let json = r#"{"error":{"code":"state_conflict","message":"a reload is already running"}}"#;
        assert_eq!(
            format_error_body(json),
            "a reload is already running (state_conflict)"
        );
        let no_code = r#"{"error":{"code":"","message":"something failed"}}"#;
        assert_eq!(format_error_body(no_code), "something failed");
        assert_eq!(format_error_body("  bad gateway  "), "bad gateway");
    }

    #[test]
    fn invalid_url_and_token_fail_loudly_and_encode_segments() {
        let bad_url = DaeClient::new("file:///etc/passwd", None);
        assert!(matches!(bad_url.endpoint(&["api"], &[]), Err(ApiError::InvalidConfig(_))));

        let bad_tok = DaeClient::new("http://127.0.0.1:9527", Some("bad\ntoken"));
        assert!(matches!(bad_tok.client(), Err(ApiError::InvalidConfig(_))));

        let good = DaeClient::new("http://127.0.0.1:9527", None);
        let encoded = good
            .endpoint(&["api", "v1", "groups", "g/1?x=2"], &[("network", "both")])
            .expect("url");
        assert_eq!(
            encoded.as_str(),
            "http://127.0.0.1:9527/api/v1/groups/g%2F1%3Fx=2?network=both"
        );
    }

    #[tokio::test]
    #[ignore = "requires a running local dae native API at 127.0.0.1:9527"]
    async fn live_smoke_read_only() {
        let client = DaeClient::new("http://127.0.0.1:9527", None);
        let ver = client.test_connection().await.expect("version");
        assert_ne!(ver.engine.version, "");
        let caps = client.get_capabilities().await.expect("capabilities");
        assert!(caps.resources.runtime_memory.available || caps.resources.groups.available);
        let rt = client.get_runtime().await.expect("runtime");
        assert_ne!(rt.lifecycle.state, "");
        let hist = client.get_traffic_history(300, 30).await.expect("history");
        assert!(!hist.samples.is_empty());
        let mem = client.get_memory().await.expect("memory");
        assert!(mem.process.rss_bytes > 0);
        let outbounds = client.get_outbounds().await.expect("outbounds");
        assert!(!outbounds.outbounds.is_empty());
        let groups = client.get_groups().await.expect("groups");
        if let Some(g) = groups.first() {
            let detail = client.get_group_detail(&g.id).await.expect("group detail");
            assert_eq!(detail.id, g.id);
        }
        assert!(!client.get_nodes().await.expect("nodes").is_empty());
        assert!(!client.get_providers().await.expect("providers").is_empty());
    }
}

#[cfg(test)]
mod mock_http_tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::Mutex;

    use super::*;

    async fn spawn_mock_server<F>(handler: F) -> (String, Arc<Mutex<Vec<String>>>)
    where
        F: Fn(String, String) -> (u16, Vec<(String, String)>, String) + Send + Sync + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let reqs_clone = Arc::clone(&requests);
        let handler = Arc::new(handler);

        tokio::spawn(async move {
            while let Ok((mut socket, _)) = listener.accept().await {
                let reqs = Arc::clone(&reqs_clone);
                let handler = Arc::clone(&handler);
                tokio::spawn(async move {
                    let mut buf = vec![0_u8; 4096];
                    let Ok(n) = socket.read(&mut buf).await else {
                        return;
                    };
                    if n == 0 {
                        return;
                    }
                    let raw = String::from_utf8_lossy(&buf[..n]).to_string();
                    let first_line = raw.lines().next().unwrap_or_default().to_string();
                    reqs.lock().await.push(raw.clone());
                    let (status, extra_headers, body) = handler(first_line, raw);
                    let mut hdrs = String::new();
                    for (k, v) in extra_headers {
                        use std::fmt::Write as _;
                        let _ = write!(hdrs, "{k}: {v}\r\n");
                    }
                    let resp = format!(
                        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\n{hdrs}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                });
            }
        });

        (format!("http://{addr}"), requests)
    }

    #[tokio::test]
    async fn refresh_provider_polls_until_succeeded_and_sends_bearer() {
        let polls = Arc::new(AtomicUsize::new(0));
        let polls_clone = Arc::clone(&polls);
        let (url, reqs) = spawn_mock_server(move |line, _| {
            if line.starts_with("POST /api/v1/providers/p1/refresh ") {
                (
                    202,
                    vec![("Retry-After".into(), "1".into())],
                    r#"{"operation_id":"op-1","kind":"provider_refresh","status":"queued","href":"/api/v1/operations/op-1"}"#.to_string(),
                )
            } else if line.starts_with("GET /api/v1/operations/op-1 ") {
                let n = polls_clone.fetch_add(1, Ordering::SeqCst);
                let status = if n == 0 { "running" } else { "succeeded" };
                (
                    200,
                    vec![],
                    format!(r#"{{"operation_id":"op-1","kind":"provider_refresh","status":"{status}","error":null}}"#),
                )
            } else {
                (404, vec![], "{}".to_string())
            }
        })
        .await;

        let client = DaeClient::new(&url, Some("secret-tok"));
        client.refresh_provider("p1").await.expect("refresh ok");
        assert!(polls.load(Ordering::SeqCst) >= 2);
        let recorded = reqs.lock().await;
        assert!(
            recorded
                .iter()
                .all(|r| r.to_ascii_lowercase().contains("authorization: bearer secret-tok"))
        );
    }

    #[tokio::test]
    async fn reload_handles_failed_409_and_empty_202() {
        let (fail_url, _) = spawn_mock_server(|line, _| {
            if line.starts_with("POST /api/v1/operations/reload ") {
                (
                    202,
                    vec![],
                    r#"{"operation_id":"op-fail","kind":"reload","status":"queued"}"#.to_string(),
                )
            } else {
                (
                    200,
                    vec![],
                    r#"{"operation_id":"op-fail","kind":"reload","status":"failed","error":{"code":"bad_cfg","message":"syntax error"}}"#.to_string(),
                )
            }
        })
        .await;
        let err = DaeClient::new(&fail_url, None)
            .reload()
            .await
            .expect_err("should fail");
        assert_eq!(err.to_string(), "syntax error (bad_cfg)");

        let (conflict_url, _) = spawn_mock_server(|_, _| {
            (
                409,
                vec![],
                r#"{"error":{"code":"state_conflict","message":"a reload is already running"}}"#.to_string(),
            )
        })
        .await;
        let err409 = DaeClient::new(&conflict_url, None)
            .reload()
            .await
            .expect_err("should conflict");
        assert!(matches!(err409, ApiError::HttpStatus(409, _)));

        let (empty202_url, _) = spawn_mock_server(|_, _| (202, vec![], "{}".to_string())).await;
        let err202 = DaeClient::new(&empty202_url, None)
            .reload()
            .await
            .expect_err("missing op id");
        assert!(matches!(err202, ApiError::Decode(_)));
    }

    #[tokio::test]
    async fn separates_401_and_403_and_paginates_nodes_with_410_restart() {
        let (auth_url, _) = spawn_mock_server(|line, _| {
            if line.starts_with("GET /api/v1/runtime ") {
                (401, vec![], "{}".to_string())
            } else {
                (
                    403,
                    vec![],
                    r#"{"error":{"code":"permission_denied","message":"writes disabled"}}"#.to_string(),
                )
            }
        })
        .await;
        let c = DaeClient::new(&auth_url, Some("tok"));
        assert!(matches!(c.get_runtime().await, Err(ApiError::Unauthorized)));
        match c.get_groups().await {
            Err(ApiError::HttpStatus(403, msg)) => assert!(msg.contains("permission_denied")),
            other => panic!("expected 403, got {other:?}"),
        }

        let step = Arc::new(AtomicUsize::new(0));
        let step_c = Arc::clone(&step);
        let (page_url, _) = spawn_mock_server(move |line, _| {
            let s = step_c.fetch_add(1, Ordering::SeqCst);
            if s == 0 {
                (
                    200,
                    vec![],
                    r#"{"nodes":[{"id":"n1","name":"A"}],"next_cursor":"p2"}"#.to_string(),
                )
            } else if s == 1 {
                assert!(line.contains("cursor=p2"));
                (410, vec![], r#"{"error":{"code":"snapshot_expired","message":"expired"}}"#.to_string())
            } else if s == 2 {
                (
                    200,
                    vec![],
                    r#"{"nodes":[{"id":"n1","name":"A"}],"next_cursor":"p2"}"#.to_string(),
                )
            } else {
                (
                    200,
                    vec![],
                    r#"{"nodes":[{"id":"n2","name":"B"}],"next_cursor":null}"#.to_string(),
                )
            }
        })
        .await;
        let nodes = DaeClient::new(&page_url, None).get_nodes().await.expect("nodes");
        assert_eq!(nodes.len(), 2);
        assert_eq!(nodes[1].id, "n2");
    }

    #[tokio::test]
    async fn group_selection_encodes_body_and_query() {
        let (url, reqs) = spawn_mock_server(|_, _| (200, vec![], "{}".to_string())).await;
        let client = DaeClient::new(&url, Some("tok123"));
        client
            .set_group_selection("g1", "n_1", "both")
            .await
            .expect("put selection");
        client
            .clear_group_selection("g1", "both")
            .await
            .expect("delete selection");

        let recorded = reqs.lock().await;
        assert!(recorded[0].contains(r#""member_id":"n_1""#));
        assert!(recorded[0].contains(r#""network":"both""#));
        assert!(recorded[1].starts_with("DELETE /api/v1/groups/g1/selection?network=both "));
    }
}
