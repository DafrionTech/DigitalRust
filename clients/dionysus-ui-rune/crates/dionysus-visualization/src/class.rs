//! UML class models: compartments, typed edits, undo, text form and SVG export (#59).
//!
//! DigitalRust #59, the class diagram editor's contracts, renderer-independent. A [`ClassModel`]
//! (classes with attributes and operations; inheritance, association, aggregation and
//! composition with roles, multiplicities, navigability and constraints) becomes a [`Graph`] of
//! UML class boxes. Members are written and read in UML notation ([`parse_member`]). Every
//! semantic change is a typed [`ClassEdit`] the host answers; the editor never owns the model.
//! [`ClassModel::inverse`] gives undo as another proposal ([`History`]). [`ClassModel::to_text`]
//! is the canonical form that survives a reopen, and [`svg`] exports a drawing.
//! [`MemoryHost`] is a reference host for the gallery and tests, not part of the widget.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use digitalrust_core::entity::{Kind, Model, ValueType};
use digitalrust_core::operation::{FieldType, Operation as ServerOperation, OutputType};

use crate::edit::{HostAnswer, ItemId, Proposal, ProposalId, Proposals, Revision, Snapshot, refresh};
use crate::fixtures::esc;
use crate::{ClassBox, Edge, EdgeKind, EdgeLabel, Graph, Layout, Node, Part, Point, Property, Rect, class_rows, heads, pt};

/// A member's UML visibility.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Visibility {
    /// `+`
    #[default]
    Public,
    /// `#`
    Protected,
    /// `~`
    Package,
    /// `-`
    Private,
}

impl Visibility {
    /// The UML sign written before a member.
    pub fn symbol(self) -> char {
        match self {
            Visibility::Public => '+',
            Visibility::Protected => '#',
            Visibility::Package => '~',
            Visibility::Private => '-',
        }
    }

    /// The visibility a UML sign stands for; `None` for any other character.
    pub fn from_symbol(c: char) -> Option<Visibility> {
        [Visibility::Public, Visibility::Protected, Visibility::Package, Visibility::Private].into_iter().find(|v| v.symbol() == c)
    }
}

/// An attribute of a class: an entity's field, a table's column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Attribute {
    /// Stable within the model; never shown.
    pub id: String,
    /// Written as its sign before the name.
    pub visibility: Visibility,
    /// A UML name ([`is_name`]), unique among the class's attributes.
    pub name: String,
    /// Empty: untyped.
    pub ty: String,
    /// Empty or "1": exactly one, and not written.
    pub multiplicity: String,
    /// UML `{readOnly}`.
    pub read_only: bool,
    /// UML `{id}`: part of what identifies an instance; an ER primary key, a table's `PK`.
    pub is_id: bool,
    /// UML `{unique}`: no two instances share the value; a table's `UQ`.
    pub unique: bool,
}

/// One parameter of an [`Operation`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parameter {
    /// A UML name ([`is_name`]), unique in its operation, or [`ELIDED`].
    pub name: String,
    /// Empty: untyped.
    pub ty: String,
}

/// An operation of a class. Two may share a name; the id tells them apart.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Operation {
    /// Stable within the model; never shown.
    pub id: String,
    /// Written as its sign before the name.
    pub visibility: Visibility,
    /// A UML name ([`is_name`]).
    pub name: String,
    /// In signature order.
    pub params: Vec<Parameter>,
    /// Empty: returns nothing.
    pub returns: String,
}

/// An attribute or an operation: one row of a class box.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Member {
    /// A row of the first compartment.
    Attribute(Attribute),
    /// A row of the second compartment.
    Operation(Operation),
}

impl Member {
    /// Its stable id.
    pub fn id(&self) -> &str {
        match self {
            Member::Attribute(a) => &a.id,
            Member::Operation(o) => &o.id,
        }
    }

    /// Its name alone, without type or parameters.
    pub fn name(&self) -> &str {
        match self {
            Member::Attribute(a) => &a.name,
            Member::Operation(o) => &o.name,
        }
    }

    fn word(&self) -> &'static str {
        match self {
            Member::Attribute(_) => "attribute",
            Member::Operation(_) => "operation",
        }
    }

    /// "+ total: Money [0..1] {id, unique, readOnly}" or "+ cancel(reason: String): Boolean".
    pub fn uml(&self) -> String {
        match self {
            Member::Attribute(a) => {
                let mut s = format!("{} {}", a.visibility.symbol(), a.name);
                if !a.ty.is_empty() {
                    let _ = write!(s, ": {}", a.ty);
                }
                if !a.multiplicity.is_empty() && a.multiplicity != "1" {
                    let _ = write!(s, " [{}]", a.multiplicity);
                }
                let modifiers: Vec<&str> = [(a.is_id, "id"), (a.unique, "unique"), (a.read_only, "readOnly")].into_iter().filter_map(|(on, w)| on.then_some(w)).collect();
                if !modifiers.is_empty() {
                    let _ = write!(s, " {{{}}}", modifiers.join(", "));
                }
                s
            }
            Member::Operation(o) => {
                let params: Vec<String> = o.params.iter().map(|p| if p.ty.is_empty() { p.name.clone() } else { format!("{}: {}", p.name, p.ty) }).collect();
                let returns = if o.returns.is_empty() { String::new() } else { format!(": {}", o.returns) };
                format!("{} {}({}){returns}", o.visibility.symbol(), o.name, params.join(", "))
            }
        }
    }
}

/// A class of a [`ClassModel`]: an interface, an entity or a table too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Class {
    /// Stable; unique among every class, member and relation of the model.
    pub id: String,
    /// A UML name ([`is_name`]), unique among the model's classes.
    pub name: String,
    /// Its name is drawn in italics.
    pub is_abstract: bool,
    /// A UML interface: «interface» above its name; only classes realize it.
    pub is_interface: bool,
    /// The UML package (a table's SQL schema) it belongs to; empty for none.
    pub package: String,
    /// In drawing order.
    pub attributes: Vec<Attribute>,
    /// In drawing order.
    pub operations: Vec<Operation>,
}

impl Class {
    /// Copies of its attributes, then of its operations.
    pub fn members(&self) -> impl Iterator<Item = Member> + '_ {
        self.attributes.iter().cloned().map(Member::Attribute).chain(self.operations.iter().cloned().map(Member::Operation))
    }

    /// A copy of the member with this id.
    pub fn member(&self, id: &str) -> Option<Member> {
        self.members().find(|m| m.id() == id)
    }
}

/// One end of a relation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelEnd {
    /// The role's name; empty for none.
    pub role: String,
    /// Empty: not stated.
    pub multiplicity: String,
    /// Whether the relation can be followed to this end; `true` by default.
    pub navigable: bool,
}

impl Default for RelEnd {
    fn default() -> Self {
        RelEnd { role: String::new(), multiplicity: String::new(), navigable: true }
    }
}

/// A relation between two classes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relation {
    /// Stable; unique among every class, member and relation of the model.
    pub id: String,
    /// Inheritance, realization, association, aggregation, composition or dependency; never a
    /// link.
    pub kind: EdgeKind,
    /// Class id: the supertype, the interface, the whole (aggregation, composition), the user
    /// (dependency) or the first end.
    pub from: String,
    /// Class id: the subtype, the implementer, the part, the used class or the second end.
    pub to: String,
    /// Empty for inheritance and realization.
    pub name: String,
    /// The ends at `from` and at `to`; unused for inheritance, realization and dependency.
    pub ends: (RelEnd, RelEnd),
    /// A UML constraint without braces, such as "ordered"; empty for none. A foreign key's
    /// referential action, such as "ON DELETE CASCADE", is its constraint.
    pub constraint: String,
    /// A foreign key, as attribute ids: the referenced attribute of `from`, then the referencing
    /// attribute of `to`; both empty when the relation is not a key. Only associations,
    /// aggregations and compositions carry one.
    pub keys: (String, String),
}

/// What the host offers the editor: attribute, parameter and return types (class names are
/// always offered too), and the relation kinds it allows. The host still decides every edit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Palette {
    /// Type names, in the order offered.
    pub types: Vec<String>,
    /// Relation kinds, in the order offered.
    pub kinds: Vec<EdgeKind>,
}

/// The host's class model. [`ClassModel::apply`] and [`ClassModel::from_text`] keep it well
/// formed; one built by hand is not checked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassModel {
    /// In declared order: a [`Graph`] of the model has its nodes in this order.
    pub classes: Vec<Class>,
    /// In declared order. One whose class is missing is left out of the [`Graph`].
    pub relations: Vec<Relation>,
}

/// A semantic change to a [`ClassModel`], by id. New things carry the ids the editor chose
/// ([`ClassModel::fresh`]), so an edit's inverse is known before the host answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClassEdit {
    /// Adds a class, with its members, at the end.
    AddClass {
        /// The new class; its id and name must not be in use.
        class: Class,
    },
    /// Gives a class another name; its id stays.
    RenameClass {
        /// The class, by id.
        class: String,
        /// Its new name.
        to: String,
    },
    /// Makes a class abstract or concrete.
    SetAbstract {
        /// The class, by id.
        class: String,
        /// `false` makes it concrete.
        is_abstract: bool,
    },
    /// Replaces the member with the same id, or inserts it at `at` (the end when `None` or past
    /// it) among the members of its kind.
    SetMember {
        /// The class, by id.
        class: String,
        /// The member as it should be.
        member: Member,
        /// Where a new member goes; a replaced one keeps its place.
        at: Option<usize>,
    },
    /// Removes a member; refused while a relation's key uses it.
    RemoveMember {
        /// The class, by id.
        class: String,
        /// The member, by id.
        member: String,
    },
    /// Adds a relation between two classes.
    Relate {
        /// The new relation; its id must not be in use.
        relation: Relation,
    },
    /// Changes a relation's name, ends, constraint or kind (among association, aggregation and
    /// composition); its endpoints stay.
    SetRelation {
        /// The relation as it should be; its id says which one.
        relation: Relation,
    },
    /// A class with every relation touching it, or one relation.
    Delete {
        /// A node is a class, an edge a relation.
        item: ItemId,
    },
    /// Puts back what a delete removed, at the indices it had: the undo of [`ClassEdit::Delete`].
    Restore {
        /// (index in [`ClassModel::classes`], class), ascending.
        classes: Vec<(usize, Class)>,
        /// (index in [`ClassModel::relations`], relation), ascending.
        relations: Vec<(usize, Relation)>,
    },
}

impl ClassEdit {
    /// The diagram items it touches: what goes stale when someone else changes them first.
    pub fn touches(&self) -> Vec<ItemId> {
        let node = |id: &String| ItemId::Node(id.clone());
        match self {
            ClassEdit::AddClass { .. } => Vec::new(),
            ClassEdit::RenameClass { class, .. } | ClassEdit::SetAbstract { class, .. } | ClassEdit::SetMember { class, .. } | ClassEdit::RemoveMember { class, .. } => vec![node(class)],
            ClassEdit::Relate { relation } => vec![node(&relation.from), node(&relation.to)],
            ClassEdit::SetRelation { relation } => vec![ItemId::Edge(relation.id.clone())],
            ClassEdit::Delete { item } => vec![item.clone()],
            ClassEdit::Restore { relations, .. } => relations.iter().flat_map(|(_, r)| [&r.from, &r.to]).collect::<BTreeSet<_>>().into_iter().map(node).collect(),
        }
    }
}

// ---- Notation ----

/// A UML name: a letter or underscore, then letters, digits or underscores.
pub fn is_name(s: &str) -> bool {
    let mut c = s.chars();
    c.next().is_some_and(|f| f.is_alphabetic() || f == '_') && c.all(|x| x.is_alphanumeric() || x == '_')
}

/// "*", "n", "n..m" with n ≤ m, or "n..*"; empty means not stated.
pub fn is_multiplicity(s: &str) -> bool {
    let num = |t: &str| t.parse::<u32>().ok();
    match s.split_once("..") {
        _ if s.is_empty() || s == "*" => true,
        None => num(s).is_some(),
        Some((lo, "*")) => num(lo).is_some(),
        Some((lo, hi)) => matches!((num(lo), num(hi)), (Some(a), Some(b)) if a <= b),
    }
}

