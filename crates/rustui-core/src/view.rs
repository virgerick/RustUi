//! El trait [`View`], secuencias de vistas (equivalente a `@ViewBuilder`) y modificadores.

use std::rc::Rc;

use crate::env::{CurrentFont, Foreground};
use crate::style::{Alignment, Color, Font, Insets};
use crate::views::modifiers::{Background, Frame, OnTap, Padding};
use crate::widget::{BuildCx, NodeId};

/// Una descripción declarativa de interfaz. Se construye **una sola vez** y produce un nodo
/// retenido; las partes dinámicas se actualizan mediante señales, no reconstruyendo la vista.
pub trait View: 'static {
    fn build(self, cx: &mut BuildCx) -> NodeId;

    /// Borra el tipo concreto de la vista (útil para ramas con tipos distintos).
    fn boxed(self) -> AnyView
    where
        Self: Sized,
    {
        AnyView(Box::new(move |cx| self.build(cx)))
    }
}

/// Vista con tipo borrado.
pub struct AnyView(Box<dyn FnOnce(&mut BuildCx) -> NodeId>);

impl View for AnyView {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        (self.0)(cx)
    }
    fn boxed(self) -> AnyView {
        self
    }
}

/// Secuencia de vistas hijas: una vista, una tupla de vistas o un `Vec`.
pub trait ViewSeq: 'static {
    fn build_seq(self, cx: &mut BuildCx, out: &mut Vec<NodeId>);
}

impl<V: View> ViewSeq for V {
    fn build_seq(self, cx: &mut BuildCx, out: &mut Vec<NodeId>) {
        out.push(self.build(cx));
    }
}

impl<V: View> ViewSeq for Vec<V> {
    fn build_seq(self, cx: &mut BuildCx, out: &mut Vec<NodeId>) {
        for v in self {
            out.push(v.build(cx));
        }
    }
}

impl ViewSeq for () {
    fn build_seq(self, _cx: &mut BuildCx, _out: &mut Vec<NodeId>) {}
}

macro_rules! impl_view_seq_tuple {
    ($($t:ident),+) => {
        impl<$($t: ViewSeq),+> ViewSeq for ($($t,)+) {
            #[allow(non_snake_case)]
            fn build_seq(self, cx: &mut BuildCx, out: &mut Vec<NodeId>) {
                let ($($t,)+) = self;
                $( $t.build_seq(cx, out); )+
            }
        }
    };
}

impl_view_seq_tuple!(A);
impl_view_seq_tuple!(A, B);
impl_view_seq_tuple!(A, B, C);
impl_view_seq_tuple!(A, B, C, D);
impl_view_seq_tuple!(A, B, C, D, E);
impl_view_seq_tuple!(A, B, C, D, E, F);
impl_view_seq_tuple!(A, B, C, D, E, F, G);
impl_view_seq_tuple!(A, B, C, D, E, F, G, H);
impl_view_seq_tuple!(A, B, C, D, E, F, G, H, I);
impl_view_seq_tuple!(A, B, C, D, E, F, G, H, I, J);
impl_view_seq_tuple!(A, B, C, D, E, F, G, H, I, J, K);
impl_view_seq_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
impl_view_seq_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M);
impl_view_seq_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N);
impl_view_seq_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O);
impl_view_seq_tuple!(A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P);

/// Vista que modifica el environment para su contenido (`.foreground`, `.font`, `.environment`).
pub struct EnvModifier<V> {
    content: V,
    change: Box<dyn FnOnce(&mut crate::env::Env)>,
}

impl<V: View> View for EnvModifier<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let content = self.content;
        cx.with_env(self.change, move |cx| content.build(cx))
    }
}

/// Modificadores disponibles para cualquier vista. El orden importa, como en SwiftUI:
/// `.padding(8).background(..)` no es lo mismo que `.background(..).padding(8)`.
pub trait ViewExt: View + Sized {
    /// Agrega espacio alrededor de la vista.
    fn padding(self, insets: impl Into<Insets>) -> Padding<Self> {
        Padding::new(self, insets.into())
    }

    /// Envuelve la vista en un marco configurable: `.frame().width(100).max_width(f64::INFINITY)`.
    fn frame(self) -> Frame<Self> {
        Frame::new(self)
    }

    /// Dibuja `background` detrás de la vista, con el tamaño de la vista.
    fn background<B: View>(self, background: B) -> Background<B, Self> {
        Background::new(background, self, false)
    }

    /// Dibuja `overlay` encima de la vista, con el tamaño de la vista.
    fn overlay<O: View>(self, overlay: O) -> Background<Self, O> {
        Background::new(self, overlay, true)
    }

    /// Color de primer plano para el texto y las formas contenidas.
    fn foreground(self, color: Color) -> EnvModifier<Self> {
        self.environment(Foreground(color))
    }

    /// Fuente para el texto contenido.
    fn font(self, font: Font) -> EnvModifier<Self> {
        self.environment(CurrentFont(font))
    }

