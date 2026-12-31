//! Agent and application components on Rune, drawn in the client's own themes.
//!
//! They rebuild the free items of [affectUI](https://github.com/flohoeller/affectui), a React
//! library, as native widgets: what an item shows, its states, its keys and its timings follow the
//! original, its colours, radii and type come from `dionysus-theme` through [`Skin`]. The icons are
//! affectUI's drawings. affectUI is MIT licensed, Copyright (c) 2026 Florian Höller (adfects); the
//! notice is in `src/components/AFFECTUI-LICENSE`, and `COMPONENTS.md` maps every item.
//!
//! # How a component is used
//!
//! A component with nothing to remember is a builder that ends in `.build(k)`. One that remembers
//! something (what is open, when a tick is due) keeps it in a plain state struct the host holds, and
//! its builder takes the state, and a function from the host to it:
//!
//! ```ignore
//! ToolCallCard::new("search", &s.call, |s: &mut App| &mut s.call).on_retry(|s, tx| s.run(tx)).build(k)
//! ```
//!
//! State that changes with time has `poll(now, tx) -> bool`; the host calls it from its own
//! `AppSpec::poll`, and answers `true` when any of them did. Nothing here reads a clock, talks to
//! a server or decides for the host: an answer, a retry or an edit is handed to the host.
//!
//! Reduced motion: Rune lands every travel at once and keeps short fades. Loops run only while
//! [`dionysus_theme::Motion::continuous`] allows them.

pub mod accordion;
pub mod avatar;
pub mod badge;
pub mod blocks;
pub mod breadcrumb;
pub mod busy;
pub mod button;
pub mod card;
pub mod change_summary;
pub mod checkbox;
pub mod code_block;
pub mod color_picker;
pub mod colorizer;
pub mod command_palette;
pub mod comment_thread;
pub mod date_picker;
pub mod date_time_picker;
pub mod decision_inbox;
pub mod dialog;
pub mod dock_area;
pub mod email_draft;
pub mod empty_state;
pub mod entity_card;
pub mod entity_tree;
pub mod filter_bar;
pub mod filter_menu;
pub mod form_field;
pub mod hover_card;
pub mod icon_button;
pub mod icons;
pub mod illustrations;
pub mod kbd;
pub mod menu;
pub mod message_actions;
pub mod motion;
pub mod multi_select;
pub mod notification_stack;
pub mod number_input;
pub mod otp_input;
pub mod pagination;
pub mod popover;
pub mod profile_menu;
pub mod progress_tracker;
pub mod rating;
pub mod reaction_bar;
pub mod recommendation;
pub mod resizable;
pub mod rich_text;
pub mod search_field;
pub mod segmented_control;
pub mod select;
pub mod separator;
pub mod skeleton;
pub mod switch;
pub mod tabs;
pub mod tag_input;
pub mod text_area;
pub mod text_field;
pub mod thinking;
pub mod time_picker;
pub mod tips_panel;
pub mod toast;
pub mod toggle_group;
pub mod tool_call;
pub mod tooltip;
pub mod tree_view;
pub mod virtual_list;

