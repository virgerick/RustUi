use rustui_core::*;
use rustui_reactive::state;
use rustui_render::kurbo::{Point, Size};

fn center(ui: &Ui, id: NodeId) -> Point {
    ui.rect_of(id).center()
}

#[test]
fn button_click_runs_action() {
    let count = state(0);
    let mut ui = Ui::new(
        VStack::new((
            Text::new(move || format!("n = {}", count.get())),
            Button::new("+", move || count.update(|c| *c += 1)),
        )),
        Theme::light(),
    );
    ui.set_size(Size::new(400.0, 300.0));
    ui.update();
    let button = ui.children_of(ui.root())[1];
    let p = center(&ui, button);
    for _ in 0..3 {
        ui.click(p);
    }
    assert_eq!(count.get(), 3);
    let label = ui.children_of(ui.root())[0];
    let text = ui
        .widget::<rustui_core::views::text::TextWidget>(label)
        .unwrap();
    assert_eq!(text.text(), "n = 3");
}

#[test]
fn stack_layout_with_spacer() {
    let mut ui = Ui::new(
        HStack::new((
            Rectangle().frame().size(50, 20),
            Spacer::new(),
            Rectangle().frame().size(30, 20),
        ))
        .spacing(0.0)
        .frame()
        .max_width(f64::INFINITY),
        Theme::light(),
    );
    ui.set_size(Size::new(400.0, 100.0));
    ui.update();
    let frame = ui.root();
    let hstack = ui.children_of(frame)[0];
    let kids = ui.children_of(hstack);
    let (a, s, b) = (
        ui.rect_of(kids[0]),
        ui.rect_of(kids[1]),
        ui.rect_of(kids[2]),
    );
    assert_eq!(a.x0, 0.0);
    assert_eq!(a.width(), 50.0);
    assert_eq!(s.width(), 320.0);
    assert_eq!(b.x1, 400.0);
    // centrado vertical
    assert_eq!(a.y0, 40.0);
}

#[test]
fn padding_and_background_share_size() {
    let mut ui = Ui::new(
        Rectangle()
            .frame()
            .size(100, 40)
            .padding(10.0)
            .background(Rectangle()),
        Theme::light(),
    );
    ui.set_size(Size::new(400.0, 300.0));
    ui.update();
    let root = ui.root();
    let kids = ui.children_of(root);
    let (bg, content) = (ui.rect_of(kids[0]), ui.rect_of(kids[1]));
    assert_eq!(content.size(), Size::new(120.0, 60.0));
    assert_eq!(bg, content);
}

#[test]
fn stack_gives_minimums_first_then_extra_by_flexibility() {
    // Un hijo de ancho flexible entre 100 y 165 junto a un Spacer: con 300 de espacio,
    // el flexible debe recibir su máximo (165) y el Spacer el resto.
    let mut ui = Ui::new(
        HStack::new((
            Rectangle().frame().min_width(100).max_width(165).height(10),
            Spacer::new(),
        ))
        .spacing(0.0)
        .frame()
        .max_width(f64::INFINITY),
        Theme::light(),
    );
    ui.set_size(Size::new(300.0, 100.0));
    ui.update();
    let hstack = ui.children_of(ui.root())[0];
    let kids = ui.children_of(hstack);
    assert_eq!(ui.rect_of(kids[0]).width(), 165.0);
    assert_eq!(ui.rect_of(kids[1]).width(), 135.0);
}