/// A type is a name, optionally followed by "[...]" (as "Movie[*]") or by a SQL length or
/// precision (as "varchar(80)" or "numeric(12,2)"); empty is untyped.
fn is_type(s: &str) -> bool {
    let sized = |args: &str| args.split(',').all(|a| !a.trim().is_empty() && a.trim().chars().all(|c| c.is_ascii_digit()));
    s.is_empty()
        || is_name(match (s.split_once('['), s.split_once('(')) {
            (Some((n, rest)), _) => if rest.ends_with(']') && is_multiplicity(&rest[..rest.len() - 1]) { n } else { "" },
            (_, Some((n, rest))) => if rest.strip_suffix(')').is_some_and(sized) { n } else { "" },
            _ => s,
        })
}

/// A parameter list a diagram leaves out, as UML allows: `list_movie(…): Movie[*]`.
pub const ELIDED: &str = "…";

/// A member row in UML notation, as [`Member::uml`] writes it: with "(" an operation
/// `[vis] name(p: T, …)[: R]`, otherwise an attribute `[vis] name[: T] [[m]] [{readOnly}]`.
/// Visibility defaults to public. `id` is kept as given.
pub fn parse_member(text: &str, id: &str) -> Result<Member, String> {
    let t = text.trim();
    let (visibility, rest) = match t.chars().next().and_then(Visibility::from_symbol) {
        Some(v) => (v, t[1..].trim_start()),
        None => (Visibility::Public, t),
    };
    let name_ok = |n: &str, what: &str| if is_name(n) { Ok(n.to_owned()) } else { Err(format!("\"{n}\" is not a valid {what} name")) };
    let type_ok = |ty: &str| if is_type(ty) { Ok(ty.to_owned()) } else { Err(format!("\"{ty}\" is not a valid type")) };
    if let Some(open) = rest.find('(').filter(|&o| rest.find(':').is_none_or(|c| o < c)) {
        let close = rest.rfind(')').filter(|&c| c > open).ok_or("an operation needs a closing parenthesis")?;
        let after = rest[close + 1..].trim();
        let returns = match after.strip_prefix(':') {
            Some(r) => type_ok(r.trim())?,
            None if after.is_empty() => String::new(),
            None => return Err("only \": ReturnType\" may follow the parameters".into()),
        };
        let params = rest[open + 1..close]
            .split(',')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(|p| {
                if p == ELIDED {
                    return Ok(Parameter { name: ELIDED.into(), ty: String::new() });
                }
                let (n, ty) = p.split_once(':').map_or((p, ""), |(n, ty)| (n.trim(), ty.trim()));
                Ok(Parameter { name: name_ok(n, "parameter")?, ty: type_ok(ty)? })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let names: BTreeSet<&str> = params.iter().map(|p| p.name.as_str()).collect();
        if names.len() != params.len() {
            return Err("two parameters have the same name".into());
        }
        return Ok(Member::Operation(Operation { id: id.to_owned(), visibility, name: name_ok(rest[..open].trim(), "operation")?, params, returns }));
    }
    let (rest, modifiers) = match rest.strip_suffix('}').and_then(|r| r.rsplit_once('{')) {
        Some((r, m)) => (r.trim_end(), m.split(',').map(str::trim).collect::<Vec<_>>()),
        None => (rest, Vec::new()),
    };
    if let Some(m) = modifiers.iter().find(|m| !["id", "unique", "readOnly"].contains(m)) {
        return Err(format!("\"{m}\" is not a modifier (id, unique or readOnly)"));
    }
    let has = |w: &str| modifiers.contains(&w);
    // A trailing " [m]" is the multiplicity; "Type[m]" without the space stays part of the type.
    let (rest, multiplicity) = match rest.strip_suffix(']').and_then(|r| r.rsplit_once(" [")) {
        Some((r, m)) => (r.trim_end(), m.trim().to_owned()),
        None => (rest, String::new()),
    };
    if !is_multiplicity(&multiplicity) {
        return Err(format!("\"{multiplicity}\" is not a multiplicity"));
    }
    let (name, ty) = rest.split_once(':').map_or((rest.trim(), ""), |(n, ty)| (n.trim(), ty.trim()));
    Ok(Member::Attribute(Attribute { id: id.to_owned(), visibility, name: name_ok(name, "attribute")?, ty: type_ok(ty)?, multiplicity, read_only: has("readOnly"), is_id: has("id"), unique: has("unique") }))
}

// ---- The model ----

impl ClassModel {
    /// The class with this id.
    pub fn class(&self, id: &str) -> Option<&Class> {
        self.classes.iter().find(|c| c.id == id)
    }

    /// The relation with this id.
    pub fn relation(&self, id: &str) -> Option<&Relation> {
        self.relations.iter().find(|r| r.id == id)
    }

    fn class_name(&self, id: &str) -> String {
        self.class(id).map_or_else(|| id.to_owned(), |c| c.name.clone())
    }

    /// Every id in use: classes, members and relations share one space.
    fn ids(&self) -> BTreeSet<&str> {
        let members = self.classes.iter().flat_map(|c| c.attributes.iter().map(|a| a.id.as_str()).chain(c.operations.iter().map(|o| o.id.as_str())));
        self.classes.iter().map(|c| c.id.as_str()).chain(members).chain(self.relations.iter().map(|r| r.id.as_str())).collect()
    }

    /// The first `prefix-N` no class, member or relation uses.
    pub fn fresh(&self, prefix: &str) -> String {
        let ids = self.ids();
        (1..).map(|n| format!("{prefix}-{n}")).find(|id| !ids.contains(id.as_str())).expect("an unused id")
    }

    /// What a person reads for an edit, with names as this model has them.
    pub fn title(&self, edit: &ClassEdit) -> String {
        match edit {
            ClassEdit::AddClass { class } => format!("Add class {}", class.name),
            ClassEdit::RenameClass { class, to } => format!("Rename {} to {to}", self.class_name(class)),
            ClassEdit::SetAbstract { class, is_abstract } => format!("Make {} {}", self.class_name(class), if *is_abstract { "abstract" } else { "concrete" }),
            ClassEdit::SetMember { class, member, .. } => {
                let verb = if self.class(class).and_then(|c| c.member(member.id())).is_some() { "Change" } else { "Add" };
                format!("{verb} {} {} in {}", member.word(), member.uml(), self.class_name(class))
            }
            ClassEdit::RemoveMember { class, member } => {
                let m = self.class(class).and_then(|c| c.member(member));
                format!("Remove {} from {}", m.map_or_else(|| member.clone(), |m| format!("{} {}", m.word(), m.name())), self.class_name(class))
            }
            ClassEdit::Relate { relation: r } => format!("Add {} from {} to {}", r.kind.word(), self.class_name(&r.from), self.class_name(&r.to)),
            ClassEdit::SetRelation { relation: r } => format!("Change {} {} between {} and {}", r.kind.word(), r.name, self.class_name(&r.from), self.class_name(&r.to)),
            ClassEdit::Delete { item: ItemId::Node(id) } => format!("Delete class {}", self.class_name(id)),
            ClassEdit::Delete { item: ItemId::Edge(id) } => match self.relation(id) {
                Some(r) if r.kind == EdgeKind::Inheritance => format!("Delete {} extends {}", self.class_name(&r.to), self.class_name(&r.from)),
                Some(r) if r.kind == EdgeKind::Realization => format!("Delete {} implements {}", self.class_name(&r.to), self.class_name(&r.from)),
                Some(r) => format!("Delete {} {}", r.kind.word(), r.name),
                None => format!("Delete {id}"),
            },
            ClassEdit::Restore { classes, relations } => {
                let names: Vec<String> = classes.iter().map(|(_, c)| c.name.clone()).chain(relations.iter().map(|(_, r)| if r.name.is_empty() { r.kind.word().to_owned() } else { r.name.clone() })).collect();
                format!("Restore {}", names.join(", "))
            }
        }
    }

    /// `edit` as a proposal, titled against this model.
    pub fn proposal(&self, edit: ClassEdit) -> Proposal {
        Proposal::Class { title: self.title(&edit), edit }
    }

    fn check_class_name(&self, name: &str, except: &str) -> Result<(), String> {
        if !is_name(name) {
            return Err(format!("\"{name}\" is not a valid class name"));
        }
        if self.classes.iter().any(|c| c.name == name && c.id != except) {
            return Err(format!("there is already a class {name}"));
        }
        Ok(())
    }

    /// Whether `goal` is `start` or one of its supertypes, following inheritance upward.
    fn inherits(&self, start: &str, goal: &str) -> bool {
        let (mut seen, mut stack) = (BTreeSet::new(), vec![start]);
        while let Some(c) = stack.pop() {
            if c == goal {
                return true;
            }
            if seen.insert(c) {
                stack.extend(self.relations.iter().filter(|r| r.kind == EdgeKind::Inheritance && r.to == c).map(|r| r.from.as_str()));
            }
        }
        false
    }

    fn check_relation(&self, r: &Relation, except: &str) -> Result<(), String> {
        for end in [&r.from, &r.to] {
            if self.class(end).is_none() {
                return Err(format!("there is no class {end}"));
            }
        }
        match r.kind {
            EdgeKind::Link => return Err("a link is not a class relation".into()),
            EdgeKind::Inheritance => {
                if self.relations.iter().any(|o| o.id != except && o.kind == EdgeKind::Inheritance && o.from == r.from && o.to == r.to) {
                    return Err(format!("{} already extends {}", self.class_name(&r.to), self.class_name(&r.from)));
                }
                if self.inherits(&r.from, &r.to) {
                    return Err(format!("{} would inherit from itself", self.class_name(&r.to)));
                }
            }
            EdgeKind::Realization => {
                if !self.class(&r.from).is_some_and(|c| c.is_interface) {
                    return Err(format!("{} is not an interface", self.class_name(&r.from)));
                }
                if self.class(&r.to).is_some_and(|c| c.is_interface) {
                    return Err(format!("{} is an interface; an interface extends another, it does not implement it", self.class_name(&r.to)));
                }
                if self.relations.iter().any(|o| o.id != except && o.kind == EdgeKind::Realization && o.from == r.from && o.to == r.to) {
                    return Err(format!("{} already implements {}", self.class_name(&r.to), self.class_name(&r.from)));
                }
            }
            EdgeKind::Dependency => {
                if !r.name.is_empty() && !is_name(&r.name) {
                    return Err(format!("\"{}\" is not a valid relation name", r.name));
                }
            }
            _ => {
                if !r.name.is_empty() && !is_name(&r.name) {
                    return Err(format!("\"{}\" is not a valid relation name", r.name));
                }
                for e in [&r.ends.0, &r.ends.1] {
                    if !e.role.is_empty() && !is_name(&e.role) {
                        return Err(format!("\"{}\" is not a valid role name", e.role));
                    }
                    if !is_multiplicity(&e.multiplicity) {
                        return Err(format!("\"{}\" is not a multiplicity", e.multiplicity));
                    }
                }
                if r.constraint.contains(['{', '}']) {
                    return Err("write a constraint without braces".into());
                }
            }
        }
        let (a, b) = &r.keys;
        if !(a.is_empty() && b.is_empty()) {
            if r.kind.generalizes() || r.kind == EdgeKind::Dependency {
                return Err(format!("a {} has no key", r.kind.word()));
            }
            for (class, key) in [(&r.from, a), (&r.to, b)] {
                if !self.class(class).is_some_and(|c| c.attributes.iter().any(|x| x.id == *key)) {
                    return Err(format!("{} has no attribute {key} for the key", self.class_name(class)));
                }
            }
        }
        Ok(())
    }

    /// Applies `edit` if the model stays well-formed UML (names, unique names, multiplicities,
    /// no inheritance cycle); otherwise says why and changes nothing. A host adds its own rules
    /// before this ([`MemoryHost::rule`]).
    pub fn apply(&mut self, edit: &ClassEdit) -> Result<(), String> {
        let gone = |id: &str| format!("{id} is no longer there");
        let at = |id: &str, m: &ClassModel| m.classes.iter().position(|c| c.id == id).ok_or_else(|| gone(id));
        match edit {
            ClassEdit::AddClass { class } => {
                if self.ids().contains(class.id.as_str()) {
                    return Err(format!("the id {} is taken", class.id));
                }
                self.check_class_name(&class.name, "")?;
                if !class.package.is_empty() && !is_name(&class.package) {
                    return Err(format!("\"{}\" is not a valid package name", class.package));
                }
                let mut c = Class { id: class.id.clone(), name: class.name.clone(), is_abstract: class.is_abstract, is_interface: class.is_interface, package: class.package.clone(), ..Class::default() };
                for m in class.members() {
                    check_member(&c, &m)?;
                    put_member(&mut c, m, None);
                }
                self.classes.push(c);
            }
            ClassEdit::RenameClass { class, to } => {
                let i = at(class, self)?;
                self.check_class_name(to, class)?;
                self.classes[i].name = to.clone();
            }
            ClassEdit::SetAbstract { class, is_abstract } => {
                let i = at(class, self)?;
                self.classes[i].is_abstract = *is_abstract;
            }
            ClassEdit::SetMember { class, member, at: pos } => {
                let i = at(class, self)?;
                if self.classes[i].member(member.id()).is_none() && self.ids().contains(member.id()) {
                    return Err(format!("the id {} is taken", member.id()));
                }
                check_member(&self.classes[i], member)?;
                put_member(&mut self.classes[i], member.clone(), *pos);
            }
            ClassEdit::RemoveMember { class, member } => {
                let i = at(class, self)?;
                if let Some(r) = self.relations.iter().find(|r| r.keys.0 == *member || r.keys.1 == *member) {
                    return Err(format!("the key of {} uses it; change that relation first", if r.name.is_empty() { &r.id } else { &r.name }));
                }
                let c = &mut self.classes[i];
                let before = c.attributes.len() + c.operations.len();
                c.attributes.retain(|a| a.id != *member);
                c.operations.retain(|o| o.id != *member);
                if c.attributes.len() + c.operations.len() == before {
                    return Err(gone(member));
                }
            }
            ClassEdit::Relate { relation } => {
                if self.ids().contains(relation.id.as_str()) {
                    return Err(format!("the id {} is taken", relation.id));
                }
                self.check_relation(relation, "")?;
                self.relations.push(relation.clone());
            }
            ClassEdit::SetRelation { relation } => {
                let i = self.relations.iter().position(|r| r.id == relation.id).ok_or_else(|| gone(&relation.id))?;
                let old = &self.relations[i];
                if (old.from.as_str(), old.to.as_str()) != (relation.from.as_str(), relation.to.as_str()) {
                    return Err("a relation's ends cannot move; delete it and relate again".into());
                }
                if old.kind != relation.kind && (old.kind.generalizes() || relation.kind.generalizes()) {
                    return Err(format!("{} cannot become another kind of relation", if old.kind.generalizes() { old.kind.word() } else { relation.kind.word() }));
                }
                self.check_relation(relation, &relation.id)?;
                self.relations[i] = relation.clone();
            }
            ClassEdit::Delete { item: ItemId::Node(id) } => {
                let i = at(id, self)?;
                self.classes.remove(i);
                self.relations.retain(|r| r.from != *id && r.to != *id);
            }
            ClassEdit::Delete { item: ItemId::Edge(id) } => {
                let i = self.relations.iter().position(|r| r.id == *id).ok_or_else(|| gone(id))?;
                self.relations.remove(i);
            }
            ClassEdit::Restore { classes, relations } => {
                let mut next = self.clone();
                for (i, c) in classes {
                    if next.ids().contains(c.id.as_str()) {
                        return Err(format!("the id {} is taken", c.id));
                    }
                    next.check_class_name(&c.name, "")?;
                    next.classes.insert((*i).min(next.classes.len()), c.clone());
                }
                for (i, r) in relations {
                    if next.ids().contains(r.id.as_str()) {
                        return Err(format!("the id {} is taken", r.id));
                    }
                    next.check_relation(r, "")?;
                    next.relations.insert((*i).min(next.relations.len()), r.clone());
                }
                *self = next;
            }
        }
        Ok(())
    }

    /// The edit that undoes `edit`, judged against this model before `edit` is applied; `None`
    /// when `edit` would change nothing here (an unknown id), or for a restore.
    pub fn inverse(&self, edit: &ClassEdit) -> Option<ClassEdit> {
        let class = |id: &str| self.class(id);
        Some(match edit {
            ClassEdit::AddClass { class } => ClassEdit::Delete { item: ItemId::Node(class.id.clone()) },
            ClassEdit::RenameClass { class: id, .. } => ClassEdit::RenameClass { class: id.clone(), to: class(id)?.name.clone() },
            ClassEdit::SetAbstract { class: id, .. } => ClassEdit::SetAbstract { class: id.clone(), is_abstract: class(id)?.is_abstract },
            ClassEdit::SetMember { class: id, member, .. } => match class(id)?.member(member.id()) {
                Some(old) => ClassEdit::SetMember { class: id.clone(), member: old, at: None },
                None => ClassEdit::RemoveMember { class: id.clone(), member: member.id().to_owned() },
            },
            ClassEdit::RemoveMember { class: id, member } => {
                let c = class(id)?;
                let at = c.attributes.iter().position(|a| a.id == *member).or_else(|| c.operations.iter().position(|o| o.id == *member));
                ClassEdit::SetMember { class: id.clone(), member: c.member(member)?, at }
            }
            ClassEdit::Relate { relation } => ClassEdit::Delete { item: ItemId::Edge(relation.id.clone()) },
            ClassEdit::SetRelation { relation } => ClassEdit::SetRelation { relation: self.relation(&relation.id)?.clone() },
            ClassEdit::Delete { item: ItemId::Node(id) } => {
                let i = self.classes.iter().position(|c| c.id == *id)?;
                let relations = self.relations.iter().enumerate().filter(|(_, r)| r.from == *id || r.to == *id).map(|(i, r)| (i, r.clone())).collect();
                ClassEdit::Restore { classes: vec![(i, self.classes[i].clone())], relations }
            }
            ClassEdit::Delete { item: ItemId::Edge(id) } => {
                let i = self.relations.iter().position(|r| r.id == *id)?;
                ClassEdit::Restore { classes: Vec::new(), relations: vec![(i, self.relations[i].clone())] }
            }
            ClassEdit::Restore { .. } => return None,
        })
    }

    /// Classes as UML class boxes (those in `collapsed`, by id, show their name only), relations
    /// as edges, both in model order and with the model's ids.
    pub fn graph(&self, collapsed: &BTreeSet<String>) -> Graph {
        let index = |id: &str| self.classes.iter().position(|c| c.id == id);
        let nodes = self
            .classes
            .iter()
            .map(|c| {
                let rows = |ms: Vec<Member>| ms.iter().map(Member::uml).collect::<Vec<_>>();
                let attributes = rows(c.attributes.iter().cloned().map(Member::Attribute).collect());
                let operations = rows(c.operations.iter().cloned().map(Member::Operation).collect());
                let note = if c.is_interface { "interface" } else if c.is_abstract { "abstract" } else { "concrete" };
                let class = ClassBox { is_abstract: c.is_abstract, is_interface: c.is_interface, collapsed: collapsed.contains(&c.id), compartments: vec![attributes.clone(), operations.clone()], ..ClassBox::default() };
                let list = |v: Vec<String>| if v.is_empty() { "none".to_owned() } else { v.join("; ") };
                Node {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    note: note.to_owned(),
                    size: class.size(&c.name),
                    properties: vec![
                        Property { name: "Class", value: c.name.clone() },
                        Property { name: "Kind", value: note.to_owned() },
                        Property { name: "Attributes", value: list(attributes) },
                        Property { name: "Operations", value: list(operations) },
                    ],
                    class: Some(class),
                }
            })
            .collect();
        let edges = self
            .relations
            .iter()
            .filter_map(|r| {
                let (from, to) = (index(&r.from)?, index(&r.to)?);
                let label = |e: &RelEnd| crate::EndLabel { role: e.role.clone(), multiplicity: e.multiplicity.clone(), navigable: e.navigable };
                let end = |e: &RelEnd, c: &str| format!("{} as {}, {}{}", self.class_name(c), if e.role.is_empty() { "(no role)" } else { &e.role }, if e.multiplicity.is_empty() { "not stated" } else { &e.multiplicity }, if e.navigable { "" } else { ", not navigable" });
                let mut properties = vec![Property { name: "Kind", value: r.kind.word().to_owned() }];
                let (name, ends) = if r.kind == EdgeKind::Inheritance {
                    properties.extend([Property { name: "Subtype", value: self.class_name(&r.to) }, Property { name: "Supertype", value: self.class_name(&r.from) }]);
                    ("extends".to_owned(), None)
                } else if r.kind == EdgeKind::Realization {
                    properties.extend([Property { name: "Implementer", value: self.class_name(&r.to) }, Property { name: "Interface", value: self.class_name(&r.from) }]);
                    ("implements".to_owned(), None)
                } else if r.kind == EdgeKind::Dependency {
                    properties.extend([Property { name: "User", value: self.class_name(&r.from) }, Property { name: "Used", value: self.class_name(&r.to) }]);
                    (if r.name.is_empty() { "uses".to_owned() } else { r.name.clone() }, None)
                } else {
                    let (a, b) = if r.kind == EdgeKind::Association { ("First end", "Second end") } else { ("Whole end", "Part end") };
                    properties.insert(0, Property { name: "Relation", value: r.name.clone() });
                    properties.extend([Property { name: a, value: end(&r.ends.0, &r.from) }, Property { name: b, value: end(&r.ends.1, &r.to) }]);
                    if !r.constraint.is_empty() {
                        properties.push(Property { name: "Constraint", value: format!("{{{}}}", r.constraint) });
                    }
                    let name = if r.constraint.is_empty() { r.name.clone() } else { format!("{} {{{}}}", r.name, r.constraint).trim_start().to_owned() };
                    (name, Some((label(&r.ends.0), label(&r.ends.1))))
                };
                Some(Edge { id: r.id.clone(), from, to, kind: r.kind, name, ends, properties })
            })
            .collect();
        Graph { nodes, edges }
    }

    /// A DAF model as classes: each entity type with its own values as attributes and, as
    /// operations, the server operations about it (`verb_type` or `verb_type_more`, the longest
    /// type name winning); inheritance first, then relationships, with the ids
    /// [`Graph::from_model`] uses.
    pub fn from_model(model: &Model, operations: &[ServerOperation]) -> ClassModel {
        let snake = |name: &str| {
            let mut s = String::new();
            for (i, ch) in name.chars().enumerate() {
                if ch.is_uppercase() && i > 0 {
                    s.push('_');
                }
                s.extend(ch.to_lowercase());
            }
            s
        };
        let owner = |op: &str| {
            let rest = op.split_once('_')?.1;
            model.types.iter().map(|t| (t.name, snake(t.name))).filter(|(_, s)| rest == s || rest.starts_with(&format!("{s}_"))).max_by_key(|(_, s)| s.len()).map(|(t, _)| t)
        };
        let field = |t: FieldType| match t {
            FieldType::Text => "String",
            FieldType::Integer => "Integer",
            FieldType::Id => "Id",
        };
        let classes = model
            .types
            .iter()
            .map(|t| Class {
                id: t.name.to_owned(),
                name: t.name.to_owned(),
                is_abstract: t.is_abstract,
                is_interface: false,
                package: String::new(),
                attributes: t
                    .values
                    .iter()
                    .map(|v| Attribute { id: format!("{}.{}", t.name, v.name), name: v.name.to_owned(), ty: if v.ty == ValueType::Integer { "Integer" } else { "String" }.to_owned(), read_only: v.read_only, ..Attribute::default() })
                    .collect(),
                operations: operations
                    .iter()
                    .filter(|o| owner(&o.name) == Some(t.name))
                    .map(|o| Operation {
                        id: format!("{}.{}", t.name, o.name),
                        name: o.name.clone(),
                        // Long or dotted inputs (a whole entity's fields) are elided; the form shows them.
                        params: if o.input.len() > 3 || o.input.iter().any(|f| !is_name(&f.name)) {
                            vec![Parameter { name: ELIDED.into(), ty: String::new() }]
                        } else {
                            o.input.iter().map(|f| Parameter { name: f.name.clone(), ty: field(f.ty).to_owned() }).collect()
                        },
                        returns: match o.output {
                            OutputType::Nothing => String::new(),
                            OutputType::Id => "Id".into(),
                            OutputType::Entity(t) => t.into(),
                            OutputType::Entities(t) => format!("{t}[*]"),
                        },
                        ..Operation::default()
                    })
                    .collect(),
            })
            .collect();
        let inheritance = model.types.iter().filter_map(|t| {
            Some(Relation { id: format!("extends:{}", t.name), kind: EdgeKind::Inheritance, from: t.extends?.to_owned(), to: t.name.to_owned(), name: String::new(), ends: Default::default(), constraint: String::new(), keys: Default::default() })
        });
        let end = |e: &digitalrust_core::entity::End| RelEnd { role: e.role.to_owned(), multiplicity: crate::multiplicity(e), navigable: e.navigable };
        let relationships = model.relationships.iter().map(|r| Relation {
            id: r.name.to_owned(),
            kind: match r.kind {
                Kind::Composition => EdgeKind::Composition,
                Kind::Aggregation => EdgeKind::Aggregation,
                Kind::Association => EdgeKind::Association,
            },
            from: r.parent.entity_type.to_owned(),
            to: r.child.entity_type.to_owned(),
            name: r.name.to_owned(),
            ends: (end(&r.parent), end(&r.child)),
            constraint: String::new(),
            keys: Default::default(),
        });
        ClassModel { classes, relations: inheritance.chain(relationships).collect() }
    }

    // ---- The canonical text form ----

    /// One line per class, member and relation, tab-separated, in model order: the same model
    /// gives the same bytes, and [`ClassModel::from_text`] reads it back.
    pub fn to_text(&self) -> String {
        let mut out = String::from("dionysus-class-model\t1\n");
        let vis = |v: Visibility| v.symbol();
        for c in &self.classes {
            let _ = write!(out, "class\t{}\t{}\t{}", esc(&c.id), esc(&c.name), if c.is_interface { "interface" } else if c.is_abstract { "abstract" } else { "concrete" });
            if !c.package.is_empty() {
                let _ = write!(out, "\t{}", esc(&c.package));
            }
            out.push('\n');
            for a in &c.attributes {
                let _ = writeln!(out, "attribute\t{}\t{}\t{}\t{}\t{}\t{}", esc(&a.id), vis(a.visibility), esc(&a.name), esc(&a.ty), esc(&a.multiplicity), {
                    let m: Vec<&str> = [(a.read_only, "readOnly"), (a.is_id, "id"), (a.unique, "unique")].into_iter().filter_map(|(on, w)| on.then_some(w)).collect();
                    if m.is_empty() { "-".to_owned() } else { m.join(",") }
                });
            }
            for o in &c.operations {
                let _ = write!(out, "operation\t{}\t{}\t{}\t{}", esc(&o.id), vis(o.visibility), esc(&o.name), esc(&o.returns));
                for p in &o.params {
                    let _ = write!(out, "\t{}:{}", esc(&p.name), esc(&p.ty));
                }
                out.push('\n');
            }
        }
        for r in &self.relations {
            let end = |e: &RelEnd| format!("{}\t{}\t{}", esc(&e.role), esc(&e.multiplicity), if e.navigable { "navigable" } else { "-" });
            let _ = write!(out, "relation\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", esc(&r.id), r.kind.word(), esc(&r.from), esc(&r.to), esc(&r.name), esc(&r.constraint), end(&r.ends.0), end(&r.ends.1));
            // A key adds two fields; a model without keys writes what version 1 always wrote.
            if !r.keys.0.is_empty() {
                let _ = write!(out, "\t{}\t{}", esc(&r.keys.0), esc(&r.keys.1));
            }
            out.push('\n');
        }
        out
    }

    /// Reads [`ClassModel::to_text`]'s form. A file is outside data: every line is checked, and
    /// the result must be a well-formed model (each class and relation re-applied in order).
    pub fn from_text(text: &str) -> Result<ClassModel, String> {
        let mut lines = text.lines().enumerate();
        if lines.next().map(|(_, l)| l) != Some("dionysus-class-model\t1") {
            return Err("not a Dionysus class model, version 1".into());
        }
        let mut read = ClassModel::default();
        for (n, line) in lines {
            let at = |m: String| format!("line {}: {m}", n + 1);
            let f: Vec<String> = line.split('\t').map(unesc).collect();
            let vis = |s: &str| s.chars().next().and_then(Visibility::from_symbol).ok_or_else(|| at(format!("\"{s}\" is not a visibility")));
            let want = |k: usize| if f.len() == k { Ok(()) } else { Err(at(format!("expected {k} fields, found {}", f.len()))) };
            let last = |m: &mut ClassModel| m.classes.last_mut().map(|c| c.id.clone()).ok_or_else(|| at("a member before any class".into()));
            let edit = match f[0].as_str() {
                "" if line.is_empty() => continue,
                "class" => {
                    if f.len() != 5 {
                        want(4)?;
                    }
                    ClassEdit::AddClass { class: Class { id: f[1].clone(), name: f[2].clone(), is_abstract: f[3] == "abstract", is_interface: f[3] == "interface", package: f.get(4).cloned().unwrap_or_default(), ..Class::default() } }
                }
                "attribute" => {
                    want(7)?;
                    let member = Member::Attribute(Attribute { id: f[1].clone(), visibility: vis(&f[2])?, name: f[3].clone(), ty: f[4].clone(), multiplicity: f[5].clone(), read_only: f[6].split(',').any(|m| m == "readOnly"), is_id: f[6].split(',').any(|m| m == "id"), unique: f[6].split(',').any(|m| m == "unique") });
                    ClassEdit::SetMember { class: last(&mut read)?, member, at: None }
                }
                "operation" if f.len() >= 5 => {
                    let params = f[5..].iter().map(|p| p.split_once(':').map(|(n, t)| Parameter { name: n.into(), ty: t.into() }).ok_or_else(|| at(format!("\"{p}\" is not name:type")))).collect::<Result<_, _>>()?;
                    let member = Member::Operation(Operation { id: f[1].clone(), visibility: vis(&f[2])?, name: f[3].clone(), params, returns: f[4].clone() });
                    ClassEdit::SetMember { class: last(&mut read)?, member, at: None }
                }
                "relation" => {
                    if f.len() != 15 {
                        want(13)?;
                    }
                    let kind = [EdgeKind::Inheritance, EdgeKind::Realization, EdgeKind::Association, EdgeKind::Aggregation, EdgeKind::Composition, EdgeKind::Dependency].into_iter().find(|k| k.word() == f[2]).ok_or_else(|| at(format!("\"{}\" is not a relation kind", f[2])))?;
                    let end = |i: usize| RelEnd { role: f[i].clone(), multiplicity: f[i + 1].clone(), navigable: f[i + 2] == "navigable" };
                    ClassEdit::Relate { relation: Relation { id: f[1].clone(), kind, from: f[3].clone(), to: f[4].clone(), name: f[5].clone(), constraint: f[6].clone(), ends: (end(7), end(10)), keys: if f.len() == 15 { (f[13].clone(), f[14].clone()) } else { Default::default() } } }
                }
                other => return Err(at(format!("unknown line kind \"{other}\""))),
            };
            read.apply(&edit).map_err(at)?;
        }
        Ok(read)
    }
}

/// Checks `m` may sit in `c`: valid names and types, and no other attribute of the same name.
fn check_member(c: &Class, m: &Member) -> Result<(), String> {
    let text = m.uml();
    let parsed = parse_member(&text, m.id()).map_err(|e| format!("{e} in {text}"))?;
    if parsed != *m {
        return Err(format!("{text} does not read back as written"));
    }
    if let Member::Attribute(a) = m
        && c.attributes.iter().any(|o| o.name == a.name && o.id != a.id)
    {
        return Err(format!("{} already has an attribute {}", c.name, a.name));
    }
    Ok(())
}

fn put_member(c: &mut Class, m: Member, at: Option<usize>) {
    fn put<T>(list: &mut Vec<T>, same: impl Fn(&T) -> bool, item: T, at: Option<usize>) {
        match list.iter().position(same) {
            Some(i) => list[i] = item,
            None => list.insert(at.unwrap_or(list.len()).min(list.len()), item),
        }
    }
    match m {
        Member::Attribute(a) => put(&mut c.attributes, |o| o.id == a.id, a.clone(), at),
        Member::Operation(o) => put(&mut c.operations, |p| p.id == o.id, o.clone(), at),
    }
}

/// The inverse of [`esc`].
fn unesc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(o) => out.push(o),
            None => out.push('\\'),
        }
    }
    out
}

