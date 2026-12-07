//! Step 6, Change a rule (Aphrodites 6.1–6.3, reviewer checks 1–4): Filmology in memory, its
//! `silent_era_color` rule changed through the change engine and seen through the dispatcher.

use digitalrust_codecs::digest::manifest_digest;
use digitalrust_codecs::package::{self, EXAMPLE_KEY};
use digitalrust_codecs::{evidence, manifest};
use digitalrust_conformance::filmology::MODEL;
use digitalrust_conformance::filmology_app;
use digitalrust_conformance::filmology_rules::{RULES, SILENT_ERA_COLOR};
use digitalrust_core::concept::Value;
use digitalrust_core::manifest::{Control, Level};
use digitalrust_core::operation::{Ending, Input, Output};
use digitalrust_runtime::change::{
    ChangeEngine, ChangeStore, Kept, MemoryChangeStore, Outcome, Step,
};
use digitalrust_runtime::components::{self, ComponentManager, Digests};
use digitalrust_runtime::configuration::{LiveSettings, SettingsRegistry};
use digitalrust_runtime::dispatcher::Dispatcher;
use digitalrust_runtime::persistence::MemoryStore;
use digitalrust_runtime::reporting::{self, Clock, Lifecycle, Meter};
use serde_json::{Value as Json, json};
use std::future::Future;
use std::pin::pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};

/// 2026-11-23T12:00:00Z.
const NOON: i64 = 1_795_435_200_000;

fn example(name: &str) -> Vec<u8> {
    let path = format!(
        "{}/aphrodites/Aphrodites_3_Schemas/examples/{name}",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).unwrap()
}

fn now<F: Future>(future: F) -> F::Output {
    match pin!(future).poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(out) => out,
        Poll::Pending => panic!("a memory store request never waits"),
    }
}

struct Lab {
    engine: ChangeEngine,
    live: Arc<LiveSettings>,
    meter: Arc<Meter>,
    film: Arc<Dispatcher<MemoryStore>>,
}

impl Lab {
    fn new() -> Self {
        Self::with(Arc::new(MemoryChangeStore::default()))
    }

    /// A fresh start, with the declared rule content and revision 1, over what `kept` holds.
    fn with(kept: Arc<dyn ChangeStore>) -> Self {
        let bytes = example("valid/manifest-filmology.json");
        let (mut film_manifest, control) = manifest::read_with_control(&bytes).unwrap();
        let control: Control = control.unwrap();
        // The framework states level C until a level is demonstrated whole; Filmology asks T2.
        film_manifest.needs.level = Level::C;
        let digests = Digests {
            build: film_manifest.binding.as_ref().unwrap().build_digest.clone(),
            manifest: manifest_digest(&serde_json::from_slice(&bytes).unwrap()),
        };

        let live = Arc::new(
            LiveSettings::new(
                SettingsRegistry::load(&[], Vec::<(&str, &str)>::new()).unwrap(),
                "revision-1",
            )
            .with_rules(&MODEL, &RULES, package::rule_content),
        );
        let film = Arc::new(filmology_app::live_dispatcher(
            MemoryStore::new(&MODEL),
            live.clone(),
        ));
        let deployment =
            SettingsRegistry::load(&components::SETTINGS, [("deployment", "lab-1")]).unwrap();
        let manager = ComponentManager::new(&deployment);
        manager.on_warning(|_| {});
        manager
            .install_with(film_manifest, digests, film.clone())
            .unwrap();
        let report = SettingsRegistry::load(
            &reporting::SETTINGS,
            [("source", "urn:example:source:filmology-lab")],
        )
        .unwrap();
        let clock: Clock = Arc::new(|| NOON);
        let meter = Arc::new(
            Meter::new(
                &manager,
                "filmology",
                &report,
                3_600_000,
                clock,
                Arc::new(|_| {}),
            )
            .unwrap(),
        );
        let engine = ChangeEngine::new(
            meter.clone(),
            live.clone(),
            control,
            package::example_verifier(EXAMPLE_KEY),
            kept,
        )
        .unwrap();
        Self {
            engine,
            live,
            meter,
            film,
        }
    }

    fn send(&self, bytes: &[u8]) -> Outcome {
        self.engine.apply(&package::read(bytes).unwrap())
    }

    fn dispatch(&self, operation: &str, input: &[(&str, Value)]) -> Ending {
        let input: Input = input
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect();
        now(self.film.dispatch(operation, input))
    }

    fn created(&self, operation: &str, input: &[(&str, Value)]) -> Value {
        match self.dispatch(operation, input) {
            Ending::Result(Output::Id(id)) => Value::text(id.as_str()),
            other => panic!("expected an identifier, got {other:?}"),
        }
    }

