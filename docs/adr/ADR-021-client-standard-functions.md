# ADR-021: Every Dionysus client carries standard functions; the first is Settings

- **ID:** ADR-021
- **Date:** 2026-12-01
- **Last reviewed revision:** `8ba4fc6`, branch `feat/dionysus-generated-client` (uncommitted work)
- **Owner/approver:** maintainer (approval pending)
- **Decision status:** Proposed
- **Implementation status:** Partial (see Acceptance)
- **Related:** ADR-001 (frozen infrastructure here, generation in Dafrion), ADR-019 (described client), ADR-020 (shell and theme model); Aphrodites 3 §5 (frozen spots and hot spots) and rule G2; DUK §3, §4, §5, §7; issue [#36](https://github.com/FreeTAKTeam/DigitalRust/issues/36)

## Problem and constraints

The owner's requirement: a generated client is a complete application. Besides the screens derived
from the model it always has the standard functions every client has, whatever the model, starting
with configuring the application: changing the theme among the built-in ones. These are frozen
spots in the sense of Aphrodites §5: the framework supplies them, the application only says which
it carries.

The theme could only be chosen by command-line flag (`--duk-theme`, `--appearance`, `--dense`) and
was forgotten at exit. Constraints: no new dependency, no wire or controller change, the look stays
out of the controllers (ADR-020: `app.rs` never sees it, `render.rs` never branches on a theme),
the hand-written Filmology client behaves as before apart from the new entry.

## Options considered

1. **Leave it to each application.** Every generated client would need its own settings code,
   against G2 (generated and hand-written code apart) and ADR-001.
2. **A cartridge-generated settings page.** The generator would emit Rune code per application:
   the same code in every output, renderer knowledge in the cartridge.
3. **A frozen spot of the client framework, switched on by the description (chosen).**
   `dionysus-ui-rune` draws and stores it; `AppDescription::standard` says which standard
   functions the application carries; the generated skeleton spells them out.

For the settings file: a format of an existing dependency (none of the client's direct dependencies
reads TOML or JSON for configuration) or three `key = "value"` lines read and written by hand
(chosen: a subset of TOML, no dependency). For its place: the platform's configuration directory,
by component, as other desktop applications do.

## Decision

- `description::Standard { settings: bool }`, `Standard::ALL`, `Default` is `ALL`.
  `AppDescription::standard`; `AppDescription::crud` and the Filmology description set `ALL`.
  Turning a function off is an explicit hand-written choice.
- `settings.rs` (no renderer): `Saved`, `Settings`, `Choice`, `file`, `parse`, `text`, `load`,
  `save` (temporary file, flush, rename), `look`, `start`, `apply`. File:
  `<base>/dionysus/<component>/settings.toml`, base `--config-dir`, else `$XDG_CONFIG_HOME`, else
  `$HOME/.config`, else `%APPDATA%`; a component that is not a plain name gets no file. Keys
  `theme`, `appearance`, `density`; later keys are ignored; anything else is an error.
- Precedence, per setting: a flag for that run (not written back), else the saved choice, else the
  application's default theme (`Options::default_theme`, else Dafrion), dark, comfortable. A choice
  on the page records that one setting and writes the file. A missing file is no choice; an
  unreadable or malformed one means the defaults and a one-line notice on the page; a failed write
  says so on the page, and the choice still applies for the run.
- `Options` gains `config_dir: Option<PathBuf>` (`--config-dir`) and `default_theme:
  Option<ThemeId>`; `ThemeId` and `Standard` are re-exported.
- Shell: a Settings entry at the foot of the sidebar (inside the Main navigation, after Model,
  behind a rule) opens the page over the current view; the breadcrumb is Back / Settings; any
  sidebar entry closes it. `settings_page.rs` draws the page (apart from `render.rs`, which still
  never names a theme): Appearance with the theme as a radio group of every `THEMES` entry, each
  with a miniature in its own colours, light or dark where the theme has both, comfortable or
  dense. Choosing applies to the whole window at once (`Ui::look`; the controllers never see it).
- A description with no entity type starts on the model diagram instead of panicking, so a
  model with nothing to show still runs its skeleton.

## Consequences, risks, compatibility

- Every shell screenshot gains the entry: 27 references re-blessed, two added; galleries unchanged.
- Tab order: Settings comes after Model, before the page. `evidence/keyboard*.json` were already
  out of step with the ADR-020 shell and are not updated.
- Two clients of the same component share one settings file (the hand-written and the generated
  Filmology client both use `filmology`).
- A generated skeleton that spells out every `Standard` member stops compiling when a member is
  added: deliberate, a new standard function needs a new cartridge version.
- Not built: TypeNav's View menu; reduced motion and energy saving on the page (flags only).

## Physical components and boundaries

`clients/dionysus-ui-rune`: `src/description.rs` (`Standard`), `src/settings.rs`,
`src/settings_page.rs`, `src/render.rs` (entry, breadcrumb, `Ui::settings`, `Ui::choose`),
`src/lib.rs` (`Options`, start-up, scenes `settings` and `settings-yara`), `src/app.rs` (empty
description). No new crate or dependency. Dafrion's `dionysus` cartridge 0.2.0 generates the
skeleton that uses it (outside this repository).

## Acceptance and evidence

Local `cargo test` in `clients/dionysus-ui-rune`: `settings::tests::*`,
`the_settings_page_offers_every_theme_of_the_theme_crate`,
`a_chosen_theme_applies_at_once_and_survives_a_restart`,
`settings_are_reached_and_chosen_by_keyboard`,
`the_shell_keeps_its_standard_functions_whatever_the_model`, `tests/visual.rs` with
`dafrion-dark-settings` and `yara-dark-settings`. A generated Filmology client against its
generated server: Dafrion `ci-evidence/issue-315-2026-12-01/dionysus-client-run/skeleton-settings/`
(outside this repository, not certification evidence). Not verified: screen reader, design review,
Windows and macOS configuration directories.

## Change history

- 2026-12-01: Proposed with its first implementation.
