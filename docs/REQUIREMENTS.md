# RustUi — Documento de Requerimientos

> Framework de interfaz gráfica para Rust con un modelo de desarrollo **declarativo**, inspirado en SwiftUI.
> Estado: **v0.13** — 2026-12-08 · Decisiones D1–D4 aceptadas · Fase 0 y MVP de la fase 1 implementados · Fase 2 en curso

---

## 1. Visión

Permitir que un desarrollador Rust describa su interfaz como una **función del estado**, componiendo vistas pequeñas con modificadores encadenados, y que el framework se encargue de layout, renderizado, actualización incremental, animación y accesibilidad.

```rust
use rustui::prelude::*;

fn contador() -> impl View {
    let cuenta = state(0);

    VStack::new((
        Text::new(move || format!("Cuenta: {}", cuenta.get()))
            .font(Font::title()),
        HStack::new((
            Button::new("−", move || cuenta.update(|c| *c -= 1)),
            Button::new("+", move || cuenta.update(|c| *c += 1)),
        ))
        .spacing(12.0),
    ))
    .padding(20.0)
    .frame().max_width(f64::INFINITY)
}

fn main() {
    App::new().window("Contador", contador).run();
}
```

### 1.1 Objetivos
- **O1.** Ergonomía comparable a SwiftUI: poco código, lectura de arriba hacia abajo, sin callbacks de ciclo de vida manuales.
- **O2.** Rust idiomático: tipado estático, sin `unsafe` en la API pública, mensajes de error del compilador comprensibles.
- **O3.** Rendimiento nativo: 60 fps (120 fps en pantallas que lo soporten) con miles de vistas.
- **O4.** Multiplataforma de escritorio desde el inicio; móvil y web como objetivos posteriores.

### 1.2 No-objetivos (por ahora)
- Usar los widgets nativos del sistema operativo (el framework dibuja sus propios controles).
- Compatibilidad de API con SwiftUI 1:1.
- Diseñador visual / editor WYSIWYG.
- Motor de juegos o escenas 3D.

---

## 2. Conceptos de SwiftUI y su equivalente en RustUi

| SwiftUI | RustUi (propuesto) | Notas |
|---|---|---|
| `protocol View { var body }` | `trait View` con método `build()` / funciones `#[component]` | Retorna `impl View` |
| `@ViewBuilder` (result builder) | Tuplas `(a, b, c)` + macros `view!{}` opcionales | Tuplas implementan `View` hasta N=16 |
| Modificadores `.padding()` | Métodos encadenados vía trait de extensión `ViewExt` | Cada modificador envuelve la vista en un tipo nuevo |
| `@State` | `state(valor) -> Signal<T>` | Reactividad de grano fino |
| `@Binding` | `Binding<T>` (lectura + escritura) | Derivable de un `Signal` con `.binding()` |
| `@Observable` / `ObservableObject` | `#[derive(Observable)]` sobre structs | Cada campo se vuelve observable |
| `@Environment` | `Environment` tipado: `env::<T>()` / `.environment(v)` | Propagación descendente |
| `ForEach` | `ForEach::new(coleccion, |item| id, |item| vista)` | Diff por identidad (`Id: Hash + Eq`) |
| `if / else` en builder | `Option<V>`, `Either<A, B>`, macro `view!{ if ... }` | |
| `withAnimation {}` | `with_animation(Animation::spring(), || ...)` | |
| `NavigationStack` | `NavigationStack` con ruta tipada | |
| `PreferenceKey` | `Preference<T>` (propagación ascendente) | Fase 3 |

---

## 3. Requerimientos funcionales

Prioridad: **P0** = MVP, **P1** = v1.0, **P2** = posterior.

### 3.1 Modelo de vistas
| ID | Requerimiento | Prio |
|---|---|---|
| RF-V01 | Existe un trait `View` que cualquier tipo puede implementar; las vistas son valores ligeros e inmutables. | P0 |
| RF-V02 | Las vistas se componen por anidamiento; una función `fn() -> impl View` es una vista válida. | P0 |
| RF-V03 | Tuplas de hasta 16 vistas implementan `View` (equivalente a `@ViewBuilder`). | P0 |
| RF-V04 | `Option<V>` y `Either<A, B>` implementan `View` para render condicional. | P0 |
| RF-V05 | Vista con borrado de tipo `AnyView` para casos dinámicos. | P0 |
| RF-V06 | Macro `#[component]` que reduce el boilerplate de props y estado local. | P1 |
| RF-V07 | Macro `view!{}` opcional con sintaxis tipo builder (`if`, `for`, `match`). | P1 |
| RF-V08 | La API sin macros debe ser completa; las macros solo son azúcar sintáctico. | P0 |

### 3.2 Modificadores
| ID | Requerimiento | Prio |
|---|---|---|
| RF-M01 | Todos los modificadores se aplican por encadenamiento (`.padding().background()`), y el orden importa como en SwiftUI. | P0 |
| RF-M02 | Layout: `padding`, `frame` (fijo, min/max, ideal), `offset`, `aspect_ratio`, `fixed_size`, `layout_priority`. | P0 |
| RF-M03 | Apariencia: `background`, `overlay`, `foreground`, `opacity`, `corner_radius`, `clip_shape`, `border`, `shadow`. | P0 |
| RF-M04 | Transformaciones: `scale_effect`, `rotation_effect`, `blur`. | P1 |
| RF-M05 | Interacción: `on_tap`, `on_hover`, `on_drag`, `gesture(...)`, `disabled`, `focusable`. | P0 |
| RF-M06 | Ciclo de vida: `on_appear`, `on_disappear`, `task(async)` (cancelada al desaparecer). | P0 / `task` P1 |
| RF-M07 | Los usuarios pueden crear modificadores propios implementando un trait `ViewModifier`. | P0 |

