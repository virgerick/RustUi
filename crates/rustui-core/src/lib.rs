//! Núcleo de RustUi: vistas declarativas, árbol retenido de nodos, layout y eventos.

pub use accesskit;

pub mod a11y;
pub mod animation;
pub mod clipboard;
pub mod env;
pub mod inspector;
pub mod style;
pub mod ui;
pub mod view;
pub mod views;
pub mod widget;

pub use animation::{Animation, Edge, Transition, with_animation};
pub use env::{CurrentFont, Env, Foreground};
pub use style::{
    Alignment, Color, ColorScheme, Font, HorizontalAlignment, Insets, Theme, VerticalAlignment,
};
pub use ui::Ui;
pub use view::{AnyView, View, ViewExt, ViewSeq};
pub use views::button::{Button, ButtonStyle};
pub use views::controls::{Slider, TextField, Toggle, ToggleStyle};
pub use views::dynamic::{ForEach, dyn_view, when};
pub use views::grid::{Grid, GridItem, GridRow};
pub use views::image::{ContentMode, Image, Interpolation};
pub use views::lazy::{LazyVGrid, LazyVStack};
pub use views::navigation::{NavigationLink, NavigationPath, NavigationSplitView, NavigationStack};
pub use views::presentation::{Alert, ButtonRole};
pub use views::scroll::ScrollView;
pub use views::shape::{Capsule, Circle, Rectangle, RoundedRectangle, Shape};
pub use views::stack::{Divider, HStack, Spacer, VStack, ZStack};
pub use views::tabs::TabView;
pub use views::text::{IntoText, Text};
pub use views::text_input::TextEditor;
pub use widget::{
    Axis, BuildCx, CursorShape, EventCx, Key, KeyEvent, LayoutCx, Modifiers, NodeId, PaintCx,
    PointerEvent, PointerKind, Proposal, TreeUpdater, UpdateCx, Updater, Widget,
};
