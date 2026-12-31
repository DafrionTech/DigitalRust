//! The undo toast and the command palette.

use super::super::{Gallery, state, states};
use super::at;
use dionysus_ui_rune::components::{Command, CommandPalette, CommandPaletteState, Kbd, Pressed, Toast, Toasts, ToastsState, Weight, icon_button, icons, line, small, small_button, ui};
use dionysus_ui_rune::render::Skin;
use rune::{El, Icon, KeyEvent, Tx, col, row, text};

static BIN: Icon = Icon {
    name: "gallery-bin",
    view: 16.0,
    body: r#"<g fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8a1 1 0 0 0 1 .9h3.8a1 1 0 0 0 1-.9l.6-8M7 7v4M9 7v4"/></g>"#,
};

/// A report as a host keeps it: a delete marks it and removes nothing.
struct Report {
    id: &'static str,
    name: &'static str,
    files: &'static str,
    deleted: bool,
}

pub struct Demo {
    reports: Vec<Report>,
    toasts: ToastsState,
    palette: CommandPaletteState,
    /// What `--open` asked for, not shown yet.
    ask: String,
    did: String,
}

impl Demo {
    pub fn new(ask: &str) -> Demo {
        let report = |id, name, files| Report { id, name, files, deleted: false };
        let mut palette = CommandPaletteState::default();
        match ask {
            "palette" => palette.open(),
            "search" => palette.open_with("re"),
            _ => {}
        }
        Demo {
            reports: vec![report("seal", "Seal check, pump 4", "photo.png, readings.csv"), report("flow", "Flow test, hall B", "flow.pdf"), report("oil", "Oil change, pump 7", "No files")],
            toasts: ToastsState::default(),
            palette,
            ask: ask.to_owned(),
            did: "Nothing yet".into(),
        }
    }

    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        match std::mem::take(&mut self.ask).as_str() {
            "undo" => self.delete("seal", tx),
            "toasts" => {
                self.fail(tx);
                self.delete("seal", tx);
                self.delete("flow", tx);
            }
            _ => {}
        }
        self.toasts.poll(now, tx) | self.palette.poll(now, tx)
    }

    fn delete(&mut self, id: &str, tx: &mut Tx) {
        let Some(r) = self.reports.iter_mut().find(|r| r.id == id) else { return };
        r.deleted = true;
        self.toasts.show(Toast::undo(id, "Report deleted").detail(r.name), tx);
    }

    fn fail(&mut self, tx: &mut Tx) {
        self.toasts.show(Toast::failed("send", "The report was not sent").detail("The mail server did not answer.").action("Try again"), tx);
    }

    fn act(&mut self, id: &str, tx: &mut Tx) {
        match self.reports.iter_mut().find(|r| r.id == id) {
            Some(r) => r.deleted = false,
            None => self.toasts.show(Toast::new("sent", "Report sent"), tx),
        }
    }

    fn run(&mut self, id: &str, tx: &mut Tx) {
        match id {
            "restore" => self.reports.iter_mut().for_each(|r| r.deleted = false),
            "seal" | "flow" | "oil" => self.delete(id, tx),
            "erase" => self.reports.retain(|r| !r.deleted),
            _ => {}
        }
        self.did = commands().into_iter().find(|c| c.id() == id).map(|c| c.label().to_owned()).unwrap_or_default();
    }

    /// The window's keys: the palette's, each command's, and undo.
    pub fn key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if let Some(id) = self.toasts.undo_key(ev, tx) {
            self.act(&id, tx);
            return true;
        }
        match self.palette.key(ev, &commands(), tx) {
            Pressed::No => false,
            Pressed::Taken => true,
            Pressed::Run(id) => {
                self.run(&id, tx);
                true
            }
        }
    }
}

