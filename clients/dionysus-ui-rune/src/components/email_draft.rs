//! Email draft: an email an agent wrote, waiting for review. The record it is about heads the card;
//! under it the recipient, who can be changed, an attachment that can be left out, ready-made tones,
//! and the text, which a press opens for editing. Sending or discarding folds the email into one line
//! with Undo. Nothing is sent here: the host is handed the email, and says when it went.

use super::avatar::initials;
use super::icons::icon;
use super::message_actions::{CLOSE, toggle};
use super::{Ask, Lens, Style, Weight, card, ease, figures, glide, glyph, line, pressable, ring, rise, small, small_button, soft, spinner, tray, ui, wash};
use crate::render::Skin;
use rune::{Cursor, El, HasPopup, Icon, Key, KeyEvent, Link, LiveRegion, Span, TextEdit, TextStyle, Transition, Tx, col, el, rich, row, text};
use rune_kit::{Placement, Popover, TextArea, TextAreaMetrics};
use std::rc::Rc;

icon!(CLIP, "1.6", r#"<g transform="scale(0.6667)"><path d="m15.5 7.5-6.4 6.4a1.8 1.8 0 0 0 2.5 2.5l6.7-6.7a3.5 3.5 0 0 0-5-5l-6.9 6.9a5.2 5.2 0 0 0 7.4 7.4l6-6"/></g>"#);
icon!(PLUS, "1.6", r#"<g transform="scale(0.6667)"><path d="M12 6v12M6 12h12"/></g>"#);
icon!(PENCIL, "1.6", r#"<g transform="scale(0.6667)"><path d="M14.5 5.5 18.5 9.5M5 19l1-4L15.5 5.5l4 4L10 19l-5 0Z"/></g>"#);
icon!(TICK, "1.6", r#"<g transform="scale(0.6667)"><path d="m6 12.5 4 4 8-9"/></g>"#);

/// Someone an email can go to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contact {
    pub name: String,
    pub email: String,
}

impl Contact {
    pub fn new(name: &str, email: &str) -> Contact {
        Contact { name: name.into(), email: email.into() }
    }

    fn first(&self) -> &str {
        self.name.split_whitespace().next().unwrap_or("")
    }
}

/// A ready-made text in one tone. `{name}` and `{first}` in it stand for the recipient's names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tone {
    pub label: String,
    pub body: String,
}

impl Tone {
    pub fn new(label: &str, body: &str) -> Tone {
        Tone { label: label.into(), body: body.into() }
    }
}

/// The record an email is about; what is empty is left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmailRecord {
    /// Its number, such as `SUB-1182`.
    pub reference: String,
    pub account: String,
    pub amount: String,
    /// What makes it urgent, such as "Renews in 5 days".
    pub status: String,
}

/// An email as it is to be sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Email {
    pub to: Contact,
    /// The text, with the link's label and address at its end.
    pub body: String,
    pub attachment: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Phase {
    #[default]
    Draft,
    /// The host has it.
    Sending,
    Sent,
    Discarded,
}

/// The email under review: who it goes to, its text, and how far it is.
#[derive(Clone, Debug, Default)]
pub struct EmailDraftState {
    contacts: Vec<Contact>,
    to: usize,
    tones: Vec<Tone>,
    tone: usize,
    /// Label and address of the link after the text.
    link: Option<(String, String)>,
    attachment: Option<String>,
    left_out: bool,
    /// The text as edited, in place of the tone's while `own`.
    typed: TextEdit,
    own: bool,
    editing: bool,
    choosing: bool,
    phase: Phase,
    /// The card's width as laid out.
    width: f32,
}

impl EmailDraftState {
    /// To the first of `contacts` that has an address, in the first of `tones`.
    pub fn new(contacts: impl IntoIterator<Item = Contact>, tones: impl IntoIterator<Item = Tone>) -> EmailDraftState {
        let contacts: Vec<Contact> = contacts.into_iter().collect();
        let to = contacts.iter().position(|c| !c.email.is_empty()).unwrap_or(0);
        EmailDraftState { contacts, to, tones: tones.into_iter().collect(), ..EmailDraftState::default() }
    }

    pub fn attachment(mut self, file: &str) -> Self {
        self.attachment = Some(file.into());
        self
    }

    /// A link after the text.
    pub fn link(mut self, label: &str, url: &str) -> Self {
        self.link = Some((label.into(), url.into()));
        self
    }

    /// The text as it stands, without the link.
    pub fn body(&self) -> String {
        if self.own { self.typed.text.clone() } else { self.written() }
    }

    /// The host sent it.
    pub fn sent(&mut self) {
        self.phase = Phase::Sent;
    }

    /// It is a draft again: it could not be sent, or was taken back.
    pub fn reopen(&mut self) {
        self.phase = Phase::Draft;
    }

    fn written(&self) -> String {
        let to = self.contacts.get(self.to).cloned().unwrap_or_default();
        let Some(t) = self.tones.get(self.tone) else { return String::new() };
        // Without a name the space before it goes too: "Hi, your plan renews."
        let body = if to.first().is_empty() { t.body.replace(" {name}", "").replace(" {first}", "") } else { t.body.clone() };
        body.replace("{name}", to.name.trim()).replace("{first}", to.first())
    }

    /// Whether the person changed the tone's own words.
    fn is_own(&self) -> bool {
        self.own && self.typed.text != self.written()
    }

    fn email(&self) -> Option<Email> {
        let to = self.contacts.get(self.to).filter(|c| !c.email.is_empty())?.clone();
        let body = self.body().trim().to_owned();
        if self.phase != Phase::Draft || body.is_empty() {
            return None;
        }
        let body = self.link.as_ref().map_or(body.clone(), |(label, url)| format!("{body} {label}: {url}"));
        Some(Email { to, body, attachment: self.attachment.clone().filter(|_| !self.left_out) })
    }

    /// Opens the text for editing, with the words that stand there.
    pub fn edit(&mut self) {
        if !self.own {
            self.typed = TextEdit::new(self.written());
        }
        (self.own, self.editing) = (true, true);
    }

    fn pick_tone(&mut self, i: usize) {
        (self.tone, self.own, self.editing) = (i, false, false);
    }

    /// Sends to contact `i`; in text the person changed, the old names become the new ones.
    fn pick_contact(&mut self, i: usize) {
        let Some(new) = self.contacts.get(i).filter(|c| !c.email.is_empty()).cloned() else { return };
        if self.is_own() {
            let old = self.contacts[self.to].clone();
            self.typed = TextEdit::new(rename(&self.typed.text, &old, &new));
        } else {
            self.own = false;
        }
        (self.to, self.editing, self.choosing) = (i, false, false);
    }

    /// The email to hand over, once.
    fn send(&mut self) -> Option<Email> {
        let email = self.email()?;
        (self.phase, self.editing) = (Phase::Sending, false);
        Some(email)
    }
}

/// `t` with `old`'s full name, then the first name alone as a whole word, put in `new`'s.
fn rename(t: &str, old: &Contact, new: &Contact) -> String {
    let (full, first) = (old.name.trim(), old.first());
    if full.is_empty() {
        return t.to_owned();
    }
    let letter = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(c) = rest.chars().next() {
        let whole = |name: &str| rest.starts_with(name) && !letter(out.chars().next_back()) && !letter(rest[name.len()..].chars().next());
        let step = if whole(full) {
            out.push_str(new.name.trim());
            full.len()
        } else if whole(first) {
            out.push_str(new.first());
            first.len()
        } else {
            out.push(c);
            c.len_utf8()
        };
        rest = &rest[step..];
    }
    out
}

type Sent<S> = Rc<dyn Fn(&mut S, Email, &mut Tx)>;

/// The card for an [`EmailDraftState`], up to 520 points wide.
pub struct EmailDraft<'a, S> {
    key: String,
    record: EmailRecord,
    state: &'a EmailDraftState,
    at: Lens<S, EmailDraftState>,
    agent: String,
    style: Style,
    on_send: Option<Sent<S>>,
    on_discard: Option<Ask<S>>,
    on_undo: Option<Ask<S>>,
}

