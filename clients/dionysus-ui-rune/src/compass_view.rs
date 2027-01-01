//! DigitalRust #60 on Rune: SemanticCompass. The focus stands in the middle, its neighbours in the
//! host's groups around it. What is shown, history, filter, pins and gestures are
//! [`dionysus_visualization::compass`]'s; this draws its [`Frame`] and maps the pointer and the
//! keyboard onto it. A press selects, a double press makes the node the focus.
//!
//! A host holds a [`CompassView`], gives it through [`HasCompass`] and hears every
//! [`CompassEvent`] in [`HasCompass::on_compass`]. The view writes nothing to the host's graph.
//!
//! Keys on the drawing: arrows select the next node that way; F makes the selected node the
//! focus; Backspace and Shift+Backspace go back and forward; O opens, I inspects, P pins; E edits
//! and C connects where the host allows it; Shift+arrows pan, + and − zoom, 0 fits, Escape stops
//! a connection, then clears the selection. Tab reaches every node, heading and shown
//! relationship, and Return presses it.

use crate::galaxy_view::hues;
use crate::graph_view::{edge_onto, ring};
use crate::render::Skin;
use dionysus_visualization::compass::{Compass, CompassEvent, Frame};
use dionysus_visualization::edit::ItemId;
use dionysus_visualization::select::Dir;
use dionysus_visualization::{Item, Part, Point, Viewport, galaxy, hit, impact, pt};
use rune::{Drag, El, Key, KeyEvent, LiveRegion, Phase, Shape, Spring, TextEdit, TextStyle, Tx, WheelEvent, canvas as shape_canvas, col, row, text};
use rune_kit::{Button, ButtonVariant, Card, TextInput};

const STEP: f32 = 40.0;
/// One zoom step, by key or by a host's button.
pub const ZOOM_STEP: f32 = 1.25;
/// Below this zoom names are hard to read: a neighbourhood too large for it runs off the drawing
/// around the focus, where the arrows and Tab bring it into view.
pub const READABLE_ZOOM: f32 = 0.6;
/// The most search results listed.
pub const MOST_FOUND: usize = 8;

/// The compass with its camera and its search field.
pub struct CompassView {
    pub compass: Compass,
    /// The search field: names and ids of the whole snapshot, not only of the neighbours.
    pub query: TextEdit,
    /// Nodes glide to their new places. Reduced motion and energy saving turn it off whatever this says.
    pub animated: bool,
    view: Viewport,
    grab: Point,
}

/// A host state that holds a compass.
pub trait HasCompass: 'static {
    fn compass(&self) -> &CompassView;
    fn compass_mut(&mut self) -> &mut CompassView;
    /// What a person just did. A host that keeps more than it gave loads the rest here
    /// ([`Compass::load`]), and answers what is proposed.
    fn on_compass(&mut self, _event: CompassEvent) {}
}

impl CompassView {
    /// `compass` on a drawing `size` points large.
    pub fn new(compass: Compass, size: (f32, f32)) -> CompassView {
        let mut v = CompassView { view: Viewport::fit(size, &compass.frame().layout.bounds), compass, query: TextEdit::default(), animated: true, grab: pt(0.0, 0.0) };
        v.fit();
        v
    }

    pub fn viewport(&self) -> &Viewport {
        &self.view
    }

    /// The whole neighbourhood, or as much of it around the focus as stays readable.
    pub fn fit(&mut self) {
        let size = self.view.size;
        self.view = Viewport::fit(size, &self.compass.frame().layout.bounds);
        if self.view.zoom < READABLE_ZOOM {
            self.view.zoom = READABLE_ZOOM;
            // The focus is on the world's origin.
            self.view.pan = pt(size.0 / 2.0, size.1 / 2.0);
        }
    }

