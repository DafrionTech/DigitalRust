//! Buttons, choices and fields.

mod buttons;
mod choices;
mod codes;
mod fields;
mod finders;
mod pickers;

use super::Item;
use rune::Tx;

pub const ITEMS: &[Item] = &[
    Item { slug: "button", name: "Button", draw: buttons::button },
    Item { slug: "icon-button", name: "Icon button", draw: buttons::icon_button },
    Item { slug: "checkbox", name: "Checkbox", draw: choices::checkbox },
    Item { slug: "switch", name: "Switch", draw: choices::switch },
    Item { slug: "segmented-control", name: "Segmented control", draw: choices::segmented_control },
    Item { slug: "toggle-group", name: "Toggle group", draw: choices::toggle_group },
    Item { slug: "form-field", name: "Form field", draw: fields::form_field },
    Item { slug: "text-field", name: "Text field", draw: fields::text_field },
    Item { slug: "text-area", name: "Text area", draw: fields::text_area },
    Item { slug: "number-input", name: "Number input", draw: fields::number_input },
    Item { slug: "otp-input", name: "One-time code input", draw: codes::otp_input },
    Item { slug: "tag-input", name: "Tag input", draw: codes::tag_input },
    Item { slug: "select", name: "Select", draw: pickers::select },
    Item { slug: "date-picker", name: "Date picker", draw: pickers::date_picker },
    Item { slug: "time-picker", name: "Time picker", draw: pickers::time_picker },
    Item { slug: "date-time-picker", name: "Date and time picker", draw: finders::date_time_picker },
    Item { slug: "multi-select", name: "Multi select", draw: finders::multi_select },
    Item { slug: "search-field", name: "Search field", draw: finders::search_field },
    Item { slug: "filter-bar", name: "Filter bar", draw: finders::filter_bar },
    Item { slug: "rich-text", name: "Rich text", draw: finders::rich },
    Item { slug: "color-picker", name: "Color picker", draw: pickers::color_picker },
];

#[derive(Default)]
pub struct Demo {
    buttons: buttons::Demo,
    choices: choices::Demo,
    codes: codes::Demo,
    fields: fields::Demo,
    finders: finders::Demo,
    pickers: pickers::Demo,
}

impl Demo {
    pub fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        self.buttons.poll(now, tx) | self.codes.poll(now, tx) | self.fields.poll(now, tx) | self.finders.poll(now, tx)
    }
}
