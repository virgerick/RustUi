//! Reactividad de grano fino para RustUi.
//!
//! - [`Signal`]: valor observable, `Copy`, leído con `get`/`with` y escrito con `set`/`update`.
//! - [`effect`]: closure que se re-ejecuta cuando cambia cualquier señal que leyó.
//! - [`memo`]: valor derivado y cacheado.
//! - [`batch`]: agrupa varias escrituras en una sola propagación.
//! - [`Scope`]: dueño de señales y efectos; al liberarlo se liberan todos (y sus sub-scopes).
//! - [`Observable`] (derive): convierte un struct en un modelo con una señal por campo.
//!
//! El runtime es por hilo (la UI vive en un solo hilo, decisión D4).

// Permite que el código generado por `#[derive(Observable)]` use `::rustui_reactive`
// también dentro de este crate.
extern crate self as rustui_reactive;

pub use rustui_macros::Observable;

use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::marker::PhantomData;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct SignalId(usize);

/// Identificador de un efecto; permite liberarlo con [`dispose_effect`].
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EffectId(usize);

struct SignalSlot {
    value: Rc<RefCell<Box<dyn Any>>>,
    subscribers: HashSet<EffectId>,
    disposed: bool,
}

/// Dueño de señales, efectos y sub-scopes. Las vistas dinámicas crean un scope por
/// cada rama/elemento y lo liberan cuando la rama desaparece.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Scope(usize);

#[derive(Default)]
struct ScopeSlot {
    signals: Vec<SignalId>,
    effects: Vec<EffectId>,
    children: Vec<Scope>,
    cleanups: Vec<Box<dyn FnOnce()>>,
}

struct EffectSlot {
    f: Rc<RefCell<dyn FnMut()>>,
    sources: HashSet<SignalId>,
}

#[derive(Default)]
struct Runtime {
    signals: RefCell<Vec<SignalSlot>>,
    effects: RefCell<Vec<Option<EffectSlot>>>,
    scopes: RefCell<Vec<Option<ScopeSlot>>>,
    owner: Cell<Option<Scope>>,
    observer: Cell<Option<EffectId>>,
    batch_depth: Cell<usize>,
    pending: RefCell<Vec<EffectId>>,
    pending_set: RefCell<HashSet<EffectId>>,
    flushing: Cell<bool>,
}

thread_local! {
    static RT: Runtime = Runtime::default();
}

impl Runtime {
    fn track(&self, id: SignalId) {
        if let Some(eff) = self.observer.get() {
            self.signals.borrow_mut()[id.0].subscribers.insert(eff);
            if let Some(Some(slot)) = self.effects.borrow_mut().get_mut(eff.0) {
                slot.sources.insert(id);
            }
        }
    }

    fn notify(&self, id: SignalId) {
        if self.signals.borrow()[id.0].disposed {
            return;
        }
        let subs: Vec<EffectId> = self.signals.borrow()[id.0]
            .subscribers
            .iter()
            .copied()
            .collect();
        {
            let mut pending = self.pending.borrow_mut();
            let mut set = self.pending_set.borrow_mut();
            for s in subs {
                if set.insert(s) {
                    pending.push(s);
                }
            }
        }
        if self.batch_depth.get() == 0 {
            self.flush();
        }
    }

    fn flush(&self) {
        if self.flushing.replace(true) {
            return; // ya hay un flush en curso más arriba en la pila
        }
        loop {
            let next = {
                let mut pending = self.pending.borrow_mut();
                if pending.is_empty() {
                    break;
                }
                pending.remove(0)
            };
            self.pending_set.borrow_mut().remove(&next);
            self.run_effect(next);
        }
        self.flushing.set(false);
    }

    fn run_effect(&self, id: EffectId) {
        // Limpia las suscripciones anteriores: las dependencias se recalculan en cada ejecución.
        let (f, old_sources) = {
            let mut effects = self.effects.borrow_mut();
            let Some(Some(slot)) = effects.get_mut(id.0) else {
                return;
            };
            (slot.f.clone(), std::mem::take(&mut slot.sources))
        };
        {
            let mut signals = self.signals.borrow_mut();
            for s in old_sources {
                signals[s.0].subscribers.remove(&id);
            }
        }
        let prev = self.observer.replace(Some(id));
        (f.borrow_mut())();
        self.observer.set(prev);
    }
}

/// Señal reactiva. Es `Copy`, así que puede moverse a cualquier closure sin `clone`.
pub struct Signal<T> {
    id: SignalId,
    _ty: PhantomData<fn() -> T>,
}