    /// The drawing takes `size` points; it is fitted again when that changed.
    pub fn resize(&mut self, size: (f32, f32)) {
        if (size.0 - self.view.size.0).abs() >= 1.0 || (size.1 - self.view.size.1).abs() >= 1.0 {
            self.view.size = size;
            self.fit();
        }
    }

    pub fn zoom(&mut self, factor: f32) {
        let (w, h) = self.view.size;
        self.view.zoom_at(factor, pt(w / 2.0, h / 2.0), &self.compass.frame().layout.bounds);
    }

    fn pan(&mut self, dx: f32, dy: f32) {
        self.view.pan_by(dx, dy, &self.compass.frame().layout.bounds);
    }

    fn reveal(&mut self, item: Item) {
        let f = self.compass.frame();
        let r = match item {
            Item::Node(i) => f.layout.nodes.get(i).copied(),
            Item::Edge(i) => f.labels.iter().find(|l| l.edge == i).map(|l| l.rect),
        };
        if let Some(r) = r {
            self.view.reveal(&r, &f.layout.bounds);
        }
    }
}

/// Does `f` to the compass, fits the drawing when it shows something else, and tells the host.
/// Every gesture goes through here, so a host's own buttons can too.
pub fn act<S: HasCompass, R>(s: &mut S, f: impl FnOnce(&mut Compass) -> R) {
    let v = s.compass_mut();
    let before = v.compass.frame().layout.bounds;
    let focus = v.compass.focus().to_owned();
    f(&mut v.compass);
    for e in v.compass.take_events() {
        s.on_compass(e);
    }
    let v = s.compass_mut();
    if v.compass.focus() != focus || v.compass.frame().layout.bounds != before {
        v.fit();
    }
}

fn selected_node(c: &Compass) -> Option<String> {
    match c.selected() {
        Some(ItemId::Node(id)) => Some(id.clone()),
        _ => None,
    }
}

/// Makes the selected node the focus.
pub fn focus_selected<S: HasCompass>(s: &mut S) {
    if let Some(id) = selected_node(&s.compass().compass) {
        act(s, |c| c.recentre(&id));
    }
}

fn pin_selected<S: HasCompass>(s: &mut S) {
    if let Some(id) = selected_node(&s.compass().compass) {
        act(s, |c| c.toggle_pin(&id));
    }
}

fn key<S: HasCompass>(s: &mut S, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let dir = match &ev.key {
        Key::Left => Some((Dir::Left, STEP, 0.0)),
        Key::Right => Some((Dir::Right, -STEP, 0.0)),
        Key::Up => Some((Dir::Up, 0.0, STEP)),
        Key::Down => Some((Dir::Down, 0.0, -STEP)),
        _ => None,
    };
    if let Some((dir, dx, dy)) = dir {
        if ev.mods.shift {
            s.compass_mut().pan(dx, dy);
            return true;
        }
        let mut to = None;
        act(s, |c| to = c.step(dir));
        if let Some(i) = to {
            let v = s.compass_mut();
            v.reveal(Item::Node(i));
            tx.focus(format!("node-{}", v.compass.frame().graph.nodes[i].id), true);
        }
        return true;
    }
    let c = &s.compass().compass;
    let was = c.focus().to_owned();
    match &ev.key {
        Key::Escape if c.connecting().is_some() => act(s, |c| c.stop_connecting()),
        Key::Escape if c.selected().is_some() => act(s, |c| c.select(None)),
        Key::Backspace if ev.mods.shift => act(s, |c| c.forward()),
        Key::Backspace => act(s, |c| c.back()),
        Key::Text(t) => match t.as_str() {
            "f" => focus_selected(s),
            "o" => act(s, Compass::open),
            "i" => act(s, Compass::inspect),
            "p" => pin_selected(s),
            "e" if c.editable => act(s, Compass::edit),
            "c" if c.connect_as.is_some() => act(s, Compass::connect),
            "+" | "=" => s.compass_mut().zoom(ZOOM_STEP),
            "-" => s.compass_mut().zoom(1.0 / ZOOM_STEP),
            "0" => s.compass_mut().fit(),
            _ => return false,
        },
        _ => return false,
    }
    // The node that had the keyboard may be gone from the drawing; the new focus never is.
    let now = s.compass().compass.focus();
    if now != was {
        tx.focus(format!("node-{now}"), true);
    }
    true
}

