use std::rc::Rc;

use rustui_render::kurbo::{Rect, Size};

use crate::style::{Alignment, Insets};
use crate::view::View;
use crate::widget::{BuildCx, LayoutCx, NodeId, Proposal, Widget, align_in};

fn shrink(p: Option<f64>, by: f64) -> Option<f64> {
    p.map(|v| (v - by).max(0.0))
}

// ---------------------------------------------------------------------------
// padding

pub struct Padding<V> {
    content: V,
    insets: Insets,
}

impl<V> Padding<V> {
    pub(crate) fn new(content: V, insets: Insets) -> Self {
        Self { content, insets }
    }
}

impl<V: View> View for Padding<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        cx.add(PaddingWidget(self.insets), vec![child])
    }
}

pub(crate) struct PaddingWidget(pub(crate) Insets);

impl Widget for PaddingWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let i = self.0;
        let inner = Proposal::new(
            shrink(proposal.width, i.width()),
            shrink(proposal.height, i.height()),
        );
        let s = cx.measure_child(0, inner);
        Size::new(s.width + i.width(), s.height + i.height())
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        let i = self.0;
        let inner = Rect::new(
            rect.x0 + i.leading,
            rect.y0 + i.top,
            (rect.x1 - i.trailing).max(rect.x0 + i.leading),
            (rect.y1 - i.bottom).max(rect.y0 + i.top),
        );
        cx.place_child(0, inner);
    }
}

// ---------------------------------------------------------------------------
// frame

/// Marco fijo o flexible alrededor de una vista (equivalente a `.frame(...)` de SwiftUI).
pub struct Frame<V> {
    content: V,
    spec: FrameSpec,
}

#[derive(Clone, Copy, Default)]
struct FrameSpec {
    width: Option<f64>,
    height: Option<f64>,
    min_width: Option<f64>,
    max_width: Option<f64>,
    min_height: Option<f64>,
    max_height: Option<f64>,
    alignment: Alignment,
}

impl<V> Frame<V> {
    pub(crate) fn new(content: V) -> Self {
        Self {
            content,
            spec: FrameSpec::default(),
        }
    }
    pub fn width(mut self, v: impl Into<f64>) -> Self {
        self.spec.width = Some(v.into());
        self
    }
    pub fn height(mut self, v: impl Into<f64>) -> Self {
        self.spec.height = Some(v.into());
        self
    }
    pub fn size(self, w: impl Into<f64>, h: impl Into<f64>) -> Self {
        self.width(w).height(h)
    }
    pub fn min_width(mut self, v: impl Into<f64>) -> Self {
        self.spec.min_width = Some(v.into());
        self
    }
    pub fn max_width(mut self, v: impl Into<f64>) -> Self {
        self.spec.max_width = Some(v.into());
        self
    }
    pub fn min_height(mut self, v: impl Into<f64>) -> Self {
        self.spec.min_height = Some(v.into());
        self
    }
    pub fn max_height(mut self, v: impl Into<f64>) -> Self {
        self.spec.max_height = Some(v.into());
        self
    }
    pub fn alignment(mut self, a: Alignment) -> Self {
        self.spec.alignment = a;
        self
    }
}

impl<V: View> View for Frame<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        cx.add(
            FrameWidget {
                spec: self.spec,
                child_size: Size::ZERO,
            },
            vec![child],
        )
    }
}

struct FrameWidget {
    spec: FrameSpec,
    child_size: Size,
}

/// Resuelve una dimensión del marco.
/// - fija: siempre ese valor;
/// - flexible: la propuesta (o el tamaño del hijo si no hay) acotada a [min, max];
/// - sin restricciones: el tamaño del hijo.
fn resolve_dim(
    fixed: Option<f64>,
    min: Option<f64>,
    max: Option<f64>,
    proposal: Option<f64>,
    child: f64,
) -> f64 {
    if let Some(f) = fixed {
        return f;
    }
    if min.is_none() && max.is_none() {
        return child;
    }
    let upper = max.unwrap_or_else(|| child.max(min.unwrap_or(0.0)));
    let lower = min.unwrap_or_else(|| child.min(upper)).min(upper);
    proposal.unwrap_or(child).clamp(lower, upper)
}

fn child_dim(
    fixed: Option<f64>,
    min: Option<f64>,
    max: Option<f64>,
    proposal: Option<f64>,
) -> Option<f64> {
    if fixed.is_some() {
        return fixed;
    }
    proposal.map(|p| {
        let mut p = p;
        if let Some(mx) = max {
            p = p.min(mx);
        }
        if let Some(mn) = min {
            p = p.max(mn);
        }
        p
    })
}

impl FrameWidget {
    fn child_proposal(&self, proposal: Proposal) -> Proposal {
        let s = &self.spec;
        Proposal::new(
            child_dim(s.width, s.min_width, s.max_width, proposal.width),
            child_dim(s.height, s.min_height, s.max_height, proposal.height),
        )
    }
}

