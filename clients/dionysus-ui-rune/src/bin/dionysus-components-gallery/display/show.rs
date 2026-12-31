//! Avatars, badges, cards, code, empty places, keys, stand-ins and trees.

use super::super::{Gallery, state, states};
use dionysus_ui_rune::components::{Avatar, AvatarGroup, Badge, Card, CodeBlock, EmptyState, Kbd, Presence, Skeleton, BadgeTone, TreeView, Weight, glyph, icon_button, icons, loading, says, small, small_button, spinner, ui};
use dionysus_ui_rune::render::Skin;
use rune::{El, col, row, spacer, text};

pub fn avatars(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let line = |all: Vec<El>| row().w_full().flex_wrap().gap(12.0).center_y().children(all.into_iter().enumerate().map(|(i, e)| e.key(format!("a{i}"))));
    let names = ["Mara Lindqvist", "Ana Ruiz", "Tomé Okafor", "Cher", "Christopher Montgomery III", "🦊 Fox team", "Ines Vogel"];
    // A picture made here: a sky over a field.
    let picture = &s.display.picture;
    states(
        k,
        [
            state(k, "Initials, each on a colour of their own", line(names.map(|n| Avatar::new(n).build(k)).into())),
            state(k, "20, 24, 32 and 40 points", line([20.0, 24.0, 32.0, 40.0].map(|size| Avatar::new("Mara Lindqvist").size(size).presence(Presence::Online).build(k)).into())),
            state(k, "A picture, a workspace, nobody", line(vec![Avatar::new("Ana Ruiz").picture(Some(picture.clone())).presence(Presence::Away).build(k), Avatar::new("Hall B").square().presence(Presence::Busy).build(k), Avatar::new("").build(k)])),
            state(k, "Agents, the last two at work", line(["Scout", "Planner", "Reader", "Writer"].into_iter().enumerate().map(|(i, n)| Avatar::agent(n).working(i > 1).build(k)).collect())),
            state(k, "Groups", line(vec![AvatarGroup::new(names.map(Avatar::new).into()).build(k), AvatarGroup::new(vec![Avatar::agent("Scout"), Avatar::agent("Planner")]).total(120).size(24.0).build(k)])),
        ],
    )
}

pub fn badges(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let line = |all: Vec<Badge>| row().w_full().flex_wrap().gap(8.0).center_y().children(all.into_iter().enumerate().map(|(i, b)| b.style(s.style).build(k).key(format!("b{i}"))));
    let tones = [("Draft", BadgeTone::Neutral), ("Running", BadgeTone::Info), ("Done", BadgeTone::Success), ("Needs you", BadgeTone::Warning), ("Failed", BadgeTone::Danger), ("Beta", BadgeTone::Kind)];
    let all = |f: fn(Badge) -> Badge| tones.iter().map(|(w, t)| f(Badge::new(*w).tone(*t))).collect::<Vec<_>>();
    states(
        k,
        [
            state(k, "Tones", line(all(|b| b))),
            state(k, "Medium, with a dot", line(all(|b| b.medium().dot()))),
            state(k, "With an icon", line(vec![Badge::new("Search").icon(&icons::SEARCH), Badge::new("Checked").tone(BadgeTone::Success).icon(&icons::DONE), Badge::new("Late").tone(BadgeTone::Danger).icon(&icons::ERROR).medium()])),
            state(k, "Live", line(vec![Badge::new("Running").tone(BadgeTone::Info).live(), Badge::new("Recording").tone(BadgeTone::Danger).live().medium()])),
            state(k, "Counts", line(vec![Badge::count(3, 99), Badge::count(128, 99).tone(BadgeTone::Danger), Badge::count(1284, 9999).tone(BadgeTone::Info).medium()])),
            state(k, "Too long for its place", row().w(150.0).child(Badge::new("Waiting for the supplier to confirm").tone(BadgeTone::Warning).dot().style(s.style).build(k))),
        ],
    )
}

pub fn cards(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let note = |words: &str| text(words.to_owned()).font(small(400.0)).color(k.c.text_weak).truncate();
    let words = |words: &str| text(words.to_owned()).font(ui(400.0)).color(k.c.text_strong).wrap();
    let whole = Card::new("whole", "Cooling loop, hall B")
        .description("Four pumps and two heat exchangers")
        .icon(glyph(&icons::WRENCH, 16.0, k.c.text_weak))
        .action(icon_button(k, &icons::RETRY, "Read it again", 28.0))
        .body(words("Pump 4 runs at 82 % of its rated flow. Its seal was changed in March and is due again in the autumn."))
        .footer(row().w_full().gap(8.0).center_y().child(note("Read 4 minutes ago")).child(spacer()).child(small_button(k, "Dismiss", None, Weight::Quiet)).child(small_button(k, "Plan the work", None, Weight::Primary)))
        .style(s.style)
        .build(k);
    let pick = |i: usize, title: &str, words: &str, badge: Badge| Card::new(format!("pick{i}"), title).description(words).action(badge.style(s.style).build(k)).selected(s.display.picked == i).style(s.style).on_press(move |s: &mut Gallery, _| s.display.picked = i).build(k);
    states(
        k,
        [
            state(k, "Heading, content and footer", whole),
            state(
                k,
                "Cards to press, one picked",
                col()
                    .w_full()
                    .gap(12.0)
                    .child(pick(0, "Weekly report", "Every Monday at 8:00", Badge::new("On").tone(BadgeTone::Success)))
                    .child(pick(1, "Seal check", "When a pump passes 2,000 hours", Badge::new("Paused")))
                    .child(pick(2, "Price list", "On the first of the month", Badge::new("Failed").tone(BadgeTone::Danger))),
            ),
            state(k, "Title alone", Card::new("title", "Nothing planned").style(s.style).build(k)),
        ],
    )
}

