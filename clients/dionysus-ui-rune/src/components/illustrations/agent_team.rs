//! Agent team: a request types itself and is sent; dashed lines run down from it to three agents,
//! who come in one after the other with their role and their tools, and the scene starts over.

use super::super::motion::run::Sight;
use super::super::{Avatar, Lens, ease};
use super::Mark;
use super::stage::{curve, dashes, glow, online, paper, person, picture, shade, sheet};
use crate::render::Skin;
use rune::{Anim, Beat, Curve, Cycle, Easing, El, Sequence, Shape, Spring, TextStyle, Transition, Tx, canvas, el, row, text};
use std::cell::Cell;
use std::rc::Rc;

const SIZE: [f32; 2] = [600.0, 400.0];
/// Seconds a letter takes, and the wait before the first.
const LETTER: f64 = 0.022;
const WAIT: f64 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd)]
enum Phase {
    #[default]
    Typing,
    Sent,
    Team,
    Leaving,
}

/// What the request says, and how far the scene is.
#[derive(Clone, Debug, Default)]
pub struct AgentTeamState {
    request: String,
    since: Option<f64>,
    typed: usize,
    phase: Phase,
    /// Whether the look it was last drawn in allows loops; without them nothing needs a clock.
    loops: Cell<bool>,
    sight: Sight,
}

impl AgentTeamState {
    /// The first poll starts the scene.
    pub fn new(request: impl Into<String>) -> AgentTeamState {
        AgentTeamState { request: request.into(), ..AgentTeamState::default() }
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        if !self.sight.on(now, tx) || !self.loops.get() {
            self.since = None;
            return false;
        }
        let letters = self.request.chars().count();
        let sent = WAIT + LETTER * letters as f64 + 0.42;
        let (team, leaving) = (sent + 0.385, sent + 4.28);
        let mut t = now - *self.since.get_or_insert(now);
        if t >= leaving + 0.6 {
            (self.since, t) = (Some(now), 0.0);
        }
        let typed = (((t - WAIT) / LETTER + 1e-6).floor().max(0.0) as usize).min(letters);
        let phase = match t {
            _ if t < sent => Phase::Typing,
            _ if t < team => Phase::Sent,
            _ if t < leaving => Phase::Team,
            _ => Phase::Leaving,
        };
        let next = match phase {
            Phase::Typing if typed < letters => WAIT + LETTER * (typed + 1) as f64,
            Phase::Typing => sent,
            Phase::Sent => team,
            Phase::Team => leaving,
            Phase::Leaving => leaving + 0.6,
        };
        tx.wake_at(now - t + next);
        let changed = (typed, phase) != (self.typed, self.phase);
        if phase != self.phase {
            tx.animated();
        }
        (self.typed, self.phase) = (typed, phase);
        changed
    }
}

/// One of the three.
#[derive(Clone)]
pub struct TeamAgent {
    role: String,
    who: Avatar,
    tools: Vec<Mark>,
}

impl TeamAgent {
    pub fn new(role: impl Into<String>, who: Avatar) -> TeamAgent {
        TeamAgent { role: role.into(), who, tools: Vec::new() }
    }

    /// The tools it works with; the first two are drawn.
    pub fn tools(mut self, tools: impl IntoIterator<Item = Mark>) -> Self {
        self.tools = tools.into_iter().collect();
        self
    }
}

/// The drawing; a builder that ends in [`AgentTeam::build`].
pub struct AgentTeam<'a, S> {
    key: String,
    state: &'a AgentTeamState,
    at: Lens<S, AgentTeamState>,
    team: [TeamAgent; 3],
    label: String,
    width: f32,
}

