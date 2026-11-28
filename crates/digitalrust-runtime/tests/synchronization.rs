//! Concepts coordinated only by synchronization rules: two isolated example workflows,
//! then the engine's guarantees (duplicates, ordering, retries, invalid rules, cycles, isolation).

mod examples;

use digitalrust_core::concept::{ActionError, ConceptBinding, Failure, Value, perform};
use digitalrust_core::sync_rule::SyncRules;
use digitalrust_runtime::synchronization::{
    Completion, Engine, Event, Lifecycle, Limits, LoadError,
};
use examples::*;

const VALIDATION_REPORT: &str = include_str!("fixtures/validation_report.sync");
const CHECKLIST_NOTIFICATION: &str = include_str!("fixtures/checklist_notification.sync");

fn text(s: &str) -> Value {
    Value::text(s)
}

fn codes(report: &digitalrust_runtime::synchronization::Report) -> Vec<String> {
    report
        .completions()
        .map(|c| match &c.outcome {
            Ok(_) => format!("{}.{} ok", c.concept, c.action),
            Err(e) => format!("{}.{} err {}", c.concept, c.action, e.code),
        })
        .collect()
}

// ---- Each concept on its own ----

#[test]
fn validation_stands_alone() {
    let mut v = Validation::default();
    let out = perform(
        &mut v,
        &Validate {
            model: "m1".into(),
            errors: 0,
        },
    );
    assert_eq!(out.map(|o| o.valid), Ok(true));
    let empty = perform(
        &mut v,
        &Validate {
            model: String::new(),
            errors: 0,
        },
    );
    assert_eq!(
        empty.map(|o| o.valid),
        Err(Failure::Error(ValidationError::EmptyModel))
    );
    assert_eq!(v.results.len(), 1);
}

#[test]
fn reports_stand_alone_and_roll_back_a_busy_store() {
    let mut r = Reports::default();
    r.busy.set(1);
    let m = Generate { model: "m1".into() };
    assert_eq!(
        perform(&mut r, &m),
        Err(Failure::Error(ReportError::StoreBusy))
    );
    assert!(r.reports.is_empty(), "the failed attempt left no report");
    assert_eq!(perform(&mut r, &m), Ok("report-1".to_owned()));
}

#[test]
fn checklist_stands_alone() {
    let mut c = Checklist::default();
    let add = ChecklistAction::Add {
        task: "t1".into(),
        team: "red".into(),
    };
    assert!(perform(&mut c, &add).is_ok());
    assert_eq!(
        perform(&mut c, &add),
        Err(Failure::Error(ChecklistError::Exists))
    );
    let done = ChecklistAction::Complete { task: "t1".into() };
    assert_eq!(perform(&mut c, &done), Ok(("t1".into(), "red".into())));
    assert_eq!(
        perform(&mut c, &done),
        Err(Failure::Error(ChecklistError::AlreadyDone))
    );
    assert!(perform(&mut c, &ChecklistAction::Reopen { task: "t1".into() }).is_ok());
    assert_eq!(c.tasks["t1"], ("red".to_owned(), false));
}

#[test]
fn notify_stands_alone() {
    let mut n = Notify::default();
    let send = NotifyAction::Send {
        team: "red".into(),
        task: "t1".into(),
    };
    assert_eq!(
        perform(&mut n, &send),
        Err(Failure::Error(NotifyError::NoRecipients))
    );
    assert!(
        perform(
            &mut n,
            &NotifyAction::Join {
                team: "red".into(),
                member: "ana".into()
            }
        )
        .is_ok()
    );
    assert_eq!(perform(&mut n, &send), Ok(1));
    assert_eq!(
        n.query("has_members", &input([("team", text("red"))])),
        Ok(Value::Bool(true))
    );
}

// ---- Workflow 1: model validation, then report generation ----

fn validation_app() -> Engine {
    let mut engine = Engine::default();
    engine.register(Validation::default());
    engine.register(Reports::default());
    engine.load_rules(VALIDATION_REPORT).expect("fixture loads");
    engine
}

#[test]
fn a_valid_model_gets_a_report() {
    let mut app = validation_app();
    let r = app.invoke(
        "req-1",
        "flow-1",
        "validation",
        "validate",
        input([("model", text("m1")), ("errors", Value::Int(0))]),
    );
    assert_eq!(codes(&r), ["validation.validate ok", "reports.generate ok"]);
    let generated = r.completions().nth(1).expect("rule fired");
    assert_eq!(generated.flow, "flow-1");
    assert_eq!(generated.cause.as_deref(), Some("req-1"));
    assert_eq!(generated.rule.as_deref(), Some("report-valid-model"));
    assert_eq!(
        app.concept::<Reports>().map(|r| r.reports.clone()),
        Some(vec!["m1".to_owned()])
    );
}

