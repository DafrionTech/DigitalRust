# DigitalRust certification

Reviews of 28 and 29 November 2026. Reviewed commit `0fff8db` (main after PR #28). The fixes of PR #30 then updated the rows they close, and [review-pr30.md](review-pr30.md) (PR #41) reviewed them; PR #42 closed what it found partly met. On 29 November 2026 the sheets for steps 2, 3, 5 and 7 and the client were re-reviewed again, each by a separate reviewer independent of the fixes, at `ee7188f`. Every reviewer ran the tests that serve as evidence, read the code for the "look" rows, and broke the code briefly to see whether the tests notice. No code was changed during the reviews.

**Status on 31 December 2026.** The verdicts below are still those of the reviews above. [An audit](#audit-at-438af68-31-december-2026) compared them with `438af68` and changed none. The [release evidence checklist](Release_evidence_checklist.md) lists the commands, their results and the open gaps.

Four kinds of evidence are kept apart here:

| Kind | What it is | What it can support |
|---|---|---|
| Official certification | The sheet Aphrodites publishes, for step 1 only | A step 1 claim, at the reviewed commit |
| Project-defined sheets | DigitalRust's own sheets for steps 2 to 7 and the client | A statement about DigitalRust's own reading of the rules |
| Prototype evidence | Tests with a mock twin host, the public example key, manifests lowered to level C, or two processes on one machine | That the mechanism works. Not a level |
| Cumulative certified level | C needs steps 1 and 2; T1, T2 and T3 also need every step before them | Today: none |

Aphrodites publishes an official sheet for step 1 only. The sheets for steps 2 to 7 are DigitalRust's own. They follow the step 1 format and its verdict rules:
- **Compliant:** every row is shown.
- **Not compliant:** at least one row fails.
- **Not certified:** nothing fails, and at least one row was not checked.

## Verdicts

| Sheet | Verdict | Failing rows | Not checked |
|---|---|---|---|
| [Step 1, Run](Step1_Run.md) | **Compliant** | none | none |
| [Step 2, Operate](Step2_Operate.md) | Not compliant | 2.10: the framework cannot describe a component's events, because no component declares the types it publishes | none |
| [Step 3, Identify](Step3_Identify.md) | Not compliant | 3.3: a build whose digest does not match its binding is refused, not warned about (reviewer's reading) | 3.2, generator half (G6) |
| [Step 4, Report](Step4_Report.md) | Not certified | none | 4.7; reviewer check 1 |
| [Step 5, Change a setting](Step5_Change_a_setting.md) | Not certified | none | 5.1, 5.2, 5.3 |
| [Step 6, Change a rule](Step6_Change_a_rule.md) | **Compliant** | none | none |
| [Step 7, Replace a component](Step7_Replace_a_component.md) | **Compliant** | none | none |
| [Dionysus UI Kit (client)](Dionysus_DUK.md), as reviewed in November | Not compliant | DUK-01 (`psm` not an accepted exception; notices not checked), DUK-06, DUK-11 (Yara not built); Dionysus 2.1, step 4 | DUK-03, DUK-10, DUK-12, DUK-14, DUK-15, step 3 |

**What DigitalRust may state.** DigitalRust has demonstrated step 1. Level C, the first certifiable level, needs step 2 as well, and step 2 fails on 2.10. So the cumulative certified level is **none**. The framework's `LEVEL` constant (`crates/digitalrust-runtime/src/components.rs`) says C. That is more than the evidence shows. Compliant sheets for steps 6 and 7 do not make T2 or T3: both need every earlier step.

## What closes each gap

These tables are as the reviews left them in November. [The audit](#audit-at-438af68-31-december-2026) says which rows the code has changed since.

### Needs code
| Gap | Rule | Work |
|---|---|---|
| No component declares the event types it publishes; the AsyncAPI document is a hand-written list | 2.10 | Declare event types with the component, warn on or refuse an undeclared type, build the document from the declarations, and test it against them |
| A dispatcher without `.events(...)` publishes events with an empty source; the receiver refuses them and `relay_every` resends them forever without a warning | 2.9, 2.10 | Require a source, and treat a 4xx answer as a permanent refusal that is reported |
| The acknowledgement failure paths (500 from `POST /events`, a non-2xx answer to `CloudEventsHttp`) are untested | 2.10 | Tests for both |
| `Callers` accepts an empty token, and a duplicate token silently goes to the last caller | 3.5 | Refuse both when configuring |
| The build digest test passes when `build_digest()` digests the wrong file | 3.4 | Compare with the digest of `current_exe` |
| `ChangeFile`'s atomic write is untested; a failed directory sync is dropped | 5.4 | A test that breaks the write, and report a failed sync |
| The generated `update_` advertises an owned child's fields even when its role is not navigable; clearing a typed poster file name sends `""` | Dionysus 2.6 | Leave non-navigable roles out of the schema; send nothing for a cleared field |
| Client: Editor sees no change on a restricted server until a call is allowed | DUK-06, Dionysus 2.1 | A server answer that says which operations a caller may perform (Aphrodites 2.13). Dionysus has not specified its shape |
| Client: Yara; unmapped tokens | DUK-11 | Build Yara; map fonts, elevation and glow |
| No client event wire over HTTP; Filmology publishes no events | Dionysus 4.1 | An event wire for clients and Filmology events. The specification has not chosen the wire |
| Traces to a collector | 4.7 | The telemetry component, or the owner's reading that 4.7 only forbids traces in the twin |
| No generator | DUK-03, DUK-15, check 3.a | The generator gate (implementation spec §6) |
| No GPUI renderer | DUK-14 | DUK Phase 7 |

### Needs the twin host's owners or an open decision
| Gap | Rule | Needed |
|---|---|---|
| T1 has run only against a mock whose routes DigitalRust proposed | 4 check 1 | The existing twin host's routes, a per-source credential, the four indicators, and a run against it |
| The proof is the example HMAC with a public key | 5.2, 5.3 | Open decision 1: the twin host's signature and how a component trusts its key |
| The proposer is not the approver | 5.1 | A rule of the twin. A component can't see the proposer |

### Needs a person or a device
- A screen-reader run with Orca, NVDA or Narrator, VoiceOver and TalkBack (DUK-10; Phase 0 condition 1).
- A design review of the screenshots and the gallery (DUK-11).
- Windowed frame rate on real hardware, including Raspberry Pi and Android (DUK-12).
- Windows and Android builds (Phase 0 condition 2), and a capture on a second GPU (DUK-13).
- Filing the AT-SPI issue upstream with Rune (Phase 0 condition 4).

### Needs an owner decision, from the independent review
| Question | Rule | Options |
|---|---|---|
| A build whose digest does not match its binding is refused at install; 3.3 asks for a warning and running unbound | 3.2, 3.3 | Keep the refusal and read 3.3 as allowing it, or warn and run unbound |
| `psm` (through `stacker`, from Rune's text layout) assembles its stack switcher, which §1 of the DUK specification does not list as an exception | DUK-01 | Accept it in writing, or remove the dependency |
| MIT and Apache notices of the client's dependencies are counted, not checked | DUK-01 | A notices file checked in CI |

## Gaps that do not change a verdict
- **Step 1:** two short runs are tested as equivalents, not word for word: the second poster on M2, and the missing director through the service.
- **Step 6:** each authentic rule change leaks a few hundred bytes. The rule snapshot is taken when the rules run, not when the request arrives.
- **Steps 4 to 7:** no shipped host wires the change engine, period closing or report relay. Today only tests do.
- **Step 2:** no shipped host sends events to another machine, so none runs `relay_every` yet. `POST /events` takes any sender; serve it on a trusted network only.
- **Step 5:** after a restart, the version an L3 replacement left running is not kept, and a resent L3 package answers `applied` from its first outcome.
- **Step 7:** `remove` then `install_with` is not a replacement and skips its checks; a panic while the new build starts is not caught.

## Audit at `438af68`, 31 December 2026

An AI agent made this audit for [#38](https://github.com/DafrionTech/DigitalRust/issues/38). It is not an independent human certification. It ran the CI commands again, looked up every test the step sheets cite (all present and passing; three names are scenario functions that those tests call), and read the code behind the open rows. It repeated no break-the-code experiment, ran no real collector or twin host, and used one machine. **It changes no verdict.** A row marked "addressed" needs a reviewer to judge it again.

| Row | In the code at `438af68` | State |
|---|---|---|
| 2.10, event types | `Dispatcher::with_event_types` declares them, an undeclared or mismatched event rolls the request back, and `/asyncapi.json` is built from the declarations (`between_machines.rs::the_event_description_is_served`). It is optional: without it any type is published. No reference component declares events, and the router for installed components serves no AsyncAPI | Partly addressed, still fails |
| 2.9, 2.10, empty source resent forever | A 4xx answer other than 401, 403, 408 and 429 is final and warned about (`remote.rs::an_event_refused_for_good_is_acknowledged_with_a_warning_and_others_are_resent`). Such an event is dropped with a warning | Addressed |
| 2.10, acknowledgement failure paths | The sender's side is tested. The 500 answer from `POST /events` is not | Partly addressed |
| 2.14, absent component on a live peer | `HttpNetwork` expects 404 without a body, but `digitalrust-axum` answers an absent component with 404 and an `unknown_operation` body. A throwaway test against the real adapter got that refusal. By reading, the caller then gets a plain failure, not `holder_unavailable`. It is never "not found", so the rule holds. The mock in `digitalrust-host/tests/remote.rs` differs from the real adapter | New finding, no issue yet |
| 3.3, mismatched build | `assembly::install` still refuses it | Open, owner decision |
| 3.4, build digest test | Still compares `build_digest()` with itself | Open |
| 3.5, empty and duplicate tokens | `Callers::with` still accepts both | Open |
| 4.7, traces to a collector | Built (`digitalrust-host::telemetry`). The collector test is ignored by default and was not run here; its record is [ADR-004's](ADR-004-standards-evidence.md) | Addressed, not verified here |
| 4 check 1; 5.1 to 5.3 | Still a mock twin host and the public example key | Open, [#32](https://github.com/DafrionTech/DigitalRust/issues/32), [#33](https://github.com/DafrionTech/DigitalRust/issues/33) |
| 5.4, `ChangeFile` | Now one appended line per change. A torn line and a failed directory sync are handled, and the torn line is tested | Addressed; the sheet describes the older file |
| 7, supervised process | Replacement still runs in process | Open, [#34](https://github.com/DafrionTech/DigitalRust/issues/34) |
| DUK-06, Dionysus 2.1 and 4.1 | The server answers what a caller may do and streams changes; the client uses both ([ADR-035](../adr/ADR-035-client-permissions-updates-and-undo.md)) | Addressed, not judged; see the [client sheet](Dionysus_DUK.md) |
| Dionysus 2.6, owned child's fields | `update_` still offers the fields of a child whose role is not navigable | Open |
| Generator rows (3.2, DUK-03, DUK-15, 3.a) | No generator in this repository | Open, [#31](https://github.com/DafrionTech/DigitalRust/issues/31) |

**The pinned Aphrodites copy has drifted.** `Aphrodites_3_Reference_Customer_Inquiry.md` no longer matches its hash in `BLOBS`: `deeaac0` (2 December) added implementation notes to it. The other 22 files match. The specification, the Filmology reference and the step 1 sheet are among them, so step 1 is unaffected. Steps 4 to 7 use the Customer Inquiry reference. Restore the file, or pin a newer revision ([#22](https://github.com/DafrionTech/DigitalRust/issues/22)).

**Archgraph.** No policy, pin or CI job exists in this repository (ADR-016, [#22](https://github.com/DafrionTech/DigitalRust/issues/22)).
