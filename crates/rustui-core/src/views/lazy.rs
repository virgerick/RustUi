//! [`LazyVStack`]: lista vertical que solo construye las filas visibles.

use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use rustui_reactive::{Scope, current_scope, effect};
use rustui_render::kurbo::{Rect, Size};

use crate::env::Env;
use crate::view::{AnyView, View};
use crate::views::grid::{GridItem, column_widths};
use crate::widget::{BuildCx, LayoutCx, NodeId, Proposal, Widget, align_in};

/// Margen (en unidades lógicas) por encima y por debajo del área visible
/// en el que también se construyen filas, para que no aparezcan de golpe al desplazar.
const OVERSCAN: f64 = 300.0;

/// Pila vertical perezosa, pensada para ir dentro de un [`crate::ScrollView`]:
/// solo existen los nodos de las filas visibles (más un margen). Las demás se liberan
/// al salir de vista; su altura medida se recuerda para estimar el tamaño total.
///
/// Recibe los datos (no las vistas) porque necesita saber cuántas filas hay sin construirlas.
///
/// ```ignore
/// ScrollView::new(LazyVStack::new(move || filas.get(), |f| f.id, |f| fila(f)))
/// ```
pub struct LazyVStack<T, K> {
    items: Box<dyn Fn() -> Vec<T>>,
    key: Rc<dyn Fn(&T) -> K>,
    view: Rc<dyn Fn(T) -> AnyView>,
    spacing: f64,
    estimated_height: f64,
}

impl<T: Clone + 'static, K: Hash + Eq + Clone + 'static> LazyVStack<T, K> {
    pub fn new<V: View>(
        items: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        view: impl Fn(T) -> V + 'static,
    ) -> Self {
        Self {
            items: Box::new(items),
            key: Rc::new(key),
            view: Rc::new(move |t| view(t).boxed()),
            spacing: 8.0,
            estimated_height: 44.0,
        }
    }

    pub fn spacing(mut self, spacing: f64) -> Self {
        self.spacing = spacing;
        self
    }

    /// Altura supuesta para las filas que todavía no se han medido.
    pub fn estimated_row_height(mut self, height: f64) -> Self {
        self.estimated_height = height;
        self
    }
}

impl<T: Clone + 'static, K: Hash + Eq + Clone + 'static> View for LazyVStack<T, K> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        build_lazy(
            cx,
            self.items,
            self.key,
            self.view,
            vec![GridItem::flexible()],
            0.0,
            self.spacing,
            self.estimated_height,
        )
    }
}

#[allow(clippy::too_many_arguments)]
fn build_lazy<T: Clone + 'static, K: Hash + Eq + Clone + 'static>(
    cx: &mut BuildCx,
    items: Box<dyn Fn() -> Vec<T>>,
    key: Rc<dyn Fn(&T) -> K>,
    view: Rc<dyn Fn(T) -> AnyView>,
    columns: Vec<GridItem>,
    column_spacing: f64,
    spacing: f64,
    estimated: f64,
) -> NodeId {
    let node = cx.add(
        LazyWidget::<T, K> {
            items: Vec::new(),
            keys: Vec::new(),
            key,
            view,
            env: cx.env().clone(),
            parent: current_scope(),
            spacing,
            estimated,
            heights: HashMap::new(),
            known: Vec::new(),
            known_sum: Fenwick::default(),
            unknown_count: Fenwick::default(),
            total_known: 0.0,
            measured: 0,
            rows: HashMap::new(),
            width: 0.0,
            columns,
            column_spacing,
            col_widths: vec![],
        },
        vec![],
    );
    let updater = cx.updater::<LazyWidget<T, K>>(node);
    effect(move || {
        let items = items();
        updater.update(move |w| w.set_items(items));
    });
    node
}

