# RustUi

Framework de interfaz gráfica **declarativo** para Rust, inspirado en SwiftUI.

Describes la interfaz como una función del estado: compones vistas pequeñas y les
encadenas modificadores. El framework se encarga del layout, el renderizado, la
actualización incremental, las animaciones y la accesibilidad.

```rust
use rustui::prelude::*;

fn contador() -> impl View {
    let cuenta = state(0);

    VStack::new((
        Text::new(move || format!("Cuenta: {}", cuenta.get())).font(Font::title()),
        HStack::new((
            Button::new("−", move || cuenta.update(|c| *c -= 1)),
            Button::new("+", move || cuenta.update(|c| *c += 1)),
        ))
        .spacing(12.0),
    ))
    .padding(20.0)
}

fn main() {
    App::new().window("Contador", contador).run();
}
```

> **Estado:** en desarrollo temprano (`0.0.1`), todavía sin publicar en crates.io. La API
> puede cambiar. El avance detallado por fases está en
> [`docs/REQUIREMENTS.md`](docs/REQUIREMENTS.md).

## Características

- **Reactividad de grano fino**: `state`, `memo`, `effect` y `batch`. Al cambiar una
  `Signal` solo se actualiza lo que la lee; no hay re-render completo ni diff del árbol.
- **Composición con tuplas y modificadores**: `VStack::new((a, b, c)).padding(8.0)`,
  sin macros obligatorias. `#[derive(Observable)]` da una señal por campo de un struct.
- **Layout estilo SwiftUI** (el padre propone, el hijo elige): `VStack`, `HStack`,
  `ZStack`, `Spacer`, `Grid`, `ScrollView`, y `LazyVStack` / `LazyVGrid` que solo
  construyen lo visible (0,2 ms por paso de scroll con 100 000 filas).
- **Controles**: `Text`, `Button`, `TextField`, `TextEditor` (selección, portapapeles,
  deshacer), `Toggle`, `Slider`, `Image` y `AsyncImage`, y formas con relleno.
- **Vistas dinámicas**: `when(...).otherwise(...)`, `dyn_view`, `ForEach` con diff por
  clave, y `Option<V>`.
- **Navegación**: `NavigationStack` con ruta tipada, `NavigationSplitView`, `TabView`,
  `.sheet` y `.alert`.
- **Animaciones**: `with_animation`, `.animation`, curvas (incluidos resortes) y
  transiciones de entrada y salida.
- **Accesibilidad** con AccessKit (AT-SPI, UIA, NSAccessibility), navegación completa
  por teclado y foco visible.
- **Tareas en segundo plano**: `task::spawn` y `task::load` devuelven el resultado al
  hilo de la UI.
- **Herramientas**: inspector de layout (F12), previews con `#[preview]`, pruebas sin
  ventana y snapshot tests de imagen.
- Tema claro y oscuro que sigue al sistema, con colores semánticos.

## Requisitos

