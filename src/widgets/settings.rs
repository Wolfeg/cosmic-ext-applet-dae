// SPDX-License-Identifier: GPL-3.0-only

use cosmic::iced::{Alignment, Color, Length};
use cosmic::widget::{self, button};
use cosmic::{Element, Theme, theme};

use crate::app::{AppModel, Message};
use crate::config::{Config, PanelDisplayMode, is_insecure_remote_token};
use crate::fl;
use crate::format::truncate_label;

const POLL_OPTIONS: [u64; 5] = [1, 2, 3, 5, 10];

fn muted_text_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    let fg = t.cosmic().on_bg_color();
    cosmic::iced::widget::text::Style {
        color: Some(Color::from_rgba(fg.red, fg.green, fg.blue, 0.7)),
        ..Default::default()
    }
}

fn ok_text_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    let c = t.cosmic().success_text_color();
    cosmic::iced::widget::text::Style {
        color: Some(Color::from_rgba(c.red, c.green, c.blue, c.alpha)),
        ..Default::default()
    }
}

fn warn_text_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    let c = t.cosmic().warning_text_color();
    cosmic::iced::widget::text::Style {
        color: Some(Color::from_rgba(c.red, c.green, c.blue, c.alpha)),
        ..Default::default()
    }
}

fn err_text_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    let c = t.cosmic().destructive_text_color();
    cosmic::iced::widget::text::Style {
        color: Some(Color::from_rgba(c.red, c.green, c.blue, c.alpha)),
        ..Default::default()
    }
}

