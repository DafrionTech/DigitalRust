//! Component management and registration (Aphrodites 2.1–2.3), and references to entities that
//! another component owns (2.14).
//!
//! Each installed component has its own dispatcher and store. From outside, and from another
//! component, only the operations its manifest lists are reachable (2.1).

use crate::dispatcher::Dispatcher;
use crate::iam::{AccessFilter, Caller};
use crate::network::{Answer, Call, Network, Unreachable};
use crate::persistence::Outbox;
use digitalrust_core::concept::Value;
use digitalrust_core::graph::Graph;
use digitalrust_core::id::Id;
use digitalrust_core::manifest::{Level, Manifest};
use digitalrust_core::operation::{Ending, Input, Operation, Refused};
use std::collections::BTreeMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, RwLock};

/// The specification version this framework implements.
pub const SPECIFICATION: &str = "3.0";
/// The highest level this framework has demonstrated, never more (spec §1, Step 2).
pub const LEVEL: Level = Level::C;

/// What the manager serves: a dispatcher over its own store.
pub trait Component: Send + Sync {
    fn operations(&self) -> Vec<Operation>;
    fn serve<'a>(
        &'a self,
        operation: &'a str,
        input: Input,
    ) -> Pin<Box<dyn Future<Output = Ending> + Send + 'a>>;
}

impl<S: Outbox + Send + Sync + 'static> Component for Dispatcher<S> {
    fn operations(&self) -> Vec<Operation> {
        Dispatcher::operations(self).cloned().collect()
    }

    fn serve<'a>(
        &'a self,
        operation: &'a str,
        input: Input,
    ) -> Pin<Box<dyn Future<Output = Ending> + Send + 'a>> {
        Box::pin(self.dispatch(operation, input))
    }
}

/// Why a component was not installed. Nothing of it was registered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotInstalled {
    /// The component part is invalid; the message names the field.
    Invalid(String),
    /// It needs a specification version or a level this framework does not offer.
    NeedsMore(String),
    /// A component with this identifier is installed.
    Taken(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Serving,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    pub manifest: Manifest,
    pub state: State,
    /// No permission of this component is configured, so every public operation is allowed (2.13).
    pub unrestricted: bool,
}

#[derive(Clone)]
struct Installed {
    manifest: Manifest,
    component: Arc<dyn Component>,
}

enum Reach {
    Absent,
    NotPublic,
}

/// Installs, lists and removes components while the others keep serving (2.3). It is also the
/// in-process [`Network`] between them.
#[derive(Default)]
pub struct ComponentManager {
    installed: RwLock<BTreeMap<String, Installed>>,
    networks: RwLock<BTreeMap<String, Arc<dyn Network>>>,
    access: RwLock<AccessFilter>,
}

impl ComponentManager {
    /// Registers the component's identity and public operations in one step, or nothing (2.1, 2.2).
    pub fn install(
        &self,
        manifest: Manifest,
        component: Arc<dyn Component>,
    ) -> Result<(), NotInstalled> {
        check(&manifest, &component.operations())?;
        let mut installed = write(&self.installed);
        if installed.contains_key(&manifest.id) {
            return Err(NotInstalled::Taken(manifest.id));
        }
        installed.insert(
            manifest.id.clone(),
            Installed {
                manifest,
                component,
            },
        );
        Ok(())
    }

    /// Releases the component's registration. Requests already running in it finish.
    pub fn remove(&self, id: &str) -> bool {
        write(&self.installed).remove(id).is_some()
    }

    pub fn list(&self) -> Vec<Listing> {
        let access = read(&self.access);
        read(&self.installed)
            .values()
            .map(|i| Listing {
                manifest: i.manifest.clone(),
                state: State::Serving,
                unrestricted: access.unrestricted(&i.manifest.id),
            })
            .collect()
    }

    /// Replaces who may perform which public operation (2.13). Until set, every component is unrestricted.
    pub fn set_access(&self, filter: AccessFilter) {
        *write(&self.access) = filter;
    }

    /// Calls with this `decorator` go over `network` (2.5).
    pub fn connect(&self, decorator: &str, network: Arc<dyn Network>) {
        write(&self.networks).insert(decorator.to_owned(), network);
    }

    /// A request from outside, by an anonymous caller.
    pub async fn call(&self, component: &str, operation: &str, input: Input) -> Ending {
        self.call_as(&Caller::Anonymous, component, operation, input)
            .await
    }

    /// A request from outside. A component that is not installed has no operations. The access
    /// filter is asked before any method runs; a "no" ends the request as not allowed (2.13).
    pub async fn call_as(
        &self,
        caller: &Caller,
        component: &str,
        operation: &str,
        input: Input,
    ) -> Ending {
        let target = match self.reach(component, operation) {
            Ok(target) => target,
            Err(_) => {
                return Ending::Refused(Refused::UnknownOperation(format!(
                    "{component}/{operation}"
                )));
            }
        };
        if let Err(refused) = read(&self.access).check(caller, component, operation) {
            return Ending::Refused(refused);
        }
        target.serve(operation, input).await
    }