#[test]
fn an_invalid_model_gets_no_report() {
    let mut app = validation_app();
    let r = app.invoke(
        "req-1",
        "f",
        "validation",
        "validate",
        input([("model", text("m1")), ("errors", Value::Int(3))]),
    );
    assert_eq!(codes(&r), ["validation.validate ok"]);
    assert!(
        app.concept::<Reports>()
            .is_some_and(|r| r.reports.is_empty())
    );
}

#[test]
fn a_busy_store_is_retried_until_it_succeeds() {
    let mut app = validation_app();
    let busy = app
        .concept::<Reports>()
        .map(|r| r.busy.clone())
        .expect("registered");
    busy.set(2);
    let r = app.invoke(
        "req-1",
        "f",
        "validation",
        "validate",
        input([("model", text("m1")), ("errors", Value::Int(0))]),
    );
    let retries = r
        .events
        .iter()
        .filter(|e| matches!(e, Event::Retried { code, .. } if code == "store_busy"))
        .count();
    assert_eq!(retries, 2);
    let generated = r.completions().nth(1).expect("rule fired");
    assert_eq!((generated.attempts, generated.outcome.is_ok()), (3, true));
    assert_eq!(
        app.concept::<Reports>().map(|r| r.reports.len()),
        Some(1),
        "failed attempts left nothing"
    );
}

#[test]
fn retries_are_bounded_and_the_source_keeps_its_change() {
    let mut app = validation_app();
    app.concept::<Reports>().expect("registered").busy.set(10);
    let r = app.invoke(
        "req-1",
        "f",
        "validation",
        "validate",
        input([("model", text("m1")), ("errors", Value::Int(0))]),
    );
    assert_eq!(
        codes(&r),
        ["validation.validate ok", "reports.generate err store_busy"]
    );
    assert_eq!(r.completions().nth(1).map(|c| c.attempts), Some(3));
    assert_eq!(
        app.concept::<Validation>().map(|v| v.results["m1"]),
        Some(true)
    );
}

// ---- Workflow 2: checklist task completed, then team notification ----

fn checklist_app(members: &[&str]) -> Engine {
    let mut engine = Engine::default();
    let mut checklist = Checklist::default();
    checklist.tasks.insert("t1".into(), ("red".into(), false));
    let mut notify = Notify::default();
    for m in members {
        notify
            .members
            .entry("red".into())
            .or_default()
            .insert((*m).to_owned());
    }
    engine.register(checklist);
    engine.register(notify);
    engine
        .load_rules(CHECKLIST_NOTIFICATION)
        .expect("fixture loads");
    engine
}

#[test]
fn a_completed_task_notifies_its_team() {
    let mut app = checklist_app(&["ana"]);
    let r = app.invoke(
        "req-1",
        "f",
        "checklist",
        "complete",
        input([("task", text("t1"))]),
    );
    assert_eq!(codes(&r), ["checklist.complete ok", "notify.send ok"]);
    assert_eq!(
        app.concept::<Notify>().map(|n| n.sent.clone()),
        Some(vec![("red".into(), "t1".into())])
    );
}

#[test]
fn a_failed_notification_reopens_the_task() {
    let mut app = checklist_app(&[]);
    let r = app.invoke(
        "req-1",
        "f",
        "checklist",
        "complete",
        input([("task", text("t1"))]),
    );
    assert_eq!(
        codes(&r),
        [
            "checklist.complete ok",
            "notify.send err no_recipients",
            "checklist.reopen ok"
        ]
    );
    assert_eq!(
        app.concept::<Checklist>().map(|c| c.tasks["t1"].1),
        Some(false)
    );
    let last = r.completions().last().expect("recovery ran");
    assert_eq!(
        last.id,
        "req-1>notify-team-on-completion>reopen-when-unnotified"
    );
    assert_eq!(last.depth, 2);
}

