//! Lista de tareas: el criterio de aceptación del MVP.
//! Agregar, marcar, eliminar, filtrar y persistir en un archivo de texto.

use std::path::PathBuf;

use rustui::prelude::*;

#[derive(Clone)]
struct Tarea {
    id: u64,
    titulo: String,
    hecha: Signal<bool>,
}

#[derive(Clone, Copy, PartialEq)]
enum Filtro {
    Todas,
    Pendientes,
    Hechas,
}

/// Archivo por defecto: `~/.local/share/rustui-tareas.txt`.
pub fn archivo() -> Option<PathBuf> {
    let home = std::env::var_os("HOME")?;
    Some(PathBuf::from(home).join(".local/share/rustui-tareas.txt"))
}

fn cargar(ruta: Option<&PathBuf>) -> Vec<(bool, String)> {
    let Some(contenido) = ruta.and_then(|p| std::fs::read_to_string(p).ok()) else {
        return Vec::new();
    };
    contenido
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(hecha, titulo)| (hecha == "1", titulo.to_string()))
        .collect()
}

fn guardar(ruta: Option<&PathBuf>, tareas: &[(bool, String)]) {
    let Some(ruta) = ruta else { return };
    let texto: String = tareas
        .iter()
        .map(|(hecha, titulo)| format!("{}\t{}\n", u8::from(*hecha), titulo))
        .collect();
    if let Some(dir) = ruta.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(ruta, texto) {
        eprintln!("no se pudo guardar {}: {e}", ruta.display());
    }
}

/// La app completa. `ruta` = dónde persistir (`None` = no persistir).
pub fn app(ruta: Option<PathBuf>) -> impl View {
    let iniciales: Vec<Tarea> = cargar(ruta.as_ref())
        .into_iter()
        .enumerate()
        .map(|(i, (hecha, titulo))| Tarea {
            id: i as u64,
            titulo,
            hecha: state(hecha),
        })
        .collect();
    let siguiente_id = state(iniciales.len() as u64);
    let tareas = state(iniciales);
    let nueva = state(String::new());
    let filtro = state(Filtro::Todas);

    // Se guarda cada vez que cambia la lista o el estado de alguna tarea.
    effect(move || {
        let datos: Vec<(bool, String)> = tareas.with(|v| {
            v.iter()
                .map(|t| (t.hecha.get(), t.titulo.clone()))
                .collect()
        });
        guardar(ruta.as_ref(), &datos);
    });

    let agregar = move || {
        let titulo = nueva.get().trim().to_string();
        if titulo.is_empty() {
            return;
        }
        let id = siguiente_id.get();
        siguiente_id.set(id + 1);
        tareas.update(|v| {
            v.push(Tarea {
                id,
                titulo,
                hecha: state(false),
            })
        });
        nueva.set(String::new());
    };

    let visibles = move || {
        let f = filtro.get();
        tareas
            .get()
            .into_iter()
            .filter(|t| match f {
                Filtro::Todas => true,
                Filtro::Pendientes => !t.hecha.get(),
                Filtro::Hechas => t.hecha.get(),
            })
            .collect::<Vec<_>>()
    };
    let pendientes = memo(move || tareas.with(|v| v.iter().filter(|t| !t.hecha.get()).count()));

    VStack::new((
        Text::new("Tareas").font(Font::large_title()),
        HStack::new((
            TextField::new("¿Qué hay que hacer?", nueva).on_submit(agregar),
            Button::new("Agregar", agregar),
        )),
        HStack::new((
            boton_filtro("Todas", Filtro::Todas, filtro),
            boton_filtro("Pendientes", Filtro::Pendientes, filtro),
            boton_filtro("Hechas", Filtro::Hechas, filtro),
        )),
        Divider,
        when(
            move || visibles().is_empty(),
            || Text::new("No hay tareas aquí").foreground(Color::SECONDARY),
        ),
        ScrollView::new(ForEach::new(visibles, |t| t.id, move |t| fila(t, tareas))).spacing(6.0),
        HStack::new((
            Text::new(move || match pendientes.get() {
                1 => "1 pendiente".to_string(),
                n => format!("{n} pendientes"),
            })
            .font(Font::caption())
            .foreground(Color::SECONDARY),
            Spacer::new(),
            Button::new("Borrar hechas", move || {
                tareas.update(|v| v.retain(|t| !t.hecha.get()))
            })
            .style(ButtonStyle::Plain),
        )),
    ))
    .alignment(HorizontalAlignment::Leading)
    .spacing(12.0)
    .padding(24.0)
    .fill_max(Alignment::TOP)
}

fn boton_filtro(titulo: &'static str, valor: Filtro, filtro: Signal<Filtro>) -> impl View {
    dyn_view(move || {
        let estilo = if filtro.get() == valor {
            ButtonStyle::Prominent
        } else {
            ButtonStyle::Bordered
        };
        Button::new(titulo, move || filtro.set(valor)).style(estilo)
    })
}

fn fila(tarea: Tarea, tareas: Signal<Vec<Tarea>>) -> impl View {
    let Tarea { id, titulo, hecha } = tarea;
    let (etiqueta, eliminar) = (titulo.clone(), format!("Eliminar «{titulo}»"));
    HStack::new((
        Toggle::new("", hecha)
            .style(ToggleStyle::Checkbox)
            .accessibility_label(etiqueta),
        dyn_view(move || {
            let color = if hecha.get() {
                Color::SECONDARY
            } else {
                Color::PRIMARY
            };
            Text::new(titulo.clone()).foreground(color)
        })
        .accessibility_hidden(), // ya lo anuncia la casilla
        Spacer::new(),
        Button::new("✕", move || tareas.update(|v| v.retain(|t| t.id != id)))
            .style(ButtonStyle::Plain)
            .accessibility_label(eliminar),
    ))
    .padding(Insets::symmetric(6.0, 10.0))
    .background(RoundedRectangle(8.0).fill(Color::FILL))
}