impl Widget for FrameWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let child = cx.measure_child(0, self.child_proposal(proposal));
        self.child_size = child;
        let s = &self.spec;
        Size::new(
            resolve_dim(
                s.width,
                s.min_width,
                s.max_width,
                proposal.width,
                child.width,
            ),
            resolve_dim(
                s.height,
                s.min_height,
                s.max_height,
                proposal.height,
                child.height,
            ),
        )
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        let child = cx.measure_child(0, self.child_proposal(rect.size().into()));
        let a = self.spec.alignment;
        cx.place_child(
            0,
            align_in(rect, child, a.horizontal.factor(), a.vertical.factor()),
        );
    }
}

// ---------------------------------------------------------------------------
// background / overlay

/// Dos vistas superpuestas donde una de ellas (la "principal") define el tamaño.
/// Los hijos se pintan en orden: `first` debajo, `second` encima.
pub struct Background<A, B> {
    first: A,
    second: B,
    /// `false`: el principal es `second` (background); `true`: es `first` (overlay).
    primary_is_first: bool,
}

impl<A, B> Background<A, B> {
    pub(crate) fn new(first: A, second: B, primary_is_first: bool) -> Self {
        Self {
            first,
            second,
            primary_is_first,
        }
    }
}

impl<A: View, B: View> View for Background<A, B> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let a = self.first.build(cx);
        let b = self.second.build(cx);
        let primary = if self.primary_is_first { 0 } else { 1 };
        cx.add(BackgroundWidget { primary }, vec![a, b])
    }
}

struct BackgroundWidget {
    primary: usize,
}

impl Widget for BackgroundWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.measure_child(self.primary, proposal)
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        let secondary = 1 - self.primary;
        cx.place_child(self.primary, rect);
        let s = cx.measure_child(secondary, rect.size().into());
        cx.place_child(secondary, align_in(rect, s, 0.5, 0.5));
    }
}

// ---------------------------------------------------------------------------
// on_tap

pub struct OnTap<V> {
    content: V,
    action: Rc<dyn Fn()>,
}

impl<V> OnTap<V> {
    pub(crate) fn new(content: V, action: Rc<dyn Fn()>) -> Self {
        Self { content, action }
    }
}

impl<V: View> View for OnTap<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        cx.add(OnTapWidget(self.action), vec![child])
    }
}

struct OnTapWidget(Rc<dyn Fn()>);

impl Widget for OnTapWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.measure_child(0, proposal)
    }

    fn tap_action(&self) -> Option<Rc<dyn Fn()>> {
        Some(self.0.clone())
    }
}

/// Ver [`crate::ViewExt::color_scheme`].
pub struct ColorSchemed<V> {
    pub(crate) content: V,
    pub(crate) scheme: crate::style::ColorScheme,
}

impl<V: View> View for ColorSchemed<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        cx.add(
            ColorSchemeWidget(crate::style::Theme::for_scheme(self.scheme)),
            vec![child],
        )
    }
}

struct ColorSchemeWidget(crate::style::Theme);

impl Widget for ColorSchemeWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.measure_child(0, proposal)
    }

    fn theme(&self) -> Option<crate::style::Theme> {
        Some(self.0.clone())
    }

    fn debug_name(&self) -> &'static str {
        "ColorScheme"
    }
}

/// Ver [`crate::ViewExt::fixed_size`].
pub struct FixedSize<V> {
    pub(crate) content: V,
}

impl<V: View> View for FixedSize<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        cx.add(FixedSizeWidget, vec![child])
    }
}

struct FixedSizeWidget;

impl Widget for FixedSizeWidget {
    fn measure(&mut self, cx: &mut LayoutCx, _proposal: Proposal) -> Size {
        cx.measure_child(0, Proposal::new(None, None))
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        let ideal = cx.measure_child(0, Proposal::new(None, None));
        cx.place_child(0, align_in(rect, ideal, 0.5, 0.5));
    }

    fn debug_name(&self) -> &'static str {
        "FixedSize"
    }
}

#[cfg(test)]
mod tests {
    use super::resolve_dim;

    #[test]
    fn frame_dims() {
        let inf = f64::INFINITY;
        // max_width infinito ocupa la propuesta
        assert_eq!(resolve_dim(None, None, Some(inf), Some(400.0), 80.0), 400.0);
        // sin propuesta usa el ideal del hijo
        assert_eq!(resolve_dim(None, None, Some(inf), None, 80.0), 80.0);
        // min_width agranda
        assert_eq!(
            resolve_dim(None, Some(100.0), None, Some(400.0), 80.0),
            100.0
        );
        // max_width limita
        assert_eq!(resolve_dim(None, None, Some(50.0), Some(400.0), 80.0), 50.0);
        // fijo
        assert_eq!(resolve_dim(Some(30.0), None, None, Some(400.0), 80.0), 30.0);
    }
}
