//! [`ScrollView`]: muestra contenido más grande que el espacio disponible.

use rustui_render::kurbo::{Point, Rect, RoundedRect, Size, Vec2};
use rustui_render::peniko::Fill;

use crate::view::{View, ViewSeq};
use crate::views::stack::{HStack, VStack};
use crate::widget::{
    Axis, BuildCx, EventCx, LayoutCx, NodeId, PaintCx, PointerEvent, PointerKind, Proposal, Widget,
};

/// Contenedor desplazable. Como en SwiftUI, sus vistas se apilan en un `VStack`
/// (o `HStack` si es horizontal) y el contenedor ocupa todo el espacio que se le ofrece.
///
/// ```ignore
/// ScrollView::new(ForEach::new(move || filas.get(), |f| f.id, fila))
/// ```
pub struct ScrollView<C> {
    content: C,
    axis: Axis,
    spacing: f64,
}

impl<C: ViewSeq> ScrollView<C> {
    /// Desplazamiento vertical.
    pub fn new(content: C) -> Self {
        Self {
            content,
            axis: Axis::Vertical,
            spacing: 8.0,
        }
    }

    /// Desplazamiento horizontal.
    pub fn horizontal(content: C) -> Self {
        Self {
            axis: Axis::Horizontal,
            ..Self::new(content)
        }
    }

    /// Separación entre las vistas del contenido.
    pub fn spacing(mut self, spacing: f64) -> Self {
        self.spacing = spacing;
        self
    }
}

impl<C: ViewSeq> View for ScrollView<C> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let content = match self.axis {
            Axis::Vertical => VStack::new(self.content).spacing(self.spacing).build(cx),
            Axis::Horizontal => HStack::new(self.content).spacing(self.spacing).build(cx),
        };
        cx.add(
            ScrollWidget {
                axis: self.axis,
                offset: 0.0,
                content: Size::ZERO,
                viewport: Rect::ZERO,
                drag: None,
            },
            vec![content],
        )
    }
}

pub struct ScrollWidget {
    axis: Axis,
    /// Desplazamiento actual a lo largo del eje (0 = inicio).
    offset: f64,
    content: Size,
    viewport: Rect,
    /// Arrastre del indicador: (posición inicial del puntero, offset inicial).
    drag: Option<(f64, f64)>,
}

const BAR_THICKNESS: f64 = 6.0;
const BAR_MARGIN: f64 = 3.0;
const BAR_MIN_LENGTH: f64 = 28.0;

impl ScrollWidget {
    pub fn offset(&self) -> f64 {
        self.offset
    }

    fn viewport_len(&self) -> f64 {
        self.axis.of(self.viewport.size())
    }

    fn max_offset(&self) -> f64 {
        (self.axis.of(self.content) - self.viewport_len()).max(0.0)
    }

    fn set_offset(&mut self, offset: f64) -> bool {
        let o = offset.clamp(0.0, self.max_offset());
        let changed = (o - self.offset).abs() > f64::EPSILON;
        self.offset = o;
        changed
    }

    fn content_proposal(&self, viewport: Proposal) -> Proposal {
        // A lo largo del eje de scroll el contenido mide su tamaño ideal.
        viewport.with(self.axis, None)
    }

    /// Rectángulo del indicador, si el contenido no cabe.
    fn thumb(&self) -> Option<Rect> {
        let len = self.viewport_len();
        let total = self.axis.of(self.content);
        if total <= len + 0.5 || len <= 0.0 {
            return None;
        }
        let track = len - 2.0 * BAR_MARGIN;
        let thumb = (track * len / total).max(BAR_MIN_LENGTH).min(track);
        let pos = BAR_MARGIN + (track - thumb) * (self.offset / self.max_offset());
        let v = self.viewport;
        Some(match self.axis {
            Axis::Vertical => Rect::new(
                v.x1 - BAR_MARGIN - BAR_THICKNESS,
                v.y0 + pos,
                v.x1 - BAR_MARGIN,
                v.y0 + pos + thumb,
            ),
            Axis::Horizontal => Rect::new(
                v.x0 + pos,
                v.y1 - BAR_MARGIN - BAR_THICKNESS,
                v.x0 + pos + thumb,
                v.y1 - BAR_MARGIN,
            ),
        })
    }

    fn along(&self, p: Point) -> f64 {
        match self.axis {
            Axis::Vertical => p.y,
            Axis::Horizontal => p.x,
        }
    }
}

