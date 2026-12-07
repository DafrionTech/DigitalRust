//! Logic component: runs every request in the order of spec §2 (Aphrodites 1.12–1.15, 2.4, 2.14).
//!
//! Order: resolve the operation, check its input, open the unit of work, run the method and its
//! action sequence (staging events), evaluate the rules, commit the changes with an outbox row per
//! event, publish the events, translate the ending. Action keys may lead into other components
//! (2.4). The access filter (step 2) is asked by [`crate::components::ComponentManager`] before
//! a request reaches this dispatcher.

use crate::components::Reference;
use crate::events::{Bus, Event, EventType};
use crate::network::{Call, Network, Unreachable};
use crate::persistence::{Outbox, StorageFailure, WorkError};
use digitalrust_core::action_key::ActionKey;
use digitalrust_core::concept::{Fields, Value};
use digitalrust_core::entity::{Kind, Model, Side, ValueType};
use digitalrust_core::graph::{Graph, Related};
use digitalrust_core::id::Id;
use digitalrust_core::operation::{
    Ending, Field, FieldType, Input, Operation, Output, OutputType, Refused, View, id,
};
use digitalrust_core::validation::Refusal;
use std::collections::BTreeMap;
use std::sync::{Arc, Weak};
#[cfg(feature = "telemetry")]
use tracing::Instrument as _;

