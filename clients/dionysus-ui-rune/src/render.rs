//! DUK on Rune: renders view descriptors as the List Report, the Object Page, the Edit Form and
//! the create operation's parameter form (DUK §4) in the application shell of the floorplans
//! (sidebar, breadcrumb, status bar), with the request boundary's distinct states. Views only emit gestures to their governing controller
//! through [`State::gesture`]; nothing Rune-native crosses into the controller contracts.

use crate::app::{AppClock, FormField, Kind, News, Offer, Pick, State, editor_words, is_change};
use crate::civil::{self, Date};
use crate::components::{Busy, DateTime, DateTimePicker, DateTimePickerState, NumberInput, NumberInputState, Switch, Time, LinkEntry, RichText, RichTextEditor, rich_text, CommandPalette, CommandPaletteState, Kbd, Toast, Toasts, ToastsState, icons, pressable};
use digitalrust_client_core::Clock;
use crate::description::{AppDescription, Display, Editor, Hint, noun, words};
use crate::picture::{Pictures, Shown};
use crate::transport::{related, show};
use digitalrust_client_core::controller::Gesture;
use digitalrust_client_core::transport::{Record, Refused};
use digitalrust_client_core::view::{Component, Source, ViewDescriptor, ViewKind, Widget};
use digitalrust_core::operation::FieldType;
use digitalrust_client_runtime::{Ending, Location, Reachability, Status};
use digitalrust_core::entity::Kind as RelKind;
use digitalrust_core::id::Id;
use rune::{Color, Current, Cx, El, FileDialogOptions, FileDialogResult, KeyEvent, Link, LiveRegion, ScrollSpec, SurfaceFit, TextEdit, TextStyle, Tx, col, icon, row, text};
use rune_kit::{BySize, Button, ButtonMetrics, ButtonVariant, Cell, ControlSize, Dialog, DialogMetrics, FieldMetrics, Kit, PaletteFocus, PaletteSeed, Placement, PopupRowMetrics, Select, SelectAppearance, Spinner, Table, TableColumn, TableState, TableStyle, TextArea, TextAreaMetrics, TextInput};
use crate::settings::{Choice, Settings};
use dionysus_theme::{Density, Depth, Geometry, Look, Motion, TOUCH_TARGET, TYPE, TypeStep};
use dionysus_visualization::ink::Hue;
use std::borrow::Cow;
use std::ops::Deref;
use std::collections::BTreeMap;
use std::time::{SystemTime, UNIX_EPOCH};

/// The app state plus what only Rune needs: the inputs' text and the list's table.
pub struct Ui {
    pub app: State,
    pub(crate) lookup: Option<crate::lookup::Lookup>,
    pub fields: BTreeMap<String, TextEdit>,
    pub table: TableState,
    /// Where `fields` were filled: a form's text is the person's from then on.
    filled_at: Option<digitalrust_client_runtime::Location>,
    /// How it is painted (DUK §5). Not in `app`: no controller, descriptor or gesture sees it.
    pub look: Look,
    /// The gallery's current entry in [`crate::SCENES`]; `None` outside the gallery.
    pub gallery: Option<usize>,
    /// The model diagram's view state: the class editor's camera, selection, pins and list (DUK §8).
    pub diagram: crate::diagram::Diagram,
    /// Keeping the model diagram's view state saved.
    pub diagram_saving: crate::diagram_saving::Saving,
    /// The form input whose choice list is open.
    pub open_select: Option<String>,
    /// The decimal fields of the form on screen, and its dates with a time; `fields` has their text.
    numbers: BTreeMap<String, NumberInputState>,
    moments: BTreeMap<String, DateTimePickerState>,
    /// The address being given to a link in a rich text field.
    link: LinkEntry,
    /// The date field whose calendar is open.
    pub calendar: Option<Calendar>,
    /// The Settings standard function: whether its page is open, and the saved choices. Like
    /// `look`, no controller, descriptor or gesture sees it.
    pub settings: Settings,
    /// The map packs in the application's data folder (ADR-037).
    #[cfg(feature = "map")]
    pub maps: crate::map_packs::MapPacks,
    /// The images values point at (`Display::Image`), per location for the session.
    pub pictures: Pictures,
    /// Opens the file chooser of a file field ([`native_chooser`]; tests put a fake here).
    pub chooser: FileChooser,
    /// The file field whose chooser could not open, and why.
    pub file_problem: Option<(String, String)>,
    /// How long the form on screen has waited for its answer; its button says so after a second.
    saving: Busy,
    /// What was just done, at the foot of the window, with Undo where the server has it (ADR-034).
    pub toasts: ToastsState,
    /// ⌘K, or Ctrl K: the pages and actions of [`crate::commands`].
    pub palette: CommandPaletteState,
}

/// Opens a file chooser for the form input named by the `&str`; its answer goes to
/// [`Ui::chosen`]. A seam: the client's is [`native_chooser`], tests answer with a fixed path or
/// a cancellation, so no dialog ever shows in a test.
pub type FileChooser = fn(&mut Ui, &str, &mut Tx);

/// The operating system's file chooser, through Rune (the XDG desktop portal on Linux, the system
/// dialogs on macOS and Windows), shown after this frame; the window keeps running while it is up.
pub fn native_chooser(_: &mut Ui, field: &str, tx: &mut Tx) {
    let field = field.to_owned();
    let options = FileDialogOptions { title: format!("Choose a file for {field}"), ..FileDialogOptions::default() };
    tx.open_file(options, move |s: &mut Ui, answer, _: &mut Tx| s.chosen(&field, answer));
}

impl Ui {
    pub fn new(app: State) -> Self {
        let diagram = crate::diagram::new(app.desc, &app.operations);
        let settings = Settings { enabled: app.desc.standard.settings, ..Settings::default() };
        let mut ui = Ui {
            app,
            lookup: None,
            fields: BTreeMap::new(),
            table: TableState::new().key("list"),
            filled_at: None,
            look: Look::default(),
            gallery: None,
            diagram,
            diagram_saving: Default::default(),
            open_select: None,
            numbers: BTreeMap::new(),
            moments: BTreeMap::new(),
            link: LinkEntry::default(),
            calendar: None,
            settings,
            #[cfg(feature = "map")]
            maps: Default::default(),
            pictures: Pictures::default(),
            chooser: native_chooser,
            file_problem: None,
            saving: Busy::default(),
            toasts: ToastsState::default(),
            palette: CommandPaletteState::default(),
        };
        ui.sync();
        ui
    }

    /// A new client in place of this one, painted the same way.
    pub fn reset(&mut self, app: State) {
        let (look, gallery, settings, chooser) = (self.look, self.gallery, self.settings.clone(), self.chooser);
        let pictures = std::mem::take(&mut self.pictures);
        #[cfg(feature = "map")]
        let maps = std::mem::take(&mut self.maps);
        *self = Ui { look, gallery, settings, #[cfg(feature = "map")] maps, pictures, chooser, ..Ui::new(app) };
    }

    /// The file chooser's answer for the form input `field`: a chosen file fills it with its
    /// absolute path; a cancellation leaves it as it was; a chooser that could not open says why.
    pub fn chosen(&mut self, field: &str, answer: FileDialogResult) {
        match answer {
            Ok(Some(path)) => {
                self.file_problem = None;
                let path = std::path::absolute(&path).unwrap_or(path);
                self.type_text(field, &path.to_string_lossy());
            }
            Ok(None) => {}
            Err(e) => self.file_problem = Some((field.to_owned(), e.to_string())),
        }
    }

    /// Closes what covers the client's views: Settings, a lookup.
    pub(crate) fn leave_functions(&mut self) {
        self.settings.open = false;
        if let Some(lookup) = &mut self.lookup {
            lookup.open = false;
        }
    }

    /// The list that `controller` governs; the shell raises "list" on it.
    pub(crate) fn go_to_list(&mut self, controller: &'static str) {
        self.leave_functions();
        self.app.gesture(controller, Gesture::Choose { action: "list", entity: None });
    }

    pub(crate) fn go_to_model(&mut self) {
        self.leave_functions();
        self.app.gesture(crate::app::DIAGRAM, Gesture::Choose { action: "show", entity: None });
    }

    pub(crate) fn go_to_inquiry(&mut self) {
        self.settings.open = false;
        if let Some(lookup) = &mut self.lookup {
            lookup.open = true;
        }
    }

    /// Back to the view before, or from Settings to the view it was opened over.
    pub(crate) fn go_back(&mut self) {
        if self.settings.open { self.settings.open = false } else { self.app.back() }
    }

    /// Says what became of a delete, or of the undo of one.
    fn tell(&mut self, news: News, tx: &mut Tx) {
        let toast = match news {
            News::Deleted(gone) => {
                let with = gone.with.iter().map(|w| format!("{w} went with it.")).collect::<Vec<_>>().join(" ");
                Toast::undo(gone.id.as_str(), format!("{} deleted", gone.name)).detail(with)
            }
            News::StillGone(gone, why, again) => {
                let toast = Toast::failed(gone.id.as_str(), format!("{} was not brought back", gone.name)).detail(why);
                if again { toast.action("Try again") } else { toast }
            }
        };
        self.toasts.show(toast, tx);
    }

    /// The person's choice on the Settings page: applied to the whole window at once, and saved
    /// for the next start.
    pub fn choose(&mut self, choice: Choice) {
        self.look = crate::settings::apply(self.look, &self.settings.saved, choice);
        self.settings.record(self.app.desc.component, choice);
    }

    /// The gallery shows entry `i` of [`crate::SCENES`] on a freshly seeded server.
    pub fn show_scene(&mut self, i: usize) {
        let i = i % crate::SCENES.len();
        self.reset(State::new(crate::transport::InProcess::seeded()));
        self.gallery = Some(i);
        // What the scene before made up.
        #[cfg(feature = "map")]
        {
            (self.maps.copying, self.maps.removing, self.maps.replacing) = (None, None, None);
        }
        (crate::SCENES[i].1)(self);
    }

    /// The application the client shows: the description is data, read without the controllers.
    pub fn desc(&self) -> &'static AppDescription {
        self.app.desc
    }

    /// Types `text` into the form's input `name`, as the keyboard does.
    pub fn type_text(&mut self, name: &str, text: &str) {
        self.fill(name, text);
        self.app.set_text(name, text);
    }

    /// Puts `value` into the input `name`.
    fn fill(&mut self, name: &str, value: &str) {
        match self.app.desc.hint_of(self.app.kind().ty, name).and_then(|h| h.editor.as_ref()) {
            Some(Editor::Decimal(_)) => {
                self.numbers.insert(name.to_owned(), NumberInputState::new(value.trim().parse().ok().filter(|v: &f64| v.is_finite())));
            }
            Some(Editor::DateTime) => {
                self.moments.insert(name.to_owned(), DateTimePickerState::read(value));
            }
            _ => {}
        }
        self.fields.insert(name.to_owned(), self.input(name, value));
    }

    /// The person changed the input `name` to `text` in a control that keeps its own state.
    fn changed(&mut self, name: &str, text: &str) {
        self.fields.insert(name.to_owned(), TextEdit::new(text));
        self.app.set_text(name, text);
    }

    /// An attribute's value as its input holds it: with its formatting where the hint says rich text.
    fn input(&self, name: &str, value: &str) -> TextEdit {
        if is_rich(self.app.desc, self.app.kind().ty, name) { rich_text::read(value) } else { TextEdit::new(value) }
    }

    /// Keeps each input's text equal to the server's value, or in a form to what was typed (its
    /// draft) once filled; true when one changed.
    pub(crate) fn sync(&mut self) -> bool {
        let shown = self.app.shown_values();
        let at = self.app.location();
        let here = self.filled_at.as_ref() == Some(at);
        let other = self.fields.len() != shown.len() || shown.keys().any(|k| !self.fields.contains_key(k));
        // Rich text is the same when it is written the same; how a server spells it may differ.
        let same = |e: &TextEdit, v: &str| if e.is_rich() { rich_text::write(e) == v || rich_text::write(e) == rich_text::write(&rich_text::read(v)) } else { e.text.as_str() == v };
        let differs = shown.iter().any(|(k, v)| self.fields.get(k).is_none_or(|e| !same(e, v)));
        let stale = other || (!here && !shown.is_empty()) || (differs && !(here && at.view == ViewKind::Edit));
        if stale {
            self.filled_at = (!shown.is_empty()).then(|| at.clone());
            (self.fields, self.numbers, self.moments) = Default::default();
            for (k, v) in shown {
                self.fill(&k, &v);
            }
        }
        stale
    }
}

/// Delivers due answers before input routes, and wakes for the next one.
pub fn poll(s: &mut Ui, now: f64, tx: &mut Tx) -> bool {
    let delivered = s.app.deliver(now);
    for news in std::mem::take(&mut s.app.news) {
        s.tell(news, tx);
    }
    let held = s.numbers.values_mut().fold(false, |changed, n| changed | n.poll(now, tx));
    let shown = s.toasts.poll(now, tx) | s.palette.poll(now, tx) | held;
    let (saved, look_again) = crate::diagram_saving::keep_saved(s);
    let lookup = crate::lookup::poll(s);
    let changed = s.sync();
    #[cfg(feature = "map")]
    let changed = s.maps.poll() | changed;
    if s.app.sending() {
        s.saving.start(tx);
    } else {
        s.saving.done();
    }
    let slow = s.saving.poll(now, tx);
    for due in s.app.next_due().into_iter().chain(look_again) {
        tx.wake_at(due);
    }
    delivered || changed || lookup || saved || slow || shown
}

/// A [`Look`] mapped onto rune-kit's token schema (`Kit`), with what the kit has no slot for.
#[derive(Clone)]
pub struct Skin {
    pub kit: Kit,
    pub look: Look,
    pub motion: Motion,
    /// StaleDataIndicator's colour; rune-kit has no "stale" state.
    pub stale: Color,
    /// The shell's and panels' levels and edges (DUK §5), which rune-kit has no slot for.
    pub ground: Color,
    pub chrome: Color,
    pub surface: Color,
    pub raised: Color,
    pub divider: Color,
    pub link: Color,
    pub accent: Color,
    pub selection: Color,
    pub geometry: Geometry,
    /// How cards and canvases are lit ([`Skin::card`], [`Skin::field`]).
    pub depth: Depth,
}