pub use accordion::{Accordion, AccordionState, Section};
pub use avatar::{Avatar, AvatarGroup, Presence};
pub use badge::{Badge, BadgeTone};
pub use breadcrumb::{Breadcrumb, BreadcrumbState, Crumb};
pub use busy::Busy;
pub use button::{Button, ButtonKind};
pub use card::Card;
pub use change_summary::{ChangeSummary, MetricChange};
pub use checkbox::Checkbox;
pub use code_block::{CodeBlock, CodeBlockState};
pub use color_picker::{ColorPicker, ColorPickerState};
pub use command_palette::{Command, CommandPalette, CommandPaletteState, Pressed};
pub use comment_thread::{CommentThread, CommentThreadState, ThreadAuthor, ThreadMessage};
pub use date_picker::{DatePicker, DatePickerState};
pub use date_time_picker::{DateTime, DateTimePicker, DateTimePickerState};
pub use decision_inbox::{Answer, Decision, DecisionInbox, DecisionInboxState};
pub use dialog::{Dialog, DialogState};
pub use dock_area::{DockArea, DockFloat, DockLayout, DockPanel, DockSide, DockState};
pub use email_draft::{Contact, Email, EmailDraft, EmailDraftState, EmailRecord, Tone};
pub use empty_state::EmptyState;
pub use entity_card::EntityCard;
pub use entity_tree::{EntityRow, EntityTree};
pub use filter_bar::{FilterBar, FilterBarState};
pub use filter_menu::{FilterGroup, FilterMenu, FilterState};
pub use form_field::FormField;
pub use hover_card::{HoverCard, HoverCardState};
pub use icon_button::{IconButton, IconButtonKind};
pub use kbd::Kbd;
pub use menu::{ActionMenu, MenuState, opens_menu};
pub use message_actions::{Feedback, MessageAction, MessageActions, MessageActionsState, message_text, reading_time};
pub use multi_select::{MultiSelect, MultiSelectState};
pub use notification_stack::{Notice, NoticeArt, NotificationStack};
pub use number_input::{NumberInput, NumberInputState};
pub use otp_input::{OtpInput, OtpInputState};
pub use pagination::{Extent, PageState, Pagination};
pub use popover::{Popover, PopoverState};
pub use profile_menu::ProfileMenu;
pub use progress_tracker::{ProgressStep, ProgressTracker, ProgressTrackerState};
pub use rating::{RatingSize, StarRating, StarRatingState, ThumbRating, ThumbRatingState, Vote, stars_shown, thumbs_shown};
pub use reaction_bar::{Reaction, ReactionBar, ReactionBarState, ReactionCount};
pub use recommendation::{Recommendation, RecommendationState, Signal, SmartRecommendation};
pub use resizable::{Pane, Panes, Resizable};
pub use rich_text::{LinkEntry, RichText, RichTextEditor};
pub use search_field::{SearchField, SearchFieldState};
pub use segmented_control::{Segment, SegmentLook, SegmentedControl};
pub use select::{Select, SelectOption, SelectState};
pub use separator::Separator;
pub use skeleton::{Skeleton, loading};
pub use switch::Switch;
pub use tabs::{Tab, Tabs, TabsState};
pub use tag_input::{TagInput, TagInputState};
pub use text_area::{TextArea, TextAreaState};
pub use text_field::{Affix, TextField, TextFieldState};
pub use thinking::{ThinkingLoader, ThinkingState};
pub use time_picker::{Time, TimePicker, TimePickerState};
pub use tips_panel::{Tip, TipsPanel};
pub use toast::{Toast, Toasts, ToastsState};
pub use toggle_group::ToggleGroup;
pub use tool_call::{ToolCall, ToolCallCard, ToolCallGroup, ToolGroup, ToolStatus};
pub use tooltip::tooltip_look;
pub use tree_view::{TreeNode, TreeView, empty_branch};
pub use virtual_list::{More, VirtualList, VirtualListState};


use crate::render::Skin;
use dionysus_theme::{Appearance, TYPE};
use rune::{Anim, Beat, Color, Curve, Easing, El, Icon, LiveRegion, Sequence, Shape, Spring, TextStyle, Transition, Tx, canvas, col, el, icon, row, text};
use std::rc::Rc;

/// How a card is framed, affectUI's two styles.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// One card: a hairline edge and a soft lift, its heading a row of the card ("clean").
    #[default]
    Clean,
    /// A card on a quiet tray that carries the heading and the footer ("classic").
    Tray,
}

/// How tall a control is: a button is 24, 28, 32 or, for a finger, 44 points; a field 4 more.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Size {
    Small,
    #[default]
    Medium,
    Large,
    /// The theme's touch target, for a screen used in the field, with a gloved hand too.
    Touch,
}

impl Size {
    /// A button's height, its side padding and its icon.
    pub(crate) fn button(self) -> (f32, f32, f32) {
        match self {
            Size::Small => (24.0, 8.0, 14.0),
            Size::Medium => (28.0, 10.0, 16.0),
            Size::Large => (32.0, 12.0, 16.0),
            Size::Touch => (dionysus_theme::TOUCH_TARGET, 16.0, 18.0),
        }
    }