- Rust estable con soporte para la edición 2024.
- Una GPU con Vulkan, Metal o DX12 (el render usa [vello](https://github.com/linebender/vello)
  sobre wgpu). En máquinas sin GPU sirve un Vulkan por software como lavapipe.
- Plataformas objetivo: Linux (Wayland y X11), Windows 10+ y macOS 12+. Por ahora el
  desarrollo y las pruebas se hacen principalmente en Linux.

## Empezar

Mientras no esté en crates.io, se usa como dependencia por ruta o por git:

```toml
[dependencies]
rustui = { git = "https://github.com/virgerick/RustUi" }
```

Para probar los ejemplos del repositorio:

```sh
cargo run -p contador
cargo run -p tareas
```

## Ejemplos

| Ejemplo | Qué muestra |
|---|---|
| [`contador`](examples/contador) | Estado, `memo`, botones y formas |
| [`tareas`](examples/tareas) | Lista de tareas: agregar, marcar, filtrar, eliminar y persistir; `ScrollView` |
| [`animaciones`](examples/animaciones) | Animaciones explícitas, implícitas y transiciones |
| [`navegacion`](examples/navegacion) | `NavigationStack`, hoja modal y alerta |
| [`cuadricula`](examples/cuadricula) | `Grid`, `LazyVGrid` con 2 000 mosaicos y `#[derive(Observable)]` |
| [`pestanas`](examples/pestanas) | `TabView` y `TextEditor` |
| [`notas`](examples/notas) | `NavigationSplitView` con barra lateral plegable |
| [`galeria`](examples/galeria) | `Image`, `AsyncImage` y recortes `scaled_to_fill` / `scaled_to_fit` |

## Estructura del workspace

| Crate | Responsabilidad |
|---|---|
| [`rustui`](crates/rustui) | Fachada pública: `App`, `prelude`, previews y utilidades de prueba |
| [`rustui-core`](crates/rustui-core) | Árbol retenido de nodos, layout, eventos, vistas, modificadores y accesibilidad |
| [`rustui-reactive`](crates/rustui-reactive) | Señales, memos, efectos, scopes y `Observable` |
| [`rustui-render`](crates/rustui-render) | Render 2D con vello/wgpu, texto con parley, imágenes y render sin ventana |
| [`rustui-shell`](crates/rustui-shell) | Ventana (winit), entrada, DPI, portapapeles y adaptador de AccessKit |
| [`rustui-macros`](crates/rustui-macros) | `#[derive(Observable)]` y `#[preview]` |

## Herramientas de desarrollo

### Inspector

F12 o Ctrl/Cmd+Shift+I alterna el inspector: dibuja el contorno de cada nodo y muestra
la ruta, el tamaño y la posición del nodo bajo el puntero. `RUSTUI_INSPECTOR=1` lo
activa al arrancar.

### Previews

```rust
#[preview("Botón con borde")]
fn boton_con_borde() -> impl View {
    Button::new("Guardar", || {}).style(ButtonStyle::Bordered)
}
```

- `RUSTUI_PREVIEW=1 cargo run` abre un navegador de previews en lugar de la app.
- `RUSTUI_PREVIEW=boton` abre directamente la primera preview que coincida.
- `rustui::preview::check_all()` construye y pinta todas las previews sin ventana; sirve
  como prueba de humo dentro de un `#[test]`.

Las previews solo se registran en builds de depuración.

### Pruebas

Las vistas se pueden probar sin ventana: construir un `Ui`, simular clics y teclas, y
consultar el árbol. Para pruebas de imagen:

```rust
use rustui::testing::{Snapshot, assert_snapshot, render};

#[test]
fn contador_oscuro() {
    let img = render(contador(), Snapshot::new(320.0, 200.0).scale(2.0).dark());
    assert_snapshot("contador_oscuro", &img);
}
```

La primera ejecución crea `tests/snapshots/contador_oscuro.png`. Si una imagen cambia,
la diferencia queda en `target/rustui-snapshots/`, y `RUSTUI_UPDATE_SNAPSHOTS=1`
acepta los cambios.

```sh
cargo test --workspace
```

### Variables de entorno

| Variable | Efecto |
|---|---|
| `RUSTUI_INSPECTOR` | `1` activa el inspector; `x,y` fija el punto inspeccionado |
| `RUSTUI_PREVIEW` | Abre el navegador de previews (`1`) o la preview que coincida con el texto |
| `RUSTUI_UPDATE_SNAPSHOTS` | `1` reescribe las snapshots de referencia |
| `RUSTUI_DEBUG_LAYOUT` | `1` imprime el árbol de nodos con sus rectángulos |
| `RUSTUI_DEBUG_EVENTS` | `1` imprime los eventos de la ventana |

### Accesibilidad en Linux

[`tools/a11y-check.sh`](tools/a11y-check.sh) lanza una app en un bus D-Bus privado con
AT-SPI activado y vuelca su árbol de accesibilidad, sin tocar la configuración de tu
sesión:

```sh
cargo build -p contador && tools/a11y-check.sh target/debug/contador contador "+"
```

## Hoja de ruta

| Fase | Alcance | Estado |
|---|---|---|
| 0 | Prototipo: ventana, texto, stacks, señales y botones | Hecha |
| 1 | MVP: controles básicos, scroll, listas perezosas, teclado y accesibilidad | Casi completa |
| 2 | Navegación, animaciones, cuadrículas, `Observable`, inspector y previews | Hecha |
| 3 | Render sin ventana, imágenes, edición de texto avanzada y tareas en segundo plano | En curso |

Lo pendiente de cada fase y las decisiones de diseño están en
[`docs/REQUIREMENTS.md`](docs/REQUIREMENTS.md).

## Licencia

Doble licencia, a tu elección:

- MIT
- Apache License 2.0