fn section_card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    widget::container(content)
        .padding([8, 10])
        .width(Length::Fill)
        .class(theme::Container::Card)
        .into()
}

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

    let mut conn = widget::column::with_capacity(10)
        .push(
            widget::text::caption(fl!("settings-connection"))
                .class(theme::Text::Custom(muted_text_style)),
        )
        .push(widget::text::caption(fl!("settings-api-url")))
        .push(
            widget::text_input("http://127.0.0.1:9527", &app.connection_draft.api_url)
                .on_input(Message::DraftApiUrl)
                .on_submit(|_| Message::SaveSettings)
                .width(Length::Fill),
        )
        .push(widget::text::caption(fl!("settings-api-token")))
        .push(
            widget::text_input("", &app.connection_draft.api_token)
                .password()
                .on_input(Message::DraftApiToken)
                .on_submit(|_| Message::SaveSettings)
                .width(Length::Fill),
        )
        .spacing(4);

    let env_token = Config::env_token_active();
    if env_token {
        conn = conn.push(
            widget::text::caption(fl!("settings-token-env-hint"))
                .size(10)
                .class(theme::Text::Custom(warn_text_style)),
        );
    }

    let has_token = env_token || !app.connection_draft.api_token.trim().is_empty();
    if is_insecure_remote_token(&app.connection_draft.api_url, has_token) {
        conn = conn.push(
            widget::text::caption(fl!("settings-http-warning"))
                .size(10)
                .class(theme::Text::Custom(warn_text_style)),
        );
    }

    conn = conn
        .push(widget::text::caption(fl!("settings-web-ui-url")))
        .push(
            widget::text_input(fl!("settings-web-ui-hint"), &app.connection_draft.web_ui_url)
                .on_input(Message::DraftWebUiUrl)
                .on_submit(|_| Message::SaveSettings)
                .width(Length::Fill),
        );

    let test_label = if app.testing_connection {
        fl!("settings-testing")
    } else {
        fl!("settings-test")
    };
    let mut test_btn = button::standard(test_label);
    if !app.testing_connection {
        test_btn = test_btn.on_press(Message::TestConnection);
    }
    let save_btn = button::suggested(fl!("settings-save")).on_press(Message::SaveSettings);

    conn = conn.push(
        widget::row::with_capacity(2)
            .push(test_btn)
            .push(save_btn)
            .spacing(8)
            .align_y(Alignment::Center),
    );

    if let Some((msg, ok)) = &app.test_result {
        let style = if *ok { ok_text_style } else { err_text_style };
        conn = conn.push(widget::text::caption(msg).class(theme::Text::Custom(style)));
    }

    let mut poll_row = widget::row::with_capacity(POLL_OPTIONS.len()).spacing(4);
    for secs in POLL_OPTIONS {
        let active = app.config.poll_interval_secs == secs;
        let btn = if active {
            button::suggested(format!("{secs}s"))
        } else {
            button::standard(format!("{secs}s"))
        }
        .padding([2, 8])
        .on_press(Message::DraftPollInterval(secs));
        poll_row = poll_row.push(btn);
    }

    let mut mode_row = widget::row::with_capacity(3).spacing(4);
    for mode in PanelDisplayMode::ALL {
        let label = match mode {
            PanelDisplayMode::Speed => fl!("panel-mode-speed"),
            PanelDisplayMode::ActiveNode => fl!("panel-mode-node"),
            PanelDisplayMode::IconOnly => fl!("panel-mode-icon"),
        };
        let active = app.config.panel_mode == mode;
        let btn = if active {
            button::suggested(label)
        } else {
            button::standard(label)
        }
        .padding([2, 8])
        .on_press(Message::DraftPanelMode(mode));
        mode_row = mode_row.push(btn);
    }

    let mut behavior = widget::column::with_capacity(7)
        .push(
            widget::text::caption(fl!("settings-behavior"))
                .class(theme::Text::Custom(muted_text_style)),
        )
        .push(widget::text::caption(fl!("settings-poll-interval")))
        .push(poll_row)
        .push(widget::text::caption(fl!("settings-panel-mode")))
        .push(mode_row)
        .spacing(4);

    if !app.groups.is_empty() {
        let mut group_btns: Vec<Element<'_, Message>> = Vec::with_capacity(app.groups.len() + 1);
        let auto_active = app.config.selected_group_id.is_empty();
        let auto_btn = if auto_active {
            button::suggested(fl!("settings-panel-group-auto"))
        } else {
            button::standard(fl!("settings-panel-group-auto"))
        }
        .padding([2, 6])
        .on_press(Message::SelectPanelGroup(String::new()));
        group_btns.push(auto_btn.into());

        for g in &app.groups {
            let active = app.config.selected_group_id == g.id;
            let name = truncate_label(&g.name, 20);
            let btn = if active {
                button::suggested(name)
            } else {
                button::standard(name)
            }
            .padding([2, 6])
            .on_press(Message::SelectPanelGroup(g.id.clone()));
            group_btns.push(btn.into());
        }

        behavior = behavior
            .push(widget::text::caption(fl!("settings-panel-group")))
            .push(widget::flex_row(group_btns).spacing(4));
    }

    let toggle = |label: String, value: bool, on_toggle: fn(bool) -> Message| {
        widget::row::with_capacity(2)
            .push(widget::text::caption(label).width(Length::Fill))
            .push(widget::toggler(value).on_toggle(on_toggle))
            .align_y(Alignment::Center)
    };

    let widgets = widget::column::with_capacity(8)
        .push(
            widget::text::caption(fl!("settings-widgets"))
                .class(theme::Text::Custom(muted_text_style)),
        )
        .push(toggle(
            fl!("widget-traffic"),
            app.config.show_traffic,
            Message::DraftShowTraffic,
        ))
        .push(toggle(
            fl!("widget-resources"),
            app.config.show_resources,
            Message::DraftShowResources,
        ))
        .push(toggle(
            fl!("widget-groups"),
            app.config.show_groups,
            Message::DraftShowGroups,
        ))
        .push(toggle(
            fl!("widget-availability"),
            app.config.show_availability,
            Message::DraftShowAvailability,
        ))
        .push(toggle(
            fl!("widget-outbounds"),
            app.config.show_outbounds,
            Message::DraftShowOutbounds,
        ))
        .push(toggle(
            fl!("widget-providers"),
            app.config.show_providers,
            Message::DraftShowProviders,
        ))
        .push(toggle(
            fl!("widget-notices"),
            app.config.show_notices,
            Message::DraftShowNotices,
        ))
        .spacing(6);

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