fn wheel<S: HasCompass>(s: &mut S, e: WheelEvent, _: &mut Tx) -> bool {
    let v = s.compass_mut();
    if e.precise || e.touch {
        v.pan(e.dx, e.dy);
    } else {
        v.view.zoom_at((e.dy / 200.0).exp(), pt(e.x, e.y), &v.compass.frame().layout.bounds);
    }
    true
}

/// Dragging the background pans; a press that does not move selects what it hits.
fn drag<S: HasCompass>(s: &mut S, g: &mut Drag, _: &mut Tx) {
    let v = s.compass_mut();
    match g.phase {
        Phase::Down => v.grab = v.view.pan,
        Phase::Move => {
            v.view.pan = pt(v.grab.x + g.dx, v.grab.y + g.dy);
            v.view.clamp(&v.compass.frame().layout.bounds);
        }
        Phase::Up if !g.cancelled() && g.dx.abs() < 4.0 && g.dy.abs() < 4.0 => {
            let item = hit(&v.compass.frame().layout, v.view.to_world(pt(g.x, g.y)), 6.0 / v.view.zoom);
            act(s, |c| c.select(item));
        }
        Phase::Up => {}
    }
}

/// The relationships whose names are shown: the selected one, or those of the selected node. All
/// names at once would cover a large neighbourhood.
fn named(f: &Frame, selected: Option<Item>, edge: usize) -> bool {
    match selected {
        Some(Item::Edge(i)) => i == edge,
        Some(Item::Node(i)) => [f.graph.edges[edge].from, f.graph.edges[edge].to].contains(&i),
        None => false,
    }
}

fn lines(v: &CompassView, k: &Skin) -> Shape {
    let (c, f) = (&v.view, v.compass.frame());
    let selected = v.compass.selected_item();
    let mut s = Shape::new();
    // Selected lines last, over the others.
    for chosen in [false, true] {
        for (i, (e, [a, b])) in f.graph.edges.iter().zip(&f.layout.edges).enumerate() {
            if named(f, selected, i) != chosen {
                continue;
            }
            let (colour, width) = if chosen { (k.c.bg_accent, 2.5) } else { (k.c.text_weak.alpha(0.45), 1.2) };
            s = edge_onto(s, e, c.to_screen(*a), c.to_screen(*b), width, 6.0 * c.zoom, colour, k.c.layer_01);
        }
    }
    s
}

