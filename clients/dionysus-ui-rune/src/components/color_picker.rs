//! Color picker: a swatch button that opens rune-kit's picker (a square of saturation and brightness
//! over a hue strip) with an opacity strip, a field that reads "#09f", "#0190fecc" and "rgb(1 144 254)",
//! and named colours to choose from. The same panel can stand on a page of its own.

use super::{Lens, Size, figures, glide, mono, pressable, small};
use crate::render::Skin;
use rune::{Color, Drag, El, HasPopup, Phase, Shape, TextEdit, Tx, col, el, row, text};
use rune_kit::{Hsv, Placement, TextInput, popover};
use std::rc::Rc;

/// The colour of a [`ColorPicker`], as `#rrggbb`, or `#rrggbbaa` below full opacity.
#[derive(Clone)]
pub struct ColorPickerState {
    color: Hsv,
    /// 0 to 1.
    opacity: f32,
    edit: TextEdit,
    /// What is typed is not taken over yet, and whether it was refused.
    typing: bool,
    refused: bool,
    open: bool,
    dragged_from: f32,
}

impl ColorPickerState {
    /// Starts on `color`, or on black when it is none.
    pub fn new(color: &str) -> ColorPickerState {
        let (color, opacity) = read(color).unwrap_or((Hsv { h: 0.0, s: 0.0, v: 0.0 }, 1.0));
        let mut s = ColorPickerState { color, opacity, edit: TextEdit::new(""), typing: false, refused: false, open: false, dragged_from: 1.0 };
        s.show();
        s
    }

    /// `#0190fe`, or `#0190fecc` below full opacity.
    pub fn value(&self) -> String {
        let hex = self.color.hex();
        if self.opacity < 1.0 { format!("{hex}{:02x}", (self.opacity * 255.0).round() as u8) } else { hex }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Another colour, set by the host; `false` when it is none.
    pub fn set(&mut self, color: &str) -> bool {
        self.take(color, true)
    }

    /// Writes the colour into the field.
    fn show(&mut self) {
        (self.typing, self.refused) = (false, false);
        self.edit.replace_text(self.value().to_uppercase());
    }

    /// Takes a colour in words; without `clear`, at full opacity.
    fn take(&mut self, words: &str, clear: bool) -> bool {
        let Some((color, opacity)) = read(words) else { return false };
        // A gray has no hue of its own: it keeps the one the strip is on.
        (self.color, self.opacity) = (color.keep_hue(self.color), if clear { opacity } else { 1.0 });
        self.show();
        true
    }

    fn fade(&mut self, to: f32) {
        self.opacity = (to.clamp(0.0, 1.0) * 100.0).round() / 100.0;
        self.show();
    }
}

/// `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa`, the `#` optional, `rgb(…)` and `rgba(…)`; the colour and
/// its opacity.
fn read(words: &str) -> Option<(Hsv, f32)> {
    let t = words.trim().to_lowercase();
    if let Some(body) = t.strip_prefix("rgba").or(t.strip_prefix("rgb")).and_then(|b| b.trim().strip_prefix('(')?.strip_suffix(')')) {
        // A part in percent is one of `whole`.
        let part = |p: &str, whole: f32| {
            let n: f32 = p.trim_end_matches('%').parse().ok()?;
            n.is_finite().then(|| (if p.ends_with('%') { n / 100.0 * whole } else { n }).clamp(0.0, whole))
        };
        let parts: Vec<&str> = body.split(|c: char| c == ',' || c == '/' || c.is_whitespace()).filter(|p| !p.is_empty()).collect();
        let (channels, opacity) = match parts.as_slice() {
            [r, g, b] => ([r, g, b], 1.0),
            [r, g, b, a] => ([r, g, b], part(a, 1.0)?),
            _ => return None,
        };
        let mut rgb = [0; 3];
        for (out, p) in rgb.iter_mut().zip(channels) {
            *out = part(p, 255.0)?.round() as u8;
        }
        return Some((Hsv::from_srgb8(rgb), opacity));
    }
    let hex = t.strip_prefix('#').unwrap_or(&t);
    if !hex.is_ascii() {
        return None;
    }
    let (color, alpha) = match hex.len() {
        4 => (&hex[..3], hex[3..].repeat(2)),
        8 => (&hex[..6], hex[6..].to_owned()),
        _ => (hex, "ff".to_owned()),
    };
    Some((Hsv::from_hex(color)?, f32::from(u8::from_str_radix(&alpha, 16).ok()?) / 255.0))
}

/// Whether typed words are a colour already, before Return: `#09f` may still become `#09f3a1`.
fn is_whole(words: &str) -> bool {
    let t = words.trim();
    matches!(t.trim_start_matches('#').len(), 6 | 8) || t.ends_with(')')
}

type Change<S> = Rc<dyn Fn(&mut S, &str, &mut Tx)>;
/// Changes the state, and tells the host when the colour is another then.
type Apply<S> = Rc<dyn Fn(&mut S, &mut Tx, &dyn Fn(&mut ColorPickerState))>;

/// A button for one colour, and its panel. `key` is unique in the window.
pub struct ColorPicker<'a, S> {
    key: String,
    label: String,
    state: &'a ColorPickerState,
    at: Lens<S, ColorPickerState>,
    opacity: bool,
    named: Vec<(String, String)>,
    bare: bool,
    size: Size,
    disabled: bool,
    on_change: Option<Change<S>>,
}

