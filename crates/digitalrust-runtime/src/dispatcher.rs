//! Logic component: runs every request in the order of spec §2 (Aphrodites 1.12–1.15, 2.4, 2.14).
//!
//! Order: resolve the operation, check its input, permission (everything allowed), open the unit of
//! work, run the method and its action sequence, evaluate the rules, commit, translate the ending.
//! Action keys may lead into other components (2.4). The access filter (step 2) and events
//! (steps 4, 6, 7) are marked as hooks in [`Dispatcher::dispatch`] and not wired yet.

use crate::components::Reference;
use crate::network::{Call, Network, Unreachable};
use crate::persistence::{StorageFailure, Store, WorkError};
use digitalrust_core::action_key::ActionKey;
use digitalrust_core::entity::{Kind, Model, Side, ValueType};
use digitalrust_core::graph::{Graph, Related};
use digitalrust_core::operation::{
    Ending, Field, FieldType, Input, Operation, Output, OutputType, Refused, View, id,
};
use digitalrust_core::validation::Refusal;
use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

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

    /// `create_`, `read_`, `update_` and `delete_` for `ty`, typed from the model, so no storage code
    /// is written per type (1.8). Create takes the values, an identifier for each to-one role, and
    /// `role.value` for the values of an owned child; update takes the writable values and to-one roles.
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
            |w, input| Ok(Output::Entity(View::of(w.graph, &the_id(input)))),
        )
        .operation(
            op("update", update_input, OutputType::Nothing),
            move |w, input| {
                let target = the_id(input);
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
                Ok(Output::Nothing)
            },
        )
        .operation(
            op("delete", vec![key()], OutputType::Nothing),
            |w, input| {
                w.graph.delete(&the_id(input))?;
                Ok(Output::Nothing)
            },
        )
    }
}

/// The required `id` of checked input.
fn the_id(input: &Input) -> digitalrust_core::id::Id {
    id(input, "id").expect("checked input has its required `id`")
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
                    controller,
                    routes: self.routes,
                    calls: &mut *self.calls,
                },
                input,
            ),
            Route::Peer(call) => self.answer(call).map_err(|_| StorageFailure::Failed.into()),
        }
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
}

impl<S: Store> Dispatcher<S> {
    pub fn new(store: S) -> Self {
        Self {
            store,
            routes: Routes {
                controllers: Vec::new(),
                keys: Vec::new(),
            },
            rules: Box::new(|_, _| Ok(())),
            network: None,
        }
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
        if let Err(refused) = op.check(&input) {
            return Ending::Refused(refused);
        }

        // ── §2 step 2: ACCESS FILTER HOOK (2.13) ──────────────────────────────────────────────
        // Not wired yet: every operation is allowed. Ask the access filter here, with the caller
        // and `op.name`; a "no" returns `Ending::Refused(Refused::NotAllowed)` before any method runs.
        // ──────────────────────────────────────────────────────────────────────────────────────

        let method = &controller.methods[&op.name];
        let (routes, rules) = (&self.routes, &self.rules);
        let mut calls = Calls::default();
        let ended = loop {
            (calls.asked, calls.unavailable) = (0, None);
            let ended = self
                .store
                .transaction(|graph| {
                    // shortcut: the rules compare against a full copy of the graph; keep a change log instead when graphs grow.
                    let before = graph.clone();
                    // ── §2 step 4: EVENT STAGING HOOK (2.6, 2.7) ──────────────────────────────
                    // Not wired yet. Give `Work` the request's staged events here, so a method can
                    // stage them beside its changes.
                    // ──────────────────────────────────────────────────────────────────────────
                    let output = method(
                        &mut Work {
                            graph: &mut *graph,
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
                    rules(&before, graph)?;
                    // ── §2 step 6: OUTBOX HOOK (1.9) ──────────────────────────────────────────
                    // Not wired yet. Write an outbox row for each staged event into this same
                    // transaction; a failure from here on discards the events with the changes.
                    // ──────────────────────────────────────────────────────────────────────────
                    Ok(output)
                })
                .await;
            let Some(call) = calls.pending.take() else {
                break ended;
            };
            if calls.answered.len() == MAX_CALLS {
                return Ending::Failure;
            }
            let answer = match self.network.as_ref().and_then(Weak::upgrade) {
                Some(network) => network.call(call.clone()).await,
                None => Err(Unreachable),
            };
            calls.answered.push((call, answer));
        };

        // ── §2 step 7: EVENT PUBLICATION HOOK (2.7, 2.8) ──────────────────────────────────────
        // Not wired yet. When `ended` is `Ok`, the commit succeeded: publish the staged events to
        // subscribers by type here, isolating a failing subscriber. On `Err` they are discarded.
        // ──────────────────────────────────────────────────────────────────────────────────────

        match ended {
            Ok(output) => Ending::Result(output),
            Err(WorkError::Refused(refusal)) => {
                Ending::Refused(Refused::InvalidInput(refusal.to_string()))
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
