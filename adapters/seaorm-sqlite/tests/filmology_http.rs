//! The Filmology host refuses settings that do not work, naming the setting, before it serves.

#[path = "../examples/filmology_http/start.rs"]
mod start;

async fn refused(args: &[&str]) -> String {
    match start::start(args.iter().map(|a| a.to_string())).await {
        Ok(_) => panic!("{args:?} started"),
        Err(e) => e.to_string(),
    }
}

#[tokio::test]
async fn bad_settings_are_refused_naming_the_setting() {
    let memory = "database=sqlite::memory:";
    assert!(
        refused(&[memory, "address=localhost"])
            .await
            .starts_with("setting `address`")
    );
    assert!(
        refused(&["database=nonsense", "address=127.0.0.1:0"])
            .await
            .starts_with("setting `database`")
    );
    assert!(
        refused(&["sqlite::memory:"])
            .await
            .contains("`sqlite::memory:`")
    );
}

#[tokio::test]
async fn good_settings_start() {
    let (listener, _) = start::start([
        "database=sqlite::memory:".into(),
        "address=127.0.0.1:0".into(),
    ])
    .await
    .unwrap();
    assert_ne!(listener.local_addr().unwrap().port(), 0);
}
