//! DUK on Rune: renders view descriptors as the List Report, the Object Page, the Edit Form and
//! the create operation's parameter form (DUK §4), with the request boundary's distinct states. Views only emit gestures to their governing controller
//! through [`State::gesture`]; nothing Rune-native crosses into the controller contracts.

use crate::app::{FormField, Kind, Offer, Pick, State, editor_words, is_change};
use crate::description::{AppDescription, Display, Editor, Hint};
use crate::transport::{related, show};
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::transport::{Record, Refused};
use digitalrust_client_core::view::{Component, Source, ViewDescriptor, ViewKind, Widget};
use digitalrust_core::operation::FieldType;
use digitalrust_client_runtime::{Ending, Reachability, Status};
use digitalrust_core::entity::Kind as RelKind;
use digitalrust_core::id::Id;
use rune::{Color, Cx, El, Link, LiveRegion, ScrollSpec, TextEdit, TextStyle, Tx, col, row, text};
use rune_kit::{Button, ButtonVariant, Card, Cell, Dialog, FieldMetrics, Kit, PaletteFocus, PaletteSeed, Select, SelectAppearance, Spinner, Table, TableColumn, TableState, TextArea, TextInput};
use dionysus_theme::{Density, Look, Motion};
use std::borrow::Cow;
use std::ops::Deref;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// The app state plus what only Rune needs: the inputs' text and the list's table.
pub struct Ui {
    pub app: State,
    pub fields: BTreeMap<String, TextEdit>,
    pub table: TableState,
    /// Where `fields` were filled: a form's text is the person's from then on.
    filled_at: Option<digitalrust_client_runtime::Location>,
    /// How it is painted (DUK §5). Not in `app`: no controller, descriptor or gesture sees it.
    pub look: Look,
    /// The gallery's current entry in [`crate::SCENES`]; `None` outside the gallery.
    pub gallery: Option<usize>,
    /// The model diagram's view state: the class editor's camera, selection, pins and list (DUK §8).
    pub diagram: crate::diagram::Diagram,
    /// The form input whose choice list is open.
    pub open_select: Option<String>,
}

impl Ui {
    pub fn new(app: State) -> Self {
        let diagram = crate::diagram::new(app.desc, &app.operations);
        let mut ui = Ui { app, fields: BTreeMap::new(), table: TableState::new().key("list"), filled_at: None, look: Look::default(), gallery: None, diagram, open_select: None };
        ui.sync();
        ui
    }

    /// A new client in place of this one, painted the same way.
    pub fn reset(&mut self, app: State) {
        let (look, gallery) = (self.look, self.gallery);
        *self = Ui { look, gallery, ..Ui::new(app) };
    }

    /// The gallery shows entry `i` of [`crate::SCENES`] on a freshly seeded server.
    pub fn show_scene(&mut self, i: usize) {
        let i = i % crate::SCENES.len();
        self.reset(State::new(crate::transport::InProcess::seeded()));
        self.gallery = Some(i);
        (crate::SCENES[i].1)(self);
    }