/// A controller method. It stages changes on the request's graph and may raise actions; it cannot commit.
pub type Method = Arc<dyn Fn(&mut Work<'_>, &Input) -> Result<Output, WorkError> + Send + Sync>;

/// Rules evaluated on the staged changes: the graph before the request and the graph after it.
/// A refusal refuses the whole request and keeps none of its changes.
pub type RulesHook = Box<dyn Fn(&Graph, &mut Graph) -> Result<(), Refusal> + Send + Sync>;

/// A controller's methods, and the public operations among them. An operation's method has its name.
pub struct Controller {
    name: &'static str,
    operations: Vec<Operation>,
    methods: BTreeMap<String, Method>,
}

impl Controller {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            operations: Vec::new(),
            methods: BTreeMap::new(),
        }
    }

    /// A method only actions reach. Panics on a repeated name: that is a defect of the application.
    pub fn method(
        mut self,
        name: impl Into<String>,
        method: impl Fn(&mut Work<'_>, &Input) -> Result<Output, WorkError> + Send + Sync + 'static,
    ) -> Self {
        let name = name.into();
        assert!(
            !self.methods.contains_key(&name),
            "{} has two methods named `{name}`",
            self.name
        );
        self.methods.insert(name, Arc::new(method));
        self
    }

    /// A public operation and its one method (1.12).
    pub fn operation(
        self,
        operation: Operation,
        method: impl Fn(&mut Work<'_>, &Input) -> Result<Output, WorkError> + Send + Sync + 'static,
    ) -> Self {
        let mut this = self.method(operation.name.clone(), method);
        this.operations.push(operation);
        this
    }

    /// `create_`, `read_`, `list_`, `update_` and `delete_` for `ty`, typed from the model, so no
    /// storage code is written per type (1.8). Create takes the values, an identifier for each to-one
    /// role, and `role.value` for the values of an owned child; update takes the writable values,
    /// to-one roles, and `role.value` for the writable values of an owned child. List takes the values, and `role` (an identifier) and `role.value` for each
    /// navigable to-one role; every given field must match, and none lists every entity of the type.
    pub fn crud(self, model: &'static Model, ty: &'static str) -> Self {
        let name = snake(ty);
        let to_one: Vec<Side> = model.sides(ty).filter(|s| s.far.max == Some(1)).collect();
        let owns = |s: &Side| s.relationship.kind == Kind::Composition && s.near_is_parent;
        let field = |name: String, ty: ValueType| {
            Field::optional(
                name,
                match ty {
                    ValueType::Text => FieldType::Text,
                    ValueType::Integer => FieldType::Integer,
                },
            )
        };
        let key = || Field::required("id", FieldType::Id);
        let op = |verb: &str, input, output| Operation {
            name: format!("{verb}_{name}"),
            input,
            output,
        };

        let mut create_input: Vec<Field> = model
            .values(ty)
            .map(|d| field(d.name.into(), d.ty))
            .collect();
        for s in &to_one {
            if owns(s) {
                create_input.extend(
                    model
                        .values(s.far.entity_type)
                        .map(|d| field(format!("{}.{}", s.far.role, d.name), d.ty)),
                );
            } else {
                create_input.push(Field::optional(s.far.role, FieldType::Id));
            }
        }
        let mut list_input: Vec<Field> = model
            .values(ty)
            .map(|d| field(d.name.into(), d.ty))
            .collect();
        for s in to_one.iter().filter(|s| s.far.navigable) {
            list_input.push(Field::optional(s.far.role, FieldType::Id));
            list_input.extend(
                model
                    .values(s.far.entity_type)
                    .map(|d| field(format!("{}.{}", s.far.role, d.name), d.ty)),
            );
        }
        let changeable: Vec<Side> = to_one
            .iter()
            .copied()
            .filter(|s| s.relationship.kind != Kind::Composition)
            .collect();
        let mut update_input = vec![key()];
        update_input.extend(
            model
                .values(ty)
                .filter(|d| !d.read_only)
                .map(|d| field(d.name.into(), d.ty)),
        );
        update_input.extend(
            changeable
                .iter()
                .map(|s| Field::optional(s.far.role, FieldType::Id)),
        );
        let owned: Vec<Side> = to_one.iter().copied().filter(owns).collect();
        for s in &owned {
            update_input.extend(
                model
                    .values(s.far.entity_type)
                    .filter(|d| !d.read_only)
                    .map(|d| field(format!("{}.{}", s.far.role, d.name), d.ty)),
            );
        }

        self.operation(
            op("create", create_input, OutputType::Id),
            move |w, input| {
                let values = model
                    .values(ty)
                    .filter_map(|d| Some((d.name, input.get(d.name)?.clone())));
                let mut related = Vec::new();
                for s in &to_one {
                    if owns(s) {
                        let given: Vec<_> = model
                            .values(s.far.entity_type)
                            .filter_map(|d| {
                                Some((
                                    d.name,
                                    input.get(&format!("{}.{}", s.far.role, d.name))?.clone(),
                                ))
                            })
                            .collect();
                        if !given.is_empty() {
                            related.push((s.far.role, Related::New(given)));
                        }
                    } else if let Some(other) = id(input, s.far.role) {
                        related.push((s.far.role, Related::Existing(other)));
                    }
                }
                Ok(Output::Id(w.graph.create(ty, values, related)?))
            },
        )
        .operation(
            op("read", vec![key()], OutputType::Entity(ty)),
            move |w, input| {
                let found = typed_id(w.graph, input, ty).ok();
                Ok(Output::Entity(found.and_then(|id| View::of(w.graph, &id))))
            },
        )
        .operation(
            op("list", list_input, OutputType::Entities(ty)),
            move |w, input| {
                let g: &Graph = w.graph;
                // Checked input names only values and navigable roles, so `related` cannot refuse here.
                let matches = |e: &Id| {
                    input.iter().all(|(name, wanted)| {
                        let (role, value) = match name.split_once('.') {
                            Some((role, value)) => (role, Some(value)),
                            None if model.values(ty).any(|d| d.name == name) => {
                                return g.read(e).and_then(|e| e.get(name)) == Some(wanted);
                            }
                            None => (name.as_str(), None),
                        };
                        let related = g.related(e, role).unwrap_or_default();
                        related.iter().any(|r| match value {
                            None => *wanted == Value::text(r.as_str()),
                            Some(v) => g.read(r).and_then(|r| r.get(v)) == Some(wanted),
                        })
                    })
                };
                // shortcut: scans every entity and answers every match unpaged; add paging and an index when stores grow.
                let views = g
                    .entities()
                    .filter(|e| model.is_a(e.entity_type(), ty) && matches(e.id()))
                    .filter_map(|e| View::of(g, e.id()))
                    .collect();
                Ok(Output::Entities(views))
            },
        )
        .operation(
            op("update", update_input, OutputType::Nothing),
            move |w, input| {
                let target = typed_id(w.graph, input, ty)?;
                for d in model.values(ty).filter(|d| !d.read_only) {
                    if let Some(value) = input.get(d.name) {
                        w.graph.update(&target, d.name, value.clone())?;
                    }
                }
                for s in &changeable {
                    if let Some(other) = id(input, s.far.role) {
                        w.graph.replace(&target, s.far.role, &other)?;
                    }
                }
                for s in &owned {
                    let given: Vec<_> = model
                        .values(s.far.entity_type)
                        .filter(|d| !d.read_only)
                        .filter_map(|d| {
                            Some((
                                d.name,
                                input.get(&format!("{}.{}", s.far.role, d.name))?.clone(),
                            ))
                        })
                        .collect();
                    if given.is_empty() {
                        continue;
                    }
                    match w.graph.related(&target, s.far.role)?.pop() {
                        Some(child) => {
                            for (name, value) in given {
                                w.graph.update(&child, name, value)?;
                            }
                        }
                        // An optional owned child not there yet is created under the entity.
                        None => {
                            let back = vec![(s.near.role, Related::Existing(target.clone()))];
                            w.graph.create(s.far.entity_type, given, back)?;
                        }
                    }
                }
                Ok(Output::Nothing)
            },
        )
        .operation(
            op("delete", vec![key()], OutputType::Nothing),
            move |w, input| {
                let target = typed_id(w.graph, input, ty)?;
                w.graph.delete(&target)?;
                Ok(Output::Nothing)
            },
        )
    }
}

/// The required `id` of checked input.
fn the_id(input: &Input) -> Id {
    id(input, "id").expect("checked input has its required `id`")
}

/// The checked `id`, when it names an entity of `ty`; another type's entity is unknown here.
fn typed_id(graph: &Graph, input: &Input, ty: &str) -> Result<Id, Refusal> {
    let id = the_id(input);
    match graph.read(&id) {
        Some(e) if graph.model().is_a(e.entity_type(), ty) => Ok(id),
        _ => Err(Refusal::NoSuchEntity(id)),
    }
}

fn snake(name: &str) -> String {
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        if c.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

struct Routes {
    controllers: Vec<Controller>,
    keys: Vec<ActionKey>,
}

/// How many calls into other components one request may make.
const MAX_CALLS: usize = 16;

/// The calls a request made into other components, and their answers.
///
/// A store's unit of work is synchronous, so a method cannot wait for another component inside it.
/// When a method asks a call that has no answer yet, the unit of work is abandoned, keeping nothing;
/// the dispatcher makes the call outside it and runs the method again, which then reads the answer.
/// No transaction is held open while another component works (spec §2).
// shortcut: a method with n calls runs n + 1 times; give methods an async form when one is expensive to repeat.
#[derive(Default)]
struct Calls {
    answered: Vec<(Call, Result<Ending, Unreachable>)>,
    asked: usize,
    pending: Option<Call>,
    /// Set when following a reference found its owner unreachable: the request ends with this outcome.
    unavailable: Option<String>,
}

enum Route<'a> {
    Local(&'static str, &'a Method),
    Peer(Call),
}

/// A call into another component that did not end in a result.
enum NoAnswer {
    /// Not made yet, or the method's calls changed between runs.
    Pending,
    /// The target refused the call. The calling component built it, so this is its defect.
    Refused,
    /// The target cannot be reached, or failed.
    Unreachable,
}

/// What a method sees while it runs: the request's staged graph, and the actions it may raise.
pub struct Work<'a> {
    pub graph: &'a mut Graph,
    staged: &'a mut Vec<Event>,
    source: &'a str,
    controller: &'static str,
    routes: &'a Routes,
    calls: &'a mut Calls,
}