### 3.3 Estado y reactividad
| ID | Requerimiento | Prio |
|---|---|---|
| RF-S01 | Estado local con `state(T) -> Signal<T>`: `get`, `set`, `update`, `with`. `Signal` es `Copy`. | P0 |
| RF-S02 | Valores derivados con `memo(|| ...)`; efectos con `effect(|| ...)`. | P0 |
| RF-S03 | El cambio de un `Signal` solo invalida las vistas/propiedades que lo leen (actualización de grano fino, sin re-render completo). | P0 |
| RF-S04 | `Binding<T>` para pasar estado editable a hijos (`TextField`, `Toggle`, `Slider`). | P0 |
| RF-S05 | `#[derive(Observable)]` para modelos con múltiples campos observables. | P1 |
| RF-S06 | Environment tipado: inyección con `.environment(valor)`, lectura con `env::<T>()`. Valores incluidos: tema, esquema de color, locale, tamaño de fuente dinámico. | P0 |
| RF-S07 | Integración async: los callbacks y `task` pueden ejecutar `Future`s; las actualizaciones de estado desde otros hilos se encolan al hilo de UI. | P1 |
| RF-S08 | Las mutaciones de estado dentro de un mismo evento se agrupan en una sola actualización (batching). | P0 |

### 3.4 Layout
| ID | Requerimiento | Prio |
|---|---|---|
| RF-L01 | Algoritmo de layout estilo SwiftUI: el padre propone un tamaño, el hijo elige el suyo, el padre lo posiciona. | P0 |
| RF-L02 | Contenedores: `VStack`, `HStack`, `ZStack` con `spacing` y `alignment`. | P0 |
| RF-L03 | `Spacer`, `Divider`. | P0 |
| RF-L04 | `LazyVStack` / `LazyHStack` que solo construyen las vistas visibles. | P1 |
| RF-L05 | `Grid` y `LazyVGrid` / `LazyHGrid`. | P1 |
| RF-L06 | `ScrollView` (vertical, horizontal, ambos) con inercia y barras de desplazamiento. | P0 |
| RF-L07 | `GeometryReader` para conocer el tamaño propuesto. | P1 |
| RF-L08 | Trait `Layout` público para contenedores personalizados. | P1 |
| RF-L09 | Soporte RTL (derecha a izquierda) mediante alineación `leading`/`trailing`. | P1 |
| RF-L10 | Unidades lógicas independientes de la densidad (DPI scaling). | P0 |

### 3.5 Controles incluidos
| ID | Control | Prio |
|---|---|---|
| RF-C01 | `Text` (estilos, multilínea, truncado, selección opcional) | P0 |
| RF-C02 | `Image` (PNG/JPEG/SVG, `resizable`, `scaled_to_fit/fill`) | P0 |
| RF-C03 | `Button` con estilos (`ButtonStyle` personalizable) | P0 |
| RF-C04 | `TextField`, `SecureField`, `TextEditor` (IME, portapapeles, deshacer) | P0 / `TextEditor` P1 |
| RF-C05 | `Toggle`, `Slider`, `Stepper`, `Picker`, `ProgressView` | P0 / `Picker` P1 |
| RF-C06 | `List` y `Section` con selección | P1 |
| RF-C07 | Formas: `Rectangle`, `RoundedRectangle`, `Circle`, `Capsule`, `Path` con `fill`/`stroke` y gradientes | P0 |
| RF-C08 | `Canvas` para dibujo inmediato | P2 |
| RF-C09 | `DatePicker`, `ColorPicker`, `Menu`, `ContextMenu`, `Tooltip` | P2 |

### 3.6 Navegación y presentación
| ID | Requerimiento | Prio |
|---|---|---|
| RF-N01 | `NavigationStack` con ruta tipada (`Vec<Route>`) y `navigation_destination`. | P1 |
| RF-N02 | `NavigationSplitView` (barra lateral + detalle). | P1 |
| RF-N03 | `TabView`. | P1 |
| RF-N04 | Presentaciones modales: `.sheet`, `.alert`, `.popover`, controladas por `Binding<bool>` u `Option<T>`. | P1 |
| RF-N05 | Múltiples ventanas, menús de aplicación y atajos de teclado. | P1 |

### 3.7 Animación
| ID | Requerimiento | Prio |
|---|---|---|
| RF-A01 | Animación implícita: `.animation(Animation, valor)`. | P1 |
| RF-A02 | Animación explícita: `with_animation(anim, || mutacion)`. | P1 |
| RF-A03 | Curvas: lineal, ease-in/out, spring (con respuesta y amortiguamiento). | P1 |
| RF-A04 | Transiciones de inserción/eliminación: `.transition(Transition::opacity().combined(slide))`. | P1 |
| RF-A05 | Propiedades animables vía trait `Animatable` (interpolación). | P1 |
| RF-A06 | `matched_geometry_effect` entre vistas. | P2 |

