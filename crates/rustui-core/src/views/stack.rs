use rustui_render::kurbo::{Point, Rect, Size};

use crate::style::{Alignment, HorizontalAlignment, VerticalAlignment};
use crate::view::{View, ViewSeq};
use crate::widget::{Axis, BuildCx, LayoutCx, NodeId, Proposal, Widget, align_in};

const DEFAULT_SPACING: f64 = 8.0;

/// Apila vistas verticalmente.
pub struct VStack<C> {
    content: C,
    spacing: f64,
    alignment: HorizontalAlignment,
}

/// Apila vistas horizontalmente.
pub struct HStack<C> {
    content: C,
    spacing: f64,
    alignment: VerticalAlignment,
}

impl<C: ViewSeq> VStack<C> {
    pub fn new(content: C) -> Self {
        Self {
            content,
            spacing: DEFAULT_SPACING,
            alignment: HorizontalAlignment::Center,
        }
    }
    pub fn spacing(mut self, spacing: f64) -> Self {
        self.spacing = spacing;
        self
    }
    pub fn alignment(mut self, alignment: HorizontalAlignment) -> Self {
        self.alignment = alignment;
        self
    }
}

impl<C: ViewSeq> HStack<C> {
    pub fn new(content: C) -> Self {
        Self {
            content,
            spacing: DEFAULT_SPACING,
            alignment: VerticalAlignment::Center,
        }
    }
    pub fn spacing(mut self, spacing: f64) -> Self {
        self.spacing = spacing;
        self
    }
    pub fn alignment(mut self, alignment: VerticalAlignment) -> Self {
        self.alignment = alignment;
        self
    }
}

impl<C: ViewSeq> View for VStack<C> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let mut children = Vec::new();
        self.content.build_seq(cx, &mut children);
        let w = StackWidget::new(Axis::Vertical, self.spacing, self.alignment.factor());
        cx.add(w, children)
    }
}

impl<C: ViewSeq> View for HStack<C> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let mut children = Vec::new();
        self.content.build_seq(cx, &mut children);
        let w = StackWidget::new(Axis::Horizontal, self.spacing, self.alignment.factor());
        cx.add(w, children)
    }
}

/// Layout lineal al estilo SwiftUI: reparte el espacio empezando por los hijos menos
/// flexibles; los más flexibles (p. ej. `Spacer`) se quedan con lo que sobra.
pub struct StackWidget {
    axis: Axis,
    spacing: f64,
    cross_factor: f64,
    sizes: Vec<Size>,
}

impl StackWidget {
    fn new(axis: Axis, spacing: f64, cross_factor: f64) -> Self {
        Self {
            axis,
            spacing,
            cross_factor,
            sizes: Vec::new(),
        }
    }

    fn distribute(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let n = cx.child_count();
        let axis = self.axis;
        cx.set_child_axis(Some(axis));
        self.sizes = vec![Size::ZERO; n];
        if n == 0 {
            return Size::ZERO;
        }
        let spacing_total = self.spacing * (n - 1) as f64;
        let cross = proposal.get(axis.cross());

        match proposal.get(axis) {
            None => {
                for (i, size) in self.sizes.iter_mut().enumerate() {
                    *size = cx.measure_child(i, proposal.with(axis, None));
                }
            }
            Some(available) => {
                // Cada hijo recibe primero su tamaño mínimo; el espacio sobrante se reparte
                // empezando por los menos flexibles (flexibilidad = máximo - mínimo), de modo
                // que los más flexibles (p. ej. `Spacer`) se quedan con lo que sobra.
                let mut mins = vec![0.0; n];
                let mut order: Vec<(usize, f64)> = (0..n)
                    .map(|i| {
                        let min = cx.measure_child(i, proposal.with(axis, Some(0.0)));
                        let max = cx.measure_child(i, proposal.with(axis, Some(f64::INFINITY)));
                        mins[i] = axis.of(min);
                        (i, axis.of(max) - axis.of(min))
                    })
                    .collect();
                order.sort_by(|a, b| a.1.total_cmp(&b.1));

                let mut extra = (available - spacing_total - mins.iter().sum::<f64>()).max(0.0);
                let mut left = n as f64;
                for (i, _) in order {
                    let offer = mins[i] + extra / left;
                    let s = cx.measure_child(
                        i,
                        Proposal::new(None, None)
                            .with(axis, Some(offer))
                            .with(axis.cross(), cross),
                    );
                    extra = (extra - (axis.of(s) - mins[i]).max(0.0)).max(0.0);
                    left -= 1.0;
                    self.sizes[i] = s;
                }
            }
        }

        let main: f64 = self.sizes.iter().map(|s| axis.of(*s)).sum::<f64>() + spacing_total;
        let cross_size = self
            .sizes
            .iter()
            .map(|s| axis.cross().of(*s))
            .fold(0.0, f64::max);
        match axis {
            Axis::Horizontal => Size::new(main, cross_size),
            Axis::Vertical => Size::new(cross_size, main),
        }
    }
}

