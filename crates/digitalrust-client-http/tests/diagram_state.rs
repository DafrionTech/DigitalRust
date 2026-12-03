//! ADR-023 step 6: a client saves diagram view state through `digitalrust-axum`'s routes, by
//! compare-and-swap, and a stale writer is told the current version instead of overwriting.
//! Every request is made as the caller its token proves, and the host decides who may do what.
use digitalrust_axum::{Callers, DiagramAccess};
use digitalrust_client_http::{DiagramCallError, Http};
use digitalrust_runtime::iam::Caller;
use digitalrust_view::{
    DiagramPinV1, DiagramStateUpdateRequest, DiagramViewStateV1, MemoryDiagramStore,
};
use std::sync::Arc;

const VIEW: &str = "urn:digitalrust:orders:diagram:classes";

fn request(expected: &str, x: f64) -> DiagramStateUpdateRequest {
    DiagramStateUpdateRequest {
        schema_version: "1.0".into(),
        iri: VIEW.into(),
        expected_version: expected.into(),
        state: DiagramViewStateV1 {
            pins: vec![DiagramPinV1 {
                occurrence_id: format!("{VIEW}:node:abc"),
                x,
                y: 2.0,
            }],
            hidden: vec![],
            collapsed: vec![],
        },
    }
}

#[tokio::test]
async fn diagram_state_round_trips_over_http_with_compare_and_swap() {
    // The editor may change it, the viewer only read it, anyone else nothing.
    let access: DiagramAccess = Arc::new(|caller, _, write| match caller {
        Caller::Named(name) => name == "editor" || (name == "viewer" && !write),
        Caller::Anonymous => false,
    });
    let callers = Callers::default()
        .with("editor-token", "editor")
        .with("viewer-token", "viewer");
    let app: axum::Router =
        digitalrust_axum::diagrams(Arc::new(MemoryDiagramStore::default()), access)
            .layer(axum::Extension(callers));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let http = Http::new(address.to_string()).token("editor-token");
    let viewer = Http::new(address.to_string()).token("viewer-token");
    let anonymous = Http::new(address.to_string());
    let forged = Http::new(address.to_string()).token("guessed");

    let empty = http.read_diagram_state(VIEW).await.unwrap();
    assert_eq!(
        (empty.version.as_str(), empty.view_iri.as_str()),
        ("", VIEW)
    );
    let saved = http.update_diagram_state(&request("", 1.0)).await.unwrap();
    let read = http.read_diagram_state(VIEW).await.unwrap();
    assert_eq!(
        (read.version, read.state),
        (saved.version.clone(), request("", 1.0).state)
    );

    // Another client that read before the save is refused with the version to read again.
    assert_eq!(
        http.update_diagram_state(&request("", 5.0)).await,
        Err(DiagramCallError::Conflict {
            current_version: saved.version.clone()
        })
    );
    assert_eq!(
        http.read_diagram_state(VIEW).await.unwrap().state.pins[0].x,
        1.0,
        "nothing was overwritten"
    );
    assert!(matches!(
        http.read_diagram_state("not an iri").await,
        Err(DiagramCallError::Refused(_))
    ));

    // Access: the viewer reads but cannot change; no token and an unknown token get nothing.
    assert_eq!(
        viewer.read_diagram_state(VIEW).await.unwrap().version,
        saved.version
    );
    assert_eq!(
        viewer
            .update_diagram_state(&request(&saved.version, 7.0))
            .await,
        Err(DiagramCallError::NotAllowed)
    );
    for outsider in [&anonymous, &forged] {
        assert_eq!(
            outsider.read_diagram_state(VIEW).await,
            Err(DiagramCallError::NotAllowed)
        );
        assert_eq!(
            outsider
                .update_diagram_state(&request(&saved.version, 7.0))
                .await,
            Err(DiagramCallError::NotAllowed)
        );
    }
    assert_eq!(
        http.read_diagram_state(VIEW).await.unwrap().state.pins[0].x,
        1.0,
        "no refused write landed"
    );
    server.abort();
}
