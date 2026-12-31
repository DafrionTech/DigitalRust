//! Whether every control answers a press while it is still held: its colour changes within a tenth of
//! a second, also where nothing moves. The gallery's test and the client's own (`src/tests.rs`)
//! both use it.

use rune::Runtime;

/// What a person presses. Text fields and sliders show the press in another way. The rows of rune-kit's
/// `Tree` and the elements of a drawn diagram are not here: they take a selection when the press ends
/// and nothing before. Nor are the rows of its `PopupList`, the command palette's: they are lit
/// under the pointer, and have no way to show the press.
const PRESSED: &[&str] = &["button", "link", "checkbox", "switch", "radio", "tab", "option", "menuitem", "menuitemcheckbox", "menuitemradio"];

/// The named controls in the window that look the same a tenth of a second into a press, by role and name.
/// `rt` has drawn its first frame. No press is let go over its control, so nothing is done.
pub fn silent<S: 'static>(rt: &mut Runtime<S>) -> Vec<String> {
    // What an element learns from its first layout moves others.
    for _ in 0..3 {
        rt.frame(1.0);
    }
    let off: Vec<String> = rt.accessibility_tree().nodes.iter().filter(|(_, n)| n.is_disabled()).filter_map(|(_, n)| n.label().map(str::to_owned)).collect();
    let all = rt.elements();
    let size = |r: [f32; 4]| r[2] > 4.0 && r[3] > 4.0;
    let found = all.iter().filter(|e| PRESSED.contains(&e.role) && !e.exiting && !e.inert && size(e.visible) && !e.path.contains("/diagram/") && !e.path.contains("-list-option-") && e.label.as_ref().is_some_and(|l| !off.contains(l)));
    let found: Vec<(String, String, [f32; 4])> = found.map(|e| (e.path.clone(), format!("{} {}", e.role, e.label.as_deref().unwrap_or_default()), e.visible)).collect();
    let mut silent = Vec::new();
    for (path, name, [x, y, w, h]) in found {
        rt.pointer_move(x + w / 2.0, y + h / 2.0);
        rt.frame(0.0);
        rt.pointer_down(x + w / 2.0, y + h / 2.0);
        // A tenth of a second as a window draws it.
        for _ in 0..6 {
            rt.frame(1.0 / 60.0);
        }
        // The colour is on its way by then, at least a third of it: a control that also rebuilds the
        // view as it takes the focus starts one frame later. A control inside it may be what was hit.
        if !rt.elements().iter().any(|e| e.path.starts_with(&path) && e.press > 1.0 / 3.0) {
            silent.push(name);
        }
        rt.pointer_move(-50.0, -50.0);
        rt.pointer_up(-50.0, -50.0);
        rt.frame(1.0);
    }
    silent
}
