//! Buttons.

use crate::{Gallery, state, states};
use dionysus_ui_rune::components::{Busy, Button, ButtonKind, IconButton, IconButtonKind, Moment, Size, icons};
use dionysus_ui_rune::render::Skin;
use rune::{El, Tx, row};

#[derive(Default)]
pub struct Demo {
    saving: Moment,
    saved: bool,
    pinned: bool,
    /// Buttons that work, and when each is done.
    work: [(Busy, f64); 3],
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let done = self.saving.poll(now, tx);
        self.saved |= done;
        self.work.iter_mut().fold(done, |changed, (busy, due)| {
            let ends = busy.is_busy() && now >= *due;
            if ends {
                busy.done();
            } else if busy.is_busy() {
                tx.wake_at(*due);
            }
            changed | ends | busy.poll(now, tx)
        })
    }
}

const KINDS: [(&str, ButtonKind); 4] = [("Create plan", ButtonKind::Primary), ("Compare", ButtonKind::Secondary), ("Cancel", ButtonKind::Ghost), ("Delete", ButtonKind::Destructive)];

fn line(all: impl IntoIterator<Item = El>) -> El {
    row().flex_wrap().gap(10.0).center_y().children(all)
}

pub fn button(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.buttons;
    let each = |f: &dyn Fn(Button) -> Button| line(KINDS.map(|(words, kind)| f(Button::new(words).kind(kind)).build(k)));
    let saving = d.saving.shows();
    let words = if saving { "Saving changes" } else if d.saved { "Saved" } else { "Save" };
    let live = Button::new(words).icon(if d.saved && !saving { &icons::DONE } else { &icons::PAGE }).loading(saving).on_press(|s: &mut Gallery, tx| s.controls.buttons.saving.start(2.0, tx));
    let works = [("Save", "Saving", 0.4, ButtonKind::Primary), ("Send", "Sending", 3.0, ButtonKind::Secondary), ("Delete", "Deleting", 3.0, ButtonKind::Destructive)];
    let works = works.into_iter().enumerate().map(|(i, (words, busy, seconds, kind))| {
        let button = Button::new(words).kind(kind);
        button.works(busy, d.work[i].0, move |s: &mut Gallery| &mut s.controls.buttons.work[i].0, move |s, tx| s.controls.buttons.work[i].1 = tx.clock() + seconds).build(k)
    });
    states(
        k,
        [
            state(k, "Kinds", each(&|b| b)),
            state(k, "With icons, small and large", line([Button::new("Search").size(Size::Small).kind(ButtonKind::Secondary).icon(&icons::SEARCH).build(k), Button::new("Retry").size(Size::Small).icon(&icons::RETRY).build(k), Button::new("Open report").size(Size::Large).kind(ButtonKind::Secondary).icon_after(&icons::CHEVRON).build(k), Button::new("Copy").size(Size::Large).icon(&icons::COPY).build(k)])),
            state(k, "Loading", each(&|b| b.loading(true).icon(&icons::RETRY))),
            state(k, "Disabled", each(&|b| b.disabled(true))),
            state(k, "Press it: it saves for two seconds, then says so", line([live.build(k)])),
            state(k, "Work of 0.4 and of 3 seconds: one press at a time, a spinner after a second", line(works)),
            state(k, "Too long for its place", row().w(180.0).child(Button::new("Approve the maintenance plan of pump 4").build(k))),
        ],
    )
}

pub fn icon_button(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let b = |label: &str, icon| IconButton::new(icon, label);
    let none = |_: &mut Gallery, _: &mut Tx| {};
    let kinds = [("Search", &icons::SEARCH, IconButtonKind::Ghost), ("Copy", &icons::COPY, IconButtonKind::Secondary), ("Run again", &icons::RETRY, IconButtonKind::Primary)];
    let pinned = s.controls.buttons.pinned;
    states(
        k,
        [
            state(k, "Quiet, secondary and primary", line(kinds.map(|(l, i, kind)| b(l, i).kind(kind).build(k, none)))),
            state(k, "Small and large", line(kinds.map(|(l, i, kind)| b(l, i).kind(kind).size(Size::Small).build(k, none)).into_iter().chain(kinds.map(|(l, i, kind)| b(l, i).kind(kind).size(Size::Large).build(k, none))))),
            state(k, "A toggle, off and on", line([b("Show the page", &icons::PAGE).pressed(pinned).build(k, |s: &mut Gallery, _| s.controls.buttons.pinned ^= true), b("Tools", &icons::WRENCH).pressed(true).build(k, none), b("Read pages", &icons::PAGE).kind(IconButtonKind::Secondary).pressed(true).build(k, none)])),
            state(k, "Disabled", line(kinds.map(|(l, i, kind)| b(l, i).kind(kind).disabled(true).build(k, none)))),
        ],
    )
}
