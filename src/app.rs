// SPDX-License-Identifier: GPL-3.0-only

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;
use std::time::Duration;

use cosmic::cosmic_config::{self, CosmicConfigEntry};
use cosmic::iced::platform_specific::shell::wayland::commands::popup::{destroy_popup, get_popup};
use cosmic::iced::{Limits, Subscription, futures, window::Id};
use cosmic::prelude::*;
use futures::SinkExt;

use crate::api::client::{ApiError, DaeClient};
use crate::api::sse::stream_warn_logs;
use crate::api::types::{
    CapabilitiesResponse, GroupDetail, GroupSummary, NodeHealthStatus, NodeItem, NoticeItem,
    OutboundStats, ProviderItem, RuntimeMemoryResponse, RuntimeResponse, VersionResponse,
    best_node_latency_ms, classify_node_health,
};
use crate::config::{Config, PanelDisplayMode, PanelLayout, validate_http_url};
use crate::fl;
use crate::widgets;

const MAX_SPARKLINE_POINTS: usize = 60;
const MAX_NOTICES: usize = 25;
const POPUP_WIDTH: f32 = 360.0;
const POPUP_MIN_HEIGHT: f32 = 180.0;
const POPUP_MAX_HEIGHT: f32 = 1000.0;
const ANIM_STEPS_PER_REV: u16 = 30;
const ANIM_TICK_MS: u64 = 33;

