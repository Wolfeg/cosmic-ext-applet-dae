// SPDX-License-Identifier: GPL-3.0-only

use std::collections::HashMap;

use cosmic::iced::{Alignment, Color, Length, Radians, Rotation};
use cosmic::widget::{self, button};
use cosmic::{Element, Theme, theme};

use crate::api::types::{
    NodeHealthStatus, NodeItem, best_node_latency_ms, classify_node_health, summarize_availability,
};
use crate::app::{AppModel, EngineStatus, Message};
use crate::fl;
use crate::format::{
    format_bytes, format_latency, format_rate, format_time_short, format_uptime,
    sanitize_error_message, truncate_label,
};
use crate::widgets::sparkline::{Sparkline, SparklineRole};

fn to_color(c: cosmic::cosmic_theme::palette::Srgba) -> Color {
    Color::from_rgba(c.red, c.green, c.blue, c.alpha)
}

fn muted_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    let fg = t.cosmic().on_bg_color();
    cosmic::iced::widget::text::Style {
        color: Some(Color::from_rgba(fg.red, fg.green, fg.blue, 0.7)),
        ..Default::default()
    }
}

fn ok_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(to_color(t.cosmic().success_text_color())),
        ..Default::default()
    }
}

fn warn_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(to_color(t.cosmic().warning_text_color())),
        ..Default::default()
    }
}

fn err_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(to_color(t.cosmic().destructive_text_color())),
        ..Default::default()
    }
}

fn accent_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(to_color(t.cosmic().accent_text_color())),
        ..Default::default()
    }
}

fn status_dot_style(status: EngineStatus) -> fn(&Theme) -> cosmic::iced::widget::text::Style {
    match status {
        EngineStatus::Running => ok_style,
        EngineStatus::Reloading => accent_style,
        EngineStatus::Suspended | EngineStatus::Degraded => warn_style,
        EngineStatus::Offline | EngineStatus::Stopped => err_style,
        EngineStatus::Connecting => muted_style,
    }
}

fn section_card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    widget::container(content)
        .padding([8, 10])
        .width(Length::Fill)
        .class(theme::Container::Card)
        .into()
}

fn refresh_icon_button(
    tooltip_text: String,
    spinning: bool,
    spin_angle: f32,
    on_press: Option<Message>,
) -> Element<'static, Message> {
    if spinning {
        let spin_icon = widget::icon::from_name("view-refresh-symbolic")
            .icon()
            .size(16)
            .rotation(Rotation::Floating(Radians(spin_angle)))
            .class(theme::Svg::custom(|t| cosmic::iced::widget::svg::Style {
                color: Some(to_color(t.cosmic().accent_color())),
            }));
        let btn = button::custom(
            widget::container(spin_icon).padding(theme::spacing().space_xxs),
        )
        .padding(0)
        .class(theme::Button::Icon);
        widget::tooltip(
            btn,
            widget::text::body(tooltip_text).size(14),
            widget::tooltip::Position::Top,
        )
        .into()
    } else {
        let mut btn = button::icon(widget::icon::from_name("view-refresh-symbolic"))
            .tooltip(tooltip_text)
            .extra_small();
        if let Some(msg) = on_press {
            btn = btn.on_press(msg);
        }
        btn.into()
    }
}

fn latency_style(ms: Option<f64>) -> fn(&Theme) -> cosmic::iced::widget::text::Style {
    match ms {
        Some(v) if v < 250.0 => ok_style,
        Some(v) if v < 700.0 => warn_style,
        Some(_) => err_style,
        None => muted_style,
    }
}

fn status_label(status: EngineStatus) -> String {
    match status {
        EngineStatus::Running => fl!("status-running"),
        EngineStatus::Reloading => fl!("status-reloading"),
        EngineStatus::Suspended => fl!("status-suspended"),
        EngineStatus::Stopped => fl!("status-stopped"),
        EngineStatus::Degraded => fl!("status-degraded"),
        EngineStatus::Offline => fl!("status-offline"),
        EngineStatus::Connecting => fl!("status-connecting"),
    }
}

