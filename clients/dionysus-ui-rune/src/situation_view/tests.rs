use super::*;
use crate::components::testing::{Window, still, window};
use dionysus_visualization::situation::example::{NOW, exercise, island};
use rune::{Cx, Key};

struct Host {
    s: Situation,
    state: SituationState,
    now: f64,
    base: BaseMap,
    done: Vec<String>,
}

fn view(h: &Host, _: &mut Cx<Host>) -> El {
    let act = |label: &str, allowed| Act::new(label, allowed, |h: &mut Host, id, _: &mut Tx| h.done.push(id.to_owned()));
    let acts = vec![act("Send a message", Some(true)), act("Close the call", Some(false)), act("Assign", None)];
    SituationView::new("situation", &h.s, &h.state, h.now, |h: &mut Host| &mut h.state).base(&h.base).actions(acts).build(&still())
}

/// The exercise in a window 520 points wide, or 1240 with `wide`.
fn open(s: Situation, wide: bool) -> Window<Host> {
    let mut state = SituationState::default();
    state.update(&s, NOW);
    let mut w = window(Host { s, state, now: NOW, base: island(), done: Vec::new() }, view, |_, _, _| false);
    if wide {
        w.rt.set_viewport((1240.0, 800.0), 1.0);
    }
    w.wait(0.2);
    w
}

/// The names of the controls on the map whose key begins with `kind`.
fn on_map(w: &Window<Host>, kind: &str) -> Vec<String> {
    let mark = |e: &rune::ElementInfo| e.key.as_deref().is_some_and(|k| k.starts_with(kind));
    w.rt.elements().iter().filter(|e| !e.exiting && mark(e)).filter_map(|e| e.label.as_ref().map(|l| l.to_string())).collect()
}

#[test]
fn it_says_who_needs_help_where_everyone_is_and_how_old_that_is() {
    let w = open(exercise(), true);
    for words in ["Needs help", "6 live", "2 silent", "1 without a position", "Up to date", "Invented map, not a real place"] {
        assert!(w.shows(words), "{words}: {:#?}", w.drawn());
    }
    assert!(w.shows("Mayday: Heron, SOS: fallen, cannot walk. 3 calls in all."), "a screen reader hears the gravest call");
    let marks = on_map(&w, "mark-");
    assert!(marks.contains(&"Heron, Mayday, SOS: fallen, cannot walk, live, reported 2 min ago".to_owned()), "{marks:#?}");
    assert!(marks.contains(&"Wren, Search 1, silent, reported 34 min ago".to_owned()), "{marks:#?}");
    assert!(w.shows("Falcon, No position: location is off, 2 min ago"), "who has no position is in the list");
    assert!(!marks.iter().any(|m| m.starts_with("Falcon")));
}

#[test]
fn no_switch_or_search_hides_a_call_for_help() {
    let mut w = open(exercise(), true);
    for layer in ["Team", "Events", "Zones", "Markers", "Sensors"] {
        // The tabs have the same names and stand later; the switches are the toolbar's.
        let at = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some(layer) && e.key.as_deref().is_some_and(|k| k.starts_with("layers-"))).expect(layer).rect;
        w.rt.pointer_down(at[0] + 10.0, at[1] + 10.0);
        w.rt.pointer_up(at[0] + 10.0, at[1] + 10.0);
        w.rt.frame(0.0);
    }
    w.rt.state.state.find("nobody");
    w.wait(0.1);
    assert!(Layer::ALL.iter().all(|l| !w.rt.state.state.shows(*l)));
    let mut marks: Vec<String> = on_map(&w, "mark-").into_iter().map(|m| m.split(',').next().unwrap_or_default().to_owned()).collect();
    marks.sort();
    assert_eq!(marks, ["Heron", "Medicine needed", "Water in the cellar"]);
    assert!(on_map(&w, "zone-").is_empty());
    assert_eq!(on_map(&w, "call-").len(), 3);
    assert!(w.shows("Nothing in team has that in it"));
}