    /// Whether `operation` is a public operation of an installed `component`.
    pub fn offers(&self, component: &str, operation: &str) -> bool {
        self.reach(component, operation).is_ok()
    }

    fn reach(&self, component: &str, operation: &str) -> Result<Arc<dyn Component>, Reach> {
        let installed = read(&self.installed);
        let found = installed.get(component).ok_or(Reach::Absent)?;
        if !found.manifest.operations.iter().any(|o| o == operation) {
            return Err(Reach::NotPublic);
        }
        Ok(found.component.clone())
    }
}

impl Network for ComponentManager {
    fn call(&self, call: Call) -> Answer<'_> {
        Box::pin(async move {
            if !call.decorator.is_empty() {
                let Some(network) = read(&self.networks).get(&call.decorator).cloned() else {
                    return Err(Unreachable);
                };
                // The far side runs the call where it arrives.
                let arrived = Call {
                    decorator: String::new(),
                    ..call
                };
                return network.call(arrived).await;
            }
            match self.reach(&call.component, &call.operation) {
                Ok(target) => {
                    // shortcut: a call does not name the component that makes it, so flows run as an anonymous caller; add the source component to `Call` when a deployment restricts flows between components.
                    let allowed = read(&self.access).check(
                        &Caller::Anonymous,
                        &call.component,
                        &call.operation,
                    );
                    match allowed {
                        Ok(()) => Ok(target.serve(&call.operation, call.input).await),
                        Err(refused) => Ok(Ending::Refused(refused)),
                    }
                }
                Err(Reach::Absent) => Err(Unreachable),
                Err(Reach::NotPublic) => Ok(Ending::Refused(Refused::UnknownOperation(
                    call.operation.clone(),
                ))),
            }
        })
    }
}

/// The component part must be complete, and need no more than this framework offers (2.2).
fn check(manifest: &Manifest, operations: &[Operation]) -> Result<(), NotInstalled> {
    let invalid = |m: String| Err(NotInstalled::Invalid(m));
    for (field, text) in [
        ("id", &manifest.id),
        ("name", &manifest.name),
        ("version", &manifest.version),
        ("needs.specification", &manifest.needs.specification),
    ] {
        if text.is_empty() {
            return invalid(format!("the component part has no `{field}`"));
        }
    }
    for name in &manifest.operations {
        if !operations.iter().any(|o| &o.name == name) {
            return invalid(format!("the component has no operation `{name}`"));
        }
    }
    // shortcut: a framework offers exactly one specification version; compare versions once there are two.
    if manifest.needs.specification != SPECIFICATION {
        return Err(NotInstalled::NeedsMore(format!(
            "specification {}, this framework offers {SPECIFICATION}",
            manifest.needs.specification
        )));
    }
    if manifest.needs.level > LEVEL {
        return Err(NotInstalled::NeedsMore(format!(
            "level {:?}, this framework offers {LEVEL:?}",
            manifest.needs.level
        )));
    }
    Ok(())
}

fn read<T>(lock: &RwLock<T>) -> std::sync::RwLockReadGuard<'_, T> {
    // The maps are changed by single inserts and removals, so a poisoned lock still holds a whole map.
    lock.read().unwrap_or_else(|e| e.into_inner())
}

fn write<T>(lock: &RwLock<T>) -> std::sync::RwLockWriteGuard<'_, T> {
    lock.write().unwrap_or_else(|e| e.into_inner())
}

/// A stored reference to an entity another component owns: the owner's identifier and the
/// entity's, and none of its values (2.14). It is read with [`crate::dispatcher::Work::follow`].
///
/// It is kept as two text values of the holding entity, `<role>.component` and `<role>.id`, which
/// the model declares.
// shortcut: the model does not know these two values form a relationship, so 1.4 multiplicity is not
// checked for them; give the model a cross-component end when the generator emits one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reference {
    pub role: String,
    pub component: String,
    pub entity: Id,
}

impl Reference {
    pub fn new(role: &str, component: &str, entity: Id) -> Self {
        Self {
            role: role.to_owned(),
            component: component.to_owned(),
            entity,
        }
    }

    /// The reference `role` of `holder` holds. None when the entity or the reference is missing.
    pub fn of(graph: &Graph, holder: &Id, role: &str) -> Option<Self> {
        let text = |part: &str| match graph.value(holder, &format!("{role}.{part}")) {
            Ok(Some(Value::Text(t))) if !t.is_empty() => Some(t),
            _ => None,
        };
        Some(Self::new(
            role,
            &text("component")?,
            Id::from_text(text("id")?),
        ))
    }

    /// The two values that store it.
    pub fn values(&self) -> [(String, Value); 2] {
        [
            (
                format!("{}.component", self.role),
                Value::text(&self.component),
            ),
            (
                format!("{}.id", self.role),
                Value::text(self.entity.as_str()),
            ),
        ]
    }
}
