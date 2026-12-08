//! Animaciones al estilo SwiftUI.
//!
//! - Explícitas: `with_animation(Animation::default(), || mostrar.set(true))` anima todos
//!   los cambios de layout que provoque ese cambio de estado.
//! - Implícitas: `.animation(a)` anima los cambios de layout de su subárbol cada vez que
//!   cambia el estado (no al hacer scroll ni al redimensionar la ventana).
//! - Transiciones: `.transition(t)` define cómo entra y sale una vista que aparece o
//!   desaparece (`when`, `ForEach`, `dyn_view`) durante un cambio animado.
//!
//! El layout siempre calcula los rectángulos finales; al pintar se usa un rectángulo
//! interpolado. Las vistas que salen se conservan como "fantasmas" (fuera del árbol: no
//! reciben eventos ni aparecen en la accesibilidad) hasta que termina su transición.

use std::cell::Cell;
use std::collections::HashMap;

use rustui_render::kurbo::{Affine, Rect, Size, Vec2};

use crate::ui::Ui;
use crate::view::View;
use crate::widget::{BuildCx, LayoutCx, NodeId, Proposal, Widget};

// ---------------------------------------------------------------------------------------
// Curvas

#[derive(Clone, Copy, Debug, PartialEq)]
enum Curve {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    /// Resorte sin velocidad inicial: `response` = periodo (s), `damping` = fracción de
    /// amortiguamiento (1 = crítico, < 1 rebota).
    Spring {
        response: f64,
        damping: f64,
    },
}

/// Cómo progresa un cambio en el tiempo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Animation {
    curve: Curve,
    duration: f64,
    delay: f64,
    speed: f64,
}

impl Default for Animation {
    /// Resorte suave sin rebote (el predeterminado de SwiftUI).
    fn default() -> Self {
        Self::smooth()
    }
}

impl Animation {
    fn timed(curve: Curve, duration: f64) -> Self {
        Self {
            curve,
            duration: duration.max(0.0),
            delay: 0.0,
            speed: 1.0,
        }
    }

    pub fn linear(duration: f64) -> Self {
        Self::timed(Curve::Linear, duration)
    }

    pub fn ease_in(duration: f64) -> Self {
        Self::timed(Curve::EaseIn, duration)
    }

    pub fn ease_out(duration: f64) -> Self {
        Self::timed(Curve::EaseOut, duration)
    }

    pub fn ease_in_out(duration: f64) -> Self {
        Self::timed(Curve::EaseInOut, duration)
    }

    /// Resorte. `response`: segundos de una oscilación; `damping`: 1 = sin rebote.
    pub fn spring(response: f64, damping: f64) -> Self {
        let response = response.max(0.01);
        let damping = damping.clamp(0.05, 1.0);
        let omega = std::f64::consts::TAU / response;
        // Tiempo hasta que la amplitud cae por debajo del 0.1 %.
        let settle = 1000f64.ln() / (damping * omega);
        Self::timed(Curve::Spring { response, damping }, settle)
    }

    /// Resorte sin rebote.
    pub fn smooth() -> Self {
        Self::spring(0.5, 1.0)
    }

    /// Resorte con un rebote ligero.
    pub fn snappy() -> Self {
        Self::spring(0.4, 0.85)
    }

    /// Resorte con rebote visible.
    pub fn bouncy() -> Self {
        Self::spring(0.5, 0.7)
    }

    /// Espera `seconds` antes de empezar.
    pub fn delay(mut self, seconds: f64) -> Self {
        self.delay = seconds.max(0.0);
        self
    }

    /// Multiplica la velocidad (2 = el doble de rápido).
    pub fn speed(mut self, factor: f64) -> Self {
        self.speed = factor.max(1e-3);
        self
    }

    /// Duración total en segundos (con retraso y velocidad).
    pub fn total_duration(&self) -> f64 {
        self.delay + self.duration / self.speed
    }

    /// Progreso tras `elapsed` segundos: 0 al empezar, 1 al terminar (un resorte puede
    /// pasarse de 1). Devuelve también si ya terminó.
    pub fn progress(&self, elapsed: f64) -> (f64, bool) {
        let t = ((elapsed - self.delay) * self.speed).max(0.0);
        if t >= self.duration {
            return (1.0, true);
        }
        let x = t / self.duration;
        let v = match self.curve {
            Curve::Linear => x,
            Curve::EaseIn => x * x * x,
            Curve::EaseOut => 1.0 - (1.0 - x).powi(3),
            Curve::EaseInOut => {
                if x < 0.5 {
                    4.0 * x * x * x
                } else {
                    1.0 - (-2.0 * x + 2.0).powi(3) / 2.0
                }
            }
            Curve::Spring { response, damping } => {
                let w = std::f64::consts::TAU / response;
                if damping >= 1.0 {
                    1.0 - (-w * t).exp() * (1.0 + w * t)
                } else {
                    let wd = w * (1.0 - damping * damping).sqrt();
                    let decay = (-damping * w * t).exp();
                    1.0 - decay * ((wd * t).cos() + damping * w / wd * (wd * t).sin())
                }
            }
        };
        (v, false)
    }
}

