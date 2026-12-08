//! Navegación por pila, como `NavigationStack` de SwiftUI.
//!
//! ```ignore
//! #[derive(Clone, PartialEq, Eq, Hash)]
//! enum Ruta { Detalle(u32) }
//!
//! let path = NavigationPath::new();
//! NavigationStack::new(
//!     path,
//!     move || VStack::new((NavigationLink::new("Ver 1", path, Ruta::Detalle(1)),))
//!         .navigation_title("Inicio"),
//!     |ruta| match ruta { Ruta::Detalle(n) => Text::new(format!("Detalle {n}")).navigation_title("Detalle") },
//! )
//! ```
//!
//! Las pantallas tapadas siguen vivas (conservan su estado) pero ocultas: no se pintan
//! ni reciben eventos. Alt+← vuelve atrás.

use std::hash::Hash;
use std::rc::Rc;

use rustui_reactive::{Signal, state};
use rustui_render::kurbo::{Rect, Size};

use crate::animation::{Animation, Transition, with_animation};
use crate::style::{Color, Font};
use crate::view::{AnyView, View, ViewExt};
use crate::views::button::{Button, ButtonStyle};
use crate::views::dynamic::{ForEach, when};
use crate::views::stack::{Divider, HStack, Spacer, VStack, ZStack};
use crate::views::text::Text;
use crate::widget::{
    BuildCx, EventCx, Key, KeyEvent, LayoutCx, NodeId, Proposal, Widget, align_in,
};

/// Pila de rutas de un [`NavigationStack`]. Es `Copy`: se pasa a los closures libremente.
pub struct NavigationPath<R: 'static> {
    stack: Signal<Vec<R>>,
}

impl<R> Clone for NavigationPath<R> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<R> Copy for NavigationPath<R> {}

impl<R: Clone + 'static> Default for NavigationPath<R> {
    fn default() -> Self {
        Self::new()
    }
}

impl<R: Clone + 'static> NavigationPath<R> {
    pub fn new() -> Self {
        Self {
            stack: state(Vec::new()),
        }
    }

    /// Navega a `route` (animado).
    pub fn push(&self, route: R) {
        let stack = self.stack;
        with_animation(Animation::snappy(), || stack.update(|s| s.push(route)));
    }

    /// Vuelve a la pantalla anterior (animado). Devuelve `false` si ya estaba en la raíz.
    pub fn pop(&self) -> bool {
        let stack = self.stack;
        if stack.with_untracked(Vec::is_empty) {
            return false;
        }
        with_animation(Animation::snappy(), || {
            stack.update(|s| {
                s.pop();
            })
        });
        true
    }

    /// Vuelve a la raíz (animado).
    pub fn pop_to_root(&self) {
        let stack = self.stack;
        with_animation(Animation::snappy(), || stack.update(Vec::clear));
    }

    /// Reemplaza toda la pila (sin animación).
    pub fn set(&self, routes: Vec<R>) {
        self.stack.set(routes);
    }

    /// Número de pantallas sobre la raíz (reactivo).
    pub fn len(&self) -> usize {
        self.stack.with(Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Copia de las rutas (reactivo).
    pub fn routes(&self) -> Vec<R> {
        self.stack.get()
    }

    fn depth_untracked(&self) -> usize {
        if self.stack.is_alive() {
            self.stack.with_untracked(Vec::len)
        } else {
            0
        }
    }
}

/// Títulos de cada pantalla, que publica `.navigation_title` (vive en el `Env`).
#[derive(Clone, Copy)]
pub(crate) struct NavScreen {
    titles: Signal<Vec<String>>,
    index: usize,
}

fn set_title(titles: Signal<Vec<String>>, index: usize, title: String) {
    if titles.with_untracked(|t| t.get(index) == Some(&title)) {
        return;
    }
    titles.update(|t| {
        if t.len() <= index {
            t.resize(index + 1, String::new());
        }
        t[index] = title;
    });
}

/// Ver [`crate::ViewExt::navigation_title`].
pub struct NavigationTitle<V> {
    pub(crate) content: V,
    pub(crate) title: String,
}

impl<V: View> View for NavigationTitle<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        if let Some(screen) = cx.env().try_get::<NavScreen>() {
            set_title(screen.titles, screen.index, self.title);
        }
        self.content.build(cx)
    }
}

/// Contenedor de navegación con barra superior (título y botón Atrás).
pub struct NavigationStack<R: 'static> {
    path: NavigationPath<R>,
    root: Rc<dyn Fn() -> AnyView>,
    destination: Rc<dyn Fn(R) -> AnyView>,
}