pub fn view(app: &AppModel) -> Element<'_, Message> {
    let mut col = widget::column::with_capacity(9).spacing(8).padding([10, 12]);

    col = col.push(header(app));

    if let Some((text, is_err)) = &app.banner {
        let style = if *is_err { err_style } else { ok_style };
        let banner = widget::container(
            widget::row::with_capacity(2)
                .push(
                    widget::text::caption(truncate_label(text, 72))
                        .class(theme::Text::Custom(style))
                        .width(Length::Fill),
                )
                .push(
                    button::icon(widget::icon::from_name("window-close-symbolic"))
                        .extra_small()
                        .on_press(Message::DismissBanner),
                )
                .align_y(Alignment::Center)
                .spacing(6),
        )
        .padding([4, 8])
        .width(Length::Fill)
        .class(theme::Container::Secondary);
        col = col.push(banner);
    }

    if app.config.show_traffic {
        col = col.push(traffic_section(app));
    }
    if app.config.show_resources {
        col = col.push(resources_section(app));
    }
    if app.config.show_groups {
        col = col.push(groups_section(app));
    }
    if app.config.show_availability {
        col = col.push(availability_section(app));
    }
    if app.config.show_outbounds {
        col = col.push(outbounds_section(app));
    }
    if app.config.show_providers {
        col = col.push(providers_section(app));
    }
    if app.config.show_notices {
        col = col.push(notices_section(app));
    }

    widget::scrollable(col)
        .height(Length::Shrink)
        .width(Length::Fill)
        .into()
}

fn header(app: &AppModel) -> Element<'_, Message> {
    let st = app.engine_status();
    let dot = widget::text::body("●").class(theme::Text::Custom(status_dot_style(st)));

    let title_str = app.version.as_ref().map_or_else(
        || "dae".to_string(),
        |v| {
            if v.engine.name.is_empty() {
                "dae".to_string()
            } else if v.engine.version.is_empty() {
                v.engine.name.clone()
            } else {
                format!("{} {}", v.engine.name, v.engine.version)
            }
        },
    );

    let sub_str = app.runtime.as_ref().map_or_else(
        || status_label(st),
        |rt| {
            format!(
                "{} · {} · {} ({}/{})",
                status_label(st),
                format_uptime(rt.lifecycle.uptime_seconds),
                rt.traffic.connections.total,
                rt.traffic.connections.tcp,
                rt.traffic.connections.udp,
            )
        },
    );

    let left = widget::column::with_capacity(2)
        .push(
            widget::row::with_capacity(2)
                .push(dot)
                .push(widget::text::heading(title_str).size(15))
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .push(widget::text::caption(sub_str).class(theme::Text::Custom(muted_style)))
        .spacing(1)
        .width(Length::Fill);

    let reload_btn = refresh_icon_button(
        fl!("header-reload"),
        app.reloading || st == EngineStatus::Reloading,
        app.spin_angle(),
        (!app.operation_in_flight() && app.can_reload()).then_some(Message::ReloadEngine),
    );

    let web_btn = button::icon(widget::icon::from_name("web-browser-symbolic"))
        .tooltip(fl!("header-web-ui"))
        .extra_small()
        .on_press(Message::OpenWebUi);

    let settings_btn = button::icon(widget::icon::from_name("emblem-system-symbolic"))
        .tooltip(fl!("header-settings"))
        .extra_small()
        .on_press(Message::OpenSettings);

    widget::row::with_capacity(4)
        .push(left)
        .push(reload_btn)
        .push(web_btn)
        .push(settings_btn)
        .spacing(4)
        .align_y(Alignment::Center)
        .into()
}