thread_local! {
    static PENDING: Cell<Option<Animation>> = const { Cell::new(None) };
    /// Número de modificadores `.animation` vivos (evita recorrer el árbol si no hay).
    static IMPLICIT: Cell<usize> = const { Cell::new(0) };
}

/// Ejecuta `f` y anima los cambios de layout que provoque (en el siguiente cuadro).
pub fn with_animation<R>(animation: Animation, f: impl FnOnce() -> R) -> R {
    let r = rustui_reactive::batch(f);
    PENDING.with(|p| p.set(Some(animation)));
    r
}

pub(crate) fn take_pending() -> Option<Animation> {
    PENDING.with(|p| p.take())
}

// ---------------------------------------------------------------------------------------
// Transiciones

/// Lado de un contenedor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Top,
    Bottom,
    Leading,
    Trailing,
}

/// Estado "fuera de pantalla" de una vista que entra o sale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Effect {
    opacity: bool,
    scale: Option<f64>,
    offset: Vec2,
    edge: Option<Edge>,
}

impl Effect {
    fn combined(self, o: Effect) -> Effect {
        Effect {
            opacity: self.opacity || o.opacity,
            scale: match (self.scale, o.scale) {
                (Some(a), Some(b)) => Some(a * b),
                (a, b) => a.or(b),
            },
            offset: self.offset + o.offset,
            edge: o.edge.or(self.edge),
        }
    }

    /// Opacidad y transformación para `p` (0 = fuera, 1 = en su sitio) sobre `rect`.
    fn at(&self, p: f64, rect: Rect) -> (f32, Affine) {
        let q = 1.0 - p;
        let alpha = if self.opacity { p.clamp(0.0, 1.0) } else { 1.0 };
        let mut off = self.offset * q;
        if let Some(edge) = self.edge {
            off += match edge {
                Edge::Top => Vec2::new(0.0, -rect.height()),
                Edge::Bottom => Vec2::new(0.0, rect.height()),
                Edge::Leading => Vec2::new(-rect.width(), 0.0),
                Edge::Trailing => Vec2::new(rect.width(), 0.0),
            } * q;
        }
        let mut t = Affine::translate(off);
        if let Some(s) = self.scale {
            let k = s + (1.0 - s) * p;
            let c = rect.center().to_vec2();
            t = t * Affine::translate(c) * Affine::scale(k) * Affine::translate(-c);
        }
        (alpha as f32, t)
    }
}

/// Cómo entra y sale una vista (ver [`crate::ViewExt::transition`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transition {
    insertion: Effect,
    removal: Effect,
}

impl Transition {
    fn symmetric(e: Effect) -> Self {
        Self {
            insertion: e,
            removal: e,
        }
    }

    /// Aparece y desaparece en su sitio, sin efecto (pero sí espera a la animación).
    pub fn identity() -> Self {
        Self::symmetric(Effect::default())
    }

    /// Fundido.
    pub fn opacity() -> Self {
        Self::symmetric(Effect {
            opacity: true,
            ..Default::default()
        })
    }

    /// Crece desde (y se encoge hasta) `factor` de su tamaño, con fundido.
    pub fn scale(factor: f64) -> Self {
        Self::symmetric(Effect {
            opacity: true,
            scale: Some(factor),
            ..Default::default()
        })
    }

    /// Desplazada `(dx, dy)` fuera de su sitio.
    pub fn offset(dx: f64, dy: f64) -> Self {
        Self::symmetric(Effect {
            offset: Vec2::new(dx, dy),
            ..Default::default()
        })
    }

    /// Entra y sale por `edge`, desplazándose su propio tamaño.
    pub fn move_edge(edge: Edge) -> Self {
        Self::symmetric(Effect {
            edge: Some(edge),
            ..Default::default()
        })
    }

    /// Entra por el borde inicial y sale por el final.
    pub fn slide() -> Self {
        Self::asymmetric(
            Self::move_edge(Edge::Leading),
            Self::move_edge(Edge::Trailing),
        )
    }