### 3.8 Estilo y temas
| ID | Requerimiento | Prio |
|---|---|---|
| RF-T01 | Tema por defecto moderno con modo claro y oscuro, siguiendo la preferencia del sistema. | P0 |
| RF-T02 | Colores semánticos (`PRIMARY`, `SECONDARY`, `ACCENT`, `BACKGROUND`...) resueltos según el tema. | P0 |
| RF-T03 | Estilos de control reemplazables: `.button_style(...)`, `.toggle_style(...)`. | P1 |
| RF-T04 | Tipografía: fuentes del sistema, fuentes embebidas, tamaños semánticos (`title`, `body`, `caption`), escalado dinámico. | P0 |

### 3.9 Accesibilidad e internacionalización
| ID | Requerimiento | Prio |
|---|---|---|
| RF-X01 | Árbol de accesibilidad expuesto al SO (lectores de pantalla) para todos los controles incluidos. | P0 |
| RF-X02 | Modificadores `accessibility_label`, `accessibility_hint`, `accessibility_hidden`. | P0 |
| RF-X03 | Navegación completa por teclado y foco visible. | P0 |
| RF-X04 | Texto con shaping completo (Unicode, emoji, ligaduras, bidi). | P0 |
| RF-X05 | Localización de cadenas (integración con Fluent u otra). | P2 |

### 3.10 Herramientas para desarrolladores
| ID | Requerimiento | Prio |
|---|---|---|
| RF-D01 | **Previews**: macro `#[preview]` que permite ver un componente aislado sin ejecutar toda la app. | P1 |
| RF-D02 | Inspector de depuración: árbol de vistas, límites de layout, repintados. | P1 |
| RF-D03 | Hot reload (al menos de estilos/valores; ideal: de código vía `subsecond` o similar). | P2 |
| RF-D04 | Testing: renderizado headless, consultas sobre el árbol de vistas y simulación de eventos; snapshot tests de imagen. | P1 |
| RF-D05 | Plantilla de proyecto (`cargo generate`) y ejemplos. | P1 |

---

## 4. Requerimientos no funcionales

| ID | Requerimiento | Meta |
|---|---|---|
| RNF-01 | Rendimiento de cuadro | ≤ 8 ms por frame con 10 000 vistas visibles (hardware medio, 2023+) |
| RNF-02 | Actualización incremental | Cambiar un `Signal` leído por 1 vista no recorre el árbol completo |
| RNF-03 | Tiempo de arranque | < 300 ms hasta el primer frame (app "hola mundo", release) |
| RNF-04 | Tamaño binario | < 10 MB para "hola mundo" en release con `strip` |
| RNF-05 | Memoria | < 50 MB RSS para "hola mundo" |
| RNF-06 | Tiempo de compilación | Build incremental del ejemplo de contador < 3 s; evitar explosión de genéricos (usar `AnyView`/borrado de tipo internamente donde convenga) |
| RNF-07 | Seguridad | Sin `unsafe` en la API pública; `unsafe` interno documentado y auditado |
| RNF-08 | Versión de Rust | MSRV: estable actual − 2 versiones; edición 2024 |
| RNF-09 | Plataformas MVP | Windows 10+, macOS 12+, Linux (Wayland y X11) |
| RNF-10 | Plataformas posteriores | Web (WASM + WebGPU), Android, iOS |
| RNF-11 | Licencia | MIT / Apache-2.0 dual (convención del ecosistema) |
| RNF-12 | Documentación | 100% de la API pública con rustdoc y ejemplos; libro de guía (mdBook) |
| RNF-13 | Calidad | CI en las 3 plataformas; `clippy` sin warnings; cobertura ≥ 70% en el núcleo |

---

## 5. Arquitectura propuesta

```
┌──────────────────────────────────────────────────────────┐
│  API declarativa: View, modificadores, controles, macros │  rustui
├──────────────────────────────────────────────────────────┤
│  Reactividad: Signal, Memo, Effect, Environment          │  rustui-reactive
├──────────────────────────────────────────────────────────┤
│  Árbol retenido de nodos + Layout + Eventos + A11y tree  │  rustui-core
├──────────────────────────────────────────────────────────┤
│  Renderizado 2D (vector, texto, imágenes)                │  rustui-render
├──────────────────────────────────────────────────────────┤
│  Plataforma: ventanas, input, portapapeles, IME          │  rustui-shell
└──────────────────────────────────────────────────────────┘
```

### 5.1 Flujo de ejecución
1. `View::build()` se ejecuta **una vez** por vista y crea nodos retenidos.
2. Las lecturas de `Signal` dentro de closures registran dependencias.
3. Al cambiar un `Signal`, solo se re-ejecutan los closures dependientes → se marcan nodos sucios.
4. Pase de layout solo sobre nodos sucios (con caché de medidas).
5. Pase de pintado → lista de comandos → GPU.

### 5.2 Dependencias candidatas
| Área | Crate candidato | Alternativa |
|---|---|---|
| Ventanas / input | `winit` | APIs nativas propias |
| Render 2D GPU | `vello` (sobre `wgpu`) | `tiny-skia` (CPU, fallback) |
| Texto | `parley` | `cosmic-text` |
| Accesibilidad | `accesskit` | — |
| Imágenes | `image`, `resvg` (SVG) | — |
| Async | executor propio ligado al event loop; compatible con `tokio` | — |

