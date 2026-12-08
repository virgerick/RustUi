//! Vistas dinámicas: contenido que aparece, desaparece o se repite según el estado.
//!
//! - [`dyn_view`]: reconstruye su contenido cuando cambian las señales que lee el closure.
//! - [`when`]: equivalente a `if`/`else` de SwiftUI; solo reconstruye al cambiar de rama.
//! - [`ForEach`]: lista con identidad por clave; conserva las filas existentes y
//!   solo construye/elimina las que entran o salen.
//! - `Option<V>`: vista opcional estática.
//!
//! Cada rama o fila vive en su propio [`Scope`]: al desaparecer se liberan sus nodos,
//! efectos y señales.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::Hash;
use std::rc::Rc;

use rustui_reactive::{Scope, current_scope, effect, memo};
use rustui_render::kurbo::Size;

use crate::view::{AnyView, View};
use crate::widget::{BuildCx, LayoutCx, NodeId, Proposal, UpdateCx, Widget};

/// Nodo transparente: sus hijos participan directamente en el layout del padre.
pub(crate) struct FragmentWidget;

impl Widget for FragmentWidget {
    fn measure(&mut self, _cx: &mut LayoutCx, _proposal: Proposal) -> Size {
        Size::ZERO
    }
    fn is_fragment(&self) -> bool {
        true
    }
}

impl<V: View> View for Option<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        match self {
            Some(v) => v.build(cx),
            None => cx.add(FragmentWidget, vec![]),
        }
    }
}

/// Reemplaza los hijos de `node` por una única vista nueva, liberando lo anterior.
fn replace_content(
    ucx: &mut UpdateCx,
    node: NodeId,
    slot: &Cell<Option<Scope>>,
    parent: Option<Scope>,
    env: crate::env::Env,
    view: impl View,
) {
    if !ucx.contains(node) {
        return;
    }
    if let Some(old) = slot.take() {
        old.dispose();
    }
    for c in ucx.tree.node(node).children.clone() {
        ucx.remove(c);
    }
    let scope = Scope::new_in(parent);
    let child = ucx.build(view, env, scope);
    slot.set(Some(scope));
    ucx.set_children(node, vec![child]);
}

/// Vista cuyo contenido se reconstruye cuando cambian las señales leídas por `f`.
///
/// ```ignore
/// dyn_view(move || Text::new(format!("{} elementos", items.with(Vec::len))))
/// ```
pub fn dyn_view<V: View>(f: impl Fn() -> V + 'static) -> DynView<V> {
    DynView(Box::new(f))
}

pub struct DynView<V>(Box<dyn Fn() -> V>);

impl<V: View> View for DynView<V> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let node = cx.add(FragmentWidget, vec![]);
        let env = cx.env().clone();
        let updater = cx.tree_updater();
        let parent = current_scope();
        let slot = Rc::new(Cell::new(None::<Scope>));
        let f = self.0;
        effect(move || {
            let view = f();
            let (env, slot) = (env.clone(), slot.clone());
            updater.update(move |ucx| replace_content(ucx, node, &slot, parent, env, view));
        });
        node
    }
}

/// Muestra `then` mientras `cond` sea verdadera (equivalente a `if` en SwiftUI).
/// Agrega una rama alternativa con [`When::otherwise`].
pub fn when<V: View>(cond: impl Fn() -> bool + 'static, then: impl Fn() -> V + 'static) -> When {
    When {
        cond: Box::new(cond),
        then: Rc::new(move || then().boxed()),
        otherwise: None,
    }
}

pub struct When {
    cond: Box<dyn Fn() -> bool>,
    then: Rc<dyn Fn() -> AnyView>,
    otherwise: Option<Rc<dyn Fn() -> AnyView>>,
}

impl When {
    /// Vista a mostrar cuando la condición es falsa (`else`).
    pub fn otherwise<V: View>(mut self, view: impl Fn() -> V + 'static) -> Self {
        self.otherwise = Some(Rc::new(move || view().boxed()));
        self
    }
}

impl View for When {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        // El memo evita reconstruir si la condición se recalcula pero no cambia de valor.
        let cond = memo(self.cond);
        let (then, otherwise) = (self.then, self.otherwise);
        dyn_view(move || {
            if cond.get() {
                Some(then())
            } else {
                otherwise.as_ref().map(|f| f())
            }
        })
        .build(cx)
    }
}

/// Lista dinámica con identidad por clave (equivalente a `ForEach` de SwiftUI).
///
/// Las filas cuya clave sigue presente **no** se reconstruyen: si un elemento debe cambiar
/// su aspecto, guarda ese estado en señales dentro del elemento.
pub struct ForEach<T, K> {
    items: Box<dyn Fn() -> Vec<T>>,
    key: Rc<dyn Fn(&T) -> K>,
    view: Rc<dyn Fn(T) -> AnyView>,
}

impl<T: 'static, K: Hash + Eq + 'static> ForEach<T, K> {
    pub fn new<V: View>(
        items: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        view: impl Fn(T) -> V + 'static,
    ) -> Self {
        Self {
            items: Box::new(items),
            key: Rc::new(key),
            view: Rc::new(move |t| view(t).boxed()),
        }
    }
}

struct Row<K> {
    key: K,
    node: NodeId,
    scope: Scope,
}

impl<T: 'static, K: Hash + Eq + 'static> View for ForEach<T, K> {
    fn build(self, cx: &mut BuildCx) -> NodeId {
        let node = cx.add(FragmentWidget, vec![]);
        let env = cx.env().clone();
        let updater = cx.tree_updater();
        let parent = current_scope();
        let rows: Rc<RefCell<Vec<Row<K>>>> = Rc::default();
        let (items, key, view) = (self.items, self.key, self.view);
        effect(move || {
            let items = items();
            let (env, rows, key, view) = (env.clone(), rows.clone(), key.clone(), view.clone());
            updater.update(move |ucx| {
                if !ucx.contains(node) {
                    return;
                }
                let mut old: HashMap<K, (NodeId, Scope)> = rows
                    .borrow_mut()
                    .drain(..)
                    .map(|r| (r.key, (r.node, r.scope)))
                    .collect();
                let mut new_rows = Vec::with_capacity(items.len());
                for item in items {
                    let k = key(&item);
                    let (n, scope) = match old.remove(&k) {
                        Some(existing) => existing,
                        None => {
                            let scope = Scope::new_in(parent);
                            let v = scope.run(|| view(item));
                            (ucx.build(v, env.clone(), scope), scope)
                        }
                    };
                    new_rows.push(Row {
                        key: k,
                        node: n,
                        scope,
                    });
                }
                for (_, (n, scope)) in old {
                    scope.dispose();
                    ucx.remove(n);
                }
                ucx.set_children(node, new_rows.iter().map(|r| r.node).collect());
                *rows.borrow_mut() = new_rows;
            });
        });
        node
    }
}
