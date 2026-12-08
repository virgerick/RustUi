//! Integración con la plataforma: ventana, bucle de eventos, entrada y presentación.

use std::sync::Arc;

use accesskit_winit::{Event as AccessKitEvent, WindowEvent as AccessKitWindowEvent};
use rustui_core::{
    ColorScheme, CursorShape, Key, KeyEvent, Modifiers, PointerEvent, PointerKind, Theme, Ui, View,
};
use rustui_render::kurbo::{Point, Size, Vec2};
use rustui_render::{GpuRenderer, Scene};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Ime, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WKey, ModifiersState, NamedKey};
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
    modifiers: Modifiers,
    cursor: Point,
    ime_allowed: bool,
    /// Puente con los lectores de pantalla del sistema (AT-SPI, UIA, NSAccessibility).
    accessibility: accesskit_winit::Adapter,
    title: String,
    /// Origen del reloj de animación.
    started: std::time::Instant,
}

struct Shell {
    config: WindowConfig,
    builder: Option<RootBuilder>,
    state: Option<WindowState>,
    proxy: EventLoopProxy<AccessKitEvent>,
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

    fn pointer(&mut self, kind: PointerKind) {
        // El reloj se usa para reconocer dobles y triples clics.
        self.ui.set_time(self.started.elapsed().as_secs_f64());
        let event = PointerEvent {
            kind,
            pos: self.cursor,
            modifiers: self.modifiers,
            clicks: 1,
        };
        self.ui.pointer(event);
        self.after_event();
    }

    fn key(&mut self, key: Key, text: Option<String>) {
        let event = KeyEvent {
            key,
            text,
            modifiers: self.modifiers,
        };
        self.ui.key(event);
        self.after_event();
    }

    /// Tras cada evento: activa/desactiva el IME, ajusta el cursor y pide redibujo.
    fn after_event(&mut self) {
        let wants_ime = self.ui.wants_text_input();
        if wants_ime != self.ime_allowed {
            self.window.set_ime_allowed(wants_ime);
            self.ime_allowed = wants_ime;
        }
        self.request_redraw_if_needed();
    }

    /// Envía el árbol de accesibilidad (solo si hay una tecnología de asistencia activa).
    fn update_accessibility(&mut self) {
        let scale = self.window.scale_factor();
        let (ui, title) = (&self.ui, &self.title);
        self.accessibility
            .update_if_active(|| ui.accessibility_tree(scale, title));
    }

    fn request_redraw_if_needed(&self) {
        if self.ui.needs_redraw() {
            self.window.request_redraw();
        }
        let cursor = match self.ui.cursor() {
            CursorShape::Pointer => CursorIcon::Pointer,
            CursorShape::Text => CursorIcon::Text,
            CursorShape::Default => CursorIcon::Default,
        };
        self.window.set_cursor(cursor);
    }
}

impl ApplicationHandler<AccessKitEvent> for Shell {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(self.config.title.clone())
            .with_inner_size(LogicalSize::new(self.config.size.0, self.config.size.1))
            // AccessKit exige crear su adaptador antes de mostrar la ventana.
            .with_visible(false);
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("no se pudo crear la ventana"),
        );
        let accessibility = accesskit_winit::Adapter::with_event_loop_proxy(
            event_loop,
            &window,
            self.proxy.clone(),
        );
        window.set_visible(true);
        let size = window.inner_size();
        let renderer = GpuRenderer::new(window.clone(), size.width, size.height)
            .expect("no se pudo inicializar la GPU");

        let root = (self
            .builder
            .take()
            .expect("la vista raíz ya fue construida"))();
        let theme = Theme::for_scheme(scheme_of(window.theme()));
        let mut ui = Ui::new(root, theme);
        if let Some(clipboard) = SystemClipboard::new() {
            ui.set_clipboard(clipboard);
        }
        let debug_events = std::env::var_os("RUSTUI_DEBUG_EVENTS").is_some();
        let mut state = WindowState {
            window,
            renderer,
            ui,
            scene: Scene::new(),
            debug_events,
            modifiers: Modifiers::default(),
            cursor: Point::ZERO,
            ime_allowed: false,
            accessibility,
            title: self.config.title.clone(),
            started: std::time::Instant::now(),
        };
        let logical = state.logical_size();
        state.ui.set_size(logical);
        // `RUSTUI_INSPECTOR=1` arranca con el inspector activo (F12 lo alterna);
        // `RUSTUI_INSPECTOR=x,y` además inspecciona ese punto (unidades lógicas).
        if let Some(v) = std::env::var_os("RUSTUI_INSPECTOR") {
            state.ui.update();
            state.ui.toggle_inspector();
            let v = v.to_string_lossy();
            if let Some((x, y)) = v.split_once(',')
                && let (Ok(x), Ok(y)) = (x.trim().parse(), y.trim().parse())
            {
                state.ui.inspect_point(Point::new(x, y));
            }
        }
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
        state.accessibility.process_event(&state.window, &event);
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
                state.cursor = Point::new(p.x, p.y);
                state.pointer(PointerKind::Move);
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
                state.pointer(match btn_state {
                    ElementState::Pressed => PointerKind::Down,
                    ElementState::Released => PointerKind::Up,
                });
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // Una "línea" de rueda equivale a 40 unidades lógicas.
                let d = match delta {
                    MouseScrollDelta::LineDelta(x, y) => Vec2::new(x as f64, y as f64) * 40.0,
                    MouseScrollDelta::PixelDelta(p) => {
                        let p = p.to_logical::<f64>(state.window.scale_factor());
                        Vec2::new(p.x, p.y)
                    }
                };
                state.ui.scroll(state.cursor, d);
                state.after_event();
            }
            WindowEvent::ModifiersChanged(m) => {
                let m = m.state();
                state.modifiers = Modifiers {
                    shift: m.contains(ModifiersState::SHIFT),
                    ctrl: m.contains(ModifiersState::CONTROL),
                    alt: m.contains(ModifiersState::ALT),
                    meta: m.contains(ModifiersState::SUPER),
                };
            }
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                let key = translate_key(&event.logical_key);
                let text = event.text.as_ref().map(|t| t.to_string());
                state.key(key, text);
            }
            WindowEvent::Ime(Ime::Commit(text)) => state.key(Key::Other, Some(text)),
            WindowEvent::RedrawRequested => {
                state.ui.set_time(state.started.elapsed().as_secs_f64());
                state.ui.update();
                let scale = state.window.scale_factor();
                state.ui.paint(&mut state.scene, scale);
                let bg = state.ui.background();
                if let Err(e) = state.renderer.render(&state.scene, bg) {
                    eprintln!("rustui: error al renderizar: {e}");
                }
                state.update_accessibility();
                // Si el pintado dejó trabajo pendiente (p. ej. efectos), otro cuadro.
                state.request_redraw_if_needed();
            }
            _ => {}
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: AccessKitEvent) {
        let Some(state) = self.state.as_mut() else {
            return;
        };
        match event.window_event {
            AccessKitWindowEvent::InitialTreeRequested => {
                // Garantiza un layout antes de describir el árbol.
                state.ui.update();
                state.update_accessibility();
            }
            AccessKitWindowEvent::ActionRequested(request) => {
                state.ui.accessibility_action(&request);
                state.after_event();
            }
            AccessKitWindowEvent::AccessibilityDeactivated => {}
        }
    }
}

