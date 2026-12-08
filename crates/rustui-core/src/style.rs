//! Colores semánticos, tema claro/oscuro, fuentes y tipos de alineación.

use rustui_render::peniko;

/// Color de la API. Los colores semánticos se resuelven contra el [`Theme`] al pintar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Color {
    Rgba(peniko::Color),
    Semantic(SemanticColor),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SemanticColor {
    Primary,
    Secondary,
    Accent,
    Background,
    OnAccent,
    Separator,
    Fill,
}

impl Color {
    pub const PRIMARY: Self = Self::Semantic(SemanticColor::Primary);
    pub const SECONDARY: Self = Self::Semantic(SemanticColor::Secondary);
    pub const ACCENT: Self = Self::Semantic(SemanticColor::Accent);
    pub const BACKGROUND: Self = Self::Semantic(SemanticColor::Background);
    pub const ON_ACCENT: Self = Self::Semantic(SemanticColor::OnAccent);
    pub const SEPARATOR: Self = Self::Semantic(SemanticColor::Separator);
    /// Relleno suave para superficies (tarjetas, campos).
    pub const FILL: Self = Self::Semantic(SemanticColor::Fill);

    pub const WHITE: Self = Self::rgb8(255, 255, 255);
    pub const BLACK: Self = Self::rgb8(0, 0, 0);
    pub const RED: Self = Self::rgb8(255, 59, 48);
    pub const ORANGE: Self = Self::rgb8(255, 149, 0);
    pub const YELLOW: Self = Self::rgb8(255, 204, 0);
    pub const GREEN: Self = Self::rgb8(52, 199, 89);
    pub const BLUE: Self = Self::rgb8(0, 122, 255);
    pub const PURPLE: Self = Self::rgb8(175, 82, 222);
    pub const GRAY: Self = Self::rgb8(142, 142, 147);
    pub const CLEAR: Self = Self::Rgba(peniko::Color::from_rgba8(0, 0, 0, 0));

    pub const fn rgb8(r: u8, g: u8, b: u8) -> Self {
        Self::Rgba(peniko::Color::from_rgb8(r, g, b))
    }

