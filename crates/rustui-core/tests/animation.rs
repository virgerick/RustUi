use rustui_core::*;
use rustui_reactive::state;
use rustui_render::kurbo::Size;

fn ui(view: impl View) -> Ui {
    let mut ui = Ui::new(view, Theme::light());
    ui.set_size(Size::new(400.0, 400.0));
    ui.update();
    ui
}

#[test]
fn curves_start_and_end() {
    for a in [
        Animation::linear(0.3),
        Animation::ease_in_out(0.3),
        Animation::smooth(),
        Animation::bouncy(),
    ] {
        assert_eq!(a.progress(0.0).0, 0.0);
        let (v, done) = a.progress(a.total_duration());
        assert!(done && v == 1.0);
    }
    // Un resorte con rebote se pasa del destino.
    let b = Animation::bouncy();
    let max = (0..100)
        .map(|i| b.progress(i as f64 * b.total_duration() / 100.0).0)
        .fold(0.0, f64::max);
    assert!(max > 1.0);
    assert_eq!(Animation::linear(1.0).delay(0.5).progress(0.75).0, 0.25);
}

#[test]
fn explicit_animation_interpolates_layout() {
    let ancho = state(50.0);
    let mut ui = ui(HStack::new((
        dyn_view(move || Rectangle().frame().size(ancho.get(), 20.0)),
        Text::new("fin"),
        Spacer::new(),
    )));
    let texto = ui.find_all::<views::text::TextWidget>()[0];
    let x0 = ui.rect_of(texto).x0;

    with_animation(Animation::linear(1.0), || ancho.set(150.0));
    ui.update();
    let x1 = ui.rect_of(texto).x0;
    assert_eq!(x1 - x0, 100.0, "el layout llega al destino de inmediato");
    assert!(ui.is_animating());
    assert_eq!(
        ui.shown_rect_of(texto).x0,
        x0,
        "pero se pinta desde el origen"
    );

    ui.advance_time(0.5);
    ui.update();
    assert_eq!(ui.shown_rect_of(texto).x0, x0 + 50.0);

    ui.advance_time(0.6);
    ui.update();
    assert!(!ui.is_animating());
    assert_eq!(ui.shown_rect_of(texto).x0, x1);

    // Sin animación: salta.
    ancho.set(50.0);
    ui.update();
    assert!(!ui.is_animating());
    assert_eq!(ui.shown_rect_of(texto).x0, x0);
}

#[test]
fn implicit_animation_only_on_state_changes() {
    let ancho = state(50.0);
    let mut ui = ui(HStack::new((
        dyn_view(move || Rectangle().frame().size(ancho.get(), 20.0)),
        Text::new("fin"),
        Spacer::new(),
    ))
    .animation(Animation::linear(1.0)));
    ancho.set(100.0);
    ui.update();
    assert!(ui.is_animating());
    ui.advance_time(2.0);
    ui.update();
    assert!(!ui.is_animating());

    // Redimensionar la ventana no anima.
    ui.set_size(Size::new(300.0, 300.0));
    ui.update();
    assert!(!ui.is_animating());
}

#[test]
fn transitions_keep_removed_views_until_done() {
    let visible = state(false);
    let mut ui = ui(VStack::new((
        when(
            move || visible.get(),
            || Text::new("hola").transition(Transition::opacity()),
        ),
        Text::new("abajo"),
    )));
    let texts = |ui: &Ui| {
        ui.find_all::<views::text::TextWidget>()
            .into_iter()
            .map(|t| {
                ui.widget::<views::text::TextWidget>(t)
                    .unwrap()
                    .text()
                    .to_string()
            })
            .collect::<Vec<_>>()
    };

    with_animation(Animation::linear(0.4), || visible.set(true));
    ui.update();
    assert!(ui.is_animating());
    assert_eq!(texts(&ui), ["hola", "abajo"]);
    ui.advance_time(0.5);
    ui.update();
    assert!(!ui.is_animating());

    // Al quitarla sale con fundido: sigue pintándose, pero ya no está en el árbol.
    with_animation(Animation::linear(0.4), || visible.set(false));
    ui.update();
    assert!(ui.is_animating());
    assert_eq!(texts(&ui), ["abajo"]);
    let mut scene = rustui_render::Scene::new();
    ui.paint(&mut scene, 1.0);
    ui.advance_time(0.5);
    ui.update();
    assert!(!ui.is_animating());
    ui.paint(&mut scene, 1.0);

    // Sin animación, se va de inmediato.
    visible.set(true);
    ui.update();
    visible.set(false);
    ui.update();
    assert!(!ui.is_animating());
}

#[test]
fn rebuilt_view_animates_from_previous_frame() {
    // `dyn_view` reconstruye el rectángulo: el nuevo nodo debe animarse desde el viejo.
    let ancho = state(50.0);
    let mut ui = ui(HStack::new((
        dyn_view(move || Rectangle().frame().size(ancho.get(), 20.0)),
        Spacer::new(),
    ))
    .animation(Animation::linear(1.0)));
    ancho.set(150.0);
    ui.update();
    let rect = ui.find_all::<views::shape::ShapeWidget>()[0];
    ui.advance_time(0.5);
    ui.update();
    assert_eq!(ui.shown_rect_of(rect).width(), 100.0);
}