impl Deref for Skin {
    type Target = Kit;
    fn deref(&self) -> &Kit {
        &self.kit
    }
}

impl Skin {
    pub fn new(look: Look) -> Skin {
        let p = look.palette();
        Skin {
            kit: kit(&look),
            look,
            motion: look.motion(),
            stale: hex(p.stale),
            ground: hex(p.ground),
            chrome: hex(p.chrome),
            surface: hex(p.surface),
            raised: hex(p.raised),
            divider: hex(p.divider),
            link: hex(p.link),
            accent: hex(p.accent),
            selection: hex(p.selection),
            geometry: look.theme.geometry(),
            depth: look.depth(),
        }
    }

    /// The look's [`Depth`] on a card, after its fill and edge: a top-lit fill and a soft drop
    /// shadow; selected, an accent halo (a deeper shadow on a light ground). A flat theme's card
    /// is `e` as it was. [`Skin::card`] adds the hover.
    pub fn lit(&self, e: El, selected: bool) -> El {
        use rune::Shadow;
        let accent = self.accent;
        match self.depth {
            Depth::Flat => e,
            // Desktop's panels: a faint white sheen at the top over the fill, a long soft drop.
            Depth::Glow => {
                let e = e.linear_gradient(std::f32::consts::PI, [(0.0, accent.alpha(0.08)), (0.55, accent.alpha(0.0)), (1.0, Color::BLACK.alpha(0.14))]).shadow(8.0, 22.0, Color::BLACK.alpha(0.5));
                if selected { e.box_shadow(Shadow { blur: 26.0, spread: 2.0, color: accent.alpha(0.6), ..Shadow::default() }).box_shadow(tight_glow(accent)) } else { e }
            }
            Depth::Shadow => {
                let e = e.linear_gradient(std::f32::consts::PI, [(0.0, Color::WHITE.alpha(0.0)), (1.0, Color::BLACK.alpha(0.035))]).shadow(1.0, 3.0, Color::BLACK.alpha(0.10)).shadow(4.0, 12.0, Color::BLACK.alpha(0.06));
                if selected { e.box_shadow(Shadow { y: 4.0, blur: 14.0, color: accent.alpha(0.28), ..Shadow::default() }).box_shadow(Shadow { y: 1.0, blur: 4.0, spread: 1.0, color: accent.alpha(0.3), ..Shadow::default() }) } else { e }
            }
        }
    }

    /// A pressable card `w` by `h` points with corners `radius`, filled `fill` and edged
    /// `border` points wide: [`Skin::lit`], and under the pointer or keyboard focus an accent
    /// edge and halo (on a light ground, a deeper shadow) fade in. Call it before adding the
    /// card's children. A selected card keeps its accent edge `border` wide under the pointer.
    pub fn card(&self, e: El, fill: Color, border: f32, [w, h, radius]: [f32; 3], selected: bool) -> El {
        use rune::Shadow;
        // Each halo has a wide, soft layer and a tight one: a blur in screen points fades on a
        // box drawn small (a diagram at 25 %), and the tight layer keeps the glow readable there
        // while adding only a few points round a box at 100 %.
        let (halo, tight, edge) = match self.depth {
            Depth::Flat => return e,
            Depth::Glow => (Shadow { blur: 20.0, spread: 1.0, color: self.accent.alpha(0.6), ..Shadow::default() }, tight_glow(self.accent), self.accent),
            Depth::Shadow => (Shadow { y: 6.0, blur: 18.0, color: Color::BLACK.alpha(0.16), ..Shadow::default() }, Shadow { y: 2.0, blur: 5.0, color: Color::BLACK.alpha(0.14), ..Shadow::default() }, self.c.border_strong),
        };
        let edge = if selected { self.accent } else { edge };
        let fade = if self.motion.control > 0.0 { rune::Anim::from(rune::Curve::tween(self.motion.control.min(0.18), rune::Easing::EASE_OUT)) } else { rune::Anim::INSTANT };
        // Rune has no hover shadow: a copy of the card under its children carries one, shown
        // while the card's hover group is. Opaque, as Rune draws a shadow under the box too.
        let lifted = self.lit(rune::el().absolute(0.0, 0.0).size(w, h).radius(radius).fill(fill).border(border.max(1.0), edge), false);
        let lifted = lifted.box_shadow(halo).box_shadow(tight).group_opacity(0.0, 1.0).group_motion(fade, fade).a11y_hidden();
        self.lit(e, selected).hover_group().child(lifted)
    }

    /// The look's [`Depth`] on a canvas `w` by `h` points seen through `view`, after its fill: a
    /// dot every 24 points of the drawing (desktop's dotted field), panning and zooming with it,
    /// and, on a dark ground, an accent glow from the top right.
    pub fn field(&self, e: El, w: f32, h: f32, view: &dionysus_visualization::Viewport) -> El {
        let dot = match self.depth {
            Depth::Flat => return e,
            _ => self.divider,
        };
        let (step, origin) = dot_grid(view.zoom, [view.pan.x, view.pan.y]);
        let e = e.shape_with(move |[w, h], _| {
            let mut s = rune::Shape::new();
            let mut x = origin[0];
            while x < w {
                let mut y = origin[1];
                while y < h {
                    s = s.rounded_rect([x - 1.0, y - 1.0, 2.0, 2.0], 1.0, dot);
                    y += step;
                }
                x += step;
            }
            s
        });
        if self.depth == Depth::Glow { e.radial_gradient([0.85, 0.0], [w * 0.7, h * 0.8], [(0.0, self.accent.alpha(0.07)), (1.0, self.accent.alpha(0.0))]) } else { e }
    }

    /// The kit for a control whose selected state is written in the accent, as desktop's active
    /// tabs are: a segmented control's pill on the selection, edged and written in the accent
    /// (a hovered segment's ink too). A flat theme's is the kit.
    pub fn active(&self) -> Kit {
        let mut k = self.kit.clone();
        if self.depth != Depth::Flat {
            (k.c.bg_base, k.c.border_strong, k.c.text_base) = (self.selection, self.accent, self.accent);
        }
        k
    }

    /// The kit for a [`rune_kit::List`] whose active row is its selected one (pass the selected
    /// row's index to `List::active`): on a lit theme that row is on the selection with an accent
    /// check, as the tree's selected row is; the row under the pointer takes the same fill.
    /// A flat theme's is the kit.
    // shortcut: rune-kit's List writes every label in `text_strong`, so the selected label is not in
    // the accent as a tree row's is; give List a per-row label colour upstream if that matters.
    pub fn listed(&self) -> Kit {
        let mut k = self.kit.clone();
        if self.depth != Depth::Flat {
            (k.c.surface_raised_hover, k.c.std_icon_strong) = (self.selection, self.accent);
        }
        k
    }

    /// The look's [`Depth`] on a piece of the shell's chrome (a side column, a bar), after its
    /// fill: a faint top-lit sheen, on a dark ground an accent hairline along the edge facing the
    /// canvas, and a soft shadow cast `toward` the canvas (`[x, y]`, a unit step such as
    /// `[1.0, 0.0]` for a left column), so the chrome and the drawing read as two levels. Subtler
    /// than [`Skin::lit`]: chrome recedes. A flat theme's is `e`.
    pub fn lit_chrome(&self, e: El, [x, y]: [f32; 2]) -> El {
        use rune::Shadow;
        let (sheen, shade, edge, cast) = match self.depth {
            Depth::Flat => return e,
            Depth::Glow => (self.accent.alpha(0.04), Color::BLACK.alpha(0.12), self.accent.alpha(0.12), Color::BLACK.alpha(0.45)),
            Depth::Shadow => (Color::WHITE.alpha(0.0), Color::BLACK.alpha(0.02), Color::WHITE.alpha(0.0), Color::BLACK.alpha(0.08)),
        };
        e.linear_gradient(std::f32::consts::PI, [(0.0, sheen), (0.5, sheen.alpha(0.0)), (1.0, shade)])
            .box_shadow(Shadow { x: -x, y: -y, color: edge, inset: true, ..Shadow::default() })
            .box_shadow(Shadow { x: 3.0 * x, y: 3.0 * y, blur: 12.0, color: cast, ..Shadow::default() })
    }

    /// The press alone, for a control that shows the pointer in a way of its own or not at all: a
    /// tint while it is held, at once and in every look. [`Kit::interactive`] has it already.
    pub fn held(&self, e: El) -> El {
        e.press(self.c.text_strong.alpha(0.1))
    }

    /// A gap or padding at the look's density.
    pub fn s(&self, points: f32) -> f32 {
        self.look.density.space(points)
    }

    /// A step of the type scale as Rune sets it.
    pub fn ty(&self, step: TypeStep) -> TextStyle {
        TextStyle { tracking: step.tracking(), ..TextStyle::new(step.size, step.weight) }
    }

    /// A section or property label: small capitals with open spacing.
    pub fn overline(&self, words: &str, color: Color) -> El {
        let step = TYPE.overline;
        text(if step.uppercase { words.to_uppercase() } else { words.to_owned() }).font(self.ty(step)).color(color)
    }

    /// Secondary text under or beside a control.
    pub fn caption(&self, t: impl Into<String>) -> El {
        text(t).font(self.ty(TYPE.caption)).color(self.c.text_weak)
    }

    /// A panel on the ground: a card's fill, edge and corners, under its title.
    pub(crate) fn panel(&self, key: &str, title: &str) -> El {
        let card = col().key(key.to_owned()).gap(self.s(16.0)).padding(self.s(20.0)).fill(self.surface).border(1.0, self.divider).radius(self.geometry.card_radius);
        self.lit(card, false)
            .child(text(title.to_owned()).font(self.ty(TYPE.h2)).color(self.c.text_strong).role("heading"))
    }

    /// A tinted box for one outcome (RequestStates board): the outcome's colour on its edge, a
    /// trace of it in the fill.
    fn tinted(&self, key: &str, tone: Color) -> El {
        col().key(key.to_owned()).w_full().gap(self.s(6.0)).padding(self.s(16.0)).radius(self.geometry.card_radius).fill(tone.alpha(0.08)).border(1.0, tone.alpha(0.6))
    }
}

/// The ground of an inked figure ([`dionysus_visualization::ink`]), and a hue's colour on it.
pub(crate) fn inks(look: &Look) -> (&'static str, impl Fn(Hue) -> &'static str + use<>) {
    let c = look.inks();
    (c.paper, move |h: Hue| match h {
        Hue::Muted => c.muted,
        Hue::Rule => c.rule,
        Hue::Grey => c.grey,
        Hue::Blue => c.blue,
        Hue::Orange => c.orange,
        Hue::Green => c.green,
        _ => c.ink,
    })
}

/// The tight layer of a dark ground's hover and selection halo ([`Skin::card`]).
fn tight_glow(accent: Color) -> rune::Shadow {
    rune::Shadow { blur: 6.0, spread: 1.5, color: accent.alpha(0.55), ..rune::Shadow::default() }
}

/// The canvas dots' spacing and first dot on screen at `zoom` and `pan`: every 24 points of the
/// drawing, doubled or halved by powers of two to stay 16 to 48 points apart on screen, so a
/// far zoom never turns them to noise; still on the drawing's grid, so they move with it.
fn dot_grid(zoom: f32, pan: [f32; 2]) -> (f32, [f32; 2]) {
    let mut step = 24.0 * zoom.max(0.01);
    while step < 16.0 {
        step *= 2.0;
    }
    while step > 48.0 {
        step /= 2.0;
    }
    (step, pan.map(|p| p.rem_euclid(step)))
}

#[test]
fn canvas_dots_keep_their_spacing_and_follow_the_pan() {
    assert_eq!(dot_grid(1.0, [0.0, 0.0]), (24.0, [0.0, 0.0]));
    assert_eq!(dot_grid(1.0, [30.0, -5.0]), (24.0, [6.0, 19.0]));
    assert_eq!(dot_grid(0.25, [0.0, 0.0]).0, 24.0, "every fourth dot at 25 %");
    assert_eq!(dot_grid(3.0, [0.0, 0.0]).0, 36.0, "a dot every 12 pt of the drawing at 300 %");
}

pub(crate) fn hex(h: &str) -> Color {
    rune::color::hex(h).expect("theme colours are #RRGGBB")
}

