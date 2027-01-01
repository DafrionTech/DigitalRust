# Concepts and synchronization

**Draft · 28 November 2026 · issue #2 · status checked against `438af68`, 31 December 2026**

The engine works and is tested, but nothing outside its own tests uses it. A durable ledger, retries with a delay and a connection to the dispatcher are open ([#52](https://github.com/DafrionTech/DigitalRust/issues/52)).

DigitalRust can build an application from independent **concepts** coordinated by declarative **synchronization rules**, after concept design ([Meng and Jackson, arXiv 2508.14511][paper]). A concept owns its state and offers typed actions. It never calls another concept or reads another concept's state. Rules say: *when* an action completes with an outcome, *where* a condition holds, *then* invoke another action.

| Part | Where |
|---|---|
| Concept contract: `Concept`, `perform`, `ConceptBinding`, `Value`, `Fields`, `ActionError` | `digitalrust-core::concept` |
| Rule declarations, the rule-file format, parsing and canonical rendering | `digitalrust-core::sync_rule` |
| The engine: registry, lifecycle, matching, retries, limits, ledger, report | `digitalrust-runtime::synchronization` |
| Example concepts, rule fixtures and tests | `crates/digitalrust-runtime/tests/` |

## 1. Concepts

A concept implements `Concept`:

- `Action`, `Output` and `Error` are its own typed values.
- `precondition(&self, &Action)` refuses an action before it runs.
- `execute(&mut self, &Action)` changes only the concept's own state.
- `postcondition(&self, before, &Action, &Output)` checks the result against the state before.

`perform(&mut concept, &action)` runs one action as **one transaction**. If the precondition refuses, the state is untouched. If the action fails or breaks its postcondition, the state is restored to what it was before. Each condition can be unit-tested on the plain concept, with no engine.

`ConceptBinding` is the glue the engine needs: the concept's name, its action and query names, the mapping from `Fields` to the typed action and from the typed output to `Fields`, and the mapping of each error to an `ActionError { code, retryable }`. Queries (`query(&self, ...)`) are read-only. They are the only way a rule sees a concept's state.

**Lifecycle.** A registered concept is `Running`. A `Stopped` concept refuses actions with `concept_stopped` and refuses queries. Registering a concept with an existing name replaces it.

## 2. Rule files

```text
synchronization 1

rule notify-team-on-completion 1
  trace model:sync-checklist-notify
  when checklist.complete ok
  where notify.has_members(team=output.team) = true
  then notify.send(team=output.team, task=output.task, text="Task completed")
  retries 2
```

- The first line is the format version. Only `1` is read.
- `rule <id> <version>`: the id is unique in the file, the version is a positive integer.
- `trace` (optional): the model element the rule was generated from.
- `when <concept>.<action> ok | err | err <code>`: the completion the rule matches.
- `where <subject> = <literal>` (zero or more): the subject is `input.<f>`, `output.<f>` or a query `concept.query(arg=operand, ...)`.
- `then <concept>.<action>(arg=operand, ...)`: operands are `input.<f>`, `output.<f>` or literals (`"text"`, integers, `true`, `false`).
- `retries <n>` (optional, 0–5): extra attempts after a retryable failure.

Blank lines and lines starting with `#` are ignored. A rule matching `err` may not read `output`.

**Loading** refuses the whole file, keeping the previous rules, when: the syntax or format version is wrong; a clause is missing or repeated; an id is repeated; retries exceed the bound; or a concept, action or query is not registered. Syntax errors give the line. Register the concepts before loading the rules.

## 3. How the engine runs a flow

`Engine::invoke(id, flow, concept, action, input)` runs a root action. `Engine::deliver(completion)` takes a completion observed elsewhere, such as an event relayed from another machine. Both return a `Report`.

1. **Idempotency.** Every completion has an id. A root's id is the caller's. A rule's completion is `<cause id>><rule id>`, so it is stable and deterministic. The `Ledger` records each id once. A repeated id runs nothing and is reported as `Duplicate`.
2. **Matching.** A rule matches a completion by concept, action and outcome. Rules are evaluated in rule-id order, whatever the file order.
3. **Ordering.** Completions are processed breadth first: every rule on one completion fires before any rule on the completions they cause.
4. **Correlation.** Each completion carries the `flow`, its `cause` and the `rule` that invoked it.
5. **Retries.** A failure marked `retryable` is tried again up to the rule's `retries`. Each retry is reported. A failure that is not retryable is not retried.
6. **Failure is a completion.** A failed action is recorded with its error code, so another rule can match `err <code>` and recover, for example by compensating.
7. **Isolation.** A rule whose condition or binding cannot be evaluated is reported as `Skipped`. A rule whose action fails produces a failed completion. In both cases, the other rules still run.
8. **Termination.** `Limits { max_depth, max_steps }` bound the hops from the root and the rule-invoked actions in one flow (defaults 8 and 256). A rule stopped by a limit is reported as `LimitReached`. Rules that trigger each other always stop.
9. **Observability.** The `Report` lists every completion, duplicate, retry, skip and limit in order. With the runtime's `telemetry` feature, each `invoke` and `deliver` is also a tracing span (`digitalrust.synchronize.*`). The `Report` itself is not exported.

## 4. Transaction boundary and state ownership

- **One action, one transaction, one owner.** An action changes only its own concept's state, all or nothing (`perform`). No transaction spans two concepts. Coordination across concepts is eventual, through rules, and a failure is compensated by a rule, not rolled back across concepts.
- **The engine owns only the ledger.** It never reads concept state except through declared queries.
- **Storage.** The default ledger is an in-memory `BTreeSet<String>`. A durable store implements `Ledger` and commits the ledger entry in the same unit of work as the concept's state change (spec §2, step 6). By boundary rule 2 (spec §4), storage adapters, SQLite or SeaORM alike, live in the consumer's workspace. DigitalRust ships one storage adapter, [`adapters/seaorm-sqlite`](../adapters/seaorm-sqlite) (ADR-003), and it has no `Ledger` yet. After a restart the default ledger no longer knows which completions ran.
- Today the engine runs a flow synchronously in the caller's thread. The dispatcher (spec §2) is built, but the engine is not connected to it: it does not run inside a unit of work, and a retry follows at once. The plan is to run it inside the dispatcher's unit of work and give retries a delay.

## 5. Generation contract

A model-to-Rust generator emits, for each concept and rule in the model:

| Generated | Content |
|---|---|
| Concept skeleton | The state struct, the `Action`, `Output` and `Error` types, and empty `execute`, `precondition` and `postcondition` bodies for the developer to write |
| `ConceptBinding` impl | `NAME`, `TRACE` (the model element id), `ACTIONS`, `QUERIES`, `decode`, `encode` and `error` |
| Rule file (`.sync`) | One rule per model synchronization, each with its `trace`. Rules stay authoritative in the model and are regenerated, never edited by hand. |

**Frozen infrastructure**, which a generator never emits or changes: `Concept`, `perform`, `ConceptBinding`, `Value`, `Fields`, `ActionError`, the rule format and parser, and the engine.

**Determinism.** A rule file must equal its canonical rendering (`SyncRules::parse(text)?.to_string() == text`). The same model therefore always gives the same bytes. The fixtures in `crates/digitalrust-runtime/tests/fixtures/` are checked this way. Generated and hand-written code live in separate modules (spec §4), so a regeneration never touches a hand-written method body.

## 6. Compatibility

The change only adds things: two modules in `digitalrust-core` and one in `digitalrust-runtime`. No existing public item changed, and no dependency was added. The production rules of Aphrodites 1.16–1.19 (`core::rule`) are a different thing: they work within one component's unit of work. Synchronization rules coordinate concepts across actions. Nothing is rolled out to a consumer until that is approved.

## 7. Examples

Two isolated example workflows, in `tests/synchronization.rs`:

- **Model validation → report generation.** A valid model gets a report. A busy report store is retried, and the retries are bounded.
- **Checklist task completed → team notification.** The team is notified. If it has no members, the failed notification reopens the task.

[paper]: https://arxiv.org/abs/2508.14511
