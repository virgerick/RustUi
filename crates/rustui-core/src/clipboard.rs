//! Portapapeles. La plataforma instala el del sistema con [`crate::Ui::set_clipboard`];
//! por defecto (pruebas, renderizado sin ventana) se usa uno en memoria.

/// Acceso al portapapeles de texto.
pub trait Clipboard {
    fn get(&mut self) -> Option<String>;
    fn set(&mut self, text: String);
}

/// Portapapeles en memoria, propio de cada `Ui`.
#[derive(Default)]
pub struct MemoryClipboard(Option<String>);

impl Clipboard for MemoryClipboard {
    fn get(&mut self) -> Option<String> {
        self.0.clone()
    }

    fn set(&mut self, text: String) {
        self.0 = Some(text);
    }
}