### 5.3 Referentes a estudiar
- **Xilem** (linebender): árbol de vistas tipo SwiftUI con diffing — ver su modelo de `View`/`Element`.
- **Floem** (lapce): reactividad de grano fino con señales, muy cercano al modelo propuesto.
- **Leptos / Dioxus**: diseño de señales y macros de componentes.
- **Iced** (Elm), **Slint** (DSL propio), **egui** (inmediato): para contrastar decisiones.

---

## 6. Plan por fases

| Fase | Alcance | Entregable |
|---|---|---|
| **0. Prototipo** | Ventana + `Text` + `VStack`/`HStack` + `Signal` + `Button`; render con vello | Ejemplo "contador" funcionando |
| **1. MVP (P0)** | Todo lo P0: modificadores base, layout completo, controles básicos, `ScrollView`, tema claro/oscuro, accesibilidad, teclado | `0.1.0` + app de ejemplo "lista de tareas" |
| **2. v1.0 (P1)** | Navegación, animaciones, listas lazy, `Grid`, `Observable`, previews, testing, inspector | `1.0.0` + documentación completa |
| **3. Expansión (P2)** | Web, móvil, hot reload, `Canvas`, controles avanzados, i18n | Releases menores |

---

## 7. Decisiones

D1–D4 fueron **aceptadas** el 2026-12-08 tal como se recomendaron. D5 y D6 siguen abiertas.

| # | Pregunta | Opciones | Decisión / recomendación |
|---|---|---|---|
| D1 | Modelo de actualización | (a) Señales de grano fino · (b) Re-ejecutar `body` + diff (como SwiftUI/Xilem) | **(a)** — encaja mejor con el sistema de propiedad de Rust y evita diffing costoso |
| D2 | Sintaxis principal | (a) Builders + tuplas · (b) Macro `view!{}` estilo DSL | **(a)** como base, **(b)** como azúcar opcional |
| D3 | Renderizador | vello (GPU, moderno, en evolución) · Skia (maduro, dependencia C++) · tiny-skia (CPU) | **vello** con fallback tiny-skia |
| D4 | Hilos | UI en un solo hilo (`!Send` signals) · Señales `Send + Sync` | Un solo hilo + canal para enviar actualizaciones desde otros hilos |
| D5 | ¿Controles con apariencia nativa por plataforma o tema único? | | Tema único personalizable en MVP |
| D6 | Nombre definitivo del crate | `rustui` puede estar ocupado en crates.io | Verificar antes de publicar |

---

## 8. Estado de la fase 0

Implementado en el workspace (`crates/`, `examples/contador`):

- **rustui-reactive**: `state`, `Signal` (`Copy`), `effect`, `memo`, `batch`, `untrack`, `dispose_effect`, con dependencias dinámicas.
- **rustui-render**: `TextSystem` (parley), `draw_text`, `GpuRenderer` (vello + wgpu, render a textura intermedia y blit a la superficie).
- **rustui-core**: árbol retenido de nodos y trait `Widget`; layout propose/choose/place; `View`, `ViewSeq` (tuplas de hasta 16, `Vec`), `AnyView`; environment tipado; tema claro/oscuro con colores semánticos.
  - Vistas: `Text` (fijo o reactivo), `VStack`, `HStack`, `ZStack`, `Spacer`, `Divider`, `Rectangle`, `RoundedRectangle`, `Circle`, `Capsule`, `Button` (3 estilos).
  - Modificadores: `padding`, `frame` (fijo y flexible), `background`, `overlay`, `foreground`, `font`, `environment`, `on_tap`.
- **rustui-shell**: ventana winit, DPI, tema del sistema, hover, clic y cursor. `RUSTUI_DEBUG_EVENTS=1` imprime los eventos.
- **Pruebas headless** del layout y de los clics (`crates/rustui-core/tests/ui.rs`).

### Fase 1, primera parte (vistas dinámicas, teclado y foco)

- **Scopes reactivos** (`Scope`): cada rama dinámica o fila de lista es dueña de sus señales y efectos. Al desaparecer, se liberan junto con sus nodos.
- **`Binding<T>`** (RF-S04): se obtiene de una `Signal` o con `Binding::new` / `Binding::map`.
- **Vistas dinámicas**: `when(...).otherwise(...)` (`if`/`else`), `dyn_view`, `ForEach` con diff por clave (las filas existentes se conservan) y `Option<V>`. Son nodos *fragment*: una rama oculta no ocupa espacio ni espaciado en el stack.
- **Árbol con generaciones**: los ids de nodos eliminados nunca apuntan a nodos nuevos.
- **Eventos**:
  - Captura de puntero para arrastres.
  - Foco con Tab / Shift+Tab y anillo de foco visible al navegar con teclado.
  - Enter/Espacio activan botones y toggles; Escape quita el foco.
  - IME activado solo mientras un campo de texto tiene el foco.
- **Controles**:
  - `TextField`: cursor, selección con Shift y con arrastre, Ctrl+A, Backspace/Delete, Home/End, scroll horizontal y `on_submit`.
  - `Toggle`: estilos switch y checkbox.
  - `Slider`: con `step`, arrastre y flechas.