impl<'a, S: 'static> ColorPicker<'a, S> {
    /// `label` says what the colour is for, for a screen reader.
    pub fn new(key: impl Into<String>, label: impl Into<String>, state: &'a ColorPickerState, at: impl Fn(&mut S) -> &mut ColorPickerState + 'static) -> Self {
        ColorPicker { key: key.into(), label: label.into(), state, at: Rc::new(at), opacity: false, named: Vec::new(), bare: false, size: Size::default(), disabled: false, on_change: None }
    }

    /// Offers the opacity too.
    pub fn opacity(mut self) -> Self {
        self.opacity = true;
        self
    }

    /// Colours to choose from, each with its name: `("#e5484d", "Red")`.
    pub fn named(mut self, colors: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>) -> Self {
        self.named = colors.into_iter().map(|(c, n)| (c.into(), n.into())).collect();
        self
    }

    /// The button is the swatch alone.
    pub fn bare(mut self) -> Self {
        self.bare = true;
        self
    }

    pub fn size(mut self, size: Size) -> Self {
        self.size = size;
        self
    }

    pub fn disabled(mut self, on: bool) -> Self {
        self.disabled = on;
        self
    }

    /// The colour changed, as [`ColorPickerState::value`] writes it; while it is dragged, too.
    pub fn on_change(mut self, f: impl Fn(&mut S, &str, &mut Tx) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    /// Changes the state by `f`, and tells the host when the colour is another then.
    fn change(&self) -> Apply<S> {
        let (at, told) = (self.at.clone(), self.on_change.clone());
        Rc::new(move |s, tx, f| {
            let t = at(s);
            let before = t.value();
            f(t);
            let now = t.value();
            if let (true, Some(told)) = (now != before, &told) {
                told(s, &now, tx);
            }
        })
    }

    /// The button; its open panel goes into `layer`, which the host mounts over the window.
    pub fn build(self, k: &Skin, layer: &mut Vec<El>) -> El {
        let t = self.state;
        let (h, px, _) = self.size.button();
        let (hex, percent) = (t.color.hex().to_uppercase(), (self.opacity && t.opacity < 1.0).then(|| format!("{}%", (t.opacity * 100.0).round())));
        let value = [Some(hex.clone()), percent.clone()].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let side = if self.size == Size::Small { 14.0 } else { 16.0 };
        let trigger = format!("{}-trigger", self.key);
        let content = format!("{}-content", self.key);
        let e = pressable(row().key(trigger.clone()).h(h).center().gap(6.0).radius(self.size.radius(k)).fill(k.raised).border(1.0, k.c.border_base), k, format!("{}: {value}", self.label));
        let e = e.has_popup(HasPopup::Dialog).expanded(t.open).controls(content.clone()).motion(glide(k)).child(swatch(k, t, side, 4.0));
        let e = if self.bare {
            e.w(h).help(value)
        } else {
            let percent = percent.map(|p| text(p).key("opacity").font(figures(small(400.0))).color(k.c.text_weak).a11y_hidden());
            e.pl(px - 4.0).pr(px).child(text(hex).key("value").font(mono(12.0, 500.0).lh(16.0)).color(k.c.text_strong).a11y_hidden()).children(percent)
        };
        if self.disabled {
            return e.disabled(true).focusable(false).layer_opacity(0.5);
        }
        if t.open {
            let at = self.at.clone();
            let card = col().key(content.clone()).role("dialog").label(self.label.clone()).padding(12.0).child(self.panel(k)).focus_return(trigger.clone()).modal_tx(true, move |s: &mut S, _| at(s).open = false);
            layer.push(popover::anchored(k, popover::raised(k, card, k.geometry.card_radius), &trigger, Placement::BottomStart, 6.0));
        }
        let at = self.at.clone();
        e.on_press_tx(move |s: &mut S, tx| {
            let t = at(s);
            t.open = !t.open;
            if t.open {
                // On the square, so the arrow keys work at once.
                tx.focus_when_shown(content.clone(), true);
            }
        })
    }

    /// The panel alone, [`PANEL`] points wide, for a form or a settings page.
    pub fn panel(&self, k: &Skin) -> El {
        let change = self.change();
        let picker = rune_kit::ColorPicker::new(self.state.color).size(PANEL, 148.0).on_change(move |s: &mut S, color, tx| {
            change(s, tx, &|t| {
                t.color = color;
                t.show();
            });
        });
        let fade = self.opacity.then(|| self.fade(k));
        let named = (!self.named.is_empty()).then(|| self.choices(k));
        col().key(format!("{}-panel", self.key)).w(PANEL).gap(12.0).child(picker.build(k)).children(fade).child(self.fields(k)).children(named)
    }

    fn fade(&self, k: &Skin) -> El {
        let t = self.state;
        let solid = t.color.to_color();
        // The knob stops half its rail's height from each end.
        let x = RAIL / 2.0 + (PANEL - RAIL) * t.opacity;
        let knob = el().key("knob").absolute(x - KNOB / 2.0, (RAIL - KNOB) / 2.0).size(KNOB, KNOB).radius(KNOB / 2.0).fill(solid.alpha(t.opacity)).border(2.0, Color::WHITE).shadow(0.0, 2.0, Color::BLACK.alpha(0.45)).a11y_hidden();
        let rail = el().key("rail").size(PANEL, RAIL).radius(RAIL / 2.0).clip_rounded(RAIL / 2.0).a11y_hidden().child(checks(k, PANEL, RAIL)).child(el().absolute(0.0, 0.0).size(PANEL, RAIL).linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, solid.alpha(0.0)), (1.0, solid)]));
        let percent = (t.opacity * 100.0).round();
        let (stepped, limit, set, dragged, at) = (self.change(), self.change(), self.change(), self.change(), self.at.clone());
        let e = el().key("fade").role("slider").label("Opacity").range_value(f64::from(percent), 0.0, 100.0).range_step(1.0).a11y_value(format!("{percent}%")).size(PANEL, RAIL).radius(RAIL / 2.0).focusable(true);
        super::ring(e, k, k.geometry.focus_offset)
            .on_step(move |s: &mut S, n, tx| stepped(s, tx, &|t| t.fade(t.opacity + n as f32 / 100.0)))
            .on_step_limit(move |s: &mut S, end, tx| limit(s, tx, &|t| t.fade(if end { 1.0 } else { 0.0 })))
            .on_set_value(move |s: &mut S, v, tx| set(s, tx, &|t| t.fade(v as f32 / 100.0)))
            .on_drag(move |s: &mut S, d: &mut Drag, tx| {
                if d.phase == Phase::Down {
                    at(s).dragged_from = at(s).opacity;
                }
                // Escape puts back what it was.
                let to = if d.cancelled() { at(s).dragged_from } else { (d.x - RAIL / 2.0) / (d.w - RAIL).max(1.0) };
                dragged(s, tx, &|t| t.fade(to));
            })
            .child(rail)
            .child(knob)
    }

    /// The colour as it is, its code to type into, and its opacity.
    fn fields(&self, k: &Skin) -> El {
        let t = self.state;
        let (edit, typed, sent, left) = (self.at.clone(), self.change(), self.change(), self.change());
        let clear = self.opacity;
        let code = TextInput::new(&t.edit)
            .label("Color code")
            .placeholder("#RRGGBB")
            .text_style(mono(12.0, 400.0).lh(16.0))
            .height(28.0)
            .width(None)
            .invalid(t.refused)
            .on_edit(move |s: &mut S| &mut edit(s).edit)
            .on_change(move |s: &mut S, tx| {
                typed(s, tx, &|t| {
                    (t.typing, t.refused) = (true, false);
                    let words = t.edit.text.clone();
                    // The words stay as they are typed, the caret and the undo steps with them.
                    let edit = t.edit.clone();
                    if is_whole(&words) && t.take(&words, clear) {
                        (t.edit, t.typing) = (edit, true);
                    }
                });
            })
            .on_submit(move |s: &mut S, tx| {
                sent(s, tx, &|t| {
                    let words = t.edit.text.clone();
                    t.refused = !t.take(&words, clear);
                });
            })
            .on_focus_change(move |s: &mut S, focused, tx| {
                left(s, tx, &|t| {
                    let words = t.edit.text.clone();
                    if !focused && t.typing && !t.take(&words, clear) {
                        t.show();
                    }
                });
            });
        let percent = self.opacity.then(|| text(format!("{}%", (t.opacity * 100.0).round())).key("percent").w(36.0).font(figures(small(400.0))).color(k.c.text_weak).align(rune::Align::End).a11y_hidden());
        row().key("fields").w_full().gap(8.0).center_y().child(swatch(k, t, 28.0, (k.geometry.radius * 0.6).round())).child(col().grow(1.0).min_w(0.0).child(code.build(k))).children(percent)
    }

    fn choices(&self, k: &Skin) -> El {
        let now = self.state.value();
        let n = self.named.len();
        let dots = self.named.iter().enumerate().filter_map(|(i, (code, name))| {
            let (color, opacity) = read(code)?;
            let opacity = if self.opacity { opacity } else { 1.0 };
            let chosen = color.hex() == self.state.color.hex() && (!self.opacity || (opacity - self.state.opacity).abs() < 0.005);
            let (change, code, clear) = (self.change(), code.clone(), self.opacity);
            let e = el().key(format!("color{i}")).role("radio").label(name.clone()).help(name.clone()).size(20.0, 20.0).radius(10.0).fill(color.to_color().alpha(opacity)).border(1.0, k.c.text_strong.alpha(0.2)).position_in_set(i + 1, n).focusable(true).focus_selected(chosen).checked(chosen).press_scale(0.9);
            let e = if chosen { e.outline(2.0, 2.0, k.c.border_strong) } else { e };
            Some(super::ring(k.held(e), k, k.geometry.focus_offset).press_on_return().on_press_tx(move |s: &mut S, tx| {
                change(s, tx, &|t| {
                    t.take(&code, clear);
                });
            }))
        });
        row().key("named").role("radiogroup").label("Colors to choose from").description(now).focus_group().w_full().flex_wrap().gap(8.0).padding(2.0).children(dots)
    }
}

