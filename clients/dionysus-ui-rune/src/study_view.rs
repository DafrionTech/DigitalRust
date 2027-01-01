//! DigitalRust #237 on Rune: the system dynamics study view. It draws a host's [`Study`] on the
//! architecture canvas ([`crate::architecture_view`]: zoom, pan, keyboard, list alternative, SVG
//! export): the linked scenario comparison, the card of one of the study's concept treatments, or
//! one of its overviews, a sheet of cards. What a card leaves out, its standing in full, claims,
//! notes, sources and what its marks mean, stands under the canvas. Everything
//! shown follows one [`Focus`]: the scenario, the time cursor, the selected KPI and the selected
//! model element. Choosing a KPI shows it over time with its part of the model, pressing a model
//! element or link marks its KPIs, on the canvas and among the KPI buttons, pressing a scenario's
//! readout selects the scenario. `[` and `]` on the canvas move the cursor one sample.
//!
//! A host holds a [`StudyView`], gives the canvas through [`HasArchitectureView`], and there
//! calls [`StudyView::refresh`] from `selection_changed` and [`StudyView::key`] from
//! `canvas_key`; it gives the view through [`HasStudyView`].

use crate::architecture_view::{self, ArchitectureView, HasArchitectureView};
use crate::render::Skin;
use dionysus_visualization::pt;
use dionysus_visualization::study::{Focus, Study, compare, overview, treatment};
use rune::{El, Key, KeyEvent, col, row, text};
use rune_kit::{Button, ButtonVariant, Slider, Switch};

/// The room left and right of the sheet at 100 %.
const MARGIN: f32 = 20.0;

/// The view's state: the study, what it looks at, the treatment shown, and the canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct StudyView {
    pub study: Study,
    pub focus: Focus,
    /// The treatment or overview shown, by id; `None`: the comparison.
    pub shown: Option<String>,
    pub arch: ArchitectureView,
}

/// A host state that holds a study view.
pub trait HasStudyView: HasArchitectureView {
    fn study_mut(&mut self) -> &mut StudyView;
}

impl StudyView {
    /// The study's comparison on a canvas `size` points large; an error when the study does not
    /// add up ([`Study::check`]).
    pub fn new(study: Study, size: (f32, f32)) -> Result<StudyView, String> {
        let focus = Focus { width: sheet(size), ..Focus::new(&study) };
        let arch = ArchitectureView::new(compare(&study, &focus)?, size);
        let mut v = StudyView { study, focus, shown: None, arch };
        v.redraw();
        v.top();
        Ok(v)
    }

    /// Draws the figure again; zoom, pan and selection stay.
    fn redraw(&mut self) {
        let f = match &self.shown {
            Some(id) if self.study.overview(id).is_some() => overview(&self.study, id, &self.focus),
            Some(id) => treatment(&self.study, id, &self.focus),
            None => compare(&self.study, &self.focus),
        };
        match f {
            Ok(f) => self.arch.figure = f,
            Err(e) => self.arch.notice = Some(format!("Could not draw: {e}.")),
        }
        self.arch.export_name = format!("{}-{}-{}-{}-{}", self.study.id, self.shown.as_deref().unwrap_or("comparison"), self.focus.scenario, self.study.clock.unit, self.focus.at);
    }

    /// The figure as large as it fits; anything taller than the canvas at 100 %, or as wide as the
    /// canvas, with its top in view: it is read from there down.
    pub fn top(&mut self) {
        let b = self.arch.figure.bounds;
        self.arch.fit();
        if self.arch.view.zoom < 1.0 {
            let zoom = (self.arch.size.0 / b.w).min(1.0);
            self.arch.view.zoom = zoom;
            self.arch.view.pan = pt((self.arch.size.0 - b.w * zoom) / 2.0 - b.x * zoom, 24.0 - b.y * zoom);
        }
        // At the top, not in the middle, of a canvas higher than the figure.
        let v = &mut self.arch.view;
        v.pan.y = v.pan.y.min(24.0 - b.y * v.zoom);
    }

