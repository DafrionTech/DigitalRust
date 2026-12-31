//! Blocks and motion.

use super::connections::MARKS;
use super::{Gallery, Item, state, states};
use dionysus_ui_rune::components::blocks::{Logo, LogoMarquee, LogoMarqueeState, Names, Testimonial, TestimonialWall, TestimonialWallState};
use dionysus_ui_rune::components::motion::{Drift, GridBackground, GridState, NumberTicker, NumberTickerState, ShimmerLoader, TextReveal, TextRevealState};
use dionysus_ui_rune::components::{Weight, card, grouped, shimmer, small, small_button, ui};
use dionysus_ui_rune::render::Skin;
use rune::{El, TextStyle, Tx, col, row, text};

pub const ITEMS: &[Item] = &[
    Item { slug: "logo-marquee", name: "Logo marquee", draw: marquees },
    Item { slug: "testimonial-wall", name: "Testimonial wall", draw: wall },
    Item { slug: "grid-background", name: "Grid background", draw: grids },
    Item { slug: "number-ticker", name: "Number ticker", draw: tickers },
    Item { slug: "shimmer-loader", name: "Shimmer loader", draw: shimmers },
    Item { slug: "text-reveal", name: "Text reveal", draw: reveals },
];

/// What this group's items remember.
pub struct Demo {
    grid: GridState,
    small_grid: GridState,
    revenue: NumberTickerState,
    share: NumberTickerState,
    visits: NumberTickerState,
    headline: TextRevealState,
    letters: TextRevealState,
    strip: LogoMarqueeState,
    linked: LogoMarqueeState,
    rows: LogoMarqueeState,
    wall: TestimonialWallState,
    quotes: Vec<Testimonial>,
}

impl Default for Demo {
    fn default() -> Demo {
        Demo {
            grid: GridState::default(),
            small_grid: GridState::default(),
            revenue: NumberTickerState::new(48240.0),
            share: NumberTickerState::new(12.8).delay(0.15),
            visits: NumberTickerState::new(9984.0).delay(0.3),
            headline: TextRevealState::default(),
            letters: TextRevealState::default(),
            strip: LogoMarqueeState::new(),
            linked: LogoMarqueeState::new().speed(-30.0),
            rows: LogoMarqueeState::two_rows(),
            wall: TestimonialWallState::default(),
            quotes: quotes(),
        }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        // `|`, so every one of them is told the time.
        self.revenue.poll(now, tx) | self.share.poll(now, tx) | self.visits.poll(now, tx) | self.strip.poll(now, tx) | self.linked.poll(now, tx) | self.rows.poll(now, tx) | self.wall.poll(now, tx)
    }
}

fn grids(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.moving;
    let words = |title: &str, line: &str| {
        let title = text(title.to_owned()).font(TextStyle::new(22.0, 600.0).lh(28.0)).color(k.c.text_strong);
        col().w_full().h(260.0).center().gap(6.0).child(title).child(text(line.to_owned()).font(ui(400.0)).color(k.c.text_weak))
    };
    let large = GridBackground::new("grid", &d.grid, |s: &mut Gallery| &mut s.moving.grid).content(words("Every pump in one view", "Live from the plant floor, day and night")).build(k);
    let fine = GridBackground::new("fine", &d.small_grid, |s: &mut Gallery| &mut s.moving.small_grid).cell(20.0).drift(Drift::Up).ink(k.accent.alpha(0.22)).fade(0.95).on(k.ground).content(words("Built on one twin", "A smaller grid in the accent, drifting up")).build(k);
    states(k, [state(k, "On a panel, drifting to the lower left", card(k, "panel").w_full().padding(1.0).child(large.radius(k.geometry.card_radius - 1.0).clip_rounded(k.geometry.card_radius - 1.0))), state(k, "On the page, finer", fine)])
}

fn tickers(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.moving;
    let figure = |words: &str, e: El| card(k, words).grow(1.0).padding(16.0).gap(4.0).child(text(words.to_owned()).font(small(400.0)).color(k.c.text_weak)).child(e);
    let big = TextStyle::new(24.0, 600.0).lh(30.0);
    let revenue = NumberTicker::new("revenue", &d.revenue, |s: &mut Gallery| &mut s.moving.revenue).format(|v| format!("${}", grouped(v as u64))).font(big).build(k);
    let share = NumberTicker::new("share", &d.share, |s: &mut Gallery| &mut s.moving.share).format(|v| format!("{v:.1}%")).font(big).build(k);
    let visits = NumberTicker::new("visits", &d.visits, |s: &mut Gallery| &mut s.moving.visits).font(big).build(k);
    let change = |words: &str, by: f64| {
        small_button(k, words, None, Weight::Secondary).on_press(move |s: &mut Gallery| {
            let d = &mut s.moving;
            d.revenue.set(d.revenue.value() * (1.0 + 0.137 * by));
            d.share.set(d.share.value() + 1.9 * by);
            d.visits.set(d.visits.value() + 27.0 * by);
        })
    };
    let figures = row().w_full().gap(12.0).child(figure("Revenue", revenue)).child(figure("Share", share)).child(figure("Visits", visits));
    states(k, [state(k, "Counting in from zero, then rolling to a new value", col().w_full().gap(12.0).child(figures).child(row().gap(8.0).child(change("Up", 1.0)).child(change("Down", -1.0))))])
}