// ---- Undo ----

/// Undo as proposals: the inverse of each edit is kept while it waits, and becomes undoable
/// once the host accepts it. Undoing proposes that inverse; the host may refuse it too.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    waiting: BTreeMap<ProposalId, ClassEdit>,
    /// Most recent last.
    pub undo: Vec<ClassEdit>,
}

impl History {
    /// `edit` was proposed as `id` against `model`.
    pub fn sent(&mut self, id: ProposalId, edit: &ClassEdit, model: &ClassModel) {
        if let Some(inv) = model.inverse(edit) {
            self.waiting.insert(id, inv);
        }
    }

    /// The host answered proposal `id`: once accepted, its inverse can be undone; refused or stale,
    /// it is dropped.
    pub fn answered(&mut self, id: ProposalId, answer: &HostAnswer) {
        if let (Some(inv), HostAnswer::Accepted { .. }) = (self.waiting.remove(&id), answer) {
            self.undo.push(inv);
        }
    }
}

// ---- A reference host ----

/// A host in memory, for the gallery and tests: it owns the model, applies its own `rule` and
/// then UML well-formedness, publishes revisions, and judges staleness as the view does.
pub struct MemoryHost {
    /// Starts at 1; one more for each published change.
    pub revision: Revision,
    /// The model at `revision`.
    pub model: ClassModel,
    past: Vec<(Revision, ClassModel)>,
    /// The host's own rule, asked before UML well-formedness; its `Err` is the reason for a refusal.
    pub rule: fn(&ClassModel, &ClassEdit) -> Result<(), String>,
}