/// Cuadrícula vertical perezosa (como `LazyVGrid` de SwiftUI): las columnas se definen
/// con [`GridItem`] y solo se construyen las filas visibles.
///
/// ```ignore
/// ScrollView::new(LazyVGrid::new(vec![GridItem::adaptive(120.0)], move || fotos.get(), |f| f.id, foto))
/// ```
pub struct LazyVGrid<T, K> {
    columns: Vec<GridItem>,
    inner: LazyVStack<T, K>,
    column_spacing: f64,
}

impl<T: Clone + 'static, K: Hash + Eq + Clone + 'static> LazyVGrid<T, K> {
    pub fn new<V: View>(
        columns: Vec<GridItem>,
        items: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        view: impl Fn(T) -> V + 'static,
    ) -> Self {
        assert!(
            !columns.is_empty(),
            "LazyVGrid necesita al menos una columna"
        );
        Self {
            columns,
            inner: LazyVStack::new(items, key, view),
            column_spacing: 8.0,
        }
    }

    /// Separación vertical entre filas.
    pub fn spacing(mut self, spacing: f64) -> Self {
        self.inner.spacing = spacing;
        self
    }

    /// Separación horizontal entre columnas.
    pub fn column_spacing(mut self, spacing: f64) -> Self {
        self.column_spacing = spacing;
        self
    }

    pub fn estimated_row_height(mut self, height: f64) -> Self {
        self.inner.estimated_height = height;
        self
    }
}

impl<T: Clone + 'static, K: Hash + Eq + Clone + 'static> View for LazyVGrid<T, K> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let i = self.inner;
        build_lazy(
            cx,
            i.items,
            i.key,
            i.view,
            self.columns,
            self.column_spacing,
            i.spacing,
            i.estimated_height,
        )
    }
}

struct Row {
    node: NodeId,
    scope: Scope,
}

/// Árbol de Fenwick: sumas de prefijos y actualizaciones puntuales en O(log n).
#[derive(Default)]
struct Fenwick {
    tree: Vec<f64>,
}

impl Fenwick {
    fn from_values(values: impl ExactSizeIterator<Item = f64>) -> Self {
        let mut tree: Vec<f64> = values.collect();
        let n = tree.len();
        for i in 0..n {
            let j = i | (i + 1);
            if j < n {
                tree[j] += tree[i];
            }
        }
        Self { tree }
    }

    fn add(&mut self, mut i: usize, delta: f64) {
        while i < self.tree.len() {
            self.tree[i] += delta;
            i |= i + 1;
        }
    }

    /// Suma de los elementos `0..i`.
    fn prefix(&self, i: usize) -> f64 {
        let mut sum = 0.0;
        let mut i = i;
        while i > 0 {
            sum += self.tree[i - 1];
            i &= i - 1;
        }
        sum
    }
}

pub struct LazyWidget<T, K> {
    items: Vec<T>,
    keys: Vec<K>,
    key: Rc<dyn Fn(&T) -> K>,
    view: Rc<dyn Fn(T) -> AnyView>,
    env: Env,
    parent: Option<Scope>,
    spacing: f64,
    estimated: f64,
    /// Alturas medidas, por clave (sobreviven a que la fila se libere).
    heights: HashMap<K, f64>,
    /// Altura medida de cada posición (`None` = sin medir), en paralelo a `items`.
    known: Vec<Option<f64>>,
    /// Suma de prefijos de alturas medidas y de cantidad de filas sin medir.
    known_sum: Fenwick,
    unknown_count: Fenwick,
    total_known: f64,
    measured: usize,
    /// Filas construidas actualmente.
    /// Celdas construidas actualmente, por clave de elemento.
    rows: HashMap<K, Row>,
    width: f64,
    columns: Vec<GridItem>,
    column_spacing: f64,
    /// Ancho de cada columna para el ancho actual (su cantidad = celdas por fila).
    col_widths: Vec<f64>,
}

impl<T: Clone + 'static, K: Hash + Eq + Clone + 'static> LazyWidget<T, K> {
    /// Cantidad de celdas construidas ahora mismo (para pruebas e inspección).
    pub fn built_rows(&self) -> usize {
        self.rows.len()
    }