    /// A new movie released in `year`.
    fn movie(&self, year: i64) -> Value {
        let date = self.created("create_date", &[("year", Value::Int(year))]);
        self.created("create_movie", &[("releaseDate", date)])
    }

    fn color(&self, movie: &Value) -> Value {
        match self.dispatch("read_movie", &[("id", movie.clone())]) {
            Ending::Result(Output::Entity(Some(m))) => m.values["color"].clone(),
            other => panic!("expected the movie, got {other:?}"),
        }
    }

    fn lifecycle_revision(&self) -> Json {
        let wire = evidence::encode(
            &self.meter.lifecycle(Lifecycle::Running, None),
            "example-twin",
        );
        serde_json::from_slice::<Json>(&wire).unwrap()["data"]["revision"].clone()
    }
}

/// An L2 package from the pinned example with this content, sealed by the example twin host.
fn l2(change: &str, expects: &str, brings: &str, rule: &str, content: Json) -> Vec<u8> {
    let mut p: Json = serde_json::from_slice(&example("valid/package-l2-rule.json")).unwrap();
    p["change"] = json!(change);
    p["expects"] = json!(expects);
    p["brings"] = json!(brings);
    p["content"] = json!({"rule": rule, "content": content});
    package::example_seal(
        &mut p,
        "example-approver",
        "2026-11-23T12:00:00Z",
        EXAMPLE_KEY,
    );
    p.to_string().into_bytes()
}

/// `silent_era_color` with its year bound at `year`.
fn silent_before(year: i64) -> Json {
    json!({
        "if": [{"less": ["releaseDate.year", year]}, {"empty": "color"}],
        "set": {"color": "black and white"},
    })
}

