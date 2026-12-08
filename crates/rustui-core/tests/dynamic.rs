use rustui_core::views::controls::{SliderWidget, TextFieldWidget, ToggleWidget};
use rustui_core::views::text::TextWidget;
use rustui_core::*;
use rustui_reactive::{Signal, state};
use rustui_render::kurbo::Size;

fn ui_for(view: impl View) -> Ui {
    let mut ui = Ui::new(view, Theme::light());
    ui.set_size(Size::new(400.0, 600.0));
    ui.update();
    ui
}

fn texts(ui: &Ui) -> Vec<String> {
    ui.find_all::<TextWidget>()
        .into_iter()
        .map(|id| ui.widget::<TextWidget>(id).unwrap().text().to_owned())
        .collect()
}

#[test]
fn when_switches_branches_and_frees_old_nodes() {
    let show = state(true);
    let mut ui = ui_for(VStack::new((
        Text::new("arriba"),
        when(move || show.get(), || Text::new("sí")).otherwise(|| Text::new("no")),
    )));
    assert_eq!(texts(&ui), ["arriba", "sí"]);
    let si = ui.find_all::<TextWidget>()[1];

    show.set(false);
    ui.update();
    assert_eq!(texts(&ui), ["arriba", "no"]);
    assert!(
        !ui.contains(si),
        "el nodo de la rama anterior debe liberarse"
    );
}

#[test]
fn hidden_branch_takes_no_space_in_stack() {
    let show = state(false);
    let mut ui = ui_for(
        VStack::new((
            Rectangle().frame().size(10, 10),
            when(move || show.get(), || Rectangle().frame().size(10, 10)),
            Rectangle().frame().size(10, 10),
        ))
        .spacing(5.0),
    );
    assert_eq!(ui.rect_of(ui.root()).height(), 25.0);
    show.set(true);
    ui.update();
    assert_eq!(ui.rect_of(ui.root()).height(), 40.0);
}

#[derive(Clone)]
struct Item {
    id: u32,
    name: &'static str,
}

#[test]
fn for_each_keeps_rows_by_key() {
    let items = state(vec![
        Item { id: 1, name: "a" },
        Item { id: 2, name: "b" },
        Item { id: 3, name: "c" },
    ]);
    let mut ui = ui_for(VStack::new(ForEach::new(
        move || items.get(),
        |i| i.id,
        |i| Text::new(i.name),
    )));
    assert_eq!(texts(&ui), ["a", "b", "c"]);
    let nodes = ui.find_all::<TextWidget>();

    // Reordenar y quitar: las filas sobrevivientes conservan su nodo.
    items.set(vec![
        Item { id: 3, name: "c" },
        Item { id: 1, name: "a" },
        Item { id: 4, name: "d" },
    ]);
    ui.update();
    assert_eq!(texts(&ui), ["c", "a", "d"]);
    let after = ui.find_all::<TextWidget>();
    assert_eq!(after[0], nodes[2]);
    assert_eq!(after[1], nodes[0]);
    assert!(!ui.contains(nodes[1]));
}

#[test]
fn removed_rows_dispose_their_signals() {
    let items = state(vec![1u32, 2]);
    let row_signals: Signal<Vec<Signal<u32>>> = state(Vec::new());
    let mut ui = ui_for(VStack::new(ForEach::new(
        move || items.get(),
        |i| *i,
        move |i| {
            let local = state(i);
            row_signals.update(|v| v.push(local));
            Text::new(move || local.get().to_string())
        },
    )));
    let sigs = row_signals.get();
    assert!(sigs.iter().all(|s| s.is_alive()));
    items.set(vec![2]);
    ui.update();
    assert!(!sigs[0].is_alive());
    assert!(sigs[1].is_alive());
}

#[test]
fn text_field_typing_updates_binding() {
    let name = state(String::new());
    let submitted = state(0);
    let mut ui =
        ui_for(TextField::new("Nombre", name).on_submit(move || submitted.update(|n| *n += 1)));
    let field = ui.find_all::<TextFieldWidget>()[0];
    ui.click(ui.rect_of(field).center());
    assert_eq!(ui.focused(), Some(field));

    ui.type_text("Hola");
    ui.type_text(" mundo");
    assert_eq!(name.get(), "Hola mundo");
    ui.press(Key::Backspace);
    assert_eq!(name.get(), "Hola mund");
    ui.press(Key::Home);
    ui.type_text("¡");
    assert_eq!(name.get(), "¡Hola mund");
    ui.press(Key::Enter);
    assert_eq!(submitted.get(), 1);

    // Cambio externo
    name.set(String::new());
    ui.update();
    assert_eq!(ui.widget::<TextFieldWidget>(field).unwrap().text(), "");
}

#[test]
fn tab_moves_focus_and_space_activates() {
    let on = state(false);
    let clicks = state(0);
    let mut ui = ui_for(VStack::new((
        Button::new("uno", move || clicks.update(|c| *c += 1)),
        Toggle::new("Activar", on),
    )));
    ui.press(Key::Tab);
    ui.press(Key::Space);
    assert_eq!(clicks.get(), 1);
    ui.press(Key::Tab);
    ui.press(Key::Space);
    assert!(on.get());
    let toggle = ui.find_all::<ToggleWidget>()[0];
    assert!(ui.widget::<ToggleWidget>(toggle).unwrap().is_on());
    ui.press(Key::Tab); // vuelve al botón
    ui.press(Key::Enter);
    assert_eq!(clicks.get(), 2);
}

#[test]
fn slider_click_and_keys() {
    let v = state(0.0);
    let mut ui = ui_for(Slider::new(v, 0.0..=100.0).step(1.0).frame().width(220));
    let slider = ui.find_all::<SliderWidget>()[0];
    let r = ui.rect_of(slider);
    ui.click(r.center());
    assert_eq!(v.get(), 50.0);
    ui.press(Key::ArrowRight);
    assert_eq!(v.get(), 51.0);
    ui.press(Key::End);
    assert_eq!(v.get(), 100.0);
}
