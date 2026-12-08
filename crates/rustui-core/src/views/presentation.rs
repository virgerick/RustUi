//! Presentaciones modales: [`sheet`](crate::ViewExt::sheet) y [`alert`](crate::ViewExt::alert).
//!
//! Se dibujan en una capa sobre toda la ventana (colgada de la raíz), con un fondo que
//! oscurece y bloquea el contenido de abajo. Mientras haya una capa abierta, Tab solo
//! recorre sus controles y Escape la cierra.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use rustui_reactive::{Scope, Signal, current_scope, effect, memo, on_cleanup};
use rustui_render::kurbo::{Rect, Size};

use crate::animation::Transition;
use crate::env::Env;
use crate::style::{Color, Font};
use crate::view::{AnyView, View, ViewExt};
use crate::views::button::{Button, ButtonStyle};
use crate::views::shape::{Rectangle, RoundedRectangle};
use crate::views::stack::{HStack, Spacer, VStack, ZStack};
use crate::views::text::Text;
use crate::widget::{BuildCx, LayoutCx, NodeId, Proposal, UpdateCx, Widget};

/// Capa modal abierta.
#[derive(Clone)]
pub(crate) struct Layer {
    pub(crate) node: NodeId,
    pub(crate) dismiss: Rc<dyn Fn()>,
}

/// Registro de capas modales de una ventana (vive en el `Env`).
#[derive(Clone)]
pub(crate) struct OverlayHost {
    root: NodeId,
    layers: Rc<RefCell<Vec<Layer>>>,
}

impl OverlayHost {
    pub(crate) fn new(root: NodeId) -> Self {
        Self {
            root,
            layers: Default::default(),
        }
    }

    /// Capa de más arriba.
    pub(crate) fn top(&self) -> Option<Layer> {
        self.layers.borrow().last().cloned()
    }
}

/// Estado de una presentación: la capa abierta y su scope.
type Open = Rc<Cell<Option<(NodeId, Scope)>>>;

fn open(
    ucx: &mut UpdateCx,
    host: &OverlayHost,
    state: &Open,
    view: AnyView,
    env: Env,
    parent: Option<Scope>,
    dismiss: Rc<dyn Fn()>,
) {
    if state.get().is_some_and(|(n, _)| ucx.contains(n)) || !ucx.contains(host.root) {
        return;
    }
    let scope = Scope::new_in(parent);
    let node = ucx.build(view, env, scope);
    let mut children = ucx.tree.node(host.root).children.clone();
    children.push(node);
    ucx.set_children(host.root, children);
    host.layers.borrow_mut().push(Layer { node, dismiss });
    state.set(Some((node, scope)));
}

fn close(ucx: &mut UpdateCx, host: &OverlayHost, state: &Open) {
    let Some((node, scope)) = state.take() else {
        return;
    };
    host.layers.borrow_mut().retain(|l| l.node != node);
    if ucx.contains(host.root) {
        let mut children = ucx.tree.node(host.root).children.clone();
        children.retain(|&c| c != node);
        ucx.set_children(host.root, children);
    }
    ucx.remove(node);
    scope.dispose();
}

/// Vista con una presentación modal asociada a `presented`.
pub struct Presenting<V> {
    content: V,
    presented: Signal<bool>,
    layer: Rc<dyn Fn() -> AnyView>,
}

impl<V> Presenting<V> {
    pub(crate) fn new(content: V, presented: Signal<bool>, layer: Rc<dyn Fn() -> AnyView>) -> Self {
        Self {
            content,
            presented,
            layer,
        }
    }
}

impl<V: View> View for Presenting<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let node = self.content.build(cx);
        let Some(host) = cx.env().try_get::<OverlayHost>() else {
            return node;
        };
        let env = cx.env().clone();
        let updater = cx.tree_updater();
        let parent = current_scope();
        let state: Open = Rc::new(Cell::new(None));
        let presented = self.presented;
        let shown = memo(move || presented.is_alive() && presented.get());
        let dismiss: Rc<dyn Fn()> = Rc::new(move || {
            if presented.is_alive() {
                presented.set(false);
            }
        });
        let layer = self.layer;
        {
            let (host, state, updater) = (host.clone(), state.clone(), updater.clone());
            effect(move || {
                let on = shown.get();
                let (host, state, env, dismiss) =
                    (host.clone(), state.clone(), env.clone(), dismiss.clone());
                let view = on.then(|| layer());
                updater.update(move |ucx| match view {
                    Some(v) => open(ucx, &host, &state, v, env, parent, dismiss),
                    None => close(ucx, &host, &state),
                });
            });
        }
        // Si la vista que presenta desaparece, la capa se va con ella.
        on_cleanup(move || updater.update(move |ucx| close(ucx, &host, &state)));
        node
    }
}

