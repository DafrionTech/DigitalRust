//! Logic component: runs every request in the order of spec §2 (Aphrodites 1.12–1.15).
//!
//! Step 1 order: resolve the operation, check its input, permission (everything allowed), open the
//! unit of work, run the method and its action sequence, evaluate the rules, commit, translate the ending.
//! Events (steps 6–7 of §2) and the access filter arrive at Step 2.

use crate::persistence::{StorageFailure, Store, WorkError};
use digitalrust_core::action_key::ActionKey;
use digitalrust_core::entity::{Kind, Model, Side, ValueType};
use digitalrust_core::graph::{Graph, Related};
use digitalrust_core::operation::{
    Ending, Field, FieldType, Input, Operation, Output, OutputType, Refused, View, id,
};
use digitalrust_core::validation::Refusal;
use std::collections::BTreeMap;
use std::sync::Arc;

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

/// What a method sees while it runs: the request's staged graph, and the actions it may raise.
pub struct Work<'a> {
    pub graph: &'a mut Graph,
    controller: &'static str,
    routes: &'a Routes,
}

impl Work<'_> {
    /// Raises `action` in this controller. The first action key that fits runs its method of the
    /// target controller, in the same unit of work (1.15).
    pub fn raise(&mut self, action: &str, input: &Input) -> Result<Output, WorkError> {
        let routes = self.routes;
        let target = routes
            .keys
            .iter()
            .filter(|k| k.fits(action, self.controller))
            .find_map(|k| {
                let controller = routes.controllers.iter().find(|c| c.name == k.target)?;
                Some((controller.name, controller.methods.get(k.method(action))?))
            });
        // An action no key leads anywhere is a defect of the application, not of the caller's
        // input, so the request fails and the caller learns nothing more.
        let Some((controller, method)) = target else {
            return Err(StorageFailure::Failed.into());
        };
        method(
            &mut Work {
                graph: &mut *self.graph,
                controller,
                routes,
            },
            input,
        )
    }
}

/// Runs operations on a [`Store`], one unit of work per request.
pub struct Dispatcher<S> {
    store: S,
    routes: Routes,
    rules: RulesHook,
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
        }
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
        // Permission: at Step 1 every operation is allowed. The access filter (2.13) goes here.
        let method = &controller.methods[&op.name];
        let (routes, rules) = (&self.routes, &self.rules);
        let ended = self
            .store
            .transaction(move |graph| {
                // shortcut: the rules compare against a full copy of the graph; keep a change log instead when graphs grow.
                let before = graph.clone();
                let output = method(
                    &mut Work {
                        graph: &mut *graph,
                        controller: controller.name,
                        routes,
                    },
                    &input,
                )?;
                rules(&before, graph)?;
                Ok(output)
            })
            .await;
        match ended {
            Ok(output) => Ending::Result(output),
            Err(WorkError::Refused(refusal)) => {
                Ending::Refused(Refused::InvalidInput(refusal.to_string()))
            }
            Err(WorkError::Storage(_)) => Ending::Failure,
        }
    }
}
