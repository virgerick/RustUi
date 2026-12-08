//! # RustUi
//!
//! Framework de interfaz gráfica declarativo para Rust, inspirado en SwiftUI.
//!
//! ```no_run
//! use rustui::prelude::*;
//!
//! fn contador() -> impl View {
//!     let cuenta = state(0);
//!     VStack::new((
//!         Text::new(move || format!("Cuenta: {}", cuenta.get())).font(Font::title()),
//!         Button::new("+1", move || cuenta.update(|c| *c += 1)),
//!     ))
//! }
//!
//! fn main() {
//!     App::new().window("Contador", contador).run();
//! }
//! ```

pub mod preview;
pub mod testing;

pub use rustui_core as core;
pub use rustui_macros::preview;

/// Detalles internos usados por el código que generan las macros.
#[doc(hidden)]
pub mod __private {
    pub use inventory;

    pub fn boxed(view: impl rustui_core::View) -> rustui_core::AnyView {
        rustui_core::View::boxed(view)
    }
}
pub use rustui_reactive as reactive;
pub use rustui_render as render;

use rustui_core::View;
use rustui_shell::WindowConfig;

/// Punto de entrada de una aplicación.
pub struct App {
    window: Option<(WindowConfig, Box<dyn FnOnce() -> rustui_core::AnyView>)>,
}

impl App {
    pub fn new() -> Self {
        Self { window: None }
    }

    /// Define la ventana principal y la función que construye su contenido.
    pub fn window<V: View>(
        mut self,
        title: impl Into<String>,
        root: impl FnOnce() -> V + 'static,
    ) -> Self {
        let config = WindowConfig {
            title: title.into(),
            size: (480.0, 360.0),
        };
        self.window = Some((config, Box::new(move || root().boxed())));
        self
    }

    /// Tamaño inicial de la ventana en unidades lógicas.
    pub fn size(mut self, width: f64, height: f64) -> Self {
        if let Some((config, _)) = &mut self.window {
            config.size = (width, height);
        }
        self
    }

    /// Ejecuta la aplicación (bloquea hasta que se cierra la ventana).
    ///
    /// Con `RUSTUI_PREVIEW` definido abre el navegador de previews en su lugar
    /// (ver [`preview`]).
    pub fn run(self) {
        if let Some(q) = std::env::var_os("RUSTUI_PREVIEW") {
            let q = q.to_string_lossy();
            let q = (q != "1" && !q.is_empty()).then_some(q.as_ref());
            return preview::run(q);
        }
        let (config, root) = self
            .window
            .expect("App::run sin ventana; usa App::window(...)");
        rustui_shell::run(config, root);
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

/// Todo lo necesario para escribir vistas: `use rustui::prelude::*;`.
pub mod prelude {
    pub use crate::{App, preview};
    pub use rustui_core::{
        Alert, Alignment, Animation, AnyView, Button, ButtonRole, ButtonStyle, Capsule, Circle,
        Color, ContentMode, Divider, Edge, Font, ForEach, Grid, GridItem, GridRow, HStack,
        HorizontalAlignment, Image, Insets, LazyVGrid, LazyVStack, NavigationLink, NavigationPath,
        NavigationSplitView, NavigationStack, Rectangle, RoundedRectangle, ScrollView, Slider,
        Spacer, TabView, Text, TextEditor, TextField, Toggle, ToggleStyle, Transition, VStack,
        VerticalAlignment, View, ViewExt, ZStack, dyn_view, when, with_animation,
    };
    pub use rustui_reactive::{
        Binding, Memo, Observable, ObservableModel, Signal, batch, effect, memo, on_cleanup, state,
        untrack,
    };
}