/// The drawing, at the view's size: a focusable group (key `compass`) with the focus and the
/// groups. Elements come focus first, then group by group, so Tab reads it in that order. Keys:
/// `node-{id}`, `group-{key}` and `edge-{id}`.
// shortcut: every shown node is an element, on screen or not, as in `graph_view`; keep a group
// that may hold thousands folded, or cull, when one must hold 60 Hz expanded.
pub fn canvas<S: HasCompass>(s: &S, k: &Skin) -> El {
    let v = s.compass();
    let (c, f, view) = (&v.compass, v.compass.frame(), v.view);
    let (z, hue) = (view.zoom, hues(k));
    let tone = |gi: usize| hue[c.groups()[gi].tone % hue.len()];
    let selected = c.selected_item();

    let panels = f.groups.iter().map(|p| {
        let r = view.rect(&p.panel);
        let key = &c.groups()[p.group].key;
        col().key(format!("panel-{key}")).absolute(r.x, r.y).size(r.w, r.h).radius(8.0 * z).fill(tone(p.group).alpha(0.08)).border(1.0, tone(p.group).alpha(0.5)).a11y_hidden()
    });
    let node = |i: usize| {
        let n = &f.graph.nodes[i];
        let r = view.rect(&f.layout.nodes[i]);
        let on = selected == Some(Item::Node(i));
        let group = f.group_of(i);
        let edge = group.map_or(k.c.bg_accent, |p| tone(p.group));
        // Every state in words too, not only in the border.
        let mut words = vec![n.note.clone()];
        words.extend((i == 0).then(|| "focus".to_owned()));
        words.extend((f.hops[i] > 1).then(|| format!("{} hops", f.hops[i])));
        words.extend(c.pins().contains(&n.id).then(|| "pinned".to_owned()));
        words.extend((c.connecting() == Some(&n.id)).then(|| "connecting".to_owned()));
        words.extend(on.then(|| "selected".to_owned()));
        words.retain(|w| !w.is_empty());
        let place = group.map_or_else(String::new, |p| format!("{}, ", c.groups()[p.group].label));
        let id = n.id.clone();
        let e = col()
            .key(format!("node-{}", n.id))
            .absolute(r.x, r.y)
            .size(r.w, r.h)
            .center()
            .gap(2.0 * z)
            .radius(if i == 0 { r.h / 2.0 } else { 6.0 * z })
            .fill(k.c.layer_02)
            .border(if on { 3.0 } else if i == 0 { 2.0 } else { 1.0 }, if on { k.c.bg_accent } else { edge })
            .child(text(n.name.clone()).font(TextStyle::new(13.0 * z, if i == 0 { 700.0 } else { 600.0 })).color(k.c.text_strong))
            .child(text(words.join(" · ")).font(TextStyle::new(10.5 * z, if on { 600.0 } else { 400.0 })).color(k.c.text_weak))
            .role("button")
            .label(format!("{place}{}, {}", n.name, words.join(", ")))
            .focusable(true)
            .focus_selected(on)
            .on_press_tx(move |s: &mut S, _: &mut Tx| act(s, |c| c.select(Some(Item::Node(i)))))
            .on_double_press_tx(move |s: &mut S, tx: &mut Tx| {
                act(s, |c| c.recentre(&id));
                tx.focus(format!("node-{}", s.compass().compass.focus()), false);
            })
            .press_on_return()
            .on_focus_change(move |s: &mut S, got: bool, _: &mut Tx| {
                if got {
                    s.compass_mut().reveal(Item::Node(i));
                }
            });
        ring(k, e)
    };
    let mut els = vec![node(0)];
    for p in &f.groups {
        let r = view.rect(&p.heading);
        let key = c.groups()[p.group].key.clone();
        let mut e = row()
            .key(format!("group-{key}"))
            .absolute(r.x, r.y)
            .size(r.w, r.h)
            .center()
            .radius(4.0 * z)
            .child(text(p.title.clone()).font(TextStyle::new(12.0 * z, 650.0)).color(k.c.text_strong));
        if p.overflows() || p.expanded {
            e = e.fill(k.c.page).border(1.0, tone(p.group)).role("button").label(p.title.clone()).focusable(true).on_press_tx(move |s: &mut S, _: &mut Tx| act(s, |c| c.toggle_group(&key))).press_on_return();
            e = ring(k, e);
        }
        els.push(e);
        els.extend(p.members.iter().map(|&i| node(i)));
    }
    let pills = f.labels.iter().filter(|l| l.part == Part::Name && named(f, selected, l.edge)).map(|l| {
        let (i, r, e) = (l.edge, view.rect(&l.rect), &f.graph.edges[l.edge]);
        let on = selected == Some(Item::Edge(i));
        let pill = row()
            .key(format!("edge-{}", e.id))
            .absolute(r.x, r.y)
            .size(r.w, r.h)
            .center()
            .radius(r.h / 2.0)
            .fill(k.c.page)
            .border(if on { 2.5 } else { 1.0 }, if on { k.c.bg_accent } else { k.c.border_base })
            .child(text(l.text.clone()).font(TextStyle::new(10.0 * z, if on { 700.0 } else { 400.0 })).color(k.c.text_strong))
            .role("button")
            .label(format!("{}{}", e.title(&f.graph), if on { ", selected" } else { "" }))
            .focusable(true)
            .focus_selected(on)
            .on_press_tx(move |s: &mut S, _: &mut Tx| act(s, |c| c.select(Some(Item::Edge(i)))))
            .press_on_return()
            .on_focus_change(move |s: &mut S, got: bool, _: &mut Tx| {
                if got {
                    s.compass_mut().reveal(Item::Edge(i));
                }
            });
        ring(k, pill)
    });
    let (w, h) = view.size;
    let still = !v.animated || k.look.motion.reduced || k.look.motion.energy_saving;
    let zoom = row().absolute(8.0, 8.0).px(6.0).py(2.0).radius(4.0).fill(k.c.layer_01).border(1.0, k.c.border_base).child(text(format!("Zoom {:.0} %", z * 100.0)).font(k.ty.small).color(k.c.text_weak)).live_region(LiveRegion::Polite);
    let shown = f.graph.nodes.len() - 1;
    let drawing = col()
        .key("compass")
        .size(w, h)
        .fill(k.c.layer_01)
        .border(1.0, k.c.border_base)
        .radius(k.radius.md)
        .clip_rounded(k.radius.md)
        .motion(if still { Spring::NONE } else { Spring::new(0.38, 0.0) })
        .role("group")
        .label(format!("Around {}: {shown} neighbour{} shown in {} groups", c.name(c.focus()), if shown == 1 { "" } else { "s" }, f.groups.len()))
        .focusable(true)
        .children(panels)
        .child(shape_canvas(lines(v, k)).absolute(0.0, 0.0).size(w, h).a11y_hidden())
        .children(els)
        .children(pills)
        .child(zoom)
        .on_key(key::<S>)
        .on_wheel(wheel::<S>)
        .on_drag(drag::<S>);
    ring(k, drawing)
}