/// The DUK tokens on rune-kit's schema (the mapping table is in EVIDENCE.md).
pub fn kit(look: &Look) -> Kit {
    let (p, g, m) = (look.palette(), look.theme.geometry(), look.motion());
    let (bg, accent, on_accent, border) = (hex(p.surface), hex(p.accent), hex(p.on_accent), hex(p.border));
    let mut k = Kit::from_palette_focus(PaletteSeed { bg, fg: hex(p.foreground), accent }, PaletteFocus::Custom(hex(p.focus)));
    // rune-kit paints its primary (Contrast) button in the foreground colour, so Phase 0's Save
    // showed no accent. Primary actions carry the accent, with the theme's ink on it.
    k.c.bg_contrast = accent;
    k.c.bg_accent = accent;
    k.c.text_contrast = on_accent;
    k.c.icon_contrast = on_accent;
    // Edges that identify a control; the kit's default is the foreground at low alpha (< 3:1).
    // A text input's edge is its elevation ring, which is painted in `border_base`.
    k.c.border_base = border;
    k.c.border_weak = border;
    k.c.border_strong = border;
    k.c.border_muted = border;
    k.c.std_border = border;
    // rune-kit floors secondary text at 4.5:1 on the surface only, not on its tinted layers.
    k.c.text_weak = hex(p.muted);
    k.c.text_muted = hex(p.muted);
    // A text input's placeholder ("empty" on a value the server left empty) is `text_faint`.
    k.c.text_faint = hex(p.muted);
    k.c.success.fg = hex(p.success);
    k.c.warning.fg = hex(p.warning);
    k.c.danger.fg = hex(p.failure);
    k.c.info.fg = hex(p.pending);
    // Fields and secondary buttons sit one level above the panels (the design's `raised`):
    // rune-kit fills fields with `bg_base` and secondary (Neutral) buttons with
    // `bg_button_neutral`, edged here by the control border.
    let raised = hex(p.raised);
    // `page` stays the surface: diagrams and galleries are painted on it.
    k.c.bg_base = raised;
    k.c.bg_button_neutral = raised;
    // Fields keep their own ring (they fall back to the buttons' when they have none).
    let input = k.elevation.input().to_vec();
    k.elevation.button_neutral = vec![rune::Shadow { spread: g.border_width, color: border, inset: true, ..rune::Shadow::default() }];
    k.elevation = k.elevation.clone().with_input(input);
    k.radius.md = g.radius;
    k.radius.sm = (g.radius * 0.75).round();
    // Buttons: 13 pt semibold labels, 32 to 44 points tall (Actions board: 36 and 40).
    k.ty.ui_medium = TextStyle::new(TYPE.label.size, 600.0).lh(20.0);
    let b = |height, padding_x| ButtonMetrics { height, padding_x, radius: g.radius, icon: 16.0 };
    k.metrics.button = Some(BySize { mini: b(24.0, 8.0), small: b(32.0, 12.0), regular: b(36.0, 14.0), large: b(40.0, 16.0), extra_large: b(TOUCH_TARGET, 18.0) });
    // Fields: 40 points tall, 12 in, the field radius; DUK's focus is a 2 pt ring outside the edge.
    k.metrics.field = Some(FieldMetrics { height: 40.0, large_height: TOUCH_TARGET, padding_x: 12.0, radius: g.field_radius, focus_width: g.focus_width, focus_offset: g.focus_offset });
    k.metrics.text_area = Some(TextAreaMetrics { style: TextStyle::new(TYPE.body.size, TYPE.body.weight).lh(21.0), padding: 10.0 });
    k.metrics.popup_row = Some(PopupRowMetrics { height: 36.0, radius: k.radius.sm });
    k.metrics.dialog = Some(DialogMetrics { radius: g.dialog_radius, padding: 22.0, title: Some(TextStyle::new(17.0, 600.0)) });
    // A field's edge is the kit's hairline ring (0.5 pt spread). R3AKT asks for 2 pt field borders
    // (§5), so its rings spread to the theme's border width; 1 pt themes keep the kit's hairline.
    if g.border_width > 1.0 {
        let input: Vec<rune::Shadow> = k.elevation.input().iter().map(|s| if s.blur == 0.0 { rune::Shadow { spread: g.border_width, ..*s } } else { *s }).collect();
        k.elevation = k.elevation.clone().with_input(input);
    }
    // A lit theme's hover is the accent, fading in and out as desktop's 180 ms transitions do.
    if look.depth() != Depth::Flat {
        // Pressed is a step stronger: rune-kit's own is fainter than this hover, so a press under the
        // pointer showed nothing.
        let hover = if look.depth() == Depth::Glow { 0.12 } else { 0.08 };
        (k.c.hover, k.c.pressed) = (k.alpha(accent, hover), k.alpha(accent, hover * 2.0));
        if m.control > 0.0 {
            let ease = |s: f32| rune::Anim::from(rune::Curve::tween(s, rune::Easing::EASE_OUT));
            k.motion.hover = Some((ease(0.12), ease(0.18)));
        }
    }
    let spring = |seconds: f32| if seconds > 0.0 { rune::Spring::new(seconds, 0.0) } else { rune::Spring::NONE };
    k.motion.control = spring(m.control);
    k.motion.overlay = spring(m.overlay);
    k.motion.disclosure = spring(m.overlay);
    k
}

pub(crate) const PRIMARY: ButtonVariant = ButtonVariant::Contrast;

/// The application shell (floorplans): the top bar, the sidebar with one entry per entity type,
/// the breadcrumb over the page, and the status bar.
pub fn view(s: &Ui, cx: &mut Cx<Ui>) -> El {
    let mut look = s.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    // Under either preference travel jumps; rune-kit's own controls follow this.
    cx.reduced_motion(look.motion.reduced || look.motion.energy_saving);
    let at = s.app.location();
    let mut layer = Vec::new();
    let page = match at.view {
        _ if s.settings.open => crate::settings_page::page(s, k),
        _ if s.lookup.as_ref().is_some_and(|lookup| lookup.open) => crate::lookup::page(s, k),
        ViewKind::List => list_report(s, k),
        ViewKind::Detail => object_page(s, k),
        ViewKind::Edit => form(s, k, &mut layer),
        ViewKind::Diagram => crate::diagram::page(s, k),
    };
    let main = main(breadcrumb(s, k), page, k);
    let body = col()
        .key("shell")
        .w_full()
        .h_full()
        .fill(k.ground)
        .children(s.gallery.map(|i| gallery_bar(s, i, k)))
        .child(top_bar(s, k))
        .child(row().key("frame").w_full().grow(1.0).shrink().min_h(0.0).items_stretch().child(sidebar(s, k)).child(main))
        .child(status_bar(s, k));
    delete_dialog(s, k, &mut layer);
    #[cfg(feature = "map")]
    crate::settings_page::map_dialogs(s, k, &mut layer);
    CommandPalette::new("commands", &s.palette, |s: &mut Ui| &mut s.palette, || crate::commands::commands(s)).on_run(|s, id, _| crate::commands::run(s, id)).build(k, &mut layer);
    Toasts::new("toasts", &s.toasts, |s: &mut Ui| &mut s.toasts).on_action(|s, id, _| s.app.undo(id)).with_keys().build(k, &mut layer);
    rune_kit::root(body, layer)
}

/// The page on screen under its breadcrumb; it scrolls.
pub(crate) fn main(crumbs: El, page: El, k: &Skin) -> El {
    col()
        .key("main")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .px(k.s(32.0))
        .py(k.s(24.0))
        .gap(k.s(20.0))
        .scroll(ScrollSpec { stick_bottom: false })
        .child(crumbs)
        .child(page)
}

/// `dionysus-gallery`'s bar: steps through the reference states and changes the look at run
/// time. Only `Ui::look` changes for a look; the client and its controllers stay as they are.
fn gallery_bar(s: &Ui, i: usize, k: &Skin) -> El {
    let n = crate::SCENES.len();
    let b = |label: String, f: fn(&mut Ui)| Button::new(label).variant(ButtonVariant::Outline).on_press(f).build(k).press_on_return();
    let flag = |on: bool| if on { "on" } else { "off" };
    let look = s.look;
    row()
        .key("gallery")
        .w_full()
        .flex_wrap()
        .gap(k.s(6.0))
        .padding(k.s(8.0))
        .center_y()
        .fill(k.c.layer_02)
        .child(text(format!("Gallery {}/{n}: {}", i + 1, crate::SCENES[i].0)).font(k.ty.body_medium).color(k.c.text_strong))
        .child(b("Previous state".into(), |s| s.show_scene(s.gallery.unwrap_or(0) + crate::SCENES.len() - 1)))
        .child(b("Next state".into(), |s| s.show_scene(s.gallery.unwrap_or(0) + 1)))
        .child(b(format!("Theme: {}", look.name()), |s| s.look = s.look.next()))
        .child(b(format!("Dense: {}", flag(look.density == Density::Dense)), |s| {
            s.look.density = if s.look.density == Density::Dense { Density::Regular } else { Density::Dense }
        }))
        .child(b(format!("Reduced motion: {}", flag(look.motion.reduced)), |s| s.look.motion.reduced ^= true))
        .child(b(format!("Energy saving: {}", flag(look.motion.energy_saving)), |s| s.look.motion.energy_saving ^= true))
}

pub fn heading(t: impl Into<String>, k: &Skin) -> El {
    text(t).font(TextStyle::new(20.0, 600.0)).color(k.c.text_strong).role("heading")
}

/// A page's title (the type scale's display step).
pub(crate) fn title(t: impl Into<String>, k: &Skin) -> El {
    text(t).font(k.ty(TYPE.display)).color(k.c.text_strong).role("heading")
}

fn spacer() -> El {
    col().grow(1.0)
}

/// A ghost action in the link colour: `label` for assistive technology, `shown` on screen
/// (`shown` is a part of `label`, so the visible words are in the accessible name).
fn quiet(label: String, shown: String, k: &Skin) -> Button {
    let (font, ink) = (TextStyle::new(TYPE.label.size, 600.0), k.link);
    Button::new(label).variant(ButtonVariant::Ghost).control_size(ControlSize::Small).label_with(move |_, _| text(shown).font(font).color(ink))
}

/// The top bar: the application's name, and the way to the command palette.
fn top_bar(s: &Ui, k: &Skin) -> El {
    row()
        .key("top")
        .w_full()
        .px(k.s(20.0))
        .py(k.s(12.0))
        .gap(k.s(16.0))
        .center_y()
        .fill(k.chrome)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.divider)
        .child(text(s.app.desc.title).font(TextStyle { tracking: -0.15, ..TextStyle::new(15.0, 700.0) }).color(k.c.text_strong))
        .child(k.caption("Dionysus client"))
        .child(spacer())
        .child(
            pressable(row().key("find").h(28.0).px(10.0).gap(8.0).center().radius(k.geometry.field_radius).border(1.0, k.divider), k, "Find a page or an action")
                .shortcut_hint(if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" })
                .child(crate::components::glyph(&icons::SEARCH, 14.0, k.c.text_weak))
                .child(k.caption("Find…").a11y_hidden())
                .child(Kbd::new(crate::components::command_palette::KEYS).build(k).a11y_hidden())
                .on_press(|s: &mut Ui| s.palette.open()),
        )
}

/// One sidebar entry: a button with the selected state as a fill, and a count when known.
fn nav_item(label: &str, count: Option<usize>, current: bool, k: &Skin) -> El {
    let mut e = row()
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .press_on_return()
        .w_full()
        .h(38.0)
        .px(k.s(12.0))
        .gap(k.s(10.0))
        .center_y()
        .radius(7.0)
        .focus_ring(k.geometry.focus_width, k.geometry.focus_offset, k.c.border_focus)
        .child(text(label.to_owned()).font(k.ty(TYPE.body)).color(if current && k.depth != Depth::Flat { k.accent } else { k.c.text_strong }).truncate().shrink().min_w(0.0).grow(1.0).a11y_hidden());
    if let Some(n) = count {
        e = e.description(format!("{n} on the server")).child(k.caption(n.to_string()).a11y_hidden());
    }
    if current { k.held(e.fill(k.selection)).current(Current::Page) } else { k.interactive(e) }
}

/// The sidebar: one entry per entity type of the description, in its order, with the number of
/// entities when their list was read; then the model diagram.
fn sidebar(s: &Ui, k: &Skin) -> El {
    let here = s.app.location();
    let mut nav = col()
        .key("nav")
        .role("navigation")
        .label("Main")
        .w(220.0)
        .shrink()
        .min_w(150.0)
        .fill(k.chrome)
        .border_sides([0.0, 1.0, 0.0, 0.0], k.divider)
        .px(k.s(12.0))
        .py(k.s(16.0))
        .gap(2.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(k.overline("Entities", k.c.text_weak).px(k.s(12.0)).py(6.0));
    if let Some(lookup) = &s.lookup {
        nav = nav.child(nav_item("Inquiry", None, !s.settings.open && lookup.open, k).key("inquiry").on_press(Ui::go_to_inquiry));
    }
    for kind in &s.app.desc.kinds {
        let list = Location { controller: kind.client, view: ViewKind::List, entity: None };
        let count = s.app.client.list(&list).map(|l| l.data.len());
        let client = kind.client;
        nav = nav.child(
            nav_item(kind.plural, count, !s.settings.open && here.controller == client, k)
                .key(format!("type-{}", kind.ty))
                .on_press(move |s: &mut Ui| s.go_to_list(client)),
        );
    }
    nav = nav.child(k.overline("Diagrams", k.c.text_weak).px(k.s(12.0)).pt(k.s(16.0)).pb(6.0)).child(
        nav_item("Model", None, !s.settings.open && here.view == ViewKind::Diagram && s.lookup.as_ref().is_none_or(|lookup| !lookup.open), k)
            .key("model")
            .help("The model diagram: entity types and relationships")
            .on_press(Ui::go_to_model),
    );
    // The standard functions, the same in every application, below the model's entries.
    if !s.settings.enabled {
        return nav;
    }
    nav.child(spacer().min_h(k.s(16.0))).child(rune::el().h(1.0).w_full().fill(k.divider).a11y_hidden()).child(
        nav_item("Settings", None, s.settings.open, k)
            .key("settings")
            .mt(k.s(8.0))
            .help("Theme, appearance and density of this application")
            .on_press(|s: &mut Ui| s.settings.open = true),
    )
}

/// What the breadcrumb calls a view: the list's plural, the entity's label, Edit, or Model.
pub(crate) fn crumb(s: &Ui, at: &Location) -> String {
    if at.view == ViewKind::Diagram {
        return "Model".into();
    }
    let kind = s.app.desc.kind_of_client(at.controller);
    match (at.view, &at.entity) {
        (ViewKind::List, _) => kind.plural.into(),
        (ViewKind::Edit, Some(_)) => "Edit".into(),
        (ViewKind::Edit, None) => format!("New {}", noun(kind.ty)),
        (_, Some(id)) => s.app.client.entity(id).and_then(|r| s.app.desc.label(&r.data)).unwrap_or_else(|| kind.ty.into()),
        (_, None) => kind.ty.into(),
    }
}

pub(crate) fn crumb_bar(k: &Skin) -> El {
    row().key("crumbs").role("navigation").label("Breadcrumb").gap(k.s(10.0)).center_y().min_h(32.0)
}

/// The breadcrumb: Back, then the path the person navigated (Movie → Director by
/// `show_director`), not the model's containment; the last four steps of it.
fn breadcrumb(s: &Ui, k: &Skin) -> El {
    if s.settings.open {
        return crate::settings_page::crumbs::<Ui>(k);
    }
    let path = s.app.client.navigation();
    let shown = &path[path.len().saturating_sub(4)..];
    let mut bar = crumb_bar(k);
    if !s.app.client.can_go_back() {
        // The first view: nothing to go back to, and its title says where this is.
        return bar;
    }
    bar = bar.child(back(Ui::go_back, k));
    if path.len() > shown.len() {
        bar = bar.child(k.caption("…"));
    }
    for (i, at) in shown.iter().enumerate() {
        let last = i + 1 == shown.len();
        if i > 0 {
            bar = bar.child(k.caption("/").a11y_hidden());
        }
        let t = text(crumb(s, at)).font(TextStyle::new(13.0, if last { 600.0 } else { 400.0 }));
        bar = bar.child(if last { t.color(k.c.text_strong).current(Current::Location) } else { t.color(k.link) });
    }
    bar
}

/// The breadcrumb's Back button.
pub(crate) fn back<S: 'static>(f: fn(&mut S), k: &Skin) -> El {
    let (font, ink) = (TextStyle::new(18.0, 500.0), k.c.text_strong);
    Button::new("Back")
        .control_size(ControlSize::Small)
        .help("Back to the previous view")
        .label_with(move |_, _| text("‹").font(font).color(ink))
        .on_press(f)
        .build(k)
        .press_on_return()
}

