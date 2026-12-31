//! Integration beam: the product in the middle, the tools that send to it on one side and those that
//! receive from it on the other, joined by curved beams. In rounds, light runs from the senders into
//! the product and on to the receivers, and each arrival makes its target glow. A press on a tool
//! pauses its beam; the pointer over it brings the beam forward. In a narrow place the tools stand
//! above and below.

use super::super::motion::run::Sight;
use super::super::{Lens, Moment, ease, figures, glide, pressable, rise, says, small};
use super::Mark;
use super::mark::tile;
use super::streak::Streak;
use crate::render::Skin;
use rune::shape::Path;
use rune::{Beat, Color, El, LineCap, Live, LoopSpec, Sequence, Shape, Transition, Tx, canvas, el, row, text};
use std::rc::Rc;
use std::time::Duration;

/// Seconds a light travels, between two of one wave, and of quiet between two rounds.
const TRAVEL: f64 = 1.5;
const STAGGER: f64 = 0.28;
const REST: f64 = 1.5;
/// An arrival's glow, and the name shown after a press.
const GLOW: f64 = 0.76;
const FLASH: f64 = 1.4;

/// One tool's beam.
#[derive(Default)]
struct Beam {
    off: bool,
    streak: Streak,
    start: Option<f64>,
    /// Its tile's glow; the product's is with the first beam of those that end there.
    arrived: Option<f64>,
    glow: Glow,
}

struct Glow {
    shown: Live<f32>,
    scale: Live<f32>,
}

impl Default for Glow {
    fn default() -> Self {
        Glow { shown: Live::new(0.0), scale: Live::new(1.0) }
    }
}

impl Glow {
    /// At `t` of its time, 0 to 1.
    fn put(&self, t: f32) {
        let (shown, scale) = if t < 0.3 { (t / 0.3, 0.96 + 0.04 * t / 0.3) } else { ((1.0 - t) / 0.7, 1.0 + 0.14 * (t - 0.3) / 0.7) };
        self.shown.set(shown.max(0.0));
        self.scale.set(scale);
    }
}

/// Which tools are paused, and where the light is.
pub struct IntegrationBeamState {
    beams: Vec<Beam>,
    senders: usize,
    hub: (Option<f64>, Glow),
    /// When the next round starts, and when the light of this one is in the middle and gone.
    next: Option<f64>,
    busy: (f64, f64),
    syncing: bool,
    over: Option<usize>,
    pressed: usize,
    flash: Moment,
    width: f32,
    sight: Sight,
    still: bool,
}

impl IntegrationBeamState {
    /// For this many tools on each side, all of them connected.
    pub fn new(senders: usize, receivers: usize) -> IntegrationBeamState {
        IntegrationBeamState { beams: (0..senders + receivers).map(|_| Beam::default()).collect(), senders, hub: (None, Glow::default()), next: None, busy: (0.0, 0.0), syncing: false, over: None, pressed: 0, flash: Moment::default(), width: 0.0, sight: Sight::default(), still: false }
    }

    /// Whether tool `i` is connected, the senders first.
    pub fn is_on(&self, i: usize) -> bool {
        self.beams.get(i).is_some_and(|b| !b.off)
    }

    pub fn set_on(&mut self, i: usize, on: bool) {
        if let Some(b) = self.beams.get_mut(i) {
            b.off = !on;
        }
    }

    fn connected(&self) -> usize {
        self.beams.iter().filter(|b| !b.off).count()
    }