#[test]
fn a_where_query_reads_state_through_the_owning_concept() {
    let rules = "synchronization 1\nrule notify-if-members 1\n  when checklist.complete ok\n  where notify.has_members(team=output.team) = true\n  then notify.send(team=output.team, task=output.task, text=\"done\")\n";
    let mut app = checklist_app(&[]);
    app.load_rules(rules).expect("rules load");
    let r = app.invoke(
        "req-1",
        "f",
        "checklist",
        "complete",
        input([("task", text("t1"))]),
    );
    assert_eq!(
        codes(&r),
        ["checklist.complete ok"],
        "no members: the rule does not fire"
    );

    let mut app = checklist_app(&["ana"]);
    app.load_rules(rules).expect("rules load");
    let r = app.invoke(
        "req-1",
        "f",
        "checklist",
        "complete",
        input([("task", text("t1"))]),
    );
    assert_eq!(codes(&r), ["checklist.complete ok", "notify.send ok"]);
}

// ---- Engine guarantees ----

#[test]
fn a_repeated_request_runs_once() {
    let mut app = checklist_app(&["ana"]);
    app.invoke(
        "req-1",
        "f",
        "checklist",
        "complete",
        input([("task", text("t1"))]),
    );
    let again = app.invoke(
        "req-1",
        "f",
        "checklist",
        "complete",
        input([("task", text("t1"))]),
    );
    assert_eq!(again.events, [Event::Duplicate { id: "req-1".into() }]);
    assert_eq!(app.concept::<Notify>().map(|n| n.sent.len()), Some(1));
}

#[test]
fn a_redelivered_completion_runs_its_rules_once() {
    let mut app = checklist_app(&["ana"]);
    let relayed = Completion {
        id: "peer-a/evt-9".into(),
        flow: "f".into(),
        cause: None,
        rule: None,
        concept: "checklist".into(),
        action: "complete".into(),
        input: input([("task", text("t1"))]),
        outcome: Ok(input([("task", text("t1")), ("team", text("red"))])),
        depth: 0,
        attempts: 1,
    };
    assert_eq!(
        codes(&app.deliver(relayed.clone())),
        ["checklist.complete ok", "notify.send ok"]
    );
    assert_eq!(
        app.deliver(relayed).events,
        [Event::Duplicate {
            id: "peer-a/evt-9".into()
        }]
    );
    assert_eq!(app.concept::<Notify>().map(|n| n.sent.len()), Some(1));
}

fn echo_app(rules: &str, limits: Limits) -> Engine {
    let mut engine = Engine::new(limits, Default::default());
    engine.register(Echo::default());
    engine.load_rules(rules).expect("rules load");
    engine
}

fn log(app: &Engine) -> Vec<String> {
    app.concept::<Echo>()
        .map(|e| e.log.clone())
        .unwrap_or_default()
}