impl<'a, S: 'static> AgentTeam<'a, S> {
    /// The three agents from left to right.
    pub fn new(key: impl Into<String>, state: &'a AgentTeamState, at: impl Fn(&mut S) -> &mut AgentTeamState + 'static, team: [TeamAgent; 3]) -> Self {
        let label = format!("A request, \"{}\", builds a team of three agents: {}", state.request, team.iter().map(|m| m.role.as_str()).collect::<Vec<_>>().join(", "));
        AgentTeam { key: key.into(), state, at: Rc::new(at), team, label, width: 360.0 }
    }

    /// What a screen reader says of the picture.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    /// 360 points unless said, and two thirds as high.
    pub fn width(mut self, points: f32) -> Self {
        self.width = points;
        self
    }

    pub fn build(self, k: &Skin) -> El {
        let loops = k.motion.continuous;
        self.state.loops.set(loops);
        let (phase, typed) = if loops { (self.state.phase, self.state.typed) } else { (Phase::Team, usize::MAX) };
        let (sent, leaving) = (phase == Phase::Sent || phase == Phase::Team, phase == Phase::Leaving);
        let fades = |e: El| e.opacity(if leaving { 0.0 } else { 1.0 }).opacity_motion(ease(k, 0.5));

        let lines = (0..3).filter(|_| phase >= Phase::Sent).map(|i| {
            let x = 102.0 + 198.0 * i as f32;
            let dashed = dashes(&curve([300.0, 110.0], [300.0, 162.0], [x, 152.0], [x, 198.0]), 6.0, 7.23).into_iter().fold(Shape::new(), |s, d| s.stroke(d, 2.4, k.divider));
            canvas(dashed).key(format!("line{i}")).absolute(0.0, 0.0).size(SIZE[0], SIZE[1]).transition(Transition::draw()).transition_motion(Curve::tween(0.7, Easing::cubic(0.7, 0.0, 0.25, 1.0)), Anim::INSTANT)
        });
        let lines = fades(el().key("lines").absolute(0.0, 0.0).size(SIZE[0], SIZE[1]).children(lines));
        let halo = glow(k, [300.0, 86.0, 200.0, 34.0], 22.0, 0.3).key("halo").opacity(if sent { 1.0 } else { 0.0 }).opacity_motion(ease(k, 0.7)).scale(if sent { 1.0 } else { 0.9 }).scale_motion(ease(k, 0.9));
        let agents = self.team.iter().enumerate().filter(|_| phase >= Phase::Team).map(|(i, m)| fades(agent(k, i, m)));
        let e = picture(&self.key, &self.label, SIZE, self.width, [lines, halo, request(k, &self.state.request, typed, phase)].into_iter().chain(agents));
        let at = self.at;
        Sight::watch(e, &self.key, move |s: &mut S| &mut at(s).sight)
    }
}

/// The request in its pill, with the button that sends it.
fn request(k: &Skin, words: &str, typed: usize, phase: Phase) -> El {
    const PRESS: &[Beat] = &[Beat::new(0.0), Beat::new(0.15).scale(0.86), Beat::new(0.38)];
    const BLINK: Cycle = Cycle { period: 1.0, phase: 0.0, stops: &[(0.0, 1.0), (0.5, 1.0), (0.5, 0.0), (1.0, 0.0)], still: 0.0, fps: 10.0 };
    const ROOM: f32 = 304.0;
    let font = TextStyle::new(15.0, 400.0).lh(20.0);
    let shown: String = words.chars().take(typed).collect();
    // A long request keeps its newest letters in view.
    let long = rune::text::measure(&shown, &[], font, None).0;
    let caret = el().key("caret").absolute(long + 2.0, 2.0).size(1.6, 17.0).fill(k.c.text_strong).cycle(BLINK).motion(Spring::NONE);
    let line = el().key("typed").absolute((ROOM - 5.0 - long).min(0.0), 0.0).size(long + 5.0, 20.0).motion(Spring::NONE).child(text(shown).font(font).color(k.c.text_strong).nowrap()).child(caret);
    let line = el().key("words").absolute(20.0, 16.0).size(ROOM, 20.0).clip_soft(0.0).child(line).opacity(if phase == Phase::Leaving { 0.0 } else { 1.0 }).opacity_motion(ease(k, 0.4));
    let up = Shape::new().stroke_svg("M9 13.9V4.1M4.9 8.25 9 4.1l4.1 4.15", 1.7, rune::LineCap::Round, k.c.text_contrast);
    let send = el().key(if phase == Phase::Sent { "sending" } else { "send" }).transition(Transition::none()).absolute(336.0, 8.0).size(36.0, 36.0).radius(18.0).fill(k.accent).child(canvas(up).absolute(9.0, 9.0).size(18.0, 18.0));
    let send = if phase == Phase::Sent { send.sequence(Sequence::new(PRESS)) } else { send };
    sheet(k, [110.0, 60.0, 380.0, 52.0], 26.0).key("request").box_shadow(shade(k, 9.0)).child(line).child(send)
}

