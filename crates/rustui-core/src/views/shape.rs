use rustui_render::kurbo::{Circle as KCircle, Rect, RoundedRect, Size};
use rustui_render::peniko::Fill;

use crate::env::Foreground;
use crate::style::Color;
use crate::view::View;
use crate::widget::{BuildCx, LayoutCx, NodeId, PaintCx, Proposal, Widget};

/// Geometría de una forma básica.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShapeKind {
    Rectangle,
    RoundedRectangle(f64),
    Circle,
    Capsule,
}

/// Forma que ocupa todo el espacio propuesto. Se rellena con `.fill(color)` o,
/// por defecto, con el color de primer plano del environment.
pub struct Shape {
    kind: ShapeKind,
    fill: Option<Color>,
    stroke: Option<(Color, f64)>,
}

impl Shape {
    pub fn fill(mut self, color: Color) -> Self {
        self.fill = Some(color);
        self
    }

    /// Dibuja solo el contorno (sin relleno).
    pub fn stroke(mut self, color: Color, width: f64) -> Self {
        self.stroke = Some((color, width));
        self
    }
}

#[allow(non_snake_case)]
pub fn Rectangle() -> Shape {
    Shape {
        kind: ShapeKind::Rectangle,
        fill: None,
        stroke: None,
    }
}

#[allow(non_snake_case)]
pub fn RoundedRectangle(radius: f64) -> Shape {
    Shape {
        kind: ShapeKind::RoundedRectangle(radius),
        fill: None,
        stroke: None,
    }
}

#[allow(non_snake_case)]
pub fn Circle() -> Shape {
    Shape {
        kind: ShapeKind::Circle,
        fill: None,
        stroke: None,
    }
}

#[allow(non_snake_case)]
pub fn Capsule() -> Shape {
    Shape {
        kind: ShapeKind::Capsule,
        fill: None,
        stroke: None,
    }
}

impl View for Shape {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let fill = match (self.fill, self.stroke) {
            (Some(c), _) => Some(c),
            (None, Some(_)) => None,
            (None, None) => Some(cx.env().get::<Foreground>().0),
        };
        cx.add(
            ShapeWidget {
                kind: self.kind,
                fill,
                stroke: self.stroke,
            },
            vec![],
        )
    }
}

pub(crate) struct ShapeWidget {
    pub(crate) kind: ShapeKind,
    pub(crate) fill: Option<Color>,
    pub(crate) stroke: Option<(Color, f64)>,
}

impl ShapeWidget {
    pub(crate) fn paint_shape(&self, cx: &mut PaintCx, rect: Rect, fill: Option<Color>) {
        let fill = fill.map(|c| c.resolve(cx.theme));
        let stroke = self.stroke.map(|(c, w)| (c.resolve(cx.theme), w));
        let t = cx.transform;
        let scene = &mut *cx.scene;
        macro_rules! draw {
            ($shape:expr) => {{
                let shape = $shape;
                if let Some(c) = fill {
                    scene.fill(Fill::NonZero, t, c, None, &shape);
                }
                if let Some((c, w)) = stroke {
                    scene.stroke(&rustui_render::kurbo::Stroke::new(w), t, c, None, &shape);
                }
            }};
        }
        match self.kind {
            ShapeKind::Rectangle => draw!(rect),
            ShapeKind::RoundedRectangle(r) => draw!(RoundedRect::from_rect(rect, r)),
            ShapeKind::Capsule => {
                draw!(RoundedRect::from_rect(
                    rect,
                    rect.width().min(rect.height()) / 2.0
                ))
            }
            ShapeKind::Circle => {
                draw!(KCircle::new(
                    rect.center(),
                    rect.width().min(rect.height()) / 2.0
                ))
            }
        }
    }
}

impl Widget for ShapeWidget {
    fn measure(&mut self, _cx: &mut LayoutCx, proposal: Proposal) -> Size {
        // Como en SwiftUI: sin propuesta, una forma mide 10×10.
        proposal.replacing_unspecified(10.0)
    }

    fn paint(&mut self, cx: &mut PaintCx, rect: Rect) {
        self.paint_shape(cx, rect, self.fill);
    }
}
