//! A generated Dionysus client of a CRUD-only application (ADR-019): the model, the description
//! and `main`, as a generator emits them. Built by `cargo test`; run it against the application's
//! server with `cargo run --example crud_client -- --server http://127.0.0.1:8080`.

use digitalrust_core::entity::{End, EntityType, Kind, Model, Relationship, ValueDescriptor};
use dionysus_ui_rune::{AppDescription, Options, run};

static MODEL: Model = Model {
    types: &[
        EntityType {
            name: "Author",
            extends: None,
            is_abstract: false,
            values: &[ValueDescriptor::text("name")],
            value_references: &[],
        },
        EntityType {
            name: "Book",
            extends: None,
            is_abstract: false,
            values: &[
                ValueDescriptor::text("title"),
                ValueDescriptor::integer("year"),
            ],
            value_references: &[],
        },
    ],
    relationships: &[Relationship {
        name: "R1",
        kind: Kind::Aggregation,
        parent: End {
            entity_type: "Author",
            role: "author",
            min: 0,
            max: Some(1),
            navigable: true,
        },
        child: End {
            entity_type: "Book",
            role: "books",
            min: 0,
            max: None,
            navigable: true,
        },
    }],
};

pub fn description() -> AppDescription {
    AppDescription::crud(
        "Library",
        "library",
        &MODEL,
        "LibraryController",
        &["Book", "Author"],
    )
}

fn main() -> std::process::ExitCode {
    match run(description(), Options::from_args()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::from(2)
        }
    }
}