fn traffic_section(app: &AppModel) -> Element<'_, Message> {
    let (dl_rate, ul_rate, dl_total, ul_total) = app.runtime.as_ref().map_or((0, 0, 0, 0), |rt| {
        (
            rt.traffic.rates.download_bytes_per_second,
            rt.traffic.rates.upload_bytes_per_second,
            rt.traffic.bytes.download,
            rt.traffic.bytes.upload,
        )
    });

    let dl_samples: Vec<u64> = app.dl_history.iter().copied().collect();
    let ul_samples: Vec<u64> = app.ul_history.iter().copied().collect();

    let card = |title: String,
                rate: u64,
                total: u64,
                samples: Vec<u64>,
                role: SparklineRole,
                title_style: fn(&Theme) -> cosmic::iced::widget::text::Style| {
        section_card(
            widget::column::with_capacity(3)
                .push(
                    widget::row::with_capacity(2)
                        .push(
                            widget::text::caption(title)
                                .class(theme::Text::Custom(title_style))
                                .width(Length::Fill),
                        )
                        .push(
                            widget::text::caption(format_bytes(total))
                                .class(theme::Text::Custom(muted_style)),
                        )
                        .spacing(4)
                        .align_y(Alignment::Center),
                )
                .push(widget::text::body(format_rate(rate)).size(14))
                .push(Sparkline::new(samples, role).view(38.0))
                .spacing(4),
        )
    };

    widget::row::with_capacity(2)
        .push(card(
            format!("↓ {}", fl!("traffic-download")),
            dl_rate,
            dl_total,
            dl_samples,
            SparklineRole::Download,
            accent_style,
        ))
        .push(card(
            format!("↑ {}", fl!("traffic-upload")),
            ul_rate,
            ul_total,
            ul_samples,
            SparklineRole::Upload,
            ok_style,
        ))
        .spacing(8)
        .width(Length::Fill)
        .into()
}

fn resources_section(app: &AppModel) -> Element<'_, Message> {
    let cpu = app
        .runtime
        .as_ref()
        .and_then(|rt| rt.process.cpu_percent)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .map_or_else(|| "—".to_string(), |v| format!("{v:.1}%"));

    let (rss, cgroup, ebpf, oom_kills) = app.memory.as_ref().map_or(
        ("—".to_string(), "—".to_string(), "—".to_string(), 0_u64),
        |m| {
            let cg = m
                .cgroup
                .as_ref()
                .and_then(|c| c.current_bytes)
                .map_or_else(|| "—".to_string(), format_bytes);
            let eb = m
                .kernel
                .ebpf_bytes
                .map_or_else(|| "—".to_string(), format_bytes);
            let oom = m.cgroup.as_ref().map_or(0, |c| c.events.oom_kill);
            (format_bytes(m.process.rss_bytes), cg, eb, oom)
        },
    );

    let metric = |label: String, value: String| {
        widget::column::with_capacity(2)
            .push(
                widget::text::caption(label)
                    .size(10)
                    .class(theme::Text::Custom(muted_style)),
            )
            .push(widget::text::caption(value))
            .spacing(1)
            .width(Length::Fill)
    };

    let mut header_row = widget::row::with_capacity(2)
        .push(
            widget::text::caption(fl!("resources-title"))
                .class(theme::Text::Custom(muted_style))
                .width(Length::Fill),
        )
        .align_y(Alignment::Center);

    if oom_kills > 0 {
        header_row = header_row.push(
            widget::text::caption(format!("{}: {oom_kills}", fl!("resources-oom")))
                .size(10)
                .class(theme::Text::Custom(err_style)),
        );
    }

    let row = widget::row::with_capacity(4)
        .push(metric(fl!("resources-cpu"), cpu))
        .push(metric(fl!("resources-rss"), rss))
        .push(metric(fl!("resources-cgroup"), cgroup))
        .push(metric(fl!("resources-ebpf"), ebpf))
        .spacing(6);

    section_card(widget::column::with_capacity(2).push(header_row).push(row).spacing(4))
}