    pub const fn rgba8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self::Rgba(peniko::Color::from_rgba8(r, g, b, a))
    }

    /// Resuelve el color concreto según el tema actual.
    pub fn resolve(&self, theme: &Theme) -> peniko::Color {
        match self {
            Color::Rgba(c) => *c,
            Color::Semantic(s) => match s {
                SemanticColor::Primary => theme.primary,
                SemanticColor::Secondary => theme.secondary,
                SemanticColor::Accent => theme.accent,
                SemanticColor::Background => theme.background,
                SemanticColor::OnAccent => theme.on_accent,
                SemanticColor::Separator => theme.separator,
                SemanticColor::Fill => theme.fill,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ColorScheme {
    #[default]
    Light,
    Dark,
}

/// Paleta concreta para un esquema de color.
#[derive(Clone, Debug)]
pub struct Theme {
    pub scheme: ColorScheme,
    pub primary: peniko::Color,
    pub secondary: peniko::Color,
    pub accent: peniko::Color,
    pub background: peniko::Color,
    pub on_accent: peniko::Color,
    pub separator: peniko::Color,
    pub fill: peniko::Color,
}

impl Theme {
    pub fn light() -> Self {
        Self {
            scheme: ColorScheme::Light,
            primary: peniko::Color::from_rgb8(20, 20, 22),
            secondary: peniko::Color::from_rgb8(110, 110, 115),
            accent: peniko::Color::from_rgb8(0, 122, 255),
            background: peniko::Color::from_rgb8(250, 250, 252),
            on_accent: peniko::Color::from_rgb8(255, 255, 255),
            separator: peniko::Color::from_rgb8(220, 220, 225),
            fill: peniko::Color::from_rgb8(236, 236, 240),
        }
    }

    pub fn dark() -> Self {
        Self {
            scheme: ColorScheme::Dark,
            primary: peniko::Color::from_rgb8(242, 242, 247),
            secondary: peniko::Color::from_rgb8(152, 152, 159),
            accent: peniko::Color::from_rgb8(10, 132, 255),
            background: peniko::Color::from_rgb8(28, 28, 30),
            on_accent: peniko::Color::from_rgb8(255, 255, 255),
            separator: peniko::Color::from_rgb8(56, 56, 60),
            fill: peniko::Color::from_rgb8(44, 44, 46),
        }
    }

    pub fn for_scheme(scheme: ColorScheme) -> Self {
        match scheme {
            ColorScheme::Light => Self::light(),
            ColorScheme::Dark => Self::dark(),
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::light()
    }
}

/// Mezcla lineal entre dos colores (en sRGB).
pub fn mix(a: peniko::Color, b: peniko::Color, t: f32) -> peniko::Color {
    a.lerp_rect(b, t)
}

/// Fuente con tamaño y peso. Los constructores siguen la escala tipográfica de SwiftUI.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Font {
    pub size: f32,
    pub weight: f32,
}

impl Font {
    pub const fn new(size: f32) -> Self {
        Self {
            size,
            weight: 400.0,
        }
    }
    pub const fn large_title() -> Self {
        Self {
            size: 34.0,
            weight: 700.0,
        }
    }
    pub const fn title() -> Self {
        Self {
            size: 28.0,
            weight: 700.0,
        }
    }
    pub const fn title2() -> Self {
        Self {
            size: 22.0,
            weight: 600.0,
        }
    }
    pub const fn headline() -> Self {
        Self {
            size: 17.0,
            weight: 600.0,
        }
    }
    pub const fn body() -> Self {
        Self {
            size: 15.0,
            weight: 400.0,
        }
    }
    pub const fn callout() -> Self {
        Self {
            size: 14.0,
            weight: 400.0,
        }
    }
    pub const fn caption() -> Self {
        Self {
            size: 12.0,
            weight: 400.0,
        }
    }
    pub const fn bold(self) -> Self {
        Self {
            weight: 700.0,
            ..self
        }
    }
    pub const fn weight(self, weight: f32) -> Self {
        Self { weight, ..self }
    }
    pub const fn size(self, size: f32) -> Self {
        Self { size, ..self }
    }
}

impl Default for Font {
    fn default() -> Self {
        Self::body()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HorizontalAlignment {
    Leading,
    #[default]
    Center,
    Trailing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum VerticalAlignment {
    Top,
    #[default]
    Center,
    Bottom,
}

impl HorizontalAlignment {
    pub(crate) fn factor(self) -> f64 {
        match self {
            Self::Leading => 0.0,
            Self::Center => 0.5,
            Self::Trailing => 1.0,
        }
    }
}

impl VerticalAlignment {
    pub(crate) fn factor(self) -> f64 {
        match self {
            Self::Top => 0.0,
            Self::Center => 0.5,
            Self::Bottom => 1.0,
        }
    }
}

/// Alineación en dos ejes (para `ZStack`, `frame`, etc.).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Alignment {
    pub horizontal: HorizontalAlignment,
    pub vertical: VerticalAlignment,
}

impl Alignment {
    pub const fn new(horizontal: HorizontalAlignment, vertical: VerticalAlignment) -> Self {
        Self {
            horizontal,
            vertical,
        }
    }
    pub const CENTER: Self = Self::new(HorizontalAlignment::Center, VerticalAlignment::Center);
    pub const TOP: Self = Self::new(HorizontalAlignment::Center, VerticalAlignment::Top);
    pub const BOTTOM: Self = Self::new(HorizontalAlignment::Center, VerticalAlignment::Bottom);
    pub const LEADING: Self = Self::new(HorizontalAlignment::Leading, VerticalAlignment::Center);
    pub const TRAILING: Self = Self::new(HorizontalAlignment::Trailing, VerticalAlignment::Center);
    pub const TOP_LEADING: Self = Self::new(HorizontalAlignment::Leading, VerticalAlignment::Top);
    pub const TOP_TRAILING: Self = Self::new(HorizontalAlignment::Trailing, VerticalAlignment::Top);
    pub const BOTTOM_LEADING: Self =
        Self::new(HorizontalAlignment::Leading, VerticalAlignment::Bottom);
    pub const BOTTOM_TRAILING: Self =
        Self::new(HorizontalAlignment::Trailing, VerticalAlignment::Bottom);
}

/// Márgenes por lado.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Insets {
    pub top: f64,
    pub leading: f64,
    pub bottom: f64,
    pub trailing: f64,
}

impl Insets {
    pub const fn all(v: f64) -> Self {
        Self {
            top: v,
            leading: v,
            bottom: v,
            trailing: v,
        }
    }
    pub const fn symmetric(vertical: f64, horizontal: f64) -> Self {
        Self {
            top: vertical,
            leading: horizontal,
            bottom: vertical,
            trailing: horizontal,
        }
    }
    pub const fn horizontal(v: f64) -> Self {
        Self::symmetric(0.0, v)
    }
    pub const fn vertical(v: f64) -> Self {
        Self::symmetric(v, 0.0)
    }
    pub(crate) fn width(&self) -> f64 {
        self.leading + self.trailing
    }
    pub(crate) fn height(&self) -> f64 {
        self.top + self.bottom
    }
}

impl From<f64> for Insets {
    fn from(v: f64) -> Self {
        Self::all(v)
    }
}

impl From<f32> for Insets {
    fn from(v: f32) -> Self {
        Self::all(v as f64)
    }
}

impl From<i32> for Insets {
    fn from(v: i32) -> Self {
        Self::all(v as f64)
    }
}