/// The panel's width, the opacity strip's height and its knob's.
const PANEL: f32 = 232.0;
const RAIL: f32 = 12.0;
const KNOB: f32 = 14.0;

/// The colour in a square of `side` points, over checks where it lets light through.
fn swatch(k: &Skin, t: &ColorPickerState, side: f32, radius: f32) -> El {
    let checks = (t.opacity < 1.0).then(|| checks(k, side, side));
    el().key("swatch").size(side, side).radius(radius).clip_rounded(radius).a11y_hidden().children(checks).child(el().absolute(0.0, 0.0).size(side, side).radius(radius).fill(t.color.to_color().alpha(t.opacity)).border(1.0, k.c.text_strong.alpha(0.2)))
}

/// The checks behind something that lets light through.
fn checks(k: &Skin, w: f32, h: f32) -> El {
    let (step, dark) = (4.0, k.c.text_weak.alpha(0.45));
    let mut shape = Shape::new();
    for y in 0..(h / step).ceil() as usize {
        for x in (y % 2..(w / step).ceil() as usize).step_by(2) {
            shape = shape.rounded_rect([x as f32 * step, y as f32 * step, step, step], 0.0, dark);
        }
    }
    rune::canvas(shape).key("checks").absolute(0.0, 0.0).size(w, h).a11y_hidden()
}

