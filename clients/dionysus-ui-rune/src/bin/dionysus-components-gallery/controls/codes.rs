//! Codes and tags, typed piece by piece.

use crate::{Gallery, state, states};
use dionysus_ui_rune::components::{FormField, Moment, OtpInput, OtpInputState, TagInput, TagInputState};
use dionysus_ui_rune::render::Skin;
use rune::{El, Tx};

pub struct Demo {
    live: OtpInputState,
    checks: Moment,
    half: OtpInputState,
    checking: OtpInputState,
    right: OtpInputState,
    letters: OtpInputState,
    people: TagInputState,
    parts: TagInputState,
    empty: TagInputState,
}

/// `code` typed into boxes, one for each of its characters and `more` empty ones.
fn typed(code: &str, more: usize) -> OtpInputState {
    let mut s = OtpInputState::new(code.len() + more).letters();
    s.set_code(code);
    s
}

impl Default for Demo {
    fn default() -> Demo {
        let (mut checking, mut right) = (typed("482913", 0), typed("482913", 0));
        checking.check();
        right.right();
        Demo { live: OtpInputState::new(6).resend_after(24), checks: Moment::default(), half: typed("482", 3), checking, right, letters: typed("K7Q", 5), people: TagInputState::new(["lea@example.com", "jonas@example.com", "night.shift@example.com"]), parts: TagInputState::new(["Seal", "Gasket", "Bearing"]), empty: TagInputState::default() }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let done = self.checks.poll(now, tx);
        if done {
            if self.live.code() == "482913" { self.live.right() } else { self.live.wrong("That code didn't work. Try again.", tx) }
        }
        done | self.live.poll(now, tx) | self.half.poll(now, tx) | self.people.poll(now, tx) | self.parts.poll(now, tx) | self.empty.poll(now, tx)
    }
}

pub fn otp_input(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.codes;
    let live = OtpInput::new("live", FormField::new("Code from your phone").hint("482913 is right, any other is wrong"), &d.live, |s: &mut Gallery| &mut s.controls.codes.live)
        .dash_after(3)
        .on_whole(|s, _, tx| {
            let d = &mut s.controls.codes;
            d.live.check();
            d.checks.start(1.6, tx);
        })
        .on_resend(|_, _| {});
    states(
        k,
        [
            state(k, "Try it", live.build(k)),
            state(k, "Half typed", OtpInput::new("half", FormField::new("Code").bare(), &d.half, |s: &mut Gallery| &mut s.controls.codes.half).build(k)),
            state(k, "Being checked", OtpInput::new("checking", FormField::new("Code").bare(), &d.checking, |s: &mut Gallery| &mut s.controls.codes.checking).build(k)),
            state(k, "Right", OtpInput::new("right", FormField::new("Code").bare(), &d.right, |s: &mut Gallery| &mut s.controls.codes.right).build(k)),
            state(k, "Letters, in a narrow place", rune::col().w(260.0).child(OtpInput::new("letters", FormField::new("Recovery code").bare(), &d.letters, |s: &mut Gallery| &mut s.controls.codes.letters).dash_after(4).build(k))),
        ],
    )
}

pub fn tag_input(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.codes;
    let address = |w: &str| if w.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.')) { Ok(()) } else { Err(format!("\u{201c}{w}\u{201d} is no e-mail address")) };
    states(
        k,
        [
            state(k, "People, checked as they are added", TagInput::new("people", FormField::new("Send the report to").hint("Return, a comma or a space adds an address"), &d.people, |s: &mut Gallery| &mut s.controls.codes.people).split_on_space().check(address).tidy(|w| w.trim().to_lowercase()).initials().build(k)),
            state(k, "At most five", TagInput::new("parts", FormField::new("Parts replaced").optional(), &d.parts, |s: &mut Gallery| &mut s.controls.codes.parts).max(5).build(k)),
            state(k, "Empty", TagInput::new("empty", FormField::new("Labels"), &d.empty, |s: &mut Gallery| &mut s.controls.codes.empty).placeholder("Add a label…").build(k)),
            state(k, "With an error", TagInput::new("error", FormField::new("Labels").error("Add at least one label"), &d.empty, |s: &mut Gallery| &mut s.controls.codes.empty).build(k)),
            state(k, "Disabled", TagInput::new("off", FormField::new("Parts replaced").disabled(true), &d.parts, |s: &mut Gallery| &mut s.controls.codes.parts).build(k)),
        ],
    )
}