impl MemoryHost {
    /// A host at revision 1.
    pub fn new(model: ClassModel, rule: fn(&ClassModel, &ClassEdit) -> Result<(), String>) -> MemoryHost {
        MemoryHost { revision: Revision(1), model, past: Vec::new(), rule }
    }

    /// The model at its revision as a UML graph, nothing collapsed.
    pub fn snapshot(&self) -> Snapshot {
        Snapshot { revision: self.revision, graph: self.model.graph(&BTreeSet::new()) }
    }

    fn publish(&mut self, model: ClassModel) {
        let old = std::mem::replace(&mut self.model, model);
        self.past.push((self.revision, old));
        self.revision = Revision(self.revision.0 + 1);
    }

    /// Stale when `at` is unknown, or when something `edit` touches changed since `at`;
    /// otherwise a new revision, or a refusal with the host's reason.
    pub fn answer(&mut self, edit: &ClassEdit, at: Revision) -> HostAnswer {
        let current = self.revision;
        let then = if at == current { Some(&self.model) } else { self.past.iter().find(|(r, _)| *r == at).map(|(_, m)| m) };
        let Some(then) = then else { return HostAnswer::Stale { current } };
        let mut probe = Proposals::default();
        let old = Snapshot { revision: at, graph: then.graph(&BTreeSet::new()) };
        probe.propose(Proposal::Class { edit: edit.clone(), title: String::new() }, &old);
        refresh(&old.graph, &self.snapshot(), &[], &mut probe);
        if probe.waiting().next().is_none() {
            return HostAnswer::Stale { current };
        }
        let mut next = self.model.clone();
        match (self.rule)(&self.model, edit).and_then(|()| next.apply(edit)) {
            Ok(()) => {
                self.publish(next);
                HostAnswer::Accepted { revision: self.revision }
            }
            Err(reason) => HostAnswer::Refused { reason },
        }
    }

    /// Someone else changes the model: anything the host itself decides, published at once.
    pub fn change_elsewhere(&mut self, edit: &ClassEdit) -> Result<(), String> {
        let mut next = self.model.clone();
        next.apply(edit)?;
        self.publish(next);
        Ok(())
    }
}


// ---- ER / data model (#97) ----

/// How a class model is drawn: as UML classes, or as an entity-relationship data model of the
/// same classes and relations (#97). Both are views of one [`ClassModel`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClassStyle {
    /// Class boxes with attributes and operations, and UML's relation heads.
    #[default]
    Uml,
    /// Entity boxes with fields, joined by plain lines with cardinalities.
    Er,
}

/// The tag above an entity's name.
pub const ENTITY: &str = "ENTITY";
/// The tag above the aggregate root's name.
pub const ROOT: &str = "ENTITY · AGGREGATE ROOT";

/// The ER multiplicity words: many is "N", the rest as UML writes them.
pub fn cardinality(m: &str) -> String {
    match m {
        "*" | "0..*" => "N".into(),
        "" => "?".into(),
        other => other.into(),
    }
}

impl ClassModel {
    /// The attributes some relation's key refers from: an ER "→" field, a table's `FK`.
    pub fn foreign_keys(&self) -> BTreeSet<&str> {
        self.relations.iter().filter(|r| !r.keys.1.is_empty()).map(|r| r.keys.1.as_str()).collect()
    }