    /// Una transición para entrar y otra para salir.
    pub fn asymmetric(insertion: Transition, removal: Transition) -> Self {
        Self {
            insertion: insertion.insertion,
            removal: removal.removal,
        }
    }

    /// Aplica ambas transiciones a la vez.
    pub fn combined(self, other: Transition) -> Self {
        Self {
            insertion: self.insertion.combined(other.insertion),
            removal: self.removal.combined(other.removal),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Vistas modificadoras

/// Ver [`crate::ViewExt::animation`].
pub struct Animated<V> {
    pub(crate) content: V,
    pub(crate) animation: Animation,
}

impl<V: View> View for Animated<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        IMPLICIT.with(|c| c.set(c.get() + 1));
        cx.add(ModifierWidget::Animation(self.animation), vec![child])
    }
}

/// Ver [`crate::ViewExt::transition`].
pub struct Transitioned<V> {
    pub(crate) content: V,
    pub(crate) transition: Transition,
}

impl<V: View> View for Transitioned<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        cx.add(ModifierWidget::Transition(self.transition), vec![child])
    }
}

enum ModifierWidget {
    Animation(Animation),
    Transition(Transition),
}

impl Drop for ModifierWidget {
    fn drop(&mut self) {
        if let ModifierWidget::Animation(_) = self {
            IMPLICIT.with(|c| c.set(c.get().saturating_sub(1)));
        }
    }
}

impl Widget for ModifierWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.measure_child(0, proposal)
    }

    fn animation(&self) -> Option<Animation> {
        match self {
            ModifierWidget::Animation(a) => Some(*a),
            ModifierWidget::Transition(_) => None,
        }
    }

    fn transition(&self) -> Option<Transition> {
        match self {
            ModifierWidget::Transition(t) => Some(*t),
            ModifierWidget::Animation(_) => None,
        }
    }

    fn debug_name(&self) -> &'static str {
        match self {
            ModifierWidget::Animation(_) => "Animation",
            ModifierWidget::Transition(_) => "Transition",
        }
    }
}

// ---------------------------------------------------------------------------------------
// Estado de animación dentro de `Ui`

struct Motion {
    from: Rect,
    to: Rect,
    start: f64,
    animation: Animation,
}

struct Appear {
    effect: Effect,
    start: f64,
    animation: Animation,
}

struct Ghost {
    node: NodeId,
    parent: NodeId,
    effect: Effect,
    start: f64,
    animation: Animation,
}

/// Lo que se sabía de un nodo antes del cambio.
struct Before {
    shown: Rect,
    parent: Option<NodeId>,
    animation: Option<Animation>,
    children: Vec<NodeId>,
    kind: std::any::TypeId,
}

/// Contexto de animación de una llamada a [`Ui::update`].
struct Pass {
    explicit: Option<Animation>,
    implicit: bool,
    before: HashMap<NodeId, Before>,
}

#[derive(Default)]
pub(crate) struct Animator {
    now: f64,
    motions: HashMap<NodeId, Motion>,
    appearing: HashMap<NodeId, Appear>,
    ghosts: Vec<Ghost>,
    /// El próximo `update` viene de scroll o de redimensionar: no anima implícitamente.
    pub(crate) suppress: bool,
    pass: Option<Pass>,
}

impl Animator {
    pub(crate) fn now(&self) -> f64 {
        self.now
    }

    pub(crate) fn is_active(&self) -> bool {
        !self.motions.is_empty() || !self.appearing.is_empty() || !self.ghosts.is_empty()
    }

    fn shown(&self, id: NodeId, rect: Rect) -> Rect {
        match self.motions.get(&id) {
            Some(m) => {
                let (p, _) = m.animation.progress(self.now - m.start);
                lerp_rect(m.from, m.to, p)
            }
            None => rect,
        }
    }
}

fn kind_of(w: Option<&dyn Widget>) -> std::any::TypeId {
    match w {
        Some(w) => (w as &dyn std::any::Any).type_id(),
        None => std::any::TypeId::of::<()>(),
    }
}

fn lerp_rect(a: Rect, b: Rect, t: f64) -> Rect {
    Rect::new(
        a.x0 + (b.x0 - a.x0) * t,
        a.y0 + (b.y0 - a.y0) * t,
        a.x1 + (b.x1 - a.x1) * t,
        a.y1 + (b.y1 - a.y1) * t,
    )
}