    /// The canvas's selection changed: the model element, KPI or scenario it stands for becomes
    /// the focus, and nothing selected leaves no element.
    pub fn refresh(&mut self) {
        let f = &self.arch.figure;
        let source = self.arch.selected.as_deref().map(|id| f.blocks.iter().find(|b| b.id == id).map(|b| &b.source).or_else(|| f.wires.iter().find(|w| w.id == id).map(|w| &w.source)));
        match source {
            None => self.focus.element = None,
            Some(s) => {
                if let Some(id) = s.and_then(|s| s.id()).map(str::to_owned) {
                    self.focus.pick(&self.study, &id);
                }
            }
        }
        self.redraw();
    }

    /// Shows treatment or overview `id`, or the comparison, from its top. The focus stays.
    pub fn show(&mut self, id: Option<String>) {
        self.shown = id;
        self.arch.select(None);
        self.focus.element = None;
        self.redraw();
        self.top();
    }

    /// Changes the focus and draws the figure again.
    pub fn look(&mut self, change: impl FnOnce(&Study, &mut Focus)) {
        change(&self.study, &mut self.focus);
        self.redraw();
    }

    /// The canvas is now `size` points large: the sheet is laid out again for its width.
    pub fn resize(&mut self, size: (f32, f32)) {
        if size != self.arch.size {
            self.arch.size = size;
            self.focus.width = sheet(size);
            self.redraw();
            self.top();
        }
    }

    /// `[` and `]` move the cursor one sample back and forth; `true` when used.
    pub fn key(&mut self, ev: &KeyEvent) -> bool {
        let by = match &ev.key {
            Key::Text(t) if t == "[" => -1,
            Key::Text(t) if t == "]" => 1,
            _ => return false,
        };
        self.look(|s, f| f.step(s, by));
        true
    }
}

fn sheet(size: (f32, f32)) -> f32 {
    (size.0 - 2.0 * MARGIN).clamp(320.0, 1100.0)
}

fn choice<S: HasStudyView>(words: &str, on: bool, k: &Skin, press: impl Fn(&mut StudyView) + 'static) -> El {
    Button::new(words.to_owned())
        .variant(if on { ButtonVariant::Neutral } else { ButtonVariant::Ghost })
        .on_press(move |s: &mut S| press(s.study_mut()))
        .build(k)
        .press_on_return()
        .label(format!("{words}{}", if on { ", shown" } else { "" }))
}

