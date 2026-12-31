//! What a component's clients are told as it happens (ADR-035): which entities a committed request
//! changed, and that permissions changed. The dispatcher finds the changes by comparing the graph
//! before and after, so an application declares nothing.
//!
//! A watcher learns only that something changed, never a value: it reads the entity from its owner.

use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::entity::ValueType;
use digitalrust_core::event::{Event, EventType};
use digitalrust_core::graph::Graph;
use digitalrust_core::id::Id;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

/// The event that names one changed entity: its `id`, its `type`, and the `change`.
pub static ENTITY_CHANGED: EventType = EventType {
    name: "entity_changed",
    data: &[
        ("id", ValueType::Text),
        ("type", ValueType::Text),
        ("change", ValueType::Text),
    ],
};

/// The event that says the caller's permissions may have changed. It carries no data.
pub static PERMISSIONS_CHANGED: EventType = EventType {
    name: "permissions_changed",
    data: &[],
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    Created,
    Updated,
    Deleted,
}

impl What {
    pub fn name(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Updated => "updated",
            Self::Deleted => "deleted",
        }
    }
}

/// One entity a committed request changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub id: Id,
    /// Its type, then every type that one extends.
    pub types: Vec<&'static str>,
    pub what: What,
}

impl Change {
    /// The change as an event of `source`.
    pub fn event(&self, source: &str) -> Event {
        let ty = self.types.first().copied().unwrap_or_default();
        let data = Fields::from([
            ("id".to_owned(), Value::text(self.id.as_str())),
            ("type".to_owned(), Value::text(ty)),
            ("change".to_owned(), Value::text(self.what.name())),
        ]);
        Event::new(source, ENTITY_CHANGED.name, data)
    }
}

/// Every entity that differs between `before` and `after`: its values, its links (both ends), or a
/// value it shows of another entity by a value reference.
// shortcut: compares every entity, as each request already copies them all; keep a change log instead when graphs grow.
pub fn changes(before: &Graph, after: &Graph) -> Vec<Change> {
    let model = after.model();
    let mut found: BTreeMap<Id, What> = BTreeMap::new();
    for entity in after.entities() {
        match before.read(entity.id()) {
            None => {
                found.insert(entity.id().clone(), What::Created);
            }
            Some(old) if old != entity => {
                found.insert(entity.id().clone(), What::Updated);
            }
            Some(_) => {}
        }
    }
    for entity in before.entities() {
        if after.read(entity.id()).is_none() {
            found.insert(entity.id().clone(), What::Deleted);
        }
    }
    // Both are in the same order, so the links of only one side come out of one pass.
    let (mut old, mut new) = (before.links().peekable(), after.links().peekable());
    loop {
        let link = match (old.peek(), new.peek()) {
            (Some(o), Some(n)) if o == n => {
                old.next();
                new.next();
                continue;
            }
            (Some(o), Some(n)) if o < n => old.next(),
            (Some(_), None) => old.next(),
            (_, Some(_)) => new.next(),
            (None, None) => break,
        };
        for end in link.into_iter().flat_map(|l| [&l.parent, &l.child]) {
            found.entry(end.clone()).or_insert(What::Updated);
        }
    }
    if found.is_empty() {
        return Vec::new();
    }
    let shown: Vec<Id> = after
        .entities()
        .filter(|e| !found.contains_key(e.id()))
        .filter(|e| {
            model.value_references(e.entity_type()).any(|r| {
                let far = after.related(e.id(), r.role).unwrap_or_default();
                far.iter().any(|id| found.contains_key(id))
            })
        })
        .map(|e| e.id().clone())
        .collect();
    found.extend(shown.into_iter().map(|id| (id, What::Updated)));
    found
        .into_iter()
        .filter_map(|(id, what)| {
            let entity = after.read(&id).or_else(|| before.read(&id))?;
            let types = model
                .lineage(entity.entity_type())
                .map(|t| t.name)
                .collect();
            Some(Change { id, types, what })
        })
        .collect()
}

/// What a watcher of a component is told.
#[derive(Clone, Debug)]
pub enum Signal {
    Changed(Arc<Change>),
    /// Who may do what has changed; ask again.
    Permissions,
}

/// Takes a signal at once, without waiting and without calling the manager. False when it takes no
/// more, and it is dropped. It is also dropped when its component is removed or replaced.
pub type Watcher = Box<dyn Fn(&Signal) -> bool + Send + Sync>;

/// Where an installed component hands over what each committed request changed.
#[derive(Clone)]
pub struct Observers {
    component: String,
    watchers: Arc<Watchers>,
}

impl Observers {
    pub(crate) fn new(component: &str, watchers: Arc<Watchers>) -> Self {
        Self {
            component: component.to_owned(),
            watchers,
        }
    }

    /// Whether anyone watches the component now, so that nobody compares graphs for nothing.
    pub fn any(&self) -> bool {
        self.watchers.watched(&self.component)
    }

    /// Tells every watcher. Call it only after the changes are stored (Aphrodites 2.7).
    pub fn tell(&self, changes: Vec<Change>) {
        for change in changes {
            let signal = Signal::Changed(Arc::new(change));
            self.watchers.tell(&self.component, &signal);
        }
    }
}

/// The watchers of every installed component.
#[derive(Default)]
pub(crate) struct Watchers(Mutex<State>);

#[derive(Default)]
struct State {
    by_component: BTreeMap<String, Vec<Watcher>>,
    ended: bool,
}

impl Watchers {
    /// False when watching has ended.
    pub(crate) fn add(&self, component: &str, watcher: Watcher) -> bool {
        let mut state = self.lock();
        if !state.ended {
            let of = state.by_component.entry(component.to_owned()).or_default();
            of.push(watcher);
        }
        !state.ended
    }

    pub(crate) fn tell(&self, component: &str, signal: &Signal) {
        if let Some(of) = self.lock().by_component.get_mut(component) {
            of.retain(|watcher| watcher(signal));
        }
    }

    pub(crate) fn tell_all(&self, signal: &Signal) {
        for of in self.lock().by_component.values_mut() {
            of.retain(|watcher| watcher(signal));
        }
    }

    pub(crate) fn drop_of(&self, component: &str) {
        self.lock().by_component.remove(component);
    }

    pub(crate) fn end(&self) {
        let mut state = self.lock();
        state.ended = true;
        state.by_component.clear();
    }

    pub(crate) fn watched(&self, component: &str) -> bool {
        let state = self.lock();
        state
            .by_component
            .get(component)
            .is_some_and(|w| !w.is_empty())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A watcher that panicked leaves whole lists behind.
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}
