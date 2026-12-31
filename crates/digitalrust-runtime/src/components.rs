//! Component management and registration (Aphrodites 2.1–2.3), the identity of a running component
//! (3.3, 3.4), and references to entities that another component owns (2.14).
//!
//! Each installed component has its own dispatcher and store. From outside, and from another
//! component, only the operations its manifest lists are reachable (2.1).

use crate::configuration::{Setting, SettingType, SettingsRegistry};
use crate::dispatcher::Dispatcher;
use crate::iam::{AccessFilter, Caller};
use crate::network::{Answer, Call, Network, Unreachable};
use crate::persistence::Outbox;
use crate::watch::{Change, Observers, Signal, Watcher, Watchers};
use digitalrust_core::concept::Value;
use digitalrust_core::graph::Graph;
use digitalrust_core::id::Id;
use digitalrust_core::manifest::{Binding, Level, Manifest};
use digitalrust_core::operation::{Ending, Input, Operation, OutputType, Refused};
use std::collections::{BTreeMap, BTreeSet};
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

    /// How many seconds a caller given `ending` should wait before trying again, read when the
    /// answer is made, so a changed setting shows in the next answer. None: say nothing.
    fn retry_after(&self, _ending: &Ending) -> Option<u64> {
        None
    }

    /// Called when the component is installed: what its requests change goes to `observers` from
    /// then on (ADR-035). One that does nothing here has no live updates.
    fn observe(&self, _observers: Observers) {}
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

    fn observe(&self, observers: Observers) {
        self.observed_by(observers);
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
    /// No component with this identifier is installed, so none can be replaced.
    Absent(String),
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
    pub identity: Identity,
}

impl Listing {
    /// Unbound when false: it reports nothing to the twin (3.3).
    pub fn bound(&self) -> bool {
        self.manifest.binding.is_some()
    }
}

/// What one caller may do with an installed component now (2.13, ADR-035).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Permissions {
    /// No permission of the component is configured, so every public operation is allowed.
    pub unrestricted: bool,
    /// The public operations the caller may perform, in the manifest's order. No other is allowed.
    pub operations: Vec<String>,
    /// The entity types those operations return, which are the ones the caller learns changes of.
    pub reads: BTreeSet<&'static str>,
}

impl Permissions {
    /// Whether the caller may learn that `change` happened: it may read entities of that type.
    pub fn sees(&self, change: &Change) -> bool {
        change.types.iter().any(|ty| self.reads.contains(ty))
    }
}

/// The settings the manager reads, each known by its own name (3.6).
pub static SETTINGS: [Setting; 1] = [Setting::new("deployment", SettingType::Text, "")];

/// The digests of a build and of its manifest, as opaque `sha256:` texts the host hands over (3.4).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Digests {
    pub build: String,
    pub manifest: String,
}

/// What a running instance states about itself (3.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub component: String,
    pub version: String,
    pub build_digest: String,
    pub manifest_digest: String,
    pub deployment: String,
    /// Fresh at each start, so two instances of one build differ.
    pub instance: Id,
}

#[derive(Clone)]
struct Installed {
    manifest: Manifest,
    component: Arc<dyn Component>,
    identity: Identity,
}

/// Where warnings go that an operator must see, such as a component running unbound.
pub type Warnings = Arc<dyn Fn(&str) + Send + Sync>;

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
    deployment: String,
    warnings: RwLock<Option<Warnings>>,
    watchers: Arc<Watchers>,
}

impl ComponentManager {
    /// A manager for the deployment that `settings`, loaded from [`SETTINGS`] and the host's own, names.
    pub fn new(settings: &SettingsRegistry) -> Self {
        Self {
            deployment: settings.text("deployment").to_owned(),
            ..Self::default()
        }
    }

    /// Sends warnings to `sink` instead of standard error.
    pub fn on_warning(&self, sink: impl Fn(&str) + Send + Sync + 'static) {
        *write(&self.warnings) = Some(Arc::new(sink));
    }

    /// [`Self::install_with`] for a component whose build has no digests.
    // shortcut: its identity states empty digests; drop this once every host digests its builds.
    pub fn install(
        &self,
        manifest: Manifest,
        component: Arc<dyn Component>,
    ) -> Result<(), NotInstalled> {
        self.install_with(manifest, Digests::default(), component)
            .map(drop)
    }

    /// Registers the component's identity and public operations in one step, or nothing (2.1, 2.2),
    /// and starts it as a new instance. A component with no valid binding still starts, unbound, with
    /// a warning (3.3).
    pub fn install_with(
        &self,
        manifest: Manifest,
        digests: Digests,
        component: Arc<dyn Component>,
    ) -> Result<Identity, NotInstalled> {
        check(&manifest, &component.operations())?;
        let identity = self.start(&manifest, digests);
        let unbound = manifest.binding.is_none();
        {
            let mut installed = write(&self.installed);
            if installed.contains_key(&manifest.id) {
                return Err(NotInstalled::Taken(manifest.id));
            }
            component.observe(Observers::new(&manifest.id, self.watchers.clone()));
            installed.insert(
                manifest.id.clone(),
                Installed {
                    manifest,
                    component,
                    identity: identity.clone(),
                },
            );
        }
        if unbound {
            self.warn_unbound(&identity);
        }
        Ok(identity)
    }

