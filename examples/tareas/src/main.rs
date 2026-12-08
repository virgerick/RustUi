use rustui::prelude::*;

fn main() {
    App::new()
        .window("Tareas", || tareas::app(tareas::archivo()))
        .size(460.0, 560.0)
        .run();
}