#[cfg(test)]
mod tests {
    use super::super::testing::{Window, skin, window};
    use super::*;
    use rune::{Cx, Key};

    struct Host {
        line: ColorPickerState,
        told: Vec<String>,
    }

    fn view(s: &Host, _: &mut Cx<Host>) -> El {
        let mut layer = Vec::new();
        let e = ColorPicker::new("line", "Line color", &s.line, |s: &mut Host| &mut s.line).opacity().named([("#e5484d", "Red"), ("#30a46c", "Green"), ("#0090ff80", "Glass blue")]).on_change(|s, v, _| s.told.push(v.into())).build(&skin(), &mut layer);
        rune_kit::root(row().child(e), layer)
    }

    fn open(color: &str) -> Window<Host> {
        let mut w = window(Host { line: ColorPickerState::new(color), told: Vec::new() }, view, |_, _, _| false);
        w.tab_to(&format!("Line color: {}", color.to_uppercase()));
        w.key(Key::Enter);
        w.wait(0.4);
        w
    }

    #[test]
    fn colours_are_read_in_every_usual_way() {
        let good = [("#0190fe", "#0190fe"), ("0190FE", "#0190fe"), ("#09f", "#0099ff"), ("#0190fecc", "#0190fecc"), ("#09f8", "#0099ff88"), ("rgb(1, 144, 254)", "#0190fe"), ("rgb(1 144 254 / 80%)", "#0190fecc"), ("rgba(1,144,254,.8)", "#0190fecc"), ("rgb(0% 100% 300)", "#00ffff")];
        for (typed, want) in good {
            assert_eq!(ColorPickerState::new(typed).value(), want, "{typed}");
        }
        for bad in ["", "#12", "#12345", "blue", "#ggg", "rgb(1,2)", "rgb(1,2,x)", "#é1234", "rgb(1,2,3,4,5)"] {
            assert!(read(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn the_keys_reach_the_square_the_opacity_and_the_names() {
        let mut w = open("#0190fe");
        assert_eq!(w.focused(), "Saturation and brightness");
        w.key(Key::Down);
        assert_eq!(w.rt.state.told.len(), 1, "the square changes the colour");
        w.tab_to("Opacity");
        w.key(Key::PageDown);
        w.key(Key::Left);
        assert!((w.rt.state.line.opacity - 0.89).abs() < 1e-4 && w.shows("89%"), "{}", w.rt.state.line.opacity);
        w.key(Key::End);
        assert_eq!(w.rt.state.line.opacity, 1.0);
        w.press("Glass blue");
        assert_eq!(w.rt.state.line.value(), "#0090ff80");
        w.key(Key::Left);
        assert_eq!((w.focused().as_str(), w.rt.state.line.value().as_str()), ("Green", "#30a46c"));
        w.key(Key::Escape);
        w.wait(0.4);
        assert!(!w.rt.state.line.is_open());
        assert_eq!(w.focused(), "Line color: #30A46C", "the focus goes back to the button");
    }

    #[test]
    fn a_typed_code_applies_once_whole_and_a_wrong_one_is_refused() {
        let mut w = open("#0190fe");
        w.tab_to("Color code");
        let typed = |w: &mut Window<Host>, words: &str| {
            w.rt.update(|s, _| s.line.edit.set_selection(0, 99));
            for c in words.chars() {
                w.key(Key::Text(c.to_string()));
            }
        };
        typed(&mut w, "#e54");
        assert!(w.rt.state.told.is_empty(), "three digits may become six");
        w.key(Key::Enter);
        assert_eq!((w.rt.state.line.value().as_str(), w.rt.state.line.edit.text.as_str()), ("#ee5544", "#EE5544"));
        typed(&mut w, "30a46c");
        assert_eq!(w.rt.state.line.value(), "#30a46c");
        typed(&mut w, "teal");
        w.key(Key::Enter);
        assert!(w.rt.state.line.refused);
        w.key(Key::Tab);
        w.wait(0.1);
        assert_eq!((w.rt.state.line.edit.text.as_str(), w.rt.state.line.refused), ("#30A46C", false), "leaving puts the colour back");
    }

    #[test]
    fn a_code_is_edited_where_the_caret_stands() {
        let mut w = open("#0190fe");
        w.tab_to("Color code");
        w.rt.update(|s, _| s.line.edit.set_caret(1));
        w.key(Key::Delete);
        w.key(Key::Text("f".into()));
        assert_eq!(w.rt.state.line.value(), "#f190fe");
        w.key(Key::Text("3".into()));
        assert_eq!(w.rt.state.line.edit.text, "#f3190FE");
    }
}