    /// Celdas por fila.
    fn cols(&self) -> usize {
        self.col_widths.len().max(1)
    }

    /// Cantidad de filas (de la cuadrícula).
    fn row_count(&self) -> usize {
        self.items.len().div_ceil(self.cols())
    }

    /// Clave con la que se recuerda la altura de la fila `r`: la de su primer elemento.
    fn row_key(&self, r: usize) -> &K {
        &self.keys[r * self.cols()]
    }

    /// Recalcula las columnas para `width`. Si cambia la cantidad, las alturas medidas
    /// ya no sirven (las filas agrupan otros elementos).
    fn set_width(&mut self, width: f64) {
        let widths = column_widths(&self.columns, width, self.column_spacing);
        if widths.len() != self.col_widths.len() {
            self.col_widths = widths;
            self.heights.clear();
            self.reset_known();
        } else {
            self.col_widths = widths;
        }
    }

    fn reset_known(&mut self) {
        self.known = (0..self.row_count())
            .map(|r| self.heights.get(self.row_key(r)).copied())
            .collect();
        self.rebuild_sums();
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn set_items(&mut self, items: Vec<T>) {
        self.keys = items.iter().map(|t| (self.key)(t)).collect();
        self.items = items;
        // Las filas de elementos que ya no existen se liberan en el próximo `place`;
        // las alturas olvidadas se descartan aquí.
        let alive: std::collections::HashSet<&K> = self.keys.iter().collect();
        self.heights.retain(|k, _| alive.contains(k));
        self.reset_known();
    }

    fn rebuild_sums(&mut self) {
        self.known_sum = Fenwick::from_values(self.known.iter().map(|h| h.unwrap_or(0.0)));
        self.unknown_count = Fenwick::from_values(
            self.known
                .iter()
                .map(|h| if h.is_some() { 0.0 } else { 1.0 }),
        );
        self.total_known = self.known.iter().flatten().sum();
        self.measured = self.known.iter().flatten().count();
    }

    /// Registra la altura medida de la fila `i`. Devuelve `true` si cambió.
    fn record_height(&mut self, i: usize, h: f64) -> bool {
        let old = self.known[i];
        if old.is_some_and(|o| (o - h).abs() <= 0.5) {
            return false;
        }
        self.known_sum.add(i, h - old.unwrap_or(0.0));
        self.total_known += h - old.unwrap_or(0.0);
        if old.is_none() {
            self.unknown_count.add(i, -1.0);
            self.measured += 1;
        }
        self.known[i] = Some(h);
        self.heights.insert(self.row_key(i).clone(), h);
        true
    }

    /// Altura supuesta de las filas sin medir: el promedio de las medidas
    /// (se acerca más que un valor fijo) o la estimación inicial.
    fn fallback(&self) -> f64 {
        if self.measured == 0 {
            self.estimated
        } else {
            self.total_known / self.measured as f64
        }
    }

    /// Distancia desde el inicio de la lista hasta el inicio de la fila `i`.
    fn offset_of(&self, i: usize, fb: f64) -> f64 {
        self.known_sum.prefix(i) + self.unknown_count.prefix(i) * fb + self.spacing * i as f64
    }

    fn height_of(&self, i: usize, fb: f64) -> f64 {
        self.known[i].unwrap_or(fb)
    }

    fn total_height(&self) -> f64 {
        let n = self.row_count();
        let unknown = (n - self.measured) as f64;
        self.total_known + unknown * self.fallback() + self.spacing * n.saturating_sub(1) as f64
    }

    /// Primera fila cuyo final queda por debajo de `y` (relativo al inicio de la lista).
    fn first_ending_after(&self, y: f64, fb: f64) -> usize {
        let (mut lo, mut hi) = (0, self.row_count());
        while lo < hi {
            let mid = (lo + hi) / 2;
            if self.offset_of(mid, fb) + self.height_of(mid, fb) < y {
                lo = mid + 1;
            } else {
                hi = mid;
            }
        }
        lo
    }
}

impl<T: Clone + 'static, K: Hash + Eq + Clone + 'static> Widget for LazyWidget<T, K> {
    fn measure(&mut self, _cx: &mut LayoutCx, proposal: Proposal) -> Size {
        let width = match proposal.width {
            Some(w) if w.is_finite() => w,
            _ => self.width,
        };
        // La cantidad de columnas (y con ella la altura total) depende del ancho.
        if width > 0.0 {
            self.set_width(width);
        }
        Size::new(width, self.total_height())
    }