#[test]
fn an_earlier_picture_is_never_shown_as_the_present_one() {
    let mut w = open(exercise(), true);
    w.rt.state.s.link = Link::Lost { since: NOW };
    w.rt.state.now = NOW + 380.0;
    w.wait(0.1);
    assert!(w.shows("The server is out of reach. This is the picture from 12:00 UTC (6 min ago). It may have changed since."));
    assert!(w.shows("Out of reach") && !w.shows("Up to date"));
    assert!(!w.shows("6 live"), "nobody can say who is live");
    let marks = on_map(&w, "mark-");
    assert!(!marks.is_empty() && marks.iter().all(|m| !m.contains(", live")), "{marks:#?}");
    // Without calls, silence is not good news either.
    w.rt.state.s.items.clear();
    w.wait(0.1);
    assert!(w.shows("None in the last picture. Newer calls cannot be seen from here."));
}

#[test]
fn nothing_received_yet_is_not_an_empty_picture() {
    let w = open(Situation::default(), true);
    assert!(w.shows("Waiting for the first picture") && w.shows("Not known yet.") && !w.shows("No open calls for help."));
    let w = open(Situation { link: Link::Live, ..Situation::default() }, true);
    assert!(w.shows("No open calls for help.") && w.shows("Nobody has reported"));
}

#[test]
fn a_picked_report_shows_its_age_and_only_what_is_allowed() {
    let mut w = open(exercise(), true);
    w.press("Wren, Silent, Search 1, 34 min ago");
    w.wait(0.1);
    assert_eq!(w.rt.state.state.selected(), Some("t-wren"));
    assert!(w.shows("11:26 UTC (34 min ago)") && w.shows("Silent"));
    assert!(w.shows("Send a message"));
    assert!(!w.shows("Close the call"), "refused");
    assert!(!w.shows("Assign"), "not known to be allowed");
    w.press("Send a message");
    assert_eq!(w.rt.state.done, ["t-wren"]);
    w.press("Back to the lists");
    w.wait(0.1);
    assert_eq!(w.rt.state.state.selected(), None);
}

#[test]
fn what_left_the_picture_is_said_to_have_left() {
    let mut w = open(exercise(), true);
    w.press("Wren, Silent, Search 1, 34 min ago");
    let mut next = exercise();
    next.items.retain(|i| i.id != "t-wren");
    let camera = *w.rt.state.state.map.camera().expect("laid out");
    w.rt.state.state.update(&next, NOW);
    w.rt.state.s = next;
    w.wait(0.1);
    assert!(w.shows("This is no longer in the picture."));
    assert!(!w.shows("Send a message"));
    assert_eq!(w.rt.state.state.map.camera(), Some(&camera), "a new picture leaves the map where it was");
}

#[test]
fn marks_are_reached_and_picked_by_keyboard() {
    let mut w = open(exercise(), true);
    let name = "Heron, Mayday, SOS: fallen, cannot walk, live, reported 2 min ago";
    w.tab_to(name);
    w.key(Key::Enter);
    w.wait(0.1);
    assert_eq!(w.rt.state.state.selected(), Some("t-heron"));
    assert!(w.shows("within 40 m") && w.shows("Fallen, leg injured, cannot walk"));
}

#[test]
fn a_group_comes_apart_when_the_map_comes_closer() {
    let mut w = open(exercise(), true);
    let groups = on_map(&w, "group-");
    assert_eq!(groups, ["2 team here, press to come closer"]);
    w.press(&groups[0]);
    w.wait(0.1);
    assert!(on_map(&w, "group-").is_empty());
    let marks = on_map(&w, "mark-");
    assert!(marks.iter().any(|m| m.starts_with("Drone 1")) && marks.iter().any(|m| m.starts_with("Otter")), "{marks:#?}");
}

#[test]
fn a_narrow_window_puts_the_panel_under_the_map_and_folds_the_switches() {
    let mut w = open(exercise(), false);
    let rect = |w: &Window<Host>, key: &str| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no {key}")).rect;
    let (map, panel) = (rect(&w, "map"), rect(&w, "panel"));
    assert!(panel[1] >= map[1] + map[3] - 1.0 && (panel[2] - 520.0).abs() < 1.0, "{map:?} {panel:?}");
    w.press("Layers");
    w.wait(0.1);
    w.rt.state.state.show_layer(Layer::Zones, false);
    w.press("Close the layers");
    w.wait(0.1);
    assert!(w.shows("Layers, 1 off"));
    w.rt.state.s.link = Link::Lost { since: NOW };
    w.wait(0.1);
    let banner = w.rt.elements().into_iter().find(|e| e.text.as_ref().is_some_and(|t| t.starts_with("The server is out of reach"))).expect("the banner").rect;
    assert!(banner[2] <= 520.0 && banner[3] > 30.0, "it wraps: {banner:?}");
}