impl<'a> Work<'a> {
    /// Raises `action` in this controller. The first action key that fits runs its method: in
    /// a controller of this component, in the same unit of work (1.15), or a public operation of
    /// another component (2.4). A target that cannot be reached fails the request.
    pub fn raise(&mut self, action: &str, input: &Input) -> Result<Output, WorkError> {
        match self.route(action, input)? {
            Route::Local(controller, method) => method(
                &mut Work {
                    graph: &mut *self.graph,
                    staged: &mut *self.staged,
                    source: self.source,
                    controller,
                    routes: self.routes,
                    calls: &mut *self.calls,
                },
                input,
            ),
            Route::Peer(call) => self.answer(call).map_err(|_| StorageFailure::Failed.into()),
        }
    }

    /// Stages an event. It is stored with the request's changes and published to subscribers only
    /// if they commit; otherwise it is discarded with them (2.6, 2.7).
    pub fn publish(&mut self, ty: &str, data: Fields) {
        self.staged.push(Event::new(self.source, ty, data));
    }

    /// Reads the entity `reference` leads to, through the public operation an action key gives
    /// for `action`. It must lead to the reference's owner. When the owner cannot be reached the
    /// request ends as the failure `<role>_unavailable`, never as "not found" (2.14).
    pub fn follow(
        &mut self,
        reference: &Reference,
        action: &str,
        input: &Input,
    ) -> Result<Output, WorkError> {
        let failed = || Err(StorageFailure::Failed.into());
        let Route::Peer(call) = self.route(action, input)? else {
            return failed();
        };
        if call.component != reference.component {
            return failed();
        }
        match self.answer(call) {
            Ok(output) => Ok(output),
            Err(NoAnswer::Unreachable) => {
                self.calls.unavailable = Some(format!("{}_unavailable", reference.role));
                failed()
            }
            Err(NoAnswer::Pending | NoAnswer::Refused) => failed(),
        }
    }