/// Estado de pintado de un nodo animado.
pub(crate) struct PaintState {
    pub(crate) rect: Rect,
    /// Opacidad y transformación extra si el nodo está entrando o saliendo.
    pub(crate) layer: Option<(f32, Affine)>,
}

impl Ui {
    /// Fija el reloj de animación (segundos desde cualquier origen fijo).
    pub fn set_time(&mut self, seconds: f64) {
        self.animator.now = seconds;
        if self.animator.is_active() {
            self.needs_paint = true;
        }
    }

    /// Avanza el reloj de animación (útil en pruebas).
    pub fn advance_time(&mut self, seconds: f64) {
        let now = self.animator.now + seconds;
        self.set_time(now);
    }

    /// Hay animaciones en curso (la plataforma debe seguir pidiendo cuadros).
    pub fn is_animating(&self) -> bool {
        self.animator.is_active()
    }

    /// Rectángulo con el que se está pintando `id` ahora mismo (interpolado si se anima).
    pub fn shown_rect_of(&self, id: NodeId) -> Rect {
        self.animator.shown(id, self.tree.node(id).rect)
    }

    /// Al empezar `update`: quita animaciones terminadas y decide si este cambio se anima.
    pub(crate) fn begin_animation_pass(&mut self) {
        self.finish_animations();
        let explicit = take_pending();
        let implicit = !self.animator.suppress
            && !self.updates.borrow().is_empty()
            && IMPLICIT.with(|c| c.get()) > 0;
        self.animator.suppress = false;
        if explicit.is_none() && !implicit {
            return;
        }
        let mut before = HashMap::new();
        self.snapshot(self.window_root, None, explicit, implicit, &mut before);
        self.animator.pass = Some(Pass {
            explicit,
            implicit,
            before,
        });
    }

    fn snapshot(
        &self,
        id: NodeId,
        parent: Option<NodeId>,
        inherited: Option<Animation>,
        implicit: bool,
        out: &mut HashMap<NodeId, Before>,
    ) {
        let node = self.tree.node(id);
        let own = node.widget.as_deref().and_then(|w| w.animation());
        let animation = if implicit {
            own.or(inherited)
        } else {
            inherited
        };
        out.insert(
            id,
            Before {
                shown: self.animator.shown(id, node.rect),
                parent,
                animation,
                children: node.children.clone(),
                kind: kind_of(node.widget.as_deref()),
            },
        );
        for &c in &node.children {
            self.snapshot(c, Some(id), animation, implicit, out);
        }
    }

    /// Durante la aplicación de actualizaciones, los nodos eliminados se apartan en vez de
    /// destruirse (por si deben salir con una transición).
    pub(crate) fn retain_removals(&mut self) {
        if self.animator.pass.is_some() {
            self.tree.retained = Some(Vec::new());
        }
    }

    /// Decide qué nodos apartados salen con transición y destruye el resto.
    pub(crate) fn settle_removals(&mut self) {
        let Some(removed) = self.tree.retained.take() else {
            return;
        };
        let pass = self.animator.pass.as_ref().expect("pase de animación");
        let mut ghosts = Vec::new();
        let mut destroy = Vec::new();
        for id in removed {
            if !self.tree.contains(id) || destroy.contains(&id) {
                continue;
            }
            let transition = self
                .tree
                .node(id)
                .widget
                .as_deref()
                .and_then(|w| w.transition());
            let ghost = match (transition, pass.before.get(&id)) {
                (Some(t), Some(b)) => b
                    .parent
                    .filter(|&p| self.tree.contains(p))
                    .zip(b.animation)
                    .map(|(parent, animation)| Ghost {
                        node: id,
                        parent,
                        effect: t.removal,
                        start: self.animator.now,
                        animation,
                    }),
                _ => None,
            };
            match ghost {
                Some(g) => ghosts.push(g),
                None => destroy.push(id),
            }
        }
        for id in destroy {
            self.tree.remove(id);
        }
        for g in ghosts {
            // Un fantasma no recibe eventos.
            let ids = self.subtree(g.node);
            for slot in [
                &mut self.hovered,
                &mut self.pressed,
                &mut self.captured,
                &mut self.focused,
            ] {
                if slot.is_some_and(|s| ids.contains(&s)) {
                    *slot = None;
                }
            }
            // Conserva su posición en pantalla congelada.
            for id in ids {
                let r = self.animator.shown(id, self.tree.node(id).rect);
                self.tree.node_mut(id).rect = r;
                self.animator.motions.remove(&id);
            }
            self.animator.ghosts.push(g);
        }
    }