impl<R: Clone + Hash + Eq + 'static> NavigationStack<R> {
    /// `root`: pantalla inicial; `destination`: vista para cada ruta empujada.
    pub fn new<V: View, D: View>(
        path: NavigationPath<R>,
        root: impl Fn() -> V + 'static,
        destination: impl Fn(R) -> D + 'static,
    ) -> Self {
        Self {
            path,
            root: Rc::new(move || root().boxed()),
            destination: Rc::new(move |r| destination(r).boxed()),
        }
    }
}

impl<R: Clone + Hash + Eq + 'static> View for NavigationStack<R> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let path = self.path;
        let titles = state(Vec::<String>::new());
        let (root, destination) = (self.root, self.destination);

        // La barra es estable: los textos son dinámicos y el botón Atrás solo se crea o
        // destruye al salir o volver a la raíz (así no pierde el foco ni su identidad).
        let title_at = move |i: usize| titles.with(|t| t.get(i).cloned().unwrap_or_default());
        let current = move || title_at(path.len());
        let bar = when(
            move || !path.is_empty() || !current().is_empty(),
            move || {
                let back = when(
                    move || !path.is_empty(),
                    move || {
                        Button::new(
                            move || {
                                let prev = title_at(path.len().saturating_sub(1));
                                let prev = if prev.is_empty() {
                                    "Atrás".into()
                                } else {
                                    prev
                                };
                                format!("‹ {prev}")
                            },
                            move || {
                                path.pop();
                            },
                        )
                        .style(ButtonStyle::Plain)
                        .accessibility_label("Atrás")
                    },
                );
                VStack::new((
                    ZStack::new((
                        HStack::new((back, Spacer::new())),
                        Text::new(current).font(Font::headline()),
                    ))
                    .padding(crate::style::Insets::symmetric(10.0, 12.0)),
                    Divider,
                ))
                .spacing(0.0)
            },
        );

        let screens = ForEach::new(
            move || {
                let routes = path.routes();
                std::iter::once((0, None))
                    .chain(
                        routes
                            .into_iter()
                            .enumerate()
                            .map(|(i, r)| (i + 1, Some(r))),
                    )
                    .collect::<Vec<_>>()
            },
            |entry: &(usize, Option<R>)| entry.clone(),
            move |(index, route): (usize, Option<R>)| {
                // Cada pantalla empieza sin título hasta que su contenido publique uno.
                set_title(titles, index, String::new());
                let content = match route {
                    None => root(),
                    Some(r) => destination(r),
                };
                let screen = Screen {
                    index,
                    depth: Rc::new(move || path.depth_untracked()),
                    titles,
                    content,
                };
                let transition = if index == 0 {
                    Transition::identity()
                } else {
                    Transition::offset(48.0, 0.0).combined(Transition::opacity())
                };
                screen.transition(transition)
            },
        );

        let body = VStack::new((bar, ZStack::new((screens,)))).spacing(0.0);
        let child = body.build(cx);
        cx.add(
            NavKeys {
                pop: Rc::new(move || path.pop()),
            },
            vec![child],
        )
    }
}

/// Una pantalla de la pila: ocupa todo el espacio y se oculta si no está arriba.
struct Screen {
    index: usize,
    depth: Rc<dyn Fn() -> usize>,
    titles: Signal<Vec<String>>,
    content: AnyView,
}

impl View for Screen {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let screen = NavScreen {
            titles: self.titles,
            index: self.index,
        };
        let content = self.content;
        let child = cx.with_env(|env| env.set(screen), move |cx| content.build(cx));
        cx.add(
            ScreenWidget {
                index: self.index,
                depth: self.depth,
                size: Size::ZERO,
            },
            vec![child],
        )
    }
}

struct ScreenWidget {
    index: usize,
    depth: Rc<dyn Fn() -> usize>,
    size: Size,
}

impl Widget for ScreenWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        if !self.hidden() {
            self.size = cx.measure_child(0, proposal);
        }
        proposal.replacing_unspecified(0.0)
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        // Oculta: los hijos conservan su último layout (no se mueven al volver).
        if !self.hidden() {
            let s = Size::new(
                self.size.width.min(rect.width()),
                self.size.height.min(rect.height()),
            );
            cx.place_child(0, align_in(rect, s, 0.5, 0.5));
        }
    }

    fn hidden(&self) -> bool {
        self.index != (self.depth)()
    }

    fn debug_name(&self) -> &'static str {
        "Screen"
    }
}

/// Atajo de teclado Alt+← para volver.
struct NavKeys {
    pop: Rc<dyn Fn() -> bool>,
}