/// What is pressed is at least the theme's touch target, for a gloved finger.
#[test]
fn what_is_pressed_on_the_map_is_large_enough() {
    let mut w = open(exercise(), true);
    let mut seen = w.rt.elements();
    w.press("Wren, Silent, Search 1, 34 min ago");
    w.wait(0.1);
    seen.extend(w.rt.elements().into_iter().filter(|e| e.label.as_deref().is_some_and(|l| ["Send a message", "Show on the map", "Back to the lists"].contains(&l))));
    let named = ["Send a message", "Show on the map", "Back to the lists"];
    let small: Vec<_> = seen
        .into_iter()
        .filter(|e| e.label.as_deref().is_some_and(|l| named.contains(&l)) || e.key.as_deref().is_some_and(|k| ["mark-", "group-", "zoom-", "show-all", "layers-", "call-", "list-t-", "lists-", "zone-"].iter().any(|p| k.starts_with(p))) && e.label.is_some())
        .filter(|e| e.rect[2] < 44.0 || e.rect[3] < 44.0)
        .map(|e| (e.label.map(|l| l.to_string()), e.rect))
        .collect();
    assert!(small.is_empty(), "{small:?}");
}

#[test]
fn a_long_list_draws_only_what_is_near() {
    let mut s = exercise();
    for n in 0..3_000 {
        s.items.push(Item::new(format!("c-{n}"), Layer::Team, dionysus_visualization::situation::Symbol::Person, format!("Walker {n}"), None, NOW));
    }
    let mut w = open(s, true);
    let rows = on_map(&w, "list-").len();
    assert!((8..200).contains(&rows), "{rows}");
    assert!(w.shows("3,009"), "the tab counts them all");
    let zones = w.rt.elements().into_iter().find(|e| e.label.as_deref() == Some("Zones, 2")).expect("the last tab").rect;
    assert!(zones[0] + zones[2] <= 1240.0, "and leaves room for the last: {zones:?}");
    w.rt.state.state.find("walker 2999");
    w.wait(0.1);
    assert_eq!(on_map(&w, "list-"), ["Walker 2999, No position, now"]);
}

/// ADR-034: every control answers a press while it is held, the marks on the map too.
#[test]
fn every_control_changes_colour_while_it_is_pressed() {
    for wide in [true, false] {
        let mut w = open(exercise(), wide);
        if !wide {
            // Close enough that no mark lies over the middle of another, whose press it would take.
            w.rt.state.state.map.zoom(2.0);
            w.wait(0.1);
        }
        assert_eq!(crate::pressed::silent(&mut w.rt), Vec::<String>::new());
        w.rt.state.state.select(&exercise(), Some("t-wren"));
        w.wait(0.1);
        assert_eq!(crate::pressed::silent(&mut w.rt), Vec::<String>::new());
    }
}

/// ADR-037 decision 6: marks, calls for help and the grid never wait for a map.
#[cfg(feature = "map")]
#[test]
fn what_is_reported_shows_with_a_map_with_none_and_outside_of_it() {
    use crate::map_packs::Packs;
    fn on_packs(h: &(Host, Packs), _: &mut Cx<(Host, Packs)>) -> El {
        SituationView::new("situation", &h.0.s, &h.0.state, h.0.now, |h: &mut (Host, Packs)| &mut h.0.state).packs(&h.1).build(&still())
    }
    let dir = std::env::temp_dir().join(format!("dionysus-situation-{}", std::process::id()));
    let pack = |name: &str, bounds| Packs::read([crate::tiny_pack::write(&dir, name, bounds, "4.15.2")]);
    for (packs, says) in [(Packs::default(), "No map on this device"), (pack("elsewhere", [-66.5, 43.3, -59.6, 47.1]), "No map here"), (pack("island", [-20.5, -32.5, -19.5, -31.5]), "© OpenStreetMap contributors")] {
        let mut state = SituationState::default();
        state.update(&exercise(), NOW);
        let host = Host { s: exercise(), state, now: NOW, base: island(), done: Vec::new() };
        let mut w = window((host, packs), on_packs, |_, _, _| false);
        w.rt.set_viewport((1240.0, 800.0), 1.0);
        w.wait(0.2);
        assert!(w.shows(says), "{says}: {:#?}", w.drawn());
        let keys: Vec<String> = w.rt.elements().iter().filter_map(|e| e.key.as_ref().map(|k| k.to_string())).collect();
        for call in ["mark-t-heron", "call-t-heron"] {
            assert!(keys.iter().any(|k| k == call), "{says}, {call}: {keys:?}");
        }
        assert!(w.shows("32.00° S"), "{says}: the grid");
        assert_eq!(crate::pressed::silent(&mut w.rt), Vec::<String>::new());
    }
    std::fs::remove_dir_all(dir).expect("remove the packs");
}