- **Layout**: los stacks dan primero a cada hijo su mínimo y luego reparten el sobrante de menor a mayor flexibilidad, como SwiftUI. Esto evita que un texto se parta junto a un `Spacer`.
- **Depuración**: `RUSTUI_DEBUG_LAYOUT=1` imprime el árbol con sus rectángulos (base del inspector, RF-D02).
- **Ejemplo `tareas`**: agregar, marcar, filtrar, eliminar y persistir. Tiene una prueba headless de punta a punta en `examples/tareas/tests/flujo.rs`.

### Fase 1, segunda parte (ScrollView)

- **`ScrollView`** vertical u horizontal. Su contenido se apila solo (como en SwiftUI) y el contenedor ocupa todo el espacio que se le ofrece.
- **Desplazamiento**: rueda del mouse y touchpad. El evento va al contenedor más profundo bajo el puntero y sube al padre si este no lo consume.
- **Indicador**: es arrastrable y tiene prioridad sobre el contenido que tiene debajo.
- **Foco**: al moverlo con Tab, el contenedor se desplaza para que el elemento enfocado quede visible.
- **Pintado**: los hijos se recortan al área del scroll y no se pinta lo que queda fuera de vista (culling).
- **Cursor**: cambia según el widget (mano, barra de texto o normal).
- El ejemplo `tareas` usa `ScrollView` para la lista.

### Fase 1, tercera parte (LazyVStack)

- **`LazyVStack`**, basado en datos como `ForEach`. Solo construye las filas visibles más un margen de 300 y libera las que salen de vista.
- **Estimación de alturas**: las alturas medidas se recuerdan. Las filas sin medir usan el promedio de las medidas, así que el tamaño total se corrige solo.
- **Rendimiento**: las posiciones se calculan con árboles de Fenwick, así que el total sale en O(1) y la primera fila visible en O(log² n). Con 100 000 filas, en release: primer layout 49 ms y 0,21 ms por paso de scroll. Antes de esta optimización eran 9,5 ms por paso.
- **Soporte en el núcleo**:
  - `LayoutCx` conoce el área visible heredada de los scrolls y puede construir nodos durante el layout.
  - `Ui::update` repite pases hasta que el layout se estabiliza.

### Fase 1, cuarta parte (accesibilidad con AccessKit)

- **Árbol de accesibilidad** generado desde el árbol de nodos, con estos roles:

  | Widget | Rol |
  |---|---|
  | `Text` | `Label` |
  | `Button` | `Button` |
  | `Toggle` | `Switch` / `CheckBox`, con estado `toggled` |
  | `TextField` | `TextInput`, con valor y placeholder |
  | `Slider` | `Slider`, con valor, mínimo, máximo y paso |
  | `ScrollView` | `ScrollView` |

  Los contenedores de layout no se exponen: sus hijos se cuelgan del ancestro accesible más cercano. Botones y casillas toman su nombre del texto que contienen.
- **Acciones de tecnologías de asistencia**: Click, Focus, Blur, ScrollIntoView, SetValue (texto y número), Increment y Decrement.
- **Modificadores** (RF-X02): `.accessibility_label`, `.accessibility_hint` y `.accessibility_hidden`.
- **Shell**: adaptador `accesskit_winit` (AT-SPI en Linux, UIA en Windows, NSAccessibility en macOS). El árbol se envía después de cada cuadro, solo si hay una tecnología de asistencia activa.
- **`tools/a11y-check.sh`**: verifica una app contra AT-SPI real en un bus D-Bus privado, sin tocar la configuración de la sesión. Con él se comprobó que `tareas` y `contador` exponen sus controles con nombre y que una acción "click" pedida por AT-SPI marca una tarea, mueve el foco, actualiza el contador y persiste.

Pendiente en la fase 1:
- **Accesibilidad**: el árbol se envía completo en cada cuadro (falta enviar solo los cambios). También falta exponer la selección del texto y anunciar cambios dinámicos (live regions).
- **Foco en listas perezosas**: si la fila con foco sale de vista en un `LazyVStack`, se libera y el foco se pierde.
- **Accesibilidad**: AccessKit.
- **Rendimiento**: layout incremental, porque hoy cualquier cambio rehace todo el layout. Además, las posiciones de señales y efectos liberados todavía no se reutilizan.
- **`TextField`**: falta portapapeles, deshacer, parpadeo del cursor y texto RTL (hoy el cursor asume LTR).

### Fase 2, primera parte (animaciones)