/// What this person may use. The last one is not theirs, so it is nowhere to be found.
fn commands() -> Vec<Command> {
    vec![
        Command::new("pumps", "Pumps").group("Page").icon(&icons::PAGE).keys("g"),
        Command::new("reports", "Reports").group("Page").icon(&icons::PAGE).keys("r"),
        Command::new("halls", "Halls and sites").group("Page").icon(&icons::PAGE),
        Command::new("new", "New report").group("Action").icon(&icons::PAGE).keys("n").also("create write"),
        Command::new("restore", "Bring every report back").group("Action").icon(&icons::RETRY).keys("mod shift r").also("undo trash"),
        Command::new("seal", "Delete seal check, pump 4").group("Action"),
        Command::new("flow", "Delete flow test, hall B").group("Action"),
        Command::new("copy", "Copy the link to this page").group("Action").icon(&icons::COPY).keys("mod shift c").also("share address"),
        Command::new("erase", "Erase deleted reports for good").group("Action").icon(&icons::ALERT).asks(
            "Erase the deleted reports?",
            "Their files go with them. This cannot be undone.",
            "Erase them",
        ),
        Command::new("people", "People and rights").group("Page").allowed(false),
    ]
}

pub fn toasts(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.overlays.quick;
    let rows = d.reports.iter().filter(|r| !r.deleted).map(|r| {
        let id = r.id;
        let words = col().grow(1.0).min_w(0.0).child(text(r.name).font(ui(500.0)).color(k.c.text_strong).truncate()).child(text(r.files).font(small(400.0)).color(k.c.text_weak).truncate());
        let delete = icon_button(k, &BIN, &format!("Delete {}", r.name), 28.0).on_press_tx(move |s: &mut Gallery, tx| at(s).quick.delete(id, tx));
        col().key(id).w_full().child(row().w_full().py(8.0).gap(8.0).center_y().child(words).child(delete)).child(line(k))
    });
    let back = row().child(small_button(k, "Bring every report back", None, Weight::Secondary).on_press_tx(|s: &mut Gallery, tx| at(s).quick.run("restore", tx)));
    let tell = row()
        .gap(8.0)
        .child(small_button(k, "Say something", None, Weight::Secondary).on_press_tx(|s: &mut Gallery, tx| at(s).quick.toasts.show(Toast::new("told", "The readings are up to date"), tx)))
        .child(small_button(k, "Fail", None, Weight::Secondary).on_press_tx(|s: &mut Gallery, tx| at(s).quick.fail(tx)));
    Toasts::new("toasts", &d.toasts, |s: &mut Gallery| &mut at(s).quick.toasts).on_action(|s, id, tx| at(s).quick.act(id, tx)).with_keys().build(k, layer);
    states(
        k,
        [
            state(k, "Delete one: it goes at once, and Undo brings it back with its files", col().w_full().child(line(k)).children(rows)),
            state(k, "What was deleted is only hidden", back),
            state(k, "Other toasts; a failure stays", tell),
        ],
    )
}

pub fn palette(s: &Gallery, k: &Skin, layer: &mut Vec<El>) -> El {
    let d = &s.overlays.quick;
    CommandPalette::new("commands", &d.palette, |s: &mut Gallery| &mut at(s).quick.palette, commands).on_run(|s, id, tx| at(s).quick.run(id, tx)).build(k, layer);
    Toasts::new("toasts", &d.toasts, |s: &mut Gallery| &mut at(s).quick.toasts).on_action(|s, id, tx| at(s).quick.act(id, tx)).with_keys().build(k, layer);
    let open = small_button(k, "Find a page or an action", Some(&icons::SEARCH), Weight::Secondary).on_press(|s: &mut Gallery| at(s).quick.palette.open());
    let keys = row().gap(8.0).center_y().child(open).child(Kbd::new("mod k").medium().build(k));
    let did = text(d.did.clone()).font(ui(400.0)).color(k.c.text_strong);
    states(k, [state(k, "From anywhere, by two keys", keys), state(k, "What it did last", did)])
}
