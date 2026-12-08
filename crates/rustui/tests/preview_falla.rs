use rustui::prelude::*;

#[preview]
fn rota() -> impl View {
    let lista: Vec<u32> = Vec::new();
    Text::new(format!("{}", lista[3]))
}

#[test]
#[should_panic(expected = "la preview `rota`")]
fn check_all_names_the_failing_preview() {
    rustui::preview::check_all();
}