    /// Moves the light on; `true` when what the drawing says has changed.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let mut changed = self.flash.poll(now, tx);
        if self.still || !self.sight.on(now, tx) || self.connected() == 0 {
            self.beams.iter_mut().for_each(|b| {
                (b.start, b.arrived) = (None, None);
                b.streak.hide();
                b.glow.put(1.0);
            });
            (self.next, self.hub.0) = (None, None);
            self.hub.1.put(1.0);
            return changed | std::mem::take(&mut self.syncing);
        }
        let next = *self.next.get_or_insert(now + 0.4);
        if now >= next {
            self.round(now);
        }
        let mut runs = false;
        for i in 0..self.beams.len() {
            let sends = i < self.senders;
            let b = &mut self.beams[i];
            match b.start {
                Some(_) if b.off => {
                    b.start = None;
                    b.streak.hide();
                }
                Some(start) if now - start >= TRAVEL => {
                    b.start = None;
                    b.streak.hide();
                    if sends { self.hub.0 = Some(now) } else { b.arrived = Some(now) }
                    runs = true;
                }
                Some(start) => {
                    runs = true;
                    if now >= start {
                        // The light glides in and out, and is gone once its tail is at the end.
                        let t = (1.0 - (std::f64::consts::PI * (now - start) / TRAVEL).cos()) as f32 / 2.0;
                        const LONG: f32 = 0.42;
                        let head = t * (1.0 + LONG);
                        b.streak.put(head - LONG, head, 1.0);
                    }
                }
                None => {}
            }
        }
        let glows = self.beams.iter_mut().map(|b| (&mut b.arrived, &b.glow)).chain([(&mut self.hub.0, &self.hub.1)]);
        for (since, glow) in glows {
            if let Some(from) = *since {
                let t = ((now - from) / GLOW).min(1.0);
                glow.put(t as f32);
                *since = (t < 1.0).then_some(from);
                runs = true;
            }
        }
        let syncing = now >= self.busy.0 && now < self.busy.1;
        changed |= std::mem::replace(&mut self.syncing, syncing) != syncing;
        if changed {
            tx.animated();
        }
        if runs { tx.wake_after(Duration::ZERO) } else { tx.wake_at(self.next.unwrap_or(now)) }
        changed
    }

    /// Starts a round: the senders one after another, the receivers as the first light arrives.
    fn round(&mut self, now: f64) {
        let (ins, outs): (Vec<usize>, Vec<usize>) = (0..self.beams.len()).filter(|i| !self.beams[*i].off).partition(|i| *i < self.senders);
        let out = if ins.is_empty() { now } else { now + TRAVEL };
        let mut end = now;
        for (list, from) in [(ins, now), (outs, out)] {
            for (n, i) in list.into_iter().enumerate() {
                let start = from + n as f64 * STAGGER;
                self.beams[i].start = Some(start);
                end = f64::max(end, start + TRAVEL);
            }
        }
        (self.busy, self.next) = ((out, end), Some(end + REST));
    }
}

/// The drawing for an [`IntegrationBeamState`], as wide as its place.
pub struct IntegrationBeam<'a, S> {
    key: String,
    tools: Vec<Mark>,
    center: Mark,
    state: &'a IntegrationBeamState,
    at: Lens<S, IntegrationBeamState>,
    label: String,
}

/// Where everything stands: the middles of the tools and of the product, and the sizes.
struct Plan {
    tools: Vec<[f32; 2]>,
    hub: [f32; 2],
    tool: f32,
    size: [f32; 2],
    stacked: bool,
}