/// The status bar: the connection, the requests in flight, the server.
fn status_bar(s: &Ui, k: &Skin) -> El {
    if let Some(lookup) = &s.lookup {
        let (state, pending) = crate::lookup::status(lookup);
        return row().key("status").w_full().px(k.s(20.0)).py(k.s(8.0)).gap(k.s(16.0)).center_y().fill(k.chrome)
            .border_sides([1.0, 0.0, 0.0, 0.0], k.divider)
            .child(text(state).font(k.ty(TYPE.caption)).color(k.c.text_strong).live_region(LiveRegion::Polite))
            .child(text(pending).font(k.ty(TYPE.caption)).color(k.c.text_weak))
            .child(spacer())
            .child(k.caption(format!("Server: {}", s.app.remote.as_ref().map_or("unavailable", |r| r.address.as_str()))));
    }
    let n = s.app.client.pending().len();
    let title = s.app.desc.title;
    let server = s.app.remote.as_ref().map_or_else(|| format!("in-process {title}"), |r| format!("{title} over HTTP at {}", r.address));
    let (dot, state) = match s.app.client.reachability() {
        Reachability::Unreachable { since } => (k.c.danger.fg, format!("Out of reach since {}. Earlier data is marked with its time.", clock(since))),
        Reachability::Reachable => (k.c.success.fg, "Connected".to_owned()),
    };
    let pending = match n {
        0 => "No request in flight".to_owned(),
        1 => "1 request in flight".to_owned(),
        n => format!("{n} requests in flight"),
    };
    let small = k.ty(TYPE.caption);
    row()
        .key("status")
        .w_full()
        .px(k.s(20.0))
        .py(k.s(8.0))
        .gap(k.s(16.0))
        .center_y()
        .fill(k.chrome)
        .border_sides([1.0, 0.0, 0.0, 0.0], k.divider)
        .child(row().gap(6.0).center_y().child(rune::el().w(8.0).h(8.0).radius(4.0).fill(dot).a11y_hidden()).child(text(state).font(small).color(k.c.text_strong)))
        .child(text("|").font(small).color(k.c.text_weak).a11y_hidden())
        .child(text(pending).font(small).color(if n > 0 { k.c.info.fg } else { k.c.text_strong }).live_region(LiveRegion::Polite))
        .child(spacer())
        .child(text(format!("Server: {server}")).font(small).color(k.c.text_weak).truncate().shrink().min_w(0.0))
}

/// RequestBoundary (DUK §3): pending, not found, refusal and failure each with its own look and words.
fn boundary(status: Status<'_>, what: &str, have_data: bool, k: &Skin) -> Option<El> {
    let panel = |key: &str, title: String, detail: String, tone: Color, live: LiveRegion| {
        k.tinted(key, tone)
            .live_region(live)
            .child(text(title).font(TextStyle::new(TYPE.body.size, 600.0)).color(tone))
            .child(text(detail).font(k.ty(TYPE.label)).color(k.c.text_weak).wrap())
    };
    match status {
        Status::Idle | Status::Ended(Ending::Found) => None,
        Status::Pending(p) if p.lost => Some(panel(
            "lost",
            "Waiting for the server's answer".into(),
            "No answer arrived: the server is out of reach. The change is not known to be done, and it is not sent again.".into(),
            k.c.info.fg,
            LiveRegion::Polite,
        )),
        Status::Pending(p) => {
            let title = if is_change(p.call.operation.method) {
                "Sending the change…".to_owned()
            } else if have_data {
                "Waiting for the server…".to_owned()
            } else {
                format!("Loading {what}…")
            };
            let tone = k.c.info.fg;
            Some(
                row()
                    .key("pending")
                    .w_full()
                    .gap(k.s(12.0))
                    .center_y()
                    .px(k.s(16.0))
                    .py(k.s(12.0))
                    .radius(k.geometry.card_radius)
                    .fill(tone.alpha(0.08))
                    .border(1.0, tone.alpha(0.6))
                    .busy(true)
                    .live_region(LiveRegion::Polite)
                    .children(k.motion.continuous.then(|| Spinner::new().build(k)))
                    .child(col().gap(k.s(2.0)).child(text(title).font(TextStyle::new(TYPE.body.size, 600.0)).color(tone)).child(text("The request is in flight. You can keep working.").font(k.ty(TYPE.label)).color(k.c.text_weak))),
            )
        }
        Status::Ended(Ending::NotFound) => Some(panel("not-found", "Not found".into(), format!("The server has no such {what}."), k.c.text_muted, LiveRegion::Polite)),
        Status::Ended(Ending::Refused(r)) => {
            let (title, detail) = match r {
                Refused::NotAllowed => ("Not allowed".to_owned(), "The server does not allow you this operation.".to_owned()),
                Refused::UnknownOperation => ("Unknown operation".to_owned(), "The server does not offer this operation.".to_owned()),
                Refused::InvalidInput(invalid) => ("Invalid input".to_owned(), format!("Refused by the check: {}.", invalid.message)),
            };
            Some(panel("refused", title, detail, k.c.warning.fg, LiveRegion::Assertive))
        }
        Status::Ended(Ending::Failed) => Some(panel(
            "failure",
            "Failure".into(),
            format!("The request for {what} failed on the server. This is not an empty result; nothing is known about the data."),
            k.c.danger.fg,
            LiveRegion::Assertive,
        )),
    }
}

/// A time as the person reads it: hours, minutes and seconds, UTC.
// shortcut: UTC, no date and no locale; use the person's time zone once the client has a locale.
fn clock(t: SystemTime) -> String {
    let s = t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) % 86_400;
    format!("{:02}:{:02}:{:02} UTC", s / 3600, s / 60 % 60, s % 60)
}

/// Data from an earlier answer is never shown as current (Dionysus 4.3): it says when it was
/// received. With nothing received and the server out of reach, it says that instead.
fn earlier(s: &Ui, snapshot: Option<(SystemTime, bool)>, k: &Skin) -> Option<El> {
    let since = match s.app.client.reachability() {
        Reachability::Unreachable { since } => Some(since),
        Reachability::Reachable => None,
    };
    let (key, title, detail) = match (snapshot, since) {
        (Some((received, true)), Some(since)) => ("earlier", format!("Earlier data, received at {}", clock(received)), format!("The server is out of reach since {}. This is what it last sent; it may have changed since.", clock(since))),
        (Some((received, true)), None) => ("earlier", format!("Earlier data, received at {}", clock(received)), "Not read again since the server was out of reach; it may have changed since.".to_owned()),
        (None, Some(since)) => ("out-of-reach", "Out of reach".to_owned(), format!("The server is out of reach since {}. Nothing was received for this view.", clock(since))),
        _ => return None,
    };
    Some(
        k.tinted(key, k.stale)
            .live_region(LiveRegion::Polite)
            .child(text(title).font(TextStyle::new(TYPE.body.size, 600.0)).color(k.stale))
            .child(text(detail).font(k.ty(TYPE.label)).color(k.c.text_weak).wrap()),
    )
}

/// The List Report's columns: the description's choice for the type, else the value an entity is
/// shown by (its label, never its identifier), its value references and its to-one aggregations.
pub(crate) fn list_columns(desc: &AppDescription, v: &ViewDescriptor) -> Vec<(String, String)> {
    let model = desc.model;
    let to_one = |name: &str| model.sides(v.entity_type).any(|s| s.far.role == name && s.far.navigable && s.far.max == Some(1));
    if let Some((_, chosen)) = desc.columns.iter().find(|(t, _)| *t == v.entity_type) {
        return chosen.iter().map(|&n| (if to_one(n) { format!("@{n}") } else { n.to_owned() }, desc.caption(v.entity_type, n))).collect();
    }
    let label_value = desc.label_attribute(v.entity_type).filter(|n| v.widget(n).is_some()).unwrap_or("name");
    let mut cols = vec![(label_value.to_owned(), desc.caption(v.entity_type, label_value))];
    let mut covered = Vec::new();
    for w in &v.widgets {
        if let Source::ValueReference(r) = w.source {
            cols.push((w.name.to_owned(), desc.caption(v.entity_type, w.name)));
            covered.push(r.role);
        }
    }
    // A to-one aggregation shows its label, unless a value reference already does.
    for side in model.sides(v.entity_type) {
        if side.far.navigable && side.far.max == Some(1) && side.relationship.kind == RelKind::Aggregation && !covered.contains(&side.far.role) {
            cols.push((format!("@{}", side.far.role), desc.caption(v.entity_type, side.far.role)));
        }
    }
    cols
}

/// Whether an attribute holds rich text: the markup [`rich_text`] reads and writes.
fn is_rich(desc: &AppDescription, ty: &str, name: &str) -> bool {
    desc.hint_of(ty, name).and_then(|h| h.editor.as_ref()) == Some(&Editor::RichText)
}

fn cell_text(record: &Record, column: &str) -> String {
    match column.strip_prefix('@') {
        Some(role) => related(record, role).unwrap_or_default().into_iter().map(|(_, l)| l).collect::<Vec<_>>().join(", "),
        None => record.values.get(column).map(show).unwrap_or_default(),
    }
}

fn list_ids(s: &Ui) -> &[Id] {
    s.app.client.list(s.app.location()).map_or(&[], |l| l.data.as_slice())
}

/// The List Report floorplan: the heading with the create action, the count, and the table in a
/// panel (header row, 40 pt rows, 32 dense, the selection tinted).
fn list_report(s: &Ui, k: &Skin) -> El {
    let v = s.app.view();
    let desc = s.app.desc;
    let kind = desc.kind_of_client(v.controller);
    let at = s.app.location();
    let list = s.app.client.list(at);
    let mut top = row()
        .key("heading")
        .w_full()
        .gap(k.s(16.0))
        .items_end()
        .child(col().gap(4.0).grow(1.0).shrink().min_w(0.0).child(k.overline(&format!("{} · list", kind.client), k.c.text_weak)).child(title(kind.plural, k)));
    if s.app.client.permission(kind.client, "create").offered() {
        let client = kind.client;
        top = top.child(
            Button::new(format!("New {}", noun(kind.ty)))
                .variant(PRIMARY)
                .control_size(ControlSize::Large)
                .on_press(move |s: &mut Ui| s.app.gesture(client, Gesture::Choose { action: "add", entity: None }))
                .build(k)
                .press_on_return(),
        );
    }
    let plural = kind.plural.to_lowercase();
    let mut page = col().key("list-report").w_full().gap(k.s(20.0)).child(top);
    page = page.children(earlier(s, list.map(|l| (l.received, l.earlier)), k));
    if let Some(b) = boundary(s.app.client.status(at), &plural, list.is_some(), k) {
        page = page.child(b);
    }
    let Some(list) = list else { return page };
    if list.data.is_empty() {
        return page.child(
            col()
                .key("empty")
                .w_full()
                .gap(6.0)
                .padding(k.s(16.0))
                .radius(k.geometry.card_radius)
                .border(1.0, k.c.border_base)
                .border_dash(4.0, 3.0)
                .child(text(format!("No {plural} on the server.")).font(TextStyle::new(TYPE.body.size, 600.0)).color(k.c.text_strong))
                .child(k.caption("The server answered with an empty list.")),
        );
    }
    let n = list.data.len();
    page = page.child(row().w_full().child(spacer()).child(k.caption(format!("{n} {}", if n == 1 { noun(kind.ty) } else { plural.clone() }))));
    let cols = list_columns(desc, v);
    let controller = v.controller;
    let open = kind.open;
    let row_height = k.look.density.row_height();
    let style = TableStyle {
        row_height,
        header_height: 40.0,
        cell_pad: 16.0,
        font: k.ty(TYPE.body),
        header_font: TextStyle::new(TYPE.caption.size, 600.0),
        text: k.c.text_strong,
        muted: k.c.text_weak,
        header_text: k.c.text_weak,
        rule: k.divider,
        selected: k.selection,
        stripe: Color::TRANSPARENT,
        ..TableStyle::from_kit(k)
    };
    let rule = k.raised;
    let mut table = Table::new(|s: &Ui| &s.table, |s: &mut Ui| &mut s.table, |s: &Ui| list_ids(s).len(), |s: &Ui, i| Cow::Borrowed(list_ids(s)[i].as_str()))
        .name(kind.plural)
        .style(style)
        .row(move |_: &Ui, _, r: El| r.border_sides([0.0, 0.0, 1.0, 0.0], rule))
        .on_open(move |s: &mut Ui, id: &str, _: &mut Tx| s.app.gesture(controller, Gesture::Choose { action: open, entity: Some(Id::from_text(id)) }));
    for (i, (id, title)) in cols.iter().enumerate() {
        // Shares, not fixed widths, so a narrow window keeps every column readable.
        table = table.column(TableColumn::new(id.clone(), title.clone()).flex(if i == 0 { 1.5 } else { 1.0 }));
    }
    let first = cols[0].0.clone();
    let (strong, ink) = (TextStyle::new(TYPE.body.size, 600.0), k.c.text_strong);
    let ty = v.entity_type;
    let table = table.cell(move |s: &Ui, i, column| {
        let text = s.app.client.entity(&list_ids(s)[i]).map(|r| cell_text(&r.data, column)).unwrap_or_default();
        let display = if column.starts_with('@') { Display::Text } else { desc.display_of(ty, column) };
        if text.is_empty() {
            Cell::text("—").muted()
        } else if display == Display::Link {
            Cell::el(link(&text, column, &Skin::new(s.look)).truncate().shrink().min_w(0.0))
        } else if display == Display::Image {
            // A thumbnail inside the row's height (40 points, 32 dense).
            let side = row_height - 8.0;
            Cell::el(picture(s, &text, column, [side * 1.5, side], Caption::Beside, &Skin::new(s.look)))
        } else if column == first {
            // The entity's own name, as the List Report's first column sets it.
            let text = desc.shown(ty, column, &text);
            Cell::el(rune::text(text.clone()).font(strong).color(ink).truncate().shrink().min_w(0.0).help_when_truncated(text))
        } else {
            Cell::text(desc.shown(ty, column, &text))
        }
    });
    let rows = n as f32;
    page.child(
        col()
            .key("table-frame")
            .w_full()
            .padding(1.0)
            .fill(k.surface)
            .border(1.0, k.divider)
            .radius(k.geometry.card_radius)
            .clip_soft(0.0)
            .child(table.build(s, k).h(40.0 + row_height * rows.min(12.0))),
    )
    .child(k.caption("Arrow keys move, Return opens."))
}

