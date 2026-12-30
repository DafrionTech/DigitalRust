//! DigitalRust #62: the ImpactView gallery. A generic dependency graph of twelve services (no app
//! behind it) explored from a focus: inbound, outbound or both, to a depth, by edge type, with a
//! node limit. Picking a node highlights every shortest path to it from the focus and shows it
//! in the inspector. What a node's impact is comes from an in-memory host: here it has an
//! opinion only about a change to Orders DB, so every other focus shows "impact unknown".
//! "Compare with proposed" draws the baseline and a proposed snapshot in one graph and marks what
//! was added, removed or changed. The widget is [`impact_view`]; this
//! binary is a small host for it.
//! `cargo run --bin dionysus-impact-gallery`; headless: `-- --scene NAME --snap out.png`.

#![forbid(unsafe_code)]

use dionysus_theme::Look;
use dionysus_ui_rune::impact_view::{self, HasImpactView, ImpactView};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::impact::{self, Assessments, Direction};
use rune::{AppSpec, Cx, El, col, row, text};
use rune_kit::{Button, ButtonVariant};

const SIZE: (f32, f32) = (720.0, 540.0);
const PANEL_W: f32 = 380.0;
/// The small limit the "Limit" toggle sets, to show truncation on a twelve-node fixture.
const SMALL_LIMIT: usize = 3;

/// The host: it owns the graphs and says what a change to a focus affects. Its judgement is its
/// own; this gallery only knows about Orders DB.
fn assess(focus: &str) -> Assessments {
    if focus == "db" { impact::orders_db_assessment() } else { Assessments::new() }
}

struct Gallery {
    look: Look,
    impact: ImpactView,
    panels: bool,
}

impl HasImpactView for Gallery {
    fn impact(&self) -> &ImpactView {
        &self.impact
    }

    fn impact_mut(&mut self) -> &mut ImpactView {
        &mut self.impact
    }

    fn focus_on(&mut self, id: &str) -> bool {
        let graph = self.impact.baseline().clone();
        self.impact.load(graph, id, assess(id))
    }
}

impl Gallery {
    fn new() -> Gallery {
        let impact = ImpactView::new(impact::dependencies(), "db", assess("db"), SIZE).expect("the fixture has Orders DB");
        Gallery { look: Look::default(), impact: impact.with_proposed(&impact::dependencies_proposed()), panels: true }
    }

    fn toggle_limit(&mut self) {
        let limited = self.impact.query().limit != usize::MAX;
        self.impact.limit(if limited { usize::MAX } else { SMALL_LIMIT });
    }
}

fn limit_button(s: &Gallery, k: &Skin) -> El {
    let on = s.impact.query().limit != usize::MAX;
    let label = format!("Limit to {SMALL_LIMIT} each way");
    Button::new(if on { format!("✓ {label}") } else { label })
        .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Outline })
        .on_press(Gallery::toggle_limit)
        .build(k)
        .press_on_return()
        .label(format!("Limit to {SMALL_LIMIT} nodes each way, {}", if on { "on" } else { "off" }))
}

