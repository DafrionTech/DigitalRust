# Components after affectUI

`dionysus_ui_rune::components` rebuilds the free items of [affectUI](https://github.com/flohoeller/affectui)
(React, MIT, Copyright (c) 2026 Florian Höller, adfects) as native Rune widgets, read at revision
`c4ca5e1f`. The notice is in `src/components/AFFECTUI-LICENSE`. The decision is
[ADR-033](../../docs/adr/ADR-033-affectui-components.md), proposed.

- **What follows the original:** what an item shows, its states, keys, timings and icon drawings.
- **What comes from Dionysus:** colours, radii and type, through `Skin` from `dionysus-theme`, so every
  item is drawn in every theme.
- **What is not brought over:** third-party logos and brand names (invented names and plain glyphs
  instead), the sample copy, and affectUI's Pro items, which are not in its public repository.

Most affectUI items have two looks. `Style::Clean`, one card, is the default; `Style::Tray` is its
"classic" look. Where the two differ only in colour there is one look.

See them live with `cargo run --bin dionysus-components-gallery`; pictures of every item are in
`evidence/components/`. How a component is held by a host is in the module's documentation.

## Built (29 of 75)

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

For every item: controls keep one size, where the original makes them larger for touch.

## Next (46 of 75)

| Group | Items |
|---|---|
| Display and overlays (22) | Avatar, Badge, Breadcrumb, Card, Code Block, Context Menu, Dialog, Dropdown Menu, Empty State, Filter Menu, Hover Card, Kbd, Pagination, Popover, Profile Menu, Resizable, Scroll Area, Separator, Skeleton, Spinner, Tooltip, Tree View |
| Blocks, motion and illustrations (24) | Logo Marquee, Testimonial Wall, Grid Background, Number Ticker, Shimmer Loader, Text Reveal, Agent Team, Cover Flow, Empty Calendar, Enrichment Orbit, Frost Cloud, Ghosted Chat, Glow Cloud, Integration Beam, Integration Grid, Layer Stack, Lead Sourcing, Logo Cluster, Model Orbit, Model Wheel, Region DACH, Side Folder, Tab Overload, Team Invite |

Where rune-kit already has the control, the component is a thin layer over it or only a page in the
gallery; nothing rune-kit does is written twice.