const RUST: &str = r#"use pumps::{Pump, Seal};

/// Pumps whose seal is due, the oldest first.
pub fn due<'a>(all: &'a [Pump], limit: f64) -> Vec<&'a Pump> {
    let mut due: Vec<&Pump> = all.iter().filter(|p| p.seal.hours > limit).collect();
    due.sort_by(|a, b| b.seal.hours.total_cmp(&a.seal.hours)); // the seal decides, not the pump's own age
    println!("{} due", due.len());
    due
}
"#;

pub fn code(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let block = |i: usize, code: &'static str| CodeBlock::new(format!("code{i}"), code, &s.display.code[i], move |s: &mut Gallery| &mut s.display.code[i]).style(s.style);
    let json = r#"{"pump": 4, "flow": 0.82, "seal": {"hours": 2140, "due": true}, "note": "read by the night shift", "next": null}"#;
    states(
        k,
        [
            state(k, "Numbered, two lines marked, scrolling sideways", block(0, RUST).language("rust").file("src/due.rs").numbered().mark([5, 6]).build(k)),
            state(k, "Wrapped", block(1, json).language("json").wrapped().build(k)),
            state(k, "Scrolling inside past 120 points", block(2, RUST).language("rust").numbered().max_height(120.0).build(k)),
            state(k, "No copy button", block(3, "# read the twin, then plan\ndionysus read --pump 4 | tee \"$HOME/pump.json\"").language("bash").without_copy().build(k)),
        ],
    )
}

pub fn tree(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let view = || TreeView::new("Halls and pumps", |s: &Gallery| &s.display.tree, |s| &mut s.display.tree);
    states(k, [state(k, "Halls and their pumps", view().build(s, k).h(280.0).max_w(340.0)), state(k, "Without guides", view().without_guides().build(s, k).h(280.0).max_w(340.0))])
}

pub fn empty(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let first = || small_button(k, "Add a schedule", None, Weight::Secondary);
    states(
        k,
        [
            state(k, "With a first step", EmptyState::new("No schedules yet").text("Work that repeats shows up here, with the day it is due next.").action(first()).style(s.style).build(k)),
            state(k, "Bare, for a panel of its own", EmptyState::new("Nothing found").text("Try another word, or look in every hall.").icon(Some(&icons::SEARCH)).bare().style(s.style).build(k)),
            state(k, "Words alone", EmptyState::new("No messages").icon(None).style(s.style).build(k)),
        ],
    )
}

pub fn keys(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let line = |all: Vec<Kbd>| row().gap(10.0).center_y().children(all.into_iter().enumerate().map(|(i, b)| b.style(s.style).build(k).key(format!("k{i}"))));
    let all = |mac: bool| ["mod K", "mod shift P", "alt enter", "esc", "space", "up", "?"].map(|keys| Kbd::new(keys).mac(mac)).to_vec();
    let help = |words: &str, keys: &str| row().key(words.to_owned()).w_full().h(32.0).center_y().child(text(words.to_owned()).font(ui(400.0)).color(k.c.text_strong)).child(spacer()).child(Kbd::new(keys).medium().style(s.style).build(k));
    states(k, [state(k, "On a Mac", line(all(true))), state(k, "Elsewhere", line(all(false))), state(k, "Medium", line(all(true).into_iter().map(Kbd::medium).collect())), state(k, "In a list of help", col().w(320.0).child(help("Search everything", "mod K")).child(help("Next pump", "down")).child(help("Close", "esc")))])
}

pub fn skeletons(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let person = |i: usize, name: f32, words: f32| {
        let lines = col().grow(1.0).child(Skeleton::new().size(name, 10.0).line(20.0).build(k)).child(Skeleton::new().size(words, 8.0).line(16.0).build(k));
        row().key(format!("p{i}")).w_full().gap(12.0).center_y().child(Skeleton::round(32.0).build(k)).child(lines).child(Skeleton::new().size(64.0, 28.0).build(k))
    };
    let people = col().w_full().gap(16.0).child(person(0, 120.0, 210.0)).child(person(1, 90.0, 180.0)).child(person(2, 140.0, 240.0));
    let words = col().w_full().child(Skeleton::new().line(20.0).build(k)).child(Skeleton::new().line(20.0).build(k)).child(Skeleton::new().size(260.0, 12.0).line(20.0).build(k));
    states(k, [state(k, "People", loading(k, "Loading people", people)), state(k, "A paragraph", loading(k, "Loading the note", words)), state(k, "A picture", loading(k, "Loading the picture", Skeleton::new().size(240.0, 120.0).radius(k.geometry.card_radius).build(k)))])
}

pub fn spinners(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let beside = |words: &str| text(words.to_owned()).font(ui(400.0)).color(k.c.text_strong);
    states(
        k,
        [
            state(k, "12, 14, 16 and 24 points", row().gap(16.0).center_y().children([12.0, 14.0, 16.0, 24.0].map(|size| spinner(k, size, k.c.text_strong).key(format!("s{size}"))))),
            state(k, "In the colour of what it is about", row().gap(16.0).children([("a", k.accent), ("b", k.c.success.fg), ("c", k.c.danger.fg), ("d", k.c.text_weak)].map(|(key, ink)| spinner(k, 16.0, ink).key(key)))),
            state(k, "Beside words that say what runs", row().gap(8.0).center_y().child(spinner(k, 14.0, k.accent)).child(beside("Reading the twin"))),
            state(k, "Alone, named for a screen reader", row().child(says("Connecting")).child(spinner(k, 16.0, k.c.text_strong))),
        ],
    )
}