/// The Object Page floorplan: the type and title over the actions, then the properties and the
/// relationships in two panels side by side (stacked when narrow).
fn object_page(s: &Ui, k: &Skin) -> El {
    let v = s.app.view();
    let desc = s.app.desc;
    let kind = desc.kind_of_client(v.controller);
    let at = s.app.location();
    let record = at.entity.as_ref().and_then(|id| s.app.client.entity(id));
    let what = noun(kind.ty);
    let mut page = col().key("object-page").w_full().gap(k.s(20.0));
    let banner = boundary(s.app.client.status(at), &what, record.is_some(), k);
    let stale = earlier(s, record.map(|r| (r.received, r.earlier)), k);
    let Some(record) = record else {
        // Nothing arrived: no title, no empty fields, only what the boundary says.
        return page.child(title(kind.ty, k)).children(stale).children(banner);
    };
    let record = &record.data;
    page = page.child(
        col()
            .key("title")
            .gap(k.s(8.0))
            .child(k.overline(&words(kind.ty), k.accent))
            .child(title(desc.label(record).unwrap_or_else(|| format!("Unnamed {what}")), k)),
    );
    page = page.children(stale).children(banner);
    page = page.child(actions(s, v, record, k));
    let shown = v.widgets.iter().filter(|w| !desc.hidden(kind.ty, w.name));
    let props = shown.clone().filter(|w| !matches!(w.source, Source::Role(_))).map(|w| property(s, kind.ty, w, desc.hint_of(kind.ty, w.name), k));
    let roles = shown.filter(|w| matches!(w.source, Source::Role(_))).map(|w| relationship(s, v.controller, w, record, k));
    page.child(
        row()
            .key("panels")
            .w_full()
            .flex_wrap()
            .gap(k.s(20.0))
            .align_y(rune::Align::Start)
            // Each panel starts at 340 points and grows: below about 700 they stack (the narrow layout).
            .child(k.panel("properties", "Properties").w(340.0).grow(1.0).child(row().w_full().flex_wrap().gaps(k.s(16.0), 0.0).children(props)))
            .child(k.panel("relationships", "Relationships").w(340.0).grow(1.0).children(roles)),
    )
}

/// PermissionGuard: an action is offered only when the server allowed it (unknown fails closed).
/// Edit is the primary action, the page's own actions secondary, Delete destructive at the end.
fn actions(s: &Ui, v: &ViewDescriptor, record: &Record, k: &Skin) -> El {
    let mut bar = row().key("actions").w_full().flex_wrap().gap(k.s(8.0)).center_y();
    let controller = v.controller;
    if s.app.client.permission(controller, "save").offered() {
        let id = record.id.clone();
        bar = bar.child(
            Button::new("Edit")
                .variant(PRIMARY)
                .on_press(move |s: &mut Ui| s.app.gesture(controller, Gesture::Choose { action: "edit", entity: Some(id.clone()) }))
                .build(k)
                .press_on_return(),
        );
    }
    for a in &s.app.desc.page_actions {
        let (controller, action, label) = (a.client, a.action, a.label);
        if controller != v.controller || !s.app.client.permission(controller, action).offered() {
            continue;
        }
        let id = record.id.clone();
        bar = bar.child(
            Button::new(label)
                .label_with(move |font, ink| text(format!("{label} ›")).font(font).color(ink))
                .on_press(move |s: &mut Ui| s.app.gesture(controller, Gesture::Choose { action, entity: Some(id.clone()) }))
                .build(k)
                .press_on_return(),
        );
    }
    if s.app.client.permission(controller, "delete").offered() {
        let at_once = s.app.delete_can_be_undone();
        bar = bar.child(spacer()).child(
            Button::new("Delete")
                .variant(ButtonVariant::Danger)
                // Three dots: it asks first.
                .label_with(move |font, ink| text(if at_once { "Delete" } else { "Delete…" }).font(font).color(ink))
                .on_press(|s: &mut Ui| s.app.delete())
                .build(k)
                .press_on_return(),
        );
    }
    bar
}

/// ReadOnlyField / ValueReferenceWidget on the Object Page: its label in small capitals over the
/// value, shown, focusable and never editable. A hint shows a link as a link, multi-line text on
/// several lines and a secret masked.
fn property(s: &Ui, ty: &str, w: &Widget, hint: Option<&Hint>, k: &Skin) -> El {
    let name = w.name;
    let editor = hint.and_then(|h| h.editor.as_ref());
    let what = match (w.component, editor) {
        (Component::ValueReference, _) => "value reference, read-only".to_owned(),
        (Component::ReadOnlyField, _) => "read-only".to_owned(),
        (Component::IntegerField, _) => "whole number".to_owned(),
        (_, Some(e)) => editor_words(e),
        _ => "text".to_owned(),
    };
    let edit = s.fields.get(name).cloned().unwrap_or_default();
    let multiline = matches!(editor, Some(Editor::Multiline | Editor::RichText));
    let display = hint.map_or(Display::Text, |h| h.display);
    let shown = if display == Display::Link {
        link(edit.text.as_str(), name, k)
    } else if display == Display::Image {
        picture(s, edit.text.as_str(), name, [240.0, 180.0], Caption::Under, k)
    } else if editor == Some(&Editor::RichText) {
        // Read as it is formatted; the words can be selected and its links followed.
        let value = rich_text::write(&edit);
        if value.is_empty() { text("—").font(k.ty(TYPE.body)).color(k.c.text_weak) } else { RichText::new(&value).font(k.ty(TYPE.body)).build::<Ui>(k) }.role("group").label(name).description(what)
    } else if matches!(editor, Some(Editor::Switch | Editor::DateTime)) {
        let value = s.app.desc.shown(ty, name, edit.text.as_str());
        let ink = if value.is_empty() { k.c.text_weak } else { k.c.text_strong };
        row().w_full().h(24.0).center_y().role("group").label(name).description(what).child(text(if value.is_empty() { "—".to_owned() } else { value }).font(k.ty(TYPE.body)).color(ink).selectable(true))
    } else if multiline {
        TextArea::new(&edit).label(name).description(what).placeholder("—").read_only(true).plain().auto_grow(1, 8).width(None).on_edit(move |s: &mut Ui| s.fields.entry(name.to_owned()).or_default()).build(k)
    } else {
        let input = TextInput::new(&edit)
            .label(name)
            .description(what)
            .placeholder("—")
            // Detail views never edit (ViewDescriptor says editable: false); read-only fields never do.
            .read_only(!w.editable)
            .plain()
            .text_style(k.ty(TYPE.body))
            .height(24.0)
            .width(None)
            .on_edit(move |s: &mut Ui| s.fields.entry(name.to_owned()).or_default());
        if editor == Some(&Editor::Secret) { input.secure() } else { input }.build(k)
    };
    // shortcut: a plain field still pads its text by the field padding; pulled back so the value
    // lines up with its label. Drop once rune-kit's plain field takes its own padding.
    let plain = display == Display::Text;
    let pads = plain && !matches!(editor, Some(Editor::RichText | Editor::Switch | Editor::DateTime));
    let shown = if pads { shown.ml(-12.0) } else { shown };
    let item = col().key(format!("prop-{name}")).gap(4.0).min_w(0.0).child(k.overline(&s.app.desc.caption(ty, name), k.c.text_weak)).child(shown);
    // Two per line where there is room; long text, links and images across the panel.
    if multiline || !plain { item.w_full() } else { item.w(120.0).min_w(120.0).grow(1.0).mr(k.s(16.0)) }
}

/// Where an image value's words go: under it (the Object Page: the location, and why when it
/// cannot be shown), beside it (a List Report cell: the location), or only why when it cannot be
/// shown (a relationship row and a field's preview, where the location is already on screen).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Caption {
    Under,
    Beside,
    Why,
}

/// An image value (`Display::Image`): the image at `location`, fitted into `size` points, named
/// for assistive technology by `name` and the file's name, the location as its description. While
/// it loads, a skeleton of that size; when it cannot be shown, a broken-image box whose
/// description says why. "—" when there is none.
pub(crate) fn picture(s: &Ui, location: &str, name: &str, size: [f32; 2], caption: Caption, k: &Skin) -> El {
    if location.is_empty() {
        return text("—").color(k.c.text_weak);
    }
    let file = location.rsplit('/').next().unwrap_or(location);
    let frame = |e: El| e.w(size[0]).min_w(size[0]).h(size[1]).radius(k.geometry.field_radius).role("image");
    let (image, failed) = match s.pictures.get(location) {
        Shown::Loading => (frame(rune::el()).fill(k.raised).busy(true).label(format!("{name}: {file}, loading")).description(location.to_owned()), None),
        Shown::Loaded(pixels) => (frame(rune::el()).pixels_fit(&pixels, SurfaceFit::Fit).label(format!("{name}: {file}")).description(location.to_owned()), None),
        Shown::Failed(why) => {
            let glyph = text("×").font(TextStyle::new((size[1] * 0.5).clamp(12.0, 28.0), 500.0)).color(k.c.text_weak).a11y_hidden();
            let box_ = frame(row().center()).border(1.0, k.c.border_base).border_dash(4.0, 3.0).label(format!("{name}: {file}, not shown")).description(format!("{why}: {location}")).child(glyph);
            (box_, Some(why))
        }
    };
    let words = match (caption, &failed) {
        (Caption::Under, Some(why)) => format!("Not shown: {why}. {location}"),
        (Caption::Under | Caption::Beside, _) => location.to_owned(),
        (Caption::Why, Some(why)) => format!("Not shown: {why}"),
        (Caption::Why, None) => return image,
    };
    let words = k.caption(words).a11y_hidden();
    match caption {
        Caption::Under => col().gap(6.0).min_w(0.0).child(image).child(words.wrap()),
        _ => row().gap(8.0).center_y().min_w(0.0).child(image).child(words.truncate().shrink().min_w(0.0)),
    }
}

/// LinkField, read-only: the value as a link the system browser opens; "—" when there is none.
fn link(url: &str, name: &str, k: &Skin) -> El {
    if url.is_empty() {
        return text("—").color(k.c.text_weak);
    }
    text(format!("{url} ↗"))
        .font(k.ty(TYPE.body))
        .color(k.link)
        .link(Link::new(0..url.len(), url).href(url).label(format!("{name}: {url}")))
        .on_link(|_: &mut Ui, url: &str, tx: &mut Tx| {
            // Rune checks the scheme; a value that is no web address is not opened, and says why.
            if let Err(e) = tx.open_url(url) {
                eprintln!("{url}: {e}");
            }
        })
}

/// How many a relationship end takes, as the tag says it: `1`, `0..1`, `0..*`.
fn multiplicity(min: u32, max: Option<u32>) -> String {
    match (min, max) {
        (min, Some(max)) if min == max => min.to_string(),
        (min, Some(max)) => format!("{min}..{max}"),
        (min, None) => format!("{min}..*"),
    }
}