fn refused(outcome: &Outcome) -> &str {
    match &outcome.step {
        Step::Refused(reason) => reason,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

const BW: &str = "black and white";

// Rule 5.4 for rules: a changed rule content and its revision are kept across a restart.
#[test]
fn a_changed_rule_is_in_effect_after_a_restart() {
    let kept = Arc::new(MemoryChangeStore::default());
    let first = Lab::with(kept.clone());
    let to_1935 = l2(
        "change-0010",
        "revision-1",
        "revision-2",
        "silent_era_color",
        silent_before(1935),
    );
    let applied = first.send(&to_1935);
    assert_eq!(applied.step, Step::Applied);
    drop(first);

    let again = Lab::with(kept);
    assert_eq!(again.lifecycle_revision(), "revision-2");
    assert_eq!(again.color(&again.movie(1932)), Value::text(BW));
    assert_eq!(again.send(&to_1935), applied);
}

// Rule 5.4, whole or not at all: a rule change is put in effect only once it is kept, so no
// request runs under a rule whose change then fails.
#[test]
fn a_rule_change_that_cannot_be_kept_was_never_in_effect() {
    /// Fails every save, noting the revision and rules in effect while it saves.
    #[derive(Default)]
    struct Full {
        live: OnceLock<Arc<LiveSettings>>,
        seen: Mutex<Vec<(String, bool)>>,
    }
    impl ChangeStore for Full {
        fn load(&self) -> Result<Kept, String> {
            Ok(Kept::default())
        }
        fn append(&self, _: &Kept) -> Result<(), String> {
            if let Some(live) = self.live.get() {
                let declared = live.rules()[..] == RULES[..];
                self.seen.lock().unwrap().push((live.revision(), declared));
            }
            Err("the disk is full".into())
        }
    }
    let full = Arc::new(Full::default());
    let lab = Lab::with(full.clone());
    full.live.set(lab.live.clone()).ok().unwrap();

    let outcome = lab.send(&l2(
        "change-0011",
        "revision-1",
        "revision-2",
        "silent_era_color",
        silent_before(1935),
    ));
    assert_eq!(
        outcome.step,
        Step::Failed("the change could not be kept: the disk is full".into())
    );
    assert_eq!(
        *full.seen.lock().unwrap(),
        [("revision-1".to_owned(), true)],
        "while it was saved, the old rule and revision were in effect"
    );
    assert_eq!(lab.lifecycle_revision(), "revision-1");
    assert_eq!(lab.color(&lab.movie(1932)), Value::text(""));
}

#[test]
fn reviewer_checks_1_to_4() {
    let lab = Lab::new();
    assert_eq!(lab.lifecycle_revision(), "revision-1");
    let before = lab.movie(1932);
    assert_eq!(lab.color(&before), Value::text(""));

    // Check 1: before 1935, and a 1932 movie created afterwards gets the color.
    let to_1935 = l2(
        "change-0010",
        "revision-1",
        "revision-2",
        "silent_era_color",
        silent_before(1935),
    );
    let applied = lab.send(&to_1935);
    assert_eq!(applied.step, Step::Applied);
    assert_eq!(applied.revision, "revision-2");
    assert_eq!(lab.color(&lab.movie(1932)), Value::text(BW));
    assert_eq!(
        lab.color(&before),
        Value::text(""),
        "an earlier movie keeps its color"
    );

    // Check 4: the lifecycle report and the change report name the revision the change brought.
    assert_eq!(lab.lifecycle_revision(), "revision-2");
    let wire: Json =
        serde_json::from_slice(&evidence::encode(&applied.report, "example-twin")).unwrap();
    assert_eq!(wire["type"], reporting::CHANGE);
    assert_eq!(wire["data"]["class"], "L2");
    assert_eq!(wire["data"]["step"], "applied");
    assert_eq!(wire["data"]["revision"], "revision-2");

    // The same package again is applied once: its first outcome, and nothing moves.
    assert_eq!(lab.send(&to_1935), applied);
    assert_eq!(lab.live.revision(), "revision-2");

    // Check 2: content that changes an entity the rule may not change, or that needs a value the
    // model does not have, is refused, and the old content stays.
    let release_year = json!({"if": [], "set": {"releaseDate.year": 1900}});
    let new_value = json!({"if": [], "set": {"rating": "silent"}});
    let undeclared_read = json!({"if": [{"empty": "director.name"}], "set": {"color": BW}});
    let wrong_type = json!({"if": [], "set": {"runtime": "long"}});
    for (n, (content, reason)) in [
        (
            release_year,
            "rule `silent_era_color` does not declare `releaseDate`",
        ),
        (new_value, "`Movie` has no value `rating`"),
        (
            undeclared_read,
            "rule `silent_era_color` does not declare `director`",
        ),
        (wrong_type, "`runtime` must be Integer"),
    ]
    .into_iter()
    .enumerate()
    {
        let change = format!("change-002{n}");
        let out = lab.send(&l2(
            &change,
            "revision-2",
            "revision-3",
            "silent_era_color",
            content,
        ));
        assert!(refused(&out).contains(reason), "{}", refused(&out));
        assert_eq!(out.revision, "revision-2");
        assert_eq!(lab.live.revision(), "revision-2");
    }
    assert_eq!(
        lab.color(&lab.movie(1932)),
        Value::text(BW),
        "the old content stays"
    );

    // Check 3: the earlier content again, and the rule behaves as declared.
    let back = lab.send(&l2(
        "change-0030",
        "revision-2",
        "revision-3",
        "silent_era_color",
        silent_before(1930),
    ));
    assert_eq!(back.step, Step::Applied);
    assert_eq!(lab.lifecycle_revision(), "revision-3");
    assert_eq!(lab.live.rules()[0], SILENT_ERA_COLOR);
    assert_eq!(lab.color(&lab.movie(1932)), Value::text(""));
    assert_eq!(lab.color(&lab.movie(1929)), Value::text(BW));
}

#[test]
fn the_pinned_example_is_authentic_and_its_plain_text_content_is_refused() {
    let lab = Lab::new();
    let bytes = example("valid/package-l2-rule.json");
    let package = package::read(&bytes).unwrap();
    let approval = package.approval.clone().unwrap();
    assert_eq!(approval.package_digest, package.digest);
    assert!(package::example_verifier(EXAMPLE_KEY)(
        &approval.digest,
        &package.proof.clone().unwrap().value
    ));
    assert_eq!(package.rule.as_ref().unwrap().key, "silent_era_color");

    // It passes the five checks; DigitalRust then cannot read English as rule content.
    let out = lab.engine.apply(&package);
    assert_eq!(
        refused(&out),
        "the content of rule `silent_era_color` cannot be read: \
         DigitalRust rule content is an object with `if` and `set`"
    );
    assert_eq!(lab.live.revision(), "revision-1");
    assert_eq!(lab.live.rules()[0], SILENT_ERA_COLOR);
}

#[test]
fn a_rule_the_manifest_does_not_list_is_refused() {
    let lab = Lab::new();
    let out = lab.send(&l2(
        "change-0040",
        "revision-1",
        "revision-2",
        "short_film_label",
        json!({"if": [], "set": {"description": "film"}}),
    ));
    assert_eq!(
        refused(&out),
        "the manifest does not let the twin change rule `short_film_label`"
    );
    assert_eq!(lab.live.revision(), "revision-1");
    assert_eq!(&lab.live.rules()[..], &RULES[..]);
}
