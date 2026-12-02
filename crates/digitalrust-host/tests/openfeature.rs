#![cfg(feature = "openfeature")]

use digitalrust_codecs::{digest, manifest, package};
use digitalrust_conformance::customer_inquiry;
use digitalrust_host::flags::SettingsProvider;
use digitalrust_runtime::change::{ChangeEngine, MemoryChangeStore, Step};
use digitalrust_runtime::components::{ComponentManager, Digests};
use digitalrust_runtime::configuration::{LiveSettings, Setting, SettingType, SettingsRegistry};
use digitalrust_runtime::persistence::MemoryStore;
use digitalrust_runtime::reporting::{self, Meter};
use open_feature::{EvaluationErrorCode, EvaluationReason, FlagMetadataValue, OpenFeature};
use std::sync::Arc;

const MANIFEST: &[u8] = include_bytes!(
    "../../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/valid/manifest-customer-inquiry.json"
);
const CHANGE: &[u8] = include_bytes!(
    "../../digitalrust-conformance/aphrodites/Aphrodites_3_Schemas/examples/valid/package-l1-setting.json"
);
const RETRY: &str = "retry_after_seconds";
static SETTINGS: [Setting; 5] = [
    Setting::new(RETRY, SettingType::Integer, "5"),
    Setting::new("enabled", SettingType::Bool, "true"),
    Setting::new("secret", SettingType::Text, "lab-secret").secret(),
    Setting::new("pool", SettingType::Integer, "1").restart(),
    Setting::new("ordinary", SettingType::Text, "ordinary"),
];

#[tokio::test]
async fn evaluates_only_eligible_values_from_the_effective_change_revision() {
    let (_, control) = manifest::read_with_control(MANIFEST).unwrap();
    let manager = ComponentManager::default();
    manager
        .install_with(
            customer_inquiry::manifest(),
            Digests {
                build: customer_inquiry::binding().build_digest,
                manifest: digest::manifest_digest(&serde_json::from_slice(MANIFEST).unwrap()),
            },
            Arc::new(customer_inquiry::dispatcher(MemoryStore::new(
                &customer_inquiry::MODEL,
            ))),
        )
        .unwrap();
    let report = SettingsRegistry::load(
        &reporting::SETTINGS,
        [("source", "urn:example:openfeature-lab")],
    )
    .unwrap();
    let meter = Arc::new(
        Meter::new(
            &manager,
            customer_inquiry::COMPONENT,
            &report,
            3_600_000,
            Arc::new(|| 1_795_435_200_000),
            Arc::new(|_| {}),
        )
        .unwrap(),
    );
    let live = Arc::new(LiveSettings::new(
        SettingsRegistry::load(&SETTINGS, [] as [(&str, &str); 0]).unwrap(),
        "revision-1",
    ));
    let engine = ChangeEngine::new(
        meter,
        live.clone(),
        control.unwrap(),
        package::example_verifier(package::EXAMPLE_KEY),
        Arc::new(MemoryChangeStore::default()),
    )
    .unwrap();
    let mut sdk = OpenFeature::default();
    sdk.set_named_provider(
        "inquiry",
        SettingsProvider::new(live, &[RETRY, "enabled", "secret", "pool"]),
    )
    .await;
    let flags = sdk.create_named_client("inquiry");

    let initial = flags.get_int_details(RETRY, None, None).await.unwrap();
    assert_eq!(initial.value, 5);
    assert_eq!(initial.reason, Some(EvaluationReason::Static));
    assert_eq!(
        initial.flag_metadata.values["revision"],
        FlagMetadataValue::String("revision-1".into())
    );
    assert!(
        flags
            .get_bool_details("enabled", None, None)
            .await
            .unwrap()
            .value
    );
    for hidden in ["secret", "ordinary", "pool", "missing"] {
        assert_eq!(
            flags
                .get_int_details(hidden, None, None)
                .await
                .unwrap_err()
                .code,
            EvaluationErrorCode::FlagNotFound
        );
    }
    assert_eq!(
        flags
            .get_bool_details(RETRY, None, None)
            .await
            .unwrap_err()
            .code,
        EvaluationErrorCode::TypeMismatch
    );

    let approved = package::read(CHANGE).unwrap();
    let mut refused = approved.clone();
    refused.change = "without-proof".into();
    refused.proof = None;
    assert!(matches!(engine.apply(&refused).step, Step::Refused(_)));
    assert_eq!(
        flags
            .get_int_details(RETRY, None, None)
            .await
            .unwrap()
            .value,
        5
    );
    assert_eq!(engine.apply(&approved).step, Step::Applied);
    let changed = flags.get_int_details(RETRY, None, None).await.unwrap();
    assert_eq!(changed.value, 30);
    assert_eq!(
        changed.flag_metadata.values["revision"],
        FlagMetadataValue::String(approved.brings)
    );
}