impl<'a, S: 'static> IntegrationBeam<'a, S> {
    /// `senders` and `receivers` as many as the state was made for; three of each look best.
    pub fn new(key: impl Into<String>, center: Mark, senders: &[Mark], receivers: &[Mark], state: &'a IntegrationBeamState, at: impl Fn(&mut S) -> &mut IntegrationBeamState + 'static) -> Self {
        let tools = [senders, receivers].concat();
        let label = format!("{} connected to {}", center.name(), tools.iter().map(Mark::name).collect::<Vec<_>>().join(", "));
        IntegrationBeam { key: key.into(), tools, center, state, at: Rc::new(at), label }
    }

    /// What the drawing shows, for a screen reader; the names in it unless said.
    pub fn label(mut self, words: impl Into<String>) -> Self {
        self.label = words.into();
        self
    }

    fn plan(&self) -> Plan {
        let (w, n, senders) = (self.state.width, self.tools.len(), self.state.senders.min(self.tools.len()));
        let sides = [senders, n - senders];
        let of = |i: usize| if i < senders { (0, i, sides[0]) } else { (1, i - senders, sides[1]) };
        if w < 460.0 {
            // Each side is a row; many tools in it are smaller rather than cut off.
            let gap = (w * 0.04).clamp(8.0, 34.0);
            let most = sides[0].max(sides[1]).max(1) as f32;
            let tool = ((w - gap * (most - 1.0)) / most).clamp(36.0, 56.0);
            let tall = tool * 2.0 + 76.0 + 78.0 * 2.0;
            let place = |i: usize| {
                let (side, i, n) = of(i);
                [w / 2.0 + (i as f32 - (n as f32 - 1.0) / 2.0) * (tool + gap), if side == 0 { tool / 2.0 } else { tall - tool / 2.0 }]
            };
            return Plan { tools: (0..n).map(place).collect(), hub: [w / 2.0, tall / 2.0], tool, size: [w, tall], stacked: true };
        }
        let tall = (sides[0].max(sides[1]) as f32 * 86.0 - 26.0 + 12.0).max(168.0);
        let place = |i: usize| {
            let (side, i, n) = of(i);
            [if side == 0 { 30.0 } else { w - 30.0 }, tall / 2.0 + (i as f32 - (n as f32 - 1.0) / 2.0) * 86.0]
        };
        Plan { tools: (0..n).map(place).collect(), hub: [w / 2.0, tall / 2.0], tool: 60.0, size: [w, tall], stacked: false }
    }

    pub fn build(self, k: &Skin) -> El {
        let (st, still) = (self.state, !k.motion.continuous);
        let p = self.plan();
        let (sized, seen, mount) = (self.at.clone(), self.at.clone(), self.at.clone());
        let e = el().key(self.key.clone()).w_full().h(p.size[1]).role("group").label(self.label.clone());
        let e = e.on_layout_tx(move |s: &mut S, [_, _, w, _], tx| {
            if std::mem::replace(&mut sized(s).width, w) == w {
                tx.live_only();
            }
        });
        let e = Sight::watch(e, &self.key, move |s: &mut S| &mut seen(s).sight);
        if st.width <= 0.0 {
            return e;
        }
        let lines = (0..self.tools.len()).map(|i| self.beam(i, &p, k));
        let art = el().key(if still { "still" } else { "moving" }).absolute(0.0, 0.0).size(p.size[0], p.size[1]).a11y_hidden();
        let art = art.on_mount(move |s: &mut S, _| mount(s).still = still).children(lines);
        let tools = (0..self.tools.len()).map(|i| self.tool(i, &p, k));
        let said = self.tools.get(st.pressed).filter(|_| st.flash.shows()).map_or_else(String::new, |t| {
            format!("{} {}. {} of {} connected.", t.name(), if st.is_on(st.pressed) { "connected" } else { "paused" }, st.connected(), self.tools.len())
        });
        e.child(art).child(self.hub(&p, k)).children(tools).child(says(said))
    }

    fn beam(&self, i: usize, p: &Plan, k: &Skin) -> El {
        let st = self.state;
        let (tool, on, over) = (p.tools[i], st.is_on(i), st.over == Some(i));
        let (a, b) = if i < st.senders { (tool, p.hub) } else { (p.hub, tool) };
        // It leaves and enters each tile straight, in the direction of the light.
        let (c, d) = if p.stacked { ([a[0], (a[1] + b[1]) / 2.0], [b[0], (a[1] + b[1]) / 2.0]) } else { ([(a[0] + b[0]) / 2.0, a[1]], [(a[0] + b[0]) / 2.0, b[1]]) };
        let mut line = Shape::new();
        if on {
            line = line.stroke_path(&Path::new().move_to(a).cubic_to(c, d, b), 1.5, LineCap::Butt, if over { k.accent.alpha(0.7) } else { k.c.border_strong.alpha(0.45) });
        } else {
            // Short dashes for a paused one.
            let long = (b[0] - a[0]).hypot(b[1] - a[1]) * 1.1;
            let n = (long / 7.0) as usize;
            let point = |t: f32| [0, 1].map(|x| (1.0 - t).powi(3) * a[x] + 3.0 * t * (1.0 - t).powi(2) * c[x] + 3.0 * t * t * (1.0 - t) * d[x] + t.powi(3) * b[x]);
            for j in 0..n {
                let t = j as f32 / n as f32;
                line = line.line(point(t), point(t + 0.35 / n as f32), 1.5, LineCap::Butt, k.c.text_weak.alpha(0.7));
            }
        }
        let back = st.over.is_some() && !over;
        let whole = |e: El| e.absolute(0.0, 0.0).size(p.size[0], p.size[1]);
        let light = st.beams.get(i).filter(|_| on && k.motion.continuous).map(|s| s.streak.draw("light".into(), &Path::new().move_to(a).cubic_to(c, d, b), p.size, 2.0, k.accent));
        whole(el()).key(format!("beam{i}")).opacity(if back { 0.35 } else { 1.0 }).opacity_motion(ease(k, 0.3)).child(whole(canvas(line))).children(light)
    }

    fn tool(&self, i: usize, p: &Plan, k: &Skin) -> El {
        let (st, m, [x, y], d) = (self.state, &self.tools[i], p.tools[i], p.tool);
        let on = st.is_on(i);
        let (press, hover, focus) = (self.at.clone(), self.at.clone(), self.at.clone());
        let label = format!("{}, {}", m.name(), if on { "connected" } else { "paused" });
        let face = tile(k, d, d, d * 0.3);
        let face = if on { face } else { face.fill(k.surface) };
        let over = move |s: &mut IntegrationBeamState, on: bool| {
            if on {
                s.over = Some(i);
            } else if s.over == Some(i) {
                s.over = None;
            }
        };
        let e = pressable(face, k, label).key(format!("{}-tool{i}", self.key)).absolute(x - d / 2.0, y - d / 2.0).checked(on);
        let e = k.held(e).on_press_tx(move |s: &mut S, tx| {
            let st = press(s);
            let on = st.is_on(i);
            st.set_on(i, !on);
            st.pressed = i;
            st.flash.start(FLASH, tx);
        });
        let e = e.on_hover_change(move |s: &mut S, on, _| over(hover(s), on)).on_focus_change(move |s: &mut S, on, tx| over(focus(s), on && tx.focus_visible()));
        let ink = if on { m.ink(k) } else { k.c.text_weak.alpha(0.5) };
        let glow = st.beams.get(i).filter(|_| on && k.motion.continuous).map(|b| ring_of(&b.glow, d, d * 0.3, k.accent));
        let named = st.over == Some(i) || (st.flash.shows() && st.pressed == i);
        e.children(glow).child(m.draw(d * 0.46, ink)).children(named.then(|| self.name(i, on, p, k)))
    }

    /// The tool's name beside it, towards the middle, so that it never leaves the drawing.
    fn name(&self, i: usize, on: bool, p: &Plan, k: &Skin) -> El {
        let (sends, d) = (i < self.state.senders, p.tool);
        let words = if on { self.tools[i].name().to_owned() } else { format!("{} · Paused", self.tools[i].name()) };
        let chip = row().h(26.0).px(9.0).center_y().radius(8.0).fill(k.c.text_strong).child(text(words).font(small(500.0)).color(k.surface));
        let e = row().key("name").a11y_hidden().unselectable().raise().transition(rise(k, 0.0));
        // A box wide enough for any name, with the chip at its near end.
        let e = match (p.stacked, sends) {
            (false, true) => e.absolute(d + 10.0, d / 2.0 - 13.0).w(200.0),
            (false, false) => e.absolute(-210.0, d / 2.0 - 13.0).w(200.0).justify_end(),
            (true, true) => e.absolute(d / 2.0 - 100.0, d + 8.0).w(200.0).justify_center(),
            (true, false) => e.absolute(d / 2.0 - 100.0, -34.0).w(200.0).justify_center(),
        };
        e.child(chip)
    }

    fn hub(&self, p: &Plan, k: &Skin) -> El {
        let st = self.state;
        let d = if p.stacked { 76.0 } else { 80.0 };
        let dark = k.c.text_strong;
        let glow = k.motion.continuous.then(|| ring_of(&st.hub.1, d, 24.0, k.accent));
        let face = tile(k, d, d, 24.0).key("hub").absolute(p.hub[0] - d / 2.0, p.hub[1] - d / 2.0).fill(dark).border(1.0, dark);
        let face = face.children(glow).child(self.center.draw(38.0, k.surface));
        let connected = st.connected();
        let words = if connected == 0 { "All paused".to_owned() } else if st.syncing { "Syncing…".to_owned() } else { format!("{connected} connected") };
        const BREATHE: &[Beat] = &[Beat::new(0.0), Beat::new(0.55).scale(1.5).opacity(0.6), Beat::new(1.1)];
        let dot = el().key("dot").size(6.0, 6.0).radius(3.0).fill(if connected == 0 { k.c.text_weak } else { k.accent });
        let dot = if st.syncing && k.motion.continuous { dot.key("breathing").looping(LoopSpec::sequence(Sequence::new(BREATHE).repeating())) } else { dot };
        let status = text(words.clone()).key(words).font(figures(small(500.0))).color(k.c.text_strong).transition(Transition::asymmetric(rise(k, 6.0), Transition::none()));
        let chip = row().key("chip").h(26.0).px(10.0).gap(7.0).center_y().radius(13.0).fill(k.raised).border(1.0, k.divider).clip_soft(0.0).motion(glide(k)).child(dot).child(status);
        let under = row().key("status").absolute(p.hub[0] - 100.0, p.hub[1] + d / 2.0 + 12.0).w(200.0).justify_center().child(chip);
        el().key("middle").absolute(0.0, 0.0).size(p.size[0], p.size[1]).unselectable().child(face).child(under)
    }
}