    /// The text in it.
    pub(crate) fn font(self, weight: f32) -> TextStyle {
        if self == Size::Small { small(weight) } else { ui(weight) }
    }

    /// The theme's control corners, rounder than a quarter of the height only in a taller control.
    pub(crate) fn radius(self, k: &Skin) -> f32 {
        k.geometry.radius.min(self.button().0 * 0.27).round()
    }
}

/// From the host to one component's state.
pub type Lens<S, T> = Rc<dyn Fn(&mut S) -> &mut T>;
/// Something a component asks its host to do.
pub(crate) type Ask<S> = Rc<dyn Fn(&mut S, &mut Tx)>;

/// affectUI's easing, `cubic-bezier(0.22, 1, 0.36, 1)`: quick away, a long settle.
pub const EASE: Easing = Easing::cubic(0.22, 1.0, 0.36, 1.0);

/// A timed change over `seconds` on [`EASE`]; at once when the look animates nothing.
pub fn ease(k: &Skin, seconds: f32) -> Anim {
    if k.motion.control > 0.0 { Curve::tween(seconds, EASE).into() } else { Anim::INSTANT }
}

/// The spring that opens, folds and widens things, close to [`EASE`] over 0.4 s.
pub fn glide(k: &Skin) -> Spring {
    if k.motion.overlay > 0.0 { Spring::new(0.38, 0.0) } else { Spring::NONE }
}

/// An entrance: a fade while rising `points`, over about a third of a second.
pub fn rise(k: &Skin, points: f32) -> Transition {
    if k.motion.overlay == 0.0 {
        return Transition::none();
    }
    Transition::asymmetric(Transition::offset(0.0, points).combined(Transition::opacity()), Transition::opacity())
}

/// An entrance for a glyph or chip: a fade while growing from 60 %.
pub fn pop(k: &Skin) -> Transition {
    if k.motion.overlay == 0.0 { Transition::none() } else { Transition::scale(0.6).allow_small_scale() }
}

/// How strongly a status colour tints the ground behind its own text.
fn tint(k: &Skin) -> f32 {
    if k.look.appearance == Appearance::Dark { 0.14 } else { 0.08 }
}

/// `c` as a soft ground behind text in `c`.
pub fn soft(k: &Skin, c: Color) -> Color {
    c.alpha(tint(k))
}

/// The quiet wash behind a hovered row, a chip or a tray.
pub fn wash(k: &Skin) -> Color {
    k.c.text_strong.alpha(if k.look.appearance == Appearance::Dark { 0.06 } else { 0.04 })
}

/// affectUI's text size, the type scale's label step: 13 points on 20.
pub fn ui(weight: f32) -> TextStyle {
    TextStyle::new(TYPE.label.size, weight).lh(20.0)
}

/// The size under it: 12 points on 16.
pub fn small(weight: f32) -> TextStyle {
    TextStyle::new(TYPE.caption.size, weight).lh(16.0)
}

/// A card's title where it is more than a row's words: the type scale's body step on 22 points.
pub fn title_font() -> TextStyle {
    TextStyle::new(TYPE.body.size, 600.0).lh(22.0)
}

/// Figures of one width, so a running number does not shake.
pub fn figures(t: TextStyle) -> TextStyle {
    t.features("'tnum' 1")
}

/// Code, names of tools and keys.
pub fn mono(size: f32, weight: f32) -> TextStyle {
    TextStyle::new(size, weight).lh((size * 1.6).round()).mono()
}

/// A card's fill, edge and corners. Rounded children need [`El::clip_rounded`] on it.
pub fn card(k: &Skin, key: impl Into<String>) -> El {
    let e = col().key(key).radius(k.geometry.card_radius).fill(k.surface).border(1.0, k.divider);
    k.lit(e, false)
}

