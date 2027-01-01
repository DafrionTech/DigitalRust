//! DigitalRust #60: the SemanticCompass gallery. An invented shelf of papers, people, topics and
//! data sets, seen from one of them: neighbours grouped by relationship, or by the role of the
//! node at the other end, both described by this small host. One paper is cited by 24 others, so
//! its group overflows. The host is in memory: it answers what is proposed and lists every event
//! it hears. The widget is [`compass_view`].
//! `cargo run --bin dionysus-compass-gallery`; headless: `-- --scene NAME --snap out.png`.

#![forbid(unsafe_code)]

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_ui_rune::compass_view::{self, CompassView, HasCompass, act};
use dionysus_ui_rune::render::{Skin, heading};
use dionysus_visualization::compass::{Compass, CompassEvent, by_relationship, by_role, papers};
use dionysus_visualization::edit::{GraphHost, HostAnswer, ItemId};
use dionysus_visualization::{EdgeKind, Item};
use rune::{AppSpec, Cx, El, LiveRegion, col, row, text};
use rune_kit::{Button, ButtonVariant, Card};

const SIZE: (f32, f32) = (780.0, 620.0);
const PANEL_W: f32 = 380.0;

struct Gallery {
    look: Look,
    host: GraphHost,
    view: CompassView,
    by_role: bool,
    /// What the host heard, newest last.
    heard: Vec<String>,
}

impl HasCompass for Gallery {
    fn compass(&self) -> &CompassView {
        &self.view
    }

    fn compass_mut(&mut self) -> &mut CompassView {
        &mut self.view
    }

    fn on_compass(&mut self, event: CompassEvent) {
        let c = &self.view.compass;
        let g = &c.snapshot().graph;
        let name = |item: &ItemId| match item.find(g) {
            Some(Item::Node(i)) => g.nodes[i].name.clone(),
            Some(Item::Edge(i)) => g.edges[i].title(g),
            None => "something gone".to_owned(),
        };
        let line = match &event {
            CompassEvent::Selected(Some(item)) => format!("Selected {}", name(item)),
            CompassEvent::Selected(None) => "Selected nothing".to_owned(),
            CompassEvent::Recentred { from, to } => format!("Focus: {} to {}", c.name(from), c.name(to)),
            CompassEvent::Open(item) => format!("Open {}", name(item)),
            CompassEvent::Inspect(item) => format!("Inspect {}", name(item)),
            CompassEvent::Edit(item) => format!("Edit {}: this host has no editor", name(item)),
            CompassEvent::Proposed { proposal, at } => {
                let title = proposal.title(g);
                match self.host.answer(proposal, *at) {
                    HostAnswer::Accepted { revision } => {
                        self.view.compass.load(self.host.current.clone());
                        format!("{title}: accepted, revision {}", revision.0)
                    }
                    HostAnswer::Refused { reason } => format!("{title}: refused, {reason}"),
                    HostAnswer::Stale { current } => format!("{title}: stale, the model is at revision {}", current.0),
                }
            }
        };
        self.heard.push(line);
        let over = self.heard.len().saturating_sub(6);
        self.heard.drain(..over);
    }
}

impl Gallery {
    fn new() -> Gallery {
        let host = GraphHost::new(papers());
        let mut compass = Compass::new(host.current.clone(), by_relationship(), "survey").expect("the fixture has the survey");
        (compass.connect_as, compass.editable) = (Some((EdgeKind::Link, "cites".into())), true);
        Gallery { look: Look::default(), host, view: CompassView::new(compass, SIZE), by_role: false, heard: Vec::new() }
    }

    fn classify(&mut self, by_role_now: bool) {
        self.by_role = by_role_now;
        act(self, |c| c.regroup(if by_role_now { by_role() } else { by_relationship() }));
    }

    fn select(&mut self, id: &str) {
        act(self, |c| c.select(c.frame().graph.node_index(id).map(Item::Node)));
    }

    fn light(&mut self) {
        self.look = Look::new(ThemeId::EnterpriseLight, Appearance::Light);
    }
}