    /// Replaces the installed component of `manifest.id` with `component`, a new instance of the
    /// build `digests` names, started by the caller, in one step (7.1). The other components keep
    /// serving, and requests already running in the old build finish there. Refused with nothing
    /// changed when the component part is invalid or nothing of that identifier is installed.
    /// Only [`crate::replacement`] calls it, for the twin and the operator alike, so that no
    /// replacement skips its checks, its way back or its meter (7.2).
    // shortcut: in process, so the old build's requests in flight and the new build's first ones share the store, which serialises them, instead of writes pausing during cutover; pause them when a build runs as its own process.
    pub(crate) fn replace(
        &self,
        manifest: Manifest,
        digests: Digests,
        component: Arc<dyn Component>,
    ) -> Result<Identity, NotInstalled> {
        check(&manifest, &component.operations())?;
        let identity = self.start(&manifest, digests);
        let unbound = manifest.binding.is_none();
        {
            let mut installed = write(&self.installed);
            let Some(entry) = installed.get_mut(&manifest.id) else {
                return Err(NotInstalled::Absent(manifest.id));
            };
            component.observe(Observers::new(&manifest.id, self.watchers.clone()));
            // Whoever watched the old build asks again: the new one may differ in anything.
            self.watchers.drop_of(&manifest.id);
            *entry = Installed {
                manifest,
                component,
                identity: identity.clone(),
            };
        }
        if unbound {
            self.warn_unbound(&identity);
        }
        Ok(identity)
    }

    /// The identity of a new instance (3.4).
    fn start(&self, manifest: &Manifest, digests: Digests) -> Identity {
        Identity {
            component: manifest.id.clone(),
            version: manifest.version.clone(),
            build_digest: digests.build,
            manifest_digest: digests.manifest,
            deployment: self.deployment.clone(),
            instance: Id::generate(),
        }
    }

    fn warn_unbound(&self, identity: &Identity) {
        self.warn(&format!(
            "component `{}` {} runs unbound: its manifest has no valid binding, so it reports nothing to the twin",
            identity.component, identity.version
        ));
    }

    fn warn(&self, message: &str) {
        match read(&self.warnings).as_ref() {
            Some(sink) => sink(message),
            None => eprintln!("warning: {message}"),
        }
    }

    /// What the installed `component` states about itself (3.4).
    pub fn identity(&self, component: &str) -> Option<Identity> {
        read(&self.installed)
            .get(component)
            .map(|i| i.identity.clone())
    }

    /// The binding of an installed `component`; None when it is unbound or not installed, and then
    /// it reports nothing (3.3).
    pub fn binding(&self, component: &str) -> Option<Binding> {
        read(&self.installed)
            .get(component)
            .and_then(|i| i.manifest.binding.clone())
    }

    /// What the installed `component` says about waiting after `ending` ([`Component::retry_after`]).
    pub fn retry_after(&self, component: &str, ending: &Ending) -> Option<u64> {
        let found = read(&self.installed).get(component)?.component.clone();
        found.retry_after(ending)
    }

    /// Releases the component's registration. Requests already running in it finish.
    pub fn remove(&self, id: &str) -> bool {
        let mut installed = write(&self.installed);
        self.watchers.drop_of(id);
        installed.remove(id).is_some()
    }

    pub fn list(&self) -> Vec<Listing> {
        let access = read(&self.access);
        read(&self.installed)
            .values()
            .map(|i| Listing {
                manifest: i.manifest.clone(),
                state: State::Serving,
                unrestricted: access.unrestricted(&i.manifest.id),
                identity: i.identity.clone(),
            })
            .collect()
    }

    /// Replaces who may perform which public operation (2.13). Until set, every component is unrestricted.
    pub fn set_access(&self, filter: AccessFilter) {
        *write(&self.access) = filter;
        self.watchers.tell_all(&Signal::Permissions);
    }

    /// What `caller` may do with an installed `component`, by the filter that decides each call.
    pub fn permissions(&self, caller: &Caller, component: &str) -> Option<Permissions> {
        let found = read(&self.installed).get(component)?.clone();
        let access = read(&self.access);
        let operations: Vec<String> = found
            .manifest
            .operations
            .iter()
            .filter(|o| access.check(caller, component, o).is_ok())
            .cloned()
            .collect();
        let reads = found
            .component
            .operations()
            .iter()
            .filter(|o| operations.contains(&o.name))
            .filter_map(|o| match o.output {
                OutputType::Entity(ty) | OutputType::Entities(ty) => Some(ty),
                OutputType::Nothing | OutputType::Id => None,
            })
            .collect();
        Some(Permissions {
            unrestricted: access.unrestricted(component),
            operations,
            reads,
        })
    }

    /// Tells `watcher` what changes in the installed `component`, until it takes no more or the
    /// component is removed or replaced (ADR-035). It is told every change; what its caller may
    /// see is [`Permissions::sees`]. False when the component is not installed or watching has ended.
    pub fn watch(&self, component: &str, watcher: Watcher) -> bool {
        // Held while adding, so that a removal in between cannot leave the watcher behind.
        let installed = read(&self.installed);
        installed.contains_key(component) && self.watchers.add(component, watcher)
    }

    /// Ends every watch and takes no new one. A host calls it when it shuts down, or the open
    /// connections of its clients hold the shutdown up.
    pub fn end_watches(&self) {
        self.watchers.end();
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