/// The tray a classic card sits on: a wash with the card's corners, 4 points wider.
pub fn tray(k: &Skin, key: impl Into<String>) -> El {
    col().key(key).radius(k.geometry.card_radius + 4.0).fill(wash(k)).border(1.0, k.divider.alpha(0.5)).padding(4.0)
}

/// The groove options lie in, as rune-kit's segmented control draws it.
pub(crate) fn track(k: &Skin, e: El, radius: f32) -> El {
    e.padding(2.0).gap(2.0).radius(radius).fill(k.c.layer_01).border(1.0, k.divider)
}

/// The option that stands up from its [`track`].
pub(crate) fn raised(k: &Skin, e: El, radius: f32) -> El {
    e.radius(radius).fill(k.c.bg_base).border(1.0, k.c.border_strong)
}

/// The heading and body of a framed card in either [`Style`]: over a hairline inside one card, or
/// on the tray above it.
pub fn framed(k: &Skin, key: impl Into<String>, style: Style, head: El, body: El) -> El {
    match style {
        Style::Clean => card(k, key).w_full().clip_rounded(k.geometry.card_radius).child(head).child(line(k)).child(body),
        Style::Tray => tray(k, key).w_full().child(head).child(card(k, "card").w_full().clip_rounded(k.geometry.card_radius).child(body)),
    }
}

/// A hairline between rows.
pub fn line(k: &Skin) -> El {
    rune::hairline(k.divider).w_full().a11y_hidden()
}

/// The theme's keyboard focus ring, `offset` points outside (negative: inside) the edge.
pub fn ring(e: El, k: &Skin, offset: f32) -> El {
    e.focus_ring(k.geometry.focus_width, offset, k.c.border_focus)
}

/// Content that opens under its control and folds away again, its height gliding. The content is
/// built only while open. `key` names the region, so a control can say [`El::controls`].
pub fn fold(k: &Skin, key: impl Into<String>, open: bool, content: impl FnOnce() -> El) -> El {
    // The box is 4 points wider than its place on every side, so a focus ring inside is not cut.
    let mut e = col().key(key).self_stretch().mx(-4.0).px(4.0).clip_soft(0.0).motion(glide(k));
    if open {
        e = e.child(col().key("open").w_full().transition(if k.motion.overlay > 0.0 { Transition::opacity() } else { Transition::none() }).child(content()));
    } else {
        e = e.h(0.0);
    }
    e
}

/// An affectUI icon at `size` in `ink`.
pub fn glyph(i: &'static Icon, size: f32, ink: Color) -> El {
    icon(i, size).color(ink).a11y_hidden()
}

/// The chevron of something that opens: down, turning to point up.
pub fn chevron(k: &Skin, open: bool) -> El {
    glyph(&icons::CHEVRON, 14.0, k.c.text_weak).key("chevron").rotate(if open { std::f32::consts::PI } else { 0.0 }).rotate_motion(ease(k, 0.36))
}

/// A tick that draws itself as it appears, in a box of `size` points.
pub fn tick(k: &Skin, size: f32, width: f32, ink: Color) -> El {
    let u = size / 16.0;
    let shape = Shape::new().stroke(vec![[3.5 * u, 8.4 * u], [6.6 * u, 11.3 * u], [12.5 * u, 4.9 * u]], width, ink);
    let e = canvas(shape).key("tick").size(size, size).a11y_hidden();
    if k.motion.overlay > 0.0 { e.transition(Transition::draw()).transition_motion(ease(k, 0.36), ease(k, 0.12)) } else { e }
}

/// A small arc turning on a faint ring, for something that runs now. It stands still when the look
/// allows no loops. Decoration: say what runs in words beside it.
pub fn spinner(k: &Skin, size: f32, ink: Color) -> El {
    let arc = glyph(&icons::ARC, size, ink).absolute(0.0, 0.0);
    let arc = if k.motion.continuous { arc.looping(rune::LoopSpec::rotation(0.8)) } else { arc };
    el().key("spinner").size(size, size).a11y_hidden().child(glyph(&icons::RING, size, ink).absolute(0.0, 0.0).opacity(0.22)).child(arc)
}