impl Widget for StackWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        self.distribute(cx, proposal)
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        self.distribute(cx, rect.size().into());
        let mut cursor = 0.0;
        for i in 0..self.sizes.len() {
            let s = self.sizes[i];
            let child = match self.axis {
                Axis::Vertical => {
                    let x = rect.x0 + (rect.width() - s.width) * self.cross_factor;
                    Rect::from_origin_size(Point::new(x, rect.y0 + cursor), s)
                }
                Axis::Horizontal => {
                    let y = rect.y0 + (rect.height() - s.height) * self.cross_factor;
                    Rect::from_origin_size(Point::new(rect.x0 + cursor, y), s)
                }
            };
            cx.place_child(i, child);
            cursor += self.axis.of(s) + self.spacing;
        }
    }
}

/// Superpone vistas, la última encima.
pub struct ZStack<C> {
    content: C,
    alignment: Alignment,
}

impl<C: ViewSeq> ZStack<C> {
    pub fn new(content: C) -> Self {
        Self {
            content,
            alignment: Alignment::CENTER,
        }
    }
    pub fn alignment(mut self, alignment: Alignment) -> Self {
        self.alignment = alignment;
        self
    }
}

impl<C: ViewSeq> View for ZStack<C> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let mut children = Vec::new();
        self.content.build_seq(cx, &mut children);
        cx.add(
            ZStackWidget {
                alignment: self.alignment,
                sizes: Vec::new(),
            },
            children,
        )
    }
}

struct ZStackWidget {
    alignment: Alignment,
    sizes: Vec<Size>,
}

impl Widget for ZStackWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.set_child_axis(None);
        self.sizes = (0..cx.child_count())
            .map(|i| cx.measure_child(i, proposal))
            .collect();
        self.sizes.iter().fold(Size::ZERO, |a, s| {
            Size::new(a.width.max(s.width), a.height.max(s.height))
        })
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        self.measure(cx, rect.size().into());
        for i in 0..self.sizes.len() {
            let r = align_in(
                rect,
                self.sizes[i],
                self.alignment.horizontal.factor(),
                self.alignment.vertical.factor(),
            );
            cx.place_child(i, r);
        }
    }
}

/// Espacio flexible que se expande a lo largo del eje del stack que lo contiene.
pub struct Spacer {
    min_length: f64,
}

impl Spacer {
    pub fn new() -> Self {
        Self {
            min_length: DEFAULT_SPACING,
        }
    }
    pub fn min_length(mut self, min: f64) -> Self {
        self.min_length = min;
        self
    }
}

impl Default for Spacer {
    fn default() -> Self {
        Self::new()
    }
}

impl View for Spacer {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        cx.add(
            SpacerWidget {
                min_length: self.min_length,
            },
            vec![],
        )
    }
}

struct SpacerWidget {
    min_length: f64,
}

impl Widget for SpacerWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let along = |p: Option<f64>| p.unwrap_or(self.min_length).max(self.min_length);
        match cx.parent_axis() {
            Some(Axis::Horizontal) => Size::new(along(proposal.width), 0.0),
            Some(Axis::Vertical) => Size::new(0.0, along(proposal.height)),
            None => Size::new(along(proposal.width), along(proposal.height)),
        }
    }
}

/// Línea separadora fina, perpendicular al stack que la contiene.
pub struct Divider;

impl View for Divider {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        cx.add(DividerWidget, vec![])
    }
}

pub struct DividerWidget;

impl Widget for DividerWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        match cx.parent_axis() {
            Some(Axis::Horizontal) => Size::new(1.0, proposal.height.unwrap_or(0.0)),
            _ => Size::new(proposal.width.unwrap_or(0.0), 1.0),
        }
    }

    fn paint(&mut self, cx: &mut crate::widget::PaintCx, rect: Rect) {
        let color = crate::style::Color::SEPARATOR.resolve(cx.theme);
        cx.scene.fill(
            rustui_render::peniko::Fill::NonZero,
            cx.transform,
            color,
            None,
            &rect,
        );
    }
}