#[allow(clippy::too_many_lines)]
fn groups_section(app: &AppModel) -> Element<'_, Message> {
    let mut body = widget::column::with_capacity(app.groups.len() + 1).spacing(6);
    body = body.push(
        widget::text::caption(fl!("groups-title")).class(theme::Text::Custom(muted_style)),
    );

    if app.groups.is_empty() {
        body = body.push(
            widget::text::caption(fl!("groups-empty")).class(theme::Text::Custom(muted_style)),
        );
        return section_card(body);
    }

    let node_map: HashMap<&str, &NodeItem> = app
        .nodes
        .iter()
        .map(|n| (n.id.as_str(), n))
        .collect();

    for group in &app.groups {
        let detail = app.group_details.get(&group.id);
        let active_id = detail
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
                            .and_then(|s| s.resolved_leaf_node_id.as_deref().or(s.member_id.as_deref()))
                    })
            })
            .or(group.selection.tcp_member_id.as_deref())
            .or(group.selection.udp_member_id.as_deref());

        let active_node = active_id.and_then(|id| node_map.get(id).copied());
        let active_name = active_node.map_or_else(
            || "—".to_string(),
            |n| truncate_label(&n.name, 30),
        );
        let active_lat = active_node.and_then(|n| best_node_latency_ms(&n.health));
        let is_expanded = app.expanded_group_id.as_deref() == Some(group.id.as_str());
        let is_overridden = detail.is_some_and(crate::api::types::GroupDetail::is_overridden);
        let can_pin = detail.is_some_and(crate::api::types::GroupDetail::can_change_selection);

        let mut header_row = widget::row::with_capacity(5)
            .push(
                widget::column::with_capacity(2)
                    .push(widget::text::body(truncate_label(&group.name, 24)).size(13))
                    .push(
                        widget::text::caption(active_name)
                            .class(theme::Text::Custom(muted_style)),
                    )
                    .spacing(1)
                    .width(Length::Fill),
            )
            .push(
                widget::text::caption(format_latency(active_lat))
                    .class(theme::Text::Custom(latency_style(active_lat))),
            )
            .spacing(6)
            .align_y(Alignment::Center);

        if is_overridden {
            let mut unpin_btn = button::icon(widget::icon::from_name("edit-undo-symbolic"))
                .tooltip(fl!("groups-pinned"))
                .extra_small();
            if can_pin && !app.operation_in_flight() {
                unpin_btn = unpin_btn.on_press(Message::ClearGroupSelection(group.id.clone()));
            }
            header_row = header_row.push(unpin_btn);
        }

        let toggle_icon = if is_expanded {
            "go-up-symbolic"
        } else {
            "go-down-symbolic"
        };
        header_row = header_row.push(
            button::icon(widget::icon::from_name(toggle_icon))
                .extra_small()
                .on_press(Message::ToggleGroupExpand(group.id.clone())),
        );

        let mut group_col = widget::column::with_capacity(2).push(header_row).spacing(4);

        if is_expanded {
            if let Some(d) = detail {
                let mut members_sorted: Vec<_> = d.members.iter().collect();
                members_sorted.sort_by_cached_key(|m| {
                    let ms = node_map
                        .get(m.id.as_str())
                        .and_then(|n| best_node_latency_ms(&n.health));
                    match ms {
                        Some(v) => (0_u8, format!("{v:012.3}")),
                        None => (1_u8, String::new()),
                    }
                });

                let mut list = widget::column::with_capacity(members_sorted.len()).spacing(2);
                for member in members_sorted {
                    let node = node_map.get(member.id.as_str()).copied();
                    let lat = node.and_then(|n| best_node_latency_ms(&n.health));
                    let status = node.map_or(NodeHealthStatus::Unknown, |n| {
                        classify_node_health(&n.health)
                    });
                    let is_active = active_id == Some(member.id.as_str());
                    let marker = if is_active { "✓ " } else { "" };

                    let (dot_widget, lat_widget) = if is_active {
                        (
                            widget::text::caption("●"),
                            widget::text::caption(format_latency(lat)),
                        )
                    } else {
                        let dot_style = match status {
                            NodeHealthStatus::Available => ok_style,
                            NodeHealthStatus::Unavailable => err_style,
                            NodeHealthStatus::Unknown => muted_style,
                        };
                        (
                            widget::text::caption("●").class(theme::Text::Custom(dot_style)),
                            widget::text::caption(format_latency(lat))
                                .class(theme::Text::Custom(latency_style(lat))),
                        )
                    };

                    let row = widget::row::with_capacity(3)
                        .push(dot_widget)
                        .push(
                            widget::text::caption(format!(
                                "{marker}{}",
                                truncate_label(&member.name, 30)
                            ))
                            .width(Length::Fill),
                        )
                        .push(lat_widget)
                        .spacing(5)
                        .align_y(Alignment::Center);

                    let mut btn = button::custom(row)
                        .padding([3, 6])
                        .width(Length::Fill)
                        .class(if is_active {
                            theme::Button::Suggested
                        } else {
                            theme::Button::Text
                        });
                    if can_pin && !app.operation_in_flight() {
                        btn = btn.on_press(Message::SelectGroupMember {
                            group_id: group.id.clone(),
                            member_id: member.id.clone(),
                        });
                    }
                    list = list.push(btn);
                }
                group_col = group_col.push(
                    widget::container(list)
                        .padding([4, 2])
                        .width(Length::Fill)
                        .class(theme::Container::Secondary),
                );
            } else {
                group_col = group_col.push(
                    widget::text::caption(fl!("groups-members-loading"))
                        .class(theme::Text::Custom(muted_style)),
                );
            }
        }

        body = body.push(group_col);
    }

    section_card(body)
}