/// Words with a light passing over them, for work under way: `lit` over `ink`. Plain words when
/// the look allows no loops. One line; it is cut short where it does not fit.
pub fn shimmer(k: &Skin, words: &str, font: TextStyle, ink: Color, lit: Color) -> El {
    let base = row().key("shimmer").shrink().min_w(0.0).child(text(words.to_owned()).key("words").font(font).color(ink).truncate());
    if !k.motion.continuous {
        return base;
    }
    // A window as wide as the words slides across them while the lit copy inside slides back by as
    // much, so the copy stays on the words and only the light moves.
    let sweep = |from: f32, to: f32| rune::LoopSpec::slide(1.8, [from, 0.0], [to, 0.0]).easing(Easing::LINEAR);
    let fade = (rune::text::measure(words, &[], font, None).0 * 0.45).clamp(8.0, 48.0);
    let copy = row().key("copy").w_full().h_full().looping(sweep(1.0, -1.0)).child(text(words.to_owned()).font(font).color(lit).truncate());
    base.clip_soft(0.0).child(row().key("light").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).clip_fade(fade, 0.0, fade, 0.0).looping(sweep(-1.0, 1.0)).child(copy).a11y_hidden())
}

/// `e` playing `beats` once, `delay` seconds from now, each time `n` goes up; at 0 it stands still.
/// `n` becomes its key, so it must be the only such child of its parent.
pub(crate) fn play(e: El, k: &Skin, n: u32, beats: &'static [Beat], delay: f64) -> El {
    // The one before goes at once: two of them fading into each other would blur the pop.
    let e = e.key(format!("play{n}")).transition(Transition::none());
    if n > 0 && k.motion.overlay > 0.0 { e.sequence(Sequence::new(beats).delay(delay)) } else { e }
}

/// Words for a screen reader alone, spoken when they change.
pub fn says(words: impl Into<String>) -> El {
    el().key("says").absolute(0.0, 0.0).size(1.0, 1.0).role("status").live_region(LiveRegion::Polite).label(words)
}

/// A pressable element: a named button for keyboard and screen reader, with the hover wash and the
/// focus ring. The caller gives it size, corners and content.
pub fn pressable(e: El, k: &Skin, label: impl Into<String>) -> El {
    ring(k.interactive_with(e.role("button").label(label).focusable(true).press_on_return(), wash(k), k.c.text_strong.alpha(0.1)), k, k.geometry.focus_offset)
}

/// How a small button in a card looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Weight {
    /// The answer to give: the accent's fill.
    Primary,
    /// Any other: the raised fill with a hairline edge.
    Secondary,
    /// Text alone until the pointer is over it.
    Quiet,
}

/// A card's small button: 28 points tall, taller where long words wrap, an optional icon before
/// them. Add the handler with [`El::on_press`] or [`El::on_press_tx`].
pub fn small_button(k: &Skin, words: &str, before: Option<&'static Icon>, weight: Weight) -> El {
    let ink = match weight {
        Weight::Primary => k.c.text_contrast,
        Weight::Secondary => k.c.text_strong,
        Weight::Quiet => k.c.text_weak,
    };
    let e = row().key(words.to_owned()).shrink().min_w(0.0).min_h(28.0).px(10.0).py(4.0).gap(5.0).center().radius((k.geometry.radius - 2.0).max(4.0)).press_scale(0.97);
    let e = match weight {
        Weight::Primary => e.fill(k.accent),
        Weight::Secondary => e.fill(k.raised).border(1.0, k.divider),
        Weight::Quiet => e,
    };
    let e = e.role("button").label(words.to_owned()).focusable(true).press_on_return();
    let e = if weight == Weight::Primary { k.interactive_with(e, k.c.text_contrast.alpha(0.12), k.c.text_contrast.alpha(0.2)) } else { k.interactive_with(e, wash(k), k.c.text_strong.alpha(0.1)) };
    ring(e, k, k.geometry.focus_offset).children(before.map(|i| glyph(i, 14.0, ink))).child(text(words.to_owned()).font(ui(500.0)).color(ink).wrap().wrap_anywhere().shrink().min_w(0.0).a11y_hidden())
}