fn shimmers(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let post = card(k, "post").w_full().padding(16.0).child(
        ShimmerLoader::new("post", |b| {
            let who = row().w_full().gap(12.0).center_y().child(b.round(40.0)).child(col().gap(8.0).child(b.bar(140.0, 12.0)).child(b.bar(90.0, 10.0)));
            col().w_full().gap(16.0).child(who).child(b.line(120.0).radius(k.geometry.radius)).child(col().w_full().gap(8.0).child(b.line(12.0)).child(b.line(12.0)).child(b.bar(260.0, 12.0)))
        })
        .build(k),
    );
    let words = shimmer(k, "Thinking through the maintenance plan…", ui(500.0), k.c.text_weak, k.c.text_strong);
    states(k, [state(k, "One light across every block", post), state(k, "Words with a light passing over them", row().child(words))])
}

fn reveals(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.moving;
    let headline = TextReveal::new("headline", "Plan the shutdown before the pump decides it for you", &d.headline, |s: &mut Gallery| &mut s.moving.headline).heading().font(TextStyle::new(26.0, 600.0).lh(34.0)).build(k);
    let letters = TextReveal::new("letters", "Letter by letter, the same words arrive a little slower, and a longer line still wraps where it should.", &d.letters, |s: &mut Gallery| &mut s.moving.letters).letters().stagger(0.018).delay(0.3).font(ui(400.0)).ink(k.c.text_weak).build(k);
    let again = small_button(k, "Play again", None, Weight::Secondary).on_press(|s: &mut Gallery| {
        s.moving.headline.replay();
        s.moving.letters.replay();
    });
    states(k, [state(k, "Word by word", headline), state(k, "Letter by letter", letters), row().child(again)])
}

fn marquees(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.moving;
    let tints = [k.accent, k.c.success.fg, k.c.warning.fg, k.c.danger.fg, k.link, k.c.info.fg];
    let logos: Vec<Logo> = MARKS.iter().enumerate().map(|(i, m)| Logo::new(m.clone().tint(tints[i % tints.len()]))).collect();
    let linked: Vec<Logo> = logos.iter().map(|l| l.clone().link("https://example.com")).collect();
    let plain = LogoMarquee::new("strip", &logos, &d.strip, |s: &mut Gallery| &mut s.moving.strip).style(s.style).build(k);
    let links = LogoMarquee::new("linked", &linked, &d.linked, |s: &mut Gallery| &mut s.moving.linked).names(Names::Beside).style(s.style).build(k);
    let rows = LogoMarquee::new("rows", &logos, &d.rows, |s: &mut Gallery| &mut s.moving.rows).names(Names::Below).colours().gap(44.0).style(s.style).build(k);
    states(k, [state(k, "Marks alone, quiet until the pointer is over one", plain), state(k, "Links with their names beside them, to the right", links), state(k, "Two rows in their own colours", rows)])
}

fn quotes() -> Vec<Testimonial> {
    let q = Testimonial::new;
    vec![
        q("We found the failing seal two weeks before it would have stopped the line.", "Mara Lindqvist").at("Reliability engineer", "Northwind").stars(5).verified(),
        q("The twin is the first place I look in the morning. It tells me what changed overnight, who touched it, and what is worth walking over to see for myself.", "Tomas Okafor").at("Shift lead", "Halden").stars(5),
        q("Setup took an afternoon.", "Ines Duarte").at("Plant manager", "Orrery").stars(4),
        q("Our auditors asked for the history of one valve. I sent them a link.", "Jun Takeda").at("Quality", "Pellworth").verified(),
        q("I stopped keeping my own spreadsheet. That says more than any rating, because I have kept that spreadsheet since 2009.", "Ruth Abernathy").at("Maintenance planner", "Fernlea").stars(5),
        q("Clear, quick, and it never guesses.", "Emil Sørensen").at("Controls engineer", "Tidewater").stars(4),
        q("New people find their way round the plant before they have seen it. The drawings, the names on the doors and the names on the screen finally agree.", "Priya Raman").at("Training", "Hexham").stars(5).verified(),
        q("It survived our network, which is high praise.", "Lukas Brandt").at("Site IT", "Voltaro"),
    ]
}

fn wall(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.moving;
    let wall = TestimonialWall::new("wall", &d.quotes, &d.wall, |s: &mut Gallery| &mut s.moving.wall).style(s.style).build(k);
    col().w_full().max_w(960.0).child(state(k, "Columns that run against each other", wall))
}