#[test]
fn rules_run_in_id_order_and_breadth_first() {
    let rules = "synchronization 1
rule b-second 1
  when echo.ping ok
  then echo.tag(label=\"b\")
rule c-after-a 1
  when echo.tag ok
  where input.label = \"a\"
  then echo.tag(label=\"a2\")
rule a-first 1
  when echo.ping ok
  then echo.tag(label=\"a\")
";
    let mut app = echo_app(rules, Limits::default());
    app.invoke("req-1", "f", "echo", "ping", input([("n", Value::Int(0))]));
    assert_eq!(log(&app), ["ping 0", "a", "b", "a2"]);
    // The same input gives the same result in a fresh engine.
    let mut again = echo_app(rules, Limits::default());
    again.invoke("req-1", "f", "echo", "ping", input([("n", Value::Int(0))]));
    assert_eq!(log(&again), log(&app));
}

#[test]
fn a_cycle_stops_at_the_depth_limit() {
    let rules =
        "synchronization 1\nrule again 1\n  when echo.ping ok\n  then echo.ping(n=output.n)\n";
    let mut app = echo_app(
        rules,
        Limits {
            max_depth: 4,
            max_steps: 100,
        },
    );
    let r = app.invoke("req-1", "f", "echo", "ping", input([("n", Value::Int(0))]));
    assert_eq!(
        log(&app),
        ["ping 0", "ping 1", "ping 2", "ping 3", "ping 4"]
    );
    assert!(matches!(
        r.events.last(),
        Some(Event::LimitReached {
            limit: "max_depth",
            ..
        })
    ));
}

#[test]
fn a_fan_out_stops_at_the_step_limit() {
    let rules = "synchronization 1\nrule a 1\n  when echo.ping ok\n  then echo.ping(n=output.n)\nrule b 1\n  when echo.ping ok\n  then echo.ping(n=output.n)\n";
    let mut app = echo_app(
        rules,
        Limits {
            max_depth: 100,
            max_steps: 5,
        },
    );
    let r = app.invoke("req-1", "f", "echo", "ping", input([("n", Value::Int(0))]));
    assert_eq!(log(&app).len(), 6, "the root and five rule steps");
    assert!(r.events.iter().any(|e| matches!(
        e,
        Event::LimitReached {
            limit: "max_steps",
            ..
        }
    )));
}

#[test]
fn one_failing_rule_does_not_stop_the_others() {
    let rules = "synchronization 1
rule a-broken 1
  when echo.ping ok
  then echo.fail()
rule b-bad-binding 1
  when echo.ping ok
  then echo.tag(label=output.missing)
rule c-works 1
  when echo.ping ok
  then echo.tag(label=\"ok\")
";
    let mut app = echo_app(rules, Limits::default());
    let r = app.invoke("req-1", "f", "echo", "ping", input([("n", Value::Int(0))]));
    assert_eq!(
        codes(&r),
        ["echo.ping ok", "echo.fail err broken", "echo.tag ok"]
    );
    assert!(
        r.events
            .iter()
            .any(|e| matches!(e, Event::Skipped { rule, .. } if rule == "b-bad-binding"))
    );
    assert_eq!(log(&app), ["ping 0", "ok"]);
}

#[test]
fn a_stopped_concept_refuses_actions_until_started() {
    let mut app = checklist_app(&["ana"]);
    assert!(app.set_lifecycle("notify", Lifecycle::Stopped));
    let r = app.invoke(
        "req-1",
        "f",
        "checklist",
        "complete",
        input([("task", text("t1"))]),
    );
    assert_eq!(
        codes(&r),
        ["checklist.complete ok", "notify.send err concept_stopped"]
    );
    assert!(app.set_lifecycle("notify", Lifecycle::Running));
    app.invoke(
        "req-2",
        "f",
        "checklist",
        "reopen",
        input([("task", text("t1"))]),
    );
    let r = app.invoke(
        "req-3",
        "f",
        "checklist",
        "complete",
        input([("task", text("t1"))]),
    );
    assert_eq!(codes(&r), ["checklist.complete ok", "notify.send ok"]);
    assert!(!app.set_lifecycle("absent", Lifecycle::Running));
}

#[test]
fn invalid_input_is_a_failed_completion_not_a_panic() {
    let mut app = checklist_app(&["ana"]);
    let r = app.invoke(
        "req-1",
        "f",
        "checklist",
        "complete",
        input([("task", Value::Int(1))]),
    );
    let first = r.completions().next().expect("root completion");
    assert_eq!(first.outcome, Err(ActionError::new("invalid_input", false)));
}

#[test]
fn rules_that_do_not_fit_the_concepts_are_refused_and_the_old_rules_stay() {
    let mut app = checklist_app(&["ana"]);
    let unbound = |body: &str| format!("synchronization 1\nrule bad 1\n{body}\n");
    for (body, message) in [
        (
            "  when ghost.complete ok\n  then notify.send(team=\"red\")",
            "unknown concept ghost",
        ),
        (
            "  when checklist.finish ok\n  then notify.send(team=\"red\")",
            "unknown action checklist.finish",
        ),
        (
            "  when checklist.complete ok\n  then notify.shout(team=\"red\")",
            "unknown action notify.shout",
        ),
        (
            "  when checklist.complete ok\n  where notify.is_quiet(team=\"red\") = true\n  then notify.send(team=\"red\")",
            "unknown query notify.is_quiet",
        ),
    ] {
        let refused = app.load_rules(&unbound(body));
        assert_eq!(
            refused,
            Err(LoadError::Unbound {
                rule: "bad".into(),
                message: message.into()
            })
        );
    }
    assert!(
        matches!(app.load_rules("synchronization 1\nrule bad 1\n  when x\n"), Err(LoadError::Syntax(e)) if e.line == 3)
    );
    // The fixture's rules still run.
    let r = app.invoke(
        "req-1",
        "f",
        "checklist",
        "complete",
        input([("task", text("t1"))]),
    );
    assert_eq!(codes(&r), ["checklist.complete ok", "notify.send ok"]);
}

// ---- Generation contract: deterministic rule files and traceability ----

#[test]
fn rule_fixtures_are_in_canonical_form() {
    for fixture in [VALIDATION_REPORT, CHECKLIST_NOTIFICATION] {
        let rules = SyncRules::parse(fixture).expect("fixture parses");
        assert_eq!(
            rules.to_string(),
            fixture,
            "a generator must emit exactly this text"
        );
        assert!(
            rules
                .rules
                .iter()
                .all(|r| r.trace.as_deref().is_some_and(|t| t.starts_with("model:")))
        );
    }
    assert_eq!(
        <Checklist as ConceptBinding>::TRACE,
        "model:concept-checklist"
    );
}