    fn route(&self, action: &str, input: &Input) -> Result<Route<'a>, WorkError> {
        let routes: &'a Routes = self.routes;
        let route = routes
            .keys
            .iter()
            .filter(|k| k.fits(action, self.controller))
            .find_map(|k| {
                if !k.component.is_empty() {
                    return Some(Route::Peer(Call {
                        decorator: k.decorator.to_owned(),
                        component: k.component.to_owned(),
                        operation: k.method(action).to_owned(),
                        input: input.clone(),
                    }));
                }
                let controller = routes.controllers.iter().find(|c| c.name == k.target)?;
                Some(Route::Local(
                    controller.name,
                    controller.methods.get(k.method(action))?,
                ))
            });
        // An action no key leads anywhere is a defect of the application, not of the caller's
        // input, so the request fails and the caller learns nothing more.
        route.ok_or(StorageFailure::Failed.into())
    }

    fn answer(&mut self, call: Call) -> Result<Output, NoAnswer> {
        let asked = self.calls.asked;
        self.calls.asked += 1;
        let Some((made, answer)) = self.calls.answered.get(asked) else {
            self.calls.pending = Some(call);
            return Err(NoAnswer::Pending);
        };
        if *made != call {
            return Err(NoAnswer::Pending);
        }
        match answer {
            Ok(Ending::Result(output)) => Ok(output.clone()),
            Ok(Ending::Refused(_)) => Err(NoAnswer::Refused),
            Ok(Ending::Failure | Ending::Unavailable(_)) | Err(Unreachable) => {
                Err(NoAnswer::Unreachable)
            }
        }
    }
}

