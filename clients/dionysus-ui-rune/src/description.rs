//! The application description (ADR-019): everything the client needs to know about one
//! application that its model alone does not say. Generated code, or a hand-written module such
//! as [`crate::filmology`], builds one; the client runs from it. Plain data: no renderer, no
//! transport, no business rule.

use crate::app::DIAGRAM;
use digitalrust_client_core::transport::{OperationRef, Record};
use digitalrust_client_core::view::ViewKind;
use digitalrust_client_runtime::{ClientTarget, Keys, Target};
use digitalrust_core::concept::Fields;
use digitalrust_core::entity::{Kind as RelKind, Model};
use digitalrust_core::operation::Operation;
use digitalrust_runtime::dispatcher::{Controller, Dispatcher};
use digitalrust_runtime::persistence::MemoryStore;

/// One entity type with views: its client controller, its server controller and operations, and
/// the actions that open one of its entities, list its entities for a picker, and open its
/// create form, from any view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kind {
    pub ty: &'static str,
    pub client: &'static str,
    pub server: &'static str,
    pub read: &'static str,
    pub list: &'static str,
    pub create: &'static str,
    pub update: &'static str,
    pub delete: &'static str,
    pub open: &'static str,
    pub pick: &'static str,
    /// Opens this type's create form from any view, to create one for a relationship widget.
    pub new: &'static str,
    pub plural: &'static str,
}

impl Kind {
    /// The CRUD naming convention, the one `Controller::crud` of `digitalrust-runtime` serves:
    /// for type `MovieStar` (snake `movie_star`) the client controller is `MovieStarClient`, the
    /// operations `read_movie_star`, `list_movie_star`, `create_movie_star`, `update_movie_star`
    /// and `delete_movie_star` on the server controller `server`, the client actions
    /// `open_movie_star`, `pick_movie_star` and `new_movie_star`, and the plural `MovieStars`.
    pub fn crud(ty: &'static str, server: &'static str) -> Kind {
        let s = snake(ty);
        let n = |verb: &str| leak(format!("{verb}_{s}"));
        Kind {
            ty,
            client: leak(format!("{ty}Client")),
            server,
            read: n("read"),
            list: n("list"),
            create: n("create"),
            update: n("update"),
            delete: n("delete"),
            open: n("open"),
            pick: n("pick"),
            new: n("new"),
            plural: leak(format!("{ty}s")),
        }
    }
}

/// `MovieStar` → `movie_star`, as `digitalrust-runtime` names a type's CRUD operations.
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

/// Controllers, actions and operations are named by `&'static str` throughout the client runtime.
// shortcut: derived names are leaked, once per description (one per process in an application);
// switch the runtime's names to `Cow` if descriptions are ever built per request.
fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Select,
    Clear,
    Attach,
    Detach,
}

/// A relationship widget's offer and the one public operation that performs it (Dionysus 2.6).
/// The call's entity is the near one; `far` names the input the chosen far entity goes in. With
/// `near`, from the parent's end, the call is on the chosen far entity and this one goes in `near`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleAction {
    pub client: &'static str,
    pub role: &'static str,
    pub offer: Offer,
    pub action: &'static str,
    pub operation: OperationRef,
    pub far: Option<&'static str>,
    pub near: Option<&'static str>,
}

/// An action an object page offers beyond opening related entities: one server operation, then
/// the Object Page of `then`'s client controller on its answer, when given.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageAction {
    pub client: &'static str,
    pub action: &'static str,
    pub label: &'static str,
    pub operation: OperationRef,
    pub then: Option<&'static str>,
}

/// How an attribute is edited. Without a hint the widget follows the model type, as before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Editor {
    Text,
    /// A multi-line text field.
    Multiline,
    /// Edited and shown as plain multi-line text for now (ADR-019): no formatting is kept.
    RichText,
    /// An ISO date, `YYYY-MM-DD`, checked before sending.
    Date,
    File,
    Link,
    Secret,
    /// One of these values.
    Choice(Vec<&'static str>),
    /// A relationship end's entity picker (the default for an identifier).
    Reference,
}