#[derive(Debug, Clone, Copy, Default, Eq, PartialEq)]
pub enum PopupView {
    #[default]
    Dashboard,
    Settings,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum EngineStatus {
    Connecting,
    Running,
    Reloading,
    Suspended,
    Stopped,
    Degraded,
    Offline,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum WidgetKind {
    Traffic,
    Resources,
    Groups,
    Availability,
    Outbounds,
    Providers,
    Notices,
}

#[derive(Clone, Copy, Hash, PartialEq, Eq)]
enum TimerKind {
    Poll,
    Anim,
}

#[derive(Clone, Default)]
pub struct ConnectionDraft {
    pub api_url: String,
    pub api_token: String,
    pub web_ui_url: String,
}

impl ConnectionDraft {
    fn from_config(cfg: &Config) -> Self {
        Self {
            api_url: cfg.api_url.clone(),
            api_token: cfg.api_token.clone(),
            web_ui_url: cfg.web_ui_url.clone(),
        }
    }
}

#[derive(Default)]
pub struct Telemetry {
    pub runtime_in_flight: bool,
    pub details_pending: usize,
    pub connected: Option<bool>,
    pub version: Option<VersionResponse>,
    pub capabilities: Option<CapabilitiesResponse>,
    pub runtime: Option<RuntimeResponse>,
    pub memory: Option<RuntimeMemoryResponse>,
    pub outbounds: Vec<OutboundStats>,
    pub groups: Vec<GroupSummary>,
    pub group_details: HashMap<String, GroupDetail>,
    pub expanded_group_id: Option<String>,
    pub nodes: Vec<NodeItem>,
    pub providers: Vec<ProviderItem>,
    pub dl_history: VecDeque<u64>,
    pub ul_history: VecDeque<u64>,
    pub notices: VecDeque<NoticeItem>,
    pub anim_frame: u16,
    pub reloading: bool,
    pub refreshing_providers: HashSet<String>,
    pub pending_provider_refreshes: VecDeque<String>,
    pub refresh_batch_errors: usize,
    pub banner: Option<(String, bool)>,
}

#[derive(Clone)]
pub enum DetailPatch {
    Memory(Result<RuntimeMemoryResponse, String>),
    Outbounds(Result<Vec<OutboundStats>, String>),
    Groups(Result<Vec<GroupSummary>, String>),
    GroupDetail(String, Result<GroupDetail, String>),
    Nodes(Result<Vec<NodeItem>, String>),
    Providers(Result<Vec<ProviderItem>, String>),
}

pub struct AppModel {
    pub core: cosmic::Core,
    pub popup: Option<Id>,
    pub config: Config,
    pub config_handler: Option<cosmic_config::Config>,
    pub view_mode: PopupView,
    pub connection_draft: ConnectionDraft,
    pub client: DaeClient,
    pub endpoint_epoch: u64,
    pub test_epoch: u64,
    pub poll_tick: u64,
    pub telemetry: Telemetry,
    pub testing_connection: bool,
    pub test_result: Option<(String, bool)>,
}

#[derive(Clone)]
pub enum Message {
    TogglePopup,
    PopupClosed(Id),
    UpdateConfig(Config),
    PollTick,
    AnimTick,
    SseNotice(u64, NoticeItem),

    VersionLoaded(u64, Result<VersionResponse, String>),
    CapabilitiesLoaded(u64, Result<CapabilitiesResponse, String>),
    RuntimeLoaded(u64, Result<RuntimeResponse, ApiError>),
    TrafficHistoryLoaded(u64, Result<Vec<(u64, u64)>, String>),
    DetailLoaded(u64, DetailPatch),

    ToggleGroupExpand(String),
    SelectGroupMember {
        group_id: String,
        member_id: String,
    },
    ClearGroupSelection(String),
    GroupActionDone(u64, String, bool, Result<(), String>),
    RefreshProvider(String),
    RefreshAllProviders,
    ProviderRefreshDone(u64, String, Result<(), String>),
    RefreshAllReloadDone(u64, Result<(), String>),
    ReloadEngine,
    ReloadDone(u64, Result<(), String>),
    OpenWebUi,
    ClearNotices,
    DismissBanner,

    OpenSettings,
    CloseSettings,
    DraftApiUrl(String),
    DraftApiToken(String),
    DraftWebUiUrl(String),
    DraftPollInterval(u64),
    DraftPanelMode(PanelDisplayMode),
    DraftPanelLayout(PanelLayout),
    TogglePanelFlagOnly(bool),
    TogglePanelShowLatency(bool),
    SelectPanelGroup(String),
    ToggleWidget(WidgetKind, bool),
    TestConnection,
    TestConnectionResult(u64, Result<VersionResponse, String>),
    SaveSettings,
}

impl fmt::Debug for Message {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DraftApiToken(_) => f.write_str("DraftApiToken(<redacted>)"),
            Self::TogglePopup => f.write_str("TogglePopup"),
            Self::PopupClosed(id) => f.debug_tuple("PopupClosed").field(id).finish(),
            Self::SaveSettings => f.write_str("SaveSettings"),
            Self::TestConnection => f.write_str("TestConnection"),
            Self::PollTick => f.write_str("PollTick"),
            Self::AnimTick => f.write_str("AnimTick"),
            _ => f.write_str("Message(..)"),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PanelNodeSummary<'a> {
    pub name: &'a str,
    pub latency_ms: Option<f64>,
    pub health: NodeHealthStatus,
}

#[must_use]
pub fn classify_engine_status(
    connected: Option<bool>,
    runtime: Option<&RuntimeResponse>,
) -> EngineStatus {
    match (connected, runtime) {
        (Some(false), _) => EngineStatus::Offline,
        (_, None) => EngineStatus::Connecting,
        (_, Some(rt)) => match rt.lifecycle.state.as_str() {
            "running" => {
                let unhealthy = rt
                    .datapath
                    .ebpf
                    .as_ref()
                    .is_some_and(|e| !e.health.is_empty() && e.health != "healthy");
                if unhealthy { EngineStatus::Degraded } else { EngineStatus::Running }
            }
            "reloading" | "starting" => EngineStatus::Reloading,
            "suspended" => EngineStatus::Suspended,
            "stopped" => EngineStatus::Stopped,
            _ => EngineStatus::Degraded,
        },
    }
}

fn spin_angle_for_frame(frame: u16) -> f32 {
    std::f32::consts::TAU * (f32::from(frame % ANIM_STEPS_PER_REV) / f32::from(ANIM_STEPS_PER_REV))
}

fn uses_reload_for_refresh_all(
    can_reload: bool,
    engine_name: Option<&str>,
    subscription_count: usize,
) -> bool {
    can_reload
        && subscription_count > 1
        && engine_name.is_some_and(|n| n.eq_ignore_ascii_case("dae"))
}

fn interval_sub(kind: TimerKind, period: Duration) -> Subscription<Message> {
    Subscription::run_with((kind, period), |(kind, period)| {
        let kind = *kind;
        let period = *period;
        cosmic::iced::stream::channel(
            4,
            move |mut tx: futures::channel::mpsc::Sender<Message>| async move {
                let mut interval = tokio::time::interval(period);
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                interval.tick().await;
                loop {
                    interval.tick().await;
                    let msg = match kind {
                        TimerKind::Poll => Message::PollTick,
                        TimerKind::Anim => Message::AnimTick,
                    };
                    if tx.send(msg).await.is_err() {
                        break;
                    }
                }
            },
        )
    })
}

fn detail_task<T: Send + 'static>(
    ep: u64,
    fut: impl std::future::Future<Output = T> + Send + 'static,
    wrap: impl FnOnce(T) -> DetailPatch + Send + 'static,
) -> Task<cosmic::Action<Message>> {
    Task::perform(fut, move |res| cosmic::Action::App(Message::DetailLoaded(ep, wrap(res))))
}

impl AppModel {
    #[must_use]
    pub fn engine_status(&self) -> EngineStatus {
        classify_engine_status(self.telemetry.connected, self.telemetry.runtime.as_ref())
    }

    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.popup.is_some()
            && self.view_mode == PopupView::Dashboard
            && (self.telemetry.reloading
                || self.engine_status() == EngineStatus::Reloading
                || !self.telemetry.refreshing_providers.is_empty())
    }

    #[must_use]
    pub fn spin_angle(&self) -> f32 {
        spin_angle_for_frame(self.telemetry.anim_frame)
    }

    #[must_use]
    pub fn operation_in_flight(&self) -> bool {
        let t = &self.telemetry;
        t.reloading || !t.refreshing_providers.is_empty() || !t.pending_provider_refreshes.is_empty()
    }

    #[must_use]
    pub fn can_reload(&self) -> bool {
        self.telemetry.connected == Some(true)
            && self
                .telemetry
                .capabilities
                .as_ref()
                .is_some_and(|c| c.resources.reload.available)
    }