/// RelationshipPanel: one widget per role, under its role name, even between the same two types.
/// It offers what the role's kind and multiplicity allow (Dionysus 2.6), where the server has an
/// operation for it and has allowed it; each offer is one request.
fn relationship(s: &Ui, controller: &'static str, w: &Widget, record: &Record, k: &Skin) -> El {
    let Source::Role(side) = w.source else { unreachable!("only role widgets") };
    let far = side.far;
    let tag = format!("{} · {}", format!("{:?}", side.relationship.kind).to_lowercase(), multiplicity(far.min, far.max));
    let target: Option<&'static Kind> = s.app.desc.kind_of_type(far.entity_type);
    let role = w.name;
    // Shown when the widget's kind allows it, an operation performs it, and the server allowed that.
    let offered = |offer: Offer| {
        let allows = match offer {
            Offer::Select => w.offers.select,
            Offer::Clear => w.offers.clear,
            Offer::Attach => w.offers.attach,
            Offer::Detach => w.offers.detach,
            Offer::Remove => w.offers.remove,
        };
        allows && s.app.desc.role_action(controller, role, offer).is_some_and(|a| s.app.client.permission(controller, a.action).offered())
    };
    let item = |key: String| row().key(key).w_full().gap(k.s(10.0)).px(k.s(10.0)).py(4.0).min_h(40.0).center_y().fill(k.ground).border(1.0, k.divider).radius(8.0);
    // An entity known by an image value shows it beside its label.
    let by_image = s.app.desc.label_attribute(far.entity_type).is_some_and(|a| s.app.desc.display_of(far.entity_type, a) == Display::Image);
    let listed = related(record, role);
    let items: Vec<El> = match &listed {
        None => vec![item("unknown".into()).child(text("Not in the server's answer.").color(k.c.text_weak))],
        Some(list) if list.is_empty() => vec![item("none".into()).border_dash(4.0, 3.0).child(text("None").font(k.ty(TYPE.body)).color(k.c.text_weak))],
        Some(list) => list
            .iter()
            .cloned()
            .map(|(id, l)| {
                let open = match target {
                    // The far type has views: opening it is a gesture on this view's controller.
                    Some(t) => {
                        let id = id.clone();
                        let (font, ink) = (k.ty(TYPE.body), k.link);
                        // An entity known by an image's location shows the file's name beside the
                        // image; its whole location stays its accessible name and help.
                        let shown = s.app.desc.short_label(far.entity_type, &l);
                        let button = Button::new(l.clone())
                            .variant(ButtonVariant::Ghost)
                            .control_size(ControlSize::Small)
                            .help(format!("Open {} {l}", noun(t.ty)));
                        if by_image {
                            // A file name may be long: it takes the free room and is cut short, so
                            // the row's own offers stay on it.
                            button
                                .label_with(move |_, _| row().grow(1.0).min_w(0.0).child(text(shown).font(font).color(ink).truncate().shrink().min_w(0.0)))
                                .on_press(move |s: &mut Ui| s.app.open(controller, t, id.clone()))
                                .build(k)
                                .press_on_return()
                                .grow(1.0)
                                .shrink()
                                .min_w(0.0)
                        } else {
                            button.label_with(move |_, _| text(shown).font(font).color(ink)).on_press(move |s: &mut Ui| s.app.open(controller, t, id.clone())).build(k).press_on_return()
                        }
                    }
                    // No public operation (Poster): shown inside this entity only.
                    None => text(l.clone()).font(k.ty(TYPE.body)).color(k.c.text_strong),
                };
                let thumbnail = by_image.then(|| picture(s, &l, role, [42.0, 28.0], Caption::Why, k));
                // The free room: an image's file name takes it, otherwise a spacer.
                let gap = (target.is_none() || !by_image).then(spacer);
                let mut e = item(format!("item-{}", id.as_str())).children(thumbnail).child(open).children(gap);
                if offered(Offer::Detach) {
                    e = e.child(quiet(format!("Detach {l}"), "Detach".into(), k).on_press(move |s: &mut Ui| s.app.relate(role, Offer::Detach, Some(id.clone()))).build(k).press_on_return());
                } else if offered(Offer::Remove) {
                    // A composed child is deleted, not detached: it does not outlive its parent link.
                    e = e.child(quiet(format!("Remove {l}"), if s.app.remove_can_be_undone(role) { "Remove" } else { "Remove…" }.into(), k).help(format!("Delete {l}")).on_press(move |s: &mut Ui| s.app.remove(role, id.clone())).build(k).press_on_return());
                }
                e
            })
            .collect(),
    };
    let mut offers: Vec<El> = Vec::new();
    let select = if far.max == Some(1) { format!("Change {role}") } else { format!("Select {}", noun(far.entity_type)) };
    let select_shown = if far.max == Some(1) && listed.as_ref().is_some_and(|l| !l.is_empty()) { "Change…" } else { "Select…" };
    for (offer, label, shown) in [(Offer::Select, select, select_shown), (Offer::Attach, format!("Attach to {role}"), "Attach…")] {
        if let (true, Some(t)) = (offered(offer), target) {
            offers.push(quiet(label, shown.into(), k).on_press(move |s: &mut Ui| s.app.pick(Pick::Role(role, offer), t)).build(k).press_on_return());
        }
    }
    // New…: from the parent's end, the child's create form with this entity set; from the child's
    // end, through the edit form, so the new entity is selected in its draft (Aphrodites 1.5).
    // A composition offers Add only from the parent's end, so its New… always sets the parent.
    if let Some(t) = target.filter(|t| matches!(w.component, Component::Aggregation | Component::Composition) && w.offers.add && s.app.can_create(t)) {
        let label = format!("New {}…", noun(t.ty));
        let new = if side.near_is_parent {
            Some(quiet(label.clone(), label, k).on_press(move |s: &mut Ui| s.app.new_child(role, t)))
        } else if s.app.form_selects(role) && s.app.client.permission(controller, "save").offered() {
            let id = record.id.clone();
            Some(quiet(label.clone(), label, k).on_press(move |s: &mut Ui| {
                s.app.gesture(controller, Gesture::Choose { action: "edit", entity: Some(id.clone()) });
                s.app.new_related(role, t);
            }))
        } else {
            None
        };
        offers.extend(new.map(|b| b.build(k).press_on_return()));
    }
    if offered(Offer::Clear) && listed.as_ref().is_some_and(|l| !l.is_empty()) {
        offers.push(quiet(format!("Clear {role}"), "Clear".into(), k).on_press(move |s: &mut Ui| s.app.relate(role, Offer::Clear, None)).build(k).press_on_return());
    }
    let head = row()
        .key("head")
        .w_full()
        .flex_wrap()
        .gap(k.s(10.0))
        .px(k.s(12.0))
        .py(k.s(6.0))
        .min_h(44.0)
        .center_y()
        .fill(k.raised)
        .border_sides([0.0, 0.0, 1.0, 0.0], k.divider)
        .child(text(s.app.desc.caption(&record.entity_type, role)).font(TextStyle::new(TYPE.label.size, 600.0)).color(k.c.text_strong))
        .child(
            text(tag)
                .font(TextStyle::new(11.0, 500.0))
                .color(k.c.text_strong)
                .px(8.0)
                .py(2.0)
                .radius(999.0)
                .border(1.0, k.c.border_base),
        )
        .child(spacer());
    let mut body = col().key("items").w_full().gap(k.s(8.0)).padding(k.s(10.0)).children(items);
    // The offers under the items, at the end: a panel's header has no room for two of them.
    if !offers.is_empty() {
        body = body.child(row().key("offers").w_full().flex_wrap().gap(k.s(4.0)).child(spacer()).children(offers));
    }
    if matches!(&s.app.picking, Some(Pick::Role(r, _)) if *r == role) {
        body = body.child(picker(s, role, k));
    }
    col()
        .key(format!("role-{role}"))
        .role("group")
        .label(role)
        .w_full()
        .border(1.0, k.divider)
        .radius(k.geometry.card_radius)
        .clip_soft(0.0)
        .child(head)
        .child(body)
}

/// EntityPicker: the far type's entities, by label, as the server listed them for this view, in a
/// list box under what it fills.
fn picker(s: &Ui, what: &str, k: &Skin) -> El {
    let at = s.app.location();
    let mut panel = col()
        .key(format!("picker-{what}"))
        .w_full()
        .gap(2.0)
        .padding(6.0)
        .radius(k.geometry.card_radius)
        .fill(k.raised)
        .border(1.0, k.c.border_base)
        .child(k.overline(&format!("Choose for {what}"), k.c.text_weak).px(10.0).py(6.0));
    let failed = matches!(s.app.client.status(at), Status::Ended(Ending::Failed | Ending::Refused(Refused::NotAllowed | Refused::UnknownOperation)));
    // Attaching lists only the candidates not attached yet.
    let attached: Vec<Id> = match &s.app.picking {
        Some(Pick::Role(role, Offer::Attach)) => at.entity.as_ref().and_then(|id| s.app.client.entity(id)).and_then(|r| related(&r.data, role)).map(|l| l.into_iter().map(|(id, _)| id).collect()).unwrap_or_default(),
        _ => Vec::new(),
    };
    let note = |t: &str, c: Color| text(t.to_owned()).font(k.ty(TYPE.label)).color(c).px(10.0).py(6.0);
    match s.app.client.list(at) {
        // The list failed: say so, never an empty list.
        _ if failed => panel = panel.child(note("The list could not be read; nothing to choose from yet.", k.c.danger.fg).live_region(LiveRegion::Assertive)),
        None => panel = panel.child(note("Waiting for the list…", k.c.text_weak)),
        Some(list) if list.data.iter().all(|id| attached.contains(id)) => panel = panel.child(note("None to choose from.", k.c.text_weak)),
        Some(list) => {
            for id in list.data.iter().filter(|id| !attached.contains(id)) {
                let l = s.app.client.entity(id).and_then(|r| s.app.desc.label(&r.data)).unwrap_or_else(|| "unnamed".into());
                let id = id.clone();
                let (font, ink, shown) = (k.ty(TYPE.body), k.c.text_strong, l.clone());
                panel = panel.child(
                    Button::new(l)
                        .variant(ButtonVariant::Ghost)
                        .label_with(move |_, _| row().w_full().child(text(shown).font(font).color(ink)))
                        .on_press(move |s: &mut Ui| s.app.picked(id.clone()))
                        .build(k)
                        .press_on_return()
                        .w_full(),
                );
            }
        }
    }
    panel.child(row().w_full().child(spacer()).child(quiet("Cancel".into(), "Cancel".into(), k).on_press(|s: &mut Ui| s.app.picking = None).build(k).press_on_return()))
}

/// ValidationSummary (Dionysus 2.4, 2.7), above the form. After a Save attempt the client's
/// problems, one entry per field that moves focus to it; else the controller's or the server's
/// refusal.
fn validation_summary(s: &Ui, k: &Skin) -> Option<El> {
    let tone = k.c.danger.fg;
    let problems = if s.app.attempted() { s.app.shown_problems() } else { Vec::new() };
    if !problems.is_empty() {
        let n = problems.len();
        let ty = s.app.kind().ty;
        let mut panel = k
            .tinted("validation-summary", tone)
            .gap(k.s(4.0))
            .role("alert")
            .live_region(LiveRegion::Assertive)
            .child(text(format!("{n} {} before this can be sent", if n == 1 { "problem" } else { "problems" })).font(TextStyle::new(TYPE.body.size, 600.0)).color(k.c.text_strong));
        for p in problems {
            let words = format!("{}: {}", s.app.desc.caption(ty, &p.field), p.message);
            let target = if is_rich(s.app.desc, ty, &p.field) { rich_text::words_key(&format!("input-{}", p.field)) } else { format!("field-{}", p.field) };
            let entry = quiet(words.clone(), words, k).help(format!("Go to {}", p.field)).on_press_tx(move |_: &mut Ui, tx: &mut Tx| tx.focus(target.clone(), true)).build(k).press_on_return();
            panel = panel.child(row().w_full().child(entry));
        }
        return Some(panel.child(k.caption("Checked before sending; nothing was sent. The server checks again when you save.")));
    }
    let (invalid, early) = s.app.refusal()?;
    let source = if early { "Checked before sending; nothing was sent." } else { "Refused by the server; nothing was changed." };
    let concerns = invalid.field.as_deref().map_or_else(String::new, |f| format!(" · {f}"));
    Some(
        k.tinted("validation-summary", tone)
            .gap(k.s(8.0))
            .role("alert")
            .live_region(LiveRegion::Assertive)
            .child(text(format!("Invalid input: {}{concerns}", invalid.check)).font(TextStyle::new(TYPE.body.size, 600.0)).color(k.c.text_strong))
            .child(row().w_full().gap(8.0).child(text("●").font(k.ty(TYPE.label)).color(tone).a11y_hidden()).child(text(invalid.message.clone()).font(k.ty(TYPE.label)).color(k.link).wrap().grow(1.0).shrink().min_w(0.0)))
            .child(k.caption(source)),
    )
}