/// When a relationship end's picker lists its candidates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picker {
    /// When the person opens it (what the client does today).
    Lazy,
    /// With the view.
    Eager,
}

/// How a read-only value is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    #[default]
    Text,
    Link,
}

/// A presentation hint for one attribute or relationship end: neutral data, client side only. It
/// changes no value type, restriction or wire contract.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hint {
    pub editor: Option<Editor>,
    pub picker: Option<Picker>,
    pub display: Display,
    pub hidden: bool,
}

impl Hint {
    pub fn editor(editor: Editor) -> Hint {
        Hint { editor: Some(editor), ..Hint::default() }
    }

    pub fn hidden() -> Hint {
        Hint { hidden: true, ..Hint::default() }
    }

    pub fn display(self, display: Display) -> Hint {
        Hint { display, ..self }
    }
}

/// Everything the client shows of one application beyond its model.
#[derive(Debug)]
pub struct AppDescription {
    /// Shown in the shell and the window title.
    pub title: &'static str,
    /// The component the server installs the application as (`/components/{component}`).
    pub component: &'static str,
    pub model: &'static Model,
    /// The server's public operations, as their descriptors give them: the forms' inputs.
    pub operations: Vec<Operation>,
    /// The entity types with views; the first one's List Report is where the client starts.
    pub kinds: Vec<Kind>,
    pub page_actions: Vec<PageAction>,
    pub role_actions: Vec<RoleAction>,
    /// The attribute an entity of each type is known by (Dionysus 1.7): (type, attribute).
    pub labels: Vec<(&'static str, &'static str)>,
    /// Presentation hints: (type, attribute or role, hint).
    pub hints: Vec<(&'static str, &'static str, Hint)>,
}

impl AppDescription {
    /// A CRUD-only application: each of `types` gets views and the operations of [`Kind::crud`],
    /// all on the one server controller `server`, whose descriptors are those
    /// `Controller::crud` publishes. Each to-one aggregation is selected by the far type's or this
    /// type's `update_*` (from the child's end `select_<role>`, from the parent's end too). An
    /// entity is known by its `name`, else by its type's first value.
    pub fn crud(title: &'static str, component: &'static str, model: &'static Model, server: &'static str, types: &[&'static str]) -> AppDescription {
        let controller = types.iter().fold(Controller::new(server), |c, ty| c.crud(model, ty));
        let operations = Dispatcher::new(MemoryStore::new(model)).controller(controller).operations().cloned().collect();
        let kinds: Vec<Kind> = types.iter().map(|ty| Kind::crud(ty, server)).collect();
        let mut role_actions = Vec::new();
        for k in &kinds {
            for side in model.sides(k.ty).filter(|s| s.far.navigable && s.relationship.kind == RelKind::Aggregation) {
                let role = side.far.role;
                let select = |update, far, near| RoleAction { client: k.client, role, offer: Offer::Select, action: leak(format!("select_{role}")), operation: OperationRef { controller: server, method: update }, far, near };
                if side.far.max == Some(1) {
                    role_actions.push(select(k.update, Some(role), None));
                } else if let (Some(1), Some(far)) = (side.near.max, kinds.iter().find(|f| f.ty == side.far.entity_type)) {
                    role_actions.push(select(far.update, None, Some(side.near.role)));
                }
            }
        }
        let labels = types
            .iter()
            .filter_map(|&ty| {
                let named = model.values(ty).any(|d| d.name == "name");
                Some((ty, if named { "name" } else { model.values(ty).next()?.name }))
            })
            .collect();
        AppDescription { title, component, model, operations, kinds, page_actions: Vec::new(), role_actions, labels, hints: Vec::new() }
    }

    /// This description with `hint` on `ty`'s attribute or role `name`.
    pub fn hint(mut self, ty: &'static str, name: &'static str, hint: Hint) -> AppDescription {
        self.hints.push((ty, name, hint));
        self
    }

    pub fn kind_of_type(&self, ty: &str) -> Option<&Kind> {
        self.kinds.iter().find(|k| k.ty == ty)
    }

    pub fn kind_of_client(&self, client: &str) -> &Kind {
        self.kinds.iter().find(|k| k.client == client).expect("every location belongs to a known client controller")
    }

    pub fn role_action(&self, client: &str, role: &str, offer: Offer) -> Option<&RoleAction> {
        self.role_actions.iter().find(|a| a.client == client && a.role == role && a.offer == offer)
    }

    pub fn hint_of(&self, ty: &str, name: &str) -> Option<&Hint> {
        self.hints.iter().find(|(t, n, _)| *t == ty && *n == name).map(|(_, _, h)| h)
    }

    pub fn hidden(&self, ty: &str, name: &str) -> bool {
        self.hint_of(ty, name).is_some_and(|h| h.hidden)
    }

    /// The attribute `ty`'s entities are known by.
    pub fn label_attribute(&self, ty: &str) -> Option<&'static str> {
        self.labels.iter().find(|(t, _)| *t == ty).map(|(_, a)| *a)
    }