impl<'a, S: 'static> EmailDraft<'a, S> {
    pub fn new(key: impl Into<String>, record: EmailRecord, state: &'a EmailDraftState, at: impl Fn(&mut S) -> &mut EmailDraftState + 'static) -> Self {
        EmailDraft { key: key.into(), record, state, at: Rc::new(at), agent: String::new(), style: Style::default(), on_send: None, on_discard: None, on_undo: None }
    }

    /// Who wrote it.
    pub fn agent(mut self, agent: impl Into<String>) -> Self {
        self.agent = agent.into();
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = style;
        self
    }

    /// Hands the host the email. It sends it, then calls [`EmailDraftState::sent`], or
    /// [`EmailDraftState::reopen`] when it could not.
    pub fn on_send(mut self, f: impl Fn(&mut S, Email, &mut Tx) + 'static) -> Self {
        self.on_send = Some(Rc::new(f));
        self
    }

    pub fn on_discard(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_discard = Some(Rc::new(f));
        self
    }

    /// Tells the host that a person took sending or discarding back. Without it, only a discarded
    /// draft offers Undo, since only the host can stop an email that was sent.
    pub fn on_undo(mut self, f: impl Fn(&mut S, &mut Tx) + 'static) -> Self {
        self.on_undo = Some(Rc::new(f));
        self
    }

    /// The card; its recipient menu goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let open = matches!(self.state.phase, Phase::Draft | Phase::Sending);
        let clean = self.style == Style::Clean;
        let content = if open { self.draft(k, layer) } else { self.receipt(k) };
        let content = col().key("content").w_full().clip_soft(0.0).motion(glide(k)).child(content);
        let record = self.record(k);
        let foot = self.foot(open, k);
        let at = self.at.clone();
        let e = if clean {
            card(k, self.key.clone()).clip_rounded(k.geometry.card_radius).child(record).child(line(k)).child(content).child(line(k)).child(foot)
        } else {
            tray(k, self.key.clone()).child(record).child(card(k, "card").w_full().clip_rounded(k.geometry.card_radius).motion(glide(k)).child(content)).child(foot)
        };
        e.w_full().max_w(if clean { 480.0 } else { 520.0 }).role("group").label(format!("Email about {}", self.record.reference)).motion(glide(k)).on_layout(move |s: &mut S, [_, _, w, _]| at(s).width = w)
    }

    /// Too narrow for the address beside the name and for the hint.
    fn narrow(&self) -> bool {
        self.state.width > 0.0 && self.state.width < 440.0
    }

    fn record(&self, k: &Skin) -> El {
        let r = &self.record;
        let big = TextStyle::new(15.0, 500.0).lh(24.0);
        let status = (!r.status.is_empty()).then(|| {
            let ink = k.c.warning.fg;
            row().key("status").shrink().min_w(0.0).px(6.0).py(2.0).radius(5.0).fill(soft(k, ink)).child(text(r.status.clone()).font(small(500.0)).color(ink).truncate().help_when_truncated(r.status.clone()))
        });
        let top = row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(text(r.reference.clone()).key("reference").font(big).color(k.c.text_strong).truncate().max_w(220.0).help_when_truncated(r.reference.clone()))
            .children(status)
            .child(row().grow(1.0).justify_end().child(text(r.amount.clone()).key("amount").font(figures(big)).color(k.c.text_strong)));
        let account = (!r.account.is_empty()).then(|| text(r.account.clone()).font(small(400.0)).color(k.c.text_weak).wrap());
        col().key("record").w_full().px(if self.style == Style::Clean { 16.0 } else { 12.0 }).pt(if self.style == Style::Clean { 12.0 } else { 6.0 }).pb(12.0).child(top).children(account)
    }

    fn sender(&self) -> Ask<S> {
        let (at, told) = (self.at.clone(), self.on_send.clone());
        Rc::new(move |s, tx| {
            let Some(email) = at(s).send() else { return };
            tx.announce("Sending", LiveRegion::Polite);
            if let Some(f) = &told {
                f(s, email, tx);
            }
        })
    }

    fn draft(&self, k: &Skin, layer: &mut Vec<El>) -> El {
        let st = self.state;
        let sending = st.phase == Phase::Sending;
        let meta = row().key("meta").w_full().pl(16.0).pr(12.0).py(10.0).gap(12.0).center_y().justify_between().child(self.recipient(k, layer)).children(self.file(k));
        let hint = (self.style == Style::Clean && !self.narrow()).then(|| hint(k));
        let end = if self.style == Style::Clean { hint } else { Some(self.buttons(k)) };
        let tune = row().key("tune").w_full().pl(16.0).pr(12.0).py(12.0).gap(12.0).center_y().justify_between().child(self.tones(k)).children(end);
        let (at, send, pencil) = (self.at.clone(), self.sender(), self.part("pencil"));
        let e = col().key("draft").w_full().transition(rise(k, 4.0)).opacity(if sending { 0.6 } else { 1.0 }).child(meta).child(line(k)).child(self.body(k)).child(tune);
        if sending {
            return e.inert();
        }
        e.on_key_preview(move |s: &mut S, ev: &KeyEvent, tx: &mut Tx| match ev.key {
            Key::Enter if ev.mods.cmd => {
                send(s, tx);
                true
            }
            Key::Escape if at(s).editing => {
                at(s).editing = false;
                tx.focus(pencil.clone(), true);
                true
            }
            _ => false,
        })
    }

    fn part(&self, name: &str) -> String {
        format!("{}-{name}", self.key)
    }

    fn recipient(&self, k: &Skin, layer: &mut Vec<El>) -> El {
        let st = self.state;
        let label = text("To").font(ui(400.0)).color(k.c.text_weak);
        let e = row().key("to").gap(8.0).center_y().shrink().min_w(0.0).child(label);
        let Some(to) = st.contacts.get(st.to).filter(|c| !c.email.is_empty()) else {
            return e.child(text("No recipient").font(ui(400.0)).color(k.c.text_weak));
        };
        let at = self.at.clone();
        let address = (!self.narrow()).then(|| text(to.email.clone()).font(ui(400.0)).color(k.c.text_weak).truncate());
        let b = row().key(self.part("recipient")).h(28.0).shrink().min_w(0.0).pl(10.0).pr(6.0).gap(6.0).center_y().radius(6.0).border(1.0, k.divider);
        let b = if st.choosing { b.fill(wash(k)) } else { b };
        let b = pressable(b, k, format!("Recipient: {}", to.name))
            .help(format!("{} <{}>", to.name, to.email))
            .has_popup(HasPopup::Listbox)
            .expanded(st.choosing)
            .on_press(move |s: &mut S| at(s).choosing ^= true)
            // The address gives way before the name does.
            .child(row().max_w(150.0).a11y_hidden().child(text(to.name.clone()).font(ui(500.0)).color(k.c.text_strong).truncate()))
            .children(address.map(El::a11y_hidden))
            .child(super::chevron(k, st.choosing));
        let options = st.contacts.iter().enumerate().map(|(i, c)| {
            let (on, off) = (i == st.to, c.email.is_empty());
            let at = self.at.clone();
            let address = if off { "No address" } else { &c.email };
            row()
                .key(format!("contact{i}"))
                .w_full()
                .gap(10.0)
                .px(8.0)
                .py(6.0)
                .center_y()
                .radius(6.0)
                .role("option")
                .label(format!("{}, {address}", c.name))
                .checked(on)
                .disabled(off)
                .opacity(if off { 0.5 } else { 1.0 })
                .position_in_set(i + 1, st.contacts.len())
                .focusable(!off)
                .focus_selected(on)
                .press_on_return()
                .focus_highlight(wash(k))
                .on_press(move |s: &mut S| at(s).pick_contact(i))
                .child(el().size(28.0, 28.0).center().radius(6.0).fill(k.c.text_strong.alpha(0.08)).a11y_hidden().child(text(initials(&c.name)).font(TextStyle::new(10.0, 600.0)).color(k.c.text_weak)))
                .child(col().grow(1.0).min_w(0.0).a11y_hidden().child(text(c.name.clone()).font(ui(400.0)).color(k.c.text_strong).wrap()).child(text(address.to_owned()).font(small(400.0)).color(k.c.text_weak).truncate()))
                .children(on.then(|| glyph(&TICK, 16.0, k.accent)))
        });
        // A kit popover leaves the focus where it was; a menu takes it, and gives it back.
        let shut = self.at.clone();
        let list = col().key("contacts").w(252.0).gap(2.0).role("listbox").label("Recipient").focus_group().modal(true, move |s: &mut S| shut(s).choosing = false).focus_return(self.part("recipient")).children(options);
        // Taller than six contacts, it scrolls.
        let list = if st.contacts.len() > 6 { k.scroll_bar(col().key("scroll").max_h(288.0).scroll(rune::ScrollSpec::default()).child(list)) } else { list };
        let at = self.at.clone();
        e.child(Popover::new(self.part("to")).label("Recipient").padding(4.0).placement(Placement::BottomStart).trigger(b).open(st.choosing).on_close(move |s: &mut S| at(s).choosing = false).child(list).build(k, layer).shrink().min_w(0.0))
    }

    /// The attachment with its remove button, or the button that attaches it again.
    fn file(&self, k: &Skin) -> Option<El> {
        let name = self.state.attachment.clone()?;
        let at = self.at.clone();
        let words = |t: String| text(t.clone()).font(ui(400.0)).color(k.c.text_weak).truncate_middle().help_when_truncated(t).a11y_hidden();
        let fade = if k.motion.overlay > 0.0 { Transition::opacity() } else { Transition::none() };
        Some(if self.state.left_out {
            let label = format!("Attach {name}");
            pressable(row().key("attach").h(28.0).pl(6.0).pr(8.0).gap(6.0).center_y().max_w(180.0).radius(6.0).transition(fade), k, label.clone()).on_press(move |s: &mut S| at(s).left_out = false).child(glyph(&PLUS, 16.0, k.c.text_weak)).child(words(label))
        } else {
            let label = format!("Remove {name}");
            row()
                .key("file")
                .gap(6.0)
                .center_y()
                .max_w(180.0)
                .child(glyph(&CLIP, 16.0, k.c.text_weak))
                .child(words(name))
                .child(ring(pressable(el().key("remove").size(24.0, 24.0).ml(-2.0).center().radius(6.0), k, label), k, -k.geometry.focus_width).child(glyph(&CLOSE, 14.0, k.c.text_weak)).on_press(move |s: &mut S| at(s).left_out = true))
        })
    }

    fn body(&self, k: &Skin) -> El {
        let st = self.state;
        let at = self.at.clone();
        let e = col().key("body").w_full().px(10.0).pt(8.0);
        if st.editing {
            // The kit's text area in the paragraph's own type and inset, so the words stay in place.
            let mut kit = k.kit.clone();
            kit.metrics.text_area = Some(TextAreaMetrics { style: ui(400.0), padding: 6.0 });
            let edit = self.at.clone();
            let area = TextArea::new(&st.typed).label("Email text").plain().auto_grow(1, 40).width(None).on_edit(move |s: &mut S| &mut edit(s).typed).on_blur(move |s: &mut S, _| at(s).editing = false);
            return e.child(col().key(self.part("edit")).w_full().radius(6.0).fill(wash(k)).border(1.0, k.divider).child(area.build(&kit)));
        }
        let mut words = st.body();
        let mut spans = Vec::new();
        let mut link = None;
        if let Some((label, url)) = &st.link {
            words.push(' ');
            let from = words.len();
            words.push_str(label);
            spans.push(Span::new(from, words.len()).weight(500.0).underline(k.c.text_weak));
            link = Some(Link::new(from..words.len(), url.clone()));
        }
        let mut p = rich(words, spans).font(ui(400.0)).color(k.c.text_strong).wrap().wrap_anywhere().w_full();
        if let Some(link) = link {
            p = p.link(link).on_link(|_: &mut S, url, tx| {
                tx.open_url(url).ok();
            });
        }
        let fade = if k.motion.overlay > 0.0 { Transition::asymmetric(Transition::opacity(), Transition::none()) } else { Transition::none() };
        let area = self.part("edit");
        // The pencil is the keyboard's way in; the text itself is a larger place to press.
        let p = k.interactive_with(col().key(format!("tone{}", st.tone)).w_full().padding(6.0).radius(6.0), wash(k), k.c.text_strong.alpha(0.1)).cursor(Cursor::Text).help("Press to edit").transition(fade).transition_motion(ease(k, 0.28), ease(k, 0.0)).child(p).on_press_tx(move |s: &mut S, tx| {
            at(s).edit();
            tx.focus_when_shown(area.clone(), false);
        });
        e.child(p)
    }

    fn tones(&self, k: &Skin) -> El {
        let st = self.state;
        let mut e = row().key("tones").flex_wrap().center_y().gap(4.0).shrink().min_w(0.0).role("group").label("Tone");
        for (i, t) in st.tones.iter().enumerate() {
            let at = self.at.clone();
            e = e.child(toggle(k, &t.label, i == st.tone && !st.is_own()).key(format!("tone{i}")).on_press(move |s: &mut S| at(s).pick_tone(i)));
        }
        let (at, area) = (self.at.clone(), self.part("edit"));
        let b = el().key(self.part("pencil")).size(28.0, 28.0).ml(4.0).center().radius(6.0);
        let b = if st.editing { b.fill(k.c.text_strong.alpha(0.1)) } else { b };
        e.child(pressable(b, k, "Edit text").help("Edit text").checked(st.editing).child(glyph(&PENCIL, 16.0, if st.editing { k.c.text_strong } else { k.c.text_weak })).on_press_tx(move |s: &mut S, tx| {
            at(s).edit();
            tx.focus_when_shown(area.clone(), false);
        }))
    }

    fn buttons(&self, k: &Skin) -> El {
        let sending = self.state.phase == Phase::Sending;
        let e = row().key("buttons").gap(8.0).center_y();
        let discard = small_button(k, "Discard", None, Weight::Secondary);
        if sending {
            let ink = k.c.text_contrast;
            let b = row().key("sending").min_h(28.0).px(10.0).gap(6.0).center().radius((k.geometry.radius - 2.0).max(4.0)).fill(k.accent).role("button").label("Sending").busy(true).disabled(true).child(spinner(k, 12.0, ink)).child(text("Sending").font(ui(500.0)).color(ink).a11y_hidden());
            return e.child(discard.disabled(true).opacity(0.5)).child(b);
        }
        let (at, told) = (self.at.clone(), self.on_discard.clone());
        let undo = self.part("undo");
        let discard = discard.on_press_tx(move |s: &mut S, tx| {
            let st = at(s);
            (st.phase, st.editing) = (Phase::Discarded, false);
            // This button goes; the keyboard carries on at the one that takes it back.
            tx.focus_when_shown(undo.clone(), tx.focus_visible());
            if let Some(f) = &told {
                f(s, tx);
            }
        });
        let send = small_button(k, "Send email", None, Weight::Primary);
        let ask = self.sender();
        e.child(discard).child(if self.state.email().is_some() { send.on_press_tx(move |s: &mut S, tx| ask(s, tx)) } else { send.disabled(true).opacity(0.5) })
    }

    /// What is left of the email once it is sent or discarded.
    fn receipt(&self, k: &Skin) -> El {
        let st = self.state;
        let sent = st.phase == Phase::Sent;
        let to = st.contacts.get(st.to).map_or("", |c| c.name.as_str());
        let file = st.attachment.as_ref().filter(|_| !st.left_out).map_or(String::new(), |f| format!(" with {f}"));
        let (words, bold) = if sent { (format!("Sent to {to}{file}"), vec![Span::new(8, 8 + to.len()).weight(500.0).color(k.c.text_strong)]) } else { ("Draft discarded".to_owned(), Vec::new()) };
        let (icon, ink, ground) = if sent { (&TICK, k.c.success.fg, soft(k, k.c.success.fg)) } else { (&CLOSE, k.c.text_weak, k.c.text_strong.alpha(0.08)) };
        let undo = (!sent || self.on_undo.is_some()).then(|| {
            let (at, told) = (self.at.clone(), self.on_undo.clone());
            ring(small_button(k, "Undo", None, Weight::Quiet).key(self.part("undo")), k, -k.geometry.focus_width).on_press_tx(move |s: &mut S, tx| {
                at(s).reopen();
                if let Some(f) = &told {
                    f(s, tx);
                }
            })
        });
        row()
            .key("receipt")
            .w_full()
            .pl(16.0)
            .pr(12.0)
            .py(12.0)
            .gap(10.0)
            .center_y()
            .transition(rise(k, 4.0))
            .child(el().size(24.0, 24.0).center().radius(6.0).fill(ground).a11y_hidden().child(glyph(icon, 16.0, ink)))
            .child(row().grow(1.0).min_w(0.0).role("status").live_region(LiveRegion::Polite).label(words.clone()).child(rich(words.clone(), bold).font(ui(400.0)).color(k.c.text_weak).truncate().help_when_truncated(words).a11y_hidden()))
            .children(undo)
    }

    /// Who wrote it and how far it is, with the decision beside it in the clean style.
    fn foot(&self, open: bool, k: &Skin) -> El {
        let clean = self.style == Style::Clean;
        let (badge, ink) = match self.state.phase {
            Phase::Draft | Phase::Sending => ("Ready for review", k.c.success.fg),
            Phase::Sent => ("Sent", k.c.success.fg),
            Phase::Discarded => ("Discarded", k.c.text_weak),
        };
        let ground = if self.state.phase == Phase::Discarded { k.c.text_strong.alpha(0.08) } else { soft(k, ink) };
        let badge = row().key(badge).px(6.0).py(2.0).radius(5.0).fill(ground).transition(rise(k, 0.0)).child(text(badge).font(small(500.0)).color(ink));
        // Where the row is narrow the buttons matter more than the agent's name.
        let agent = (!self.agent.is_empty() && !(open && clean && self.state.width > 0.0 && self.state.width < 380.0)).then(|| text(self.agent.clone()).key("agent").font(ui(400.0)).color(k.c.text_strong).truncate().help_when_truncated(self.agent.clone()));
        let end = open.then(|| if clean { Some(self.buttons(k)) } else { (!self.narrow()).then(|| hint(k)) }).flatten();
        let e = row().key("foot").w_full().min_h(if clean { 48.0 } else { 36.0 }).pl(if clean { 16.0 } else { 12.0 }).pr(10.0).py(if clean { 10.0 } else { 6.0 }).gap(8.0).center_y().flex_wrap();
        e.children(agent).child(badge).children(end.map(|b| row().key("end").grow(1.0).justify_end().child(b)))
    }
}

