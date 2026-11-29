# DigitalRust certification, 28 November 2026

Reviewed commit `0fff8db` (main after PR #28). The fixes of PR #30 (branches `fix/step2-network`, `fix/step3-identity`, `fix/step5-7`, `fix/duk`) then updated the rows they close; see each sheet's update line. Those updates were made by the fixing agents and have not had a second, independent review. Each sheet was filled in by a separate reviewer. The reviewer ran the tests that serve as evidence and read the code for the "look" rows. No code was changed during the review.

Aphrodites publishes an official sheet for step 1 only. The sheets for steps 2 to 7 are DigitalRust's own. They follow the step 1 format and its verdict rules:
- **Compliant:** every row is shown.
- **Not compliant:** at least one row fails.
- **Not certified:** nothing fails, and at least one row was not checked.

## Verdicts

| Sheet | Verdict | Failing rows | Not checked |
|---|---|---|---|
| [Step 1, Run](Step1_Run.md) | **Compliant** | none | none |
| [Step 2, Operate](Step2_Operate.md) | **Compliant** (was not compliant at `0fff8db`; 2.5, 2.9, 2.10 and check 5 closed by code) | none | none |
| [Step 3, Identify](Step3_Identify.md) | **Compliant** (was not compliant at `0fff8db`; 3.2 and 3.5 closed by code) | none | none |
| [Step 4, Report](Step4_Report.md) | Not certified | none | 4.7; reviewer check 1 |
| [Step 5, Change a setting](Step5_Change_a_setting.md) | Not certified (was not compliant at `0fff8db`; 5.4 and 5.6 closed by code) | none | 5.1, 5.2, 5.3 |
| [Step 6, Change a rule](Step6_Change_a_rule.md) | **Compliant** | none | none |
| [Step 7, Replace a component](Step7_Replace_a_component.md) | **Compliant** (was not compliant at `0fff8db`; 7.2 and checks 1, 2 closed by code) | none | none |
| [Dionysus UI Kit (client)](Dionysus_DUK.md) | Not compliant | DUK-06; Dionysus 2.1, 4.1 (was also DUK-01, DUK-07, DUK-11, 2.6 and scenario 5 at `0fff8db`; closed by code, DUK-11 now needs a design review and Yara) | DUK-03, DUK-10, DUK-11, DUK-12, DUK-14, DUK-15, check 3.a |

**What DigitalRust may state.** DigitalRust has demonstrated step 1. Level C, the first certifiable level, needs step 2 as well. Step 2 is now shown, so the framework's `LEVEL` constant (`crates/digitalrust-runtime/src/components.rs`), which says C, matches the evidence.

## What closes each gap

### Needs code
| Gap | Rule | Work |
|---|---|---|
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

## Gaps that do not change a verdict
- **Step 1:** two short runs are tested as equivalents, not word for word: the second poster on M2, and the missing director through the service.
- **Step 6:** each authentic rule change leaks a few hundred bytes. The rule snapshot is taken when the rules run, not when the request arrives.
- **Steps 4 to 7:** no shipped host wires the change engine, period closing or report relay. Today only tests do.