/// Fondo de la capa: oscurece y absorbe los clics (cerrando la capa si `dismiss`).
struct Backdrop;

/// Tarjeta: absorbe los clics para que no lleguen al fondo.
struct Card;

impl Widget for Card {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.measure_child(0, proposal)
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        cx.place_child(0, rect);
    }

    fn wants_pointer(&self) -> bool {
        true
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::Dialog)
    }

    fn a11y_props(&self, node: &mut accesskit::Node) {
        node.set_modal();
    }
}

struct CardView<V>(V);

impl<V: View> View for CardView<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.0.build(cx);
        cx.add(Card, vec![child])
    }
}

impl View for Backdrop {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        Rectangle()
            .fill(Color::rgba8(0, 0, 0, 80))
            .accessibility_hidden()
            .build(cx)
    }
}

/// Capa modal estándar: fondo + tarjeta centrada.
fn modal_layer(card: AnyView, dismiss_on_backdrop: Option<Signal<bool>>, width: f64) -> AnyView {
    let backdrop = match dismiss_on_backdrop {
        Some(p) => Backdrop.on_tap(move || p.set(false)).boxed(),
        None => Backdrop.on_tap(|| {}).boxed(),
    };
    ZStack::new((
        backdrop,
        CardView(
            card.padding(20)
                .frame()
                .max_width(width)
                .background(RoundedRectangle(14.0).fill(Color::BACKGROUND)),
        )
        .padding(24)
        .transition(Transition::scale(0.92)),
    ))
    .transition(Transition::opacity())
    .boxed()
}

pub(crate) fn sheet_layer<C: View>(
    presented: Signal<bool>,
    content: impl Fn() -> C + 'static,
) -> Rc<dyn Fn() -> AnyView> {
    Rc::new(move || modal_layer(content().boxed(), Some(presented), 560.0))
}

/// Papel de un botón de alerta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonRole {
    /// Acción normal (la última se muestra destacada).
    Default,
    /// Cancela: se muestra primero y sin destacar.
    Cancel,
    /// Destruye datos: en rojo.
    Destructive,
}

type AlertButton = (String, ButtonRole, Rc<dyn Fn()>);

/// Contenido de una alerta (ver [`crate::ViewExt::alert`]).
pub struct Alert {
    title: String,
    message: Option<String>,
    buttons: Vec<AlertButton>,
}

impl Alert {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            message: None,
            buttons: Vec::new(),
        }
    }

    pub fn message(mut self, message: impl Into<String>) -> Self {
        self.message = Some(message.into());
        self
    }

    /// Agrega un botón. Todos cierran la alerta antes de ejecutar su acción.
    pub fn button(
        mut self,
        title: impl Into<String>,
        role: ButtonRole,
        action: impl Fn() + 'static,
    ) -> Self {
        self.buttons.push((title.into(), role, Rc::new(action)));
        self
    }

    fn view(&self, presented: Signal<bool>) -> AnyView {
        let mut buttons = self.buttons.clone();
        if buttons.is_empty() {
            buttons.push(("Aceptar".into(), ButtonRole::Default, Rc::new(|| {})));
        }
        // Cancelar primero; la acción principal al final (a la derecha).
        buttons.sort_by_key(|(_, role, _)| *role != ButtonRole::Cancel);
        let last = buttons.len() - 1;
        let row: Vec<AnyView> = buttons
            .into_iter()
            .enumerate()
            .map(|(i, (title, role, action))| {
                let style = match role {
                    ButtonRole::Cancel => ButtonStyle::Bordered,
                    _ if i == last => ButtonStyle::Prominent,
                    _ => ButtonStyle::Bordered,
                };
                let b = Button::new(title, move || {
                    presented.set(false);
                    action();
                })
                .style(style);
                match role {
                    ButtonRole::Destructive => b.tint(Color::RED).boxed(),
                    _ => b.boxed(),
                }
            })
            .collect();
        VStack::new((
            Text::new(self.title.clone()).font(Font::headline()),
            self.message
                .clone()
                .map(|m| Text::new(m).foreground(Color::SECONDARY)),
            HStack::new((Spacer::new(), row)).spacing(8.0),
        ))
        .spacing(12.0)
        .boxed()
    }
}

impl Clone for Alert {
    fn clone(&self) -> Self {
        Self {
            title: self.title.clone(),
            message: self.message.clone(),
            buttons: self.buttons.clone(),
        }
    }
}

pub(crate) fn alert_layer(presented: Signal<bool>, alert: Alert) -> Rc<dyn Fn() -> AnyView> {
    // Una alerta no se cierra tocando el fondo: hay que elegir (o Escape).
    Rc::new(move || modal_layer(alert.view(presented), None, 340.0))
}
