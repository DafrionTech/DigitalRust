//! DUK on Rune: renders view descriptors as the List Report and the Object Page (DUK §4), with the
//! request boundary's distinct states. Views only emit gestures to their governing controller
//! through [`State::gesture`]; nothing Rune-native crosses into the controller contracts.

use crate::app::{KINDS, Kind, PAGE_ACTIONS, State, kind_of_client, kind_of_type};
use crate::transport::{label, related, show};
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::transport::{Record, Refused};
use digitalrust_client_core::view::{Component, Source, ViewDescriptor, ViewKind, Widget};
use digitalrust_client_runtime::{Ending, Status};
use digitalrust_core::entity::Kind as RelKind;
use digitalrust_core::id::Id;
use rune::{Color, Cx, El, LiveRegion, ScrollSpec, TextEdit, TextStyle, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Card, Cell, Kit, PaletteSeed, Spinner, Table, TableColumn, TableState, TextInput};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// The app state plus what only Rune needs: the read-only inputs' text and the list's table.
pub struct Ui {
    pub app: State,
    pub fields: BTreeMap<&'static str, TextEdit>,
    pub table: TableState,
}

impl Ui {
    pub fn new(app: State) -> Self {
        let mut ui = Ui { app, fields: BTreeMap::new(), table: TableState::new().key("list") };
        ui.sync();
        ui
    }

    /// Keeps each read-only input's text equal to the server's value; true when one changed.
    pub(crate) fn sync(&mut self) -> bool {
        let shown = self.app.shown_values();
        let stale = self.fields.len() != shown.len() || shown.iter().any(|(k, v)| self.fields.get(k).is_none_or(|e| e.text.as_str() != v));
        if stale {
            self.fields = shown.into_iter().map(|(k, v)| (k, TextEdit::new(v))).collect();
        }
        stale
    }
}

/// Delivers due answers before input routes, and wakes for the next one.
pub fn poll(s: &mut Ui, now: f64, tx: &mut Tx) -> bool {
    let delivered = s.app.deliver(now);
    let changed = s.sync();
    if let Some(due) = s.app.next_due() {
        tx.wake_at(due);
    }
    delivered || changed
}

/// DUK §5 "Dafrion": surface #111827, accent #A78BFA.
pub fn dafrion() -> Kit {
    let c = |h| rune::color::hex(h).expect("valid hex");
    let (bg, accent) = (c("#111827"), c("#A78BFA"));
    let mut k = Kit::from_palette(PaletteSeed { bg, fg: c("#F3F4F6"), accent });
    // rune-kit paints its primary (Contrast) button in the foreground colour, so Phase 0's Save
    // showed no accent. Primary actions carry the accent, with surface-coloured ink (6.2:1).
    k.c.bg_contrast = accent;
    k.c.text_contrast = bg;
    k.c.icon_contrast = bg;
    k
}

const PRIMARY: ButtonVariant = ButtonVariant::Contrast;

pub fn view(s: &Ui, _: &mut Cx<Ui>) -> El {
    let k = &dafrion();
    let at = s.app.location();
    let main = match at.view {
        ViewKind::List => list_report(s, k),
        _ => object_page(s, k),
    };
    let body = col()
        .key("shell")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .child(header(s, k))
        .child(col().key("main").w_full().grow(1.0).shrink().padding(20.0).gap(14.0).scroll(ScrollSpec { stick_bottom: false }).child(main))
        .child(status_bar(s, k));
    rune_kit::root(body, [])
}

fn heading(t: impl Into<String>, k: &Kit) -> El {
    text(t).font(TextStyle::new(20.0, 600.0)).color(k.c.text_strong).role("heading")
}

