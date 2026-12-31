# Components

`dionysus_ui_rune::components` rebuilds the free items of [affectUI](https://github.com/flohoeller/affectui)
(React, MIT, Copyright (c) 2026 Florian Höller, adfects) as native Rune widgets, read at revision
`c4ca5e1f`. The notice is in `src/components/AFFECTUI-LICENSE`. The decision is
[ADR-033](../../docs/adr/ADR-033-affectui-components.md), adopted.

The components that are Dionysus's own are at the [end](#not-from-affectui).

- **What follows the original:** what an item shows, its states, keys, timings and icon drawings.
- **What comes from Dionysus:** colours, radii and type, through `Skin` from `dionysus-theme`, so every
  item is drawn in every theme.
- **What is not brought over:** third-party logos and brand names (invented names and plain glyphs
  instead), the sample copy, and affectUI's Pro items, which are not in its public repository.

Most affectUI items have two looks. `Style::Clean`, one card, is the default; `Style::Tray` is its
"classic" look. Where the two differ only in colour there is one look.

See them live with `cargo run --bin dionysus-components-gallery`; pictures of every item are in
`evidence/components/`. How a component is held by a host is in the module's documentation.

## The items

All 75 are built.

### Agent, reports and conversation

| affectUI item | Here | Built on | What differs, and why |
|---|---|---|---|
| Tool Call Card | `tool_call`: `ToolCallCard`, `ToolCallGroup` | own; colours JSON and shell with `colorizer`, as rune-kit's highlighter is a feature this client leaves off | |
| Thinking Loader | `thinking::ThinkingLoader` | own, `shimmer` | |
| Decision Inbox | `decision_inbox::DecisionInbox` | own | |
| Change Summary | `change_summary::ChangeSummary` | own | |
| Progress Tracker | `progress_tracker::ProgressTracker` | rune-kit's progress bar and rolling text | Rows rise and fade in, without the original's blur |
| Tips Panel | `tips_panel::TipsPanel` | own | |
| Smart Recommendation | `recommendation::SmartRecommendation` | rune-kit's menu | The reason is plain text, with no bold words in it |
| Notification Stack | `notification_stack::NotificationStack` | own; line art drawn on Rune's canvas | A leaving notice fades and moves without shrinking; the line art fades to one side, not radially |
| Message Actions | `message_actions::MessageActions` | rune-kit's text input and rolling text | Thumbs redrawn, because the original's come from a separately licensed icon set |
| Reaction Bar | `reaction_bar::ReactionBar` | rune-kit's rolling text | |
| Rating | `rating::{StarRating, ThumbRating}` | own | Stars and thumbs redrawn for the same reason; arrow keys do not turn round in right-to-left text |
| Comment Thread | `comment_thread::CommentThread` | rune-kit's text input | An assistant's first reply appears with the others, not after them |
| Email Draft | `email_draft::EmailDraft` | rune-kit's text area and popover | |

#

#

### Controls

| affectUI item | Here | Built on | What differs, and why |
|---|---|---|---|
| Button | `button::Button` | rune-kit's button | |
| Checkbox | `checkbox::Checkbox` | rune-kit's checkbox | |
| Color Picker | `color_picker::ColorPicker` | rune-kit's colour picker and text input | |
| Date Picker | `date_picker::DatePicker` | own calendar in rune-kit's popover; the client's own date fields now move by its keys | Dates read as "Thu 14 Jan 2027"; no formats for other languages |
| Form Field | `form_field::FormField` | own | |
| Icon Button | `icon_button::IconButton` | rune-kit's icon button | |
| Number Input | `number_input::NumberInput` | rune-kit's number field | The number does not roll as it changes; a held button tells the host when it is let go, not at each step |
| OTP Input | `otp_input::OtpInput` | own | |
| Segmented Control | `segmented_control::SegmentedControl` | own | A dragged choice is taken on release, not on the way |
| Select | `select::Select` | rune-kit's select and list | The highlight jumps from row to row instead of gliding |
| Switch | `switch::Switch` | rune-kit's switch | The thumb does not stretch while pressed |
| Tag Input | `tag_input::TagInput` | own | |
| Text Area | `text_area::TextArea` | rune-kit's text area | Text cut at a limit on paste cannot be undone |
| Text Field | `text_field::TextField` | rune-kit's text input | A revealed password appears without a blur |
| Time Picker | `time_picker::TimePicker` | rune-kit's list and text input | 24 or 12 hours as the host says, not from the language |
| Toggle Group | `toggle_group::ToggleGroup` | own | |

### Display and overlays

| affectUI item | Here | Built on | What differs, and why |
|---|---|---|---|
| Avatar | `avatar::{Avatar, AvatarGroup}` | own | |
| Badge | `badge::Badge` | own | |
| Breadcrumb | `breadcrumb::Breadcrumb` | own, `menu` for the folded part | |
| Card | `card::Card` | own | |
| Code Block | `code_block::CodeBlock` | `colorizer`, rune-kit's scroll bar | Colours Rust, TypeScript, JavaScript, Python, JSON and shell; other languages are plain |
| Context Menu | `menu::ActionMenu::context` | rune-kit's menu | No long press; the highlight does not glide |
| Dialog | `dialog::Dialog` | own, on Rune's modal layer | A confirm button that works turns its spinner after a second, not at once |
| Dropdown Menu | `menu::ActionMenu::dropdown` | rune-kit's menu | A dangerous row has no red highlight; one of several choices shows a tick, not a dot |
| Empty State | `empty_state::EmptyState` | own | |
| Filter Menu | `filter_menu::FilterMenu` | rune-kit's checkbox | |
| Hover Card | `hover_card::HoverCard` | rune-kit's hover card | A pointer that crosses other parts on its way to the card may close it |
| Kbd | `kbd::Kbd` | own | |
| Pagination | `pagination::Pagination` | own, `menu` for the page size | |
| Popover | `popover::Popover` | rune-kit's popover surface | |
| Profile Menu | `profile_menu::ProfileMenu` | own, `avatar` and `badge` | |
| Resizable | `resizable::Resizable` | own | |
| Scroll Area | gallery page only | rune-kit's scroll bar and Rune's scrolling do all of it | |
| Separator | `separator::Separator` | own | |
| Skeleton | `skeleton::Skeleton` | own | |
| Spinner | gallery page only | `components::spinner`, which the other items use | |
| Tooltip | `tooltip::tooltip_look` | a look for Rune's own tooltips | |
| Tree View | `tree_view::TreeView` | rune-kit's tree | No disabled rows |

### Blocks, motion and illustrations

| affectUI item | Here | Built on | What differs, and why |
|---|---|---|---|
| Logo Marquee | `blocks::LogoMarquee` | own | Marks and names from the host, no image files |
| Testimonial Wall | `blocks::TestimonialWall` | own, `avatar` and `card` | |
| Grid Background | `motion::GridBackground` | own | The host names the ground's colour, as Rune cannot fade by a mask |
| Number Ticker | `motion::NumberTicker` | rune-kit's rolling text | A digit rolls to its new value once, not through those between |
| Shimmer Loader | `motion::ShimmerLoader` | own | |
| Text Reveal | `motion::TextReveal` | own | Letter by letter comes without the blur |
| Agent Team | `illustrations::AgentTeam` | own, `avatar` | Product logos became marks the host names |
| Cover Flow | `illustrations::CoverFlow` | own | Rune has no 3D: drawn covers are projected, a picture is only narrowed; no click sound |
| Empty Calendar | `illustrations::EmptyCalendar` | own, `skeleton` | Bars have the passing light of a skeleton instead of a pulse |
| Enrichment Orbit | `illustrations::EnrichmentOrbit` | own | |
| Frost Cloud | `illustrations::FrostCloud` | own | The outline is computed, as Rune has no filters |
| Ghosted Chat | `illustrations::GhostedChat` | own | A drawn thumb for the emoji; bubbles come without a blur |
| Glow Cloud | `illustrations::GlowCloud` | own | As Frost Cloud |
| Integration Beam | `illustrations::IntegrationBeam` | own | Turning to its narrow layout, it jumps instead of moving there |
| Integration Grid | `illustrations::IntegrationGrid` | own | A mark under the pointer does not grow |
| Layer Stack | `illustrations::LayerStack` | own | |
| Lead Sourcing | `illustrations::LeadSourcing` | own | Corner tiles fade from two sides |
| Logo Cluster | `illustrations::LogoCluster` | own | Plays when it is built, not when it scrolls into view |
| Model Orbit | `illustrations::ModelOrbit` | own | Tiles lie flat, the marks on them stand |
| Model Wheel | `illustrations::ModelWheel` | own | Rows shrink and fade instead of bending away |
| Region DACH | `illustrations::RegionDach` | own, `menu` | Outlines from Natural Earth, public domain. The China and India maps are left out, because the original draws their shared border from two sources that disagree; a host can add any map |
| Side Folder | `illustrations::SideFolder` | own | The frosted front does not blur at its slanted notch |
| Tab Overload | `illustrations::TabOverload` | own, `skeleton` | |
| Team Invite | `illustrations::TeamInvite` | own, `avatar` | |

For every item: controls keep one size, where the original makes them larger for touch.

Where rune-kit already has the control, the component is a thin layer over it or only a page in the
gallery; nothing rune-kit does is written twice.

## Not from affectUI

Two items and a rule for every button, decided in
[ADR-034](../../docs/adr/ADR-034-immediate-feedback.md), adopted. They are in the same gallery.

| Item | Here | Built on | What it does |
|---|---|---|---|
| Toast | `toast::{Toast, Toasts}` | rune-kit's toast stack | Says what was done, with Undo for 5 seconds by button or ⌘Z (Ctrl Z); the time stands still under the pointer or the focus; a failure stays until it is closed |
| Command palette | `command_palette::CommandPalette` | rune-kit's list, text input and search | ⌘K or Ctrl K finds the pages and actions the host allows, shows each one's keys and makes them work, and asks before what cannot be undone |
| Working button | `busy::Busy`, `Button::works` | `button` | Takes one press until its work has ended, turns a spinner after a second, can be pressed again after a failure |

**Delete with undo.** The toast keeps no data. The host hides the item and marks it deleted, removes
the mark on Undo, does nothing when the toast goes, and erases what has been marked for 30 days. So an
undo brings back the attachments too. A DigitalRust server does this for a type switched over with
`Controller::undoable_delete` (ADR-035), and the client's own screens use it. `toast.rs` says it step by step.

**Pressed.** Every control changes colour while it is held. One that shows the pointer in a way of its
own takes `Skin::held`. The gallery's test presses all of them; rune-kit's tree rows and the elements
of a drawn diagram are left out, because they change when the press ends, and so are the palette's rows,
which have no way to show it.

## The rest of the catalogue

What the UI kit's specification (§3) lists and affectUI has not, decided in
[ADR-038](../../docs/adr/ADR-038-catalogue-controls.md), proposed. They are in the same gallery.

| Item | Here | Built on | What it does |
|---|---|---|---|
| Accordion | `accordion::Accordion` | `fold` | Sections that fold, any number or one at a time; arrow keys go from heading to heading |
| Tabs | `tabs::Tabs` | `segmented_control` | Shows one of several pages; only that one is built |
| Search field | `search_field::SearchField` | `text_field` | Says what to look for once typing pauses, or at once on Return; says how many were found |
| Filter bar | `filter_bar::FilterBar` | `search_field`, `multi_select` | A search and up to a few filters over a list, with how many are left and one Clear |
| Multi select | `multi_select::MultiSelect` | `popover` | Several of a list, as a form field or a small button; a field to find in it from nine options on; a largest number |
| Date and time picker | `date_time_picker::DateTimePicker` | `date_picker`, `time_picker` | A day and a time as one value, with an earliest and a latest to the minute and words for whose clock it is |
| Rich text | `rich_text::{RichText, RichTextEditor}` | Rune's rich text editing | Shows and edits formatted text. The value is a text with simple HTML; `rich_text::plain` gives its words |
| Virtual list | `virtual_list::VirtualList` | Rune's virtual rows | Builds the rows in sight and asks for more near the end. Give it a height, and a `version` for thousands of rows |
| Entity card | `entity_card::EntityCard` | `card` | A record with its name, type and at most four facts, chosen from the application description |
| Entity tree | `entity_tree::EntityTree` | `tree_view` | Records by the one they belong to; one whose parent is missing, or a ring of parents, stays visible |
| Dock area | `dock_area::DockArea` | own | Panels a person arranges: tabs, side by side, floating, filling the area. By drag, or by the menu of each group |

DUK's Switch and NumericField are `switch` and `number_input` above, and FilterBar's single filter is `filter_menu`.