    fn place(&mut self, cx: &mut LayoutCx, rect: Rect) {
        self.width = rect.width();
        self.set_width(rect.width());
        let cols = self.cols();
        let visible = cx
            .visible_rect()
            .map_or(rect, |v| v.intersect(rect))
            .inflate(0.0, OVERSCAN);
        let fb = self.fallback();

        // 1. Qué filas caen en el área visible, según alturas conocidas o estimadas.
        let mut wanted = Vec::new();
        let mut i = self.first_ending_after(visible.y0 - rect.y0, fb);
        while i < self.row_count() {
            if rect.y0 + self.offset_of(i, fb) > visible.y1 {
                break;
            }
            wanted.push(i);
            i += 1;
        }

        // Elementos de esas filas.
        let n = self.items.len();
        let cells: Vec<usize> = wanted
            .iter()
            .flat_map(|&r| r * cols..((r + 1) * cols).min(n))
            .collect();

        // 2. Liberar las celdas que ya no se necesitan.
        let keep: std::collections::HashSet<&K> = cells.iter().map(|&i| &self.keys[i]).collect();
        let gone: Vec<K> = self
            .rows
            .keys()
            .filter(|k| !keep.contains(k))
            .cloned()
            .collect();
        for k in gone {
            if let Some(row) = self.rows.remove(&k) {
                row.scope.dispose();
                cx.remove(row.node);
            }
        }

        // 3. Construir las que faltan.
        for &i in &cells {
            let k = &self.keys[i];
            if !self.rows.contains_key(k) {
                let scope = Scope::new_in(self.parent);
                let view = scope.run(|| (self.view)(self.items[i].clone()));
                let node = cx.build(view, self.env.clone(), scope);
                self.rows.insert(k.clone(), Row { node, scope });
            }
        }
        cx.set_children(
            cells
                .iter()
                .map(|&i| self.rows[&self.keys[i]].node)
                .collect(),
        );

        // 4. Medir y colocar. Si una altura real difiere de la estimada, el tamaño total
        //    cambió: se pide otro pase para que el scroll lo refleje.
        let mut changed = false;
        let mut y = rect.y0 + wanted.first().map_or(0.0, |&i| self.offset_of(i, fb));
        let widths = self.col_widths.clone();
        let total: f64 = widths.iter().sum::<f64>() + self.column_spacing * (cols - 1) as f64;
        let x0 = rect.x0 + ((rect.width() - total) / 2.0).max(0.0);
        let mut pos = 0;
        for &r in &wanted {
            let in_row = (n - r * cols).min(cols);
            let sizes: Vec<Size> = (0..in_row)
                .map(|j| cx.measure_child(pos + j, Proposal::new(Some(widths[j]), None)))
                .collect();
            let h = sizes.iter().map(|s| s.height).fold(0.0, f64::max);
            changed |= self.record_height(r, h);
            let mut x = x0;
            for (j, s) in sizes.iter().enumerate() {
                let cell = Rect::new(x, y, x + widths[j], y + h);
                cx.place_child(pos + j, align_in(cell, *s, 0.5, 0.5));
                x += widths[j] + self.column_spacing;
            }
            pos += in_row;
            y += h + self.spacing;
        }
        if changed {
            cx.request_another_pass();
        }
    }
}