fn availability_section(app: &AppModel) -> Element<'_, Message> {
    let counts = summarize_availability(&app.nodes);
    let total = counts.available + counts.unavailable + counts.unknown;

    let cell = |style: fn(&Theme) -> cosmic::iced::widget::text::Style,
                label: String,
                count: usize| {
        widget::column::with_capacity(2)
            .push(
                widget::row::with_capacity(2)
                    .push(widget::text::caption("●").class(theme::Text::Custom(style)))
                    .push(widget::text::caption(count.to_string()))
                    .spacing(4)
                    .align_y(Alignment::Center),
            )
            .push(
                widget::text::caption(label)
                    .size(10)
                    .class(theme::Text::Custom(muted_style)),
            )
            .spacing(1)
            .width(Length::Fill)
    };

    section_card(
        widget::column::with_capacity(2)
            .push(
                widget::row::with_capacity(2)
                    .push(
                        widget::text::caption(fl!("availability-title"))
                            .class(theme::Text::Custom(muted_style))
                            .width(Length::Fill),
                    )
                    .push(
                        widget::text::caption(total.to_string())
                            .class(theme::Text::Custom(muted_style)),
                    ),
            )
            .push(
                widget::row::with_capacity(3)
                    .push(cell(ok_style, fl!("availability-available"), counts.available))
                    .push(cell(
                        err_style,
                        fl!("availability-unavailable"),
                        counts.unavailable,
                    ))
                    .push(cell(
                        muted_style,
                        fl!("availability-unknown"),
                        counts.unknown,
                    ))
                    .spacing(6),
            )
            .spacing(4),
    )
}

fn outbounds_section(app: &AppModel) -> Element<'_, Message> {
    let mut body = widget::column::with_capacity(app.outbounds.len() + 1).spacing(4);
    body = body.push(
        widget::text::caption(fl!("outbounds-title")).class(theme::Text::Custom(muted_style)),
    );

    if app.outbounds.is_empty() {
        body = body.push(
            widget::text::caption(fl!("outbounds-empty")).class(theme::Text::Custom(muted_style)),
        );
        return section_card(body);
    }

    let total_bytes: u64 = app
        .outbounds
        .iter()
        .map(|o| o.download_bytes.saturating_add(o.upload_bytes))
        .fold(0_u64, u64::saturating_add);

    for ob in &app.outbounds {
        let bytes = ob.download_bytes.saturating_add(ob.upload_bytes);
        #[allow(clippy::cast_precision_loss)]
        let pct = if total_bytes > 0 {
            (bytes as f64 / total_bytes as f64) * 100.0
        } else {
            0.0
        };
        let mut row = widget::row::with_capacity(4)
            .push(widget::text::caption(truncate_label(&ob.name, 22)).width(Length::Fill))
            .push(widget::text::caption(format!("{pct:.0}%")).class(theme::Text::Custom(muted_style)))
            .push(widget::text::caption(format_bytes(bytes)))
            .spacing(8)
            .align_y(Alignment::Center);

        if ob.errors > 0 {
            row = row.push(
                widget::text::caption(format!("{} {}", ob.errors, fl!("outbounds-errors")))
                    .class(theme::Text::Custom(warn_style)),
            );
        }
        body = body.push(row);
    }

    section_card(body)
}