    /// The aggregate root: the class that owns the most compositions, the first on a tie; none
    /// when nothing is composed.
    pub fn aggregate_root(&self) -> Option<&str> {
        let owns = |c: &Class| self.relations.iter().filter(|r| r.kind == EdgeKind::Composition && r.from == c.id).count();
        self.classes.iter().filter(|c| owns(c) > 0).max_by_key(|c| (owns(c), std::cmp::Reverse(self.classes.iter().position(|o| o.id == c.id)))).map(|c| c.id.as_str())
    }

    /// The model drawn in `style`. ER keeps every class and relation at the same index as
    /// [`ClassModel::graph`], so selection, staleness and edits work the same: each class is an
    /// entity box whose one compartment lists its fields ("# " a primary key, "→ " a foreign
    /// key), relation ends carry cardinality only, and the aggregate root is the focal entity.
    pub fn graph_as(&self, style: ClassStyle, collapsed: &BTreeSet<String>) -> Graph {
        let mut g = self.graph(collapsed);
        if style == ClassStyle::Uml {
            return g;
        }
        let (fks, root) = (self.foreign_keys(), self.aggregate_root());
        for (n, c) in g.nodes.iter_mut().zip(&self.classes) {
            let field = |a: &Attribute| format!("{}{}", if a.is_id { "# " } else if fks.contains(a.id.as_str()) { "→ " } else { "" }, a.name);
            let focal = root == Some(c.id.as_str());
            let class = ClassBox { collapsed: collapsed.contains(&c.id), compartments: vec![c.attributes.iter().map(field).collect()], tag: (if focal { ROOT } else { ENTITY }).into(), focal, ..ClassBox::default() };
            let typed = |a: &Attribute| format!("{}{}", field(a), if a.ty.is_empty() { String::new() } else { format!(" ({})", a.ty) });
            n.note = if focal { "aggregate root".into() } else { "entity".into() };
            n.size = class.size(&n.name);
            n.properties = vec![
                Property { name: "Entity", value: c.name.clone() },
                Property { name: "Kind", value: n.note.clone() },
                Property { name: "Fields", value: if c.attributes.is_empty() { "none".into() } else { c.attributes.iter().map(typed).collect::<Vec<_>>().join("; ") } },
            ];
            n.class = Some(class);
        }
        for e in &mut g.edges {
            // ER draws every relationship as a link with ends: a plain line named by its name,
            // ranked one side above many, no diamonds and no arrows ([`crate::heads`]).
            if e.ends.is_some() {
                e.kind = EdgeKind::Link;
            }
            if let Some((a, b)) = &mut e.ends {
                for end in [a, b] {
                    *end = crate::EndLabel { role: String::new(), multiplicity: cardinality(&end.multiplicity), navigable: true };
                }
            }
        }
        g
    }
}

/// Which style `g` was drawn in: ER when its boxes carry the entity tag.
pub fn style_of(g: &Graph) -> ClassStyle {
    if g.nodes.iter().any(|n| n.class.as_ref().is_some_and(|c| c.tag.starts_with(ENTITY))) { ClassStyle::Er } else { ClassStyle::Uml }
}

/// The legend of `style`: a relation sample (none for a row that is words only) and what it
/// means. UML lists its six relations; ER its line, cardinality, keys and focal entity.
pub fn legend(style: ClassStyle) -> Vec<(Option<EdgeKind>, &'static str)> {
    match style {
        ClassStyle::Uml => LEGEND.iter().map(|(k, m)| (Some(*k), *m)).collect(),
        ClassStyle::Er => vec![
            (Some(EdgeKind::Association), "relationship: a plain line, named on the line"),
            (None, "1, N, 0..1, 1..*: how many at that end (N is many)"),
            (None, "# primary key, → foreign key"),
            (None, "ENTITY · AGGREGATE ROOT, in the accent: the entity the model centres on"),
        ],
    }
}

// ---- Export ----

pub(crate) fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// The six UML class relations in legend order, each with what its line and head say. A class
/// diagram's legend lists all six, used or not: it is the notation's whole grammar.
pub const LEGEND: [(EdgeKind, &str); 6] = [
    (EdgeKind::Inheritance, "extends: solid line, hollow triangle at the supertype"),
    (EdgeKind::Realization, "implements: dashed line, hollow triangle at the interface"),
    (EdgeKind::Composition, "owns, the part dies with it: filled diamond at the owner"),
    (EdgeKind::Aggregation, "has, the part lives on: hollow diamond at the owner"),
    (EdgeKind::Association, "knows: plain line, role and multiplicity at each end"),
    (EdgeKind::Dependency, "uses: dashed line, open arrow at the class used"),
];

/// The class diagram's complexity budget: classes, relations, and rows per compartment.
pub const BUDGET: (usize, usize, usize) = (7, 8, 5);

/// Where `g` exceeds [`BUDGET`], one note each, for a renderer to show beside the diagram; empty
/// within budget. Over budget the diagram still draws, just denser: split it by package.
pub fn over_budget(g: &Graph) -> Vec<String> {
    let (classes, relations, rows) = BUDGET;
    let mut notes = Vec::new();
    if g.nodes.len() > classes {
        notes.push(format!("{} classes, over the {classes} a class diagram reads well with; split it by package.", g.nodes.len()));
    }
    if g.edges.len() > relations {
        notes.push(format!("{} relations, over {relations}; split the diagram by package.", g.edges.len()));
    }
    for n in &g.nodes {
        for (c, what) in n.class.iter().flat_map(|c| c.compartments.iter().zip(["attributes", "operations"])) {
            if c.len() > rows {
                notes.push(format!("{} shows {} {what}, over {rows}; show the ones that matter.", n.name, c.len()));
            }
        }
    }
    notes
}

/// A stand-in edge of `kind` for drawing a legend sample with [`heads`].
pub fn sample(kind: EdgeKind) -> Edge {
    Edge { id: String::new(), from: 0, to: 1, kind, name: String::new(), ends: None, properties: Vec::new() }
}

