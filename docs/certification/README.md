# DigitalRust certification, 28 November 2026

Reviewed commit `0fff8db` (main after PR #28). Each sheet was filled in by a separate reviewer. The reviewer ran the tests that serve as evidence and read the code for the "look" rows. No code was changed during the review.

Aphrodites publishes an official sheet for step 1 only. The sheets for steps 2 to 7 are DigitalRust's own. They follow the step 1 format and its verdict rules:
- **Compliant:** every row is shown.
- **Not compliant:** at least one row fails.
- **Not certified:** nothing fails, and at least one row was not checked.

## Verdicts

| Sheet | Verdict | Failing rows | Not checked |
|---|---|---|---|
| [Step 1, Run](Step1_Run.md) | **Compliant** | none | none |
| [Step 2, Operate](Step2_Operate.md) | Not compliant | 2.5, 2.9, reviewer check 5 | 2.10 |
| [Step 3, Identify](Step3_Identify.md) | Not compliant | 3.2; 3.5 (reviewer's reading, see below) | none |
| [Step 4, Report](Step4_Report.md) | Not certified | none | 4.7; reviewer check 1 |
| [Step 5, Change a setting](Step5_Change_a_setting.md) | Not compliant | 5.4 | 5.1, 5.2, 5.3, 5.6 |
| [Step 6, Change a rule](Step6_Change_a_rule.md) | **Compliant** | none | none |
| [Step 7, Replace a component](Step7_Replace_a_component.md) | Not compliant | 7.2 | reviewer checks 1, 2 |
| [Dionysus UI Kit (client)](Dionysus_DUK.md) | Not compliant | DUK-01, DUK-06, DUK-07, DUK-11; Dionysus 2.1, 2.6, scenario 5, 4.1 | DUK-03, DUK-10, DUK-12, DUK-14, DUK-15, check 3.a |

**What DigitalRust may state.** DigitalRust has demonstrated step 1. Level C, the first certifiable level, needs step 2 as well, and step 2 fails. The framework's `LEVEL` constant (`crates/digitalrust-runtime/src/components.rs`) says C. That is more than the evidence shows. There is no level below C to state instead, so this is a decision for the owner.

## What closes each gap

### Needs code
| Gap | Rule | Work |
|---|---|---|
| No network between machines for calls | 2.5 | An HTTP `Network` for decorated action keys, and a test across two processes |
| No network between machines for events | 2.9, 2.10, step 2 check 5 | A real event transport: CloudEvents over HTTP, or Reticulum/LXMF. Run the existing at-least-once tests over it. Make the receiver's record of seen events survive a restart |
| No build step writes `build_digest` | 3.2 | A build step, for example an `xtask`, that digests the built component and writes it into the binding, with a test against the built file |
| The caller header is trusted as sent | 3.5 (reviewer's reading) | Verify an authenticated identity, and refuse a bare name |
| A setting that needs a restart never takes effect; "at most once" holds only within a run | 5.4 | Apply pending settings at start. Store the revision and the remembered outcomes |
| The operator path for replacement skips the way-back check and keeps nothing | 7.2 | Give operators the twin's replacement path, or make `ComponentManager::replace` private. Test on the same store |
| Steps 1 and 2 of the T3 scenario, and reviewer check 1, assert HTTP 200 only | step 7 checks 1, 2 | Assert the answer body: customer `0000000042` found |
| Client: the Phase 0 audit wrongly says no C or C++ is compiled (`cc`, `blake3`, `psm`); it audited the spike, not this client | DUK-01 | Correct the audit, re-run it on `clients/dionysus-ui-rune`, or turn on blake3's `pure` feature |
| Client: Editor sees no change on a restricted server until a call is allowed | DUK-06, Dionysus 2.1 | A server answer that says which operations a caller may perform (Aphrodites 2.13). Dionysus has not specified its shape |
| Client: an actor's `appearsIn` offers no attach or detach | DUK-07, Dionysus 2.6 | Offer `add_cast` and `remove_cast` from the actor's end |
| No public operation changes a poster | Dionysus scenario 5 | Generated updates of composition children |
| Client: R3AKT's 2 pt field border; Yara; unmapped tokens | DUK-11 | A 2 pt field edge in rune-kit or the renderer; build Yara; map fonts, elevation and glow |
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
| Working on the last approved state | 5.6 | Holds while the process runs. Across a restart it depends on the 5.4 work |

### Needs a person or a device
- A screen-reader run with Orca, NVDA or Narrator, VoiceOver and TalkBack (DUK-10; Phase 0 condition 1).
- A design review of the screenshots and the gallery (DUK-11).
- Windowed frame rate on real hardware, including Raspberry Pi and Android (DUK-12).
- Windows and Android builds (Phase 0 condition 2), and a capture on a second GPU (DUK-13).
- Filing the AT-SPI issue upstream with Rune (Phase 0 condition 4).

## Gaps that do not change a verdict
- **Step 1:** two short runs are tested as equivalents, not word for word: the second poster on M2, and the missing director through the service.
- **Step 6:** each authentic rule change leaks a few hundred bytes. The rule snapshot is taken when the rules run, not when the request arrives.
- **Steps 4 to 7:** no shipped host wires the change engine, period closing or report relay. Today only tests do.