/// A toggle shows its state in words (a check mark), not only in its fill.
fn button(label: impl Into<String>, on: bool) -> Button {
    let label = label.into();
    Button::new(if on { format!("✓ {label}") } else { label }).variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Outline })
}

/// Back and Forward, the relationships followed, and the pinned nodes; `extra` are the host's own
/// buttons, such as another classification.
pub fn controls<S: HasCompass>(v: &CompassView, k: &Skin, extra: Vec<El>) -> El {
    let c = &v.compass;
    let small = |t: String| text(t).font(k.ty.small).color(k.c.text_weak);
    let step = |word: &str, to: Option<&String>| to.map_or_else(|| word.to_owned(), |id| format!("{word} to {}", c.name(id)));
    let types = impact::types(&c.snapshot().graph).into_iter().map(|ty| {
        let on = c.follows(&ty);
        let label = format!("Follow {ty}, {}", if on { "on" } else { "off" });
        button(ty.clone(), on).on_press(move |s: &mut S| act(s, |c| c.toggle_type(&ty))).build(k).press_on_return().label(label)
    });
    let pins = c.pins().iter().map(|id| {
        let to = id.clone();
        button(c.name(id), false).disabled(*id == c.focus()).on_press(move |s: &mut S| act(s, |c| c.recentre(&to))).build(k).press_on_return().key(format!("pin-{id}")).label(format!("Go to pinned {}", c.name(id)))
    });
    let line = || row().gap(k.s(6.0)).flex_wrap().center_y();
    let left_out = (c.frame().ungrouped > 0).then(|| small(format!("{} of the focus's relationships in no group", c.frame().ungrouped)));
    col()
        .gap(k.s(8.0))
        .child(
            line()
                .child(button(step("Back", c.earlier().last()), false).disabled(c.earlier().is_empty()).on_press(|s: &mut S| act(s, |c| c.back())).build(k).press_on_return().key("compass-back"))
                .child(button(step("Forward", c.later().last()), false).disabled(c.later().is_empty()).on_press(|s: &mut S| act(s, |c| c.forward())).build(k).press_on_return().key("compass-forward"))
                .children(extra),
        )
        .child(line().child(small("Relationships".into())).children(types).children(left_out))
        .children((!c.pins().is_empty()).then(|| line().child(small("Pinned".into())).children(pins)))
}

