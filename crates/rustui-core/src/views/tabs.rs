//! Pestañas, como `TabView` de SwiftUI.
//!
//! ```ignore
//! TabView::new()
//!     .tab("Inicio", || inicio())
//!     .tab("Ajustes", || ajustes())
//! ```
//!
//! Todas las pestañas se construyen al inicio y conservan su estado; solo la elegida
//! se ve y recibe eventos. Ctrl+1…9 (Cmd en macOS) cambia de pestaña.

use std::rc::Rc;

use rustui_reactive::{Signal, state};
use rustui_render::kurbo::{Rect, Size};

use crate::style::{Color, Insets};
use crate::view::{AnyView, View, ViewExt};
use crate::views::button::{Button, ButtonStyle};
use crate::views::dynamic::dyn_view;
use crate::views::shape::{Capsule, RoundedRectangle};
use crate::views::stack::{Divider, HStack, Spacer, VStack, ZStack};
use crate::widget::{
    BuildCx, EventCx, Key, KeyEvent, LayoutCx, NodeId, Proposal, Widget, align_in,
};

/// Contenedor con una barra de pestañas arriba.
pub struct TabView {
    tabs: Vec<(String, Rc<dyn Fn() -> AnyView>)>,
    selection: Option<Signal<usize>>,
}

impl Default for TabView {
    fn default() -> Self {
        Self::new()
    }
}

impl TabView {
    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            selection: None,
        }
    }

    /// Agrega una pestaña con su título y contenido.
    pub fn tab<V: View>(
        mut self,
        title: impl Into<String>,
        content: impl Fn() -> V + 'static,
    ) -> Self {
        self.tabs
            .push((title.into(), Rc::new(move || content().boxed())));
        self
    }

    /// Señal con el índice de la pestaña elegida (para leerla o cambiarla desde fuera).
    pub fn selection(mut self, selected: Signal<usize>) -> Self {
        self.selection = Some(selected);
        self
    }
}

impl View for TabView {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let selected = self.selection.unwrap_or_else(|| state(0));
        let count = self.tabs.len();
        let current = move || {
            if selected.is_alive() {
                selected.with_untracked(|s| *s).min(count.saturating_sub(1))
            } else {
                0
            }
        };

        let buttons: Vec<AnyView> = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, (title, _))| {
                let fondo = dyn_view(move || {
                    let on = selected.get() == i;
                    RoundedRectangle(7.0).fill(if on { Color::BACKGROUND } else { Color::CLEAR })
                });
                Button::with_label(
                    crate::views::text::Text::new(title.clone())
                        .foreground(Color::PRIMARY)
                        .fixed_size()
                        .padding(Insets::symmetric(5.0, 14.0))
                        .background(fondo),
                    move || selected.set(i),
                )
                .style(ButtonStyle::Plain)
                .accessibility_role(accesskit::Role::Tab)
                .accessibility_selected(move || {
                    selected.is_alive() && selected.get_untracked() == i
                })
                .boxed()
            })
            .collect();
        let bar = VStack::new((
            HStack::new((
                Spacer::new(),
                TabList(
                    HStack::new(buttons)
                        .spacing(2.0)
                        .padding(3)
                        .background(Capsule().fill(Color::FILL))
                        .boxed(),
                ),
                Spacer::new(),
            ))
            .padding(Insets::symmetric(8.0, 12.0)),
            Divider,
        ))
        .spacing(0.0);

        let panels: Vec<AnyView> = self
            .tabs
            .into_iter()
            .enumerate()
            .map(|(index, (_, content))| {
                TabPanel {
                    index,
                    current: Rc::new(current),
                    content: content(),
                }
                .boxed()
            })
            .collect();

        // Cambiar de pestaña no cambia el árbol, solo qué panel se ve: pedir un layout.
        let updater = cx.tree_updater();
        rustui_reactive::effect(move || {
            let _ = selected.get();
            updater.update(|_| {});
        });
        let child = VStack::new((bar, ZStack::new(panels)))
            .spacing(0.0)
            .build(cx);
        cx.add(TabKeys { selected, count }, vec![child])
    }
}

/// Agrupa los botones como lista de pestañas para la accesibilidad.
struct TabList(AnyView);

impl View for TabList {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.0.build(cx);
        cx.add(TabListWidget, vec![child])
    }
}

struct TabListWidget;

impl Widget for TabListWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.measure_child(0, proposal)
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::TabList)
    }
}

/// Contenido de una pestaña: ocupa todo el espacio y se oculta si no está elegida.
struct TabPanel {
    index: usize,
    current: Rc<dyn Fn() -> usize>,
    content: AnyView,
}

impl View for TabPanel {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let child = self.content.build(cx);
        cx.add(
            TabPanelWidget {
                index: self.index,
                current: self.current,
                size: Size::ZERO,
            },
            vec![child],
        )
    }
}

struct TabPanelWidget {
    index: usize,
    current: Rc<dyn Fn() -> usize>,
    size: Size,
}

impl Widget for TabPanelWidget {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        if !self.hidden() {
            self.size = cx.measure_child(0, proposal);
        }
        proposal.replacing_unspecified(0.0)
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        if !self.hidden() {
            let s = Size::new(
                self.size.width.min(rect.width()),
                self.size.height.min(rect.height()),
            );
            cx.place_child(0, align_in(rect, s, 0.5, 0.5));
        }
    }

    fn hidden(&self) -> bool {
        self.index != (self.current)()
    }

    fn a11y_role(&self) -> Option<accesskit::Role> {
        Some(accesskit::Role::TabPanel)
    }

    fn debug_name(&self) -> &'static str {
        "TabPanel"
    }
}

/// Ctrl/Cmd + 1…9 elige la pestaña.
struct TabKeys {
    selected: Signal<usize>,
    count: usize,
}

impl Widget for TabKeys {
    fn measure(&mut self, cx: &mut LayoutCx, proposal: Proposal) -> Size {
        cx.measure_child(0, proposal)
    }

    fn on_key(&mut self, cx: &mut EventCx, event: &KeyEvent) -> bool {
        if !event.modifiers.command() {
            return false;
        }
        let Key::Character(c) = &event.key else {
            return false;
        };
        match c.parse::<usize>() {
            Ok(n @ 1..=9) if n <= self.count => {
                let selected = self.selected;
                cx.run_after(move || selected.set(n - 1));
                true
            }
            _ => false,
        }
    }
}