impl Widget for NavKeys {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.measure_child(0, proposal)
    }

    fn on_key(&mut self, cx: &mut EventCx, event: &KeyEvent) -> bool {
        if event.key == Key::ArrowLeft && event.modifiers.alt {
            let pop = self.pop.clone();
            cx.run_after(move || {
                pop();
            });
            return true;
        }
        false
    }
}

/// Fila que navega a `route` al pulsarla (con un chevron a la derecha).
pub struct NavigationLink<R: 'static> {
    label: AnyView,
    path: NavigationPath<R>,
    route: R,
}

impl<R: Clone + 'static> NavigationLink<R> {
    pub fn new(title: impl Into<String>, path: NavigationPath<R>, route: R) -> Self {
        Self::with_label(Text::new(title.into()), path, route)
    }

    pub fn with_label(label: impl View, path: NavigationPath<R>, route: R) -> Self {
        Self {
            label: label.boxed(),
            path,
            route,
        }
    }
}

impl<R: Clone + 'static> View for NavigationLink<R> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let (path, route) = (self.path, self.route);
        Button::with_label(
            HStack::new((
                self.label.foreground(Color::PRIMARY),
                Spacer::new(),
                Text::new("›").foreground(Color::SECONDARY),
            ))
            .padding(crate::style::Insets::symmetric(8.0, 6.0)),
            move || path.push(route.clone()),
        )
        .style(ButtonStyle::Plain)
        .build(cx)
    }
}

/// Barra lateral + detalle (como `NavigationSplitView` de SwiftUI). La barra lateral se
/// puede plegar con [`NavigationSplitView::sidebar_visible`]; al plegarse conserva su
/// estado (scroll, selección…).
///
/// ```ignore
/// NavigationSplitView::new(lista_de_carpetas(sel), dyn_view(move || detalle(sel.get())))
/// ```
pub struct NavigationSplitView {
    sidebar: AnyView,
    detail: AnyView,
    width: f64,
    visible: Option<Signal<bool>>,
}

impl NavigationSplitView {
    pub fn new(sidebar: impl View, detail: impl View) -> Self {
        Self {
            sidebar: sidebar.boxed(),
            detail: detail.boxed(),
            width: 240.0,
            visible: None,
        }
    }

    /// Ancho de la barra lateral.
    pub fn sidebar_width(mut self, width: f64) -> Self {
        self.width = width.max(0.0);
        self
    }

    /// Señal que muestra/oculta la barra lateral (cámbiala dentro de `with_animation`
    /// para animarlo).
    pub fn sidebar_visible(mut self, visible: Signal<bool>) -> Self {
        self.visible = Some(visible);
        self
    }
}

impl View for NavigationSplitView {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let visible = self.visible.unwrap_or_else(|| state(true));
        let shown: Rc<dyn Fn() -> bool> =
            Rc::new(move || !visible.is_alive() || visible.get_untracked());
        let updater = cx.tree_updater();
        rustui_reactive::effect(move || {
            let _ = visible.get();
            updater.update(|_| {});
        });
        let sidebar = Sidebar {
            content: self
                .sidebar
                .frame()
                .max_height(f64::INFINITY)
                .background(crate::views::shape::Rectangle().fill(Color::FILL))
                .boxed(),
            width: self.width,
            shown: shown.clone(),
        };
        HStack::new((
            sidebar,
            Sidebar {
                content: Divider.boxed(),
                width: 1.0,
                shown,
            },
            self.detail.fill_max(crate::style::Alignment::CENTER),
        ))
        .spacing(0.0)
        .build(cx)
    }
}

/// Columna de ancho fijo que se reduce a 0 (y se oculta) cuando `shown` es falso.
struct Sidebar {
    content: AnyView,
    width: f64,
    shown: Rc<dyn Fn() -> bool>,
}

impl View for Sidebar {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        cx.add(
            SidebarWidget {
                width: self.width,
                shown: self.shown,
            },
            vec![child],
        )
    }
}

struct SidebarWidget {
    width: f64,
    shown: Rc<dyn Fn() -> bool>,
}

impl Widget for SidebarWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let h = proposal.height.unwrap_or(0.0);
        if (self.shown)() {
            let s = cx.measure_child(0, Proposal::new(Some(self.width), proposal.height));
            Size::new(
                self.width,
                s.height.max(if h.is_finite() { h } else { 0.0 }),
            )
        } else {
            Size::new(0.0, if h.is_finite() { h } else { 0.0 })
        }
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        if (self.shown)() {
            cx.place_child(0, rect);
        }
    }

    fn hidden(&self) -> bool {
        !(self.shown)()
    }

    fn debug_name(&self) -> &'static str {
        "Sidebar"
    }
}
