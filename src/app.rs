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
    CapabilitiesResponse, GroupDetail, GroupSummary, NodeItem, NoticeItem, OutboundStats,
    ProviderItem, RuntimeMemoryResponse, RuntimeResponse, VersionResponse, best_node_latency_ms,
};
use crate::config::{Config, PanelDisplayMode, validate_http_url};
use crate::fl;
use crate::widgets;

const MAX_SPARKLINE_POINTS: usize = 60;
const MAX_NOTICES: usize = 25;
const POPUP_WIDTH: f32 = 360.0;
const POPUP_MIN_HEIGHT: f32 = 180.0;
const POPUP_MAX_HEIGHT: f32 = 720.0;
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

    pub poll_tick: u64,
    pub anim_frame: u16,
    pub reloading: bool,
    pub refreshing_providers: HashSet<String>,
    pub pending_provider_refreshes: VecDeque<String>,
    pub refresh_batch_errors: usize,
    pub testing_connection: bool,
    pub test_result: Option<(String, bool)>,
    pub banner: Option<(String, bool)>,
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
    MemoryLoaded(u64, Result<RuntimeMemoryResponse, String>),
    OutboundsLoaded(u64, Result<Vec<OutboundStats>, String>),
    GroupsLoaded(u64, Result<Vec<GroupSummary>, String>),
    GroupDetailLoaded(u64, String, Result<GroupDetail, String>),
    NodesLoaded(u64, Result<Vec<NodeItem>, String>),
    ProvidersLoaded(u64, Result<Vec<ProviderItem>, String>),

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
    SelectPanelGroup(String),
    DraftShowTraffic(bool),
    DraftShowResources(bool),
    DraftShowGroups(bool),
    DraftShowAvailability(bool),
    DraftShowOutbounds(bool),
    DraftShowProviders(bool),
    DraftShowNotices(bool),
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

/// Classifies engine lifecycle and datapath health into a compact status enum.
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
                if unhealthy {
                    EngineStatus::Degraded
                } else {
                    EngineStatus::Running
                }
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