/// ADR-037: a fit leaves the map's notices clear of every mark and its name, and without one it is
/// what it was.
#[cfg(feature = "map")]
#[test]
fn what_the_map_shows_starts_clear_of_its_notices() {
    use crate::map_packs::Packs;
    use dionysus_map_pack::Refusal;
    fn on_packs(h: &(Host, Packs), _: &mut Cx<(Host, Packs)>) -> El {
        SituationView::new("situation", &h.0.s, &h.0.state, h.0.now, |h: &mut (Host, Packs)| &mut h.0.state).packs(&h.1).build(&still())
    }
    let dir = std::env::temp_dir().join(format!("dionysus-situation-clear-{}", std::process::id()));
    let pack = |name: &str, bounds| Packs::read([crate::tiny_pack::write(&dir, name, bounds, "4.15.2")]);
    let refused = |n: usize| (0..n).map(|n| (format!("old-harbour-{n}.pmtiles"), Refusal::Schema("\"old-harbour\" version 3.7.0".into()))).collect::<Vec<_>>();
    let island = || pack("island", [-21.0, -33.0, -19.0, -31.0]);
    let elsewhere = || pack("elsewhere", [-66.5, 43.3, -59.6, 47.1]);
    for (width, height) in [(375.0, 812.0), (700.0, 900.0), (1240.0, 800.0)] {
        for (packs, n) in [(island(), 0), (island(), 1), (island(), 5), (elsewhere(), 0), (elsewhere(), 1), (elsewhere(), 5), (Packs::default(), 0), (Packs::default(), 1)] {
            let at = format!("{width} wide, {} open, {n} refused", packs.files.len());
            let mut state = SituationState::default();
            state.update(&exercise(), NOW);
            let host = Host { s: exercise(), state, now: NOW, base: BaseMap::default(), done: Vec::new() };
            let mut w = window((host, Packs { refused: refused(n), ..packs }), on_packs, |_, _, _| false);
            w.rt.set_viewport((width, height), 1.0);
            w.wait(1.0);
            let all = w.rt.elements();
            let rect = |e: &rune::ElementInfo| Rect { x: e.rect[0], y: e.rect[1], w: e.rect[2], h: e.rect[3] };
            let notice = all.iter().find(|e| !e.exiting && e.key.as_deref() == Some("map-notices")).map(rect);
            let state = &w.rt.state.0.state.map;
            let camera = *state.camera().expect("laid out");
            assert_eq!(notice.is_some(), w.shows("No map") || n > 0, "{at}");
            if notice.is_none() {
                // The room for the switches, folded or open.
                let before = [84.0, 108.0].map(|top| Camera::fit_in(camera.size(), &exercise().places(NOW), [top, 72.0, 72.0, 56.0]));
                assert!(before.contains(&camera), "{at}: {camera:?}");
            }
            let names: Vec<String> = exercise().items.iter().map(|i| i.name.clone()).collect();
            let map = all.iter().find(|e| e.key.as_deref() == Some("map")).map(rect).expect("the map");
            let on_it = |e: &&rune::ElementInfo| {
                let mark = e.key.as_deref().is_some_and(|k| k.starts_with("mark-") || k.starts_with("group-"));
                let name = e.text.as_ref().is_some_and(|t| t.ends_with(" silent") || names.iter().any(|n| t.starts_with(n.as_str())));
                (mark || name) && e.path.contains("/map/")
            };
            let marks: Vec<_> = all.iter().filter(on_it).collect();
            assert!(marks.len() > 10, "{at}: {}", marks.len());
            for e in marks {
                let r = rect(e);
                assert!(!notice.is_some_and(|n| overlap(&r, &n)), "{at}: {:?} {:?} {r:?} under {notice:?}", e.key, e.text);
                assert!(r.y >= map.y && r.y + r.h <= map.y + map.h, "{at}: {r:?} on {map:?}");
            }
        }
    }
    std::fs::remove_dir_all(dir).expect("remove the packs");
}