/// The diagram as SVG 1.1, in world points, black on white: boxes with compartments, edges with
/// their UML heads, and every label; under it the [`LEGEND`] and any [`over_budget`] notes.
/// Deterministic: the same input gives the same text.
pub fn svg(g: &Graph, l: &Layout, labels: &[EdgeLabel]) -> String {
    let m = 16.0;
    let notes = over_budget(g);
    let key = legend(style_of(g));
    let d = l.bounds.union(&labels.iter().fold(l.bounds, |b, x| b.union(&x.rect)));
    let legend_y = d.y + d.h + 28.0;
    let below = Rect { x: d.x, y: legend_y, w: 420.0, h: (key.len() + notes.len()) as f32 * 16.0 };
    let b = d.union(&below);
    let mut out = String::new();
    let _ = writeln!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" version="1.1" viewBox="{:.1} {:.1} {:.1} {:.1}" width="{:.0}" height="{:.0}" font-family="sans-serif">"#,
        b.x - m,
        b.y - m,
        b.w + 2.0 * m,
        b.h + 2.0 * m,
        b.w + 2.0 * m,
        b.h + 2.0 * m
    );
    let _ = writeln!(out, r#"<rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" fill="white"/>"#, b.x - m, b.y - m, b.w + 2.0 * m, b.h + 2.0 * m);
    let pts = |p: &[Point]| p.iter().map(|p| format!("{:.1},{:.1}", p.x, p.y)).collect::<Vec<_>>().join(" ");
    let edge = |out: &mut String, e: &Edge, a: Point, z: Point| {
        let dash = e.kind.dash().map_or(String::new(), |(on, off)| format!(r#" stroke-dasharray="{on},{off}""#));
        let _ = writeln!(out, r##"<line x1="{:.1}" y1="{:.1}" x2="{:.1}" y2="{:.1}" stroke="#333" stroke-width="1.2"{dash}/>"##, a.x, a.y, z.x, z.y);
        for (head, filled) in heads(e, a, z, 7.0) {
            let _ = writeln!(out, r##"<polygon points="{}" fill="{}" stroke="#333" stroke-width="1.2"/>"##, pts(&head), if filled { "#333" } else { "white" });
        }
    };
    for (e, [a, z]) in g.edges.iter().zip(&l.edges) {
        edge(&mut out, e, *a, *z);
    }
    for (i, (kind, meaning)) in key.iter().enumerate() {
        let y = legend_y + i as f32 * 16.0 + 8.0;
        // Every sample's head on the right: an arrow is at `to`, the others at `from`.
        let (l, r) = (pt(d.x, y), pt(d.x + 44.0, y));
        if let Some(kind) = kind {
            let (a, z) = if *kind == EdgeKind::Dependency { (l, r) } else { (r, l) };
            edge(&mut out, &sample(*kind), a, z);
        }
        let _ = writeln!(out, r##"<text x="{:.1}" y="{:.1}" font-size="10" fill="#333">{}</text>"##, d.x + 54.0, y + 3.5, xml(meaning));
    }
    for (i, n) in notes.iter().enumerate() {
        let _ = writeln!(out, r##"<text x="{:.1}" y="{:.1}" font-size="10" fill="#a33">{}</text>"##, d.x, legend_y + (key.len() + i) as f32 * 16.0 + 11.5, xml(n));
    }
    for x in labels {
        let c = x.rect.center();
        let size = if x.part == Part::Name { 10.0 } else { 9.0 };
        let _ = writeln!(out, r##"<text x="{:.1}" y="{:.1}" font-size="{size}" text-anchor="middle" dominant-baseline="middle" fill="#333">{}</text>"##, c.x, c.y, xml(&x.text));
    }
    for (n, r) in g.nodes.iter().zip(&l.nodes) {
        let (stroke, width) = if n.class.as_ref().is_some_and(|c| c.focal) { ("#c4502f", 2.0) } else { ("#333", 1.2) };
        let _ = writeln!(out, r##"<g><rect x="{:.1}" y="{:.1}" width="{:.1}" height="{:.1}" rx="4" fill="white" stroke="{stroke}" stroke-width="{width}"/>"##, r.x, r.y, r.w, r.h);
        let cx = r.x + r.w / 2.0;
        let italic = n.class.as_ref().is_some_and(|c| c.is_abstract);
        let eyebrow = match &n.class {
            Some(c) if !c.tag.is_empty() => Some(c.tag.as_str()),
            Some(c) if c.is_interface => Some("«interface»"),
            Some(c) if c.is_abstract => Some("«abstract»"),
            _ => None,
        };
        if let Some(word) = eyebrow {
            let _ = writeln!(out, r##"<text x="{cx:.1}" y="{:.1}" font-size="10" text-anchor="middle" fill="#333">{}</text>"##, r.y + 16.0, xml(word));
        }
        let name_y = if n.class.is_some() { r.y + if eyebrow.is_some() { 32.0 } else { 27.0 } } else { r.y + r.h / 2.0 + 4.0 };
        let style = if italic { r#" font-style="italic""# } else { "" };
        let _ = writeln!(out, r##"<text x="{cx:.1}" y="{name_y:.1}" font-size="13" font-weight="bold" text-anchor="middle"{style} fill="#111">{}</text>"##, xml(&n.name));
        if let Some(c) = &n.class {
            let (rows, dividers) = class_rows(r, c);
            for y in dividers {
                let _ = writeln!(out, r##"<line x1="{:.1}" y1="{y:.1}" x2="{:.1}" y2="{y:.1}" stroke="#333" stroke-width="1"/>"##, r.x, r.x + r.w);
            }
            for (ci, ri, rr) in rows {
                let _ = writeln!(out, r##"<text x="{:.1}" y="{:.1}" font-size="11" fill="#111">{}</text>"##, rr.x, rr.y + rr.h - 4.0, xml(&c.compartments[ci][ri]));
            }
        }
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    out
}

// ---- Fixtures ----

fn attr(id: &str, text: &str) -> Attribute {
    match parse_member(text, id) {
        Ok(Member::Attribute(a)) => a,
        other => panic!("fixture attribute {text}: {other:?}"),
    }
}

fn op(id: &str, text: &str) -> Operation {
    match parse_member(text, id) {
        Ok(Member::Operation(o)) => o,
        other => panic!("fixture operation {text}: {other:?}"),
    }
}

// A fixture row reads best flat, one argument per column.
#[allow(clippy::too_many_arguments)]
fn rel(id: &str, kind: EdgeKind, from: &str, to: &str, name: &str, a: (&str, &str, bool), b: (&str, &str, bool), constraint: &str) -> Relation {
    let end = |(role, m, nav): (&str, &str, bool)| RelEnd { role: role.into(), multiplicity: m.into(), navigable: nav };
    Relation { id: id.into(), kind, from: from.into(), to: to.into(), name: name.into(), ends: (end(a), end(b)), constraint: constraint.into(), keys: Default::default() }
}

/// The generic order-management model the class diagram gallery edits: ten classes, every
/// relation kind, roles, multiplicities, one-way navigation and a constraint. No app behind it.
pub fn order_management() -> ClassModel {
    let class = |id: &str, name: &str, is_abstract: bool, attributes: &[(&str, &str)], operations: &[(&str, &str)]| Class {
        id: id.into(),
        name: name.into(),
        is_abstract,
        is_interface: false,
        attributes: attributes.iter().map(|(i, t)| attr(i, t)).collect(),
        package: String::new(),
        operations: operations.iter().map(|(i, t)| op(i, t)).collect(),
    };
    let classes = vec![
        class("party", "Party", true, &[("party.name", "+ name: String"), ("party.email", "+ email: String [0..1]")], &[]),
        class("customer", "Customer", false, &[("customer.number", "+ customerNumber: String {readOnly}")], &[("customer.place", "+ placeOrder(lines: Integer): Order")]),
        class("supplier", "Supplier", false, &[("supplier.rating", "- rating: Integer")], &[]),
        class("order", "Order", false, &[("order.number", "+ number: String {readOnly}"), ("order.placed", "+ placedAt: Date"), ("order.status", "# status: OrderStatus")], &[("order.total", "+ total(): Money"), ("order.cancel", "+ cancel(reason: String): Boolean")]),
        class("line", "OrderLine", false, &[("line.qty", "+ quantity: Integer"), ("line.price", "+ unitPrice: Money")], &[("line.subtotal", "+ subtotal(): Money")]),
        class("product", "Product", false, &[("product.sku", "+ sku: String {readOnly}"), ("product.name", "+ name: String"), ("product.price", "+ price: Money")], &[]),
        class("address", "Address", false, &[("address.street", "+ street: String"), ("address.city", "+ city: String"), ("address.country", "+ country: String")], &[]),
        class("payment", "Payment", true, &[("payment.amount", "+ amount: Money")], &[("payment.authorize", "+ authorize(): Boolean")]),
        class("card", "CardPayment", false, &[("card.last4", "+ last4: String")], &[]),
        class("invoice", "InvoicePayment", false, &[("invoice.due", "+ dueDate: Date")], &[]),
    ];
    use EdgeKind::{Aggregation as Ag, Association as As, Composition as Co, Inheritance as In};
    let none = ("", "", true);
    let relations = vec![
        rel("party-customer", In, "party", "customer", "", none, none, ""),
        rel("party-supplier", In, "party", "supplier", "", none, none, ""),
        rel("payment-card", In, "payment", "card", "", none, none, ""),
        rel("payment-invoice", In, "payment", "invoice", "", none, none, ""),
        rel("places", As, "customer", "order", "places", ("customer", "1", true), ("orders", "0..*", true), ""),
        rel("lines", Co, "order", "line", "contains", ("order", "1", true), ("lines", "1..*", true), "ordered"),
        rel("refers", As, "line", "product", "refers", ("lines", "0..*", false), ("product", "1", true), ""),
        rel("payments", Ag, "order", "payment", "paidBy", ("order", "1", true), ("payments", "0..*", true), ""),
        rel("addresses", Co, "customer", "address", "livesAt", ("customer", "1", true), ("addresses", "0..*", true), ""),
        rel("supplies", Ag, "supplier", "product", "supplies", ("supplier", "0..1", true), ("products", "0..*", true), ""),
    ];
    ClassModel { classes, relations }
}

/// The UML class gallery's checkout model, read-only: seven classes (one abstract, one
/// interface) and one of each of the six relation kinds, within [`BUDGET`]. No app behind it.
pub fn checkout() -> ClassModel {
    let class = |id: &str, name: &str, kind: &str, attributes: &[(&str, &str)], operations: &[(&str, &str)]| Class {
        id: id.into(),
        name: name.into(),
        is_abstract: kind == "abstract",
        is_interface: kind == "interface",
        attributes: attributes.iter().map(|(i, t)| attr(i, t)).collect(),
        package: String::new(),
        operations: operations.iter().map(|(i, t)| op(i, t)).collect(),
    };
    let authorize = "+ authorize(amount: Money): Receipt";
    let classes = vec![
        class("party", "Party", "abstract", &[("party.name", "# name: String")], &[("party.display", "+ displayName(): String")]),
        class("customer", "Customer", "", &[("customer.email", "+ email: String")], &[("customer.place", "+ placeOrder(items: LineItem[*]): Order")]),
        class("order", "Order", "", &[("order.number", "+ number: String {readOnly}"), ("order.total", "- total: Money")], &[("order.checkout", "+ checkout(method: PaymentMethod): Receipt"), ("order.cancel", "+ cancel(reason: String): Boolean")]),
        class("item", "LineItem", "", &[("item.qty", "+ quantity: Integer"), ("item.price", "+ unitPrice: Money")], &[("item.subtotal", "+ subtotal(): Money")]),
        class("method", "PaymentMethod", "interface", &[], &[("method.authorize", authorize), ("method.refund", "+ refund(receipt: Receipt): Boolean")]),
        class("card", "Card", "", &[("card.number", "- number: String"), ("card.expiry", "- expiry: Date")], &[("card.authorize", authorize)]),
        class("wallet", "Wallet", "", &[("wallet.balance", "- balance: Money")], &[("wallet.authorize", authorize)]),
    ];
    use EdgeKind::{Aggregation as Ag, Association as As, Composition as Co, Dependency as De, Inheritance as In, Realization as Re};
    let none = ("", "", true);
    let relations = vec![
        rel("party-customer", In, "party", "customer", "", none, none, ""),
        rel("method-card", Re, "method", "card", "", none, none, ""),
        rel("method-wallet", Re, "method", "wallet", "", none, none, ""),
        rel("places", As, "customer", "order", "places", ("customer", "1", true), ("orders", "0..*", true), ""),
        rel("items", Co, "order", "item", "contains", ("order", "1", true), ("items", "1..*", true), ""),
        rel("methods", Ag, "customer", "method", "pays", ("owner", "1", true), ("methods", "0..*", true), ""),
        rel("charges", De, "order", "method", "charges", none, none, ""),
    ];
    ClassModel { classes, relations }
}

/// The order-management host's palette: its value types, and all four relation kinds.
/// A shop's data model for the ER view (#97): six entities, keys marked, cardinality at every
/// end, the order the aggregate root (it owns its lines). Entity-level names: the conceptual model.
pub fn shop_entities() -> ClassModel {
    let class = |id: &str, name: &str, fields: &[&str]| Class {
        id: id.into(),
        name: name.into(),
        attributes: fields.iter().map(|f| attr(&format!("{id}.{}", f.split(':').next().unwrap_or(f).trim_start_matches(['+', ' '])), f)).collect(),
        ..Class::default()
    };
    let classes = vec![
        class("customer", "Customer", &["+ id: UUID {id}", "+ email: String {unique}", "+ name: String"]),
        class("address", "Address", &["+ id: UUID {id}", "+ customer_id: UUID", "+ city: String"]),
        class("order", "Order", &["+ id: UUID {id}", "+ customer_id: UUID", "+ placed_at: Date", "+ status: String"]),
        class("line", "OrderLine", &["+ id: UUID {id}", "+ order_id: UUID", "+ product_id: UUID", "+ quantity: Integer"]),
        class("product", "Product", &["+ id: UUID {id}", "+ category_id: UUID", "+ sku: String {unique}", "+ name: String"]),
        class("category", "Category", &["+ id: UUID {id}", "+ name: String"]),
    ];
    use EdgeKind::{Association as As, Composition as Co};
    let keyed = |r: Relation, a: &str, b: &str| Relation { keys: (a.into(), b.into()), ..r };
    let relations = vec![
        keyed(rel("lives", As, "customer", "address", "has", ("", "1", true), ("", "0..*", true), ""), "customer.id", "address.customer_id"),
        keyed(rel("places", As, "customer", "order", "places", ("", "1", true), ("", "0..*", true), ""), "customer.id", "order.customer_id"),
        keyed(rel("contains", Co, "order", "line", "contains", ("", "1", true), ("", "1..*", true), ""), "order.id", "line.order_id"),
        keyed(rel("sold", As, "product", "line", "lists", ("", "1", true), ("", "0..*", true), ""), "product.id", "line.product_id"),
        keyed(rel("groups", As, "category", "product", "groups", ("", "0..1", true), ("", "0..*", true), ""), "category.id", "product.category_id"),
    ];
    ClassModel { classes, relations }
}

/// The same shop's physical schema for the database schema view (#99): five tables in two SQL
/// schemas, real types, column-to-column foreign keys with their delete actions, one of them
/// destructive. A column whose multiplicity is "0..1" is nullable.
pub fn shop_schema() -> ClassModel {
    let table = |id: &str, schema: &str, name: &str, columns: &[&str]| Class {
        id: id.into(),
        name: name.into(),
        package: schema.into(),
        attributes: columns.iter().map(|c| attr(&format!("{id}.{}", c.split(':').next().unwrap_or(c).trim_start_matches(['+', ' '])), c)).collect(),
        ..Class::default()
    };
    let classes = vec![
        table("customers", "public", "customers", &["+ id: uuid {id}", "+ email: text {unique}", "+ name: text", "+ created_at: timestamptz"]),
        table("orders", "public", "orders", &["+ id: uuid {id}", "+ customer_id: uuid", "+ status: varchar(16)", "+ total: numeric(12,2)", "+ placed_at: timestamptz"]),
        table("order_items", "public", "order_items", &["+ id: uuid {id}", "+ order_id: uuid", "+ product_id: uuid", "+ quantity: integer", "+ unit_price: numeric(12,2)"]),
        table("products", "public", "products", &["+ id: uuid {id}", "+ sku: text {unique}", "+ name: text", "+ price: numeric(12,2)"]),
        table("invoices", "billing", "invoices", &["+ id: uuid {id}", "+ order_id: uuid [0..1]", "+ issued_at: timestamptz", "+ amount: numeric(12,2)"]),
    ];
    let fk = |id: &str, from: &str, to: &str, a: &str, b: &str, action: &str| Relation { keys: (a.into(), b.into()), ..rel(id, EdgeKind::Association, from, to, "", ("", "1", true), ("", "0..*", true), action) };
    let relations = vec![
        fk("fk_orders_customer", "customers", "orders", "customers.id", "orders.customer_id", "ON DELETE RESTRICT"),
        fk("fk_items_order", "orders", "order_items", "orders.id", "order_items.order_id", "ON DELETE CASCADE"),
        fk("fk_items_product", "products", "order_items", "products.id", "order_items.product_id", "ON DELETE RESTRICT"),
        fk("fk_invoices_order", "orders", "invoices", "orders.id", "invoices.order_id", "ON DELETE SET NULL"),
    ];
    ClassModel { classes, relations }
}

/// What the order-management host offers: its types and relation kinds.
pub fn order_palette() -> Palette {
    Palette {
        types: ["String", "Integer", "Boolean", "Date", "Money", "Decimal", "OrderStatus"].map(String::from).to_vec(),
        kinds: vec![EdgeKind::Association, EdgeKind::Aggregation, EdgeKind::Composition, EdgeKind::Inheritance],
    }
}

/// The order-management host's own rules, before UML well-formedness: every type a member uses
/// is in its palette or names a class, and a class is the part of at most one composition.
pub fn order_rule(m: &ClassModel, edit: &ClassEdit) -> Result<(), String> {
    let palette = order_palette();
    let known = |t: &str| {
        let t = t.split_once('[').map_or(t, |(n, _)| n);
        t.is_empty() || palette.types.iter().any(|p| p == t) || m.classes.iter().any(|c| c.name == t)
    };
    let uses = |m: &Member| match m {
        Member::Attribute(a) => vec![a.ty.clone()],
        Member::Operation(o) => o.params.iter().map(|p| p.ty.clone()).chain([o.returns.clone()]).collect(),
    };
    let types: Vec<String> = match edit {
        ClassEdit::SetMember { member, .. } => uses(member),
        ClassEdit::AddClass { class } => class.members().flat_map(|m| uses(&m)).collect(),
        _ => Vec::new(),
    };
    if let Some(t) = types.iter().find(|t| !known(t)) {
        return Err(format!("the type {t} is not in this host's palette"));
    }
    if let ClassEdit::Relate { relation: r } | ClassEdit::SetRelation { relation: r } = edit
        && r.kind == EdgeKind::Composition
        && let Some(o) = m.relations.iter().find(|o| o.kind == EdgeKind::Composition && o.to == r.to && o.id != r.id)
    {
        return Err(format!("{} is already a part of {}; a part has one owner", m.class_name(&r.to), m.class_name(&o.from)));
    }
    Ok(())
}

/// `n` classes for timing: three attributes and two operations each, about 1.5 relations per
/// class (one in five an inheritance, always to a later class, so no cycle), the same for the
/// same `seed`.
pub fn stress_classes(n: usize, seed: u64) -> ClassModel {
    let classes = (0..n)
        .map(|i| Class {
            id: format!("c-{:04}", i + 1),
            name: format!("Class{}", i + 1),
            is_abstract: i % 7 == 0,
            is_interface: false,
            attributes: (1..=3).map(|k| attr(&format!("c-{:04}.a{k}", i + 1), &format!("+ field{k}: String"))).collect(),
            package: String::new(),
            operations: (1..=2).map(|k| op(&format!("c-{:04}.o{k}", i + 1), &format!("+ act{k}(x: Integer): Boolean"))).collect(),
        })
        .collect();
    let (mut state, mut seen, mut relations) = (seed, BTreeSet::new(), Vec::new());
    let target = (n * 3 / 2).min(n * n.saturating_sub(1) / 2);
    while relations.len() < target {
        let to = 1 + (crate::fixtures::next(&mut state) % (n as u64 - 1)) as usize;
        let from = (crate::fixtures::next(&mut state) % to as u64) as usize;
        if !seen.insert((from, to)) {
            continue;
        }
        let kind = [EdgeKind::Inheritance, EdgeKind::Association, EdgeKind::Association, EdgeKind::Aggregation, EdgeKind::Composition][(crate::fixtures::next(&mut state) % 5) as usize];
        let ends = if kind == EdgeKind::Inheritance { (("", "", true), ("", "", true)) } else { (("a", "1", true), ("b", "0..*", true)) };
        relations.push(rel(&format!("r-{:04}", relations.len() + 1), kind, &format!("c-{:04}", from + 1), &format!("c-{:04}", to + 1), if kind == EdgeKind::Inheritance { "" } else { "uses" }, ends.0, ends.1, ""));
    }
    ClassModel { classes, relations }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CLASS_HEADER, CLASS_PAD, CLASS_ROW, labels, layout};

    fn order() -> ClassModel {
        order_management()
    }

    fn member(text: &str) -> Member {
        parse_member(text, "m").expect(text)
    }

    #[test]
    fn members_read_and_write_uml() {
        for text in ["+ list(…): Movie[*]", "+ total: Money [0..1] {readOnly}", "- rating: Integer", "# tags: String [*]", "~ note", "+ cancel(reason: String, force: Boolean): Boolean", "+ total(): Money", "- reset()", "+ all(): Movie[*]"] {
            assert_eq!(member(text).uml(), text);
        }
        assert_eq!(member("  name : String  ").uml(), "+ name: String", "public by default, spaces tidied");
        assert_eq!(member("items: Item [1]").uml(), "+ items: Item", "exactly one is not written");
        for bad in ["", "+ 9lives: Integer", "+ a b: String", "+ x: String [2..1]", "+ f(a: Integer", "+ f(a: X, a: Y)", "+ f() Money", "+ x: Str ing"] {
            assert!(parse_member(bad, "m").is_err(), "{bad} should not parse");
        }
        assert!(is_multiplicity("0..*") && is_multiplicity("3") && is_multiplicity("*") && !is_multiplicity("..1") && !is_multiplicity("a"));
    }

    #[test]
    fn the_order_model_becomes_class_boxes_and_uml_edges() {
        let m = order();
        let g = m.graph(&BTreeSet::new());
        assert_eq!((g.nodes.len(), g.edges.len()), (10, 10));
        let order = &g.nodes[3];
        let c = order.class.as_ref().expect("a class box");
        assert_eq!(c.compartments, [vec!["+ number: String {readOnly}", "+ placedAt: Date", "# status: OrderStatus"], vec!["+ total(): Money", "+ cancel(reason: String): Boolean"]]);
        assert_eq!(order.size.1, CLASS_HEADER + 3.0 * CLASS_ROW + 2.0 * CLASS_PAD + 2.0 * CLASS_ROW + 2.0 * CLASS_PAD);
        let lines = &g.edges[g.edge_index("lines").unwrap()];
        assert_eq!(lines.title(&g), "contains {ordered} composition: Order order 1, OrderLine lines 1..*");
        assert_eq!(g.edges[0].title(&g), "Customer extends Party");
        // One-way: an open arrow at Product only.
        let refers = &g.edges[g.edge_index("refers").unwrap()];
        let hs = heads(refers, crate::pt(0.0, 0.0), crate::pt(0.0, 100.0), 7.0);
        assert_eq!(hs.len(), 1);
        assert_eq!(hs[0].0[0], crate::pt(0.0, 100.0));
        let collapsed = m.graph(&BTreeSet::from(["order".to_owned()]));
        assert!(collapsed.nodes[3].class.as_ref().unwrap().collapsed);
        assert_eq!(collapsed.nodes[3].size.1, CLASS_HEADER);
    }

    #[test]
    fn edits_apply_with_uml_rules_and_undo_restores_the_text() {
        let original = order();
        let mut m = original.clone();
        let edits = [
            ClassEdit::AddClass { class: Class { id: m.fresh("class"), name: "Invoice".into(), ..Class::default() } },
            ClassEdit::RenameClass { class: "order".into(), to: "PurchaseOrder".into() },
            ClassEdit::SetAbstract { class: "supplier".into(), is_abstract: true },
            ClassEdit::SetMember { class: "order".into(), member: member("+ notes: String [0..1]"), at: Some(1) },
            ClassEdit::SetMember { class: "order".into(), member: parse_member("+ total(currency: String): Money", "order.total").unwrap(), at: None },
            ClassEdit::RemoveMember { class: "line".into(), member: "line.qty".into() },
            ClassEdit::Relate { relation: rel("r-new", EdgeKind::Association, "customer", "product", "favours", ("fans", "0..*", true), ("favourites", "0..*", true), "") },
            ClassEdit::SetRelation { relation: rel("places", EdgeKind::Association, "customer", "order", "places", ("buyer", "1", true), ("orders", "1..*", false), "") },
            ClassEdit::Delete { item: ItemId::Node("payment".into()) },
            ClassEdit::Delete { item: ItemId::Edge("supplies".into()) },
        ];
        let mut undo = Vec::new();
        for e in &edits {
            undo.push(m.inverse(e).expect("an inverse"));
            m.apply(e).unwrap_or_else(|r| panic!("{e:?}: {r}"));
        }
        assert_eq!(m.classes.len(), 10, "one added, Payment deleted");
        assert_eq!(m.relations.len(), 10 + 1 - 3 - 1, "one added; Payment's three and supplies gone");
        assert_eq!(m.class("order").unwrap().attributes[1].name, "notes");
        while let Some(inv) = undo.pop() {
            m.apply(&inv).unwrap_or_else(|r| panic!("{inv:?}: {r}"));
        }
        assert_eq!(m.to_text(), original.to_text(), "every undo put the model back exactly");
    }

    #[test]
    fn ill_formed_edits_are_refused_and_change_nothing() {
        let mut m = order();
        let before = m.clone();
        let refused = [
            (ClassEdit::RenameClass { class: "order".into(), to: "Customer".into() }, "there is already a class Customer"),
            (ClassEdit::RenameClass { class: "order".into(), to: "Purchase Order".into() }, "\"Purchase Order\" is not a valid class name"),
            (ClassEdit::Relate { relation: rel("r-x", EdgeKind::Inheritance, "customer", "party", "", ("", "", true), ("", "", true), "") }, "Party would inherit from itself"),
            (ClassEdit::Relate { relation: rel("r-x", EdgeKind::Inheritance, "order", "order", "", ("", "", true), ("", "", true), "") }, "Order would inherit from itself"),
            (ClassEdit::Relate { relation: rel("r-x", EdgeKind::Association, "order", "nobody", "x", ("", "", true), ("", "", true), "") }, "there is no class nobody"),
            (ClassEdit::SetMember { class: "order".into(), member: parse_member("+ number: Integer", "m-new").unwrap(), at: None }, "Order already has an attribute number"),
            (ClassEdit::SetRelation { relation: rel("places", EdgeKind::Association, "order", "customer", "places", ("", "", true), ("", "", true), "") }, "a relation's ends cannot move; delete it and relate again"),
            (ClassEdit::SetRelation { relation: rel("places", EdgeKind::Association, "customer", "order", "places", ("", "1..0", true), ("", "", true), "") }, "\"1..0\" is not a multiplicity"),
            (ClassEdit::Delete { item: ItemId::Node("nobody".into()) }, "nobody is no longer there"),
        ];
        for (e, why) in refused {
            assert_eq!(m.apply(&e), Err(why.to_owned()), "{e:?}");
        }
        assert_eq!(m, before);
    }

    // DigitalRust #98: the UML class vocabulary on the checkout fixture.
    #[test]
    fn realization_and_dependency_are_checked_drawn_and_read_back() {
        let m = checkout();
        let none = ("", "", true);
        let refused = [
            (rel("r-x", EdgeKind::Realization, "order", "card", "", none, none, ""), "Order is not an interface"),
            (rel("r-x", EdgeKind::Realization, "method", "method", "", none, none, ""), "PaymentMethod is an interface; an interface extends another, it does not implement it"),
            (rel("r-x", EdgeKind::Realization, "method", "card", "", none, none, ""), "Card already implements PaymentMethod"),
            (rel("r-x", EdgeKind::Dependency, "order", "card", "pays by", none, none, ""), "\"pays by\" is not a valid relation name"),
        ];
        for (r, why) in refused {
            assert_eq!(m.clone().apply(&ClassEdit::Relate { relation: r }), Err(why.to_owned()));
        }
        let mut turned = m.relation("method-card").unwrap().clone();
        turned.kind = EdgeKind::Association;
        assert_eq!(m.clone().apply(&ClassEdit::SetRelation { relation: turned }), Err("realization cannot become another kind of relation".into()));
        assert_eq!(ClassModel::from_text(&m.to_text()), Ok(m.clone()), "interface, realization and dependency survive a reopen");

        let g = m.graph(&BTreeSet::new());
        let titles: Vec<String> = g.edges.iter().map(|e| e.title(&g)).collect();
        assert!(titles.contains(&"Card implements PaymentMethod".to_owned()), "{titles:?}");
        assert!(titles.contains(&"Order charges PaymentMethod".to_owned()), "{titles:?}");
        let method = &g.nodes[g.node_index("method").unwrap()];
        assert_eq!((method.note.as_str(), method.class.as_ref().map(|c| c.is_interface)), ("interface", Some(true)));
        let kinds: BTreeSet<&str> = g.edges.iter().map(|e| e.kind.word()).collect();
        assert_eq!(kinds, LEGEND.iter().map(|(k, _)| k.word()).collect(), "the fixture uses every kind the legend lists");

        let (l, d) = (layout(&g), g.edges.iter().position(|e| e.kind == EdgeKind::Dependency).unwrap());
        let [a, b] = l.edges[d];
        assert!(heads(&g.edges[d], a, b, 7.0)[0].0[0] == b, "a dependency's arrow is at the class used");
        let r = g.edges.iter().position(|e| e.kind == EdgeKind::Realization).unwrap();
        assert!(l.nodes[g.edges[r].from].y < l.nodes[g.edges[r].to].y, "an interface sits above what implements it");
        let s = svg(&g, &l, &labels(&g, &l));
        assert!(s.contains("«interface»") && s.contains(r#"stroke-dasharray="5,4""#) && s.contains(r#"stroke-dasharray="4,3""#));
        assert!(LEGEND.iter().all(|(_, meaning)| s.contains(meaning)), "the legend lists all six");
    }

    #[test]
    fn the_checkout_diagram_has_no_overlap_at_full_zoom() {
        let g = checkout().graph(&BTreeSet::new());
        let l = layout(&g);
        let ls = labels(&g, &l);
        let meets = |a: &crate::Rect, b: &crate::Rect| a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
        for (i, a) in l.nodes.iter().enumerate() {
            for b in &l.nodes[i + 1..] {
                assert!(!meets(a, b), "two classes overlap");
            }
            // Every row fits its box: the size is computed from the longest row.
            assert!(g.nodes[i].class.as_ref().unwrap().size(&g.nodes[i].name).0 <= a.w);
        }
        for (i, x) in ls.iter().enumerate() {
            for n in &l.nodes {
                assert!(!meets(&x.rect, n), "label \"{}\" covers a class", x.text);
            }
            for y in &ls[i + 1..] {
                assert!(!meets(&x.rect, &y.rect), "labels \"{}\" and \"{}\" overlap", x.text, y.text);
            }
        }
        assert!(over_budget(&g).is_empty(), "{:?}", over_budget(&g));
        assert_eq!(over_budget(&order().graph(&BTreeSet::new())), vec!["10 classes, over the 7 a class diagram reads well with; split it by package.".to_owned(), "10 relations, over 8; split the diagram by package.".to_owned()]);
    }

    #[test]
    fn the_er_view_draws_the_same_model_with_keys_cardinality_and_one_root() {
        let m = shop_entities();
        for c in &m.classes {
            for a in &c.attributes {
                assert_eq!(parse_member(&Member::Attribute(a.clone()).uml(), &a.id), Ok(Member::Attribute(a.clone())), "{} reads back", a.name);
            }
        }
        for r in &m.relations {
            assert_eq!(m.check_relation(r, &r.id), Ok(()), "{} is well formed", r.id);
        }
        let (uml, er) = (m.graph(&BTreeSet::new()), m.graph_as(ClassStyle::Er, &BTreeSet::new()));
        // Same items at the same indices: selection, staleness and edits carry over.
        assert_eq!(uml.nodes.iter().map(|n| &n.id).collect::<Vec<_>>(), er.nodes.iter().map(|n| &n.id).collect::<Vec<_>>());
        assert_eq!(uml.edges.iter().map(|e| &e.id).collect::<Vec<_>>(), er.edges.iter().map(|e| &e.id).collect::<Vec<_>>());
        assert_eq!(style_of(&er), ClassStyle::Er);
        assert_eq!(style_of(&uml), ClassStyle::Uml);
        let order = &er.nodes[er.node_index("order").unwrap()];
        let class = order.class.as_ref().unwrap();
        assert_eq!(class.compartments, vec![vec!["# id".to_owned(), "→ customer_id".into(), "placed_at".into(), "status".into()]]);
        assert!(class.focal && class.tag == ROOT, "the order owns its lines: the aggregate root");
        assert_eq!(er.nodes.iter().filter(|n| n.class.as_ref().is_some_and(|c| c.focal)).count(), 1, "one accent");
        // The same role-less associations drawn as UML (as the editor's connect makes them)
        // stay UML associations, labelled with their kind; only the ER style draws links.
        assert_eq!(uml.edges[1].kind, EdgeKind::Association);
        assert!(labels(&uml, &layout(&uml)).iter().any(|x| x.edge == 1 && x.text == "places association"));
        assert!(er.edges.iter().all(|e| crate::heads(e, crate::pt(0.0, 0.0), crate::pt(9.0, 0.0), 7.0).is_empty()), "ER lines have no heads");
        let places = &er.edges[er.edge_index("places").unwrap()];
        let (a, b) = places.ends.as_ref().unwrap();
        assert_eq!((a.multiplicity.as_str(), b.multiplicity.as_str(), a.role.as_str()), ("1", "N", ""));
        let l = layout(&er);
        let ls = labels(&er, &l);
        let meets = |a: &crate::Rect, b: &crate::Rect| a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;
        for (i, a) in l.nodes.iter().enumerate() {
            for b in &l.nodes[i + 1..] {
                assert!(!meets(a, b), "two entities overlap");
            }
        }
        for (i, x) in ls.iter().enumerate() {
            for n in &l.nodes {
                assert!(!meets(&x.rect, n), "label \"{}\" covers an entity", x.text);
            }
            for y in &ls[i + 1..] {
                assert!(!meets(&x.rect, &y.rect), "labels \"{}\" and \"{}\" overlap", x.text, y.text);
            }
        }
        assert!(over_budget(&er).is_empty(), "{:?}", over_budget(&er));
        let s = svg(&er, &l, &ls);
        assert!(s.contains(ROOT) && s.contains("# primary key, → foreign key") && !s.contains("hollow triangle"), "the ER legend, not UML's");
        // Keys survive the text form; a key must name attributes of its ends, and keeps them.
        let text = m.to_text();
        assert_eq!(ClassModel::from_text(&text), Ok(m.clone()));
        let mut bad = m.relations[1].clone();
        bad.keys.1 = "order.nothing".into();
        assert_eq!(m.check_relation(&bad, &bad.id), Err("Order has no attribute order.nothing for the key".into()));
        assert_eq!(m.clone().apply(&ClassEdit::RemoveMember { class: "order".into(), member: "order.customer_id".into() }), Err("the key of places uses it; change that relation first".into()));
    }

    #[test]
    fn the_physical_schema_keeps_sql_types_packages_and_nullability() {
        let m = shop_schema();
        assert_eq!(ClassModel::from_text(&m.to_text()), Ok(m.clone()));
        let total = &m.class("orders").unwrap().attributes[3];
        assert_eq!((total.ty.as_str(), Member::Attribute(total.clone()).uml()), ("numeric(12,2)", "+ total: numeric(12,2)".to_owned()));
        assert!(parse_member("+ total: numeric(12,", "x").is_err() && parse_member("+ f(a: numeric(1)): Integer", "x").is_ok());
        assert_eq!(m.class("invoices").unwrap().package, "billing");
        assert_eq!(parse_member("+ id: uuid {id, wrong}", "x"), Err("\"wrong\" is not a modifier (id, unique or readOnly)".into()));
    }

    #[test]
    fn the_text_form_survives_a_reopen_and_rejects_bad_files() {
        let m = order();
        let text = m.to_text();
        assert_eq!(ClassModel::from_text(&text), Ok(m.clone()));
        assert_eq!(ClassModel::from_text(&text).unwrap().to_text(), text);
        let mut odd = m.clone();
        odd.classes[0].name = "Pa_rty".into();
        odd.relations[5].constraint = "ordered\tby number".into();
        assert_eq!(ClassModel::from_text(&odd.to_text()).map(|r| r.relations[5].constraint.clone()), Ok("ordered\tby number".into()), "escapes round-trip");
        assert!(ClassModel::from_text("hello").is_err());
        let cycle = text.replace("relation\tparty-customer\tinheritance\tparty\tcustomer", "relation\tparty-customer\tinheritance\tcustomer\tcustomer");
        assert_eq!(ClassModel::from_text(&cycle).map(|_| ()), Err("line 35: Customer would inherit from itself".into()));
        assert!(ClassModel::from_text(&text.replace("attribute\tparty.name\t+", "attribute\tparty.name\t?")).is_err());
    }

    #[test]
    fn the_host_answers_refuses_and_goes_stale_and_history_undoes() {
        let mut h = MemoryHost::new(order(), order_rule);
        let mut q = Proposals::default();
        let mut hist = History::default();
        let send = |h: &mut MemoryHost, q: &mut Proposals, hist: &mut History, e: ClassEdit| {
            let s = h.snapshot();
            let id = q.propose(h.model.proposal(e.clone()), &s);
            hist.sent(id, &e, &h.model);
            let a = h.answer(&e, s.revision);
            hist.answered(id, &a);
            q.answer(id, a.clone()).unwrap();
            a
        };
        let bad_type = ClassEdit::SetMember { class: "order".into(), member: member("+ due: Timestamp"), at: None };
        assert_eq!(send(&mut h, &mut q, &mut hist, bad_type), HostAnswer::Refused { reason: "the type Timestamp is not in this host's palette".into() });
        let second_owner = ClassEdit::Relate { relation: rel("r-2", EdgeKind::Composition, "customer", "line", "keeps", ("", "1", true), ("", "0..*", true), "") };
        assert!(matches!(send(&mut h, &mut q, &mut hist, second_owner), HostAnswer::Refused { reason } if reason == "OrderLine is already a part of Order; a part has one owner"));
        let add = ClassEdit::SetMember { class: "order".into(), member: parse_member("+ due: Date", "order.due").unwrap(), at: None };
        assert_eq!(send(&mut h, &mut q, &mut hist, add), HostAnswer::Accepted { revision: Revision(2) });
        assert_eq!(hist.undo.len(), 1, "only the accepted edit is undoable");
        let said: Vec<String> = q.log.iter().map(|e| e.describe()).collect();
        assert_eq!(said[1], "Add attribute + due: Timestamp in Order. Refused: the type Timestamp is not in this host's palette. Nothing changed.");
        assert_eq!(said[5], "Add attribute + due: Date in Order. Committed as revision 2.");
        // A rename made at revision 2 goes stale once someone else changes Order at revision 3.
        let rename = ClassEdit::RenameClass { class: "order".into(), to: "Purchase".into() };
        h.change_elsewhere(&ClassEdit::SetAbstract { class: "order".into(), is_abstract: true }).unwrap();
        assert_eq!(h.answer(&rename, Revision(2)), HostAnswer::Stale { current: Revision(3) });
        assert_eq!(h.answer(&ClassEdit::RenameClass { class: "line".into(), to: "Item".into() }, Revision(2)), HostAnswer::Accepted { revision: Revision(4) }, "an untouched class is fine");
        // Undo removes the attribute again.
        let undo = hist.undo.pop().unwrap();
        assert_eq!(undo, ClassEdit::RemoveMember { class: "order".into(), member: "order.due".into() });
        assert_eq!(h.answer(&undo, h.revision), HostAnswer::Accepted { revision: Revision(5) });
        assert!(h.model.class("order").unwrap().member("order.due").is_none());
    }

    #[test]
    fn filmology_reads_as_classes_with_its_operations() {
        use digitalrust_core::operation::Field;
        let ops = [
            ServerOperation { name: "list_movie".into(), input: vec![], output: OutputType::Entities("Movie") },
            ServerOperation { name: "read_movie_director".into(), input: vec![Field::required("id", FieldType::Id)], output: OutputType::Entity("Director") },
            ServerOperation { name: "update_movie".into(), input: vec![Field::required("id", FieldType::Id), Field::optional("title", FieldType::Text)], output: OutputType::Nothing },
            ServerOperation { name: "create_movie".into(), input: vec![Field::required("poster.fileName", FieldType::Text)], output: OutputType::Id },
        ];
        let m = ClassModel::from_model(&digitalrust_conformance::filmology::MODEL, &ops);
        let g = m.graph(&BTreeSet::new());
        let film = Graph::from_model(&digitalrust_conformance::filmology::MODEL);
        assert_eq!(g.nodes.iter().map(|n| &n.id).collect::<Vec<_>>(), film.nodes.iter().map(|n| &n.id).collect::<Vec<_>>());
        assert_eq!(g.edges.iter().map(|e| (&e.id, e.from, e.to, e.kind)).collect::<Vec<_>>(), film.edges.iter().map(|e| (&e.id, e.from, e.to, e.kind)).collect::<Vec<_>>());
        let movie = m.class("Movie").unwrap();
        let ops: Vec<String> = movie.members().filter(|m| matches!(m, Member::Operation(_))).map(|m| m.uml()).collect();
        assert_eq!(ops, ["+ list_movie(): Movie[*]", "+ read_movie_director(id: Id): Director", "+ update_movie(id: Id, title: String)", "+ create_movie(…): Id"]);
        assert_eq!(ClassModel::from_text(&m.to_text()), Ok(m), "the server's model round-trips too");
    }

    #[test]
    fn svg_export_is_deterministic_and_complete() {
        let g = order().graph(&BTreeSet::new());
        let l = layout(&g);
        let ls = labels(&g, &l);
        let s = svg(&g, &l, &ls);
        assert_eq!(s, svg(&g, &l, &ls));
        assert!(s.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\"") && s.ends_with("</svg>\n"));
        assert_eq!(s.matches("<g>").count(), 10);
        assert!(s.contains(">«abstract»<") && s.contains(">+ cancel(reason: String): Boolean<") && s.contains(">contains {ordered} composition<"));
        assert_eq!(s.matches("<polygon").count(), 4 + 2 + 2 + 1 + 5, "four triangles, two filled and two hollow diamonds, one arrow, and the legend's five heads");
        assert!(!s.contains("<OrderStatus"), "text is escaped");
    }

    #[test]
    fn a_hundred_classes_lay_out_deterministically() {
        let m = stress_classes(100, 7);
        assert_eq!(ClassModel::from_text(&m.to_text()).as_ref(), Ok(&m), "well-formed: no inheritance cycle");
        let g = m.graph(&BTreeSet::new());
        let t = std::time::Instant::now();
        let l = layout(&g);
        eprintln!("100 classes: layout {:?}", t.elapsed());
        assert_eq!(crate::fixtures::canonical_layout(&l), crate::fixtures::canonical_layout(&layout(&g)));
        assert_eq!((g.nodes.len(), g.edges.len()), (100, 150));
    }
}
