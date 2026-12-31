//! Illustrations.

use super::{Gallery, Item, state, states};
use dionysus_ui_rune::components::Avatar;
use dionysus_ui_rune::components::illustrations::{AgentTeam, AgentTeamState, CloudState, Cover, CoverFlow, CoverFlowState, EmptyCalendar, FrostCloud, GhostedChat, GlowCloud, Layer, LayerIcon, LayerStack, LayerStackState, LeadSourcing, Mark, Over, Region, RegionDach, RegionState, SideFolder, Sky, TabOverload, TeamAgent, TeamInvite};
use dionysus_ui_rune::render::Skin;
use rune::{El, Icon, Pixels, Tx, row};

/// A glyph on 16 units, in lines 1.4 wide.
macro_rules! glyph {
    ($name:ident, $body:literal) => {
        static $name: Icon = Icon { name: concat!("gallery-", stringify!($name)), view: 16.0, body: concat!(r#"<g fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">"#, $body, "</g>") };
    };
}
glyph!(COMPASS, r#"<circle cx="8" cy="8" r="6"/><path d="m10.6 5.4-1.6 3.6-3.6 1.6L7 7Z"/>"#);
glyph!(RINGS, r#"<circle cx="6" cy="8" r="3.6"/><circle cx="10" cy="8" r="3.6"/>"#);
glyph!(PEAKS, r#"<path d="m1.8 12.5 4-7.5 2.6 4.6 1.8-2.6 4 5.5Z"/>"#);
glyph!(BLOCKS, r#"<rect x="2.5" y="8.5" width="5" height="5" rx="1"/><rect x="8.5" y="8.5" width="5" height="5" rx="1"/><rect x="5.5" y="2.5" width="5" height="5" rx="1"/>"#);

fn marks() -> [Mark; 4] {
    [Mark::new("Northwind").icon(&COMPASS), Mark::new("Halden").icon(&PEAKS), Mark::new("Orrery").icon(&RINGS), Mark::new("Pellworth").icon(&BLOCKS)]
}

pub const ITEMS: &[Item] = &[
    Item { slug: "agent-team", name: "Agent team", draw: agent_team },
    Item { slug: "cover-flow", name: "Cover flow", draw: cover_flow },
    Item { slug: "empty-calendar", name: "Empty calendar", draw: empty_calendar },
    Item { slug: "frost-cloud", name: "Frost cloud", draw: frost_cloud },
    Item { slug: "ghosted-chat", name: "Ghosted chat", draw: ghosted_chat },
    Item { slug: "glow-cloud", name: "Glow cloud", draw: glow_cloud },
    Item { slug: "layer-stack", name: "Layer stack", draw: layer_stack },
    Item { slug: "lead-sourcing", name: "Lead sourcing", draw: lead_sourcing },
    Item { slug: "region-dach", name: "Region map", draw: region_dach },
    Item { slug: "side-folder", name: "Side folder", draw: side_folder },
    Item { slug: "tab-overload", name: "Tab overload", draw: tab_overload },
    Item { slug: "team-invite", name: "Team invite", draw: team_invite },
];

/// How wide a drawing is on its page.
const WIDE: f32 = 480.0;

/// What this group's items remember.
pub struct Demo {
    team: AgentTeamState,
    layers: LayerStackState,
    region: RegionState,
    flow: CoverFlowState,
    few: CoverFlowState,
    picture: Pixels,
    cloud: CloudState,
    second: CloudState,
    calendar: Over,
    chat: Over,
    folder: Over,
    tabs: Over,
}

impl Default for Demo {
    fn default() -> Demo {
        let layers = [("Site readings", "Sources", LayerIcon::Pulse), ("Cleaned and stored", "Data", LayerIcon::Database), ("Joined to the assets", "Links", LayerIcon::Plug), ("Rules raise events", "Alerts", LayerIcon::Bolt), ("Suggestions to check", "Assist", LayerIcon::Spark)];
        let picture = Pixels::new();
        picture.set(4, 4, [[120u8, 170, 230, 255], [170, 205, 240, 255], [120, 160, 90, 255], [80, 125, 70, 255]].map(|c| c.repeat(4)).concat());
        Demo { layers: LayerStackState::new(layers.map(|(title, hint, icon)| Layer::new(title, icon).hint(hint))), team: AgentTeamState::new("Build a team to follow up on new enquiries"), region: RegionState::new([Region::dach(), Region::united_states(), Region::brazil(), Region::japan()]), flow: CoverFlowState::new(11), few: CoverFlowState::new(3), picture, cloud: CloudState::default(), second: CloudState::default(), calendar: Over::default(), chat: Over::default(), folder: Over::default(), tabs: Over::default() }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        // `|`, so each is told the time.
        self.team.poll(now, tx) | self.layers.poll(now, tx) | self.cloud.poll(now, tx) | self.second.poll(now, tx) | self.flow.poll(now, tx) | self.few.poll(now, tx)
    }
}

fn empty_calendar(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    states(k, [state(k, "The card under the pointer moves", EmptyCalendar::new("calendar", &s.illustrations.calendar, |s: &mut Gallery| &mut s.illustrations.calendar).width(WIDE).build(k))])
}

fn ghosted_chat(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    states(k, [state(k, "The pointer brings the answer", GhostedChat::new("chat", &s.illustrations.chat, |s: &mut Gallery| &mut s.illustrations.chat).width(WIDE).build(k))])
}

fn side_folder(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    states(k, [state(k, "The pointer opens it", SideFolder::new("folder", &s.illustrations.folder, |s: &mut Gallery| &mut s.illustrations.folder).width(WIDE).build(k))])
}

fn tab_overload(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    states(k, [state(k, "The window under the pointer is lit", TabOverload::new("tabs", &s.illustrations.tabs, |s: &mut Gallery| &mut s.illustrations.tabs).width(WIDE).build(k))])
}

fn agent_team(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let [a, b, c, d] = marks();
    let team = [
        TeamAgent::new("Finds companies", Avatar::agent("Scout")).tools([a.clone(), b.clone()]),
        TeamAgent::new("Writes the first mail", Avatar::agent("Writer")).tools([c]),
        TeamAgent::new("Books meetings", Avatar::agent("Planner")).tools([d, Mark::new("Halden")]),
    ];
    states(k, [state(k, "Types, sends and starts over", AgentTeam::new("team", &s.illustrations.team, |s: &mut Gallery| &mut s.illustrations.team, team).width(WIDE).build(k))])
}

fn lead_sourcing(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let [a, b, c, _] = marks();
    let lettered = LeadSourcing::new("letters", Mark::new("Northwind"), ["Halden", "Orrery"].map(Mark::new)).width(240.0).build(k);
    states(k, [state(k, "With glyphs", LeadSourcing::new("leads", a, [b, c]).width(WIDE).build(k)), state(k, "Without: the first letter", lettered)])
}

fn team_invite(_: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    states(k, [state(k, "The third joins, again and again", TeamInvite::new("invite", ["Mara Lindqvist", "Ines Okafor", "Ruben Hale"].map(Avatar::new)).width(WIDE).build(k))])
}

fn layer_stack(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    states(k, [state(k, "Moves on its own until one is chosen", LayerStack::new("layers", &s.illustrations.layers, |s: &mut Gallery| &mut s.illustrations.layers).build(k))])
}

fn frost_cloud(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.illustrations;
    let bare = FrostCloud::new("bare", &d.second, |s: &mut Gallery| &mut s.illustrations.second).bare().width(240.0).build(k);
    let warm = FrostCloud::new("warm", &d.second, |s: &mut Gallery| &mut s.illustrations.second).sky(Sky::Warm).width(240.0).build(k);
    states(k, [state(k, "It looks at the pointer; press it", FrostCloud::new("cloud", &d.cloud, |s: &mut Gallery| &mut s.illustrations.cloud).build(k)), state(k, "A warm sky, and none", row().gap(24.0).child(warm).child(bare))])
}

fn glow_cloud(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.illustrations;
    let bare = GlowCloud::new("bare", &d.second, |s: &mut Gallery| &mut s.illustrations.second).bare().width(240.0).build(k);
    let cool = GlowCloud::new("cool", &d.second, |s: &mut Gallery| &mut s.illustrations.second).sky(Sky::Accent).width(240.0).build(k);
    states(k, [state(k, "It looks at the pointer; press it", GlowCloud::new("cloud", &d.cloud, |s: &mut Gallery| &mut s.illustrations.cloud).build(k)), state(k, "The accent's sky, and none", row().gap(24.0).child(cool).child(bare))])
}

fn region_dach(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    states(k, [state(k, "The menu changes the region", RegionDach::new("region", &s.illustrations.region, |s: &mut Gallery| &mut s.illustrations.region).build(k, layer))])
}

/// Covers drawn from a few plain shapes in the look's tones.
fn covers(k: &Skin, n: usize) -> Vec<Cover> {
    const NAMES: [(&str, &str); 11] = [("Low tide", "Harbour set"), ("North wind", "Field notes"), ("Slate", "Harbour set"), ("Signal hill", "Night drives"), ("Quarry road", "Field notes"), ("First light", "Harbour set"), ("Weir", "Night drives"), ("Salt marsh", "Field notes"), ("Long shadow", "Harbour set"), ("Beacon", "Night drives"), ("Ebb", "Field notes")];
    let tones = [k.accent, k.c.warning.fg, k.c.success.fg, k.c.danger.fg, k.link];
    let round = |x: f32, y: f32, r: f32| (0..40).map(move |i| i as f32 / 40.0 * std::f32::consts::TAU).map(move |a| [x + r * a.cos(), y + r * a.sin()]);
    let cover = |(i, (title, subtitle)): (usize, (&str, &str))| {
        let (tone, deep) = (tones[i % 5], tones[i % 5].mix(rune::Color::BLACK, 0.6));
        let c = Cover::new(title, deep.mix(tone, 0.25)).subtitle(subtitle);
        match i % 3 {
            0 => c.part(round(0.68, 0.32, 0.17), tone).part([[-0.1, 1.0], [-0.1, 0.72], [0.3, 0.5], [0.62, 0.74], [0.82, 0.62], [1.1, 0.8], [1.1, 1.0]], deep),
            1 => (0..4).fold(c, |c, n| c.part([[-0.1, 0.3 + 0.18 * n as f32], [1.1, 0.14 + 0.18 * n as f32], [1.1, 1.0], [-0.1, 1.0]], deep.mix(tone, 0.8 - 0.24 * n as f32))),
            _ => (0..4).fold(c, |c, n| c.part(round(0.5, 0.52, 0.4 - 0.1 * n as f32), if n % 2 == 0 { tone } else { deep })),
        }
    };
    NAMES.into_iter().take(n).enumerate().map(cover).collect()
}

fn cover_flow(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.illustrations;
    let flow = CoverFlow::new("flow", &covers(k, 11), &d.flow, |s: &mut Gallery| &mut s.illustrations.flow).build(k);
    let mut three = covers(k, 2);
    three.push(Cover::new("Haze", k.surface).subtitle("A picture").picture(d.picture.clone()));
    let few = CoverFlow::new("few", &three, &d.few, |s: &mut Gallery| &mut s.illustrations.few).name("Three covers").width(360.0).build(k);
    states(k, [state(k, "Drag, flick, press, or use the arrow keys", flow), state(k, "A few, in a narrow place; the last is a picture", few)])
}
