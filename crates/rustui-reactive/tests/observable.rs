use std::cell::Cell;
use std::rc::Rc;

use rustui_reactive::{Observable, ObservableModel, effect};

#[derive(Clone, Debug, PartialEq, Observable)]
pub struct Direccion {
    pub calle: String,
    pub ciudad: String,
}

#[derive(Clone, Debug, PartialEq, Observable)]
pub struct Perfil {
    /// Nombre visible.
    pub nombre: String,
    pub edad: u32,
    #[observable(nested)]
    pub direccion: Direccion,
}

#[derive(Clone, Observable)]
#[observable(model = "Caja")]
struct Contenedor<T: Clone + 'static> {
    valor: T,
}

fn perfil() -> Perfil {
    Perfil {
        nombre: "Ana".into(),
        edad: 30,
        direccion: Direccion {
            calle: "Sol 1".into(),
            ciudad: "Lima".into(),
        },
    }
}

#[test]
fn fields_are_independent_signals() {
    let p = perfil().observe();
    let runs = Rc::new(Cell::new(0));
    let r = runs.clone();
    effect(move || {
        let _ = p.nombre.get();
        r.set(r.get() + 1);
    });
    assert_eq!(runs.get(), 1);
    // Cambiar otro campo (o uno anidado) no re-ejecuta lo que solo lee `nombre`.
    p.edad.set(31);
    p.direccion.ciudad.set("Quito".into());
    assert_eq!(runs.get(), 1);
    p.nombre.set("Bea".into());
    assert_eq!(runs.get(), 2);

    let copia = p.get();
    assert_eq!(copia.edad, 31);
    assert_eq!(copia.direccion.ciudad, "Quito");
}

#[test]
fn set_replaces_everything_in_one_batch() {
    let p = perfil().observe();
    let runs = Rc::new(Cell::new(0));
    let r = runs.clone();
    effect(move || {
        let _ = (p.nombre.get(), p.edad.get(), p.direccion.calle.get());
        r.set(r.get() + 1);
    });
    let mut nuevo = perfil();
    nuevo.nombre = "Carla".into();
    nuevo.edad = 5;
    nuevo.direccion.calle = "Luna 2".into();
    p.set(nuevo.clone());
    assert_eq!(runs.get(), 2, "un solo re-cálculo para tres campos");
    assert_eq!(ObservableModel::get_untracked(&p), nuevo);
}

#[test]
fn generics_and_custom_model_name() {
    let c: Caja<Vec<u8>> = Contenedor { valor: vec![1, 2] }.observe();
    c.valor.update(|v| v.push(3));
    assert_eq!(c.get().valor, [1, 2, 3]);
}