/// Agent `i`: a portrait, then the role in a pill with the tools before it.
fn agent(k: &Skin, i: usize, m: &TeamAgent) -> El {
    let spring = |seconds: f32| -> Anim { if k.motion.overlay > 0.0 { Curve::tween(seconds, Easing::cubic(0.34, 1.4, 0.64, 1.0)).into() } else { Anim::INSTANT } };
    let come = |e: El, how: Transition, seconds: f32, delay: f32| {
        if k.motion.overlay > 0.0 { e.transition(Transition::asymmetric(how, Transition::none())).transition_motion(spring(seconds), Anim::INSTANT).enter_delay(0.16 * i as f32 + delay) } else { e }
    };
    let rise = || Transition::offset(0.0, 10.0).combined(Transition::opacity());
    let there = come(online(k), Transition::scale(0.0).allow_small_scale(), 0.42, 0.36);
    let face = come(person(k, &m.who, [92.0, 42.0], Some(there)).key("face"), rise(), 0.52, 0.0);
    let tools = m.tools.iter().take(2).enumerate().map(|(n, tool)| {
        let e = el().key(format!("tool{n}")).size(26.0, 26.0).radius(13.0).center().fill(paper(k)).border(1.0, k.divider).child(tool.draw(15.0, k.c.text_strong));
        if n > 0 { e.ml(-8.0) } else { e }
    });
    let tools = (!m.tools.is_empty()).then(|| row().key("tools").children(tools));
    let role = row().key("role").h(42.0).max_w(184.0).pl(if m.tools.is_empty() { 15.0 } else { 7.0 }).pr(15.0).gap(9.0).center_y().radius(21.0).fill(paper(k)).border(1.0, k.divider).box_shadow(shade(k, 9.0));
    let role = role.children(tools).child(text(m.role.clone()).font(TextStyle::new(12.5, 500.0).lh(18.0)).color(k.c.text_strong).truncate().shrink().min_w(0.0));
    let role = come(role, rise(), 0.52, 0.12);
    el().key(format!("agent{i}")).absolute(10.0 + 198.0 * i as f32, 196.0).size(184.0, 140.0).child(face).child(row().key("under").absolute(0.0, 98.0).w(184.0).justify_center().child(role))
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::Cx;

    fn build<S: 'static>(s: &AgentTeamState, at: fn(&mut S) -> &mut AgentTeamState, k: &Skin) -> El {
        let team = ["Finds companies", "Writes the first mail", "Books the meeting"].map(|r| TeamAgent::new(r, Avatar::agent(r)).tools([Mark::new("Orrery"), Mark::new("Halden"), Mark::new("Third")]));
        el().child(AgentTeam::new("team", s, at, team).width(600.0).build(k))
    }

    fn open(request: &str, view: fn(&AgentTeamState, &mut Cx<AgentTeamState>) -> El) -> Window<AgentTeamState> {
        window(AgentTeamState::new(request), view, |s, now, tx| s.poll(now, tx))
    }

    #[test]
    fn the_request_types_itself_then_the_team_comes_and_it_starts_over() {
        let mut w = open("Build a team", |s, _| build(s, |s: &mut AgentTeamState| s, &skin()));
        assert!(!w.shows("Finds companies ") && !w.drawn().contains(&"Finds companies".to_owned()));
        w.wait(WAIT + 5.5 * LETTER);
        assert!(w.drawn().iter().any(|t| "Build a team".starts_with(t.as_str()) && t.len() > 2 && t.len() < 12), "{:?}", w.drawn());
        w.wait(2.5);
        let drawn = w.drawn();
        assert!(["Build a team", "Finds companies", "Books the meeting", "O", "H"].iter().all(|t| drawn.contains(&(*t).to_owned())), "{drawn:?}");
        assert!(!drawn.contains(&"T".to_owned()), "two tools at most");
        w.wait(3.3);
        assert!(!w.drawn().contains(&"Finds companies".to_owned()), "a new round: {:?}", w.drawn());
    }

    #[test]
    fn a_look_without_loops_shows_the_finished_team_and_asks_for_no_clock() {
        let mut w = open("Build a team", |s, _| build(s, |s: &mut AgentTeamState| s, &still()));
        assert!(w.drawn().contains(&"Books the meeting".to_owned()));
        w.wait(2.0);
        assert_eq!((w.rt.state.since, w.rt.state.typed), (None, 0));
        assert_eq!(w.read(), ["Image A request, \"Build a team\", builds a team of three agents: Finds companies, Writes the first mail, Books the meeting"]);
    }

    #[test]
    fn a_long_request_keeps_its_end_in_view() {
        let mut w = open(&"many words ".repeat(12), |s, _| build(s, |s: &mut AgentTeamState| s, &skin()));
        w.wait(WAIT + 140.0 * LETTER);
        let r = |key: &str| w.rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap().rect;
        let (words, typed) = (r("words"), r("typed"));
        assert!(typed[0] < words[0] && (typed[0] + typed[2] - words[0] - words[2]).abs() < 1.0, "{typed:?} in {words:?}");
    }

    #[test]
    fn nothing_is_typed_off_the_page() {
        let mut w = window((AgentTeamState::new("Build a team"), false), |s, _| if s.1 { el() } else { build(&s.0, |s: &mut (AgentTeamState, bool)| &mut s.0, &skin()) }, |s, now, tx| s.0.poll(now, tx));
        w.wait(WAIT + 4.5 * LETTER);
        w.rt.update(|s, _| s.1 = true);
        w.wait(2.2);
        assert_eq!(w.rt.state.0.since, None);
        w.rt.update(|s, _| s.1 = false);
        w.wait(3.0);
        assert!(w.drawn().contains(&"Books the meeting".to_owned()), "it starts over");
    }
}
