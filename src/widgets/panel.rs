// SPDX-License-Identifier: GPL-3.0-only

use std::sync::LazyLock;

use cosmic::iced::core::text::{Ellipsize, EllipsizeHeightLimit, LineHeight, Wrapping};
use cosmic::iced::{Alignment, Color, Font, Length, Limits};
use cosmic::widget::{self, icon};
use cosmic::{Element, Theme, theme};

use crate::api::types::NodeHealthStatus;
use crate::app::{AppModel, EngineStatus, Message};
use crate::config::{PanelDisplayMode, PanelLayout};
use crate::format::{
    extract_flag, format_latency_compact, format_rate_compact, truncate_label,
};
use crate::widgets::{TextStyleFn, err_style, latency_style, muted_style};

static AUTOSIZE_MAIN_ID: LazyLock<widget::Id> = LazyLock::new(|| widget::Id::new("autosize-main"));

const STACKED_FONT_SHARE: f32 = 0.275;
const STACKED_LINE_HEIGHT: f32 = 1.15;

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

fn stacked_line<'a>(
    content: String,
    font_px: f32,
    font: Font,
    style: Option<TextStyleFn>,
) -> widget::Text<'a, Theme> {
    // Use widget::text instead of applet.text because applet.text hardcodes LineHeight::Absolute.
    let mut t = widget::text(content)
        .size(font_px)
        .line_height(LineHeight::Relative(STACKED_LINE_HEIGHT))
        .font(font)
        .wrapping(Wrapping::None)
        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
    if let Some(s) = style {
        t = t.class(theme::Text::Custom(s));
    }
    t
}

fn one_line_text<'a>(
    app: &AppModel,
    content: String,
    mono: bool,
    style: Option<TextStyleFn>,
) -> widget::Text<'a, Theme> {
    let mut t = app
        .core
        .applet
        .text(content)
        .wrapping(Wrapping::None)
        .ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
    if mono {
        t = t.font(cosmic::font::mono());
    }
    if let Some(s) = style {
        t = t.class(theme::Text::Custom(s));
    }
    t
}

fn build_label(app: &AppModel, stacked_font_px: f32) -> Option<Element<'_, Message>> {
    match app.config.panel_mode {
        PanelDisplayMode::IconOnly => None,
        PanelDisplayMode::Speed => build_speed_label(app, stacked_font_px),
        PanelDisplayMode::ActiveNode => build_node_label(app, stacked_font_px),
    }
}

fn build_speed_label(app: &AppModel, stacked_font_px: f32) -> Option<Element<'_, Message>> {
    if app.telemetry.connected != Some(true) {
        return Some(one_line_text(app, "—".to_string(), false, Some(muted_style)).into());
    }
    let rt = app.telemetry.runtime.as_ref()?;
    let dl = format_rate_compact(rt.traffic.rates.download_bytes_per_second);
    let ul = format_rate_compact(rt.traffic.rates.upload_bytes_per_second);
    match app.config.panel_layout {
        PanelLayout::Stacked => {
            let mono = cosmic::font::mono();
            Some(
                widget::column::with_capacity(2)
                    .push(stacked_line(format!("↓{dl:>4}"), stacked_font_px, mono, None))
                    .push(stacked_line(format!("↑{ul:>4}"), stacked_font_px, mono, None))
                    .spacing(0)
                    .align_x(Alignment::Start)
                    .into(),
            )
        }
        PanelLayout::OneLine => {
            Some(one_line_text(app, format!("↓{dl:>4} ↑{ul:>4}"), true, None).into())
        }
    }
}

