//! Text fields and the frame around them.

use crate::{Gallery, state, states};
use dionysus_ui_rune::components::{FormField, NumberInput, NumberInputState, Size, TextArea, TextAreaState, TextField, TextFieldState, icons};
use dionysus_ui_rune::render::Skin;
use rune::{El, Tx, col};

pub struct Demo {
    name: TextFieldState,
    search: TextFieldState,
    address: TextFieldState,
    price: TextFieldState,
    key: TextFieldState,
    secret: TextFieldState,
    mail: TextFieldState,
    empty: TextFieldState,
    note: TextAreaState,
    long: TextAreaState,
    reason: TextAreaState,
    tokens: NumberInputState,
    load: NumberInputState,
    budget: NumberInputState,
    spare: NumberInputState,
}

impl Default for Demo {
    fn default() -> Demo {
        let f = TextFieldState::new;
        let long = "Replaced the mechanical seal and both gaskets. The old seal had a groove on the drive side, most likely from grit in the feed. Flushed the housing twice before closing it.\n\nAfter the restart: 1,480 rpm, 62 °C at the bearing after an hour, no leak at 6 bar.\n\nThe strainer upstream should be checked within the week.";
        Demo { name: f("North pump 4"), search: f("gasket"), address: f("north-basin"), price: f("1840"), key: f("dt_live_8f2c91a7"), secret: f("correct horse"), mail: f("lea.example.com"), empty: f(""), note: TextAreaState::default(), long: TextAreaState::new(long), reason: TextAreaState::new("ok"), tokens: NumberInputState::new(Some(4000.0)), load: NumberInputState::new(Some(62.5)), budget: NumberInputState::new(Some(12840.0)), spare: NumberInputState::new(None) }
    }
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.key.poll(now, tx) | self.secret.poll(now, tx) | self.tokens.poll(now, tx) | self.load.poll(now, tx) | self.budget.poll(now, tx) | self.spare.poll(now, tx)
    }
}

pub fn form_field(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.fields;
    let own = FormField::new("Seals in stock").hint("Any control goes in the frame").counter("3 of 5");
    let bar = |i: usize| rune::el().h(8.0).grow(1.0).radius(4.0).fill(if i < 3 { k.accent } else { k.divider });
    let meter = rune::row().h(20.0).w_full().gap(4.0).center_y().role("meter").label(own.name()).description(own.about()).children((0..5).map(bar));
    let field = |key: &str, f: FormField| TextField::new(key, f, &d.empty, |s: &mut Gallery| &mut s.controls.fields.empty);
    states(
        k,
        [
            state(k, "Required, with a hint", field("a", FormField::new("Work e-mail").required().hint("Receipts go here")).build(k)),
            state(k, "Optional", field("b", FormField::new("Cost centre").optional()).build(k)),
            state(k, "An error in the hint's place", field("c", FormField::new("Work e-mail").required().hint("Receipts go here").error("Enter an address to go on")).build(k)),
            state(k, "Around a control of your own, with a count", own.around(k, "own", meter)),
            state(k, "Disabled", field("d", FormField::new("Site").hint("Set by your administrator").disabled(true)).placeholder("North basin").build(k)),
        ],
    )
}