/// Search over the whole snapshot; a result becomes the focus. `w` points wide.
pub fn search<S: HasCompass>(v: &CompassView, k: &Skin, w: f32) -> El {
    let g = &v.compass.snapshot().graph;
    let found = galaxy::search(g, &v.query.text);
    let input = TextInput::new(&v.query).label("Find a node").placeholder("Name or id").width(None).on_edit(|s: &mut S| &mut s.compass_mut().query).build(k);
    let note = match found.len() {
        _ if v.query.text.trim().is_empty() => "Type a name; a result becomes the focus.".to_owned(),
        0 => "Nothing matches.".to_owned(),
        n if n > MOST_FOUND => format!("The first {MOST_FOUND} of {n} matches."),
        1 => "1 match.".to_owned(),
        n => format!("{n} matches."),
    };
    let results = found.into_iter().take(MOST_FOUND).map(|i| {
        let id = g.nodes[i].id.clone();
        button(g.nodes[i].name.clone(), false).on_press(move |s: &mut S| act(s, |c| c.recentre(&id))).build(k).press_on_return().key(format!("found-{}", g.nodes[i].id))
    });
    let body = col()
        .gap(k.s(8.0))
        .child(input)
        .child(text(note).font(k.ty.small).color(k.c.text_weak).live_region(LiveRegion::Polite))
        .child(row().gap(k.s(6.0)).flex_wrap().children(results));
    Card::new().title("Search", None).child(body).build(k).key("compass-search").w(w)
}

/// The selected item's properties and every gesture on it as a button; `w` points wide.
pub fn details<S: HasCompass>(v: &CompassView, k: &Skin, w: f32) -> El {
    let c = &v.compass;
    let mut body = col().gap(k.s(8.0));
    match c.selected_item() {
        None => body = body.child(text("Select a node or a relationship to see it here.").color(k.c.text_weak).wrap()),
        Some(item) => {
            for p in c.frame().graph.properties(item) {
                body = body.child(col().gap(1.0).child(text(p.name).font(k.ty.small).color(k.c.text_weak)).child(text(p.value.clone()).color(k.c.text_strong).wrap()));
            }
            let press = |label: &str, f: fn(&mut S)| button(label, false).on_press(f).build(k).press_on_return();
            let mut buttons = Vec::new();
            if let Some(id) = selected_node(c) {
                if id != c.focus() {
                    buttons.push(press("Make it the focus", focus_selected::<S>));
                }
                buttons.push(press(if c.pins().contains(&id) { "Unpin" } else { "Pin" }, pin_selected::<S>));
            }
            buttons.push(press("Open", |s| act(s, Compass::open)));
            buttons.push(press("Inspect", |s| act(s, Compass::inspect)));
            if c.editable {
                buttons.push(press("Edit", |s| act(s, Compass::edit)));
            }
            if c.connect_as.is_some() && matches!(item, Item::Node(_)) {
                buttons.push(press(if c.connecting().is_some() { "Connect to this" } else { "Connect from this" }, |s| act(s, Compass::connect)));
            }
            body = body.child(row().gap(k.s(6.0)).flex_wrap().children(buttons));
        }
    }
    if let Some(from) = c.connecting() {
        body = body.child(text(format!("Connecting from {}. Select the other node and connect, or press Escape.", c.name(from))).color(k.c.text_strong).wrap().live_region(LiveRegion::Polite));
    }
    Card::new().title("Selection", None).child(body).build(k).key("compass-details").w(w)
}