    #[must_use]
    pub fn can_refresh_providers(&self) -> bool {
        self.telemetry
            .capabilities
            .as_ref()
            .is_some_and(|c| c.resources.providers.can_refresh)
    }

    #[must_use]
    pub fn active_panel_node_summary(&self) -> Option<PanelNodeSummary<'_>> {
        if self.telemetry.connected != Some(true) {
            return None;
        }
        let t = &self.telemetry;
        let group = if self.config.selected_group_id.is_empty() {
            t.groups.first()
        } else {
            t.groups
                .iter()
                .find(|g| g.id == self.config.selected_group_id)
                .or_else(|| t.groups.first())
        }?;
        let active_id = t
            .group_details
            .get(&group.id)
            .and_then(GroupDetail::active_leaf_id)
            .or_else(|| group.active_member_id())?;
        let node = t.nodes.iter().find(|n| n.id == active_id)?;
        Some(PanelNodeSummary {
            name: &node.name,
            latency_ms: best_node_latency_ms(&node.health),
            health: classify_node_health(&node.health),
        })
    }

    fn persist_config(&self) {
        if let Some(handler) = &self.config_handler
            && let Err(err) = self.config.write_entry(handler)
        {
            tracing::error!(?err, "failed to save config");
        }
    }

    fn rebuild_client(&mut self) {
        self.endpoint_epoch = self.endpoint_epoch.wrapping_add(1);
        let tok = self.config.effective_token();
        self.client = DaeClient::new(&self.config.normalized_api_url(), tok.as_deref());
    }

    fn clear_telemetry(&mut self) {
        self.telemetry = Telemetry::default();
    }

    fn push_notice(&mut self, item: NoticeItem) {
        if self.telemetry.notices.len() >= MAX_NOTICES {
            self.telemetry.notices.pop_front();
        }
        self.telemetry.notices.push_back(item);
    }

    fn push_rate_sample(&mut self, dl: u64, ul: u64) {
        if self.telemetry.dl_history.len() >= MAX_SPARKLINE_POINTS {
            self.telemetry.dl_history.pop_front();
        }
        if self.telemetry.ul_history.len() >= MAX_SPARKLINE_POINTS {
            self.telemetry.ul_history.pop_front();
        }
        self.telemetry.dl_history.push_back(dl);
        self.telemetry.ul_history.push_back(ul);
    }

    fn start_next_provider_refresh(&mut self) -> Task<cosmic::Action<Message>> {
        let Some(pid) = self.telemetry.pending_provider_refreshes.pop_front() else {
            return Task::none();
        };
        self.telemetry.refreshing_providers.insert(pid.clone());
        let (c, pid_req, ep) = (self.client.clone(), pid.clone(), self.endpoint_epoch);
        Task::perform(
            async move { c.refresh_provider(&pid_req).await.map_err(|e| e.to_string()) },
            move |r| cosmic::Action::App(Message::ProviderRefreshDone(ep, pid.clone(), r)),
        )
    }

    fn task_runtime(&mut self) -> Task<cosmic::Action<Message>> {
        if self.telemetry.runtime_in_flight {
            return Task::none();
        }
        self.telemetry.runtime_in_flight = true;
        let (c, ep) = (self.client.clone(), self.endpoint_epoch);
        Task::perform(
            async move { c.get_runtime().await },
            move |r| cosmic::Action::App(Message::RuntimeLoaded(ep, r)),
        )
    }

    fn task_group_detail(&self, group_id: String) -> Task<cosmic::Action<Message>> {
        let (c, ep) = (self.client.clone(), self.endpoint_epoch);
        detail_task(
            ep,
            async move {
                let res = c.get_group_detail(&group_id).await.map_err(|e| e.to_string());
                (group_id, res)
            },
            |(id, res)| DetailPatch::GroupDetail(id, res),
        )
    }

    fn task_initial_popup_load(&mut self) -> Task<cosmic::Action<Message>> {
        let ep = self.endpoint_epoch;
        let (c1, c2) = (self.client.clone(), self.client.clone());
        let mut tasks = vec![
            self.task_runtime(),
            Task::perform(
                async move { c1.test_connection().await.map_err(|e| e.to_string()) },
                move |r| cosmic::Action::App(Message::VersionLoaded(ep, r)),
            ),
            Task::perform(
                async move { c2.get_capabilities().await.map_err(|e| e.to_string()) },
                move |r| cosmic::Action::App(Message::CapabilitiesLoaded(ep, r)),
            ),
        ];

        if self.config.show_traffic && self.telemetry.dl_history.is_empty() {
            let c = self.client.clone();
            #[allow(clippy::cast_possible_truncation)]
            let window = (self.config.clamped_poll_interval() as u32)
                .saturating_mul(MAX_SPARKLINE_POINTS as u32)
                .clamp(60, 3600);
            #[allow(clippy::cast_possible_truncation)]
            let max_pts = MAX_SPARKLINE_POINTS as u32;
            tasks.push(Task::perform(
                async move {
                    c.get_traffic_history(window, max_pts)
                        .await
                        .map(|h| {
                            h.samples
                                .into_iter()
                                .map(|s| (s.download_bytes_per_second, s.upload_bytes_per_second))
                                .collect()
                        })
                        .map_err(|e| e.to_string())
                },
                move |r| cosmic::Action::App(Message::TrafficHistoryLoaded(ep, r)),
            ));
        }

        tasks.push(self.task_poll_details());
        Task::batch(tasks)
    }

    fn task_poll_details(&mut self) -> Task<cosmic::Action<Message>> {
        if self.telemetry.details_pending > 0 {
            return Task::none();
        }
        let ep = self.endpoint_epoch;
        let c = &self.client;
        let cfg = &self.config;
        let active_node = cfg.panel_mode == PanelDisplayMode::ActiveNode;
        let mut tasks = Vec::new();

        if cfg.show_resources {
            let cl = c.clone();
            tasks.push(detail_task(
                ep,
                async move { cl.get_memory().await.map_err(|e| e.to_string()) },
                DetailPatch::Memory,
            ));
        }
        if cfg.show_outbounds {
            let cl = c.clone();
            tasks.push(detail_task(
                ep,
                async move { cl.get_outbounds().await.map(|r| r.outbounds).map_err(|e| e.to_string()) },
                DetailPatch::Outbounds,
            ));
        }
        if cfg.show_groups || active_node {
            let cl = c.clone();
            tasks.push(detail_task(
                ep,
                async move { cl.get_groups().await.map_err(|e| e.to_string()) },
                DetailPatch::Groups,
            ));
        }
        if cfg.show_groups || cfg.show_availability || active_node {
            let cl = c.clone();
            tasks.push(detail_task(
                ep,
                async move { cl.get_nodes().await.map_err(|e| e.to_string()) },
                DetailPatch::Nodes,
            ));
        }
        if cfg.show_providers {
            let cl = c.clone();
            tasks.push(detail_task(
                ep,
                async move { cl.get_providers().await.map_err(|e| e.to_string()) },
                DetailPatch::Providers,
            ));
        }
        if let Some(gid) = self.telemetry.expanded_group_id.clone() {
            tasks.push(self.task_group_detail(gid));
        }

        self.telemetry.details_pending = tasks.len();
        Task::batch(tasks)
    }
}