/// The keys that send, as this system names them.
fn hint(k: &Skin) -> El {
    text(if cfg!(target_os = "macos") { "⌘ Enter to send" } else { "Ctrl Enter to send" }).key("hint").font(small(400.0)).color(k.c.text_weak)
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Mods};

    struct Host {
        draft: EmailDraftState,
        sent: Vec<Email>,
        told: Vec<&'static str>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let k = &skin();
        let mut layer = Vec::new();
        let record = EmailRecord { reference: "SUB-1182".into(), ..EmailRecord::default() };
        let e = EmailDraft::new("email", record, &s.draft, |s: &mut Host| &mut s.draft).on_send(|s, e, _| s.sent.push(e)).on_discard(|s, _| s.told.push("discarded")).on_undo(|s, _| s.told.push("undone")).build(k, &mut layer);
        rune_kit::root(e, layer)
    }

    fn open(contacts: &[(&str, &str)]) -> Window<Host> {
        let tones = [Tone::new("Friendly", "Hi {first}, your plan renews."), Tone::new("Formal", "Dear {name}, your plan renews.")];
        let draft = EmailDraftState::new(contacts.iter().map(|(n, e)| Contact::new(n, e)), tones).attachment("Quote.pdf").link("Review quote", "https://example.com/quote");
        window(Host { draft, sent: Vec::new(), told: Vec::new() }, view, |_, _, _| false)
    }

    const TWO: &[(&str, &str)] = &[("Jonas Weber", "jonas@example.com"), ("Lena Hart", "lena@example.com")];

    fn send_keys(w: &mut Window<Host>) {
        w.rt.key(KeyEvent { key: Key::Enter, mods: Mods { cmd: true, ctrl: true, ..Mods::default() } });
        w.rt.frame(0.0);
    }

    #[test]
    fn the_host_is_handed_the_email_once_and_says_when_it_went() {
        let mut w = open(TWO);
        w.press("Formal");
        w.press("Remove Quote.pdf");
        w.press("Send email");
        send_keys(&mut w);
        let want = Email { to: Contact::new("Jonas Weber", "jonas@example.com"), body: "Dear Jonas Weber, your plan renews. Review quote: https://example.com/quote".into(), attachment: None };
        assert_eq!(w.rt.state.sent, [want]);
        assert!(w.shows("Sending") && !w.shows("Sent to"));
        w.rt.update(|s, _| s.draft.sent());
        w.wait(0.6);
        assert!(w.shows("Sent to Jonas Weber") && !w.shows("Discard"), "{:?}", w.read());
        w.press("Undo");
        w.wait(0.6);
        assert!(w.rt.state.told == ["undone"] && w.shows("Attach Quote.pdf"));
    }

    #[test]
    fn edited_words_stay_and_follow_the_recipient() {
        let mut w = open(TWO);
        w.tab_to("Edit text");
        w.key(Key::Enter);
        w.wait(0.1);
        assert_eq!(w.focused(), "Email text");
        w.key(Key::Text(" Thanks, Jonas!".into()));
        w.key(Key::Escape);
        w.wait(0.3);
        assert_eq!(w.focused(), "Edit text");
        w.press("Recipient: Jonas Weber");
        w.wait(0.3);
        w.key(Key::Down);
        w.key(Key::Escape);
        w.wait(0.3);
        assert_eq!((w.focused().as_str(), w.shows("Lena Hart")), ("Recipient: Jonas Weber", false), "Escape leaves the menu");
        w.key(Key::Enter);
        w.wait(0.3);
        w.key(Key::Down);
        w.key(Key::Enter);
        w.wait(0.3);
        assert_eq!(w.rt.state.draft.body(), "Hi Lena, your plan renews. Thanks, Lena!");
        w.press("Friendly");
        assert_eq!(w.rt.state.draft.body(), "Hi Lena, your plan renews.", "a tone puts its own words back");
    }

    #[test]
    fn the_keys_send_while_editing() {
        let mut w = open(TWO);
        w.press("Edit text");
        w.wait(0.1);
        w.key(Key::Text("!".into()));
        send_keys(&mut w);
        assert_eq!(w.rt.state.sent.len(), 1);
        assert!(w.rt.state.sent[0].body.starts_with("Hi Jonas, your plan renews.!"));
    }

    #[test]
    fn without_a_recipient_nothing_is_sent() {
        let mut w = open(&[]);
        assert!(w.shows("No recipient") && w.shows("Hi, your plan renews."));
        w.press("Send email");
        assert!(w.rt.state.sent.is_empty());
        w.tab_to("Discard");
        w.key(Key::Enter);
        w.wait(0.6);
        assert!(w.shows("Draft discarded"));
        w.key(Key::Enter);
        w.wait(0.6);
        assert!(w.shows("No recipient"), "the keyboard was already on Undo");
    }

    #[test]
    fn names_change_as_whole_words() {
        let (old, new) = (Contact::new("Jo Lee", ""), Contact::new("Émile Roy", ""));
        assert_eq!(rename("Jo, John and Jo Lee met Joe. Jo", &old, &new), "Émile, John and Émile Roy met Joe. Émile");
        assert_eq!(rename("Hi all", &Contact::default(), &new), "Hi all");
    }

    #[test]
    fn a_contact_without_an_address_is_never_the_recipient() {
        let mut w = open(&[("No Mail", ""), ("Jonas Weber", "jonas@example.com")]);
        w.press("Recipient: Jonas Weber");
        w.wait(0.3);
        assert!(w.shows("No Mail, No address"), "{:?}", w.read());
        w.press("No Mail, No address");
        w.key(Key::Escape);
        w.wait(0.3);
        assert!(w.shows("Recipient: Jonas Weber"), "{:?}", w.read());
        w.press("Send email");
        assert_eq!(w.rt.state.sent[0].to.email, "jonas@example.com");
    }
}