    /// Inyecta un valor en el environment de la vista y sus descendientes.
    fn environment<T: 'static>(self, value: T) -> EnvModifier<Self> {
        EnvModifier {
            content: self,
            change: Box::new(move |env| env.set(value)),
        }
    }

    /// Ejecuta `action` al hacer clic/tap sobre la vista.
    fn on_tap(self, action: impl Fn() + 'static) -> OnTap<Self> {
        OnTap::new(self, Rc::new(action))
    }

    /// Usa el tamaño ideal de la vista sin importar lo que se le proponga (un texto no
    /// se parte en líneas). Puede salirse del espacio disponible.
    fn fixed_size(self) -> crate::views::modifiers::FixedSize<Self> {
        crate::views::modifiers::FixedSize { content: self }
    }

    /// Pinta esta vista con el tema claro u oscuro, sin importar el de la ventana
    /// (útil en previews y capturas). Agrega `.background(Rectangle().fill(Color::BACKGROUND))`
    /// dentro si necesitas también el fondo del tema.
    fn color_scheme(
        self,
        scheme: crate::style::ColorScheme,
    ) -> crate::views::modifiers::ColorSchemed<Self> {
        crate::views::modifiers::ColorSchemed {
            content: self,
            scheme,
        }
    }

    /// Presenta `content` en una hoja modal mientras `presented` sea `true`. Se cierra con
    /// Escape, tocando el fondo o poniendo `presented` en `false`.
    fn sheet<C: View>(
        self,
        presented: rustui_reactive::Signal<bool>,
        content: impl Fn() -> C + 'static,
    ) -> crate::views::presentation::Presenting<Self> {
        crate::views::presentation::Presenting::new(
            self,
            presented,
            crate::views::presentation::sheet_layer(presented, content),
        )
    }

    /// Muestra una alerta mientras `presented` sea `true`.
    fn alert(
        self,
        presented: rustui_reactive::Signal<bool>,
        alert: crate::views::presentation::Alert,
    ) -> crate::views::presentation::Presenting<Self> {
        crate::views::presentation::Presenting::new(
            self,
            presented,
            crate::views::presentation::alert_layer(presented, alert),
        )
    }

    /// Título de la pantalla en la barra del [`crate::NavigationStack`] que la contiene.
    fn navigation_title(
        self,
        title: impl Into<String>,
    ) -> crate::views::navigation::NavigationTitle<Self> {
        crate::views::navigation::NavigationTitle {
            content: self,
            title: title.into(),
        }
    }

    /// Anima los cambios de layout de esta vista y su contenido cuando cambia el estado.
    fn animation(self, animation: crate::animation::Animation) -> crate::animation::Animated<Self> {
        crate::animation::Animated {
            content: self,
            animation,
        }
    }

    /// Cómo entra y sale esta vista cuando aparece o desaparece durante un cambio animado.
    fn transition(
        self,
        transition: crate::animation::Transition,
    ) -> crate::animation::Transitioned<Self> {
        crate::animation::Transitioned {
            content: self,
            transition,
        }
    }

    /// Nombre que leen los lectores de pantalla (reemplaza al texto visible).
    fn accessibility_label(self, label: impl Into<String>) -> crate::a11y::Accessibility<Self> {
        crate::a11y::Accessibility {
            content: self,
            props: crate::a11y::A11yOverride {
                label: Some(label.into()),
                ..Default::default()
            },
        }
    }

    /// Descripción adicional que leen los lectores de pantalla.
    fn accessibility_hint(self, hint: impl Into<String>) -> crate::a11y::Accessibility<Self> {
        crate::a11y::Accessibility {
            content: self,
            props: crate::a11y::A11yOverride {
                hint: Some(hint.into()),
                ..Default::default()
            },
        }
    }

    /// Rol que anuncian los lectores de pantalla, en lugar del del control
    /// (p. ej. `Role::Tab` para un botón que actúa como pestaña).
    fn accessibility_role(self, role: accesskit::Role) -> crate::a11y::Accessibility<Self> {
        crate::a11y::Accessibility {
            content: self,
            props: crate::a11y::A11yOverride {
                role: Some(role),
                ..Default::default()
            },
        }
    }

    /// Estado "seleccionado" para los lectores de pantalla (se evalúa en cada envío).
    fn accessibility_selected(
        self,
        selected: impl Fn() -> bool + 'static,
    ) -> crate::a11y::Accessibility<Self> {
        crate::a11y::Accessibility {
            content: self,
            props: crate::a11y::A11yOverride {
                selected: Some(std::rc::Rc::new(selected)),
                ..Default::default()
            },
        }
    }

    /// Oculta la vista (y sus descendientes) a los lectores de pantalla; p. ej. decoraciones.
    fn accessibility_hidden(self) -> crate::a11y::Accessibility<Self> {
        crate::a11y::Accessibility {
            content: self,
            props: crate::a11y::A11yOverride {
                hidden: true,
                ..Default::default()
            },
        }
    }

    /// Atajo para `.frame().alignment(a)` con tamaño máximo infinito.
    fn fill_max(self, alignment: Alignment) -> Frame<Self> {
        Frame::new(self)
            .max_width(f64::INFINITY)
            .max_height(f64::INFINITY)
            .alignment(alignment)
    }
}

impl<V: View> ViewExt for V {}
