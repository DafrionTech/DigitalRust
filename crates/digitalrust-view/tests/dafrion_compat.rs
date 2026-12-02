//! ADR-023 compatibility: views saved by Dafrion load and save back byte for byte, in the format
//! of Dafrion's diagram store (pretty JSON and a trailing newline). Fixtures are copied unchanged
//! from Dafrion's `demo/crm-modernization/review` at 1441add.

use digitalrust_view::View;

fn round_trip(saved: &str) {
    let view: View = serde_json::from_str(saved).expect("a Dafrion view loads");
    let mut again = serde_json::to_string_pretty(&view).expect("serializes");
    again.push('\n');
    assert_eq!(again, saved);
}

#[test]
fn imported_view_round_trips_unchanged() {
    round_trip(include_str!("fixtures/customer-inquiry-psm.view.json"));
}

#[test]
fn native_diagram_round_trips_unchanged() {
    let saved = include_str!("fixtures/diagram-2eae4c5dce8a7584e2f19e379acf64f9.view.json");
    let view: View = serde_json::from_str(saved).unwrap();
    assert!(
        view.metadata().diagram.is_some(),
        "the fixture carries a native diagram envelope"
    );
    round_trip(saved);
}
