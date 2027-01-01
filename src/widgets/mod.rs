// SPDX-License-Identifier: GPL-3.0-only

use std::borrow::Cow;

use cosmic::iced::{Color, Length};
use cosmic::widget::{self, button};
use cosmic::{Element, Theme, theme};

use crate::app::Message;

pub mod dashboard;
pub mod panel;
pub mod settings;
pub mod sparkline;

pub type TextStyleFn = fn(&Theme) -> cosmic::iced::widget::text::Style;

#[must_use]
pub fn to_color(c: cosmic::cosmic_theme::palette::Srgba) -> Color {
    Color::from_rgba(c.red, c.green, c.blue, c.alpha)
}

#[must_use]
pub fn muted_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    let fg = t.cosmic().on_bg_color();
    cosmic::iced::widget::text::Style {
        color: Some(Color::from_rgba(fg.red, fg.green, fg.blue, 0.7)),
        ..Default::default()
    }
}

#[must_use]
pub fn ok_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(to_color(t.cosmic().success_text_color())),
        ..Default::default()
    }
}

#[must_use]
pub fn warn_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(to_color(t.cosmic().warning_text_color())),
        ..Default::default()
    }
}

#[must_use]
pub fn err_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(to_color(t.cosmic().destructive_text_color())),
        ..Default::default()
    }
}

#[must_use]
pub fn accent_style(t: &Theme) -> cosmic::iced::widget::text::Style {
    cosmic::iced::widget::text::Style {
        color: Some(to_color(t.cosmic().accent_text_color())),
        ..Default::default()
    }
}

#[must_use]
pub fn latency_style(ms: Option<f64>) -> TextStyleFn {
    match ms {
        Some(v) if v < 250.0 => ok_style,
        Some(v) if v < 700.0 => warn_style,
        Some(_) => err_style,
        None => muted_style,
    }
}

pub fn section_card<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    widget::container(content)
        .padding([8, 10])
        .width(Length::Fill)
        .class(theme::Container::Card)
        .into()
}

pub fn caption_styled<'a>(
    text: impl Into<Cow<'a, str>> + 'a,
    style: TextStyleFn,
) -> widget::Text<'a, Theme> {
    widget::text::caption(text).class(theme::Text::Custom(style))
}

pub fn caption_muted<'a>(text: impl Into<Cow<'a, str>> + 'a) -> widget::Text<'a, Theme> {
    caption_styled(text, muted_style)
}

pub fn pill_button<'a>(
    label: impl Into<Cow<'a, str>> + 'a,
    active: bool,
    pad: [u16; 2],
    msg: Message,
) -> Element<'a, Message> {
    let btn = if active {
        button::suggested(label)
    } else {
        button::standard(label)
    };
    btn.padding(pad).on_press(msg).into()
}