fn header(s: &Ui, k: &Kit) -> El {
    let here = s.app.location();
    let mut bar = row().key("nav").w_full().gap(6.0).padding(10.0).center_y().fill(k.c.layer_01).child(
        Button::new("Back")
            .variant(ButtonVariant::Outline)
            // shortcut: the runtime cannot say whether Back has somewhere to go (gap), so it is
            // always offered and does nothing on the first view.
            .on_press(|s: &mut Ui| s.app.back())
            .build(k)
            .press_on_return(),
    );
    bar = bar.child(text("Filmology").font(k.ty.body_medium).color(k.c.text_strong).px(10.0));
    // The shell's navigation raises "list" on the controller that governs each list.
    for kind in &KINDS {
        let current = here.view == ViewKind::List && here.controller == kind.client;
        let b = Button::new(kind.plural)
            .variant(if current { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(|s: &mut Ui| s.app.gesture(kind.client, Gesture::Choose { action: "list", entity: None }))
            .build(k)
            .press_on_return();
        bar = bar.child(b);
    }
    bar
}

fn status_bar(s: &Ui, k: &Kit) -> El {
    let n = s.app.client.pending().len();
    let msg = if n == 0 { "Server: in-process Filmology. No request in flight.".to_owned() } else { format!("Server: in-process Filmology. {n} request(s) in flight.") };
    row().key("status").w_full().px(14.0).py(6.0).fill(k.c.layer_01).child(text(msg).font(k.ty.small).color(k.c.text_weak).live_region(LiveRegion::Polite))
}

/// RequestBoundary (DUK §3): pending, not found, refusal and failure each with its own look and words.
fn boundary(status: Status<'_>, what: &str, have_data: bool, k: &Kit) -> Option<El> {
    let panel = |key: &str, title: String, detail: String, tone: Color, live: LiveRegion| {
        col()
            .key(key)
            .w_full()
            .gap(4.0)
            .padding(14.0)
            .radius(8.0)
            .fill(k.c.layer_02)
            .border(1.5, tone)
            .live_region(live)
            .child(text(title).font(k.ty.body_medium).color(tone))
            .child(text(detail).color(k.c.text_weak).wrap())
    };
    match status {
        Status::Idle | Status::Ended(Ending::Found) => None,
        Status::Pending => {
            // With data on screen the request may be an action, not a reread: don't say what loads.
            let title = if have_data { "Waiting for the server…".to_owned() } else { format!("Loading {what}…") };
            Some(
                row()
                    .key("pending")
                    .gap(10.0)
                    .center_y()
                    .padding(14.0)
                    .radius(8.0)
                    .fill(k.c.layer_02)
                    .border(1.0, k.c.info.fg)
                    .busy(true)
                    .live_region(LiveRegion::Polite)
                    .child(Spinner::new().build(k))
                    .child(col().gap(2.0).child(text(title).font(k.ty.body_medium).color(k.c.info.fg)).child(text("The request is in flight. You can keep working.").color(k.c.text_weak))),
            )
        }
        Status::Ended(Ending::NotFound) => Some(panel("not-found", "Not found".into(), format!("The server has no such {what}."), k.c.text_muted, LiveRegion::Polite)),
        Status::Ended(Ending::Refused(r)) => {
            let (title, detail) = match r {
                Refused::NotAllowed => ("Not allowed".to_owned(), "The server does not allow you this operation.".to_owned()),
                Refused::UnknownOperation => ("Unknown operation".to_owned(), "The server does not offer this operation.".to_owned()),
                Refused::InvalidInput(invalid) => ("Invalid input".to_owned(), format!("Refused by the check: {}.", invalid.message)),
            };
            Some(panel("refused", title, detail, k.c.warning.fg, LiveRegion::Assertive))
        }
        Status::Ended(Ending::Failed) => Some(panel(
            "failure",
            "Failure".into(),
            format!("The request for {what} failed on the server. This is not an empty result; nothing is known about the data."),
            k.c.danger.fg,
            LiveRegion::Assertive,
        )),
    }
}

/// The value an entity is shown by in a list: its label, never its identifier.
fn list_columns(v: &ViewDescriptor) -> Vec<(String, String)> {
    let model = &digitalrust_conformance::filmology::MODEL;
    let label_value = crate::transport::LABELS.iter().find(|n| v.widget(n).is_some()).copied().unwrap_or("name");
    let mut cols = vec![(label_value.to_owned(), label_value.to_owned())];
    let mut covered = Vec::new();
    for w in &v.widgets {
        if let Source::ValueReference(r) = w.source {
            cols.push((w.name.to_owned(), w.name.to_owned()));
            covered.push(r.role);
        }
    }
    // A to-one aggregation shows its label, unless a value reference already does.
    for side in model.sides(v.entity_type) {
        if side.far.navigable && side.far.max == Some(1) && side.relationship.kind == RelKind::Aggregation && !covered.contains(&side.far.role) {
            cols.push((format!("@{}", side.far.role), side.far.role.to_owned()));
        }
    }
    cols
}

fn cell_text(record: &Record, column: &str) -> String {
    match column.strip_prefix('@') {
        Some(role) => related(record, role).unwrap_or_default().into_iter().map(|(_, l)| l).collect::<Vec<_>>().join(", "),
        None => record.values.get(column).map(show).unwrap_or_default(),
    }
}

fn list_ids(s: &Ui) -> &[Id] {
    s.app.client.list(s.app.location()).map_or(&[], |l| l.data.as_slice())
}

fn list_report(s: &Ui, k: &Kit) -> El {
    let v = s.app.view();
    let kind = kind_of_client(v.controller);
    let at = s.app.location();
    let list = s.app.client.list(at);
    let mut page = col().key("list-report").w_full().gap(14.0).child(heading(kind.plural, k));
    if let Some(b) = boundary(s.app.client.status(at), &kind.plural.to_lowercase(), list.is_some(), k) {
        page = page.child(b);
    }
    let Some(list) = list else { return page };
    if list.data.is_empty() {
        return page.child(
            col().key("empty").padding(14.0).radius(8.0).fill(k.c.layer_02).child(text(format!("No {} on the server.", kind.plural.to_lowercase())).color(k.c.text_strong)).child(
                text("The server answered with an empty list.").color(k.c.text_weak),
            ),
        );
    }
    let cols = list_columns(v);
    let controller = v.controller;
    let open = kind.open;
    let mut table = Table::new(|s: &Ui| &s.table, |s: &mut Ui| &mut s.table, |s: &Ui| list_ids(s).len(), |s: &Ui, i| Cow::Borrowed(list_ids(s)[i].as_str()))
        .name(kind.plural)
        .on_open(move |s: &mut Ui, id: &str, _: &mut Tx| s.app.gesture(controller, Gesture::Choose { action: open, entity: Some(Id::from_text(id)) }));
    for (i, (id, title)) in cols.iter().enumerate() {
        let c = TableColumn::new(id.clone(), title.clone());
        table = table.column(if i == 0 { c.flex(1.0) } else { c.width(170.0) });
    }
    let table = table.cell(|s: &Ui, i, column| {
        let text = s.app.client.entity(&list_ids(s)[i]).map(|r| cell_text(&r.data, column)).unwrap_or_default();
        if text.is_empty() { Cell::text("none").muted() } else { Cell::text(text) }
    });
    let rows = list.data.len() as f32;
    page.child(table.build(s, k).h(40.0 + 34.0 * rows.min(12.0))).child(text("Arrow keys move, Return opens.").font(k.ty.small).color(k.c.text_weak))
}

fn object_page(s: &Ui, k: &Kit) -> El {
    let v = s.app.view();
    let kind = kind_of_client(v.controller);
    let at = s.app.location();
    let record = at.entity.as_ref().and_then(|id| s.app.client.entity(id));
    let what = kind.ty.to_lowercase();
    let mut page = col().key("object-page").w_full().gap(14.0);
    let banner = boundary(s.app.client.status(at), &what, record.is_some(), k);
    let Some(record) = record else {
        // Nothing arrived: no title, no empty fields, only what the boundary says.
        return page.child(heading(kind.ty, k)).children(banner);
    };
    let record = &record.data;
    page = page.child(
        col().gap(2.0).child(heading(label(&record.values).unwrap_or_else(|| format!("Unnamed {what}")), k)).child(text(kind.ty).font(k.ty.small).color(k.c.text_weak)),
    );
    page = page.children(banner);
    page = page.child(actions(s, v, record, k));
    let props = v.widgets.iter().filter(|w| !matches!(w.source, Source::Role(_))).map(|w| property(s, w, k));
    let roles = v.widgets.iter().filter(|w| matches!(w.source, Source::Role(_))).map(|w| relationship(v.controller, w, record, k));
    page.child(
        row()
            .w_full()
            .gap(16.0)
            .align_y(rune::Align::Start)
            .child(Card::new().title("Properties", None).child(col().gap(6.0).children(props)).build(k).grow(1.0).shrink())
            .child(col().key("relationships").w(360.0).gap(12.0).children(roles)),
    )
}

/// PermissionGuard: an action is offered only when the server allowed it (unknown fails closed).
fn actions(s: &Ui, v: &ViewDescriptor, record: &Record, k: &Kit) -> El {
    let mut bar = row().key("actions").gap(8.0);
    for (controller, action, title) in PAGE_ACTIONS {
        if controller != v.controller || !s.app.client.permission(controller, action).offered() {
            continue;
        }
        let id = record.id.clone();
        bar = bar.child(
            Button::new(title)
                .variant(PRIMARY)
                .on_press(move |s: &mut Ui| s.app.gesture(controller, Gesture::Choose { action, entity: Some(id.clone()) }))
                .build(k)
                .press_on_return(),
        );
    }
    bar
}

/// ReadOnlyField / ValueReferenceWidget: shown, focusable, never editable.
fn property(s: &Ui, w: &Widget, k: &Kit) -> El {
    let name = w.name;
    let what = match w.component {
        Component::ValueReference => "value reference, read-only",
        Component::ReadOnlyField => "read-only",
        Component::IntegerField => "whole number",
        _ => "text",
    };
    let edit = s.fields.get(name).cloned().unwrap_or_default();
    let input = TextInput::new(&edit)
        .label(name)
        .description(what)
        .placeholder("empty")
        // Detail views never edit (ViewDescriptor says editable: false); read-only fields never do.
        .read_only(!w.editable)
        .width(None)
        .on_edit(move |s: &mut Ui| s.fields.entry(name).or_default())
        .build(k);
    row().gap(10.0).center_y().child(col().w(150.0).child(text(name).color(k.c.text_strong)).child(text(what).font(k.ty.small).color(k.c.text_weak))).child(input.grow(1.0))
}

/// RelationshipPanel: one panel per role, under its role name, even between the same two types.
fn relationship(controller: &'static str, w: &Widget, record: &Record, k: &Kit) -> El {
    let Source::Role(side) = w.source else { unreachable!("only role widgets") };
    let far = side.far;
    let many = match (far.min, far.max) {
        (1, Some(1)) => "exactly one".to_owned(),
        (0, Some(1)) => "at most one".to_owned(),
        (0, None) => "any number".to_owned(),
        (min, Some(max)) => format!("{min} to {max}"),
        (min, None) => format!("at least {min}"),
    };
    let kind = format!("{:?} · {} · {many}", side.relationship.kind, far.entity_type);
    let target: Option<&'static Kind> = kind_of_type(far.entity_type);
    let items: Vec<El> = match related(record, w.name) {
        None => vec![text("Not in the server's answer.").color(k.c.text_weak)],
        Some(list) if list.is_empty() => vec![text("None").color(k.c.text_weak)],
        Some(list) => list
            .into_iter()
            .map(|(id, l)| match target {
                // The far type has views: opening it is a gesture on this view's controller.
                Some(t) => Button::new(l.clone())
                    .variant(ButtonVariant::Outline)
                    .help(format!("Open {} {l}", t.ty.to_lowercase()))
                    .on_press(move |s: &mut Ui| s.app.open(controller, t, id.clone()))
                    .build(k)
                    .press_on_return(),
                // No public operation (Poster): shown inside this entity only.
                None => text(l).color(k.c.text_strong),
            })
            .collect(),
    };
    Card::new().title(w.name, None).description(kind).child(row().gap(6.0).flex_wrap().children(items)).build(k).key(format!("role-{}", w.name)).w_full()
}