    /// The application the client shows: the description is data, read without the controllers.
    pub fn desc(&self) -> &'static AppDescription {
        self.app.desc
    }

    /// Types `text` into the form's input `name`, as the keyboard does.
    pub fn type_text(&mut self, name: &str, text: &str) {
        self.fields.insert(name.to_owned(), TextEdit::new(text));
        self.app.set_text(name, text);
    }

    /// Keeps each input's text equal to the server's value, or in a form to what was typed (its
    /// draft) once filled; true when one changed.
    pub(crate) fn sync(&mut self) -> bool {
        let shown = self.app.shown_values();
        let at = self.app.location();
        let here = self.filled_at.as_ref() == Some(at);
        let other = self.fields.len() != shown.len() || shown.keys().any(|k| !self.fields.contains_key(k));
        let differs = shown.iter().any(|(k, v)| self.fields.get(k).is_none_or(|e| e.text.as_str() != v));
        let stale = other || (!here && !shown.is_empty()) || (differs && !(here && at.view == ViewKind::Edit));
        if stale {
            self.filled_at = (!shown.is_empty()).then(|| at.clone());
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

/// A [`Look`] mapped onto rune-kit's token schema (`Kit`), with what the kit has no slot for.
pub struct Skin {
    pub kit: Kit,
    pub look: Look,
    pub motion: Motion,
    /// StaleDataIndicator's colour; rune-kit has no "stale" state.
    pub stale: Color,
}

impl Deref for Skin {
    type Target = Kit;
    fn deref(&self) -> &Kit {
        &self.kit
    }
}

impl Skin {
    pub fn new(look: Look) -> Skin {
        let stale = hex(look.palette().stale);
        Skin { kit: kit(&look), look, motion: look.motion(), stale }
    }

    /// A gap or padding at the look's density.
    pub fn s(&self, points: f32) -> f32 {
        self.look.density.space(points)
    }
}

fn hex(h: &str) -> Color {
    rune::color::hex(h).expect("theme colours are #RRGGBB")
}

/// The DUK tokens on rune-kit's schema (the mapping table is in EVIDENCE.md).
pub fn kit(look: &Look) -> Kit {
    let (p, g, m) = (look.palette(), look.theme.geometry(), look.motion());
    let (bg, accent, on_accent, border) = (hex(p.surface), hex(p.accent), hex(p.on_accent), hex(p.border));
    let mut k = Kit::from_palette_focus(PaletteSeed { bg, fg: hex(p.foreground), accent }, PaletteFocus::Custom(hex(p.focus)));
    // rune-kit paints its primary (Contrast) button in the foreground colour, so Phase 0's Save
    // showed no accent. Primary actions carry the accent, with the theme's ink on it.
    k.c.bg_contrast = accent;
    k.c.bg_accent = accent;
    k.c.text_contrast = on_accent;
    k.c.icon_contrast = on_accent;
    // Edges that identify a control; the kit's default is the foreground at low alpha (< 3:1).
    // A text input's edge is its elevation ring, which is painted in `border_base`.
    k.c.border_base = border;
    k.c.border_weak = border;
    k.c.border_strong = border;
    k.c.border_muted = border;
    k.c.std_border = border;
    // rune-kit floors secondary text at 4.5:1 on the surface only, not on its tinted layers.
    k.c.text_weak = hex(p.muted);
    k.c.text_muted = hex(p.muted);
    // A text input's placeholder ("empty" on a value the server left empty) is `text_faint`.
    k.c.text_faint = hex(p.muted);
    k.c.success.fg = hex(p.success);
    k.c.warning.fg = hex(p.warning);
    k.c.danger.fg = hex(p.failure);
    k.c.info.fg = hex(p.pending);
    k.radius.md = g.radius;
    k.radius.sm = (g.radius * 0.75).round();
    // Text fields default to a 1 pt ring inside the edge; DUK's focus is a 2 pt ring outside it.
    k.metrics.field = Some(FieldMetrics { radius: g.radius, focus_width: g.focus_width, focus_offset: g.focus_offset, ..FieldMetrics::kit(&k) });
    // A field's edge is the kit's hairline ring (0.5 pt spread). R3AKT asks for 2 pt field borders
    // (§5), so its rings spread to the theme's border width; 1 pt themes keep the kit's hairline.
    if g.border_width > 1.0 {
        let input: Vec<rune::Shadow> = k.elevation.input().iter().map(|s| if s.blur == 0.0 { rune::Shadow { spread: g.border_width, ..*s } } else { *s }).collect();
        k.elevation = k.elevation.clone().with_input(input);
    }
    let spring = |seconds: f32| if seconds > 0.0 { rune::Spring::new(seconds, 0.0) } else { rune::Spring::NONE };
    k.motion.control = spring(m.control);
    k.motion.overlay = spring(m.overlay);
    k.motion.disclosure = spring(m.overlay);
    k
}

pub(crate) const PRIMARY: ButtonVariant = ButtonVariant::Contrast;

pub fn view(s: &Ui, cx: &mut Cx<Ui>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    // Under either preference travel jumps; rune-kit's own controls follow this.
    cx.reduced_motion(look.motion.reduced || look.motion.energy_saving);
    let at = s.app.location();
    let mut layer = Vec::new();
    let main = match at.view {
        ViewKind::List => list_report(s, k),
        ViewKind::Detail => object_page(s, k),
        ViewKind::Edit => form(s, k, &mut layer),
        ViewKind::Diagram => crate::diagram::page(s, k),
    };
    let body = col()
        .key("shell")
        .w_full()
        .h_full()
        .fill(k.c.bg_base)
        .children(s.gallery.map(|i| gallery_bar(s, i, k)))
        .child(header(s, k))
        .child(col().key("main").w_full().grow(1.0).shrink().padding(k.s(20.0)).gap(k.s(14.0)).scroll(ScrollSpec { stick_bottom: false }).child(main))
        .child(status_bar(s, k));
    delete_dialog(s, k, &mut layer);
    rune_kit::root(body, layer)
}

/// `dionysus-gallery`'s bar: steps through the reference states and changes the look at run
/// time. Only `Ui::look` changes for a look; the client and its controllers stay as they are.
fn gallery_bar(s: &Ui, i: usize, k: &Skin) -> El {
    let n = crate::SCENES.len();
    let b = |label: String, f: fn(&mut Ui)| Button::new(label).variant(ButtonVariant::Outline).on_press(f).build(k).press_on_return();
    let flag = |on: bool| if on { "on" } else { "off" };
    let look = s.look;
    row()
        .key("gallery")
        .w_full()
        .flex_wrap()
        .gap(k.s(6.0))
        .padding(k.s(8.0))
        .center_y()
        .fill(k.c.layer_02)
        .child(text(format!("Gallery {}/{n}: {}", i + 1, crate::SCENES[i].0)).font(k.ty.body_medium).color(k.c.text_strong))
        .child(b("Previous state".into(), |s| s.show_scene(s.gallery.unwrap_or(0) + crate::SCENES.len() - 1)))
        .child(b("Next state".into(), |s| s.show_scene(s.gallery.unwrap_or(0) + 1)))
        .child(b(format!("Theme: {}", look.name()), |s| s.look = s.look.next()))
        .child(b(format!("Dense: {}", flag(look.density == Density::Dense)), |s| {
            s.look.density = if s.look.density == Density::Dense { Density::Regular } else { Density::Dense }
        }))
        .child(b(format!("Reduced motion: {}", flag(look.motion.reduced)), |s| s.look.motion.reduced ^= true))
        .child(b(format!("Energy saving: {}", flag(look.motion.energy_saving)), |s| s.look.motion.energy_saving ^= true))
}

pub fn heading(t: impl Into<String>, k: &Skin) -> El {
    text(t).font(TextStyle::new(20.0, 600.0)).color(k.c.text_strong).role("heading")
}

fn header(s: &Ui, k: &Skin) -> El {
    let here = s.app.location();
    let mut bar = row().key("nav").w_full().flex_wrap().gap(k.s(6.0)).padding(k.s(10.0)).center_y().fill(k.c.layer_01).child(
        Button::new("Back")
            .variant(ButtonVariant::Outline)
            .disabled(!s.app.client.can_go_back())
            .on_press(|s: &mut Ui| s.app.back())
            .build(k)
            .press_on_return(),
    );
    let desc = s.app.desc;
    bar = bar.child(text(desc.title).font(k.ty.body_medium).color(k.c.text_strong).px(k.s(10.0)));
    // The shell's navigation raises "list" on the controller that governs each list.
    for kind in &desc.kinds {
        let current = here.view == ViewKind::List && here.controller == kind.client;
        let b = Button::new(kind.plural)
            .variant(if current { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .on_press(|s: &mut Ui| s.app.gesture(kind.client, Gesture::Choose { action: "list", entity: None }))
            .build(k)
            .press_on_return();
        bar = bar.child(b);
    }
    let on_diagram = here.view == ViewKind::Diagram;
    bar.child(
        Button::new("Model")
            .variant(if on_diagram { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
            .help("The model diagram: entity types and relationships")
            .on_press(|s: &mut Ui| s.app.gesture(crate::app::DIAGRAM, Gesture::Choose { action: "show", entity: None }))
            .build(k)
            .press_on_return(),
    )
}

fn status_bar(s: &Ui, k: &Skin) -> El {
    let n = s.app.client.pending().len();
    let title = s.app.desc.title;
    let server = s.app.remote.as_ref().map_or_else(|| format!("in-process {title}"), |r| format!("{title} over HTTP at {}", r.address));
    let mut msg = if n == 0 { format!("Server: {server}. No request in flight.") } else { format!("Server: {server}. {n} request(s) in flight.") };
    if let Reachability::Unreachable { since } = s.app.client.reachability() {
        msg = format!("Server: {server}. Out of reach since {}. Earlier data is marked with its time. {n} request(s) waiting for an answer.", clock(since));
    }
    row().key("status").w_full().px(k.s(14.0)).py(k.s(6.0)).fill(k.c.layer_01).child(text(msg).font(k.ty.small).color(k.c.text_weak).live_region(LiveRegion::Polite))
}

/// RequestBoundary (DUK §3): pending, not found, refusal and failure each with its own look and words.
fn boundary(status: Status<'_>, what: &str, have_data: bool, k: &Skin) -> Option<El> {
    let panel = |key: &str, title: String, detail: String, tone: Color, live: LiveRegion| {
        col()
            .key(key)
            .w_full()
            .gap(k.s(4.0))
            .padding(k.s(14.0))
            .radius(k.radius.md)
            .fill(k.c.layer_02)
            .border(1.5, tone)
            .live_region(live)
            .child(text(title).font(k.ty.body_medium).color(tone))
            .child(text(detail).color(k.c.text_weak).wrap())
    };
    match status {
        Status::Idle | Status::Ended(Ending::Found) => None,
        Status::Pending(p) if p.lost => Some(panel(
            "lost",
            "Waiting for the server's answer".into(),
            "No answer arrived: the server is out of reach. The change is not known to be done, and it is not sent again.".into(),
            k.c.info.fg,
            LiveRegion::Polite,
        )),
        Status::Pending(p) => {
            let title = if is_change(p.call.operation.method) {
                "Sending the change…".to_owned()
            } else if have_data {
                "Waiting for the server…".to_owned()
            } else {
                format!("Loading {what}…")
            };
            Some(
                row()
                    .key("pending")
                    .gap(k.s(10.0))
                    .center_y()
                    .padding(k.s(14.0))
                    .radius(k.radius.md)
                    .fill(k.c.layer_02)
                    .border(1.0, k.c.info.fg)
                    .busy(true)
                    .live_region(LiveRegion::Polite)
                    .children(k.motion.continuous.then(|| Spinner::new().build(k)))
                    .child(col().gap(k.s(2.0)).child(text(title).font(k.ty.body_medium).color(k.c.info.fg)).child(text("The request is in flight. You can keep working.").color(k.c.text_weak))),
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

/// A time as the person reads it: hours, minutes and seconds, UTC.
// shortcut: UTC, no date and no locale; use the person's time zone once the client has a locale.
fn clock(t: SystemTime) -> String {
    let s = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) % 86_400;
    format!("{:02}:{:02}:{:02} UTC", s / 3600, s / 60 % 60, s % 60)
}

/// Data from an earlier answer is never shown as current (Dionysus 4.3): it says when it was
/// received. With nothing received and the server out of reach, it says that instead.
fn earlier(s: &Ui, snapshot: Option<(SystemTime, bool)>, k: &Skin) -> Option<El> {
    let since = match s.app.client.reachability() {
        Reachability::Unreachable { since } => Some(since),
        Reachability::Reachable => None,
    };
    let (key, title, detail) = match (snapshot, since) {
        (Some((received, true)), Some(since)) => ("earlier", format!("Earlier data, received at {}", clock(received)), format!("The server is out of reach since {}. This is what it last sent; it may have changed since.", clock(since))),
        (Some((received, true)), None) => ("earlier", format!("Earlier data, received at {}", clock(received)), "Not read again since the server was out of reach; it may have changed since.".to_owned()),
        (None, Some(since)) => ("out-of-reach", "Out of reach".to_owned(), format!("The server is out of reach since {}. Nothing was received for this view.", clock(since))),
        _ => return None,
    };
    Some(
        col()
            .key(key)
            .w_full()
            .gap(k.s(4.0))
            .padding(k.s(14.0))
            .radius(k.radius.md)
            .fill(k.c.layer_02)
            .border(1.5, k.stale)
            .live_region(LiveRegion::Polite)
            .child(text(title).font(k.ty.body_medium).color(k.stale))
            .child(text(detail).color(k.c.text_weak).wrap()),
    )
}

/// The value an entity is shown by in a list: its label, never its identifier.
fn list_columns(desc: &AppDescription, v: &ViewDescriptor) -> Vec<(String, String)> {
    let model = desc.model;
    let label_value = desc.label_attribute(v.entity_type).filter(|n| v.widget(n).is_some()).unwrap_or("name");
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

fn list_report(s: &Ui, k: &Skin) -> El {
    let v = s.app.view();
    let kind = s.app.desc.kind_of_client(v.controller);
    let at = s.app.location();
    let list = s.app.client.list(at);
    let mut top = row().w_full().gap(k.s(12.0)).center_y().child(heading(kind.plural, k).grow(1.0));
    if s.app.client.permission(kind.client, "create").offered() {
        let client = kind.client;
        top = top.child(
            Button::new(format!("Add {}", kind.ty.to_lowercase()))
                .variant(PRIMARY)
                .on_press(move |s: &mut Ui| s.app.gesture(client, Gesture::Choose { action: "add", entity: None }))
                .build(k)
                .press_on_return(),
        );
    }
    let mut page = col().key("list-report").w_full().gap(k.s(14.0)).child(top);
    page = page.children(earlier(s, list.map(|l| (l.received, l.earlier)), k));
    if let Some(b) = boundary(s.app.client.status(at), &kind.plural.to_lowercase(), list.is_some(), k) {
        page = page.child(b);
    }
    let Some(list) = list else { return page };
    if list.data.is_empty() {
        return page.child(
            col().key("empty").padding(k.s(14.0)).radius(k.radius.md).fill(k.c.layer_02).child(text(format!("No {} on the server.", kind.plural.to_lowercase())).color(k.c.text_strong)).child(
                text("The server answered with an empty list.").color(k.c.text_weak),
            ),
        );
    }
    let cols = list_columns(s.app.desc, v);
    let controller = v.controller;
    let open = kind.open;
    let mut table = Table::new(|s: &Ui| &s.table, |s: &mut Ui| &mut s.table, |s: &Ui| list_ids(s).len(), |s: &Ui, i| Cow::Borrowed(list_ids(s)[i].as_str()))
        .name(kind.plural)
        .on_open(move |s: &mut Ui, id: &str, _: &mut Tx| s.app.gesture(controller, Gesture::Choose { action: open, entity: Some(Id::from_text(id)) }));
    for (i, (id, title)) in cols.iter().enumerate() {
        let c = TableColumn::new(id.clone(), title.clone());
        // Shares, not fixed widths, so a narrow window keeps every column readable.
        table = table.column(c.flex(if i == 0 { 1.5 } else { 1.0 }));
    }
    let table = table.cell(|s: &Ui, i, column| {
        let text = s.app.client.entity(&list_ids(s)[i]).map(|r| cell_text(&r.data, column)).unwrap_or_default();
        if text.is_empty() { Cell::text("none").muted() } else { Cell::text(text) }
    });
    let rows = list.data.len() as f32;
    page.child(table.build(s, k).h(40.0 + 34.0 * rows.min(12.0))).child(text("Arrow keys move, Return opens.").font(k.ty.small).color(k.c.text_weak))
}

fn object_page(s: &Ui, k: &Skin) -> El {
    let v = s.app.view();
    let desc = s.app.desc;
    let kind = desc.kind_of_client(v.controller);
    let at = s.app.location();
    let record = at.entity.as_ref().and_then(|id| s.app.client.entity(id));
    let what = kind.ty.to_lowercase();
    let mut page = col().key("object-page").w_full().gap(k.s(14.0));
    let banner = boundary(s.app.client.status(at), &what, record.is_some(), k);
    let stale = earlier(s, record.map(|r| (r.received, r.earlier)), k);
    let Some(record) = record else {
        // Nothing arrived: no title, no empty fields, only what the boundary says.
        return page.child(heading(kind.ty, k)).children(stale).children(banner);
    };
    let record = &record.data;
    page = page.child(
        col().gap(k.s(2.0)).child(heading(desc.label(record).unwrap_or_else(|| format!("Unnamed {what}")), k)).child(text(kind.ty).font(k.ty.small).color(k.c.text_weak)),
    );
    page = page.children(stale).children(banner);
    page = page.child(actions(s, v, record, k));
    let shown = v.widgets.iter().filter(|w| !desc.hidden(kind.ty, w.name));
    let props = shown.clone().filter(|w| !matches!(w.source, Source::Role(_))).map(|w| property(s, w, desc.hint_of(kind.ty, w.name), k));
    let roles = shown.filter(|w| matches!(w.source, Source::Role(_))).map(|w| relationship(s, v.controller, w, record, k));
    page.child(
        row()
            .w_full()
            .flex_wrap()
            .gap(k.s(16.0))
            .align_y(rune::Align::Start)
            // Below 680 points the relationships wrap under the properties (the narrow layout).
            .child(Card::new().title("Properties", None).child(col().gap(k.s(6.0)).children(props)).build(k).grow(1.0).shrink().min_w(300.0))
            .child(col().key("relationships").w(360.0).gap(k.s(12.0)).children(roles)),
    )
}

/// PermissionGuard: an action is offered only when the server allowed it (unknown fails closed).
fn actions(s: &Ui, v: &ViewDescriptor, record: &Record, k: &Skin) -> El {
    let mut bar = row().key("actions").gap(k.s(8.0));
    for a in &s.app.desc.page_actions {
        let (controller, action, title) = (a.client, a.action, a.label);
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
    let controller = v.controller;
    if s.app.client.permission(controller, "save").offered() {
        let id = record.id.clone();
        bar = bar.child(
            Button::new("Edit")
                .variant(ButtonVariant::Outline)
                .on_press(move |s: &mut Ui| s.app.gesture(controller, Gesture::Choose { action: "edit", entity: Some(id.clone()) }))
                .build(k)
                .press_on_return(),
        );
    }
    if s.app.client.permission(controller, "delete").offered() {
        bar = bar.child(Button::new("Delete").variant(ButtonVariant::Outline).on_press(|s: &mut Ui| s.app.ask_delete()).build(k).press_on_return());
    }
    bar
}

/// ReadOnlyField / ValueReferenceWidget: shown, focusable, never editable. A hint shows a link as
/// a link, multi-line text on several lines and a secret masked.
fn property(s: &Ui, w: &Widget, hint: Option<&Hint>, k: &Skin) -> El {
    let name = w.name;
    let editor = hint.and_then(|h| h.editor.as_ref());
    let what = match (w.component, editor) {
        (Component::ValueReference, _) => "value reference, read-only".to_owned(),
        (Component::ReadOnlyField, _) => "read-only".to_owned(),
        (Component::IntegerField, _) => "whole number".to_owned(),
        (_, Some(e)) => editor_words(e),
        _ => "text".to_owned(),
    };
    let edit = s.fields.get(name).cloned().unwrap_or_default();
    let shown = if hint.is_some_and(|h| h.display == Display::Link) {
        link(edit.text.as_str(), name, k)
    } else if matches!(editor, Some(Editor::Multiline | Editor::RichText)) {
        TextArea::new(&edit).label(name).description(what.clone()).placeholder("empty").read_only(true).auto_grow(1, 8).width(None).on_edit(move |s: &mut Ui| s.fields.entry(name.to_owned()).or_default()).build(k)
    } else {
        let input = TextInput::new(&edit)
            .label(name)
            .description(what.clone())
            .placeholder("empty")
            // Detail views never edit (ViewDescriptor says editable: false); read-only fields never do.
            .read_only(!w.editable)
            .width(None)
            .on_edit(move |s: &mut Ui| s.fields.entry(name.to_owned()).or_default());
        if editor == Some(&Editor::Secret) { input.secure() } else { input }.build(k)
    };
    row().gap(k.s(10.0)).center_y().child(col().w(150.0).child(text(name).color(k.c.text_strong)).child(text(what).font(k.ty.small).color(k.c.text_weak))).child(shown.grow(1.0))
}

/// LinkField, read-only: the value as a link the system browser opens; "empty" when there is none.
fn link(url: &str, name: &str, k: &Skin) -> El {
    if url.is_empty() {
        return text("empty").color(k.c.text_weak);
    }
    text(format!("{url} ↗"))
        .color(k.c.info.fg)
        .link(Link::new(0..url.len(), url).href(url).label(format!("{name}: {url}")))
        .on_link(|_: &mut Ui, url: &str, tx: &mut Tx| {
            // Rune checks the scheme; a value that is no web address is not opened, and says why.
            if let Err(e) = tx.open_url(url) {
                eprintln!("{url}: {e}");
            }
        })
}

/// RelationshipPanel: one panel per role, under its role name, even between the same two types.
/// It offers what the role's kind and multiplicity allow (Dionysus 2.6), where the server has an
/// operation for it and has allowed it; each offer is one request.
fn relationship(s: &Ui, controller: &'static str, w: &Widget, record: &Record, k: &Skin) -> El {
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
    let target: Option<&'static Kind> = s.app.desc.kind_of_type(far.entity_type);
    let role = w.name;
    // Shown when the widget's kind allows it, an operation performs it, and the server allowed that.
    let offered = |offer: Offer| {
        let allows = match offer {
            Offer::Select => w.offers.select,
            Offer::Clear => w.offers.clear,
            Offer::Attach => w.offers.attach,
            Offer::Detach => w.offers.detach,
        };
        allows && s.app.desc.role_action(controller, role, offer).is_some_and(|a| s.app.client.permission(controller, a.action).offered())
    };
    let listed = related(record, role);
    let items: Vec<El> = match &listed {
        None => vec![text("Not in the server's answer.").color(k.c.text_weak)],
        Some(list) if list.is_empty() => vec![text("None").color(k.c.text_weak)],
        Some(list) => list
            .iter()
            .cloned()
            .map(|(id, l)| {
                let open = match target {
                    // The far type has views: opening it is a gesture on this view's controller.
                    Some(t) => {
                        let id = id.clone();
                        Button::new(l.clone())
                            .variant(ButtonVariant::Outline)
                            .help(format!("Open {} {l}", t.ty.to_lowercase()))
                            .on_press(move |s: &mut Ui| s.app.open(controller, t, id.clone()))
                            .build(k)
                            .press_on_return()
                    }
                    // No public operation (Poster): shown inside this entity only.
                    None => text(l.clone()).color(k.c.text_strong),
                };
                if !offered(Offer::Detach) {
                    return open;
                }
                let detach = Button::new(format!("Detach {l}"))
                    .variant(ButtonVariant::Ghost)
                    .on_press(move |s: &mut Ui| s.app.relate(role, Offer::Detach, Some(id.clone())))
                    .build(k)
                    .press_on_return();
                row().gap(k.s(2.0)).center_y().child(open).child(detach)
            })
            .collect(),
    };
    let mut offers = row().gap(k.s(6.0)).flex_wrap();
    let mut any = false;
    let select = if far.max == Some(1) { format!("Change {role}") } else { format!("Select {}", far.entity_type.to_lowercase()) };
    for (offer, title) in [(Offer::Select, select), (Offer::Attach, format!("Attach to {role}"))] {
        if let (true, Some(t)) = (offered(offer), target) {
            any = true;
            offers = offers.child(
                Button::new(title)
                    .variant(ButtonVariant::Outline)
                    .on_press(move |s: &mut Ui| s.app.pick(Pick::Role(role, offer), t))
                    .build(k)
                    .press_on_return(),
            );
        }
    }
    // New…: from the parent's end, the child's create form with this entity set; from the child's
    // end, through the edit form, so the new entity is selected in its draft (Aphrodites 1.5).
    if let Some(t) = target.filter(|t| w.component == Component::Aggregation && w.offers.add && s.app.can_create(t)) {
        let new = if side.near_is_parent {
            Some(Button::new(format!("New {}…", t.ty.to_lowercase())).on_press(move |s: &mut Ui| s.app.new_child(role, t)))
        } else if s.app.form_selects(role) && s.app.client.permission(controller, "save").offered() {
            let id = record.id.clone();
            Some(Button::new(format!("New {}…", t.ty.to_lowercase())).on_press(move |s: &mut Ui| {
                s.app.gesture(controller, Gesture::Choose { action: "edit", entity: Some(id.clone()) });
                s.app.new_related(role, t);
            }))
        } else {
            None
        };
        if let Some(b) = new {
            any = true;
            offers = offers.child(b.variant(ButtonVariant::Outline).build(k).press_on_return());
        }
    }
    if offered(Offer::Clear) && listed.as_ref().is_some_and(|l| !l.is_empty()) {
        any = true;
        offers = offers.child(
            Button::new(format!("Clear {role}"))
                .variant(ButtonVariant::Outline)
                .on_press(move |s: &mut Ui| s.app.relate(role, Offer::Clear, None))
                .build(k)
                .press_on_return(),
        );
    }
    let mut card = Card::new().title(role, None).description(kind).child(row().gap(k.s(6.0)).flex_wrap().children(items));
    if any {
        card = card.child(offers);
    }
    if matches!(&s.app.picking, Some(Pick::Role(r, _)) if *r == role) {
        card = card.child(picker(s, role, k));
    }
    card.build(k).key(format!("role-{role}")).w_full()
}

/// EntityPicker: the far type's entities, by label, as the server listed them for this view.
fn picker(s: &Ui, what: &str, k: &Skin) -> El {
    let at = s.app.location();
    let mut panel = col()
        .key(format!("picker-{what}"))
        .gap(k.s(6.0))
        .padding(k.s(8.0))
        .radius(k.radius.sm)
        .fill(k.c.layer_02)
        .child(text(format!("Choose for {what}")).font(k.ty.body_medium).color(k.c.text_strong));
    let failed = matches!(s.app.client.status(at), Status::Ended(Ending::Failed | Ending::Refused(Refused::NotAllowed | Refused::UnknownOperation)));
    match s.app.client.list(at) {
        // The list failed: say so, never an empty list.
        _ if failed => panel = panel.child(text("The list could not be read; nothing to choose from yet.").color(k.c.danger.fg).live_region(LiveRegion::Assertive)),
        None => panel = panel.child(text("Waiting for the list…").color(k.c.text_weak)),
        Some(list) if list.data.is_empty() => panel = panel.child(text("None to choose from.").color(k.c.text_weak)),
        Some(list) => {
            let mut options = row().gap(k.s(6.0)).flex_wrap();
            for id in &list.data {
                let l = s.app.client.entity(id).and_then(|r| s.app.desc.label(&r.data)).unwrap_or_else(|| "unnamed".into());
                let id = id.clone();
                options = options.child(
                    Button::new(l.clone())
                        .variant(ButtonVariant::Neutral)
                        .on_press(move |s: &mut Ui| s.app.picked(id.clone()))
                        .build(k)
                        .press_on_return(),
                );
            }
            panel = panel.child(options);
        }
    }
    panel.child(
        Button::new("Cancel")
            .variant(ButtonVariant::Ghost)
            .on_press(|s: &mut Ui| s.app.picking = None)
            .build(k)
            .press_on_return(),
    )
}

/// ValidationSummary: the check that refused, before sending or by the server (Dionysus 2.4, 2.7).
fn validation_summary(s: &Ui, k: &Skin) -> Option<El> {
    let (invalid, early) = s.app.refusal()?;
    let source = if early { "Checked before sending; nothing was sent." } else { "Refused by the server; nothing was changed." };
    let concerns = invalid.field.as_deref().map_or_else(String::new, |f| format!(" · {f}"));
    Some(
        col()
            .key("validation-summary")
            .w_full()
            .gap(k.s(4.0))
            .padding(k.s(14.0))
            .radius(k.radius.md)
            .fill(k.c.layer_02)
            .border(1.5, k.c.warning.fg)
            .live_region(LiveRegion::Assertive)
            .child(text(format!("Invalid input: {}{concerns}", invalid.check)).font(k.ty.body_medium).color(k.c.warning.fg))
            .child(text(invalid.message.clone()).color(k.c.text_strong).wrap())
            .child(text(source).font(k.ty.small).color(k.c.text_weak)),
    )
}

/// EntityEditView (with an entity: its Edit view's widgets, sent to `update_*`) or the create
/// operation's parameter form (`create_*`'s inputs). The draft stays as typed until the server
/// accepts it; Save is one request (Dionysus 2.3, 2.7).
fn form(s: &Ui, k: &Skin, layer: &mut Vec<El>) -> El {
    let kind = s.app.kind();
    let at = s.app.location();
    let record = at.entity.as_ref().and_then(|id| s.app.client.entity(id));
    let title = match (&at.entity, record) {
        (None, _) => format!("New {}", kind.ty.to_lowercase()),
        (Some(_), Some(r)) => format!("Edit {}", s.app.desc.label(&r.data).unwrap_or_else(|| kind.ty.to_lowercase())),
        (Some(_), None) => format!("Edit {}", kind.ty.to_lowercase()),
    };
    let status = s.app.client.status(at);
    let sending = matches!(status, Status::Pending(p) if is_change(p.call.operation.method));
    let mut page = col().key("form").w_full().gap(k.s(14.0)).child(heading(title, k));
    if !matches!(status, Status::Ended(Ending::Refused(Refused::InvalidInput(_)))) {
        page = page.children(boundary(status, &kind.ty.to_lowercase(), record.is_some(), k));
    }
    page = page.children(validation_summary(s, k));
    if at.entity.is_some() && record.is_none() {
        return page;
    }
    let refused = s.app.refusal().and_then(|(i, _)| i.field.clone());
    let fields: Vec<El> = s.app.form_fields().into_iter().map(|f| form_field(s, &f, refused.as_deref() == Some(f.name.as_str()), k, layer)).collect();
    let (action, what) = if at.entity.is_some() { ("Save", "update") } else { ("Create", "create") };
    let submit = Button::new(action)
        .variant(PRIMARY)
        .help(format!("One request to {what} this {}", kind.ty.to_lowercase()))
        .disabled(sending)
        .on_press(|s: &mut Ui| s.app.submit())
        .build(k)
        .press_on_return();
    let cancel = Button::new("Cancel").variant(ButtonVariant::Outline).on_press(|s: &mut Ui| s.app.back()).build(k).press_on_return();
    let note = if at.entity.is_some() { "Return in a field saves; Save sends the selections too. Other relationships change on the entity's page." } else { "Return in a field sends the form." };
    page.child(Card::new().title("Properties", None).child(col().gap(k.s(8.0)).children(fields)).build(k).w_full())
        .child(row().key("form-actions").gap(k.s(8.0)).child(submit).child(cancel))
        .child(text(note).font(k.ty.small).color(k.c.text_weak))
}

/// One input: a TextField or IntegerField, read-only where the model says so, or an EntityPicker;
/// with a hint, a TextArea, a date, a Select, a link, a file name or a masked secret.
fn form_field(s: &Ui, f: &FormField, refused: bool, k: &Skin, layer: &mut Vec<El>) -> El {
    // The refused check, next to the widget it concerns (Dionysus 2.7).
    let message = if refused { s.app.refusal().map(|(i, _)| i.message.clone()) } else { None };
    let mut caption = col().w(170.0).child(text(f.name.clone()).color(k.c.text_strong)).child(text(f.about.clone()).font(k.ty.small).color(k.c.text_weak));
    if let Some(m) = &message {
        caption = caption.child(text(m.clone()).font(k.ty.small).color(k.c.warning.fg).wrap());
    }
    let control = if f.ty == FieldType::Id {
        let Some(t) = f.far else { return row() };
        let at = s.app.location();
        let chosen = s.app.client.draft(at).and_then(|d| d.get(&f.name)).map(show);
        // Nothing chosen in the draft: the edit form shows what the server has now.
        let current = || at.entity.as_ref().and_then(|id| s.app.client.entity(id)).and_then(|r| related(&r.data, &f.name)).and_then(|l| l.into_iter().next()).map(|(_, l)| l);
        let shown = match chosen {
            None => current().unwrap_or_else(|| "none chosen".to_owned()),
            Some(id) => s.app.client.entity(&Id::from_text(id)).and_then(|r| s.app.desc.label(&r.data)).unwrap_or_else(|| "chosen".into()),
        };
        let (name, new) = (f.name.clone(), f.name.clone());
        let mut choose = row().gap(k.s(8.0)).center_y().child(text(shown).color(k.c.text_strong)).child(
            Button::new(format!("Select {}", f.name))
                .variant(ButtonVariant::Outline)
                .on_press(move |s: &mut Ui| s.app.pick(Pick::Field(name.clone()), t))
                .build(k)
                .press_on_return(),
        );
        // An aggregation always offers a new element too (Aphrodites 1.5).
        if s.app.can_create(t) {
            choose = choose.child(
                Button::new(format!("New {}…", t.ty.to_lowercase()))
                    .variant(ButtonVariant::Outline)
                    .help(format!("Create a {} for {}", t.ty.to_lowercase(), f.name))
                    .on_press(move |s: &mut Ui| s.app.new_related(&new, t))
                    .build(k)
                    .press_on_return(),
            );
        }
        let mut c = col().gap(k.s(6.0)).grow(1.0).child(choose);
        if s.app.picking == Some(Pick::Field(f.name.clone())) {
            c = c.child(picker(s, &f.name, k));
        }
        c
    } else if let Some(Editor::Choice(values)) = f.hint.and_then(|h| h.editor.as_ref()) {
        choice(s, f, values, refused, k, layer)
    } else if let Some(Editor::Multiline | Editor::RichText) = f.hint.and_then(|h| h.editor.as_ref()) {
        // Rich text is edited and shown as plain multi-line text for now (ADR-019).
        let edit = s.fields.get(&f.name).cloned().unwrap_or_default();
        let (name, typed) = (f.name.clone(), f.name.clone());
        let about = match &message {
            Some(m) => format!("{}. Refused: {m}", f.about),
            None => f.about.clone(),
        };
        let mut area = TextArea::new(&edit)
            .label(f.name.clone())
            .description(about)
            .placeholder("empty")
            .read_only(!f.editable)
            .invalid(refused)
            .auto_grow(3, 8)
            .width(None)
            .on_edit(move |s: &mut Ui| s.fields.entry(name.clone()).or_default());
        if f.editable {
            area = area.on_change(move |s: &mut Ui, _: &mut Tx| {
                let text = s.fields.get(&typed).map(|e| e.text.as_str().to_owned()).unwrap_or_default();
                s.app.set_text(&typed, &text);
            });
        }
        col().grow(1.0).child(area.build(k))
    } else {
        let edit = s.fields.get(&f.name).cloned().unwrap_or_default();
        let (name, typed) = (f.name.clone(), f.name.clone());
        let about = match &message {
            Some(m) => format!("{}. Refused: {m}", f.about),
            None => f.about.clone(),
        };
        let editor = f.hint.and_then(|h| h.editor.as_ref());
        let placeholder = if editor == Some(&Editor::Date) { "YYYY-MM-DD" } else { "empty" };
        let mut input = TextInput::new(&edit)
            .label(f.name.clone())
            .description(about)
            .placeholder(placeholder)
            .read_only(!f.editable)
            .invalid(refused)
            .width(None)
            .on_edit(move |s: &mut Ui| s.fields.entry(name.clone()).or_default());
        // shortcut: a file is edited as its name in a text field; add a file chooser once the
        // wire carries files. A secret is masked; Link and Date edit as text (Date checked on Save).
        if editor == Some(&Editor::Secret) {
            input = input.secure();
        }
        if f.editable {
            input = input
                .on_change(move |s: &mut Ui, _: &mut Tx| {
                    let text = s.fields.get(&typed).map(|e| e.text.as_str().to_owned()).unwrap_or_default();
                    s.app.set_text(&typed, &text);
                })
                .on_submit(|s: &mut Ui, _: &mut Tx| s.app.submit());
        }
        col().grow(1.0).child(input.build(k))
    };
    row().key(format!("field-{}", f.name)).gap(k.s(10.0)).center_y().child(caption).child(control)
}

/// Select: one of a fixed list of values, written into the draft as text. Disabled when the
/// value is read-only; marked invalid when its check refused it.
fn choice(s: &Ui, f: &FormField, values: &[&'static str], refused: bool, k: &Skin, layer: &mut Vec<El>) -> El {
    let current = s.fields.get(&f.name).map(|e| e.text.as_str()).filter(|t| !t.is_empty());
    let (toggle, chosen) = (f.name.clone(), f.name.clone());
    let select = Select::new(format!("choice-{}", f.name), values)
        .label(f.name.clone())
        .placeholder("none chosen")
        .current(current)
        .appearance(SelectAppearance::Field)
        .fill()
        .open(s.open_select.as_deref() == Some(f.name.as_str()))
        .invalid(refused)
        .disabled(!f.editable)
        .on_toggle(move |s: &mut Ui| s.open_select = if s.open_select.as_deref() == Some(toggle.as_str()) { None } else { Some(toggle.clone()) })
        .on_close(|s: &mut Ui| s.open_select = None)
        .on_choose(move |s: &mut Ui, value: &str, _: &mut Tx| {
            s.open_select = None;
            s.type_text(&chosen, value);
        })
        .build(k, layer);
    col().grow(1.0).child(select)
}

/// Dialog: a delete waits for confirmation, and says what the server deletes with it (Dionysus 2.8).
fn delete_dialog(s: &Ui, k: &Skin, layer: &mut Vec<El>) {
    let Some(id) = &s.app.confirm else { return };
    let kind = s.app.kind();
    let record = s.app.client.entity(id).map(|r| &r.data);
    let name = record.and_then(|r| s.app.desc.label(r)).unwrap_or_else(|| kind.ty.to_lowercase());
    let mut body = col().gap(k.s(10.0)).padding(k.s(16.0)).w_full();
    for role in s.app.cascade() {
        let children: Vec<String> = record.and_then(|r| related(r, role)).unwrap_or_default().into_iter().map(|(_, l)| l).collect();
        let what = if children.is_empty() { role.to_owned() } else { format!("{role} {}", children.join(", ")) };
        body = body.child(
            text(format!("Its {what} is deleted with it: the {} owns it by composition.", kind.ty.to_lowercase()))
                .color(k.c.warning.fg)
                .wrap()
                .live_region(LiveRegion::Assertive),
        );
    }
    let actions = row()
        .gap(k.s(8.0))
        .child(Button::new(format!("Delete {name}")).variant(ButtonVariant::Danger).on_press(|s: &mut Ui| s.app.confirm_delete()).build(k).press_on_return())
        .child(Button::new("Keep").variant(ButtonVariant::Outline).on_press(|s: &mut Ui| s.app.confirm = None).build(k).press_on_return());
    body = body.child(text("The server decides, and may refuse.").color(k.c.text_weak)).child(actions);
    Dialog::new("delete", format!("Delete {name}?"))
        .description(format!("This deletes the {} on the server.", kind.ty.to_lowercase()))
        .open(true)
        .fit()
        .on_close(|s: &mut Ui| s.app.confirm = None)
        .child(body)
        .build(k, layer);
}