/// The halo round a tile that something arrived at.
fn ring_of(glow: &Glow, d: f32, radius: f32, ink: Color) -> El {
    el().key("glow").absolute(0.0, 0.0).size(d, d).radius(radius).a11y_hidden().outline(3.0, 0.0, ink.alpha(0.3)).live_opacity(&glow.shown).live_scale(&glow.scale)
}

#[cfg(test)]
mod tests {
    use super::super::super::testing::{Window, skin, still, window};
    use super::*;
    use rune::{Cx, Key, col};

    const LEFT: [Mark; 3] = [Mark::new("Aster"), Mark::new("Birch"), Mark::new("Cedar")];
    const RIGHT: [Mark; 2] = [Mark::new("Dahlia"), Mark::new("Elder")];

    struct Host {
        scene: IntegrationBeamState,
        still: bool,
        wide: f32,
        gone: bool,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        if s.gone {
            return col();
        }
        let scene = IntegrationBeam::new("b", Mark::new("Acorn"), &LEFT, &RIGHT, &s.scene, |s: &mut Host| &mut s.scene).build(&if s.still { still() } else { skin() });
        col().child(col().w(s.wide).child(scene))
    }

    fn open(wide: f32, still: bool) -> Window<Host> {
        let mut w = window(Host { scene: IntegrationBeamState::new(3, 2), still, wide, gone: false }, view, |s, now, tx| s.scene.poll(now, tx));
        w.wait(0.05);
        w
    }