fn view(s: &Gallery, cx: &mut Cx<Gallery>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    cx.reduced_motion(look.motion.reduced || look.motion.energy_saving);
    let k = &Skin::new(look);
    let choice = |label: &str, on: bool, f: fn(&mut Gallery)| {
        Button::new(if on { format!("✓ {label}") } else { label.to_owned() }).variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Outline }).on_press(f).build(k).press_on_return().label(format!("{label}, {}", if on { "on" } else { "off" }))
    };
    let extra = vec![
        choice("Group by relationship", !s.by_role, |s| s.classify(false)),
        choice("Group by role", s.by_role, |s| s.classify(true)),
        choice("Reduced motion", s.look.motion.reduced, |s| s.look.motion.reduced ^= true),
    ];
    let heard = s.heard.iter().map(|e| text(e.clone()).color(k.c.text_strong).wrap());
    let events = Card::new().title("What the host heard", None).child(col().role("list").label("Compass events").gap(k.s(4.0)).children(heard).live_region(LiveRegion::Polite)).build(k).key("events").w(PANEL_W);
    let panels = col().gap(k.s(12.0)).child(compass_view::search::<Gallery>(&s.view, k, PANEL_W)).child(compass_view::details::<Gallery>(&s.view, k, PANEL_W)).child(events);
    col()
        .key("gallery")
        .w_full()
        .h_full()
        .fill(k.c.page)
        .padding(k.s(20.0))
        .gap(k.s(12.0))
        .scroll(rune::ScrollSpec { stick_bottom: false })
        .child(heading("Semantic compass gallery", k))
        .child(compass_view::controls::<Gallery>(&s.view, k, extra))
        .child(row().w_full().flex_wrap().gap(k.s(16.0)).align_y(rune::Align::Start).child(compass_view::canvas(s, k)).child(panels))
        .child(
            text("Arrows select the next node that way, F makes it the focus (as a double press does), Backspace goes back and Shift+Backspace forward. O opens, I inspects, P pins, E edits, C connects. Shift+arrows pan, + and − zoom, 0 fits, Escape clears.")
                .font(k.ty.small)
                .color(k.c.text_weak)
                .wrap(),
        )
}

type Scene = fn(&mut Gallery);

const SCENES: &[(&str, Scene)] = &[
    // By relationship: "Cited by" holds 24 and shows 6; citations two hops deep.
    ("relationship", |s| s.select("force")),
    ("relationship-light", |s| {
        s.light();
        s.select("force");
    }),
    // The same neighbourhood by the role of the node at the other end.
    ("role", |s| s.classify(true)),
    ("role-light", |s| {
        s.light();
        s.classify(true);
    }),
    // All 24, and one of them pinned.
    ("expanded-light", |s| {
        s.light();
        act(s, |c| c.toggle_pin("study-20"));
        act(s, |c| c.toggle_group("cited-by"));
        s.select("study-20");
    }),
    // Two steps away and one back: Back and Forward both lead somewhere.
    ("history", |s| {
        act(s, |c| c.recentre("force"));
        act(s, |c| c.recentre("chen"));
        act(s, |c| c.back());
    }),
    // Citations not followed.
    ("filtered-light", |s| {
        s.light();
        act(s, |c| c.toggle_type("cites"));
    }),
    ("search", |s| s.view.query.text = "corpus".into()),
    // A connection proposed and accepted: "Force layouts" cites "Layered layouts" now.
    ("connected", |s| {
        s.select("force");
        act(s, Compass::connect);
        s.select("layered");
        act(s, Compass::connect);
    }),
];

fn main() {
    let spec = AppSpec { scenes: SCENES, ..AppSpec::new("Semantic compass gallery", (1240.0, 900.0), Gallery::new, view) };
    rune::App::new(spec).run();
}

