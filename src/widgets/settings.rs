// SPDX-License-Identifier: GPL-3.0-only

use cosmic::iced::{Alignment, Length};
use cosmic::widget::{self, button};
use cosmic::Element;

use crate::app::{AppModel, Message, WidgetKind};
use crate::config::{Config, PanelDisplayMode, PanelLayout, is_insecure_remote_token};
use crate::fl;
use crate::format::truncate_label;
use crate::widgets::{caption_muted, caption_styled, err_style, ok_style, pill_button, section_card, warn_style};

const POLL_OPTIONS: [u64; 5] = [1, 2, 3, 5, 10];

#[allow(clippy::too_many_lines)]
pub fn view(app: &AppModel) -> Element<'_, Message> {
    let header = widget::row::with_capacity(2)
        .push(
            button::icon(widget::icon::from_name("go-previous-symbolic"))
                .tooltip(fl!("header-back"))
                .extra_small()
                .on_press(Message::CloseSettings),
        )
        .push(widget::text::heading(fl!("settings-title")).size(15))
        .spacing(6)
        .align_y(Alignment::Center);

    let draft = &app.connection_draft;
    let mut conn = widget::column::with_capacity(10)
        .push(caption_muted(fl!("settings-connection")))
        .push(widget::text::caption(fl!("settings-api-url")))
        .push(
            widget::text_input("http://127.0.0.1:9527", &draft.api_url)
                .on_input(Message::DraftApiUrl)
                .on_submit(|_| Message::SaveSettings)
                .width(Length::Fill),
        )
        .push(widget::text::caption(fl!("settings-api-token")))
        .push(
            widget::text_input("", &draft.api_token)
                .password()
                .on_input(Message::DraftApiToken)
                .on_submit(|_| Message::SaveSettings)
                .width(Length::Fill),
        )
        .spacing(4);

    let env_token = Config::env_token_active();
    if env_token {
        conn = conn.push(caption_styled(fl!("settings-token-env-hint"), warn_style).size(10));
    }
    if is_insecure_remote_token(&draft.api_url, env_token || !draft.api_token.trim().is_empty()) {
        conn = conn.push(caption_styled(fl!("settings-http-warning"), warn_style).size(10));
    }

    let test_label = if app.testing_connection {
        fl!("settings-testing")
    } else {
        fl!("settings-test")
    };
    let mut test_btn = button::standard(test_label);
    if !app.testing_connection {
        test_btn = test_btn.on_press(Message::TestConnection);
    }

    conn = conn
        .push(widget::text::caption(fl!("settings-web-ui-url")))
        .push(
            widget::text_input(fl!("settings-web-ui-hint"), &draft.web_ui_url)
                .on_input(Message::DraftWebUiUrl)
                .on_submit(|_| Message::SaveSettings)
                .width(Length::Fill),
        )
        .push(
            widget::row::with_capacity(2)
                .push(test_btn)
                .push(button::suggested(fl!("settings-save")).on_press(Message::SaveSettings))
                .spacing(8)
                .align_y(Alignment::Center),
        );

    if let Some((msg, ok)) = &app.test_result {
        conn = conn.push(caption_styled(msg, if *ok { ok_style } else { err_style }));
    }

    let poll_row = POLL_OPTIONS.into_iter().fold(
        widget::row::with_capacity(POLL_OPTIONS.len()).spacing(4),
        |row, secs| {
            row.push(pill_button(
                format!("{secs}s"),
                app.config.poll_interval_secs == secs,
                [2, 8],
                Message::DraftPollInterval(secs),
            ))
        },
    );

    let mode_row = PanelDisplayMode::ALL.into_iter().fold(
        widget::row::with_capacity(3).spacing(4),
        |row, mode| {
            let label = match mode {
                PanelDisplayMode::Speed => fl!("panel-mode-speed"),
                PanelDisplayMode::ActiveNode => fl!("panel-mode-node"),
                PanelDisplayMode::IconOnly => fl!("panel-mode-icon"),
            };
            row.push(pill_button(
                label,
                app.config.panel_mode == mode,
                [2, 8],
                Message::DraftPanelMode(mode),
            ))
        },
    );

    let mut behavior = widget::column::with_capacity(11)
        .push(caption_muted(fl!("settings-behavior")))
        .push(widget::text::caption(fl!("settings-poll-interval")))
        .push(poll_row)
        .push(widget::text::caption(fl!("settings-panel-mode")))
        .push(mode_row)
        .spacing(4);

    if app.config.panel_mode != PanelDisplayMode::IconOnly {
        let layout_row = PanelLayout::ALL.into_iter().fold(
            widget::row::with_capacity(PanelLayout::ALL.len()).spacing(4),
            |row, layout| {
                let label = match layout {
                    PanelLayout::Stacked => fl!("panel-layout-stacked"),
                    PanelLayout::OneLine => fl!("panel-layout-oneline"),
                };
                row.push(pill_button(
                    label,
                    app.config.panel_layout == layout,
                    [2, 8],
                    Message::DraftPanelLayout(layout),
                ))
            },
        );
        behavior = behavior
            .push(widget::text::caption(fl!("settings-panel-layout")))
            .push(layout_row);
    }

    if app.config.panel_mode == PanelDisplayMode::ActiveNode {
        if !app.telemetry.groups.is_empty() {
            let mut group_btns = Vec::with_capacity(app.telemetry.groups.len() + 1);
            group_btns.push(pill_button(
                fl!("settings-panel-group-auto"),
                app.config.selected_group_id.is_empty(),
                [2, 6],
                Message::SelectPanelGroup(String::new()),
            ));
            for g in &app.telemetry.groups {
                group_btns.push(pill_button(
                    truncate_label(&g.name, 20),
                    app.config.selected_group_id == g.id,
                    [2, 6],
                    Message::SelectPanelGroup(g.id.clone()),
                ));
            }
            behavior = behavior
                .push(widget::text::caption(fl!("settings-panel-group")))
                .push(widget::flex_row(group_btns).spacing(4));
        }

        behavior = behavior
            .push(
                widget::row::with_capacity(2)
                    .push(widget::text::caption(fl!("settings-panel-flag-only")).width(Length::Fill))
                    .push(
                        widget::toggler(app.config.panel_flag_only)
                            .on_toggle(Message::TogglePanelFlagOnly),
                    )
                    .align_y(Alignment::Center),
            )
            .push(
                widget::row::with_capacity(2)
                    .push(
                        widget::text::caption(fl!("settings-panel-show-latency"))
                            .width(Length::Fill),
                    )
                    .push(
                        widget::toggler(app.config.panel_show_latency)
                            .on_toggle(Message::TogglePanelShowLatency),
                    )
                    .align_y(Alignment::Center),
            );
    }

    let toggles = [
        (WidgetKind::Traffic, fl!("widget-traffic"), app.config.show_traffic),
        (WidgetKind::Resources, fl!("widget-resources"), app.config.show_resources),
        (WidgetKind::Groups, fl!("widget-groups"), app.config.show_groups),
        (WidgetKind::Availability, fl!("widget-availability"), app.config.show_availability),
        (WidgetKind::Outbounds, fl!("widget-outbounds"), app.config.show_outbounds),
        (WidgetKind::Providers, fl!("widget-providers"), app.config.show_providers),
        (WidgetKind::Notices, fl!("widget-notices"), app.config.show_notices),
    ];
    let widgets_len = toggles.len() + 1;
    let widgets = toggles.into_iter().fold(
        widget::column::with_capacity(widgets_len)
            .push(caption_muted(fl!("settings-widgets")))
            .spacing(6),
        |col, (kind, label, value)| {
            col.push(
                widget::row::with_capacity(2)
                    .push(widget::text::caption(label).width(Length::Fill))
                    .push(widget::toggler(value).on_toggle(move |v| Message::ToggleWidget(kind, v)))
                    .align_y(Alignment::Center),
            )
        },
    );

    let body = widget::column::with_capacity(4)
        .push(header)
        .push(section_card(conn))
        .push(section_card(behavior))
        .push(section_card(widgets))
        .spacing(8)
        .padding([10, 12]);

    widget::scrollable(body)
        .height(Length::Shrink)
        .width(Length::Fill)
        .into()
}