- **RF-A02 `with_animation(anim, || cambio)`**: anima todos los cambios de layout que provoque ese cambio de estado.
- **RF-A01 `.animation(anim)`**: anima los cambios de layout de su subárbol cada vez que cambia el estado. No se activa al hacer scroll ni al redimensionar la ventana. No hay forma `value:`: cualquier cambio de estado dispara la animación.
- **RF-A03 Curvas**: `linear`, `ease_in`, `ease_out`, `ease_in_out` y `spring(response, damping)`, con los atajos `smooth`, `snappy` y `bouncy`. También `.delay` y `.speed`.
- **RF-A04 Transiciones**: `opacity`, `scale`, `offset`, `move_edge`, `slide`, `identity`, `asymmetric` y `.combined`. Una vista que sale se conserva como "fantasma" hasta terminar la animación: se pinta, pero no recibe eventos ni aparece en la accesibilidad.
- **Cómo funciona**: el layout siempre calcula el rectángulo final, que es el que usan la detección de clics y la accesibilidad. Al pintar se interpola desde el rectángulo anterior. Una vista reconstruida por `dyn_view` conserva su identidad si queda en la misma posición y es del mismo tipo, como en SwiftUI.
- **Reloj**: `Ui::set_time` en el shell y `Ui::advance_time` en pruebas, que así son deterministas. Mientras haya animaciones, `needs_redraw()` sigue pidiendo cuadros.
- **Ejemplo `animaciones`**: verificado en la GPU disparando los botones por AT-SPI y capturando cuadros. La barra pasa de 103 a 206 px de forma gradual, y el saludo y la fila eliminada entran y salen con escala, desplazamiento y fundido.

Pendiente de animaciones:
- **RF-A05 `Animatable`**: animar propiedades internas de los widgets, como la perilla del `Toggle`, colores u opacidad.
- **Interrupciones**: una animación interrumpida arranca desde la posición actual, pero sin conservar la velocidad.
- **Texto**: se mueve, pero no cambia el ajuste de línea durante la animación.
- **Fantasmas**: se pintan encima de sus hermanos.
- **RF-A06 `matched_geometry_effect`**.

### Fase 2, segunda parte (navegación y modales)

- **RF-N01 `NavigationStack`**:
  - `NavigationStack::new(path, raíz, destino)` con un `NavigationPath<R>` tipado (`push`, `pop`, `pop_to_root`, `set`). El destino se da como closure `R -> View`, en lugar de `navigation_destination`.
  - Barra con título (`.navigation_title`) y botón "‹ anterior". `NavigationLink` es una fila con chevron. Alt+← vuelve atrás.
  - Las pantallas tapadas siguen vivas y conservan su estado, pero quedan ocultas: no se pintan, no reciben clics ni foco y no aparecen en la accesibilidad.
  - Empujar y volver se animan.
- **RF-N04 `.sheet(presented, contenido)` y `.alert(presented, Alert)`**:
  - Son capas que cubren toda la ventana, con un fondo oscurecido que bloquea lo de abajo. Tocar el fondo cierra la hoja; la alerta no se cierra así.
  - Escape cierra la capa de arriba, y mientras está abierta Tab solo recorre sus controles.
  - Botones con papel `Cancel` o `Destructive`; el destructivo va en rojo, con `.tint(Color)` en `Button`.
  - Se exponen como diálogo modal con título. Si la vista que presenta desaparece, la capa se cierra.
- **Núcleo**:
  - `Widget::hidden`.
  - Las teclas suben del nodo con foco a sus ancestros; sin foco, van a la capa modal.
  - `on_cleanup` en el runtime reactivo.
  - `Button::new` acepta texto dinámico.
- **Bugs encontrados con la app real**: el foco quedaba en un control oculto, y AccessKit hacía panic porque el foco apuntaba a un nodo que no estaba en el árbol. Además, la barra se reconstruía con cada cambio de título y el botón Atrás cambiaba de identidad, así que a veces la acción de accesibilidad se perdía. Están corregidos, con pruebas.
- **Ejemplo `navegacion`**: recorrido completo en la ventana real vía AT-SPI (lista, detalle, favorita, atrás, hoja y alerta), con capturas.

Pendiente de navegación:
- `NavigationSplitView` (RF-N02), `TabView` (RF-N03), `.popover` y presentaciones con `Option<T>`.
- Gesto de deslizar para volver.
- Las teclas sin foco no llegan a la navegación: Alt+← requiere que algo dentro de la pila tenga el foco.
- Las hojas no se adaptan a pantallas pequeñas.

### Fase 2, tercera parte (cuadrículas)

- **RF-L05 `Grid` + `GridRow`**:
  - Tabla estática: cada columna toma el ancho de su celda más ancha y cada fila el alto de su celda más alta.
  - El espacio que sobra lo reciben las columnas flexibles (`Spacer`, formas). Si no cabe, las columnas se encogen proporcionalmente.
  - Los hijos que no son `GridRow` (p. ej. `Divider`) ocupan todo el ancho.
  - `.alignment`, `.horizontal_spacing`, `.vertical_spacing`.
- **RF-L05 `LazyVGrid`**:
  - Columnas `GridItem::fixed`, `flexible` y `adaptive` (tantas como quepan), con `.min` y `.max`.
  - Reutiliza el motor de `LazyVStack`: cada fila virtual es ahora una fila de N celdas, y `LazyVStack` es el caso de una columna flexible.
  - Si cambia la cantidad de columnas al redimensionar, se reacomoda.
  - El rendimiento de `LazyVStack` no cambió: 0.21 ms por paso con 100k filas (release).
- **Ejemplo `cuadricula`**: formulario con `Grid` y 2 000 mosaicos en `LazyVGrid` adaptativa. Verificado con captura.

Pendiente de cuadrículas:
- `LazyHGrid`.
- Celdas que abarcan varias columnas (`grid_cell_columns`) y alineación por columna.
- `TextField` no se estira en columnas flexibles (su ancho máximo es fijo).

### Fase 2, cuarta parte (`#[derive(Observable)]`)

