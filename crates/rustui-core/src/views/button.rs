use std::rc::Rc;

use rustui_render::kurbo::{Rect, RoundedRect, Size};
use rustui_render::peniko::{self, Fill};

use crate::env::{CurrentFont, Foreground};
use crate::style::{Color, ColorScheme, Insets, mix};
use crate::view::View;
use crate::views::text::Text;
use crate::widget::{BuildCx, LayoutCx, NodeId, PaintCx, Proposal, Widget};

/// Estilo visual del botón.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum ButtonStyle {
    /// Relleno con el color de acento (por defecto).
    #[default]
    Prominent,
    /// Relleno suave, texto en color de acento.
    Bordered,
    /// Solo texto.
    Plain,
}

/// Botón que ejecuta una acción al hacer clic.
pub struct Button<L> {
    label: L,
    action: Rc<dyn Fn()>,
    style: ButtonStyle,
    tint: Option<Color>,
}

impl Button<Text> {
    /// Botón con una etiqueta de texto.
    pub fn new(title: impl crate::views::text::IntoText, action: impl Fn() + 'static) -> Self {
        Self {
            label: Text::new(title),
            action: Rc::new(action),
            style: ButtonStyle::default(),
            tint: None,
        }
    }
}

impl<L: View> Button<L> {
    /// Botón con cualquier vista como etiqueta.
    pub fn with_label(label: L, action: impl Fn() + 'static) -> Self {
        Self {
            label,
            action: Rc::new(action),
            style: ButtonStyle::default(),
            tint: None,
        }
    }

    pub fn style(mut self, style: ButtonStyle) -> Self {
        self.style = style;
        self
    }

    /// Color en lugar del de acento (p. ej. `Color::RED` para acciones destructivas).
    pub fn tint(mut self, color: Color) -> Self {
        self.tint = Some(color);
        self
    }
}

impl<L: View> View for Button<L> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let fg = match self.style {
            ButtonStyle::Prominent => Color::ON_ACCENT,
            ButtonStyle::Bordered | ButtonStyle::Plain => self.tint.unwrap_or(Color::ACCENT),
        };
        let label = self.label;
        let child = cx.with_env(
            |env| {
                env.set(Foreground(fg));
                let font = env.get::<CurrentFont>().0;
                env.set(CurrentFont(font.weight(font.weight.max(600.0))));
            },
            move |cx| label.build(cx),
        );
        let padding = match self.style {
            ButtonStyle::Plain => Insets::symmetric(2.0, 4.0),
            _ => Insets::symmetric(7.0, 14.0),
        };
        cx.add(
            ButtonWidget {
                action: self.action,
                style: self.style,
                padding,
                tint: self.tint,
            },
            vec![child],
        )
    }
}

struct ButtonWidget {
    action: Rc<dyn Fn()>,
    style: ButtonStyle,
    padding: Insets,
    tint: Option<Color>,
}

impl Widget for ButtonWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let p = self.padding;
        let inner = Proposal::new(
            proposal.width.map(|w| (w - p.width()).max(0.0)),
            proposal.height.map(|h| (h - p.height()).max(0.0)),
        );
        // La etiqueta mide su tamaño ideal: un botón no se estira solo.
        let s = cx.measure_child(0, inner);
        Size::new(s.width + p.width(), s.height + p.height())
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        let p = self.padding;
        let inner = Rect::new(
            rect.x0 + p.leading,
            rect.y0 + p.top,
            rect.x1 - p.trailing,
            rect.y1 - p.bottom,
        );
        let s = cx.measure_child(0, inner.size().into());
        cx.place_child(0, crate::widget::align_in(inner, s, 0.5, 0.5));
    }

    fn paint(&mut self, cx: &mut PaintCx, rect: Rect) {
        let theme = cx.theme;
        let dark = theme.scheme == ColorScheme::Dark;
        let base: Option<peniko::Color> = match self.style {
            ButtonStyle::Prominent => Some(self.tint.map_or(theme.accent, |t| t.resolve(theme))),
            ButtonStyle::Bordered => Some(theme.fill),
            ButtonStyle::Plain => None,
        };
        let (pressed, hovered) = (cx.is_pressed(), cx.is_hovered());
        let shade = if dark {
            peniko::Color::WHITE
        } else {
            peniko::Color::BLACK
        };
        let color = match base {
            Some(c) if pressed => Some(mix(c, shade, 0.2)),
            Some(c) if hovered => Some(mix(c, shade, 0.08)),
            Some(c) => Some(c),
            None if pressed => Some(mix(theme.background, shade, 0.12)),
            None if hovered => Some(mix(theme.background, shade, 0.05)),
            None => None,
        };
        if let Some(color) = color {
            let shape = RoundedRect::from_rect(rect, 8.0);
            cx.scene
                .fill(Fill::NonZero, cx.transform, color, None, &shape);
        }
    }

    fn tap_action(&self) -> Option<Rc<dyn Fn()>> {
        Some(self.action.clone())
    }

    fn focusable(&self) -> bool {
        true
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::Button)
    }
}
