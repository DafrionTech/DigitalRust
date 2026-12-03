//! ADR-023 step 8: a diagram linked to the Customer Inquiry model on a server. The client adds
//! existing model elements to a saved diagram, reads them back with the relationships among
//! them, searches the model, and proposes changes that the host answers; a stale writer and a
//! caller without rights change nothing.
use digitalrust_axum::{Callers, DiagramAccess, ModelAccess};
use digitalrust_client_http::{DiagramCallError, Http};
use digitalrust_conformance::customer_inquiry_model::{self as ci, FLOW_VIEW};
use digitalrust_runtime::iam::Caller;
use digitalrust_view::{
    DiagramCreateRequest, DiagramMembersAddRequest, MemoryDiagramStore, ModelProposalAnswer,
    ModelProposalRequest, ModelProposalV1,
};
use std::sync::Arc;

fn add(expected: &str, resources: &[&str]) -> DiagramMembersAddRequest {
    DiagramMembersAddRequest {
        schema_version: "1.0".into(),
        iri: FLOW_VIEW.into(),
        expected_version: expected.into(),
        resources: resources.iter().map(|r| (*r).to_owned()).collect(),
    }
}

#[tokio::test]
async fn a_diagram_links_to_the_model_and_the_host_answers_changes() {
    let editor_only = |caller: &Caller, write: bool| match caller {
        Caller::Named(name) => name == "editor" || (name == "viewer" && !write),
        Caller::Anonymous => false,
    };
    let access: DiagramAccess = Arc::new(move |caller, _, write| editor_only(caller, write));
    let model: ModelAccess = Arc::new(move |caller, write| editor_only(caller, write));
    let callers = Callers::default()
        .with("editor-token", "editor")
        .with("viewer-token", "viewer");
    let app: axum::Router = digitalrust_axum::diagram_model(
        Arc::new(MemoryDiagramStore::default()),
        Arc::new(ci::source()),
        access,
        model,
    )
    .layer(axum::Extension(callers));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let http = Http::new(address.to_string()).token("editor-token");
    let viewer = Http::new(address.to_string()).token("viewer-token");

    let created = http
        .create_diagram(&DiagramCreateRequest {
            schema_version: "1.0".into(),
            iri: FLOW_VIEW.into(),
            diagram_type: "flowchart".into(),
            resources: vec![ci::SERVICE.into()],
            bindings: vec![],
            parameters: Default::default(),
        })
        .await
        .unwrap();
    assert!(
        matches!(
            http.create_diagram(&DiagramCreateRequest {
                schema_version: "1.0".into(),
                iri: FLOW_VIEW.into(),
                diagram_type: "flowchart".into(),
                resources: vec![ci::SERVICE.into()],
                bindings: vec![],
                parameters: Default::default()
            })
            .await,
            Err(DiagramCallError::Conflict { .. })
        ),
        "defined once"
    );
    assert_eq!(
        http.read_diagram(FLOW_VIEW)
            .await
            .unwrap()
            .definition
            .unwrap()
            .diagram_type()
            .as_str(),
        "flowchart"
    );
    let first = http
        .add_diagram_members(&add(
            &created.version,
            &[ci::LGICUS01, ci::LGICDB01, ci::RULE_104],
        ))
        .await
        .unwrap();
    let model = http.read_diagram_model(FLOW_VIEW).await.unwrap();
    assert_eq!(
        model
            .elements
            .iter()
            .map(|e| e.label.as_str())
            .collect::<Vec<_>>(),
        [
            "Customer Inquiry CICS Service",
            "LGICUS01",
            "LGICDB01",
            "LGICUS01 MAINLINE return guard L104"
        ]
    );
    assert_eq!(
        model.relationships.len(),
        2,
        "the call and the owned rule; nothing outside the members"
    );
    assert_eq!(model.members_version, first.version);

    // A stale writer, an element the model does not have, and a viewer are all refused.
    assert!(matches!(
        http.add_diagram_members(&add(&created.version, &[ci::TABLE]))
            .await,
        Err(DiagramCallError::Conflict { .. })
    ));
    assert!(matches!(
        http.add_diagram_members(&add(
            &first.version,
            &["urn:dafrion:demo:genapp:program:NOPE"]
        ))
        .await,
        Err(DiagramCallError::Refused(_))
    ));
    assert_eq!(
        viewer
            .add_diagram_members(&add(&first.version, &[ci::TABLE]))
            .await,
        Err(DiagramCallError::NotAllowed)
    );
    assert!(
        viewer.read_diagram_model(FLOW_VIEW).await.is_ok(),
        "a viewer reads"
    );

    let found = http.search_model("customer", 10).await.unwrap();
    assert!(found.elements.iter().any(|e| e.iri == ci::RECORD));

    // The host refuses what its rule does not allow, then accepts the missing service call.
    let ask = |rev: &str, p: ModelProposalV1| ModelProposalRequest {
        schema_version: "1.0".into(),
        expected_revision: rev.into(),
        proposal: p,
    };
    let call = |s: &str, t: &str| ModelProposalV1::CreateRelationship {
        relationship_kind: ci::rel("dActionKey"),
        source: s.into(),
        target: t.into(),
        label: "invokes".into(),
    };
    assert!(matches!(
        http.propose_model_change(&ask("1", call(ci::SERVICE, ci::SERVICE)))
            .await
            .unwrap(),
        ModelProposalAnswer::Refused { .. }
    ));
    assert_eq!(
        viewer
            .propose_model_change(&ask("1", call(ci::SERVICE, ci::LGICUS01)))
            .await,
        Err(DiagramCallError::NotAllowed)
    );
    let ModelProposalAnswer::Accepted { revision, .. } = http
        .propose_model_change(&ask("1", call(ci::SERVICE, ci::LGICUS01)))
        .await
        .unwrap()
    else {
        panic!("accepted")
    };
    assert_eq!(revision, "2");
    assert_eq!(
        http.read_diagram_model(FLOW_VIEW)
            .await
            .unwrap()
            .relationships
            .len(),
        3,
        "the new relationship is read back"
    );
    // Deleting an element the host allows takes it out of the saved diagram too.
    let ModelProposalAnswer::Accepted { removed_from, .. } = http
        .propose_model_change(&ask(
            "2",
            ModelProposalV1::DeleteElement {
                element: ci::RULE_104.into(),
            },
        ))
        .await
        .unwrap()
    else {
        panic!("accepted")
    };
    assert_eq!(removed_from, vec![FLOW_VIEW.to_owned()]);
    assert!(
        !http
            .read_diagram_members(FLOW_VIEW)
            .await
            .unwrap()
            .resources
            .iter()
            .any(|r| r == ci::RULE_104)
    );
    server.abort();
}