/// EntityEditView (with an entity: its Edit view's widgets, sent to `update_*`) or the create
/// operation's parameter form (`create_*`'s inputs). Only editable values are inputs: read-only
/// values and value references stay on the Object Page. The draft stays as typed until the server
/// accepts it; Save is one request (Dionysus 2.3, 2.7), refused by the client's checks first.
/// Laid out as the Edit Form floorplan: the values in a panel, the references beside it, the
/// actions at the foot.
fn form(s: &Ui, k: &Skin, layer: &mut Vec<El>) -> El {
    let kind = s.app.kind();
    let at = s.app.location();
    let record = at.entity.as_ref().and_then(|id| s.app.client.entity(id));
    let heading = match (&at.entity, record) {
        (None, _) => format!("New {}", noun(kind.ty)),
        (Some(_), Some(r)) => format!("Edit {}", s.app.desc.label(&r.data).unwrap_or_else(|| noun(kind.ty))),
        (Some(_), None) => format!("Edit {}", noun(kind.ty)),
    };
    let status = s.app.client.status(at);
    let sending = s.app.sending();
    let step = if at.entity.is_some() { "edit" } else { "create" };
    let mut page = col()
        .key("form")
        .w_full()
        .gap(k.s(20.0))
        .child(col().key("heading").gap(4.0).child(k.overline(&format!("{} · {step} · draft", kind.client), k.c.text_weak)).child(title(heading, k)));
    if !matches!(status, Status::Ended(Ending::Refused(Refused::InvalidInput(_)))) {
        page = page.children(boundary(status, &noun(kind.ty), record.is_some(), k));
    }
    page = page.children(validation_summary(s, k));
    if at.entity.is_some() && record.is_none() {
        return page;
    }
    // What each field says under it: the client's problem once shown, else the refusal about it.
    let problems = s.app.shown_problems();
    let refusal = s.app.refusal().filter(|(i, _)| i.field.is_some());
    let message = |f: &FormField| problems.iter().find(|p| p.field == f.name).map(|p| p.message.clone()).or_else(|| refusal.as_ref().filter(|(i, _)| i.field.as_deref() == Some(f.name.as_str())).map(|(i, _)| i.message.clone()));
    let fields = s.app.form_fields();
    let wide = |f: &FormField| matches!(f.hint.and_then(|h| h.editor.as_ref()), Some(Editor::Multiline | Editor::RichText | Editor::File | Editor::DateTime));
    let mut values = Vec::new();
    let mut references = Vec::new();
    for f in &fields {
        let one = form_field(s, f, message(f), k, layer);
        if f.ty == FieldType::Id {
            references.push(one.w_full());
        } else if wide(f) {
            values.push(one.w_full());
        } else {
            // Two or more per line where there is room (minimum 220 points each).
            values.push(one.w(220.0).min_w(220.0).grow(1.0));
        }
    }
    // Roles to many at both ends have no field: their panels attach and detach at once, one
    // request each, as on the Object Page (Dionysus 2.6).
    // So do a composition's children from the parent's end: Add opens the child's create form,
    // Remove deletes the child.
    let v = s.app.view();
    let panel = |w: &&Widget, offer: Offer| !s.app.desc.hidden(kind.ty, w.name) && s.app.desc.role_action(v.controller, w.name, offer).is_some();
    let attaching = v.widgets.iter().filter(|w| w.offers.attach && panel(w, Offer::Attach)).collect::<Vec<_>>();
    let composing = v.widgets.iter().filter(|w| w.offers.remove && panel(w, Offer::Remove)).collect::<Vec<_>>();
    if let Some(r) = record {
        references.extend(attaching.iter().chain(&composing).map(|w| relationship(s, v.controller, w, &r.data, k)));
    }
    let immediate = record.is_some() && !attaching.is_empty();
    let parts = record.is_some() && !composing.is_empty();
    let main = k.panel("values", &words(kind.ty)).w(400.0).grow(2.0).child(row().w_full().flex_wrap().gaps(k.s(16.0), k.s(20.0)).children(values));
    let (action, what) = if at.entity.is_some() { ("Save", "update") } else { ("Create", "create") };
    // Save waits while a field shows a problem; the reason is said beside it and to assistive technology.
    let blocked = (!problems.is_empty()).then(|| {
        let n = problems.len();
        let names: Vec<String> = problems.iter().map(|p| s.app.desc.caption(kind.ty, &p.field)).collect();
        format!("{action} is unavailable until {n} {} fixed: {}.", if n == 1 { "problem is" } else { "problems are" }, names.join(", "))
    });
    // From the press on it takes no second one; after a second it says that it is still busy.
    let submit = if s.saving.is_slow() {
        let k = Skin::new(k.look);
        let words = if at.entity.is_some() { "Saving" } else { "Creating" };
        Button::new(words).label_with(move |font, ink| row().gap(8.0).center_y().child(crate::components::spinner(&k, 16.0, ink)).child(text(words).font(font).color(ink)))
    } else {
        Button::new(action)
    };
    let submit = submit
        .variant(PRIMARY)
        .control_size(ControlSize::Large)
        .help(blocked.clone().unwrap_or_else(|| format!("One request to {what} this {}", noun(kind.ty))))
        .disabled(blocked.is_some())
        .on_press(|s: &mut Ui| s.app.submit())
        .build(k)
        .key("submit")
        .busy(sending)
        .press_on_return();
    let cancel = Button::new("Cancel").control_size(ControlSize::Large).on_press(|s: &mut Ui| s.app.back()).build(k).press_on_return();
    let note = match (at.entity.is_some(), immediate, parts) {
        (true, true, true) => "Return in a field saves; Save sends the selections too. Attach, Detach and Remove take effect at once.",
        (true, true, false) => "Return in a field saves; Save sends the selections too. Attach and Detach take effect at once.",
        (true, false, true) => "Return in a field saves; Save sends the selections too. Remove takes effect at once.",
        (true, false, false) => "Return in a field saves; Save sends the selections too. Other relationships change on the entity's page.",
        (false, ..) => "Return in a field sends the form.",
    };
    let note = match &blocked {
        Some(reason) => text(reason.clone()).font(k.ty(TYPE.caption)).color(k.c.danger.fg),
        None => k.caption(note),
    };
    let mut panels = row().key("panels").w_full().flex_wrap().gap(k.s(20.0)).align_y(rune::Align::Start).child(main);
    if !references.is_empty() {
        panels = panels.child(col().key("side").w(280.0).grow(1.0).gap(k.s(20.0)).child(k.panel("references", "Relationships").children(references)));
    }
    page.child(panels).child(
        row()
            .key("form-actions")
            .w_full()
            .gap(k.s(10.0))
            .pt(k.s(12.0))
            .center_y()
            .border_sides([1.0, 0.0, 0.0, 0.0], k.divider)
            .child(note.wrap().grow(1.0).shrink().min_w(0.0))
            .child(cancel)
            .child(submit),
    )
}

/// One input with its label above, its control, its problem under it and what it takes: a
/// TextField or IntegerField, or an EntityPicker; with a hint, a TextArea, a DatePicker, a
/// Select, a link, a file chooser or a masked secret; a link or an image previewed under it.
fn form_field(s: &Ui, f: &FormField, message: Option<String>, k: &Skin, layer: &mut Vec<El>) -> El {
    let invalid = message.is_some();
    let about = match &message {
        Some(m) => format!("{}. Problem: {m}", f.about),
        None => f.about.clone(),
    };
    let editor = f.hint.and_then(|h| h.editor.as_ref());
    let control = if f.ty == FieldType::Id {
        let Some(t) = f.far else { return col() };
        let at = s.app.location();
        let chosen = s.app.client.draft(at).and_then(|d| d.get(&f.name)).map(show);
        // Nothing chosen in the draft: the edit form shows what the server has now.
        let current = || at.entity.as_ref().and_then(|id| s.app.client.entity(id)).and_then(|r| related(&r.data, &f.name)).and_then(|l| l.into_iter().next()).map(|(_, l)| l);
        let shown = match chosen {
            None => current(),
            Some(id) => Some(s.app.client.entity(&Id::from_text(id)).and_then(|r| s.app.desc.label(&r.data)).unwrap_or_else(|| "chosen".into())),
        };
        let name = f.name.clone();
        let (font, ink) = (k.ty(TYPE.body), if shown.is_some() { k.c.text_strong } else { k.c.text_weak });
        let words = shown.clone().unwrap_or_else(|| "None chosen".to_owned());
        // Created as the part of this parent (composition): shown, not changeable here.
        if s.app.is_fixed(&f.name) {
            let value = text(words.clone()).font(font).color(k.c.text_strong).label(format!("{}: {words}", f.name)).description(format!("the {} it is created for; not changeable here", noun(t.ty))).px(12.0).py(10.0).w_full().fill(k.raised).radius(k.geometry.field_radius);
            return col().key(format!("field-{}", f.name)).gap(6.0).min_w(0.0).child(text(s.app.desc.caption(s.app.kind().ty, &f.name)).font(k.ty(TYPE.label)).color(k.c.text_strong)).child(value).child(k.caption(format!("Set by the {} this {} is created for.", noun(t.ty), noun(s.app.kind().ty))).wrap());
        }
        let chevron = k.glyph.chevron_down;
        let muted = k.c.text_weak;
        // A select-like trigger that shows the current choice and opens the picker under it.
        let trigger = Button::new(format!("Select {} ({words})", f.name))
            .control_size(ControlSize::Large)
            .label_with(move |_, _| row().w_full().gap(8.0).center_y().child(text(words).font(font).color(ink).truncate().shrink().min_w(0.0).grow(1.0)).child(icon(chevron, 16.0).color(muted)))
            .on_press(move |s: &mut Ui| s.app.pick(Pick::Field(name.clone()), t))
            .build(k)
            .press_on_return()
            .w_full();
        let mut c = col().w_full().gap(k.s(6.0)).child(trigger);
        if s.app.picking == Some(Pick::Field(f.name.clone())) {
            c = c.child(picker(s, &f.name, k));
        }
        // An aggregation always offers a new element too (Aphrodites 1.5).
        if s.app.can_create(t) {
            let (new, label) = (f.name.clone(), format!("New {}…", noun(t.ty)));
            c = c.child(
                row().w_full().child(
                    quiet(label.clone(), label, k)
                        .help(format!("Create a {} for {}", noun(t.ty), f.name))
                        .on_press(move |s: &mut Ui| s.app.new_related(&new, t))
                        .build(k)
                        .press_on_return(),
                ),
            );
        }
        c
    } else if let Some(Editor::Choice(values)) = editor {
        choice(s, f, values, invalid, k, layer)
    } else if editor == Some(&Editor::Switch) {
        switch_field(s, f, about, k)
    } else if let Some(Editor::Decimal(places)) = editor {
        decimal_field(s, f, *places, about, invalid, k)
    } else if editor == Some(&Editor::DateTime) {
        moment_field(s, f, about, invalid, k, layer)
    } else if editor == Some(&Editor::File) {
        file_field(s, f, about, invalid, k)
    } else if editor == Some(&Editor::RichText) {
        let empty = TextEdit::default();
        let edit = s.fields.get(&f.name).unwrap_or(&empty);
        let (name, typed) = (f.name.clone(), f.name.clone());
        RichTextEditor::new(format!("input-{}", f.name), crate::components::FormField::new(f.name.clone()).bare().marked(invalid), edit, move |s: &mut Ui| s.fields.entry(name.clone()).or_default(), &s.link, |s: &mut Ui| &mut s.link)
            .about(about)
            .placeholder("empty")
            .rows(3, 8)
            .on_change(move |s: &mut Ui, _: &mut Tx| {
                let value = s.fields.get(&typed).map(rich_text::write).unwrap_or_default();
                s.app.set_text(&typed, &value);
            })
            .build(k, layer)
    } else if editor == Some(&Editor::Multiline) {
        let edit = s.fields.get(&f.name).cloned().unwrap_or_default();
        let (name, typed) = (f.name.clone(), f.name.clone());
        let area = TextArea::new(&edit)
            .label(f.name.clone())
            .description(about)
            .placeholder("empty")
            .invalid(invalid)
            .auto_grow(3, 8)
            .width(None)
            .on_edit(move |s: &mut Ui| s.fields.entry(name.clone()).or_default())
            .on_change(move |s: &mut Ui, _: &mut Tx| {
                let text = s.fields.get(&typed).map(|e| e.text.as_str().to_owned()).unwrap_or_default();
                s.app.set_text(&typed, &text);
            });
        col().w_full().child(area.build(k))
    } else {
        let edit = s.fields.get(&f.name).cloned().unwrap_or_default();
        let (name, typed) = (f.name.clone(), f.name.clone());
        let date = editor == Some(&Editor::Date);
        let mut input = TextInput::new(&edit)
            .label(f.name.clone())
            .description(about)
            .placeholder(if date { "YYYY-MM-DD" } else { "empty" })
            .invalid(invalid)
            .text_style(k.ty(TYPE.body))
            .width(None)
            .on_edit(move |s: &mut Ui| s.fields.entry(name.clone()).or_default())
            .on_change(move |s: &mut Ui, _: &mut Tx| {
                let text = s.fields.get(&typed).map(|e| e.text.as_str().to_owned()).unwrap_or_default();
                s.app.set_text(&typed, &text);
            })
            .on_submit(|s: &mut Ui, _: &mut Tx| s.app.submit());
        // A secret is masked; a link edits as text.
        if editor == Some(&Editor::Secret) {
            input = input.secure();
        }
        if date {
            input = input.trailing(calendar_button(s, &f.name, k));
            calendar(s, &f.name, k, layer);
        }
        // A date field is its calendar's anchor, and where focus returns when it closes.
        col().key(format!("input-{}", f.name)).w_full().child(input.build(k))
    };
    let mut field = col()
        .key(format!("field-{}", f.name))
        .gap(6.0)
        .min_w(0.0)
        .child(text(s.app.desc.caption(s.app.kind().ty, &f.name)).font(k.ty(TYPE.label)).color(k.c.text_strong))
        .child(control);
    if let Some(m) = message {
        field = field.child(text(format!("● {m}")).font(k.ty(TYPE.caption)).color(k.c.danger.fg).wrap());
    }
    if let Some((_, why)) = s.file_problem.as_ref().filter(|(at, _)| *at == f.name) {
        field = field.child(text(format!("● The file chooser could not open: {why}")).font(k.ty(TYPE.caption)).color(k.c.danger.fg).wrap().live_region(LiveRegion::Assertive));
    }
    field = field.child(k.caption(f.about.clone()).wrap());
    // A link or an image: what the value shows, under its field.
    let value = s.fields.get(&f.name).map_or("", |e| e.text.as_str());
    match f.hint.map_or(Display::Text, |h| h.display) {
        _ if value.is_empty() => field,
        Display::Link => field.child(row().key("preview").w_full().child(link(value, &f.name, k))),
        Display::Image => field.child(row().key("preview").w_full().child(picture(s, value, &format!("Preview of {}", f.name), [96.0, 72.0], Caption::Why, k))),
        Display::Text => field,
    }
}

/// A file field: the path typed or chosen, a Browse… button that opens the operating system's file
/// chooser, and Clear once it holds one. Only forms have it; read-only values have no button.
// shortcut: the path of a file on this computer is stored as the value; the file itself is not
// uploaded, since the generated server has no upload operation. Add one with an upload contract.
fn file_field(s: &Ui, f: &FormField, about: String, invalid: bool, k: &Skin) -> El {
    let edit = s.fields.get(&f.name).cloned().unwrap_or_default();
    let (name, typed) = (f.name.clone(), f.name.clone());
    let input = TextInput::new(&edit)
        .label(f.name.clone())
        .description(about)
        .placeholder("no file chosen")
        .invalid(invalid)
        .text_style(k.ty(TYPE.body))
        .width(None)
        .on_edit(move |s: &mut Ui| s.fields.entry(name.clone()).or_default())
        .on_change(move |s: &mut Ui, _: &mut Tx| {
            let text = s.fields.get(&typed).map(|e| e.text.as_str().to_owned()).unwrap_or_default();
            s.app.set_text(&typed, &text);
        })
        .on_submit(|s: &mut Ui, _: &mut Tx| s.app.submit());
    let field = f.name.clone();
    let browse = Button::new(format!("Browse files for {}", f.name))
        .control_size(ControlSize::Large)
        .help("Choose a file on this computer; its path fills the field")
        .label_with(|font, ink| text("Browse…").font(font).color(ink))
        .on_press_tx(move |s: &mut Ui, tx: &mut Tx| {
            let choose = s.chooser;
            choose(s, &field, tx);
        })
        .build(k)
        .press_on_return()
        .has_popup(rune::HasPopup::Dialog);
    let mut line = row().w_full().gap(k.s(8.0)).center_y().child(col().key(format!("input-{}", f.name)).grow(1.0).shrink().min_w(0.0).child(input.build(k))).child(browse);
    if !edit.text.is_empty() {
        let clear = f.name.clone();
        line = line.child(quiet(format!("Clear {}", f.name), "Clear".into(), k).on_press(move |s: &mut Ui| s.type_text(&clear, "")).build(k).press_on_return());
    }
    line
}