/// A square button that is only an icon, `size` points wide; `label` names it and is its tooltip.
pub fn icon_button(k: &Skin, i: &'static Icon, label: &str, size: f32) -> El {
    pressable(el().size(size, size).center().radius((k.geometry.radius * 0.6).round()), k, label).help(label.to_owned()).child(glyph(i, 14.0, k.c.text_weak))
}

/// Something shown for a moment after a press: a tick in place of a copy icon, a confirmation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moment(Option<f64>);

impl Moment {
    /// It shows from now for `seconds`.
    pub fn start(&mut self, seconds: f64, tx: &mut Tx) {
        let due = tx.clock() + seconds;
        self.0 = Some(due);
        tx.wake_at(due);
    }

    pub fn shows(&self) -> bool {
        self.0.is_some()
    }

    pub fn end(&mut self) {
        self.0 = None;
    }

    /// `true` in the call where its time is up.
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        match self.0 {
            Some(due) if now >= due => {
                self.0 = None;
                true
            }
            Some(due) => {
                tx.wake_at(due);
                false
            }
            None => false,
        }
    }
}

/// How long a copy button shows its tick.
pub const COPIED: f64 = 1.4;

/// A copy button: its icon turns into a tick while `copied` shows. `what` finishes "Copy …". The
/// host's handler copies and starts the [`Moment`] for [`COPIED`].
pub fn copy_button(k: &Skin, what: &str, copied: bool) -> El {
    let label = if copied { "Copied".to_owned() } else { format!("Copy {what}") };
    let mark = if copied { tick(k, 14.0, 1.7, k.c.text_strong) } else { glyph(&icons::COPY, 14.0, k.c.text_weak).key("copy").transition(pop(k)) };
    pressable(el().key("copy-button").size(24.0, 24.0).center().radius((k.geometry.radius * 0.6).round()), k, label.clone()).help(label).child(mark)
}

/// `0.4s`, `12.3s`, `2m 05s`, `3h 12m`, `2d 4h`. A `live` timer shows tenths from the start; a
/// final duration under a second is in milliseconds.
pub fn duration(seconds: f64, live: bool) -> String {
    let seconds = seconds.max(0.0);
    if !live && seconds < 1.0 {
        return format!("{}ms", (seconds * 1000.0).round().max(1.0));
    }
    if seconds < 60.0 {
        return format!("{:.1}s", (seconds * 10.0 + 1e-6).floor() / 10.0);
    }
    let s = seconds as u64;
    match s {
        0..3600 => format!("{}m {:02}s", s / 60, s % 60),
        3600..86400 => format!("{}h {:02}m", s / 3600, s / 60 % 60),
        _ => format!("{}d {}h", s / 86400, s / 3600 % 24),
    }
}

