# DigitalRust certification, 28 November 2026

Reviewed commit `0fff8db` (main after PR #28). The fixes of PR #30 then updated the rows they close, and [review-pr30.md](review-pr30.md) (PR #41) reviewed them; PR #42 closed what it found partly met. On 29 November 2026 the sheets for steps 2, 3, 5 and 7 and the client were re-reviewed again, each by a separate reviewer independent of the fixes, at `ee7188f`. Every reviewer ran the tests that serve as evidence, read the code for the "look" rows, and broke the code briefly to see whether the tests notice. No code was changed during the reviews.

**Status on 19 December 2026.** The verdicts below are still those of the reviews above. Later changes touch some of the open rows, for example the relay's handling of 4xx answers and the senders' bearer tokens (`f54b3e5`, 7 December), but no one has reviewed them against the sheets. Read each verdict as of its reviewed commit until the independent review that [#38](https://github.com/DafrionTech/DigitalRust/issues/38) asks for.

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
| [Dionysus UI Kit (client)](Dionysus_DUK.md) | Not compliant | DUK-01 (`psm` not an accepted exception; notices not checked), DUK-06, DUK-11 (Yara not built); Dionysus 2.1, step 4 | DUK-03, DUK-10, DUK-12, DUK-14, DUK-15, step 3 |

**What DigitalRust may state.** DigitalRust has demonstrated step 1. Level C, the first certifiable level, needs step 2 as well, and step 2 fails on 2.10. The framework's `LEVEL` constant (`crates/digitalrust-runtime/src/components.rs`) says C. That is more than the evidence shows; closing 2.10 makes it true.

## What closes each gap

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
