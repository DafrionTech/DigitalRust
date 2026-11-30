# DigitalRust contributor and coding-agent instructions

## Architecture decisions — mandatory

Read [the architecture decision register and maintenance policy](docs/adr/README.md) before planning or changing code. The published Aphrodites and Dionysus specifications, approved DAF model and accepted ADRs define the scope. Use the current implementation specification for physical components.

- Identify affected ADR IDs in the plan, issue and PR. If a material architectural choice is missing, add it as Proposed before implementing it.
- Do not replace, remove or defer an adopted architectural choice silently. Obtain maintainer approval for new or changed architectural decisions, including library substitutions. Record deviations and corrective issues.
- Update the ADR register, relevant detailed ADR, specification and evidence in the same PR when the decision or its implementation status changes. Keep adopted versus proposed and implemented versus verified separate.
- Preserve the portable core, consumer-owned runtime/storage boundaries and existing wire contracts. A new dependency or interface requires explicit ADR review. Do not add another generator or duplicate business logic.
- Follow the register's evidence rules. A passing test suite is not certification. Report failures, unverified claims and remaining gaps.
- Complete the PR architecture checklist. If no ADR is affected, state why. At release or milestone closure, reconcile active ADRs with code, open issues and certification evidence.

These instructions apply to human contributors and automated coding agents. Follow any more specific applicable repository instructions that do not contradict the approved architecture. Escalate contradictions to the maintainer rather than guessing.