fn view(s: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let tools = row()
        .w_full()
        .gap(k.s(8.0))
        .center_y()
        .child(heading("Impact view gallery", k).grow(1.0))
        .child(Button::new(if s.panels { "Hide panels" } else { "Show panels" }).variant(ButtonVariant::Ghost).on_press(|s: &mut Gallery| s.panels ^= true).build(k).press_on_return());
    let v = &s.impact;
    let mut main = row().w_full().flex_wrap().gap(k.s(16.0)).align_y(rune::Align::Start).child(impact_view::canvas(s, k));
    if s.panels {
        main = main.child(col().gap(k.s(12.0)).child(impact_view::inspector(v, k, PANEL_W)).child(impact_view::affected(s, k, PANEL_W)));
    }
    col()
        .key("gallery")
        .w_full()
        .h_full()
        .fill(k.c.page)
        .padding(k.s(20.0))
        .gap(k.s(12.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(tools)
        .child(impact_view::controls::<Gallery>(v, k, vec![limit_button(s, k)]))
        .child(main)
        .child(
            text("Inbound columns are left of the focus, outbound right, one per hop. Tab moves between nodes and edges, Return picks; F focuses the picked node, Backspace goes back, [ and ] change the depth; arrows pan, + and − zoom, 0 fits, Escape clears.")
                .font(k.ty.small)
                .color(k.c.text_weak)
                .wrap(),
        )
}

type Scene = fn(&mut Gallery);

const SCENES: &[(&str, Scene)] = &[
    // What depends on Orders DB, two hops in; Web shop picked: both its routes lit.
    ("db-inbound", |s| s.impact.pick_node("web")),
    // What Web shop depends on, three hops out; Orders DB picked.
    ("web-outbound", |s| {
        s.focus_on("web");
        s.impact.direction(Direction::Outbound);
        s.impact.depth(1);
        s.impact.pick_node("db");
    }),
    // Order API both ways: Payments on a cycle with it, Catalogue and Search not reached.
    ("api-both", |s| {
        s.focus_on("api");
        s.impact.direction(Direction::Both);
        s.impact.pick_node("pay");
    }),
    // Only "calls" followed, four hops from Web shop.
    ("calls-only", |s| {
        s.focus_on("web");
        s.impact.direction(Direction::Outbound);
        s.impact.depth(2);
        for ty in ["consumes", "publishes", "reads", "writes"] {
            s.impact.toggle_type(ty);
        }
    }),
    ("truncated", |s| {
        s.focus_on("web");
        s.impact.direction(Direction::Outbound);
        s.impact.depth(1);
        s.toggle_limit();
    }),
    // Baseline against proposed: Fraud check added, Reporting's queue link removed.
    ("compare", |s| {
        impact_view::toggle_compare(s);
        s.impact.pick_node("fraud");
    }),
    // A focus the host has no opinion on: everything "impact unknown".
    ("unknown", |s| {
        s.impact.pick_node("api");
        impact_view::focus_picked(s);
        s.impact.direction(Direction::Both);
    }),
];

fn main() {
    let spec = AppSpec { scenes: SCENES, ..AppSpec::new("Impact view gallery", (1180.0, 860.0), Gallery::new, view) };
    rune::App::new(spec).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use dionysus_ui_rune::impact_view::{MAX_DEPTH, Picked};
    use dionysus_visualization::Item;
    use rune::{Env, Key, KeyEvent, Runtime};

    fn scene(name: &str) -> Gallery {
        let mut s = Gallery::new();
        let f = SCENES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).expect("a scene");
        f(&mut s);
        s
    }

    fn shown_ids(s: &Gallery) -> Vec<&str> {
        let mut v: Vec<&str> = s.impact.shown().graph.nodes.iter().map(|n| n.id.as_str()).collect();
        v.sort();
        v
    }

    fn lit_edges(s: &Gallery) -> Vec<&str> {
        s.impact.highlight().iter().filter_map(|it| if let Item::Edge(k) = it { Some(s.impact.shown().graph.edges[*k].id.as_str()) } else { None }).collect()
    }

    #[test]
    fn every_scene_shows_what_it_says() {
        let s = scene("db-inbound");
        assert_eq!(shown_ids(&s), ["api", "db", "ledger", "pay", "report", "web"]);
        assert_eq!(lit_edges(&s), ["d01", "d06", "d07"], "Web shop's two shortest routes, via Order API's read and write");
        let s = scene("web-outbound");
        assert_eq!(s.impact.query().depth, 3);
        assert_eq!(lit_edges(&s), ["d01", "d06", "d07"]);
        let s = scene("api-both");
        let pay = &s.impact.shown().graph.nodes[s.impact.shown().graph.node_index("pay").expect("pay")];
        assert!(pay.note.contains("cycle"), "{}", pay.note);
        assert!(!shown_ids(&s).contains(&"search"));
        let s = scene("calls-only");
        assert_eq!(shown_ids(&s), ["api", "auth", "cat", "ledger", "pay", "search", "web"]);
        assert!(s.impact.shown().graph.edges.iter().all(|e| e.name.starts_with("calls")));
        let s = scene("truncated");
        assert!(s.impact.traversal().truncated);
        assert_eq!(s.impact.shown().graph.nodes.len(), 1 + SMALL_LIMIT);
        let s = scene("compare");
        let fraud = &s.impact.shown().graph.nodes[s.impact.shown().graph.node_index("fraud").expect("fraud")];
        assert!(fraud.note.ends_with("added in proposed"), "{}", fraud.note);
        assert!(s.impact.shown().graph.edges.iter().any(|e| e.id == "d21" && e.name.ends_with("added in proposed")));
        let s = scene("unknown");
        assert_eq!((s.impact.query().focus.as_str(), s.impact.back()), ("api", ["db".to_owned()].as_slice()));
        assert!(s.impact.shown().graph.nodes.iter().filter(|n| n.id != "api").all(|n| n.note.contains("impact unknown")));
    }

    #[test]
    fn the_pick_survives_a_refresh_and_goes_when_its_node_does() {
        let mut s = scene("db-inbound");
        s.impact.depth(-1);
        assert!(s.impact.picked().is_none(), "Web shop is two hops away: no longer shown, so no longer picked");
        s.impact.pick_node("api");
        s.impact.direction(Direction::Both);
        s.impact.depth(2);
        assert_eq!(s.impact.picked(), Some(&Picked::Node("api".into())));
        assert_eq!(s.impact.highlight().first().map(|&it| s.impact.shown().graph.properties(it)[0].value.clone()), Some("Order API".into()));
        impact_view::toggle_compare(&mut s);
        s.impact.pick_node("fraud");
        impact_view::toggle_compare(&mut s);
        assert!(s.impact.picked().is_none(), "Fraud check exists only in the proposed snapshot");
        impact_view::toggle_compare(&mut s);
        s.impact.pick_node("fraud");
        impact_view::focus_picked(&mut s);
        impact_view::toggle_compare(&mut s);
        assert_eq!(s.impact.query().focus, "db", "a focus missing from the baseline falls back to Orders DB");
    }

    #[test]
    fn depth_and_types_stay_in_range() {
        let mut s = Gallery::new();
        for _ in 0..10 {
            s.impact.depth(1);
        }
        assert_eq!(s.impact.query().depth, MAX_DEPTH);
        for _ in 0..10 {
            s.impact.depth(-1);
        }
        assert_eq!(s.impact.query().depth, 1);
        s.impact.toggle_type("reads");
        assert!(!s.impact.query().types.contains("reads") && s.impact.query().types.contains("writes"));
        s.impact.toggle_type("reads");
        assert!(s.impact.query().types.is_empty(), "all types followed again");
    }

    fn runtime(s: Gallery) -> Runtime<Gallery> {
        let mut rt = Runtime::new(s, view, (1180.0, 860.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    #[test]
    fn the_mouse_picks_and_keys_focus_go_back_and_change_depth() {
        let mut rt = runtime(Gallery::new());
        let e = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("diagram")).expect("the drawing");
        let (ox, oy) = (e.rect[0], e.rect[1]);
        let i = rt.state.impact.shown().graph.node_index("api").expect("api");
        let c = rt.state.impact.viewport().to_screen(rt.state.impact.shown().layout.nodes[i].center());
        rt.pointer_down(ox + c.x, oy + c.y);
        rt.pointer_up(ox + c.x, oy + c.y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.impact.picked(), Some(&Picked::Node("api".into())));
        assert_eq!(rt.state.impact.highlight().len(), 3, "Order API and both its edges into Orders DB");
        let press = |rt: &mut Runtime<Gallery>, t: &str| {
            rt.key(KeyEvent { key: Key::Text(t.into()), mods: rune::Mods::default() });
            rt.frame(1.0 / 60.0);
        };
        press(&mut rt, "f");
        assert_eq!(rt.state.impact.query().focus, "api");
        press(&mut rt, "]");
        assert_eq!(rt.state.impact.query().depth, 3);
        rt.key(KeyEvent { key: Key::Backspace, mods: rune::Mods::default() });
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.impact.query().focus, "db");
        assert!(rt.state.impact.back().is_empty());
        rt.key(KeyEvent { key: Key::Escape, mods: rune::Mods::default() });
        rt.frame(1.0 / 60.0);
        assert!(rt.state.impact.picked().is_none());
    }

    #[test]
    fn a_double_press_on_a_node_or_its_entry_makes_it_the_focus() {
        let mut rt = runtime(Gallery::new());
        let twice = |rt: &mut Runtime<Gallery>, key: &str| {
            let r = rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).expect("shown").rect;
            // The middle: the inspector above the list grows with the first press and moves it a little.
            let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            for _ in 0..2 {
                rt.pointer_down(x, y);
                rt.pointer_up(x, y);
                rt.frame(1.0 / 60.0);
            }
        };
        twice(&mut rt, "node-api");
        assert_eq!((rt.state.impact.query().focus.as_str(), rt.state.impact.back()), ("api", &["db".to_owned()][..]));
        twice(&mut rt, "shown-web");
        assert_eq!((rt.state.impact.query().focus.as_str(), rt.state.impact.back().len()), ("web", 2));
        twice(&mut rt, "node-web");
        assert_eq!(rt.state.impact.back().len(), 2, "the focus already: nothing to go back to");
    }
}