fn register_signal(id: SignalId) {
    RT.with(|rt| {
        if let Some(owner) = rt.owner.get()
            && let Some(Some(scope)) = rt.scopes.borrow_mut().get_mut(owner.0)
        {
            scope.signals.push(id);
        }
    });
}

fn register_effect(id: EffectId) {
    RT.with(|rt| {
        if let Some(owner) = rt.owner.get()
            && let Some(Some(scope)) = rt.scopes.borrow_mut().get_mut(owner.0)
        {
            scope.effects.push(id);
        }
    });
}

impl Scope {
    /// Crea un scope hijo del scope actual (o raíz si no hay ninguno activo).
    pub fn new() -> Self {
        Self::new_in(current_scope())
    }

    /// Crea un scope hijo de `parent` (`None` = raíz).
    pub fn new_in(parent: Option<Scope>) -> Self {
        RT.with(|rt| {
            let mut scopes = rt.scopes.borrow_mut();
            scopes.push(Some(ScopeSlot::default()));
            let id = Scope(scopes.len() - 1);
            if let Some(p) = parent
                && let Some(Some(slot)) = scopes.get_mut(p.0)
            {
                slot.children.push(id);
            }
            id
        })
    }

    /// Ejecuta `f` con este scope como dueño de lo que se cree adentro.
    pub fn run<R>(self, f: impl FnOnce() -> R) -> R {
        let prev = RT.with(|rt| rt.owner.replace(Some(self)));
        let r = f();
        RT.with(|rt| rt.owner.set(prev));
        r
    }

    /// Libera el scope, sus sub-scopes, efectos y señales.
    pub fn dispose(self) {
        let slot = RT.with(|rt| {
            rt.scopes
                .borrow_mut()
                .get_mut(self.0)
                .and_then(Option::take)
        });
        let Some(slot) = slot else { return };
        for child in slot.children {
            child.dispose();
        }
        for f in slot.cleanups.into_iter().rev() {
            f();
        }
        for e in slot.effects {
            dispose_effect(e);
        }
        RT.with(|rt| {
            let mut signals = rt.signals.borrow_mut();
            for s in slot.signals {
                let sig = &mut signals[s.0];
                sig.disposed = true;
                sig.subscribers.clear();
                sig.value = Rc::new(RefCell::new(Box::new(())));
            }
        });
    }

    /// `true` si el scope sigue vivo.
    pub fn is_alive(self) -> bool {
        RT.with(|rt| matches!(rt.scopes.borrow().get(self.0), Some(Some(_))))
    }
}

impl Default for Scope {
    fn default() -> Self {
        Self::new()
    }
}

/// Registra `f` para ejecutarse cuando se libere el scope actual (si no hay scope, nunca).
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    RT.with(|rt| {
        if let Some(owner) = rt.owner.get()
            && let Some(Some(scope)) = rt.scopes.borrow_mut().get_mut(owner.0)
        {
            scope.cleanups.push(Box::new(f));
        }
    });
}

/// Tipo que puede convertirse en un modelo observable. Se implementa con
/// `#[derive(Observable)]`.
///
/// ```
/// use rustui_reactive::Observable;
///
/// #[derive(Clone, Observable)]
/// struct Perfil { nombre: String, edad: u32 }
///
/// let p = Perfil { nombre: "Ana".into(), edad: 30 }.observe();
/// p.edad.set(31);
/// assert_eq!(p.get().edad, 31);
/// ```
///
/// Solo structs con campos con nombre:
///
/// ```compile_fail
/// #[derive(rustui_reactive::Observable)]
/// enum Estado { Listo }
/// ```
pub trait Observable: Sized + 'static {
    /// Modelo generado: un struct `Copy` con una señal por campo.
    type Model: ObservableModel<Value = Self>;

    /// Crea el modelo (señales nuevas en el scope actual) con este valor inicial.
    fn observe(self) -> Self::Model;
}

/// Modelo observable generado por `#[derive(Observable)]`.
pub trait ObservableModel: Copy + 'static {
    type Value;

    /// Copia del valor completo (registra dependencia de todos los campos).
    fn get(&self) -> Self::Value;

    /// Copia del valor completo sin registrar dependencias.
    fn get_untracked(&self) -> Self::Value;

    /// Reemplaza todos los campos en un solo `batch`.
    fn set(&self, value: Self::Value);
}

/// Scope activo en este momento, si lo hay.
pub fn current_scope() -> Option<Scope> {
    RT.with(|rt| rt.owner.get())
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Signal<T> {}

impl<T> std::fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Signal").field(&self.id.0).finish()
    }
}

