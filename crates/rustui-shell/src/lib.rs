//! Integración con la plataforma: ventana, bucle de eventos, entrada y presentación.

use std::sync::Arc;

use rustui_core::{ColorScheme, Theme, Ui, View};
use rustui_render::kurbo::{Point, Size};
use rustui_render::{GpuRenderer, Scene};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::{CursorIcon, Theme as WinitTheme, Window, WindowId};

/// Configuración de una ventana.
pub struct WindowConfig {
    pub title: String,
    pub size: (f64, f64),
}

type RootBuilder = Box<dyn FnOnce() -> rustui_core::AnyView>;

struct WindowState {
    window: Arc<Window>,
    renderer: GpuRenderer<'static>,
    ui: Ui,
    scene: Scene,
    /// `RUSTUI_DEBUG_EVENTS=1` imprime los eventos de ventana.
    debug_events: bool,
}

struct Shell {
    config: WindowConfig,
    builder: Option<RootBuilder>,
    state: Option<WindowState>,
}

fn scheme_of(theme: Option<WinitTheme>) -> ColorScheme {
    match theme {
        Some(WinitTheme::Dark) => ColorScheme::Dark,
        _ => ColorScheme::Light,
    }
}

impl WindowState {
    fn logical_size(&self) -> Size {
        let s = self
            .window
            .inner_size()
            .to_logical::<f64>(self.window.scale_factor());
        Size::new(s.width, s.height)
    }

    fn request_redraw_if_needed(&self) {
        if self.ui.needs_redraw() {
            self.window.request_redraw();
        }
        let cursor = if self.ui.is_pointer_over_interactive() {
            CursorIcon::Pointer
        } else {
            CursorIcon::Default
        };
        self.window.set_cursor(cursor);
    }
}

impl ApplicationHandler for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(self.config.size.0, self.config.size.1));
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("no se pudo crear la ventana"),
        );
        let size = window.inner_size();
        let renderer = GpuRenderer::new(window.clone(), size.width, size.height)
            .expect("no se pudo inicializar la GPU");

        let root = (self
            .builder
            .take()
            .expect("la vista raíz ya fue construida"))();
        let theme = Theme::for_scheme(scheme_of(window.theme()));
        let ui = Ui::new(root, theme);
        let debug_events = std::env::var_os("RUSTUI_DEBUG_EVENTS").is_some();
        let mut state = WindowState {
            window,
            renderer,
            ui,
            scene: Scene::new(),
            debug_events,
        };
        let logical = state.logical_size();
        state.ui.set_size(logical);
        state.window.request_redraw();
        self.state = Some(state);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        if state.debug_events {
            eprintln!("rustui: {event:?}");
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                state.renderer.resize(size.width, size.height);
                let logical = state.logical_size();
                state.ui.set_size(logical);
                state.window.request_redraw();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                let logical = state.logical_size();
                state.ui.set_size(logical);
                state.window.request_redraw();
            }
            WindowEvent::ThemeChanged(theme) => {
                state
                    .ui
                    .set_theme(Theme::for_scheme(scheme_of(Some(theme))));
                state.window.request_redraw();
            }
            WindowEvent::CursorMoved { position, .. } => {
                let p = position.to_logical::<f64>(state.window.scale_factor());
                state.ui.pointer_move(Point::new(p.x, p.y));
                state.request_redraw_if_needed();
            }
            WindowEvent::CursorLeft { .. } => {
                state.ui.pointer_leave();
                state.request_redraw_if_needed();
            }
            WindowEvent::MouseInput {
                state: btn_state,
                button: MouseButton::Left,
                ..
            } => {
                match btn_state {
                    ElementState::Pressed => state.ui.pointer_down(),
                    ElementState::Released => state.ui.pointer_up(),
                }
                state.request_redraw_if_needed();
            }
            WindowEvent::RedrawRequested => {
                state.ui.update();
                let scale = state.window.scale_factor();
                state.ui.paint(&mut state.scene, scale);
                let bg = state.ui.background();
                if let Err(e) = state.renderer.render(&state.scene, bg) {
                    eprintln!("rustui: error al renderizar: {e}");
                }
                // Si el pintado dejó trabajo pendiente (p. ej. efectos), otro cuadro.
                state.request_redraw_if_needed();
            }
            _ => {}
        }
    }
}

/// Abre una ventana con la vista que devuelve `root` y ejecuta el bucle de eventos.
pub fn run<V: View>(config: WindowConfig, root: impl FnOnce() -> V + 'static) {
    let event_loop = EventLoop::new().expect("no se pudo crear el bucle de eventos");
    let mut shell = Shell {
        config,
        builder: Some(Box::new(move || root().boxed())),
        state: None,
    };
    event_loop
        .run_app(&mut shell)
        .expect("error en el bucle de eventos");
}
