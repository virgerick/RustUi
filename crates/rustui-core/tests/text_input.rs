use rustui_core::views::text_input::TextInputWidget;
use rustui_core::{Key, Modifiers, TextEditor, TextField, Theme, Ui, View};
use rustui_reactive::state;
use rustui_render::kurbo::{Point, Size};

fn ui_for(view: impl View, size: Size) -> Ui {
    let mut ui = Ui::new(view, Theme::light());
    ui.set_size(size);
    ui.update();
    ui
}

fn ctrl() -> Modifiers {
    Modifiers {
        ctrl: true,
        meta: cfg!(target_os = "macos"),
        ..Default::default()
    }
}
fn shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..Default::default()
    }
}
fn ctrl_shift() -> Modifiers {
    Modifiers {
        shift: true,
        ..ctrl()
    }
}
fn ch(c: &str) -> Key {
    Key::Character(c.into())
}

fn field(ui: &Ui) -> (rustui_core::NodeId, &TextInputWidget) {
    let id = ui.find_all::<TextInputWidget>()[0];
    (id, ui.widget::<TextInputWidget>(id).unwrap())
}

#[test]
fn word_movement_selection_and_deletion() {
    let s = state(String::new());
    let mut ui = ui_for(TextField::new("", s), Size::new(300.0, 40.0));
    let id = field(&ui).0;
    ui.click(ui.rect_of(id).center());
    ui.type_text("uno dos tres");

    // Ctrl+Izquierda salta palabras; Ctrl+Shift+Izquierda selecciona la anterior.
    ui.press_with(Key::ArrowLeft, ctrl());
    assert_eq!(field(&ui).1.selection(), 8..8);
    ui.press_with(Key::ArrowLeft, ctrl_shift());
    assert_eq!(field(&ui).1.selection(), 4..8);
    // Escribir reemplaza la selección.
    ui.type_text("2 ");
    assert_eq!(s.get(), "uno 2 tres");

    // Ctrl+Retroceso borra la palabra anterior.
    ui.press_with(Key::End, Modifiers::default());
    ui.press_with(Key::Backspace, ctrl());
    assert_eq!(s.get(), "uno 2 ");
    // Shift+Inicio selecciona hasta el principio de la línea.
    ui.press_with(Key::Home, shift());
    assert_eq!(field(&ui).1.selection(), 0..6);
    // Con selección, la flecha derecha colapsa al final.
    ui.press(Key::ArrowRight);
    assert_eq!(field(&ui).1.selection(), 6..6);
    // Retroceso borra un grafema completo (emoji compuesto).
    ui.type_text("👍🏽");
    ui.press(Key::Backspace);
    assert_eq!(s.get(), "uno 2 ");
}

#[test]
fn clipboard_copy_cut_paste() {
    let s = state("hola mundo".to_string());
    let mut ui = ui_for(TextField::new("", s), Size::new(300.0, 40.0));
    let id = field(&ui).0;
    ui.click(ui.rect_of(id).center());
    ui.press_with(ch("a"), ctrl());
    ui.press_with(ch("c"), ctrl());
    ui.press_with(Key::End, Modifiers::default());
    ui.type_text(" ");
    ui.press_with(ch("v"), ctrl());
    assert_eq!(s.get(), "hola mundo hola mundo");

    // Cortar las primeras 5 letras y pegarlas al final.
    ui.widget_mut::<TextInputWidget>(id, |w| w.select(0..5));
    ui.press_with(ch("x"), ctrl());
    assert_eq!(s.get(), "mundo hola mundo");
    ui.press_with(Key::End, ctrl());
    ui.press_with(ch("v"), ctrl());
    assert_eq!(s.get(), "mundo hola mundohola ");

    // En una línea, los saltos pegados se vuelven espacios.
    ui.set_clipboard_text("a\nb");
    ui.press_with(ch("v"), ctrl());
    assert_eq!(s.get(), "mundo hola mundohola a b");
}

#[test]
fn undo_groups_typing_and_redo() {
    let s = state(String::new());
    let mut ui = ui_for(TextField::new("", s), Size::new(300.0, 40.0));
    let id = field(&ui).0;
    ui.click(ui.rect_of(id).center());
    for c in ["h", "o", "l", "a", " ", "m", "u", "n", "d", "o"] {
        ui.type_text(c);
    }
    ui.press(Key::Backspace);
    assert_eq!(s.get(), "hola mund");
    ui.press_with(ch("z"), ctrl()); // deshace el borrado
    assert_eq!(s.get(), "hola mundo");
    ui.press_with(ch("z"), ctrl()); // deshace " mundo" (una palabra = un paso)
    assert_eq!(s.get(), "hola");
    ui.press_with(ch("z"), ctrl());
    assert_eq!(s.get(), "");
    assert!(!field(&ui).1.can_undo());
    ui.press_with(ch("z"), ctrl_shift());
    assert_eq!(s.get(), "hola");
    ui.press_with(ch("y"), ctrl());
    assert_eq!(s.get(), "hola mundo");
}

#[test]
fn double_and_triple_click() {
    let s = state("uno dos tres".to_string());
    let mut ui = ui_for(TextField::new("", s), Size::new(300.0, 40.0));
    let id = field(&ui).0;
    let r = ui.rect_of(id);
    // Sobre "dos": el texto empieza en x0 + 9 (relleno).
    let p = Point::new(r.x0 + 9.0 + 40.0, r.center().y);
    ui.click(p);
    ui.click(p);
    assert_eq!(field(&ui).1.selection(), 4..7, "doble clic: palabra");
    ui.click(p);
    assert_eq!(field(&ui).1.selection(), 0..12, "triple clic: todo");
    // Pasado el tiempo de doble clic vuelve a ser un clic simple.
    ui.advance_time(1.0);
    ui.click(p);
    assert!(field(&ui).1.selection().is_empty());
}

#[test]
fn text_editor_multiline() {
    let s = state(String::new());
    let mut ui = ui_for(
        TextEditor::new(s).placeholder("Notas"),
        Size::new(200.0, 300.0),
    );
    let id = field(&ui).0;
    // Ocupa la altura propuesta.
    assert!(ui.rect_of(id).height() > 250.0);
    ui.click(ui.rect_of(id).center());
    ui.type_text("primera");
    ui.press(Key::Enter);
    ui.type_text("segunda línea");
    assert_eq!(s.get(), "primera\nsegunda línea");
    // Arriba/abajo cambian de línea conservando la columna aproximada.
    ui.press(Key::ArrowUp);
    let sel = field(&ui).1.selection();
    assert!(sel.start <= 7, "{sel:?}");
    ui.press(Key::ArrowDown);
    assert!(field(&ui).1.selection().start > 8);
    // Ctrl+Inicio va al principio del texto.
    ui.press_with(Key::Home, ctrl());
    assert_eq!(field(&ui).1.selection(), 0..0);

    // Texto largo: se ajusta al ancho (más de una línea visual sin saltos).
    s.set("palabra ".repeat(40));
    ui.update();
    ui.press_with(Key::End, ctrl());
    ui.press(Key::Home);
    assert!(
        field(&ui).1.selection().start > 0,
        "Inicio va al inicio de la línea visual"
    );
}