fn translate_key(key: &WKey) -> Key {
    match key {
        WKey::Named(named) => match named {
            NamedKey::Enter => Key::Enter,
            NamedKey::Tab => Key::Tab,
            NamedKey::Space => Key::Space,
            NamedKey::Backspace => Key::Backspace,
            NamedKey::Delete => Key::Delete,
            NamedKey::Escape => Key::Escape,
            NamedKey::ArrowLeft => Key::ArrowLeft,
            NamedKey::ArrowRight => Key::ArrowRight,
            NamedKey::ArrowUp => Key::ArrowUp,
            NamedKey::ArrowDown => Key::ArrowDown,
            NamedKey::Home => Key::Home,
            NamedKey::End => Key::End,
            NamedKey::F1 => Key::Function(1),
            NamedKey::F2 => Key::Function(2),
            NamedKey::F3 => Key::Function(3),
            NamedKey::F4 => Key::Function(4),
            NamedKey::F5 => Key::Function(5),
            NamedKey::F6 => Key::Function(6),
            NamedKey::F7 => Key::Function(7),
            NamedKey::F8 => Key::Function(8),
            NamedKey::F9 => Key::Function(9),
            NamedKey::F10 => Key::Function(10),
            NamedKey::F11 => Key::Function(11),
            NamedKey::F12 => Key::Function(12),
            _ => Key::Other,
        },
        WKey::Character(c) => Key::Character(c.to_string()),
        _ => Key::Other,
    }
}

/// Abre una ventana con la vista que devuelve `root` y ejecuta el bucle de eventos.
pub fn run<V: View>(config: WindowConfig, root: impl FnOnce() -> V + 'static) {
    let event_loop = EventLoop::<AccessKitEvent>::with_user_event()
        .build()
        .expect("no se pudo crear el bucle de eventos");
    let mut shell = Shell {
        proxy: event_loop.create_proxy(),
        config,
        builder: Some(Box::new(move || root().boxed())),
        state: None,
    };
    event_loop
        .run_app(&mut shell)
        .expect("error en el bucle de eventos");
}

/// Portapapeles del sistema (X11 o Wayland). Si no está disponible se queda el de
/// memoria de `Ui`, que funciona dentro de la propia app.
struct SystemClipboard(arboard::Clipboard);

impl SystemClipboard {
    fn new() -> Option<Self> {
        match arboard::Clipboard::new() {
            Ok(c) => Some(Self(c)),
            Err(e) => {
                eprintln!("rustui: portapapeles del sistema no disponible: {e}");
                None
            }
        }
    }
}

impl rustui_core::clipboard::Clipboard for SystemClipboard {
    fn get(&mut self) -> Option<String> {
        self.0.get_text().ok()
    }

    fn set(&mut self, text: String) {
        if let Err(e) = self.0.set_text(text) {
            eprintln!("rustui: no se pudo copiar al portapapeles: {e}");
        }
    }
}