/// Crea una señal con un valor inicial (equivalente a `@State` de SwiftUI).
pub fn state<T: 'static>(value: T) -> Signal<T> {
    let id = RT.with(|rt| {
        let mut signals = rt.signals.borrow_mut();
        signals.push(SignalSlot {
            value: Rc::new(RefCell::new(Box::new(value))),
            subscribers: HashSet::new(),
            disposed: false,
        });
        SignalId(signals.len() - 1)
    });
    register_signal(id);
    Signal {
        id,
        _ty: PhantomData,
    }
}

impl<T: 'static> Signal<T> {
    fn cell(&self) -> Rc<RefCell<Box<dyn Any>>> {
        RT.with(|rt| {
            let signals = rt.signals.borrow();
            let slot = &signals[self.id.0];
            assert!(
                !slot.disposed,
                "se usó una señal cuyo scope ya fue liberado (la vista que la creó desapareció)"
            );
            slot.value.clone()
        })
    }

    /// `true` si la señal sigue viva (su scope no fue liberado).
    pub fn is_alive(&self) -> bool {
        RT.with(|rt| !rt.signals.borrow()[self.id.0].disposed)
    }

    /// Lee el valor por referencia y registra la dependencia.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        RT.with(|rt| rt.track(self.id));
        self.with_untracked(f)
    }

    /// Lee el valor sin registrar dependencia.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let cell = self.cell();
        let value = cell.borrow();
        f(value
            .downcast_ref::<T>()
            .expect("tipo de señal inconsistente"))
    }

    /// Modifica el valor en sitio y notifica a los dependientes.
    pub fn update(&self, f: impl FnOnce(&mut T)) {
        {
            let cell = self.cell();
            let mut value = cell.borrow_mut();
            f(value
                .downcast_mut::<T>()
                .expect("tipo de señal inconsistente"));
        }
        RT.with(|rt| rt.notify(self.id));
    }

    /// Reemplaza el valor y notifica a los dependientes.
    pub fn set(&self, value: T) {
        self.update(|v| *v = value);
    }
}

impl<T: Clone + 'static> Signal<T> {
    /// Devuelve una copia del valor y registra la dependencia.
    pub fn get(&self) -> T {
        self.with(T::clone)
    }

    /// Devuelve una copia del valor sin registrar dependencia.
    pub fn get_untracked(&self) -> T {
        self.with_untracked(T::clone)
    }
}

/// Crea un efecto: se ejecuta de inmediato y vuelve a ejecutarse cada vez que
/// cambia alguna señal que leyó en su última ejecución.
pub fn effect(f: impl FnMut() + 'static) -> EffectId {
    let id = RT.with(|rt| {
        let mut effects = rt.effects.borrow_mut();
        effects.push(Some(EffectSlot {
            f: Rc::new(RefCell::new(f)),
            sources: HashSet::new(),
        }));
        EffectId(effects.len() - 1)
    });
    register_effect(id);
    RT.with(|rt| rt.run_effect(id));
    id
}

/// Libera un efecto: deja de ejecutarse y suelta sus dependencias.
pub fn dispose_effect(id: EffectId) {
    RT.with(|rt| {
        let slot = rt.effects.borrow_mut().get_mut(id.0).and_then(Option::take);
        if let Some(slot) = slot {
            let mut signals = rt.signals.borrow_mut();
            for s in slot.sources {
                signals[s.0].subscribers.remove(&id);
            }
        }
    });
}

/// Valor derivado de solo lectura. Solo notifica cuando el resultado cambia.
pub struct Memo<T>(Signal<Option<T>>);

impl<T> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Memo<T> {}

impl<T: Clone + 'static> Memo<T> {
    pub fn get(&self) -> T {
        self.0.with(|v| v.clone().expect("memo sin inicializar"))
    }
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.0
            .with(|v| f(v.as_ref().expect("memo sin inicializar")))
    }
}

/// Crea un valor derivado (`memo`) que se recalcula cuando cambian sus dependencias.
pub fn memo<T: PartialEq + Clone + 'static>(mut f: impl FnMut() -> T + 'static) -> Memo<T> {
    let out = state::<Option<T>>(None);
    effect(move || {
        let next = f();
        let changed = out.with_untracked(|cur| cur.as_ref() != Some(&next));
        if changed {
            out.set(Some(next));
        }
    });
    Memo(out)
}

/// Ejecuta `f` sin registrar dependencias en el efecto actual.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let prev = RT.with(|rt| rt.observer.replace(None));
    let r = f();
    RT.with(|rt| rt.observer.set(prev));
    r
}

/// Agrupa las escrituras hechas dentro de `f`: los efectos se ejecutan una sola vez al final.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    RT.with(|rt| rt.batch_depth.set(rt.batch_depth.get() + 1));
    let r = f();
    RT.with(|rt| {
        rt.batch_depth.set(rt.batch_depth.get() - 1);
        if rt.batch_depth.get() == 0 {
            rt.flush();
        }
    });
    r
}