/// A whole number with a comma every three digits.
pub fn grouped(n: u64) -> String {
    let d = n.to_string();
    let mut out = String::with_capacity(d.len() + d.len() / 3);
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// What the component tests share: a component in a window, driven by name as a person does.
#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use dionysus_theme::Look;
    use rune::{Cx, Env, Key, KeyEvent, Mods, Runtime};

    pub fn skin() -> Skin {
        Skin::new(Look::default())
    }

    /// The default look with nothing animated.
    pub fn still() -> Skin {
        let mut look = Look::default();
        look.motion.energy_saving = true;
        Skin::new(look)
    }

    type Poll<S> = fn(&mut S, f64, &mut Tx) -> bool;

    pub struct Window<S: 'static> {
        pub rt: Runtime<S>,
        poll: Poll<S>,
        pub now: f64,
    }

    /// `state` drawn by `view`, 520 by 700 points.
    pub fn window<S: 'static>(state: S, view: fn(&S, &mut Cx<S>) -> El, poll: Poll<S>) -> Window<S> {
        let mut rt = Runtime::new(state, view, (520.0, 700.0), Env { system_dark: true, scale: 1.0 });
        rt.frame(0.0);
        Window { rt, poll, now: 0.0 }
    }

    impl<S: 'static> Window<S> {
        /// Lets `seconds` pass, a sixtieth at a time.
        pub fn wait(&mut self, seconds: f64) {
            for _ in 0..(seconds * 60.0).ceil() as usize {
                self.now += 1.0 / 60.0;
                let (now, poll) = (self.now, self.poll);
                self.rt.update(|s, tx| {
                    poll(s, now, tx);
                });
                self.rt.frame(1.0 / 60.0);
            }
        }

        /// Role and name (or value) of everything a screen reader is given, in order.
        pub fn read(&self) -> Vec<String> {
            self.rt.accessibility_tree().nodes.iter().filter_map(|(_, n)| n.label().or(n.value()).map(|l| format!("{:?} {l}", n.role()))).collect()
        }

        /// The text drawn, in order.
        pub fn drawn(&self) -> Vec<String> {
            self.rt.elements().into_iter().filter(|e| !e.exiting).filter_map(|e| e.text.map(|t| t.to_string())).collect()
        }

        pub fn shows(&self, words: &str) -> bool {
            self.read().iter().chain(&self.drawn()).any(|t| t.contains(words))
        }

        /// Presses the middle of the last control named `name`.
        pub fn press(&mut self, name: &str) {
            let r = self.rt.elements().into_iter().rfind(|e| !e.exiting && e.label.as_deref() == Some(name)).unwrap_or_else(|| panic!("no control {name}: {:#?}", self.read())).rect;
            let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
            self.rt.pointer_move(x, y);
            self.rt.pointer_down(x, y);
            self.rt.pointer_up(x, y);
            self.rt.frame(0.0);
        }

        pub fn key(&mut self, key: Key) {
            self.rt.key(KeyEvent { key, mods: Mods::default() });
            self.rt.frame(0.0);
        }

        /// The name of what has the keyboard focus.
        pub fn focused(&self) -> String {
            self.rt.elements().iter().find(|e| e.focused).and_then(|e| e.label.as_ref().map(|l| l.to_string())).unwrap_or_default()
        }

        /// Presses Tab until `name` has the focus.
        pub fn tab_to(&mut self, name: &str) {
            let mut seen = Vec::new();
            for _ in 0..40 {
                self.key(Key::Tab);
                let f = self.focused();
                if f == name {
                    return;
                }
                seen.push(f);
            }
            panic!("Tab never reached {name}: {seen:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_read_as_affectui_writes_them() {
        let live = [(0.0, "0.0s"), (0.94, "0.9s"), (59.99, "59.9s"), (125.0, "2m 05s")];
        for (s, want) in live {
            assert_eq!(duration(s, true), want);
        }
        let done = [(0.0, "1ms"), (0.42, "420ms"), (2.4, "2.4s"), (3.0 * 3600.0 + 720.0, "3h 12m"), (2.0 * 86400.0 + 4.0 * 3600.0, "2d 4h")];
        for (s, want) in done {
            assert_eq!(duration(s, false), want);
        }
    }

    #[test]
    fn numbers_are_grouped_by_three() {
        assert_eq!([0, 12, 999, 1284, 1_000_000].map(grouped), ["0", "12", "999", "1,284", "1,000,000"]);
    }

    /// Text in a status colour keeps the theme's contrast floor on its own soft ground.
    #[test]
    fn soft_grounds_keep_their_text_readable() {
        let mut failed = Vec::new();
        for look in dionysus_theme::Look::all() {
            let (k, p) = (Skin::new(look), look.palette());
            let share = f64::from(tint(&k));
            for ink in [p.success, p.warning, p.failure, p.pending] {
                let (top, under) = (dionysus_theme::rgb(ink), dionysus_theme::rgb(p.surface));
                let ground: String = top.iter().zip(under).map(|(t, u)| format!("{:02X}", (f64::from(*t) * share + f64::from(u) * (1.0 - share)).round() as u8)).collect();
                let ratio = dionysus_theme::contrast(ink, &format!("#{ground}"));
                if ratio < look.theme.floors().text {
                    failed.push(format!("{}: {ink} {ratio:.2}", look.name()));
                }
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }
}