/// The view: what to show, the scenario, the time cursor and the switches, then the canvas's
/// toolbar and the canvas.
pub fn view<S: HasStudyView>(v: &StudyView, k: &Skin) -> El {
    let bar = |label: &str| row().gap(k.s(4.0)).flex_wrap().center_y().role("group").label(label);
    let pages = v.study.treatments.iter().map(|t| {
        let id = t.id.clone();
        choice::<S>(&format!("{:02} {}", t.concept.number(), t.concept.name()), v.shown.as_ref() == Some(&t.id), k, move |v| v.show(Some(id.clone()))).key(format!("study-{}", t.id))
    });
    let sheets = v.study.overviews.iter().map(|o| {
        let id = o.id.clone();
        choice::<S>(&o.title, v.shown.as_ref() == Some(&o.id), k, move |v| v.show(Some(id.clone()))).key(format!("study-{}", o.id))
    });
    let scenarios = v.study.scenarios.iter().map(|s| {
        let id = s.id.clone();
        choice::<S>(&s.name, v.focus.scenario == s.id, k, move |v| v.look(|_, f| f.scenario = id.clone())).key(format!("scenario-{}", s.id))
    });
    // The comparison draws one KPI; a card draws its own.
    let marked = v.focus.element.as_ref().map(|e| v.study.linked(e)).unwrap_or_default();
    let kpis = v.shown.is_none().then(|| {
        bar("KPI").children(v.study.kpis.iter().map(|x| {
            let id = x.id.clone();
            let name = if marked.contains(&x.id) { format!("{} (linked to the selection)", x.name) } else { x.name.clone() };
            choice::<S>(&name, v.focus.kpi.as_deref() == Some(&x.id), k, move |v| {
                v.arch.select(None);
                v.look(|s, f| {
                    f.pick(s, &id);
                });
            })
            .key(format!("kpi-{}", x.id))
        }))
    });
    let times = v.study.times();
    let at = times.iter().position(|t| *t == v.focus.at).unwrap_or(0);
    let time = Slider::new("study-time", at as f32)
        .range(0.0..=times.len().saturating_sub(1) as f32)
        .step(1.0)
        .label("Time")
        .value_text(format!("{} {}", v.study.clock.unit, v.focus.at))
        .width(k.s(260.0))
        .on_change(|s: &mut S, i, _| {
            let v = s.study_mut();
            if let Some(t) = v.study.times().get(i.round() as usize).copied() {
                v.look(|s, f| f.seek(s, t));
            }
        })
        .build(k);
    let switch = |on: bool, label: &str, flip: fn(&mut Focus)| Switch::new(on).label(label).on_toggle(move |s: &mut S| s.study_mut().look(|_, f| flip(f))).build(k);
    let switches = [
        switch(v.focus.bands, "P10–P90 band", |f| f.bands ^= true),
        switch(v.focus.full, "Whole model", |f| f.full ^= true),
        switch(v.focus.expanded, "Open nested goals", |f| f.expanded ^= true),
    ];
    let f = &v.arch.figure;
    let label = format!("{}: {} elements, {} connections", f.title, f.blocks.len(), f.wires.len());
    col()
        .key("study")
        .gap(k.s(10.0))
        .child(bar("Views").child(choice::<S>("Comparison", v.shown.is_none(), k, |v| v.show(None)).key("study-comparison")).children(sheets))
        .child(bar("Concepts").children(pages))
        .children(kpis)
        .child(bar("Scenario").children(scenarios))
        .child(row().gap(k.s(16.0)).flex_wrap().center_y().child(time).children(switches))
        .child(text("On the diagram: press an element or its link for its KPIs and assumptions, a readout for its scenario; [ and ] move the time.").font(k.ty.small).color(k.c.text_weak).wrap())
        .child(architecture_view::toolbar::<S>(&v.arch, k))
        .child(architecture_view::main::<S>(&v.arch, k, label))
        .children(details(v, k))
}

