//! The application description (ADR-019): everything the client needs to know about one
//! application that its model alone does not say. Generated code, or a hand-written module such
//! as [`crate::filmology`], builds one; the client runs from it. Plain data: no renderer, no
//! transport, no business rule.

use crate::app::DIAGRAM;
use crate::components::DateTime;
use digitalrust_client_core::transport::{OperationRef, Record};
use digitalrust_client_core::view::ViewKind;
use digitalrust_client_runtime::{ClientTarget, Keys, Target};
use digitalrust_core::concept::Fields;
use digitalrust_core::entity::{End, Kind as RelKind, Model, Relationship, ValueType};
use digitalrust_core::operation::{Field, FieldType, Operation, OutputType};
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

/// What the name of the operation that undoes a delete puts before the delete's own (ADR-035).
pub(crate) const UNDO: &str = "un";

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

/// The relationships that are to-many at both ends and not compositions, with a navigable end:
/// no CRUD field sets them, so the server has `link_<near>_<role>` and `unlink_<near>_<role>`
/// for each (the convention of Dafrion's DigitalRust cartridge), named in snake case.
fn many_to_many(model: &'static Model) -> Vec<(&'static Relationship, &'static str, &'static str)> {
    model
        .relationships
        .iter()
        .filter(|r| r.kind != RelKind::Composition && r.parent.max != Some(1) && r.child.max != Some(1))
        .filter_map(|r| {
            let (near, far) = link_ends(r)?;
            let name = format!("{}_{}", snake(near.entity_type), snake(far.role));
            Some((r, leak(format!("link_{name}")), leak(format!("unlink_{name}"))))
        })
        .collect()
}

/// The near end of a link operation, whose entity is its input `id`, and the far end, whose
/// role names its other input: the parent's end, unless only the parent's end is navigable.
fn link_ends(r: &'static Relationship) -> Option<(&'static End, &'static End)> {
    match (r.parent.navigable, r.child.navigable) {
        (_, true) => Some((&r.parent, &r.child)),
        (true, false) => Some((&r.child, &r.parent)),
        (false, false) => None,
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
    /// Deletes a child its parent owns by composition: from the parent's end, the far type's
    /// `delete_*` on the chosen child (a composed child does not outlive its parent link).
    Remove,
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
    /// Text with formatting, stored in the text value as simple HTML (`components::rich_text`, ADR-038).
    RichText,
    /// An ISO date, `YYYY-MM-DD`, checked before sending.
    Date,
    File,
    Link,
    Secret,
    /// One of these values.
    Choice(Vec<&'static str>),
    /// Yes or no, as a switch. Stored as `true` or `false` in a text value, as 1 or 0 in a whole number.
    /// A new entity's switch shows the model's default, or no, and is sent so when nobody turns it.
    Switch,
    /// A number with up to this many decimals, stored in a text value as `12.5`. The field works with about
    /// 15 significant digits; a stored value with more keeps them until it is edited.
    Decimal(u8),
    /// A day and a time, stored in a text value as `2027-01-14T09:30`, without a time zone.
    DateTime,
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

/// How a value is shown wherever it is shown (Object Page, List Report cell, relationship rows,
/// the preview under its field).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    #[default]
    Text,
    /// A link the system browser opens.
    Link,
    /// The value is the location of an image (a path or a `file://` URL), shown as the image.
    Image,
}

/// A presentation hint for one attribute or relationship end: neutral data, client side only. It
/// changes no value type, restriction or wire contract.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hint {
    pub editor: Option<Editor>,
    pub picker: Option<Picker>,
    pub display: Display,
    pub hidden: bool,
    /// The name people read for it: captions, column headings, panel titles. Without one, the
    /// attribute's or role's own name in words (`directorName` → "Director name"). Assistive
    /// technology is given the attribute's own name either way.
    pub label: Option<&'static str>,
    /// A rule the whole value has to match, checked by the client before sending.
    pub pattern: Option<Pattern>,
}

/// A regular expression the whole value has to match (it is anchored at both ends), and the
/// message the field shows when it does not. An empty value is not checked against it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub regex: &'static str,
    pub message: &'static str,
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

    pub fn labelled(self, label: &'static str) -> Hint {
        Hint { label: Some(label), ..self }
    }

    /// This hint with the rule that the whole value matches `regex`, else the field shows
    /// `message`. An invalid `regex` is a description error at start-up ([`AppDescription::check`]).
    pub fn matching(self, regex: &'static str, message: &'static str) -> Hint {
        Hint { pattern: Some(Pattern { regex, message }), ..self }
    }
}

/// The standard functions (the client's frozen spots): what every application's client has,
/// whatever its model, one switch each. All are on unless hand-written code turns one off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standard {
    /// The Settings page: theme, appearance and density, saved per application.
    pub settings: bool,
}