pub fn text_field(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.fields;
    let mail = d.mail.text().contains('@');
    let sizes = [("Small", Size::Small), ("Medium", Size::Medium), ("Large", Size::Large)];
    states(
        k,
        [
            state(k, "With a limit", TextField::new("name", FormField::new("Name").hint("As it stands on the plate"), &d.name, |s: &mut Gallery| &mut s.controls.fields.name).max(24).build(k)),
            state(k, "Clearable, with an icon", TextField::new("search", FormField::new("Search parts").bare(), &d.search, |s: &mut Gallery| &mut s.controls.fields.search).prefix(&icons::SEARCH).placeholder("Search parts").clearable().build(k)),
            state(
                k,
                "Words before and after",
                col().w_full().gap(12.0).child(TextField::new("address", FormField::new("Address"), &d.address, |s: &mut Gallery| &mut s.controls.fields.address).prefix("https://").suffix(".example.com").build(k)).child(TextField::new("price", FormField::new("Price"), &d.price, |s: &mut Gallery| &mut s.controls.fields.price).suffix("CAD").build(k)),
            ),
            state(
                k,
                "Copy and reveal",
                col().w_full().gap(12.0).child(TextField::new("key", FormField::new("API key"), &d.key, |s: &mut Gallery| &mut s.controls.fields.key).read_only().copyable().build(k)).child(TextField::new("secret", FormField::new("Passphrase"), &d.secret, |s: &mut Gallery| &mut s.controls.fields.secret).secret().build(k)),
            ),
            state(k, "With an error", TextField::new("mail", FormField::new("E-mail").error(if mail { "" } else { "This address has no @" }), &d.mail, |s: &mut Gallery| &mut s.controls.fields.mail).clearable().build(k)),
            state(k, "Sizes", col().w_full().gap(12.0).children(sizes.map(|(name, size)| TextField::new(name, FormField::new(name).bare(), &d.empty, |s: &mut Gallery| &mut s.controls.fields.empty).placeholder(name).size(size).build(k)))),
        ],
    )
}

pub fn text_area(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.fields;
    let short = d.reason.text().len() < 10;
    states(
        k,
        [
            state(k, "Grows with its text", TextArea::new("note", FormField::new("Note").optional().hint("Ctrl+Return saves it"), &d.note, |s: &mut Gallery| &mut s.controls.fields.note).placeholder("What did you see?").max(2000).build(k)),
            state(k, "Long, with more room on demand", TextArea::new("long", FormField::new("Report"), &d.long, |s: &mut Gallery| &mut s.controls.fields.long).rows(3, 6).expandable(16).build(k)),
            state(k, "With an error", TextArea::new("reason", FormField::new("Reason").error(if short { "Say a little more, at least 10 characters" } else { "" }), &d.reason, |s: &mut Gallery| &mut s.controls.fields.reason).rows(2, 6).build(k)),
        ],
    )
}

pub fn number_input(s: &Gallery, k: &Skin, _: &mut Vec<El>) -> El {
    let d = &s.controls.fields;
    let much = d.budget.value().is_some_and(|v| v > 10_000.0);
    let half = |e: El| col().w(260.0).child(e);
    states(
        k,
        [
            state(k, "With a unit, limits and steps of 500", half(NumberInput::new("tokens", FormField::new("Token limit").hint("Between 500 and 32,000"), &d.tokens, |s: &mut Gallery| &mut s.controls.fields.tokens).min(500.0).max(32_000.0).step(500.0).unit("tokens").build(k))),
            state(k, "Half percents", half(NumberInput::new("load", FormField::new("Load").optional(), &d.load, |s: &mut Gallery| &mut s.controls.fields.load).min(0.0).max(100.0).step(0.5).decimals(1).unit("%").build(k))),
            state(k, "With an error", half(NumberInput::new("budget", FormField::new("Budget").error(if much { "More than the 10,000 that are left" } else { "" }), &d.budget, |s: &mut Gallery| &mut s.controls.fields.budget).min(0.0).step(10.0).prefix("$").build(k))),
            state(k, "Empty, and small to large", col().w(260.0).gap(12.0).children([Size::Small, Size::Medium, Size::Large].map(|size| NumberInput::new(format!("spare{size:?}"), FormField::new("Spare seals").bare(), &d.spare, |s: &mut Gallery| &mut s.controls.fields.spare).min(0.0).placeholder("How many?").size(size).build(k)))),
            state(k, "Read only, and disabled", col().w(260.0).gap(12.0).child(NumberInput::new("ro", FormField::new("Rated speed").bare(), &d.budget, |s: &mut Gallery| &mut s.controls.fields.budget).unit("rpm").read_only().build(k)).child(NumberInput::new("off", FormField::new("Rated speed").bare().disabled(true), &d.budget, |s: &mut Gallery| &mut s.controls.fields.budget).unit("rpm").build(k))),
        ],
    )
}