impl Widget for ScrollWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.set_child_axis(None);
        let content = cx.measure_child(0, self.content_proposal(proposal));
        Size::new(
            proposal.width.unwrap_or(content.width),
            proposal.height.unwrap_or(content.height),
        )
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        cx.set_child_axis(None);
        cx.set_child_visible(Some(rect));
        self.viewport = rect;
        let content = cx.measure_child(0, self.content_proposal(rect.size().into()));
        self.content = content;
        self.set_offset(self.offset); // re-acota si el contenido cambió de tamaño
        let origin = match self.axis {
            Axis::Vertical => Point::new(
                rect.x0 + (rect.width() - content.width) / 2.0,
                rect.y0 - self.offset,
            ),
            Axis::Horizontal => Point::new(
                rect.x0 - self.offset,
                rect.y0 + (rect.height() - content.height) / 2.0,
            ),
        };
        cx.place_child(0, Rect::from_origin_size(origin, content));
    }

    fn clips_children(&self) -> bool {
        true
    }

    fn paint_over(&mut self, cx: &mut PaintCx, _rect: Rect) {
        if let Some(thumb) = self.thumb() {
            let alpha = if self.drag.is_some() || cx.is_hovered() {
                0.65
            } else {
                0.4
            };
            let color = cx.theme.secondary.with_alpha(alpha);
            let shape = RoundedRect::from_rect(thumb, BAR_THICKNESS / 2.0);
            cx.scene
                .fill(Fill::NonZero, cx.transform, color, None, &shape);
        }
    }

    fn on_scroll(&mut self, cx: &mut EventCx, delta: Vec2) -> bool {
        let d = match self.axis {
            Axis::Vertical => delta.y,
            Axis::Horizontal => {
                // Con rueda vertical también se desplaza el contenido horizontal.
                if delta.x != 0.0 { delta.x } else { delta.y }
            }
        };
        if self.set_offset(self.offset - d) {
            cx.request_layout();
            true
        } else {
            false
        }
    }

    fn reveal(&mut self, target: Rect, rect: Rect) -> bool {
        let (t0, t1, v0, v1) = match self.axis {
            Axis::Vertical => (target.y0, target.y1, rect.y0, rect.y1),
            Axis::Horizontal => (target.x0, target.x1, rect.x0, rect.x1),
        };
        const MARGIN: f64 = 8.0;
        let delta = if t0 < v0 {
            t0 - v0 - MARGIN
        } else if t1 > v1 {
            (t1 - v1 + MARGIN).min(t0 - v0)
        } else {
            return false;
        };
        self.set_offset(self.offset + delta)
    }

    fn wants_pointer(&self) -> bool {
        true
    }

    fn claims_point(&self, p: Point) -> bool {
        self.thumb()
            .is_some_and(|t| t.inflate(4.0, 4.0).contains(p))
    }

    fn on_pointer(&mut self, cx: &mut EventCx, event: &PointerEvent) {
        match event.kind {
            PointerKind::Down => {
                if let Some(thumb) = self.thumb() {
                    // Zona de agarre un poco más ancha que el indicador.
                    if thumb.inflate(4.0, 4.0).contains(event.pos) {
                        self.drag = Some((self.along(event.pos), self.offset));
                        cx.request_paint();
                    }
                }
            }
            PointerKind::Move => {
                if let (Some((start, offset0)), Some(thumb)) = (self.drag, self.thumb()) {
                    let track = self.viewport_len() - 2.0 * BAR_MARGIN;
                    let free = (track - self.axis.of(thumb.size())).max(1.0);
                    let moved = self.along(event.pos) - start;
                    if self.set_offset(offset0 + moved * self.max_offset() / free) {
                        cx.request_layout();
                    }
                }
            }
            PointerKind::Up => {
                if self.drag.take().is_some() {
                    cx.request_paint();
                }
            }
        }
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::ScrollView)
    }

    fn a11y_props(&self, node: &mut accesskit::Node) {
        match self.axis {
            Axis::Vertical => {
                node.set_scroll_y(self.offset);
                node.set_scroll_y_min(0.0);
                node.set_scroll_y_max(self.max_offset());
            }
            Axis::Horizontal => {
                node.set_scroll_x(self.offset);
                node.set_scroll_x_min(0.0);
                node.set_scroll_x_max(self.max_offset());
            }
        }
    }
}
