use rustui_reactive::{Signal, effect};
use rustui_render::kurbo::{Affine, Rect, Size};
use rustui_render::{TextLayout, draw_text};

use crate::env::{CurrentFont, Foreground};
use crate::style::{Color, Font};
use crate::view::View;
use crate::widget::{BuildCx, LayoutCx, NodeId, PaintCx, Proposal, Widget};

/// Origen del contenido de un [`Text`]: fijo o reactivo.
pub enum TextSource {
    Static(String),
    Dynamic(Box<dyn Fn() -> String>),
}

/// Conversión a [`TextSource`]: `&str`, `String`, `Signal<String>` o un closure `Fn() -> String`.
pub trait IntoText {
    fn into_text(self) -> TextSource;
}

impl IntoText for &str {
    fn into_text(self) -> TextSource {
        TextSource::Static(self.to_owned())
    }
}

impl IntoText for String {
    fn into_text(self) -> TextSource {
        TextSource::Static(self)
    }
}

impl<F: Fn() -> String + 'static> IntoText for F {
    fn into_text(self) -> TextSource {
        TextSource::Dynamic(Box::new(self))
    }
}

impl IntoText for Signal<String> {
    fn into_text(self) -> TextSource {
        TextSource::Dynamic(Box::new(move || self.get()))
    }
}

/// Texto de una o varias líneas. Si el contenido es un closure, se actualiza solo
/// cuando cambian las señales que lee.
pub struct Text {
    source: TextSource,
    font: Option<Font>,
    color: Option<Color>,
}

impl Text {
    pub fn new(text: impl IntoText) -> Self {
        Self {
            source: text.into_text(),
            font: None,
            color: None,
        }
    }

    /// Fuente solo para este texto (sin afectar el environment).
    pub fn with_font(mut self, font: Font) -> Self {
        self.font = Some(font);
        self
    }

    /// Color solo para este texto.
    pub fn with_color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }
}

impl View for Text {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let font = self.font.unwrap_or_else(|| cx.env().get::<CurrentFont>().0);
        let color = self.color.unwrap_or_else(|| cx.env().get::<Foreground>().0);
        match self.source {
            TextSource::Static(s) => cx.add(TextWidget::new(s, font, color), vec![]),
            TextSource::Dynamic(f) => {
                let node = cx.add(TextWidget::new(String::new(), font, color), vec![]);
                let updater = cx.updater::<TextWidget>(node);
                effect(move || {
                    let s = f();
                    updater.update(move |w| w.set_text(s));
                });
                node
            }
        }
    }
}

pub struct TextWidget {
    text: String,
    font: Font,
    color: Color,
    layout: Option<TextLayout>,
    broken_at: Option<Option<f32>>,
}

impl TextWidget {
    fn new(text: String, font: Font, color: Color) -> Self {
        Self {
            text,
            font,
            color,
            layout: None,
            broken_at: None,
        }
    }

    pub fn set_text(&mut self, text: String) {
        if self.text != text {
            self.text = text;
            self.layout = None;
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    fn layout_for(&mut self, cx: &mut LayoutCx, width: Option<f64>) -> &TextLayout {
        let max = width.filter(|w| w.is_finite()).map(|w| w as f32);
        if self.layout.is_none() {
            self.layout = Some(cx.text.build(&self.text, self.font.size, self.font.weight));
            self.broken_at = None;
        }
        let layout = self.layout.as_mut().unwrap();
        if self.broken_at != Some(max) {
            layout.break_all_lines(max);
            self.broken_at = Some(max);
        }
        layout
    }
}

impl Widget for TextWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let layout = self.layout_for(cx, proposal.width);
        Size::new(layout.width().ceil() as f64, layout.height().ceil() as f64)
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        // Margen de medio punto para no re-cortar por errores de redondeo.
        self.layout_for(cx, Some(rect.width() + 0.5));
    }

    fn paint(&mut self, cx: &mut PaintCx, rect: Rect) {
        if let Some(layout) = &self.layout {
            let t = cx.transform * Affine::translate((rect.x0, rect.y0));
            draw_text(cx.scene, layout, t, self.color.resolve(cx.theme));
        }
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::Label)
    }

    fn a11y_props(&self, node: &mut accesskit::Node) {
        node.set_value(self.text.as_str());
    }
}