impl Standard {
    /// Every standard function.
    pub const ALL: Standard = Standard { settings: true };
}

impl Default for Standard {
    fn default() -> Standard {
        Standard::ALL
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
    /// The List Report's columns of a type, in order: (type, attributes or to-one roles). A type
    /// without an entry shows its label, its value references and its to-one aggregations.
    pub columns: Vec<(&'static str, Vec<&'static str>)>,
    /// The standard functions the client carries ([`Standard::ALL`] from [`AppDescription::crud`]).
    pub standard: Standard,
    /// Whether a form's required to-one end (minimum 1) left empty is the client's problem on
    /// Save ("Choose a …"), so the server never creates a default entity for it (true from
    /// [`AppDescription::crud`]); false leaves it to the server's defaults (Aphrodites 1.7).
    pub choose_required: bool,
}

impl AppDescription {
    /// A CRUD-only application: each of `types` gets views and the operations of [`Kind::crud`],
    /// all on the one server controller `server`, whose descriptors are those
    /// `Controller::crud` publishes. Each to-one aggregation is selected by the far type's or this
    /// type's `update_*` (from the child's end `select_<role>`, from the parent's end too). A
    /// relationship that is to-many at both ends, not a composition, is attached and detached
    /// (`attach_<role>`, `detach_<role>`, from either end that reaches the other) through the
    /// server's `link_<near>_<role>` and `unlink_<near>_<role>`, whose descriptors are added: the
    /// near end is the parent's unless only the parent's end is navigable, input `id` is the near
    /// entity and input `<role>`, the far end's role, the far one. A composition's children, from
    /// the parent's end, are removed (`remove_<role>`) by the far type's `delete_*`, and created
    /// through its `create_*`, which takes the parent's role. A to-one end of any kind that the
    /// type's `update_*` takes is selected in its Edit Form. An entity is known by its `name`,
    /// else by its type's first value.
    pub fn crud(title: &'static str, component: &'static str, model: &'static Model, server: &'static str, types: &[&'static str]) -> AppDescription {
        let controller = types.iter().fold(Controller::new(server), |c, ty| c.crud(model, ty));
        let operations: Vec<Operation> = Dispatcher::new(MemoryStore::new(model)).controller(controller).operations().cloned().collect();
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
        let (mut operations, links) = (operations, many_to_many(model));
        for (r, link, unlink) in &links {
            let Some((_, far)) = link_ends(r) else { continue };
            for method in [*link, *unlink] {
                let input = vec![Field::required("id", FieldType::Id), Field::required(far.role, FieldType::Id)];
                operations.push(Operation { name: method.to_owned(), input, output: OutputType::Nothing });
            }
        }
        // From the near end the far entity goes in `<role>`; from the far end the call is on the
        // chosen near entity and this one goes in `<role>`.
        for k in &kinds {
            for side in model.sides(k.ty).filter(|s| s.far.navigable) {
                let Some((r, link, unlink)) = links.iter().find(|(r, ..)| std::ptr::eq(*r, side.relationship)) else { continue };
                let Some((near, far)) = link_ends(r) else { continue };
                let role = side.far.role;
                let (far_input, near_input) = if std::ptr::eq(side.near, near) { (Some(far.role), None) } else { (None, Some(far.role)) };
                for (offer, verb, method) in [(Offer::Attach, "attach", *link), (Offer::Detach, "detach", *unlink)] {
                    role_actions.push(RoleAction { client: k.client, role, offer, action: leak(format!("{verb}_{role}")), operation: OperationRef { controller: server, method }, far: far_input, near: near_input });
                }
            }
        }
        // A composition, from the parent's end: its children are created with the parent set
        // (the far type's `create_*` takes the parent's role) and removed by deleting them.
        for k in &kinds {
            for side in model.sides(k.ty).filter(|s| s.far.navigable && s.near_is_parent && s.relationship.kind == RelKind::Composition) {
                let Some(far) = kinds.iter().find(|f| f.ty == side.far.entity_type) else { continue };
                let role = side.far.role;
                role_actions.push(RoleAction { client: k.client, role, offer: Offer::Remove, action: leak(format!("remove_{role}")), operation: OperationRef { controller: server, method: far.delete }, far: None, near: None });
            }
        }
        let labels = types
            .iter()
            .filter_map(|&ty| {
                let named = model.values(ty).any(|d| d.name == "name");
                Some((ty, if named { "name" } else { model.values(ty).next()?.name }))
            })
            .collect();
        AppDescription { title, component, model, operations, kinds, page_actions: Vec::new(), role_actions, labels, hints: Vec::new(), columns: Vec::new(), standard: Standard::ALL, choose_required: true }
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

    /// A value as people read it: rich text without its formatting, a switch as Yes or No, a date and time
    /// with a space between them. Any other value, and one its hint does not fit, as it is stored.
    pub fn shown(&self, ty: &str, name: &str, value: &str) -> String {
        match self.hint_of(ty, name).and_then(|h| h.editor.as_ref()) {
            Some(Editor::RichText) => crate::components::rich_text::plain(value),
            Some(Editor::Switch) => crate::validation::yes(value).map_or_else(|| value.to_owned(), |on| if on { "Yes" } else { "No" }.to_owned()),
            Some(Editor::DateTime) => DateTime::parse(value).map_or_else(|| value.to_owned(), |t| t.to_string().replace('T', " ")),
            _ => value.to_owned(),
        }
    }

    pub fn hint_of(&self, ty: &str, name: &str) -> Option<&Hint> {
        self.hints.iter().find(|(t, n, _)| *t == ty && *n == name).map(|(_, _, h)| h)
    }

    /// How `ty`'s attribute `name` is shown: its hint's display, else text.
    pub fn display_of(&self, ty: &str, name: &str) -> Display {
        self.hint_of(ty, name).map_or(Display::Text, |h| h.display)
    }

    pub fn hidden(&self, ty: &str, name: &str) -> bool {
        self.hint_of(ty, name).is_some_and(|h| h.hidden)
    }

    /// The name people read for `ty`'s attribute or role `name` (see [`Hint::label`]).
    pub fn caption(&self, ty: &str, name: &str) -> String {
        self.hint_of(ty, name).and_then(|h| h.label).map_or_else(|| words(name), str::to_owned)
    }

    /// What would make the client misbehave rather than refuse to start: today an invalid pattern.
    /// Each error names the type, the attribute and the regex.
    pub fn check(&self) -> Result<(), String> {
        let errors: Vec<String> = self
            .hints
            .iter()
            .filter_map(|(ty, name, h)| Some((ty, name, h.pattern?)))
            .filter_map(|(ty, name, p)| crate::validation::compile(&p).err().map(|e| format!("{ty}.{name}: pattern {:?} is not a regular expression: {e}", p.regex)))
            .collect();
        // A whole number holds neither decimals nor a moment.
        let misplaced = self.hints.iter().filter(|(ty, name, h)| matches!(h.editor, Some(Editor::Decimal(_) | Editor::DateTime)) && self.model.values(ty).any(|v| v.name == *name && v.ty == ValueType::Integer));
        let errors: Vec<String> = errors.into_iter().chain(misplaced.map(|(ty, name, _)| format!("{ty}.{name}: a decimal or a date and time needs a text value, and this is a whole number"))).collect();
        if errors.is_empty() { Ok(()) } else { Err(errors.join("\n")) }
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

    /// How an entity of `ty` known by `label` is named in a sentence or a narrow row: the file's
    /// name when the type is known by an image's location, else the label.
    pub(crate) fn short_label(&self, ty: &str, label: &str) -> String {
        let by_image = self.label_attribute(ty).is_some_and(|a| self.display_of(ty, a) == Display::Image);
        if by_image { label.rsplit('/').next().unwrap_or(label).to_owned() } else { label.to_owned() }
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
            // A server that can undo this type's deletes has this operation (ADR-035); the client
            // offers it only where the server's permission answer names it.
            keys.insert((k.client, "undelete"), server(leak(format!("{UNDO}{}", k.delete)), None));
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

/// An identifier in words, first letter capital: `directorName` → "Director name",
/// `last_editor` → "Last editor", `URL` → "URL".
pub fn words(name: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = name.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        // A capital starts a word unless it continues an acronym (`URL`, `NMActor` → "NM actor").
        let next_lower = chars.get(i + 1).is_some_and(|n| n.is_lowercase());
        let prev_lower = i > 0 && chars[i - 1].is_lowercase();
        if c == '_' || c == '-' {
            out.push(' ');
        } else if c.is_uppercase() && i > 0 && (prev_lower || next_lower) {
            out.push(' ');
            out.extend(if next_lower { c.to_lowercase().collect::<Vec<_>>() } else { vec![c] });
        } else if i == 0 {
            out.extend(c.to_uppercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A type's name as a noun inside a sentence: `PosterPrimary` → "poster primary", while an
/// acronym keeps its capitals (`NMActor` → "NM actor").
pub fn noun(ty: &str) -> String {
    let w = words(ty);
    // `words` capitalised only the first letter, unless it starts an acronym.
    let mut chars = w.chars();
    match (chars.next(), w.chars().nth(1).is_some_and(char::is_uppercase)) {
        (Some(first), false) => first.to_lowercase().chain(chars).collect(),
        _ => w,
    }
}