impl AppModel {
    #[must_use]
    pub fn engine_status(&self) -> EngineStatus {
        classify_engine_status(self.connected, self.runtime.as_ref())
    }

    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.popup.is_some()
            && self.view_mode == PopupView::Dashboard
            && (self.reloading
                || self.engine_status() == EngineStatus::Reloading
                || !self.refreshing_providers.is_empty())
    }

    #[must_use]
    pub fn spin_angle(&self) -> f32 {
        spin_angle_for_frame(self.anim_frame)
    }

    #[must_use]
    pub fn operation_in_flight(&self) -> bool {
        self.reloading
            || !self.refreshing_providers.is_empty()
            || !self.pending_provider_refreshes.is_empty()
    }

    fn start_next_provider_refresh(&mut self) -> Task<cosmic::Action<Message>> {
        let Some(pid) = self.pending_provider_refreshes.pop_front() else {
            return Task::none();
        };
        self.refreshing_providers.insert(pid.clone());
        let c = self.client.clone();
        let pid_req = pid.clone();
        let ep = self.endpoint_epoch;
        Task::perform(
            async move {
                c.refresh_provider(&pid_req)
                    .await
                    .map_err(|e| e.to_string())
            },
            move |r| cosmic::Action::App(Message::ProviderRefreshDone(ep, pid.clone(), r)),
        )
    }

    #[must_use]
    pub fn can_reload(&self) -> bool {
        self.connected == Some(true)
            && self
                .capabilities
                .as_ref()
                .is_some_and(|c| c.resources.reload.available)
    }

    #[must_use]
    pub fn can_refresh_providers(&self) -> bool {
        self.capabilities
            .as_ref()
            .is_some_and(|c| c.resources.providers.can_refresh)
    }

    #[must_use]
    pub fn active_panel_node_summary(&self) -> Option<(String, Option<f64>)> {
        let group = if self.config.selected_group_id.is_empty() {
            self.groups.first()
        } else {
            self.groups
                .iter()
                .find(|g| g.id == self.config.selected_group_id)
                .or_else(|| self.groups.first())
        }?;
        let active_id = self
            .group_details
            .get(&group.id)
            .and_then(|d| {
                d.runtime
                    .selection
                    .tcp
                    .as_ref()
                    .and_then(|s| s.resolved_leaf_node_id.as_deref().or(s.member_id.as_deref()))
                    .or_else(|| {
                        d.runtime
                            .selection
                            .udp
                            .as_ref()
                            .and_then(|s| {
                                s.resolved_leaf_node_id
                                    .as_deref()
                                    .or(s.member_id.as_deref())
                            })
                    })
            })
            .or(group.selection.tcp_member_id.as_deref())
            .or(group.selection.udp_member_id.as_deref())?;
        let node = self.nodes.iter().find(|n| n.id == active_id)?;
        Some((node.name.clone(), best_node_latency_ms(&node.health)))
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
        self.connected = None;
        self.version = None;
        self.capabilities = None;
        self.runtime = None;
        self.memory = None;
        self.outbounds.clear();
        self.groups.clear();
        self.group_details.clear();
        self.expanded_group_id = None;
        self.nodes.clear();
        self.providers.clear();
        self.dl_history.clear();
        self.ul_history.clear();
        self.notices.clear();
        self.banner = None;
        self.anim_frame = 0;
        self.reloading = false;
        self.refreshing_providers.clear();
        self.pending_provider_refreshes.clear();
        self.refresh_batch_errors = 0;
        self.runtime_in_flight = false;
        self.details_pending = 0;
    }

    fn push_notice(&mut self, item: NoticeItem) {
        if self.notices.len() >= MAX_NOTICES {
            self.notices.pop_front();
        }
        self.notices.push_back(item);
    }

    fn push_rate_sample(&mut self, dl: u64, ul: u64) {
        if self.dl_history.len() >= MAX_SPARKLINE_POINTS {
            self.dl_history.pop_front();
        }
        if self.ul_history.len() >= MAX_SPARKLINE_POINTS {
            self.ul_history.pop_front();
        }
        self.dl_history.push_back(dl);
        self.ul_history.push_back(ul);
    }

    fn task_runtime(&mut self) -> Task<cosmic::Action<Message>> {
        if self.runtime_in_flight {
            return Task::none();
        }
        self.runtime_in_flight = true;
        let client = self.client.clone();
        let ep = self.endpoint_epoch;
        Task::perform(
            async move { client.get_runtime().await },
            move |r| cosmic::Action::App(Message::RuntimeLoaded(ep, r)),
        )
    }

    fn task_initial_popup_load(&mut self) -> Task<cosmic::Action<Message>> {
        let ep = self.endpoint_epoch;
        let c1 = self.client.clone();
        let c2 = self.client.clone();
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

        if self.config.show_traffic && self.dl_history.is_empty() {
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

    fn finish_detail(&mut self) {
        self.details_pending = self.details_pending.saturating_sub(1);
    }

    fn task_poll_details(&mut self) -> Task<cosmic::Action<Message>> {
        if self.details_pending > 0 {
            return Task::none();
        }
        let ep = self.endpoint_epoch;
        let mut tasks = Vec::new();

        if self.config.show_resources {
            let c = self.client.clone();
            tasks.push(Task::perform(
                async move { c.get_memory().await.map_err(|e| e.to_string()) },
                move |r| cosmic::Action::App(Message::MemoryLoaded(ep, r)),
            ));
        }
        if self.config.show_outbounds {
            let c = self.client.clone();
            tasks.push(Task::perform(
                async move {
                    c.get_outbounds()
                        .await
                        .map(|r| r.outbounds)
                        .map_err(|e| e.to_string())
                },
                move |r| cosmic::Action::App(Message::OutboundsLoaded(ep, r)),
            ));
        }
        if self.config.show_groups || self.config.panel_mode == PanelDisplayMode::ActiveNode {
            let c = self.client.clone();
            tasks.push(Task::perform(
                async move { c.get_groups().await.map_err(|e| e.to_string()) },
                move |r| cosmic::Action::App(Message::GroupsLoaded(ep, r)),
            ));
        }
        if self.config.show_groups
            || self.config.show_availability
            || self.config.panel_mode == PanelDisplayMode::ActiveNode
        {
            let c = self.client.clone();
            tasks.push(Task::perform(
                async move { c.get_nodes().await.map_err(|e| e.to_string()) },
                move |r| cosmic::Action::App(Message::NodesLoaded(ep, r)),
            ));
        }
        if self.config.show_providers {
            let c = self.client.clone();
            tasks.push(Task::perform(
                async move { c.get_providers().await.map_err(|e| e.to_string()) },
                move |r| cosmic::Action::App(Message::ProvidersLoaded(ep, r)),
            ));
        }
        if let Some(gid) = self.expanded_group_id.clone() {
            tasks.push(self.task_group_detail(gid));
        }

        self.details_pending = tasks.len();
        Task::batch(tasks)
    }

    fn task_group_detail(&self, group_id: String) -> Task<cosmic::Action<Message>> {
        let c = self.client.clone();
        let ep = self.endpoint_epoch;
        Task::perform(
            async move {
                let res = c.get_group_detail(&group_id).await.map_err(|e| e.to_string());
                (group_id, res)
            },
            move |(id, res)| cosmic::Action::App(Message::GroupDetailLoaded(ep, id, res)),
        )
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
                Ok(c) => c,
                Err((_errs, c)) => c,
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
            runtime_in_flight: false,
            details_pending: 0,
            connected: None,
            version: None,
            capabilities: None,
            runtime: None,
            memory: None,
            outbounds: Vec::new(),
            groups: Vec::new(),
            group_details: HashMap::new(),
            expanded_group_id: None,
            nodes: Vec::new(),
            providers: Vec::new(),
            dl_history: VecDeque::new(),
            ul_history: VecDeque::new(),
            notices: VecDeque::new(),
            poll_tick: 0,
            anim_frame: 0,
            reloading: false,
            refreshing_providers: HashSet::new(),
            pending_provider_refreshes: VecDeque::new(),
            refresh_batch_errors: 0,
            testing_connection: false,
            test_result: None,
            banner: None,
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
        let poll_secs = self.config.clamped_poll_interval();
        let mut subs = vec![
            self.core()
                .watch_config::<Config>(Self::APP_ID)
                .map(|update| Message::UpdateConfig(update.config)),
            Subscription::run_with(poll_secs, |secs| {
                let secs = *secs;
                cosmic::iced::stream::channel(
                    4,
                    move |mut tx: futures::channel::mpsc::Sender<Message>| async move {
                        let mut interval = tokio::time::interval(Duration::from_secs(secs));
                        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                        interval.tick().await;
                        loop {
                            interval.tick().await;
                            if tx.send(Message::PollTick).await.is_err() {
                                break;
                            }
                        }
                    },
                )
            }),
        ];

        let logs_available = self
            .capabilities
            .as_ref()
            .is_none_or(|c| c.resources.logs.available);
        if self.config.show_notices && logs_available {
            let api_url = self.config.normalized_api_url();
            let token = self.config.effective_token();
            let ep = self.endpoint_epoch;
            subs.push(Subscription::run_with(
                (api_url, token, ep),
                |(url, tok, ep)| {
                    let url = url.clone();
                    let tok = tok.clone();
                    let ep = *ep;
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
                },
            ));
        }

        if self.is_animating() {
            subs.push(Subscription::run_with("anim-spinner", |_| {
                cosmic::iced::stream::channel(
                    2,
                    |mut tx: futures::channel::mpsc::Sender<Message>| async move {
                        let mut interval = tokio::time::interval(Duration::from_millis(ANIM_TICK_MS));
                        interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
                        interval.tick().await;
                        loop {
                            interval.tick().await;
                            if tx.send(Message::AnimTick).await.is_err() {
                                break;
                            }
                        }
                    },
                )
            }));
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
                let mut popup_settings =
                    self.core
                        .applet
                        .get_popup_settings(main_id, new_id, None, None, None);
                popup_settings.positioner.size_limits = Limits::NONE
                    .min_width(POPUP_WIDTH)
                    .max_width(POPUP_WIDTH)
                    .min_height(POPUP_MIN_HEIGHT)
                    .max_height(POPUP_MAX_HEIGHT);
                return Task::batch(vec![get_popup(popup_settings), self.task_initial_popup_load()]);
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
                let popup_open = self.popup.is_some();
                if popup_open {
                    if self.poll_tick.is_multiple_of(3) {
                        tasks.push(self.task_poll_details());
                    }
                } else if self.config.panel_mode == PanelDisplayMode::ActiveNode
                    && self.poll_tick.is_multiple_of(3)
                    && self.details_pending == 0
                {
                    let ep = self.endpoint_epoch;
                    let c1 = self.client.clone();
                    let c2 = self.client.clone();
                    self.details_pending = 2;
                    tasks.push(Task::perform(
                        async move { c1.get_groups().await.map_err(|e| e.to_string()) },
                        move |r| cosmic::Action::App(Message::GroupsLoaded(ep, r)),
                    ));
                    tasks.push(Task::perform(
                        async move { c2.get_nodes().await.map_err(|e| e.to_string()) },
                        move |r| cosmic::Action::App(Message::NodesLoaded(ep, r)),
                    ));
                }
                return Task::batch(tasks);
            }
            Message::AnimTick => {
                self.anim_frame = (self.anim_frame + 1) % ANIM_STEPS_PER_REV;
            }
            Message::SseNotice(ep, notice) if ep == self.endpoint_epoch => self.push_notice(notice),
            Message::VersionLoaded(ep, Ok(v)) if ep == self.endpoint_epoch => self.version = Some(v),
            Message::CapabilitiesLoaded(ep, Ok(c)) if ep == self.endpoint_epoch => {
                self.capabilities = Some(c);
            }
            Message::RuntimeLoaded(ep, res) if ep == self.endpoint_epoch => {
                self.runtime_in_flight = false;
                match res {
                    Ok(rt) => {
                        self.connected = Some(true);
                        self.push_rate_sample(
                            rt.traffic.rates.download_bytes_per_second,
                            rt.traffic.rates.upload_bytes_per_second,
                        );
                        self.runtime = Some(rt);
                    }
                    Err(ApiError::Decode(msg)) => {
                        self.push_notice(NoticeItem::local_error(format!(
                            "Invalid runtime response: {msg}"
                        )));
                    }
                    Err(err) => {
                        if self.connected != Some(false) {
                            self.push_notice(NoticeItem::local_error(err.to_string()));
                        }
                        self.connected = Some(false);
                    }
                }
            }
            Message::TrafficHistoryLoaded(ep, Ok(samples))
                if ep == self.endpoint_epoch && !samples.is_empty() && self.dl_history.is_empty() =>
            {
                for (dl, ul) in samples.into_iter().rev().take(MAX_SPARKLINE_POINTS).rev() {
                    self.dl_history.push_back(dl);
                    self.ul_history.push_back(ul);
                }
            }
            Message::MemoryLoaded(ep, res) if ep == self.endpoint_epoch => {
                self.finish_detail();
                if let Ok(m) = res {
                    self.memory = Some(m);
                }
            }
            Message::OutboundsLoaded(ep, res) if ep == self.endpoint_epoch => {
                self.finish_detail();
                if let Ok(list) = res {
                    self.outbounds = list;
                }
            }
            Message::GroupsLoaded(ep, res) if ep == self.endpoint_epoch => {
                self.finish_detail();
                if let Ok(list) = res {
                    self.groups = list;
                }
            }
            Message::GroupDetailLoaded(ep, id, res) if ep == self.endpoint_epoch => {
                self.finish_detail();
                match res {
                    Ok(detail) => {
                        self.group_details.insert(id, detail);
                    }
                    Err(err) => self.push_notice(NoticeItem::local_error(err)),
                }
            }
            Message::NodesLoaded(ep, res) if ep == self.endpoint_epoch => {
                self.finish_detail();
                if let Ok(list) = res {
                    self.nodes = list;
                }
            }
            Message::ProvidersLoaded(ep, res) if ep == self.endpoint_epoch => {
                self.finish_detail();
                if let Ok(list) = res {
                    self.providers = list;
                }
            }
            Message::ToggleGroupExpand(gid) => {
                if self.expanded_group_id.as_deref() == Some(gid.as_str()) {
                    self.expanded_group_id = None;
                } else {
                    self.expanded_group_id = Some(gid.clone());
                    self.details_pending = self.details_pending.saturating_add(1);
                    return self.task_group_detail(gid);
                }
            }
            Message::SelectGroupMember {
                group_id,
                member_id,
            } => {
                let c = self.client.clone();
                let gid = group_id.clone();
                let ep = self.endpoint_epoch;
                return Task::perform(
                    async move {
                        c.set_group_selection(&gid, &member_id, "both")
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |r| {
                        cosmic::Action::App(Message::GroupActionDone(ep, group_id.clone(), true, r))
                    },
                );
            }
            Message::ClearGroupSelection(group_id) => {
                let c = self.client.clone();
                let gid = group_id.clone();
                let ep = self.endpoint_epoch;
                return Task::perform(
                    async move {
                        c.clear_group_selection(&gid, "both")
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |r| {
                        cosmic::Action::App(Message::GroupActionDone(
                            ep,
                            group_id.clone(),
                            false,
                            r,
                        ))
                    },
                );
            }
            Message::GroupActionDone(ep, gid, pinned, res) if ep == self.endpoint_epoch => {
                match res {
                    Ok(()) => {
                        let msg = if pinned {
                            fl!("action-pin-ok")
                        } else {
                            fl!("action-unpin-ok")
                        };
                        self.banner = Some((msg, false));
                        return Task::batch(vec![
                            self.task_poll_details(),
                            self.task_group_detail(gid),
                        ]);
                    }
                    Err(err) => {
                        self.banner = Some((err.clone(), true));
                        self.push_notice(NoticeItem::local_error(err));
                    }
                }
            }
            Message::RefreshProvider(pid) => {
                if self.operation_in_flight() {
                    return Task::none();
                }
                self.anim_frame = 0;
                self.refresh_batch_errors = 0;
                self.pending_provider_refreshes.push_back(pid);
                return self.start_next_provider_refresh();
            }
            Message::RefreshAllProviders => {
                if self.operation_in_flight() {
                    return Task::none();
                }
                let ids: Vec<String> = self
                    .providers
                    .iter()
                    .filter(|p| p.kind == "subscription")
                    .map(|p| p.id.clone())
                    .collect();
                if ids.is_empty() {
                    return Task::none();
                }
                self.anim_frame = 0;
                self.refresh_batch_errors = 0;
                let engine_name = self.version.as_ref().map(|v| v.engine.name.as_str());
                if uses_reload_for_refresh_all(self.can_reload(), engine_name, ids.len()) {
                    self.reloading = true;
                    self.refreshing_providers.extend(ids);
                    let c = self.client.clone();
                    let ep = self.endpoint_epoch;
                    return Task::perform(
                        async move { c.reload().await.map_err(|e| e.to_string()) },
                        move |r| cosmic::Action::App(Message::RefreshAllReloadDone(ep, r)),
                    );
                }
                self.pending_provider_refreshes.extend(ids);
                return self.start_next_provider_refresh();
            }
            Message::RefreshAllReloadDone(ep, res) if ep == self.endpoint_epoch => {
                self.reloading = false;
                self.refreshing_providers.clear();
                if !self.is_animating() {
                    self.anim_frame = 0;
                }
                match res {
                    Ok(()) => {
                        self.group_details.clear();
                        self.banner = Some((fl!("action-refresh-ok"), false));
                        return self.task_initial_popup_load();
                    }
                    Err(err) => {
                        self.banner = Some((err.clone(), true));
                        self.push_notice(NoticeItem::local_error(err));
                        return self.task_poll_details();
                    }
                }
            }
            Message::ProviderRefreshDone(ep, pid, res) if ep == self.endpoint_epoch => {
                self.refreshing_providers.remove(&pid);
                if !self.is_animating() {
                    self.anim_frame = 0;
                }
                match res {
                    Ok(()) => {
                        if self.pending_provider_refreshes.is_empty()
                            && self.refresh_batch_errors == 0
                        {
                            self.banner = Some((fl!("action-refresh-ok"), false));
                        }
                    }
                    Err(err) => {
                        self.refresh_batch_errors = self.refresh_batch_errors.saturating_add(1);
                        self.banner = Some((err.clone(), true));
                        self.push_notice(NoticeItem::local_error(err));
                    }
                }
                let mut tasks = vec![self.task_poll_details()];
                if !self.pending_provider_refreshes.is_empty() {
                    tasks.push(self.start_next_provider_refresh());
                }
                return Task::batch(tasks);
            }
            Message::ReloadEngine => {
                if self.operation_in_flight() {
                    return Task::none();
                }
                self.anim_frame = 0;
                self.reloading = true;
                let c = self.client.clone();
                let ep = self.endpoint_epoch;
                return Task::perform(
                    async move { c.reload().await.map_err(|e| e.to_string()) },
                    move |r| cosmic::Action::App(Message::ReloadDone(ep, r)),
                );
            }
            Message::ReloadDone(ep, res) if ep == self.endpoint_epoch => {
                self.reloading = false;
                if !self.is_animating() {
                    self.anim_frame = 0;
                }
                match res {
                    Ok(()) => {
                        self.group_details.clear();
                        self.banner = Some((fl!("action-reload-ok"), false));
                        return self.task_initial_popup_load();
                    }
                    Err(err) => {
                        self.banner = Some((err.clone(), true));
                        self.push_notice(NoticeItem::local_error(err));
                    }
                }
            }
            Message::OpenWebUi => match self.config.validated_web_ui_url() {
                Ok(url) => {
                    if let Err(err) = open::that_detached(&url) {
                        self.banner = Some((err.to_string(), true));
                    }
                }
                Err(err) => {
                    self.banner = Some((err.clone(), true));
                    self.push_notice(NoticeItem::local_error(err));
                }
            },
            Message::ClearNotices => self.notices.clear(),
            Message::DismissBanner => self.banner = None,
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
            Message::SelectPanelGroup(gid) => {
                self.config.selected_group_id = gid;
                self.persist_config();
            }
            Message::DraftShowTraffic(v) => {
                self.config.show_traffic = v;
                self.persist_config();
                if v && self.dl_history.is_empty() {
                    return self.task_initial_popup_load();
                }
            }
            Message::DraftShowResources(v) => {
                self.config.show_resources = v;
                self.persist_config();
                if v {
                    return self.task_poll_details();
                }
            }
            Message::DraftShowGroups(v) => {
                self.config.show_groups = v;
                self.persist_config();
                if v {
                    return self.task_poll_details();
                }
            }
            Message::DraftShowAvailability(v) => {
                self.config.show_availability = v;
                self.persist_config();
                if v {
                    return self.task_poll_details();
                }
            }
            Message::DraftShowOutbounds(v) => {
                self.config.show_outbounds = v;
                self.persist_config();
                if v {
                    return self.task_poll_details();
                }
            }
            Message::DraftShowProviders(v) => {
                self.config.show_providers = v;
                self.persist_config();
                if v {
                    return self.task_poll_details();
                }
            }
            Message::DraftShowNotices(v) => {
                self.config.show_notices = v;
                self.persist_config();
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
                if !api_url.is_empty() && validate_http_url(&api_url).is_err() {
                    self.test_result = Some((fl!("settings-invalid-url"), false));
                    return Task::none();
                }
                if !web_ui_url.is_empty() && validate_http_url(&web_ui_url).is_err() {
                    self.test_result = Some((fl!("settings-invalid-url"), false));
                    return Task::none();
                }
                let prev_url = self.config.normalized_api_url();
                let prev_tok = self.config.effective_token();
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
                self.banner = Some((fl!("settings-saved"), false));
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
                kind: "ebpf".to_string(),
                state: "active".to_string(),
                ebpf: ebpf_health.map(|h| EbpfInfo {
                    health: h.to_string(),
                    last_error: None,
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