impl cosmic::Application for AppModel {
    type Executor = cosmic::executor::Default;
    type Flags = ();
    type Message = Message;

    const APP_ID: &'static str = "io.github.wolfeg.CosmicExtAppletDae";

    fn core(&self) -> &cosmic::Core {
        &self.core
    }

    fn core_mut(&mut self) -> &mut cosmic::Core {
        &mut self.core
    }

    fn init(
        core: cosmic::Core,
        _flags: Self::Flags,
    ) -> (Self, Task<cosmic::Action<Self::Message>>) {
        let config_handler = cosmic_config::Config::new(Self::APP_ID, Config::VERSION).ok();
        let config = config_handler
            .as_ref()
            .map_or_else(Config::default, |ctx| match Config::get_entry(ctx) {
                Ok(c) | Err((_, c)) => c,
            });
        let tok = config.effective_token();
        let client = DaeClient::new(&config.normalized_api_url(), tok.as_deref());
        let connection_draft = ConnectionDraft::from_config(&config);
        let mut app = Self {
            core,
            popup: None,
            config,
            config_handler,
            view_mode: PopupView::Dashboard,
            connection_draft,
            client,
            endpoint_epoch: 0,
            test_epoch: 0,
            poll_tick: 0,
            telemetry: Telemetry::default(),
            testing_connection: false,
            test_result: None,
        };
        let init_task = app.task_initial_popup_load();
        (app, init_task)
    }

    fn on_close_requested(&self, id: Id) -> Option<Message> {
        Some(Message::PopupClosed(id))
    }

