// SPDX-License-Identifier: GPL-3.0-only

use cosmic::iced::widget::canvas::{self, Frame, Geometry, Path, Stroke};
use cosmic::iced::{Color, Point, Rectangle, Renderer, mouse};
use cosmic::{Element, Theme};

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SparklineRole {
    Download,
    Upload,
}

/// Lightweight native `canvas` sparkline using semantic COSMIC theme colors.
#[derive(Debug, Clone)]
pub struct Sparkline {
    pub samples: Vec<u64>,
    pub role: SparklineRole,
}

impl Sparkline {
    #[must_use]
    pub fn new(samples: Vec<u64>, role: SparklineRole) -> Self {
        Self { samples, role }
    }

    pub fn view<'a, Message: 'a>(self, height: f32) -> Element<'a, Message> {
        canvas::Canvas::new(self)
            .width(cosmic::iced::Length::Fill)
            .height(cosmic::iced::Length::Fixed(height))
            .into()
    }
}

impl<Message> canvas::Program<Message, Theme, Renderer> for Sparkline {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry<Renderer>> {
        let mut frame = Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;
        if w <= 1.0 || h <= 1.0 {
            return vec![frame.into_geometry()];
        }

        let cosmic_theme = theme.cosmic();
        let raw = match self.role {
            SparklineRole::Download => cosmic_theme.accent_color(),
            SparklineRole::Upload => cosmic_theme.success_color(),
        };
        let color = Color::from_rgba(raw.red, raw.green, raw.blue, raw.alpha);

        let pad_top = 3.0;
        let pad_bottom = 2.0;
        let usable_h = (h - pad_top - pad_bottom).max(1.0);
        let base_y = h - pad_bottom;

        let baseline = Path::line(Point::new(0.0, base_y), Point::new(w, base_y));
        frame.stroke(
            &baseline,
            Stroke::default()
                .with_color(Color::from_rgba(color.r, color.g, color.b, 0.22))
                .with_width(1.0),
        );

        if self.samples.is_empty() {
            return vec![frame.into_geometry()];
        }

        let max_val = self.samples.iter().copied().max().unwrap_or(0).max(1024);
        #[allow(clippy::cast_precision_loss)]
        let max_f = max_val as f32;

        let points: Vec<Point> = if self.samples.len() == 1 {
            #[allow(clippy::cast_precision_loss)]
            let norm = (self.samples[0] as f32 / max_f).clamp(0.0, 1.0);
            let y = base_y - norm * usable_h;
            vec![Point::new(0.0, y), Point::new(w, y)]
        } else {
            #[allow(clippy::cast_precision_loss)]
            let denom = (self.samples.len() - 1) as f32;
            self.samples
                .iter()
                .enumerate()
                .map(|(i, &val)| {
                    #[allow(clippy::cast_precision_loss)]
                    let x = (i as f32 / denom) * w;
                    #[allow(clippy::cast_precision_loss)]
                    let norm = (val as f32 / max_f).clamp(0.0, 1.0);
                    let y = base_y - norm * usable_h;
                    Point::new(x, y)
                })
                .collect()
        };

        let area = Path::new(|builder| {
            builder.move_to(Point::new(points[0].x, base_y));
            for p in &points {
                builder.line_to(*p);
            }
            if let Some(last) = points.last() {
                builder.line_to(Point::new(last.x, base_y));
            }
            builder.close();
        });
        frame.fill(&area, Color::from_rgba(color.r, color.g, color.b, 0.18));

        let line = Path::new(|builder| {
            builder.move_to(points[0]);
            for p in &points[1..] {
                builder.line_to(*p);
            }
        });
        frame.stroke(&line, Stroke::default().with_color(color).with_width(1.75));

        vec![frame.into_geometry()]
    }
}