/// The open calendar: which date field it fills and the day the keyboard is on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calendar {
    pub field: String,
    pub cursor: Date,
}

/// Opens the calendar of the date field `name`, on its date, else on today, focus on that day.
pub fn open_calendar(s: &mut Ui, name: &str, tx: &mut Tx) {
    let typed = s.fields.get(name).and_then(|e| Date::parse(e.text.as_str()));
    let cursor = typed.unwrap_or_else(|| civil::today(AppClock.now()));
    s.calendar = Some(Calendar { field: name.to_owned(), cursor });
    tx.focus_when_shown(day_key(cursor), true);
}

fn day_key(d: Date) -> String {
    format!("day-{d}")
}

/// The date field's trailing button: a drawn calendar sheet that opens or closes the calendar.
fn calendar_button(s: &Ui, name: &str, k: &Skin) -> El {
    let open = s.calendar.as_ref().is_some_and(|c| c.field == name);
    let ink = k.c.text_weak;
    let sheet = move || col().w(16.0).h(15.0).radius(3.0).border(1.5, ink).child(rune::el().w_full().h(4.0).fill(ink)).a11y_hidden();
    let field = name.to_owned();
    Button::new(format!("Choose a date for {name}"))
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .expanded(open)
        .label_with(move |_, _| sheet())
        .on_press_tx(move |s: &mut Ui, tx: &mut Tx| if s.calendar.take().is_none() { open_calendar(s, &field, tx) })
        .build(k)
        .press_on_return()
        .has_popup(rune::HasPopup::Dialog)
}

/// DatePicker's calendar popover (Input board): the month's days under the field, Monday first,
/// today ringed, the field's date filled. Arrows move by a day or a week, Page Up and Page Down by
/// a month, Return chooses, Escape or a press outside closes, and focus goes back to the field.
/// In the window's top layer, so the fields around it keep their places.
fn calendar(s: &Ui, name: &str, k: &Skin, layer: &mut Vec<El>) {
    let Some(cal) = s.calendar.as_ref().filter(|c| c.field == name) else { return };
    let cursor = cal.cursor;
    let chosen = s.fields.get(name).and_then(|e| Date::parse(e.text.as_str()));
    let today = civil::today(AppClock.now());
    let month = format!("{} {}", civil::MONTHS[cursor.month as usize - 1], cursor.year);
    let step = |label: &str, shown: &'static str, months: i32| {
        let (font, ink) = (TextStyle::new(16.0, 600.0), k.c.text_strong);
        Button::new(label.to_owned())
            .variant(ButtonVariant::Ghost)
            .control_size(ControlSize::Small)
            .label_with(move |_, _| text(shown).font(font).color(ink))
            .on_press(move |s: &mut Ui| {
                if let Some(c) = s.calendar.as_mut() {
                    c.cursor = c.cursor.add_months(months);
                }
            })
            .build(k)
            .press_on_return()
    };
    let head = row()
        .w_full()
        .center_y()
        .child(step("Previous month", "‹", -1))
        .child(spacer())
        .child(text(month.clone()).font(TextStyle::new(TYPE.body.size, 600.0)).color(k.c.text_strong).live_region(LiveRegion::Polite))
        .child(spacer())
        .child(step("Next month", "›", 1));
    let cell = |e: El| e.w(36.0).h(32.0);
    let weekdays = row().w_full().justify_between().a11y_hidden().children(civil::WEEKDAYS.iter().map(|d| cell(row().center().child(text(&d[..1]).font(k.ty(TYPE.caption)).color(k.c.text_weak)))));
    let mut weeks = col().key("days").role("grid").label(month).gap(2.0).on_key(|s: &mut Ui, ev: &KeyEvent, tx: &mut Tx| {
        let Some(c) = s.calendar.as_mut() else { return false };
        let Some(cursor) = crate::components::date_picker::moved(c.cursor, ev, false) else { return false };
        c.cursor = cursor;
        tx.focus_when_shown(day_key(c.cursor), true);
        true
    });
    for week in cursor.month_grid().chunks(7).filter(|w| w.iter().any(Option::is_some)) {
        let mut line = row().w_full().justify_between();
        for day in week {
            let Some(d) = *day else {
                line = line.child(cell(rune::el()));
                continue;
            };
            let selected = chosen == Some(d);
            let ink = if selected { hex(k.look.palette().on_accent) } else { k.c.text_strong };
            let font = TextStyle::new(TYPE.body.size, if selected || d == today { 600.0 } else { 400.0 });
            let notes: Vec<&str> = [(d == today, "today"), (selected, "selected")].into_iter().filter(|n| n.0).map(|n| n.1).collect();
            let field = name.to_owned();
            let mut b = Button::new(d.spoken())
                .variant(ButtonVariant::Ghost)
                .control_size(ControlSize::Small)
                .label_with(move |_, _| text(d.day.to_string()).font(font).color(ink))
                .on_press(move |s: &mut Ui| {
                    s.calendar = None;
                    s.type_text(&field, &d.to_string());
                })
                .build(k)
                .press_on_return()
                .description(notes.join(", "));
            if selected {
                b = b.fill(k.accent);
            }
            if d == today {
                b = b.border(1.0, k.accent);
            }
            line = line.child(cell(row().key(day_key(d)).child(cell(b))));
        }
        weeks = weeks.child(line);
    }
    let anchor = format!("input-{name}");
    let content = col()
        .key(format!("calendar-{name}"))
        .role("dialog")
        .label(format!("Choose a date for {name}"))
        .w(292.0)
        .padding(12.0)
        .gap(6.0)
        .focus_return(anchor.clone())
        .modal_tx(true, |s: &mut Ui, _: &mut Tx| s.calendar = None)
        .child(head)
        .child(weekdays)
        .child(weeks)
        .child(k.caption("Arrows move, Page Up and Down change the month, Return chooses.").wrap());
    layer.push(rune_kit::popover::anchored(k, rune_kit::popover::raised(k, content, k.geometry.card_radius), &anchor, Placement::BottomStart, 4.0));
}

/// Yes or no. Of an entity that has no value yet, or one that is neither, it says so until it is turned.
fn switch_field(s: &Ui, f: &FormField, about: String, k: &Skin) -> El {
    let value = s.fields.get(&f.name).map_or("", |e| e.text.as_str());
    let on = crate::validation::yes(value);
    let said = match on {
        Some(true) => "Yes",
        None if value.is_empty() && s.app.location().entity.is_some() => "Not set",
        None if !value.is_empty() => value,
        _ => "No",
    };
    // A switch is only on or off to a screen reader, so what is neither is said in words.
    let about = if on.is_none() && !matches!(said, "Yes" | "No") { format!("{said}. {about}") } else { about };
    let words = if f.ty == FieldType::Integer { ["1", "0"] } else { ["true", "false"] };
    let (name, to) = (f.name.clone(), if on == Some(true) { words[1] } else { words[0] });
    let switch = Switch::new(format!("input-{}", f.name), f.name.clone(), on == Some(true)).said(said).about(about).on_toggle(move |s: &mut Ui, _| s.type_text(&name, to)).build(k);
    row().w_full().min_h(40.0).center_y().child(switch)
}

/// A number with decimals. A stored value with more of them than the hint allows keeps them until it is edited.
fn decimal_field(s: &Ui, f: &FormField, places: u8, about: String, invalid: bool, k: &Skin) -> El {
    let empty = NumberInputState::default();
    let value = s.fields.get(&f.name).map_or("", |e| e.text.as_str());
    let stored = value.split_once('.').map_or(0, |(_, rest)| rest.trim_end().len()).min(15) as u8;
    let (name, typed) = (f.name.clone(), f.name.clone());
    let field = crate::components::FormField::new(f.name.clone()).bare().marked(invalid);
    NumberInput::new(format!("input-{}", f.name), field, s.numbers.get(&f.name).unwrap_or(&empty), move |s: &mut Ui| s.numbers.entry(name.clone()).or_default())
        .decimals(places.max(stored))
        .about(about)
        .placeholder("empty")
        .on_enter(|s: &mut Ui, _| s.app.submit())
        .on_change(move |s: &mut Ui, v, _| s.changed(&typed, &v.map(|v| v.to_string()).unwrap_or_default()))
        .build(k)
}

/// A day and a time. Half a moment stays in the draft, so Save can say what is missing.
fn moment_field(s: &Ui, f: &FormField, about: String, invalid: bool, k: &Skin, layer: &mut Vec<El>) -> El {
    let empty = DateTimePickerState::default();
    let clock = AppClock.now();
    let minutes = clock.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 60 % 1440) as u16;
    let now = DateTime::new(civil::today(clock), Time::new(minutes / 60, minutes % 60).expect("a minute of the day"));
    let (name, typed) = (f.name.clone(), f.name.clone());
    let field = crate::components::FormField::new(f.name.clone()).bare().marked(invalid);
    DateTimePicker::new(format!("input-{}", f.name), field, now, s.moments.get(&f.name).unwrap_or(&empty), move |s: &mut Ui| s.moments.entry(name.clone()).or_default())
        .about(about)
        .on_change(move |s: &mut Ui, _, _| {
            let words = s.moments.get(&typed).map(DateTimePickerState::words).unwrap_or_default();
            s.changed(&typed, &words);
        })
        .build(k, layer)
        .max_w(440.0)
}

/// Select: one of a fixed list of values, written into the draft as text; marked invalid with a
/// problem.
fn choice(s: &Ui, f: &FormField, values: &[&'static str], invalid: bool, k: &Skin, layer: &mut Vec<El>) -> El {
    let current = s.fields.get(&f.name).map(|e| e.text.as_str()).filter(|t| !t.is_empty());
    let (toggle, chosen) = (f.name.clone(), f.name.clone());
    let select = Select::new(format!("choice-{}", f.name), values)
        .label(f.name.clone())
        .placeholder("none chosen")
        .current(current)
        .appearance(SelectAppearance::Field)
        .fill()
        .open(s.open_select.as_deref() == Some(f.name.as_str()))
        .invalid(invalid)
        .on_toggle(move |s: &mut Ui| s.open_select = if s.open_select.as_deref() == Some(toggle.as_str()) { None } else { Some(toggle.clone()) })
        .on_close(|s: &mut Ui| s.open_select = None)
        .on_choose(move |s: &mut Ui, value: &str, _: &mut Tx| {
            s.open_select = None;
            s.type_text(&chosen, value);
        })
        .build(k, layer);
    // rune-kit's field select is 28 points tall; the design's fields are 40.
    col().w_full().child(select.h(40.0).radius(k.geometry.field_radius))
}

/// Dialog: Remove on a composed child waits for confirmation, and says the child is deleted, not
/// detached, because it does not outlive its parent link.
fn remove_dialog(s: &Ui, k: &Skin, layer: &mut Vec<El>) {
    let Some((role, child)) = &s.app.removing else { return };
    let owner = noun(s.app.kind().ty);
    let ty = s.app.desc.model.side(s.app.kind().ty, role).map(|side| side.far.entity_type).unwrap_or(role);
    let name = s.app.related_label(role, child).unwrap_or_else(|| noun(ty));
    let actions = row()
        .w_full()
        .gap(k.s(8.0))
        .child(spacer())
        .child(Button::new("Keep").control_size(ControlSize::Large).on_press(|s: &mut Ui| s.app.removing = None).build(k).press_on_return())
        .child(Button::new(format!("Delete {name}")).variant(ButtonVariant::Danger).control_size(ControlSize::Large).on_press(|s: &mut Ui| s.app.confirm_remove()).build(k).press_on_return());
    let body = col()
        .gap(k.s(12.0))
        .padding(k.s(22.0))
        .w_full()
        .child(text(format!("The {owner} owns its {} by composition, so removing it deletes it: it is not kept on its own.", noun(ty))).color(k.c.warning.fg).wrap().live_region(LiveRegion::Assertive))
        .child(text("The server decides, and may refuse.").font(k.ty(TYPE.label)).color(k.c.text_weak))
        .child(actions);
    Dialog::new("remove", format!("Remove and delete {name}?"))
        .description(format!("This deletes the {} on the server.", noun(ty)))
        .open(true)
        .fit()
        .on_close(|s: &mut Ui| s.app.removing = None)
        .child(body)
        .build(k, layer);
}

/// Dialog: a delete waits for confirmation, and says what the server deletes with it (Dionysus 2.8).
fn delete_dialog(s: &Ui, k: &Skin, layer: &mut Vec<El>) {
    remove_dialog(s, k, layer);
    let Some(id) = &s.app.confirm else { return };
    let kind = s.app.kind();
    let record = s.app.client.entity(id).map(|r| &r.data);
    let name = record.and_then(|r| s.app.desc.label(r)).unwrap_or_else(|| noun(kind.ty));
    let mut body = col().gap(k.s(12.0)).padding(k.s(22.0)).w_full();
    let owner = noun(kind.ty);
    for (owned, several) in s.app.owned() {
        // A composition: the server deletes the children with their parent.
        let (are, them) = if several { ("are", "them") } else { ("is", "it") };
        let warning = format!("{owned} {are} deleted with it: the {owner} owns {them} by composition.");
        body = body.child(
            text(warning)
                .color(k.c.warning.fg)
                .wrap()
                .live_region(LiveRegion::Assertive),
        );
    }
    let actions = row()
        .w_full()
        .gap(k.s(8.0))
        .child(spacer())
        .child(Button::new("Keep").control_size(ControlSize::Large).on_press(|s: &mut Ui| s.app.confirm = None).build(k).press_on_return())
        .child(Button::new(format!("Delete {name}")).variant(ButtonVariant::Danger).control_size(ControlSize::Large).on_press(|s: &mut Ui| s.app.confirm_delete()).build(k).press_on_return());
    body = body.child(text("The server decides, and may refuse.").font(k.ty(TYPE.label)).color(k.c.text_weak)).child(actions);
    Dialog::new("delete", format!("Delete {name}?"))
        .description(format!("This deletes the {} on the server.", noun(kind.ty)))
        .open(true)
        .fit()
        .on_close(|s: &mut Ui| s.app.confirm = None)
        .child(body)
        .build(k, layer);
}