- **RF-S05**: `#[derive(Observable)]` en un struct genera `<Nombre>Model`, un struct `Copy` con una `Signal` por campo (mismo nombre y visibilidad).
  - `valor.observe()` crea el modelo; `modelo.get()` / `get_untracked()` / `set(valor)` operan sobre todo el valor, y `set` cambia todos los campos en un solo `batch`.
  - Cada campo es una señal independiente: un efecto que lee `nombre` no se re-ejecuta al cambiar `edad`. Los campos se pasan directo a controles (`TextField::new("…", form.nombre)`).
  - `#[observable(nested)]` usa el modelo de otro tipo `Observable`; `#[observable(model = "Nombre")]` cambia el nombre del modelo. Admite genéricos.
  - Traits `Observable` y `ObservableModel` en `rustui-reactive`. El derive vive en el crate nuevo `rustui-macros` (syn, quote, proc-macro-crate) y funciona tanto con `rustui` como con `rustui-reactive` directo.
- **Errores claros**: enums, structs sin nombres de campo y atributos mal puestos dan error de compilación con mensaje en español; hay un doctest `compile_fail`.
- **Ejemplo**: el formulario de `cuadricula` usa un modelo `Observable`.

Pendiente: campos ignorados (`#[observable(skip)]`) y colecciones observables por elemento.

### Fase 2, quinta parte (inspector y previews)

- **RF-D02 Inspector**:
  - Se alterna con F12 o Ctrl/Cmd+Shift+I, o arranca activo con `RUSTUI_INSPECTOR=1`.
  - Dibuja el contorno de layout de cada nodo y resalta el más profundo bajo el puntero, con su ruta (`… › Stack › Button › Padding › Stack`), tamaño y posición.
  - Al activarse imprime el árbol completo en stderr.
  - `RUSTUI_INSPECTOR=x,y` fija el punto inspeccionado. API: `Ui::toggle_inspector`, `node_at`, `node_path`, `inspect_point`.
  - Los nombres de depuración quitan el sufijo `Widget` y los genéricos (`ButtonWidget` → `Button`). Se agregó `Key::Function(n)` (F1–F12 en el shell).
- **RF-D01 Previews**:
  - `#[preview]` / `#[preview("Título")]` sobre `fn() -> impl View` registra la vista con `inventory`. Solo en debug; en release no se registra y no deja avisos de código muerto.
  - `RUSTUI_PREVIEW=1 cargo run` abre un navegador de previews (barra lateral y detalle con módulo, archivo y línea), hecho con RustUi, en lugar de la app. `RUSTUI_PREVIEW=texto` abre la primera que coincide.
  - `rustui::preview::check_all()` construye, distribuye y pinta cada preview sin ventana, en tema claro y oscuro. Si una falla, nombra la preview: es una prueba de humo para `#[test]`.
- **Verificación**: pruebas del inspector y de las previews (registro, metadatos, `check_all`, preview rota). Capturas del inspector y del navegador de previews; el cambio de selección se probó vía AT-SPI.

Pendiente de herramientas:
- Inspector: panel con el árbol navegable, contador de repintados y tiempos por cuadro.
- Previews: alternar tema y tamaño dentro del navegador, y recarga en caliente (RF-D03).
- Snapshot tests de imagen (RF-D04): requieren renderizado sin ventana (CPU o textura GPU).

### Fase 2, sexta parte (`TabView` y `NavigationSplitView`)

- **RF-N03 `TabView`**:
  - `TabView::new().tab("Título", || vista)`, con `.selection(Signal<usize>)` opcional.
  - Barra segmentada arriba. Todas las pestañas viven y conservan su estado; solo la elegida se ve y recibe eventos.
  - Ctrl/Cmd+1…9 cambia de pestaña.
  - Accesibilidad: `TabList`, `Tab` con estado seleccionado y `TabPanel`.
- **RF-N02 `NavigationSplitView`**:
  - Barra lateral (fondo `FILL`, ancho configurable) + divisor + detalle.
  - `.sidebar_visible(Signal<bool>)` la pliega; plegada sigue viva y oculta, y con `with_animation` el detalle se desliza.
  - El navegador de previews ahora la usa.
- **Accesibilidad**: modificadores `.accessibility_role(Role)` y `.accessibility_selected(|| bool)` para controles propios.
- **Ejemplo `pestanas`**: verificado vía AT-SPI con capturas; el contador conserva su valor al volver de otra pestaña.

Pendiente:
- `TabView` con la barra abajo o con íconos, y construcción perezosa de pestañas.
- `NavigationSplitView` de tres columnas y plegado automático en ventanas angostas.

### Fase 3, primera parte (pintar sin ventana)

- **`OffscreenRenderer`** (rustui-render): el mismo renderer vello/wgpu de la app, pero sobre una textura en memoria cuyos píxeles se leen de vuelta. Necesita GPU o un Vulkan por software (lavapipe en CI).
- **`Bitmap`**: RGBA8 con `save_png`/`load_png`, `pixel(x, y)` y `diff(&esperada, tolerancia)` con imagen de diferencias.
- **`Ui::render_image(renderer, escala)`**: actualiza, pinta y devuelve la ventana completa como imagen.
- **`rustui::testing`**:
  - `render(vista, Snapshot::new(w, h).scale(2.0).dark())` y `render_ui(&mut ui, escala)`.
  - `assert_snapshot("nombre", &img)` compara contra `tests/snapshots/nombre.png` y la crea la primera vez.
  - Si difiere, deja `nombre.actual.png` y `nombre.diff.png` en `target/rustui-snapshots/`.
  - `RUSTUI_UPDATE_SNAPSHOTS=1` acepta los cambios.