/// Referencia de lectura/escritura a un valor que vive en otro lado
/// (equivalente a `@Binding` de SwiftUI). Los controles editables la reciben.
pub struct Binding<T> {
    get: Rc<dyn Fn() -> T>,
    set: Rc<dyn Fn(T)>,
}

impl<T> Clone for Binding<T> {
    fn clone(&self) -> Self {
        Self {
            get: self.get.clone(),
            set: self.set.clone(),
        }
    }
}

impl<T: 'static> Binding<T> {
    /// Binding a partir de funciones de lectura y escritura.
    pub fn new(get: impl Fn() -> T + 'static, set: impl Fn(T) + 'static) -> Self {
        Self {
            get: Rc::new(get),
            set: Rc::new(set),
        }
    }

    /// Lee el valor (registra dependencia si la lectura usa señales).
    pub fn get(&self) -> T {
        (self.get)()
    }

    pub fn set(&self, value: T) {
        (self.set)(value)
    }

    /// Binding derivado: proyecta un campo de una señal, p. ej.
    /// `Binding::map(todo, |t| t.done, |t, v| t.done = v)`.
    pub fn map<S: Clone + 'static>(
        source: Signal<S>,
        get: impl Fn(&S) -> T + 'static,
        set: impl Fn(&mut S, T) + 'static,
    ) -> Self {
        Self::new(
            move || source.with(&get),
            move |v| source.update(|s| set(s, v)),
        )
    }
}

impl<T: Clone + 'static> From<Signal<T>> for Binding<T> {
    fn from(signal: Signal<T>) -> Self {
        Self::new(move || signal.get(), move |v| signal.set(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_runs_on_change() {
        let count = state(0);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        effect(move || s.borrow_mut().push(count.get()));
        count.set(1);
        count.update(|c| *c += 1);
        assert_eq!(*seen.borrow(), vec![0, 1, 2]);
    }

    #[test]
    fn batch_coalesces() {
        let a = state(1);
        let b = state(2);
        let runs = Rc::new(Cell::new(0));
        let r = runs.clone();
        effect(move || {
            let _ = a.get() + b.get();
            r.set(r.get() + 1);
        });
        batch(|| {
            a.set(10);
            b.set(20);
        });
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn dynamic_dependencies() {
        let flag = state(true);
        let a = state(1);
        let b = state(2);
        let runs = Rc::new(Cell::new(0));
        let r = runs.clone();
        effect(move || {
            r.set(r.get() + 1);
            let _ = if flag.get() { a.get() } else { b.get() };
        });
        b.set(3); // no es dependencia todavía
        assert_eq!(runs.get(), 1);
        flag.set(false);
        a.set(5); // ya no es dependencia
        assert_eq!(runs.get(), 2);
        b.set(4);
        assert_eq!(runs.get(), 3);
    }

    #[test]
    fn memo_only_propagates_changes() {
        let n = state(3);
        let even = memo(move || n.get() % 2 == 0);
        let runs = Rc::new(Cell::new(0));
        let r = runs.clone();
        effect(move || {
            let _ = even.get();
            r.set(r.get() + 1);
        });
        n.set(5); // sigue impar
        assert_eq!(runs.get(), 1);
        n.set(6);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn scope_disposes_children() {
        let n = state(0);
        let runs = Rc::new(Cell::new(0));
        let outer = Scope::new_in(None);
        let (inner_sig, r) = (Cell::new(None), runs.clone());
        outer.run(|| {
            effect(move || {
                let _ = n.get();
                r.set(r.get() + 1);
            });
            let inner = Scope::new();
            inner.run(|| inner_sig.set(Some(state(5))));
        });
        let inner_sig = inner_sig.get().unwrap();
        assert!(inner_sig.is_alive());
        outer.dispose();
        n.set(1);
        assert_eq!(runs.get(), 1);
        assert!(!inner_sig.is_alive());
        assert!(!outer.is_alive());
    }

    #[test]
    fn cleanup_runs_on_dispose() {
        let ran = Rc::new(Cell::new(false));
        let scope = Scope::new_in(None);
        let r = ran.clone();
        scope.run(|| on_cleanup(move || r.set(true)));
        assert!(!ran.get());
        scope.dispose();
        assert!(ran.get());
    }

    #[test]
    fn dispose_stops_effect() {
        let n = state(0);
        let runs = Rc::new(Cell::new(0));
        let r = runs.clone();
        let id = effect(move || {
            let _ = n.get();
            r.set(r.get() + 1);
        });
        dispose_effect(id);
        n.set(1);
        assert_eq!(runs.get(), 1);
    }
}
