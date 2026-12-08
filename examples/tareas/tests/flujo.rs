//! Prueba de punta a punta del ejemplo, sin ventana.

use rustui::core::views::controls::{TextFieldWidget, ToggleWidget};
use rustui::core::views::text::TextWidget;
use rustui::core::{Key, Theme, Ui};
use rustui::render::kurbo::Size;

fn textos(ui: &Ui) -> Vec<String> {
    ui.find_all::<TextWidget>()
        .into_iter()
        .map(|id| ui.widget::<TextWidget>(id).unwrap().text().to_owned())
        .collect()
}

fn tiene(ui: &Ui, s: &str) -> bool {
    textos(ui).iter().any(|t| t == s)
}

fn boton(ui: &Ui, titulo: &str) -> rustui::core::NodeId {
    ui
        .find_all::<TextWidget>()
        .into_iter()
        .find(|&id| ui.widget::<TextWidget>(id).unwrap().text() == titulo)
        .unwrap_or_else(|| panic!("no hay texto {titulo:?}"))
}

#[test]
fn agregar_marcar_filtrar_eliminar_y_persistir() {
    let dir = std::env::temp_dir().join(format!("rustui-tareas-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ruta = dir.join("tareas.txt");
    let _ = std::fs::remove_file(&ruta);

    let mut ui = Ui::new(tareas::app(Some(ruta.clone())), Theme::light());
    ui.set_size(Size::new(460.0, 560.0));
    ui.update();
    assert!(tiene(&ui, "No hay tareas aquí"));

    // Agregar dos tareas con teclado: clic en el campo, escribir, Enter.
    let campo = ui.find_all::<TextFieldWidget>()[0];
    ui.click(ui.rect_of(campo).center());
    ui.type_text("Comprar pan");
    ui.press(Key::Enter);
    ui.type_text("Lavar ropa");
    ui.press(Key::Enter);
    assert!(tiene(&ui, "Comprar pan") && tiene(&ui, "Lavar ropa"));
    assert!(!tiene(&ui, "No hay tareas aquí"));
    assert_eq!(ui.widget::<TextFieldWidget>(campo).unwrap().text(), "");
    assert!(tiene(&ui, "2 pendientes"));

    // Marcar la primera.
    let casilla = ui.find_all::<ToggleWidget>()[0];
    ui.click(ui.rect_of(casilla).center());
    assert!(tiene(&ui, "1 pendiente"));
    assert_eq!(
        std::fs::read_to_string(&ruta).unwrap(),
        "1\tComprar pan\n0\tLavar ropa\n"
    );

    // Filtrar pendientes: solo queda "Lavar ropa".
    ui.click(ui.rect_of(boton(&ui, "Pendientes")).center());
    assert!(!tiene(&ui, "Comprar pan") && tiene(&ui, "Lavar ropa"));
    ui.click(ui.rect_of(boton(&ui, "Todas")).center());
    assert!(tiene(&ui, "Comprar pan"));

    // Borrar hechas.
    ui.click(ui.rect_of(boton(&ui, "Borrar hechas")).center());
    assert!(!tiene(&ui, "Comprar pan"));

    // Eliminar con la ✕ de la fila restante.
    ui.click(ui.rect_of(boton(&ui, "✕")).center());
    assert!(tiene(&ui, "No hay tareas aquí"));
    assert_eq!(std::fs::read_to_string(&ruta).unwrap(), "");

    // Recargar desde el archivo.
    std::fs::write(&ruta, "0\tDe disco\n").unwrap();
    drop(ui);
    let mut ui = Ui::new(tareas::app(Some(ruta.clone())), Theme::light());
    ui.set_size(Size::new(460.0, 560.0));
    ui.update();
    assert!(tiene(&ui, "De disco"));
    let _ = std::fs::remove_dir_all(&dir);
}