- **`.color_scheme(ColorScheme)`**: pinta un subárbol con el tema claro u oscuro, sin importar el de la ventana.
- **Previews**:
  - El navegador tiene selectores Claro/Oscuro y Libre/Teléfono/Tableta; los lienzos de tamaño fijo se desplazan si no caben.
  - `preview::render_all(dir, w, h)` exporta cada preview a PNG claro y oscuro.

Pendiente:
- Renderizado por CPU para máquinas sin GPU.
- Ajustar la tolerancia de las snapshots por prueba.

### Fase 3, segunda parte (imágenes)

- **Vista `Image`**:
  - Orígenes: `Image::file(ruta)`, `Image::bytes(include_bytes!(...))` e `Image::bitmap(Bitmap)`.
  - Formatos PNG, JPEG, WebP y GIF (primer cuadro), detectados por el contenido. Cada imagen se decodifica una sola vez (caché por ruta o por bytes; `clear_image_cache()`).
  - Tamaño natural por defecto (1 píxel = 1 punto). `.resizable()` estira; `.scaled_to_fit()` cabe sin deformar; `.scaled_to_fill()` cubre el espacio y recorta lo que sobra.
  - `.corner_radius(r)` e `.interpolation(Interpolation::None)` para pixel art.
  - Si la imagen no carga, se ve un recuadro de reemplazo y el error se informa una vez por stderr.
  - Accesibilidad: rol `Image` con `.label("…")`; `.decorative()` la oculta a lectores de pantalla.
- **`Bitmap`** (antes `rustui_render::Image`): `decode(bytes)` y `load(ruta)` para cualquier formato.
- **Ejemplo `galeria`**: cuadrícula de miniaturas recortadas y detalle con la foto entera. Verificado en ventana real vía AT-SPI con capturas.

Pendiente:
- Carga asíncrona de archivos grandes y desde URL (`AsyncImage`).
- Imágenes @2x según la escala de la pantalla, íconos vectoriales (SVG o símbolos) y GIF animado.

### Fase 3, tercera parte (edición de texto)

- **Núcleo de edición compartido** por `TextField` y el nuevo `TextEditor`, sobre la selección de parley:
  - Mouse: arrastre, Shift+clic, doble clic (palabra) y triple clic (línea o todo). `PointerEvent.clicks` lo calcula `Ui` (0,5 s y 4 pt de tolerancia).
  - Teclado: carácter por grafema, palabra (Ctrl; Alt en macOS), inicio/fin de línea visual, Ctrl+Inicio/Fin, y borrado por palabra con Ctrl+Retroceso/Supr.
  - Portapapeles con Ctrl/Cmd+C, X y V; en una línea, los saltos pegados se vuelven espacios.
  - Deshacer/rehacer con Ctrl+Z, Ctrl+Shift+Z y Ctrl+Y. Lo escrito de corrido se agrupa por palabra; los cambios externos al binding limpian el historial.
- **`TextEditor::new(binding).placeholder(…)`**: varias líneas con ajuste al ancho, Enter inserta salto de línea, desplazamiento propio con la rueda y siguiendo al cursor. Ocupa la altura propuesta (5 líneas por defecto). Rol `MultilineTextInput`.
- **Portapapeles**: trait `Clipboard`; `Ui` usa uno en memoria y la ventana instala el del sistema (`arboard`, X11 y Wayland).
- **`.fixed_size()`**: la vista usa su tamaño ideal. Las etiquetas de `TabView` ya no se parten.
- **Pruebas**: `Ui::press_with`, `Ui::widget_mut` y `Ui::set_clipboard_text`.
- **Ejemplo `pestanas`**: pestaña "Notas" con contador de palabras.

Pendiente:
- Preedición del IME (texto en composición) y posición de la ventana del IME.
- Parpadeo del cursor, menú contextual y selección primaria de X11.
- Arrastrar para mover texto.

## 9. Criterios de aceptación del MVP
- [ ] El ejemplo de la sección 1 compila y corre sin cambios en Windows, macOS y Linux.
- [ ] Una app "lista de tareas" (agregar, marcar, eliminar, filtrar, persistir) se escribe en < 150 líneas. *Funciona; hoy ocupa 158 líneas de código sin contar comentarios ni líneas en blanco (`examples/tareas`). Unas 35 son de persistencia manual.*
- [ ] Un lector de pantalla (NVDA / VoiceOver / Orca) anuncia todos los controles del ejemplo. *Linux: verificado contra AT-SPI con `tools/a11y-check.sh` (es el árbol que lee Orca), pero no se escuchó a Orca. NVDA (Windows) y VoiceOver (macOS): sin probar.*
- [ ] La app es totalmente usable solo con teclado. *Tab, Enter, Espacio y edición funcionan en las pruebas headless. Falta probarlo a mano en una ventana real.*
- [ ] Benchmarks RNF-01 a RNF-05 pasan en CI.