    fn view(&self) -> Element<'_, Self::Message> {
        widgets::panel::view(self)
    }

    fn view_window(&self, _id: Id) -> Element<'_, Self::Message> {
        let content = match self.view_mode {
            PopupView::Dashboard => widgets::dashboard::view(self),
            PopupView::Settings => widgets::settings::view(self),
        };
        self.core
            .applet
            .popup_container(content)
            .limits(
                Limits::NONE
                    .min_width(POPUP_WIDTH)
                    .max_width(POPUP_WIDTH)
                    .min_height(POPUP_MIN_HEIGHT)
                    .max_height(POPUP_MAX_HEIGHT),
            )
            .into()
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        let mut subs = vec![
            self.core()
                .watch_config::<Config>(Self::APP_ID)
                .map(|update| Message::UpdateConfig(update.config)),
            interval_sub(TimerKind::Poll, Duration::from_secs(self.config.clamped_poll_interval())),
        ];

        let logs_available = self
            .telemetry
            .capabilities
            .as_ref()
            .is_none_or(|c| c.resources.logs.available);
        if self.config.show_notices && logs_available {
            let key = (
                self.config.normalized_api_url(),
                self.config.effective_token(),
                self.endpoint_epoch,
            );
            subs.push(Subscription::run_with(key, |(url, tok, ep)| {
                let (url, tok, ep) = (url.clone(), tok.clone(), *ep);
                cosmic::iced::stream::channel(
                    32,
                    move |tx: futures::channel::mpsc::Sender<Message>| async move {
                        stream_warn_logs(url, tok, move |notice| {
                            let mut tx = tx.clone();
                            async move {
                                let _ = tx.send(Message::SseNotice(ep, notice)).await;
                            }
                        })
                        .await;
                    },
                )
            }));
        }

        if self.is_animating() {
            subs.push(interval_sub(TimerKind::Anim, Duration::from_millis(ANIM_TICK_MS)));
        }

        Subscription::batch(subs)
    }

    #[allow(clippy::too_many_lines)]
    fn update(&mut self, message: Self::Message) -> Task<cosmic::Action<Self::Message>> {
        match message {
            Message::TogglePopup => {
                if let Some(p) = self.popup.take() {
                    self.view_mode = PopupView::Dashboard;
                    return destroy_popup(p);
                }
                let Some(main_id) = self.core.main_window_id() else {
                    return Task::none();
                };
                let new_id = Id::unique();
                self.popup.replace(new_id);
                self.view_mode = PopupView::Dashboard;
                let mut settings =
                    self.core.applet.get_popup_settings(main_id, new_id, None, None, None);
                settings.positioner.size_limits = Limits::NONE
                    .min_width(POPUP_WIDTH)
                    .max_width(POPUP_WIDTH)
                    .min_height(POPUP_MIN_HEIGHT)
                    .max_height(POPUP_MAX_HEIGHT);
                return Task::batch(vec![get_popup(settings), self.task_initial_popup_load()]);
            }
            Message::PopupClosed(id) => {
                if self.popup.as_ref() == Some(&id) {
                    self.popup = None;
                    self.view_mode = PopupView::Dashboard;
                }
            }
            Message::UpdateConfig(cfg) => {
                let endpoint_changed = cfg.normalized_api_url() != self.config.normalized_api_url()
                    || cfg.effective_token() != self.config.effective_token();
                self.config = cfg;
                if self.view_mode != PopupView::Settings {
                    self.connection_draft = ConnectionDraft::from_config(&self.config);
                }
                if endpoint_changed {
                    self.clear_telemetry();
                    self.rebuild_client();
                    return self.task_initial_popup_load();
                }
            }
            Message::PollTick => {
                self.poll_tick = self.poll_tick.wrapping_add(1);
                let mut tasks = vec![self.task_runtime()];
                if self.popup.is_some() {
                    if self.poll_tick.is_multiple_of(3) {
                        tasks.push(self.task_poll_details());
                    }
                } else if self.config.panel_mode == PanelDisplayMode::ActiveNode
                    && self.poll_tick.is_multiple_of(3)
                    && self.telemetry.details_pending == 0
                {
                    let (ep, c1, c2) = (self.endpoint_epoch, self.client.clone(), self.client.clone());
                    self.telemetry.details_pending = 2;
                    tasks.push(detail_task(
                        ep,
                        async move { c1.get_groups().await.map_err(|e| e.to_string()) },
                        DetailPatch::Groups,
                    ));
                    tasks.push(detail_task(
                        ep,
                        async move { c2.get_nodes().await.map_err(|e| e.to_string()) },
                        DetailPatch::Nodes,
                    ));
                }
                return Task::batch(tasks);
            }
            Message::AnimTick => {
                self.telemetry.anim_frame = (self.telemetry.anim_frame + 1) % ANIM_STEPS_PER_REV;
            }
            Message::SseNotice(ep, notice) if ep == self.endpoint_epoch => self.push_notice(notice),
            Message::VersionLoaded(ep, Ok(v)) if ep == self.endpoint_epoch => {
                self.telemetry.version = Some(v);
            }
            Message::CapabilitiesLoaded(ep, Ok(c)) if ep == self.endpoint_epoch => {
                self.telemetry.capabilities = Some(c);
            }
            Message::RuntimeLoaded(ep, res) if ep == self.endpoint_epoch => {
                self.telemetry.runtime_in_flight = false;
                match res {
                    Ok(rt) => {
                        self.telemetry.connected = Some(true);
                        self.push_rate_sample(
                            rt.traffic.rates.download_bytes_per_second,
                            rt.traffic.rates.upload_bytes_per_second,
                        );
                        self.telemetry.runtime = Some(rt);
                    }
                    Err(ApiError::Decode(msg)) => {
                        self.push_notice(NoticeItem::local_error(format!(
                            "Invalid runtime response: {msg}"
                        )));
                    }
                    Err(err) => {
                        if self.telemetry.connected != Some(false) {
                            self.push_notice(NoticeItem::local_error(err.to_string()));
                        }
                        self.telemetry.connected = Some(false);
                    }
                }
            }
            Message::TrafficHistoryLoaded(ep, Ok(samples))
                if ep == self.endpoint_epoch
                    && !samples.is_empty()
                    && self.telemetry.dl_history.is_empty() =>
            {
                for (dl, ul) in samples.into_iter().rev().take(MAX_SPARKLINE_POINTS).rev() {
                    self.telemetry.dl_history.push_back(dl);
                    self.telemetry.ul_history.push_back(ul);
                }
            }
            Message::DetailLoaded(ep, patch) if ep == self.endpoint_epoch => {
                self.telemetry.details_pending = self.telemetry.details_pending.saturating_sub(1);
                match patch {
                    DetailPatch::Memory(Ok(m)) => self.telemetry.memory = Some(m),
                    DetailPatch::Outbounds(Ok(list)) => self.telemetry.outbounds = list,
                    DetailPatch::Groups(Ok(list)) => self.telemetry.groups = list,
                    DetailPatch::GroupDetail(id, Ok(d)) => {
                        self.telemetry.group_details.insert(id, d);
                    }
                    DetailPatch::GroupDetail(_, Err(err)) => {
                        self.push_notice(NoticeItem::local_error(err));
                    }
                    DetailPatch::Nodes(Ok(list)) => self.telemetry.nodes = list,
                    DetailPatch::Providers(Ok(list)) => self.telemetry.providers = list,
                    _ => {}
                }
            }
            Message::ToggleGroupExpand(gid) => {
                if self.telemetry.expanded_group_id.as_deref() == Some(gid.as_str()) {
                    self.telemetry.expanded_group_id = None;
                } else {
                    self.telemetry.expanded_group_id = Some(gid.clone());
                    self.telemetry.details_pending = self.telemetry.details_pending.saturating_add(1);
                    return self.task_group_detail(gid);
                }
            }
            Message::SelectGroupMember { group_id, member_id } => {
                let (c, gid, ep) = (self.client.clone(), group_id.clone(), self.endpoint_epoch);
                return Task::perform(
                    async move {
                        c.set_group_selection(&gid, &member_id, "both")
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |r| cosmic::Action::App(Message::GroupActionDone(ep, group_id.clone(), true, r)),
                );
            }
            Message::ClearGroupSelection(group_id) => {
                let (c, gid, ep) = (self.client.clone(), group_id.clone(), self.endpoint_epoch);
                return Task::perform(
                    async move {
                        c.clear_group_selection(&gid, "both")
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |r| cosmic::Action::App(Message::GroupActionDone(ep, group_id.clone(), false, r)),
                );
            }
            Message::GroupActionDone(ep, gid, pinned, res) if ep == self.endpoint_epoch => match res {
                Ok(()) => {
                    self.telemetry.banner = Some((
                        if pinned { fl!("action-pin-ok") } else { fl!("action-unpin-ok") },
                        false,
                    ));
                    return Task::batch(vec![self.task_poll_details(), self.task_group_detail(gid)]);
                }
                Err(err) => {
                    self.telemetry.banner = Some((err.clone(), true));
                    self.push_notice(NoticeItem::local_error(err));
                }
            },
            Message::RefreshProvider(pid) if !self.operation_in_flight() => {
                self.telemetry.anim_frame = 0;
                self.telemetry.refresh_batch_errors = 0;
                self.telemetry.pending_provider_refreshes.push_back(pid);
                return self.start_next_provider_refresh();
            }
            Message::RefreshAllProviders if !self.operation_in_flight() => {
                let ids: Vec<String> = self
                    .telemetry
                    .providers
                    .iter()
                    .filter(|p| p.kind == "subscription")
                    .map(|p| p.id.clone())
                    .collect();
                if ids.is_empty() {
                    return Task::none();
                }
                self.telemetry.anim_frame = 0;
                self.telemetry.refresh_batch_errors = 0;
                let engine_name = self.telemetry.version.as_ref().map(|v| v.engine.name.as_str());
                if uses_reload_for_refresh_all(self.can_reload(), engine_name, ids.len()) {
                    self.telemetry.reloading = true;
                    self.telemetry.refreshing_providers.extend(ids);
                    let (c, ep) = (self.client.clone(), self.endpoint_epoch);
                    return Task::perform(
                        async move { c.reload().await.map_err(|e| e.to_string()) },
                        move |r| cosmic::Action::App(Message::RefreshAllReloadDone(ep, r)),
                    );
                }
                self.telemetry.pending_provider_refreshes.extend(ids);
                return self.start_next_provider_refresh();
            }
            Message::ProviderRefreshDone(ep, pid, res) if ep == self.endpoint_epoch => {
                self.telemetry.refreshing_providers.remove(&pid);
                if !self.is_animating() {
                    self.telemetry.anim_frame = 0;
                }
                match res {
                    Ok(()) => {
                        if self.telemetry.pending_provider_refreshes.is_empty()
                            && self.telemetry.refresh_batch_errors == 0
                        {
                            self.telemetry.banner = Some((fl!("action-refresh-ok"), false));
                        }
                    }
                    Err(err) => {
                        self.telemetry.refresh_batch_errors =
                            self.telemetry.refresh_batch_errors.saturating_add(1);
                        self.telemetry.banner = Some((err.clone(), true));
                        self.push_notice(NoticeItem::local_error(err));
                    }
                }
                let mut tasks = vec![self.task_poll_details()];
                if !self.telemetry.pending_provider_refreshes.is_empty() {
                    tasks.push(self.start_next_provider_refresh());
                }
                return Task::batch(tasks);
            }
            Message::RefreshAllReloadDone(ep, res) if ep == self.endpoint_epoch => {
                self.telemetry.reloading = false;
                self.telemetry.refreshing_providers.clear();
                if !self.is_animating() {
                    self.telemetry.anim_frame = 0;
                }
                return match res {
                    Ok(()) => {
                        self.telemetry.group_details.clear();
                        self.telemetry.banner = Some((fl!("action-refresh-ok"), false));
                        self.task_initial_popup_load()
                    }
                    Err(err) => {
                        self.telemetry.banner = Some((err.clone(), true));
                        self.push_notice(NoticeItem::local_error(err));
                        self.task_poll_details()
                    }
                };
            }
            Message::ReloadEngine if !self.operation_in_flight() => {
                self.telemetry.anim_frame = 0;
                self.telemetry.reloading = true;
                let (c, ep) = (self.client.clone(), self.endpoint_epoch);
                return Task::perform(
                    async move { c.reload().await.map_err(|e| e.to_string()) },
                    move |r| cosmic::Action::App(Message::ReloadDone(ep, r)),
                );
            }
            Message::ReloadDone(ep, res) if ep == self.endpoint_epoch => {
                self.telemetry.reloading = false;
                if !self.is_animating() {
                    self.telemetry.anim_frame = 0;
                }
                match res {
                    Ok(()) => {
                        self.telemetry.group_details.clear();
                        self.telemetry.banner = Some((fl!("action-reload-ok"), false));
                        return self.task_initial_popup_load();
                    }
                    Err(err) => {
                        self.telemetry.banner = Some((err.clone(), true));
                        self.push_notice(NoticeItem::local_error(err));
                    }
                }
            }
            Message::OpenWebUi => match self.config.validated_web_ui_url() {
                Ok(url) => {
                    if let Err(err) = open::that_detached(&url) {
                        self.telemetry.banner = Some((err.to_string(), true));
                    }
                }
                Err(err) => {
                    self.telemetry.banner = Some((err.clone(), true));
                    self.push_notice(NoticeItem::local_error(err));
                }
            },
            Message::ClearNotices => self.telemetry.notices.clear(),
            Message::DismissBanner => self.telemetry.banner = None,
            Message::OpenSettings => {
                self.connection_draft = ConnectionDraft::from_config(&self.config);
                self.testing_connection = false;
                self.test_result = None;
                self.test_epoch = self.test_epoch.wrapping_add(1);
                self.view_mode = PopupView::Settings;
            }
            Message::CloseSettings => self.view_mode = PopupView::Dashboard,
            Message::DraftApiUrl(v) => self.connection_draft.api_url = v,
            Message::DraftApiToken(v) => self.connection_draft.api_token = v,
            Message::DraftWebUiUrl(v) => self.connection_draft.web_ui_url = v,
            Message::DraftPollInterval(v) => {
                self.config.poll_interval_secs = v;
                self.persist_config();
            }
            Message::DraftPanelMode(v) => {
                self.config.panel_mode = v;
                self.persist_config();
                if v == PanelDisplayMode::ActiveNode {
                    return self.task_poll_details();
                }
            }
            Message::DraftPanelLayout(v) => {
                self.config.panel_layout = v;
                self.persist_config();
            }
            Message::TogglePanelFlagOnly(v) => {
                self.config.panel_flag_only = v;
                self.persist_config();
            }
            Message::TogglePanelShowLatency(v) => {
                self.config.panel_show_latency = v;
                self.persist_config();
            }
            Message::SelectPanelGroup(gid) => {
                self.config.selected_group_id = gid;
                self.persist_config();
            }
            Message::ToggleWidget(kind, v) => {
                let c = &mut self.config;
                match kind {
                    WidgetKind::Traffic => c.show_traffic = v,
                    WidgetKind::Resources => c.show_resources = v,
                    WidgetKind::Groups => c.show_groups = v,
                    WidgetKind::Availability => c.show_availability = v,
                    WidgetKind::Outbounds => c.show_outbounds = v,
                    WidgetKind::Providers => c.show_providers = v,
                    WidgetKind::Notices => c.show_notices = v,
                }
                self.persist_config();
                if v {
                    if kind == WidgetKind::Traffic && self.telemetry.dl_history.is_empty() {
                        return self.task_initial_popup_load();
                    }
                    if !matches!(kind, WidgetKind::Traffic | WidgetKind::Notices) {
                        return self.task_poll_details();
                    }
                }
            }
            Message::TestConnection => {
                self.testing_connection = true;
                self.test_result = None;
                self.test_epoch = self.test_epoch.wrapping_add(1);
                let te = self.test_epoch;
                let api_url = self.connection_draft.api_url.trim();
                let url = if api_url.is_empty() {
                    crate::config::DEFAULT_API_URL
                } else {
                    api_url
                };
                let env_tok = std::env::var(crate::config::TOKEN_ENV_VAR).ok();
                let tok = env_tok
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        let t = self.connection_draft.api_token.trim();
                        if t.is_empty() { None } else { Some(t) }
                    });
                let client = DaeClient::new(url, tok);
                return Task::perform(
                    async move { client.test_connection().await.map_err(|e| e.to_string()) },
                    move |r| cosmic::Action::App(Message::TestConnectionResult(te, r)),
                );
            }
            Message::TestConnectionResult(te, res) if te == self.test_epoch => {
                self.testing_connection = false;
                self.test_result = Some(match res {
                    Ok(v) => (
                        format!("OK: {} {} ({})", v.engine.name, v.engine.version, v.api.name),
                        true,
                    ),
                    Err(e) => (e, false),
                });
            }
            Message::SaveSettings => {
                let api_url = self.connection_draft.api_url.trim().to_string();
                let api_token = self.connection_draft.api_token.trim().to_string();
                let web_ui_url = self.connection_draft.web_ui_url.trim().to_string();
                if (!api_url.is_empty() && validate_http_url(&api_url).is_err())
                    || (!web_ui_url.is_empty() && validate_http_url(&web_ui_url).is_err())
                {
                    self.test_result = Some((fl!("settings-invalid-url"), false));
                    return Task::none();
                }
                let (prev_url, prev_tok) =
                    (self.config.normalized_api_url(), self.config.effective_token());
                self.config.api_url = api_url;
                self.config.api_token = api_token;
                self.config.web_ui_url = web_ui_url;
                self.connection_draft = ConnectionDraft::from_config(&self.config);
                let endpoint_changed = self.config.normalized_api_url() != prev_url
                    || self.config.effective_token() != prev_tok;
                self.persist_config();
                if endpoint_changed {
                    self.clear_telemetry();
                }
                self.rebuild_client();
                self.view_mode = PopupView::Dashboard;
                self.telemetry.banner = Some((fl!("settings-saved"), false));
                return self.task_initial_popup_load();
            }
            _ => {}
        }
        Task::none()
    }

    fn style(&self) -> Option<cosmic::iced::theme::Style> {
        Some(cosmic::applet::style())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::types::{DatapathInfo, EbpfInfo, LifecycleInfo};

    fn runtime_with(state: &str, ebpf_health: Option<&str>) -> RuntimeResponse {
        RuntimeResponse {
            lifecycle: LifecycleInfo {
                state: state.to_string(),
                uptime_seconds: 100,
            },
            datapath: DatapathInfo {
                ebpf: ebpf_health.map(|h| EbpfInfo {
                    health: h.to_string(),
                }),
            },
            ..Default::default()
        }
    }

    #[test]
    fn classifies_engine_status_states() {
        assert_eq!(classify_engine_status(None, None), EngineStatus::Connecting);
        assert_eq!(
            classify_engine_status(Some(false), Some(&runtime_with("running", Some("healthy")))),
            EngineStatus::Offline
        );
        assert_eq!(
            classify_engine_status(Some(true), Some(&runtime_with("running", Some("healthy")))),
            EngineStatus::Running
        );
        assert_eq!(
            classify_engine_status(Some(true), Some(&runtime_with("running", Some("degraded")))),
            EngineStatus::Degraded
        );
        assert_eq!(
            classify_engine_status(Some(true), Some(&runtime_with("reloading", Some("healthy")))),
            EngineStatus::Reloading
        );
        assert_eq!(
            classify_engine_status(Some(true), Some(&runtime_with("starting", None))),
            EngineStatus::Reloading
        );
        assert_eq!(
            classify_engine_status(Some(true), Some(&runtime_with("suspended", None))),
            EngineStatus::Suspended
        );
        assert_eq!(
            classify_engine_status(Some(true), Some(&runtime_with("stopped", None))),
            EngineStatus::Stopped
        );
    }

    #[test]
    fn message_debug_redacts_api_token() {
        let msg = Message::DraftApiToken("secret-xyz".to_string());
        let dbg = format!("{msg:?}");
        assert!(!dbg.contains("secret-xyz"));
        assert!(dbg.contains("<redacted>"));
    }

    #[test]
    fn spin_angle_wraps_across_revolution() {
        assert!((spin_angle_for_frame(0) - 0.0).abs() < f32::EPSILON);
        assert!(
            (spin_angle_for_frame(ANIM_STEPS_PER_REV / 2) - std::f32::consts::PI).abs() < 1e-5
        );
        assert!((spin_angle_for_frame(ANIM_STEPS_PER_REV) - 0.0).abs() < f32::EPSILON);
        assert!(
            (spin_angle_for_frame(ANIM_STEPS_PER_REV + 1) - spin_angle_for_frame(1)).abs()
                < f32::EPSILON
        );
    }

    #[test]
    fn refresh_all_uses_single_reload_only_for_multi_sub_dae() {
        assert!(uses_reload_for_refresh_all(true, Some("dae"), 2));
        assert!(uses_reload_for_refresh_all(true, Some("DAE"), 3));
        assert!(!uses_reload_for_refresh_all(true, Some("dae"), 1));
        assert!(!uses_reload_for_refresh_all(false, Some("dae"), 2));
        assert!(!uses_reload_for_refresh_all(true, Some("honk"), 2));
        assert!(!uses_reload_for_refresh_all(true, None, 2));
    }
}