fn build_node_label(app: &AppModel, stacked_font_px: f32) -> Option<Element<'_, Message>> {
    if app.telemetry.connected != Some(true) {
        return Some(one_line_text(app, "—".to_string(), false, Some(muted_style)).into());
    }
    let summary = app.active_panel_node_summary()?;
    let max_chars = if app.config.panel_layout == PanelLayout::Stacked {
        22
    } else {
        28
    };
    let flag_opt = app
        .config
        .panel_flag_only
        .then(|| extract_flag(summary.name))
        .flatten();
    let is_flag = flag_opt.is_some();
    let node_label = flag_opt.unwrap_or_else(|| truncate_label(summary.name, max_chars));

    if !app.config.panel_show_latency {
        return Some(one_line_text(app, node_label, false, None).into());
    }

    let (lat_text, lat_style): (String, TextStyleFn) = if summary.latency_ms.is_some() {
        (
            format_latency_compact(summary.latency_ms),
            latency_style(summary.latency_ms),
        )
    } else if summary.health == NodeHealthStatus::Unavailable {
        ("✕ —".to_string(), err_style)
    } else {
        ("—".to_string(), muted_style)
    };

    match app.config.panel_layout {
        PanelLayout::Stacked => {
            let font = cosmic::font::default();
            Some(
                widget::column::with_capacity(2)
                    .push(stacked_line(node_label, stacked_font_px, font, None))
                    .push(stacked_line(lat_text, stacked_font_px, font, Some(lat_style)))
                    .spacing(0)
                    .align_x(Alignment::Start)
                    .into(),
            )
        }
        PanelLayout::OneLine if is_flag => Some(
            widget::row::with_capacity(2)
                .push(one_line_text(app, node_label, false, None))
                .push(one_line_text(app, lat_text, false, Some(lat_style)))
                .spacing(4)
                .align_y(Alignment::Center)
                .into(),
        ),
        PanelLayout::OneLine => {
            Some(one_line_text(app, format!("{node_label} {lat_text}"), false, None).into())
        }
    }
}

pub fn view(app: &AppModel) -> Element<'_, Message> {
    let suggested = app.core.applet.suggested_size(true);
    let (_, pad_minor) = app.core.applet.suggested_padding(true);
    let icon_size = suggested.0;
    let height = f32::from(suggested.1 + 2 * pad_minor);
    let pad_h = pad_minor.saturating_sub(2).max(6);
    let gap = if icon_size >= 28 { 6 } else { 4 };
    let chrome_w = f32::from(icon_size + 2 * pad_h + gap);
    let stacked_font_px = (height * STACKED_FONT_SHARE).round().clamp(10.0, 22.0);
    let max_width = app
        .core
        .applet
        .suggested_bounds
        .filter(|b| b.width >= 1.0)
        .map(|b| b.width);
    let max_height = app
        .core
        .applet
        .suggested_bounds
        .filter(|b| b.height >= 1.0)
        .map(|b| b.height);

    let handle = icon::from_svg_bytes(SYMBOLIC_SVG).symbolic(true);
    let status = app.engine_status();
    let applet_icon = widget::icon::icon(handle)
        .size(icon_size)
        .class(theme::Svg::custom(move |t| cosmic::iced::widget::svg::Style {
            color: Some(status_color(t, status)),
        }));

    let horizontal = app.core.applet.is_horizontal();
    let show_label = horizontal
        && app.config.panel_mode != PanelDisplayMode::IconOnly
        && max_width.is_none_or(|w| w >= chrome_w + 20.0);
    let label_el = if show_label {
        build_label(app, stacked_font_px)
    } else {
        None
    };

    let btn: Element<'_, Message> = if let Some(label_widget) = label_el {
        let row = widget::row::with_capacity(2)
            .push(applet_icon)
            .push(label_widget)
            .spacing(gap)
            .align_y(Alignment::Center);
        widget::button::custom(
            widget::container(row)
                .align_y(Alignment::Center)
                .height(Length::Fixed(height)),
        )
        .padding([0, pad_h])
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

    let mut limits = Limits::NONE;
    if let Some(w) = max_width {
        limits = limits.max_width(w);
    }
    if let Some(h) = max_height {
        limits = limits.max_height(h);
    }
    widget::autosize::autosize(btn, AUTOSIZE_MAIN_ID.clone())
        .limits(limits)
        .into()
}
