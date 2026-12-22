// SPDX-License-Identifier: GPL-3.0-only

use serde::{Deserialize, Deserializer, Serialize};

/// Deserializes a `u64` encoded either as a JSON integer or a decimal string.
fn string_or_u64<'de, D>(deserializer: D) -> Result<u64, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Null,
        Num(u64),
        Str(String),
    }

    match Option::<Value>::deserialize(deserializer)? {
        None | Some(Value::Null) => Ok(0),
        Some(Value::Num(v)) => Ok(v),
        Some(Value::Str(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(0)
            } else {
                trimmed.parse::<u64>().map_err(serde::de::Error::custom)
            }
        }
    }
}

fn opt_string_or_u64<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value {
        Num(u64),
        Str(String),
    }

    let opt = Option::<Value>::deserialize(deserializer)?;
    match opt {
        None => Ok(None),
        Some(Value::Num(v)) => Ok(Some(v)),
        Some(Value::Str(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Ok(None)
            } else {
                trimmed
                    .parse::<u64>()
                    .map(Some)
                    .map_err(serde::de::Error::custom)
            }
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct VersionResponse {
    pub api: ApiInfo,
    pub engine: EngineInfo,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ApiInfo {
    pub name: String,
    pub major: u32,
    pub status: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EngineInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CapabilitiesResponse {
    pub resources: CapabilityResources,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CapabilityResources {
    pub providers: ProviderCapability,
    pub groups: GroupCapability,
    pub reload: SimpleCapability,
    pub logs: SimpleCapability,
    pub runtime_memory: SimpleCapability,
    pub runtime_outbounds: SimpleCapability,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SimpleCapability {
    pub available: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ProviderCapability {
    pub available: bool,
    pub can_refresh: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupCapability {
    pub available: bool,
    pub selection: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RuntimeResponse {
    pub observed_at: String,
    pub lifecycle: LifecycleInfo,
    pub datapath: DatapathInfo,
    pub traffic: TrafficInfo,
    pub process: ProcessInfo,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LifecycleInfo {
    pub state: String,
    #[serde(deserialize_with = "string_or_u64")]
    pub uptime_seconds: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DatapathInfo {
    pub kind: String,
    pub state: String,
    pub ebpf: Option<EbpfInfo>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EbpfInfo {
    pub health: String,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TrafficInfo {
    pub connections: ConnectionCounts,
    pub bytes: TrafficBytes,
    pub rates: TrafficRates,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ConnectionCounts {
    #[serde(deserialize_with = "string_or_u64")]
    pub tcp: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub udp: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub total: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TrafficBytes {
    #[serde(deserialize_with = "string_or_u64")]
    pub upload: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub download: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TrafficRates {
    #[serde(deserialize_with = "string_or_u64")]
    pub upload_bytes_per_second: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub download_bytes_per_second: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ProcessInfo {
    pub cpu_percent: Option<f64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TrafficHistoryResponse {
    pub samples: Vec<TrafficSample>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TrafficSample {
    pub sampled_at: String,
    #[serde(deserialize_with = "string_or_u64")]
    pub upload_bytes_per_second: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub download_bytes_per_second: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RuntimeMemoryResponse {
    pub process: MemoryProcess,
    pub cgroup: Option<MemoryCgroup>,
    pub kernel: MemoryKernel,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MemoryProcess {
    #[serde(deserialize_with = "string_or_u64")]
    pub rss_bytes: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MemoryCgroup {
    #[serde(deserialize_with = "opt_string_or_u64")]
    pub current_bytes: Option<u64>,
    #[serde(deserialize_with = "opt_string_or_u64")]
    pub limit_bytes: Option<u64>,
    pub events: CgroupEvents,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CgroupEvents {
    #[serde(deserialize_with = "string_or_u64")]
    pub high: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub oom: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub oom_kill: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct MemoryKernel {
    #[serde(deserialize_with = "opt_string_or_u64")]
    pub ebpf_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RuntimeOutboundsResponse {
    pub outbounds: Vec<OutboundStats>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct OutboundStats {
    pub name: String,
    pub kind: String,
    #[serde(deserialize_with = "string_or_u64")]
    pub active_connections: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub total_connections: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub upload_bytes: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub download_bytes: u64,
    #[serde(deserialize_with = "string_or_u64")]
    pub errors: u64,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupSummary {
    pub id: String,
    pub name: String,
    pub policy: GroupPolicy,
    pub member_count: u64,
    pub selection: GroupSelectionIds,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupPolicy {
    pub kind: String,
    pub native: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupSelectionIds {
    pub tcp_member_id: Option<String>,
    pub udp_member_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupDetail {
    pub id: String,
    pub name: String,
    pub policy: GroupPolicy,
    pub members: Vec<GroupMember>,
    pub runtime: GroupRuntime,
    pub capabilities: GroupDetailCapabilities,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupMember {
    pub id: String,
    pub name: String,
    pub kind: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupRuntime {
    pub selection: GroupRuntimeSelection,
    pub health: Vec<NodeHealth>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupRuntimeSelection {
    pub tcp: Option<SelectionSource>,
    pub udp: Option<SelectionSource>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SelectionSource {
    pub member_id: Option<String>,
    pub resolved_leaf_node_id: Option<String>,
    pub source: String,
}

impl GroupDetail {
    #[must_use]
    pub fn is_overridden(&self) -> bool {
        let tcp_ov = self
            .runtime
            .selection
            .tcp
            .as_ref()
            .is_some_and(|s| s.source == "override");
        let udp_ov = self
            .runtime
            .selection
            .udp
            .as_ref()
            .is_some_and(|s| s.source == "override");
        tcp_ov || udp_ov
    }

    #[must_use]
    pub fn can_change_selection(&self) -> bool {
        self.capabilities.can_select || self.capabilities.can_override
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct GroupDetailCapabilities {
    pub can_select: bool,
    pub can_override: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct GroupSelectionRequest<'a> {
    pub member_id: &'a str,
    pub network: &'a str,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NodesResponse {
    pub nodes: Vec<NodeItem>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NodeItem {
    pub id: String,
    pub name: String,
    pub protocol: String,
    pub provider_id: Option<String>,
    pub group_ids: Vec<String>,
    pub health: Vec<NodeHealth>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NodeHealth {
    pub transport: String,
    pub purpose: String,
    pub ip_version: String,
    pub state: String,
    pub latency_ms: Option<f64>,
    pub moving_avg_ms: Option<f64>,
    pub avg10_ms: Option<f64>,
    pub error: Option<String>,
    pub member_id: Option<String>,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum NodeHealthStatus {
    Available,
    Unavailable,
    Unknown,
}

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub struct NodeAvailabilityCounts {
    pub available: usize,
    pub unavailable: usize,
    pub unknown: usize,
}

/// Classifies a node across all probe entries so IPv4-only environments do not mark
/// working nodes unavailable due to failing IPv6 probes.
#[must_use]
pub fn classify_node_health(health: &[NodeHealth]) -> NodeHealthStatus {
    if health.is_empty() {
        return NodeHealthStatus::Unknown;
    }
    if health.iter().any(|h| h.state == "healthy") {
        return NodeHealthStatus::Available;
    }
    if health
        .iter()
        .any(|h| matches!(h.state.as_str(), "unavailable" | "unhealthy"))
    {
        return NodeHealthStatus::Unavailable;
    }
    NodeHealthStatus::Unknown
}

/// Picks the best representative latency from healthy probes (`tcp/data` > `udp/data` > any).
#[must_use]
pub fn best_node_latency_ms(health: &[NodeHealth]) -> Option<f64> {
    let pick = |predicate: &dyn Fn(&NodeHealth) -> bool| -> Option<f64> {
        health
            .iter()
            .filter(|h| h.state == "healthy" && predicate(h))
            .filter_map(|h| h.latency_ms.or(h.moving_avg_ms))
            .filter(|v| v.is_finite() && *v >= 0.0)
            .min_by(f64::total_cmp)
    };

    pick(&|h| h.transport == "tcp" && h.purpose == "data")
        .or_else(|| pick(&|h| h.transport == "udp" && h.purpose == "data"))
        .or_else(|| pick(&|_| true))
}

#[must_use]
pub fn summarize_availability(nodes: &[NodeItem]) -> NodeAvailabilityCounts {
    let mut counts = NodeAvailabilityCounts::default();
    for node in nodes {
        match classify_node_health(&node.health) {
            NodeHealthStatus::Available => counts.available += 1,
            NodeHealthStatus::Unavailable => counts.unavailable += 1,
            NodeHealthStatus::Unknown => counts.unknown += 1,
        }
    }
    counts
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ProvidersResponse {
    pub providers: Vec<ProviderItem>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ProviderItem {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub node_count: u64,
    pub updated_at: Option<String>,
    pub expires_at: Option<String>,
    pub traffic: Option<ProviderTraffic>,
    pub status: String,
    pub last_error: Option<SafeError>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ProviderTraffic {
    #[serde(deserialize_with = "opt_string_or_u64")]
    pub used_bytes: Option<u64>,
    #[serde(deserialize_with = "opt_string_or_u64")]
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ErrorDetails {
    pub operation_id: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SafeError {
    pub code: String,
    pub message: String,
    pub details: Option<ErrorDetails>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct ApiErrorEnvelope {
    pub error: SafeError,
}

#[allow(clippy::struct_field_names)]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct OperationAccepted {
    pub operation_id: String,
    pub kind: String,
    pub status: String,
    pub href: String,
}

#[allow(clippy::struct_field_names)]
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Operation {
    pub operation_id: String,
    pub kind: String,
    pub status: String,
    pub error: Option<SafeError>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct LogRecord {
    pub ts: String,
    pub level: String,
    pub message: String,
    pub fields: serde_json::Value,
}

#[derive(Debug, Clone)]
pub struct NoticeItem {
    pub ts: String,
    pub level: String,
    pub message: String,
    pub local: bool,
}

impl NoticeItem {
    #[must_use]
    pub fn from_log(record: LogRecord) -> Self {
        let mut msg = record.message;
        if let Some(obj) = record.fields.as_object() {
            let extra: Vec<String> = obj
                .iter()
                .take(3)
                .map(|(k, v)| {
                    let vs = v.as_str().map_or_else(|| v.to_string(), str::to_string);
                    format!("{k}={vs}")
                })
                .collect();
            if !extra.is_empty() {
                msg = format!("{msg} ({})", extra.join(", "));
            }
        }
        Self {
            ts: record.ts,
            level: if record.level.is_empty() {
                "warn".to_string()
            } else {
                record.level
            },
            message: crate::format::sanitize_error_message(&msg),
            local: false,
        }
    }

    #[must_use]
    pub fn local_error(message: impl Into<String>) -> Self {
        Self {
            ts: "local".to_string(),
            level: "error".to_string(),
            message: crate::format::sanitize_error_message(&message.into()),
            local: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dae_runtime_with_string_u64() {
        let raw = r#"{
            "observed_at": "2026-12-22T17:57:32Z",
            "lifecycle": {"state": "running", "uptime_seconds": "2151"},
            "datapath": {"kind": "ebpf", "state": "active", "ebpf": {"health": "healthy", "last_error": null}},
            "traffic": {
                "connections": {"tcp": 18, "udp": 2, "total": 20},
                "bytes": {"upload": "7715525", "download": "1319496798"},
                "rates": {"upload_bytes_per_second": "6", "download_bytes_per_second": 790703}
            },
            "process": {"cpu_percent": 4.99}
        }"#;
        let rt: RuntimeResponse = serde_json::from_str(raw).unwrap();
        assert_eq!(rt.lifecycle.uptime_seconds, 2151);
        assert_eq!(rt.traffic.bytes.upload, 7_715_525);
        assert_eq!(rt.traffic.bytes.download, 1_319_496_798);
        assert_eq!(rt.traffic.rates.upload_bytes_per_second, 6);
        assert_eq!(rt.traffic.rates.download_bytes_per_second, 790_703);
        assert_eq!(rt.traffic.connections.total, 20);
    }

    #[test]
    fn parses_memory_and_outbounds() {
        let mem_raw = r#"{
            "process": {"rss_bytes": "103530496"},
            "cgroup": {"current_bytes": "183128064", "limit_bytes": null, "events": {"high": "0", "oom": "0", "oom_kill": "1"}},
            "kernel": {"ebpf_bytes": "10196592"}
        }"#;
        let mem: RuntimeMemoryResponse = serde_json::from_str(mem_raw).unwrap();
        assert_eq!(mem.process.rss_bytes, 103_530_496);
        let cg = mem.cgroup.expect("cgroup");
        assert_eq!(cg.current_bytes, Some(183_128_064));
        assert_eq!(cg.limit_bytes, None);
        assert_eq!(cg.events.oom_kill, 1);
        assert_eq!(mem.kernel.ebpf_bytes, Some(10_196_592));

        let out_raw = r#"{
            "outbounds": [
                {"name": "proxy_group", "kind": "group", "active_connections": 12, "total_connections": "280", "upload_bytes": "3195021", "download_bytes": "1316444432", "errors": "16"}
            ]
        }"#;
        let out: RuntimeOutboundsResponse = serde_json::from_str(out_raw).unwrap();
        assert_eq!(out.outbounds[0].errors, 16);
        assert_eq!(out.outbounds[0].total_connections, 280);
    }

    #[test]
    fn classifies_mixed_ipv4_ipv6_node_health() {
        let nodes = vec![
            NodeItem {
                id: "n1".into(),
                health: vec![
                    NodeHealth {
                        transport: "udp".into(),
                        purpose: "dns".into(),
                        ip_version: "ipv4".into(),
                        state: "healthy".into(),
                        latency_ms: Some(332.0),
                        ..Default::default()
                    },
                    NodeHealth {
                        transport: "tcp".into(),
                        purpose: "data".into(),
                        ip_version: "ipv6".into(),
                        state: "unavailable".into(),
                        error: Some("probe_failed".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            NodeItem {
                id: "n2".into(),
                health: vec![NodeHealth {
                    state: "unavailable".into(),
                    ..Default::default()
                }],
                ..Default::default()
            },
            NodeItem {
                id: "n3".into(),
                health: vec![],
                ..Default::default()
            },
        ];

        assert_eq!(
            summarize_availability(&nodes),
            NodeAvailabilityCounts {
                available: 1,
                unavailable: 1,
                unknown: 1,
            }
        );
        assert_eq!(best_node_latency_ms(&nodes[0].health), Some(332.0));
    }

    #[test]
    fn parses_operation_and_error_envelope() {
        let accepted_raw = r#"{
            "operation_id": "op-182f47451ce7bb57",
            "kind": "provider_refresh",
            "status": "queued",
            "href": "/api/v1/operations/op-182f47451ce7bb57"
        }"#;
        let accepted: OperationAccepted = serde_json::from_str(accepted_raw).unwrap();
        assert_eq!(accepted.operation_id, "op-182f47451ce7bb57");
        assert_eq!(accepted.status, "queued");

        let succeeded_raw = r#"{
            "operation_id": "op-1",
            "kind": "reload",
            "status": "succeeded",
            "error": null
        }"#;
        let ok_op: Operation = serde_json::from_str(succeeded_raw).unwrap();
        assert_eq!(ok_op.status, "succeeded");
        assert!(ok_op.error.is_none());

        let failed_raw = r#"{
            "operation_id": "op-2",
            "kind": "provider_refresh",
            "status": "failed",
            "error": {"code": "refresh_failed", "message": "upstream timeout"}
        }"#;
        let fail_op: Operation = serde_json::from_str(failed_raw).unwrap();
        assert_eq!(fail_op.status, "failed");
        assert_eq!(
            fail_op.error.as_ref().map(|e| e.message.as_str()),
            Some("upstream timeout")
        );

        let err_raw = r#"{
            "error": {"code": "state_conflict", "message": "a reload is already running"},
            "request_id": "req-123"
        }"#;
        let env: ApiErrorEnvelope = serde_json::from_str(err_raw).unwrap();
        assert_eq!(env.error.code, "state_conflict");
        assert_eq!(env.error.message, "a reload is already running");

        let providers_raw = r#"{
            "providers": [
                {
                    "id": "p_1",
                    "name": "proxen",
                    "kind": "subscription",
                    "node_count": 13,
                    "status": "stale",
                    "last_error": {"code": "fetch_failed", "message": "refresh failed"}
                }
            ]
        }"#;
        let prov: ProvidersResponse = serde_json::from_str(providers_raw).unwrap();
        assert_eq!(prov.providers[0].status, "stale");
        assert_eq!(
            prov.providers[0].last_error.as_ref().map(|e| e.code.as_str()),
            Some("fetch_failed")
        );
    }

    #[test]
    fn handles_null_cpu_cgroup_and_string_connections() {
        let rt_raw = r#"{
            "lifecycle": {"state": "reloading", "uptime_seconds": null},
            "traffic": {
                "connections": {"tcp": "12", "udp": "3", "total": "15"},
                "bytes": {"upload": "0", "download": "0"},
                "rates": {"upload_bytes_per_second": "0", "download_bytes_per_second": "0"}
            },
            "process": {"cpu_percent": null}
        }"#;
        let rt: RuntimeResponse = serde_json::from_str(rt_raw).unwrap();
        assert_eq!(rt.process.cpu_percent, None);
        assert_eq!(rt.lifecycle.uptime_seconds, 0);
        assert_eq!(rt.traffic.connections.total, 15);

        let mem_raw = r#"{"process": {"rss_bytes": "12345"}, "cgroup": null, "kernel": {"ebpf_bytes": null}}"#;
        let mem: RuntimeMemoryResponse = serde_json::from_str(mem_raw).unwrap();
        assert_eq!(mem.process.rss_bytes, 12_345);
        assert!(mem.cgroup.is_none());

        let nodes_raw = r#"{"nodes": [], "next_cursor": "cur-2"}"#;
        let nodes: NodesResponse = serde_json::from_str(nodes_raw).unwrap();
        assert_eq!(nodes.next_cursor.as_deref(), Some("cur-2"));

        let detail = GroupDetail {
            runtime: GroupRuntime {
                selection: GroupRuntimeSelection {
                    tcp: Some(SelectionSource {
                        member_id: Some("n_1".into()),
                        resolved_leaf_node_id: Some("n_leaf".into()),
                        source: "override".into(),
                    }),
                    udp: None,
                },
                health: Vec::new(),
            },
            capabilities: GroupDetailCapabilities {
                can_select: false,
                can_override: true,
            },
            ..Default::default()
        };
        assert!(detail.is_overridden());
        assert!(detail.can_change_selection());
    }
}
