//! Environment tipado (equivalente a `@Environment` de SwiftUI).
//!
//! Los valores se propagan de padres a hijos durante la construcción de las vistas.
//! Cada tipo es su propia clave: `env.get::<Foreground>()`.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::rc::Rc;

use crate::style::{Color, Font};

#[derive(Clone, Default)]
pub struct Env {
    values: HashMap<TypeId, Rc<dyn Any>>,
}

impl Env {
    /// Devuelve el valor de tipo `T`, o su `Default` si nadie lo definió.
    pub fn get<T: Clone + Default + 'static>(&self) -> T {
        self.try_get::<T>().unwrap_or_default()
    }

    pub fn try_get<T: Clone + 'static>(&self) -> Option<T> {
        self.values
            .get(&TypeId::of::<T>())
            .and_then(|v| v.downcast_ref::<T>())
            .cloned()
    }

    pub fn set<T: 'static>(&mut self, value: T) {
        self.values.insert(TypeId::of::<T>(), Rc::new(value));
    }
}

/// Color de primer plano para texto y formas (`.foreground(...)`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Foreground(pub Color);

impl Default for Foreground {
    fn default() -> Self {
        Self(Color::PRIMARY)
    }
}

/// Fuente actual (`.font(...)`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct CurrentFont(pub Font);