/// The widget in a host, by pointer and by keys through Rune.
#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    const FRAME: f64 = 1.0 / 60.0;

    fn scene(name: &str) -> Gallery {
        let mut s = Gallery::new();
        SCENES.iter().find(|(n, _)| *n == name).map(|(_, f)| *f).expect("a scene")(&mut s);
        s
    }

    fn runtime(s: Gallery) -> Runtime<Gallery> {
        let mut rt = Runtime::new(s, view, (1240.0, 900.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    fn press(rt: &mut Runtime<Gallery>, key: Key, shift: bool) {
        rt.key(KeyEvent { key, mods: Mods { shift, ..Mods::default() } });
        rt.frame(FRAME);
    }

    fn letter(rt: &mut Runtime<Gallery>, t: &str) {
        press(rt, Key::Text(t.into()), false);
    }

    fn rect(rt: &Runtime<Gallery>, key: &str) -> [f32; 4] {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("{key} is shown")).rect
    }

    fn click(rt: &mut Runtime<Gallery>, key: &str, times: usize) {
        let r = rect(rt, key);
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        for _ in 0..times {
            rt.pointer_down(x, y);
            rt.pointer_up(x, y);
            rt.frame(FRAME);
        }
        // What moved is at rest before the next press.
        for _ in 0..90 {
            rt.frame(FRAME);
        }
    }

    fn compass(rt: &Runtime<Gallery>) -> &Compass {
        &rt.state.view.compass
    }

    #[test]
    fn every_scene_shows_what_it_says() {
        for (name, _) in SCENES {
            let s = scene(name);
            assert!(s.view.viewport().zoom >= compass_view::READABLE_ZOOM, "{name} is readable");
            runtime(s);
        }
        assert!(scene("relationship").view.compass.frame().groups[0].overflows());
        assert!(scene("role").view.compass.frame().groups.iter().any(|p| p.title.starts_with("Journals")));
        assert_eq!(scene("expanded-light").view.compass.frame().groups[0].members.len(), 24);
        let s = scene("history");
        assert_eq!((s.view.compass.focus(), s.view.compass.earlier().len(), s.view.compass.later().len()), ("force", 1, 1));
        assert!(scene("filtered-light").view.compass.frame().groups.iter().all(|p| !p.title.starts_with("Cite")));
        let s = scene("connected");
        assert_eq!(s.host.current.revision.0, 2);
        assert!(s.heard.last().unwrap().contains("accepted"), "{:?}", s.heard);
    }

    #[test]
    fn the_keyboard_alone_selects_recentres_goes_back_and_expands() {
        let mut rt = runtime(Gallery::new());
        rt.update(|_, tx| tx.focus("compass", true));
        rt.frame(FRAME);
        press(&mut rt, Key::Down, false);
        let first = compass(&rt).selected().cloned().expect("a node below the focus");
        letter(&mut rt, "f");
        assert_eq!(ItemId::Node(compass(&rt).focus().into()), first);
        // The keyboard is still in the drawing, on the new focus.
        press(&mut rt, Key::Backspace, false);
        assert_eq!(compass(&rt).focus(), "survey");
        press(&mut rt, Key::Backspace, true);
        assert_eq!(ItemId::Node(compass(&rt).focus().into()), first);
        press(&mut rt, Key::Backspace, false);
        press(&mut rt, Key::Left, false);
        for t in ["p", "o", "i", "e"] {
            letter(&mut rt, t);
        }
        assert_eq!(compass(&rt).pins().len(), 1);
        for word in ["Open", "Inspect", "Edit"] {
            assert!(rt.state.heard.iter().any(|h| h.starts_with(word)), "{word}: {:?}", rt.state.heard);
        }
        press(&mut rt, Key::Escape, false);
        assert!(compass(&rt).selected().is_none());
        assert_eq!(rt.state.host.current.revision.0, 1, "nothing was written");
        rt.update(|_, tx| tx.focus("compass", true));
        rt.frame(FRAME);
        // Tab: the focus, then the first group's heading. Return shows all of it.
        press(&mut rt, Key::Tab, false);
        press(&mut rt, Key::Tab, false);
        press(&mut rt, Key::Enter, false);
        assert_eq!(compass(&rt).frame().groups[0].members.len(), 24);
    }

    #[test]
    fn the_pointer_selects_recentres_and_expands() {
        let mut rt = runtime(Gallery::new());
        click(&mut rt, "node-force", 1);
        assert_eq!(compass(&rt).selected(), Some(&ItemId::Node("force".into())));
        assert_eq!(rt.state.heard, ["Selected Force layouts"], "one press, one event");
        click(&mut rt, "group-cited-by", 1);
        assert_eq!(compass(&rt).frame().groups[0].members.len(), 24);
        click(&mut rt, "group-cited-by", 1);
        click(&mut rt, "node-layered", 2);
        assert_eq!((compass(&rt).focus(), compass(&rt).earlier()), ("layered", &["survey".to_owned()][..]));
        click(&mut rt, "compass-back", 1);
        assert_eq!(compass(&rt).focus(), "survey");
        // A search finds a node that is no neighbour; its result becomes the focus.
        rt.update(|s, _| s.view.query.text = "timing".into());
        rt.frame(FRAME);
        click(&mut rt, "found-timings", 1);
        assert_eq!(compass(&rt).focus(), "timings");
    }

    /// How far `node-force` is from its place in the frame that makes it the focus.
    fn to_go(reduced: bool, animated: bool) -> f32 {
        let mut s = Gallery::new();
        s.look.motion.reduced = reduced;
        s.view.animated = animated;
        let mut rt = runtime(s);
        click(&mut rt, "node-force", 1);
        letter(&mut rt, "f");
        assert_eq!(compass(&rt).focus(), "force");
        let e = rt.elements().into_iter().find(|e| e.key.as_deref() == Some("node-force")).expect("the focus");
        (e.rect[0] - e.target[0]).abs() + (e.rect[1] - e.target[1]).abs()
    }

    #[test]
    fn a_new_focus_glides_to_the_middle_but_not_under_reduced_motion() {
        assert!(to_go(false, true) > 10.0);
        assert!(to_go(true, true) < 0.5, "reduced motion");
        assert!(to_go(false, false) < 0.5, "switched off by the host");
    }
}