    /// The value an entity of type `ty` is known by.
    pub fn label_of(&self, ty: &str, values: &Fields) -> Option<String> {
        values.get(self.label_attribute(ty)?).map(crate::transport::show)
    }

    pub fn label(&self, record: &Record) -> Option<String> {
        self.label_of(&record.entity_type, &record.values)
    }

    /// The action keys: each kind's views and operations, the model diagram, the relationship
    /// offers and the page actions (Dionysus 3.3).
    pub fn keys(&self) -> Keys {
        let mut keys = Keys::new();
        let client = |controller, view| Target::Client(ClientTarget { controller, view });
        for k in &self.kinds {
            let server = |method, then| Target::Server { operation: OperationRef { controller: k.server, method }, then };
            let detail = Some(ClientTarget { controller: k.client, view: ViewKind::Detail });
            keys.insert((k.client, "load"), server(k.list, None));
            keys.insert((k.client, "read"), server(k.read, None));
            keys.insert((k.client, "list"), client(k.client, ViewKind::List));
            // Method `edit` names the form (reference section 3); with no entity it creates one.
            keys.insert((k.client, "edit"), client(k.client, ViewKind::Edit));
            keys.insert((k.client, "add"), client(k.client, ViewKind::Edit));
            keys.insert((k.client, "save"), server(k.update, detail));
            keys.insert((k.client, "create"), server(k.create, detail));
            keys.insert((k.client, "delete"), server(k.delete, Some(ClientTarget { controller: k.client, view: ViewKind::List })));
            // Any view may open an entity of this type, or list them to pick one.
            for from in &self.kinds {
                keys.insert((from.client, k.open), client(k.client, ViewKind::Detail));
                keys.insert((from.client, k.pick), server(k.list, None));
                keys.insert((from.client, k.new), client(k.client, ViewKind::Edit));
            }
        }
        // The diagram, from any view's shell; from it, each entity type's List Report by the type's
        // `list_*` name (model-driven: one per entity type with views).
        keys.insert((DIAGRAM, "show"), client(DIAGRAM, ViewKind::Diagram));
        for k in &self.kinds {
            keys.insert((DIAGRAM, k.list), client(k.client, ViewKind::List));
        }
        for a in &self.role_actions {
            keys.insert((a.client, a.action), Target::Server { operation: a.operation, then: None });
        }
        for a in &self.page_actions {
            keys.insert((a.client, a.action), Target::Server { operation: a.operation, then: a.then.map(|controller| ClientTarget { controller, view: ViewKind::Detail }) });
        }
        keys
    }
}

/// Whether `text` is an ISO calendar date, `YYYY-MM-DD`.
pub fn iso_date(text: &str) -> bool {
    let b = text.as_bytes();
    let digits = |r: std::ops::Range<usize>| b[r.clone()].iter().all(u8::is_ascii_digit).then(|| text[r].parse::<u32>().ok()).flatten();
    if b.len() != 10 || b[4] != b'-' || b[7] != b'-' {
        return false;
    }
    let (Some(y), Some(m), Some(d)) = (digits(0..4), digits(5..7), digits(8..10)) else { return false };
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return false,
    };
    (1..=days).contains(&d)
}