    fn lit(w: &Window<Host>) -> Vec<usize> {
        w.rt.state.scene.beams.iter().enumerate().filter(|(_, b)| b.streak.shows()).map(|(i, _)| i).collect()
    }

    #[test]
    fn light_goes_in_then_out_and_rests() {
        let mut w = open(500.0, false);
        w.wait(1.4);
        assert_eq!(lit(&w), [0, 1, 2]);
        assert!(w.drawn().contains(&"5 connected".to_owned()), "{:?}", w.drawn());
        w.wait(1.2);
        assert_eq!(lit(&w), [3, 4]);
        assert!(w.drawn().contains(&"Syncing…".to_owned()), "{:?}", w.drawn());
        w.wait(1.6);
        assert!(lit(&w).is_empty());
        assert!(w.drawn().contains(&"5 connected".to_owned()), "{:?}", w.drawn());
    }

    #[test]
    fn a_press_pauses_a_tool_by_pointer_and_keyboard() {
        let mut w = open(500.0, false);
        w.press("Birch, connected");
        assert!(w.shows("Birch paused. 4 of 5 connected."), "{:?}", w.read());
        w.wait(1.4);
        assert_eq!(lit(&w), [0, 2]);
        w.tab_to("Dahlia, connected");
        assert!(w.drawn().contains(&"Dahlia".to_owned()), "the keyboard shows the name too");
        w.key(Key::Enter);
        w.tab_to("Birch, paused");
        w.key(Key::Enter);
        assert!((0..5).map(|i| w.rt.state.scene.is_on(i)).eq([true, true, true, false, true]));
        for name in ["Aster, connected", "Birch, connected", "Cedar, connected", "Elder, connected"] {
            w.press(name);
        }
        w.wait(2.5);
        assert!(lit(&w).is_empty() && w.drawn().contains(&"All paused".to_owned()), "{:?}", w.drawn());
    }

    #[test]
    fn a_narrow_place_stacks_the_tools_inside_it() {
        for wide in [200.0, 320.0, 459.0, 520.0] {
            let w = open(wide, false);
            let tools: Vec<_> = w.rt.elements().into_iter().filter(|e| e.key.as_deref().is_some_and(|k| k.contains("-tool"))).map(|e| e.rect).collect();
            assert!(tools.iter().all(|r| r[0] >= -0.5 && r[0] + r[2] <= wide + 0.5), "{wide}: {tools:?}");
            assert_eq!(tools[0][1] == tools[1][1], wide < 460.0, "{wide}: {tools:?}");
        }
    }

    #[test]
    fn with_no_loops_the_lines_stand_and_the_tools_still_answer() {
        let mut w = open(500.0, true);
        w.wait(3.0);
        assert!(lit(&w).is_empty());
        w.press("Elder, connected");
        assert!(w.drawn().contains(&"4 connected".to_owned()));
    }

    #[test]
    fn no_light_runs_off_the_page() {
        let mut w = open(500.0, false);
        w.wait(1.0);
        assert!(w.rt.state.scene.next.is_some());
        w.rt.update(|s, _| s.gone = true);
        w.wait(2.2);
        assert_eq!(w.rt.state.scene.next, None);
    }
}