/// What belongs to the figure and is not on it: as text, so it can be read at any zoom.
fn details(v: &StudyView, k: &Skin) -> Option<El> {
    let f = &v.arch.figure;
    (!f.details.is_empty()).then(|| {
        col()
            .key("study-details")
            .w(v.arch.size.0)
            .gap(k.s(4.0))
            .role("group")
            .label("About this figure")
            .child(text("About this figure").font(k.ty.body_medium).color(k.c.text_strong).role("heading"))
            .children(f.details.iter().map(|(t, words)| text(words.clone()).font(k.ty.small).color(architecture_view::tone(k, *t)).wrap()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dionysus_theme::Look;
    use dionysus_visualization::study::{licensing, reservoir};
    use rune::{Cx, Env, Mods, Runtime};

    struct Host(StudyView);

    impl HasArchitectureView for Host {
        fn arch(&self) -> &ArchitectureView {
            &self.0.arch
        }
        fn arch_mut(&mut self) -> &mut ArchitectureView {
            &mut self.0.arch
        }
        fn selection_changed(&mut self) {
            self.0.refresh();
        }
        fn canvas_key(&mut self, ev: &KeyEvent) -> bool {
            self.0.key(ev)
        }
    }

    impl HasStudyView for Host {
        fn study_mut(&mut self) -> &mut StudyView {
            &mut self.0
        }
    }

    /// The design's own colours are written down twice, for the SVG export and for its theme.
    #[test]
    fn enterprise_light_paints_cards_as_the_export_does() {
        use dionysus_visualization::ink::Hue;
        let (_, hue) = crate::render::inks(&Look::new(dionysus_theme::ThemeId::EnterpriseLight, dionysus_theme::Appearance::Light));
        for h in Hue::ALL {
            assert!(hue(h).eq_ignore_ascii_case(h.light()), "{h:?}");
        }
    }

    const SIZE: (f32, f32) = (980.0, 1300.0);

    fn runtime(size: (f32, f32)) -> Runtime<Host> {
        let v = StudyView::new(licensing::study(), size).unwrap();
        let view = |s: &Host, _: &mut Cx<Host>| view::<Host>(&s.0, &Skin::new(Look::default()));
        let mut rt = Runtime::new(Host(v), view, (size.0 + 40.0, size.1 + 400.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        rt
    }

    fn rect(rt: &Runtime<Host>, key: &str) -> [f32; 4] {
        rt.elements().into_iter().find(|e| e.key.as_deref() == Some(key)).unwrap_or_else(|| panic!("no element {key}")).rect
    }

    fn press(rt: &mut Runtime<Host>, key: &str) {
        let r = rect(rt, key);
        rt.pointer_down(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_up(r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.frame(1.0);
    }

    fn hit(rt: &mut Runtime<Host>, key: Key) {
        rt.key(KeyEvent { key, mods: Mods::default() });
        rt.frame(2.0);
    }

    fn readout(rt: &Runtime<Host>, id: &str) -> String {
        rt.state.0.arch.figure.block(id).unwrap_or_else(|| panic!("no block {id}")).name.clone()
    }

    /// Through Rune, with keys alone after the first press: the scenario, the time, a KPI and a
    /// model element are chosen, and each side marks the other.
    #[test]
    fn keys_move_the_time_and_selections_go_both_ways() {
        let mut rt = runtime(SIZE);
        press(&mut rt, "scenario-replace-18");
        assert_eq!(rt.state.0.focus.scenario, "replace-18");
        press(&mut rt, "arch-decision-time");
        for _ in 0..4 {
            hit(&mut rt, Key::Text("]".into()));
        }
        assert_eq!(rt.state.0.focus.at, 12.0);
        assert!(readout(&rt, "decision-time/replace-18").contains("31.7 d (synthetic), P10–P90 29.3–34.1 d"));
        // The other KPIs follow under the figure.
        for w in ["New case system, 18 posts: 8.65% at month 12", "New case system, 18 posts: −€250k at month 12"] {
            assert!(rt.elements().iter().any(|e| e.text.as_ref().is_some_and(|t| t.contains(w))), "{w}");
        }
        hit(&mut rt, Key::Text("[".into()));
        assert_eq!(rt.state.0.focus.at, 9.0);
        // Tab walks the canvas; Return selects the element that has focus. Return elsewhere would
        // press the view's own buttons.
        let on_backlog = |rt: &Runtime<Host>| rt.elements().iter().any(|e| e.focused && e.key.as_deref() == Some("arch-backlog"));
        for _ in 0..300 {
            if on_backlog(&rt) {
                break;
            }
            hit(&mut rt, Key::Tab);
        }
        assert!(on_backlog(&rt), "Tab reaches the model");
        hit(&mut rt, Key::Enter);
        assert_eq!((rt.state.0.focus.element.as_deref(), rt.state.0.arch.selected.as_deref()), (Some("backlog"), Some("backlog")));
        hit(&mut rt, Key::Escape);
        assert_eq!(rt.state.0.focus.element, None);
        press(&mut rt, "arch-backlog");
        assert_eq!(rt.state.0.focus.element.as_deref(), Some("backlog"));
        assert!(rt.state.0.arch.figure.block("decision-time").unwrap().accent);
        assert!(rt.elements().iter().any(|e| e.text.as_deref() == Some("Decision time (linked to the selection)")));
        // The selection is in the exported picture as well: its frame is in the accent colour.
        assert!(rt.state.0.arch.svg().contains("#c4502f"));
        hit(&mut rt, Key::Escape);
        assert_eq!((rt.state.0.focus.element.as_deref(), rt.state.0.focus.kpi.as_deref()), (None, Some("decision-time")));
        assert!(!rt.state.0.arch.svg().contains("#c4502f"));
        // Another KPI brings its own plot and part of the model.
        press(&mut rt, "kpi-lapse");
        assert!(rt.state.0.arch.figure.block("lapses").is_some() && rt.state.0.arch.figure.block("officers").is_none());
        press(&mut rt, "kpi-decision-time");
        assert!(rt.state.0.arch.figure.block("officers").is_some());
        // The slider has the keyboard too.
        press(&mut rt, "study-time");
        let at = rt.state.0.focus.at;
        hit(&mut rt, Key::Right);
        assert!(rt.state.0.focus.at > at, "{at}");
    }

    /// Zoom and pan survive a change of time; a narrow canvas gets the narrow sheet; every view
    /// opens from its button and names itself in its export.
    #[test]
    fn zoom_stays_narrow_reflows_and_every_view_exports() {
        let mut rt = runtime(SIZE);
        press(&mut rt, "arch-decision-time");
        hit(&mut rt, Key::Text("+".into()));
        let seen = rt.state.0.arch.view;
        assert!(seen.zoom > 1.0);
        hit(&mut rt, Key::Text("]".into()));
        assert_eq!(rt.state.0.arch.view, seen);
        rt.update(|s, _| s.0.resize((380.0, 900.0)));
        rt.frame(3.0);
        assert!(rt.state.0.arch.figure.bounds.w <= 341.0, "{:?}", rt.state.0.arch.figure.bounds);
        assert!(!rt.state.0.arch.wider_than_view());
        let mut rt = runtime(SIZE);
        for t in licensing::study().treatments {
            press(&mut rt, &format!("study-{}", t.id));
            let v = &rt.state.0;
            assert_eq!(v.shown.as_deref(), Some(t.id.as_str()));
            assert!(v.arch.notice.is_none() && v.arch.svg().contains(t.standing.word()), "{}", t.id);
            assert_eq!(v.arch.export_name, format!("municipal-licensing-{}-no-change-month-0", t.id));
        }
        // A card fills the canvas and says the rest under it; a sheet shows its cards.
        for o in licensing::study().overviews {
            press(&mut rt, &format!("study-{}", o.id));
            let v = &rt.state.0;
            assert!(v.arch.notice.is_none() && !v.arch.wider_than_view(), "{}", o.id);
            assert!(o.treatments.iter().all(|t| v.arch.figure.block(&format!("{t}/card/standing")).is_some()));
        }
        press(&mut rt, "study-c06-domains-of-stability");
        rect(&rt, "study-details");
        let said: Vec<String> = rt.elements().into_iter().filter_map(|e| e.text).collect();
        for w in ["ILLUSTRATIVE HYPOTHESIS", "NOT ESTABLISHED: ", "Synthetic data, not a forecast"] {
            assert!(said.iter().any(|t| t.contains(w)), "{w}: {said:?}");
        }
        press(&mut rt, "study-c01-feedback");
        assert!(rt.state.0.arch.view.zoom > 2.0);
        // A pictogram has no outline of its own: selected, it is framed in the export too.
        press(&mut rt, "arch-decided");
        assert!(rt.state.0.arch.svg().contains(r##"fill="none" stroke="#c4502f""##));
        // Another domain needs no other view.
        let mut v = StudyView::new(reservoir::study(), SIZE).unwrap();
        v.look(|s, f| f.seek(s, 9.0));
        assert!(v.arch.svg().contains("17 hm³"));
    }
}