fn providers_section(app: &AppModel) -> Element<'_, Message> {
    let can_refresh = app.can_refresh_providers();
    let has_subscriptions = app.providers.iter().any(|p| p.kind == "subscription");
    let mut header = widget::row::with_capacity(2)
        .push(
            widget::text::caption(fl!("providers-title"))
                .class(theme::Text::Custom(muted_style))
                .width(Length::Fill),
        )
        .align_y(Alignment::Center);

    if can_refresh && has_subscriptions {
        let mut btn = button::text(fl!("providers-refresh-all")).padding([2, 6]);
        if !app.operation_in_flight() {
            btn = btn.on_press(Message::RefreshAllProviders);
        }
        header = header.push(btn);
    }

    let mut body = widget::column::with_capacity(app.providers.len() + 1)
        .push(header)
        .spacing(4);

    if app.providers.is_empty() {
        body = body.push(
            widget::text::caption(fl!("providers-empty")).class(theme::Text::Custom(muted_style)),
        );
        return section_card(body);
    }

    for p in &app.providers {
        let (persisted_txt, persisted_style) = match p.status.to_ascii_lowercase().as_str() {
            "ok" => (fl!("providers-ok"), ok_style as fn(&Theme) -> _),
            "stale" => (fl!("providers-stale"), warn_style as fn(&Theme) -> _),
            "error" | "failed" => (fl!("providers-error"), err_style as fn(&Theme) -> _),
            _ => (fl!("providers-unknown"), muted_style as fn(&Theme) -> _),
        };
        let is_refreshing = app.refreshing_providers.contains(&p.id);
        let is_queued = app
            .pending_provider_refreshes
            .iter()
            .any(|id| id == &p.id);
        let (status_txt, status_style) = if is_refreshing {
            (fl!("providers-refreshing"), accent_style as fn(&Theme) -> _)
        } else if is_queued {
            (fl!("providers-queued"), muted_style as fn(&Theme) -> _)
        } else {
            (persisted_txt, persisted_style)
        };

        let mut row = widget::row::with_capacity(4)
            .push(
                widget::text::caption(format!(
                    "{} · {} {}",
                    truncate_label(&p.name, 22),
                    p.node_count,
                    fl!("providers-nodes")
                ))
                .width(Length::Fill),
            )
            .push(widget::text::caption(status_txt).class(theme::Text::Custom(status_style)))
            .spacing(6)
            .align_y(Alignment::Center);

        if can_refresh && p.kind == "subscription" {
            let btn = refresh_icon_button(
                fl!("providers-refresh"),
                is_refreshing,
                app.spin_angle(),
                (!app.operation_in_flight()).then(|| Message::RefreshProvider(p.id.clone())),
            );
            row = row.push(btn);
        }

        body = body.push(row);
        if let Some(err) = &p.last_error {
            let clean = sanitize_error_message(&err.message);
            let detail = if clean.is_empty() {
                err.code.trim().to_string()
            } else {
                clean
            };
            if !detail.is_empty() {
                body = body.push(
                    widget::text::caption(truncate_label(&detail, 58))
                        .size(10)
                        .class(theme::Text::Custom(persisted_style)),
                );
            }
        }
    }

    section_card(body)
}

fn notices_section(app: &AppModel) -> Element<'_, Message> {
    let mut header = widget::row::with_capacity(2)
        .push(
            widget::text::caption(format!("{} ({})", fl!("notices-title"), app.notices.len()))
                .class(theme::Text::Custom(muted_style))
                .width(Length::Fill),
        )
        .align_y(Alignment::Center);

    if !app.notices.is_empty() {
        header = header.push(
            button::text(fl!("notices-clear"))
                .padding([2, 6])
                .on_press(Message::ClearNotices),
        );
    }

    let mut body = widget::column::with_capacity(6).push(header).spacing(3);
    if app.notices.is_empty() {
        body = body.push(
            widget::text::caption(fl!("notices-empty")).class(theme::Text::Custom(muted_style)),
        );
        return section_card(body);
    }

    for item in app.notices.iter().rev().take(6) {
        let lvl_style = match item.level.to_ascii_lowercase().as_str() {
            "error" => err_style,
            "warn" | "warning" => warn_style,
            _ => muted_style,
        };
        let ts = if item.local {
            "API".to_string()
        } else {
            format_time_short(&item.ts)
        };
        body = body.push(
            widget::row::with_capacity(2)
                .push(
                    widget::text::caption(ts)
                        .size(10)
                        .class(theme::Text::Custom(lvl_style)),
                )
                .push(
                    widget::text::caption(truncate_label(&item.message, 46))
                        .size(11)
                        .width(Length::Fill),
                )
                .spacing(6)
                .align_y(Alignment::Start),
        );
    }

    section_card(body)
}
