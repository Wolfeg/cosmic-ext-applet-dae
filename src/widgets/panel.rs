// SPDX-License-Identifier: GPL-3.0-only

use std::sync::LazyLock;

use cosmic::iced::widget::text::Wrapping;
use cosmic::iced::{Alignment, Color, Length};
use cosmic::widget::{self, icon};
use cosmic::{Element, Theme, theme};

use crate::app::{AppModel, EngineStatus, Message};
use crate::config::PanelDisplayMode;
use crate::format::{format_latency, format_rate_compact, truncate_label};

static AUTOSIZE_MAIN_ID: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("autosize-main"));

const SYMBOLIC_SVG: &[u8] = include_bytes!(
    "../../resources/icons/hicolor/scalable/status/io.github.wolfeg.CosmicExtAppletDae-symbolic.svg"
);

#[must_use]
pub fn status_color(theme: &Theme, status: EngineStatus) -> Color {
    let ct = theme.cosmic();
    let c = match status {
        EngineStatus::Running => ct.success_color(),
        EngineStatus::Reloading => ct.accent_color(),
        EngineStatus::Suspended | EngineStatus::Degraded => ct.warning_color(),
        EngineStatus::Offline | EngineStatus::Stopped => ct.destructive_color(),
        EngineStatus::Connecting => {
            let fg = ct.on_bg_color();
            return Color::from_rgba(fg.red, fg.green, fg.blue, 0.65);
        }
    };
    Color::from_rgba(c.red, c.green, c.blue, c.alpha)
}

pub fn view(app: &AppModel) -> Element<'_, Message> {
    let icon_size = app.core.applet.suggested_size(true).0;
    let handle = icon::from_svg_bytes(SYMBOLIC_SVG).symbolic(true);
    let status = app.engine_status();
    let applet_icon = widget::icon::icon(handle)
        .size(icon_size)
        .class(theme::Svg::custom(move |t| cosmic::iced::widget::svg::Style {
            color: Some(status_color(t, status)),
        }));

    let horizontal = app.core.applet.is_horizontal();
    let label_opt = if horizontal {
        match app.config.panel_mode {
            PanelDisplayMode::IconOnly => None,
            PanelDisplayMode::Speed => {
                if app.telemetry.connected == Some(true) {
                    app.telemetry.runtime.as_ref().map(|rt| {
                        format!(
                            "↓{:>4} ↑{:>4}",
                            format_rate_compact(rt.traffic.rates.download_bytes_per_second),
                            format_rate_compact(rt.traffic.rates.upload_bytes_per_second),
                        )
                    })
                } else {
                    Some("—".to_string())
                }
            }
            PanelDisplayMode::ActiveNode => app.active_panel_node_summary().map(|(name, lat)| {
                let short = truncate_label(&name, 28);
                match lat {
                    Some(ms) => format!("{short} {}", format_latency(Some(ms))),
                    None => short,
                }
            }),
        }
    } else {
        None
    };

    let btn: Element<'_, Message> = if let Some(text) = label_opt {
        let suggested = app.core.applet.suggested_size(true);
        let (pad_major, pad_minor) = app.core.applet.suggested_padding(true);
        let height = f32::from(suggested.1 + 2 * pad_minor);
        let mut label = app.core.applet.text(text).wrapping(Wrapping::None);
        if app.config.panel_mode == PanelDisplayMode::Speed {
            label = label.font(cosmic::font::mono());
        }
        let row = widget::row::with_capacity(2)
            .push(applet_icon)
            .push(label)
            .spacing(4)
            .align_y(Alignment::Center);
        widget::button::custom(
            widget::container(row)
                .align_y(Alignment::Center)
                .height(Length::Fixed(height)),
        )
        .padding([0, pad_major])
        .class(theme::Button::AppletIcon)
        .on_press(Message::TogglePopup)
        .into()
    } else {
        app.core
            .applet
            .button_from_element(applet_icon, true)
            .on_press(Message::TogglePopup)
            .into()
    };

    widget::autosize::autosize(btn, AUTOSIZE_MAIN_ID.clone()).into()
}