/// Runs operations on a [`Store`], one unit of work per request.
pub struct Dispatcher<S> {
    store: S,
    routes: Routes,
    rules: RulesHook,
    network: Option<Weak<dyn Network>>,
    source: String,
    bus: Option<Arc<Bus>>,
    event_types: Option<&'static [EventType]>,
}

impl<S: Outbox> Dispatcher<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            routes: Routes {
                controllers: Vec::new(),
                keys: Vec::new(),
            },
            rules: Box::new(|_, _| Ok(())),
            network: None,
            source: String::new(),
            bus: None,
            event_types: None,
        }
    }

    /// Names this component as the source of its events and publishes them on `bus` after each
    /// commit. Without a bus, committed events wait in the outbox for the relay only.
    pub fn events(mut self, source: impl Into<String>, bus: Arc<Bus>) -> Self {
        self.source = source.into();
        self.bus = Some(bus);
        self
    }

    /// Declares every event this dispatcher can publish. Dispatch rolls back when
    /// an event has no source or differs from its declaration.
    /// Names must be unique and valid AsyncAPI component keys.
    pub fn with_event_types(mut self, types: &'static [EventType]) -> Self {
        for (index, ty) in types.iter().enumerate() {
            assert!(
                !ty.name.is_empty()
                    && ty
                        .name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                    && !types[..index].iter().any(|other| other.name == ty.name),
                "event declarations need unique AsyncAPI component keys"
            );
            for (index, (name, _)) in ty.data.iter().enumerate() {
                assert!(
                    !ty.data[..index].iter().any(|(other, _)| other == name),
                    "event declaration has a duplicate field"
                );
            }
        }
        self.event_types = Some(types);
        self
    }

    pub fn event_types(&self) -> Option<&'static [EventType]> {
        self.event_types
    }

    /// Where action keys into other components lead, usually the [`crate::components::ComponentManager`]
    /// this component is installed in. It is held weakly, so the manager and its components do not
    /// keep each other alive. Without one, every such key fails.
    pub fn network<N: Network + 'static>(mut self, network: &Arc<N>) -> Self {
        let network: Weak<dyn Network> = Arc::downgrade(network) as Weak<dyn Network>;
        self.network = Some(network);
        self
    }

    /// Panics when an operation name is already taken: names are unique in the component (1.12).
    pub fn controller(mut self, controller: Controller) -> Self {
        for op in &controller.operations {
            assert!(
                self.operations().all(|o| o.name != op.name),
                "two operations are named `{}`",
                op.name
            );
        }
        self.routes.controllers.push(controller);
        self
    }

    pub fn action_key(mut self, key: ActionKey) -> Self {
        self.routes.keys.push(key);
        self
    }

    /// Replaces the rules evaluated after the method, before the commit. By default there are none.
    pub fn rules(
        mut self,
        rules: impl Fn(&Graph, &mut Graph) -> Result<(), Refusal> + Send + Sync + 'static,
    ) -> Self {
        self.rules = Box::new(rules);
        self
    }

    pub fn store(&self) -> &S {
        &self.store
    }

    /// Every public operation, for service descriptions.
    pub fn operations(&self) -> impl Iterator<Item = &Operation> {
        self.routes
            .controllers
            .iter()
            .flat_map(|c| c.operations.iter())
    }

    pub async fn dispatch(&self, operation: &str, input: Input) -> Ending {
        let found = self.routes.controllers.iter().find_map(|c| {
            let op = c.operations.iter().find(|o| o.name == operation)?;
            Some((c, op))
        });
        let Some((controller, op)) = found else {
            return Ending::Refused(Refused::UnknownOperation(operation.to_owned()));
        };
        let request = self.run(controller, op, input);
        #[cfg(feature = "telemetry")]
        let request = async {
            let start = std::time::Instant::now();
            let ending = request.await;
            let outcome = match &ending {
                Ending::Result(_) => "result",
                Ending::Refused(_) => "refused",
                Ending::Unavailable(_) => "unavailable",
                Ending::Failure => "failure",
            };
            tracing::Span::current().record("outcome", outcome);
            tracing::event!(target: "digitalrust.metrics", tracing::Level::INFO, {
                monotonic_counter.digitalrust.operations = 1_u64,
                histogram.digitalrust.operation.duration_ms =
                    start.elapsed().as_secs_f64() * 1000.0,
                operation = op.name.as_str(),
                outcome,
            });
            ending
        }
        .instrument(tracing::info_span!(
            target: "digitalrust.telemetry",
            "digitalrust.operation",
            operation = op.name.as_str(),
            outcome = tracing::field::Empty
        ));
        request.await
    }

    async fn run(&self, controller: &Controller, op: &Operation, input: Input) -> Ending {
        if let Err(refused) = op.check(&input) {
            return Ending::Refused(refused);
        }

        let method = &controller.methods[&op.name];
        let (routes, rules, source) = (&self.routes, &self.rules, self.source.as_str());
        let event_types = self.event_types;
        let mut calls = Calls::default();
        let ended = loop {
            (calls.asked, calls.unavailable) = (0, None);
            let transaction = self.store.transaction_with_events(|graph, staged| {
                // shortcut: the rules compare against a full copy of the graph; keep a change log instead when graphs grow.
                let before = graph.clone();
                let output = method(
                    &mut Work {
                        graph: &mut *graph,
                        staged,
                        source,
                        controller: controller.name,
                        routes,
                        calls: &mut calls,
                    },
                    &input,
                );
                // A method that asked a call without an answer keeps nothing, whatever it returned.
                if calls.pending.is_some() {
                    return Err(StorageFailure::Failed.into());
                }
                let output = output?;
                #[cfg(feature = "telemetry")]
                tracing::info_span!(target: "digitalrust.telemetry", "digitalrust.rules")
                    .in_scope(|| rules(&before, graph))?;
                #[cfg(not(feature = "telemetry"))]
                rules(&before, graph)?;
                if event_types.is_some_and(|types| {
                    staged
                        .iter()
                        .any(|event| !types.iter().any(|ty| ty.accepts(event)))
                }) {
                    return Err(StorageFailure::Failed.into());
                }
                Ok(output)
            });
            #[cfg(feature = "telemetry")]
            let transaction = transaction.instrument(tracing::info_span!(
                target: "digitalrust.telemetry", "digitalrust.storage"
            ));
            let ended = transaction.await;
            let Some(call) = calls.pending.take() else {
                break ended;
            };
            if calls.answered.len() == MAX_CALLS {
                return Ending::Failure;
            }
            let answer = match self.network.as_ref().and_then(Weak::upgrade) {
                Some(network) => {
                    let request = network.call(call.clone());
                    #[cfg(feature = "telemetry")]
                    let request = request.instrument(tracing::info_span!(
                        target: "digitalrust.telemetry", "digitalrust.peer"
                    ));
                    request.await
                }
                None => Err(Unreachable),
            };
            calls.answered.push((call, answer));
        };

        match ended {
            Ok((output, events)) => {
                // Only committed events are published; a failing subscriber is isolated by the bus (2.7, 2.8).
                if let Some(bus) = &self.bus {
                    events.iter().for_each(|e| bus.publish(e));
                }
                Ending::Result(output)
            }
            Err(WorkError::Refused(refusal)) => {
                Ending::Refused(Refused::InvalidInput(refusal.into()))
            }
            Err(WorkError::Storage(_)) if calls.unavailable.is_some() => {
                Ending::Unavailable(calls.unavailable.unwrap_or_default())
            }
            Err(WorkError::Storage(StorageFailure::Busy)) => {
                Ending::Unavailable("contention".into())
            }
            Err(WorkError::Storage(StorageFailure::Failed)) => Ending::Failure,
        }
    }
}