    fn subtree(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = vec![id];
        let mut i = 0;
        while i < out.len() {
            out.extend(self.tree.node(out[i]).children.iter().copied());
            i += 1;
        }
        out
    }

    /// Tras el layout: crea las animaciones de movimiento y de entrada.
    pub(crate) fn end_animation_pass(&mut self) {
        let Some(pass) = self.animator.pass.take() else {
            return;
        };
        self.diff(self.window_root, None, pass.explicit, &pass);
        if self.animator.is_active() {
            self.needs_paint = true;
        }
    }

    /// `old`: nodo que este reemplaza (misma posición en el padre y mismo tipo), si este
    /// nodo es nuevo. Así una vista reconstruida (p. ej. por `dyn_view`) conserva su
    /// identidad y se anima desde donde estaba la anterior.
    fn diff(&mut self, id: NodeId, old: Option<NodeId>, inherited: Option<Animation>, pass: &Pass) {
        let node = self.tree.node(id);
        let (own, transition) = node
            .widget
            .as_deref()
            .map_or((None, None), |w| (w.animation(), w.transition()));
        let animation = if pass.implicit {
            own.or(inherited)
        } else {
            inherited
        };
        let rect = node.rect;
        let now = self.animator.now;
        let kind = kind_of(node.widget.as_deref());
        let attached_before = pass.before.contains_key(&id);
        let before = if attached_before {
            Some(id)
        } else {
            // Una vista con transición propia entra como nueva.
            old.filter(|o| transition.is_none() && pass.before[o].kind == kind)
        };
        match before.map(|b| &pass.before[&b]) {
            Some(b) if b.shown != rect || self.animator.motions.contains_key(&id) => {
                match animation {
                    Some(a) if b.shown != rect => {
                        self.animator.motions.insert(
                            id,
                            Motion {
                                from: b.shown,
                                to: rect,
                                start: now,
                                animation: a,
                            },
                        );
                    }
                    _ => {
                        // Cambió sin animación (o volvió a su sitio): salta al final.
                        if self.animator.motions.get(&id).is_some_and(|m| m.to != rect) {
                            self.animator.motions.remove(&id);
                        }
                    }
                }
            }
            Some(_) => {}
            None if attached_before => {}
            None => {
                if let (Some(t), Some(a)) = (transition, animation) {
                    self.animator.appearing.insert(
                        id,
                        Appear {
                            effect: t.insertion,
                            start: now,
                            animation: a,
                        },
                    );
                }
            }
        }
        let children = self.tree.node(id).children.clone();
        let old_children = before
            .map(|b| pass.before[&b].children.clone())
            .unwrap_or_default();
        for (i, c) in children.into_iter().enumerate() {
            let old = old_children
                .get(i)
                .copied()
                .filter(|o| *o != c && !self.tree.contains(*o));
            self.diff(c, old, animation, pass);
        }
    }

    /// Quita las animaciones terminadas y destruye los fantasmas que ya salieron.
    fn finish_animations(&mut self) {
        let a = &mut self.animator;
        let now = a.now;
        a.motions
            .retain(|_, m| !m.animation.progress(now - m.start).1);
        a.appearing
            .retain(|_, m| !m.animation.progress(now - m.start).1);
        let tree = &self.tree;
        a.motions.retain(|id, _| tree.contains(*id));
        a.appearing.retain(|id, _| tree.contains(*id));
        let mut done = Vec::new();
        a.ghosts.retain(|g| {
            let finished = g.animation.progress(now - g.start).1 || !tree.contains(g.parent);
            if finished {
                done.push(g.node);
            }
            !finished
        });
        for id in done {
            self.tree.remove(id);
        }
    }

    pub(crate) fn paint_state(&self, id: NodeId, rect: Rect) -> PaintState {
        let a = &self.animator;
        let shown = a.shown(id, rect);
        let layer = if let Some(ap) = a.appearing.get(&id) {
            let (p, _) = ap.animation.progress(a.now - ap.start);
            Some(ap.effect.at(p, shown))
        } else {
            a.ghosts.iter().find(|g| g.node == id).map(|g| {
                let (p, _) = g.animation.progress(a.now - g.start);
                g.effect.at(1.0 - p, shown)
            })
        };
        PaintState { rect: shown, layer }
    }

    /// Fantasmas que se pintan sobre los hijos de `parent`.
    pub(crate) fn ghosts_of(&self, parent: NodeId) -> Vec<NodeId> {
        self.animator
            .ghosts
            .iter()
            .filter(|g| g.parent == parent)
            .map(|g| g.node)
            .collect()
    }
}
