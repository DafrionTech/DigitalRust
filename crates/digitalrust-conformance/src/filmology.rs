//! Filmology revision 2, hand-written: nine entity types and five relationships (Aphrodites reference §3–§4).
//! The pinned reference is `aphrodites/Aphrodites_3_Reference_Filmology.md`.

use digitalrust_core::entity::{
    End, EntityType, Kind, Literal, Model, Relationship, Restriction, ValueDescriptor as V,
    ValueReference,
};

const fn concrete(name: &'static str, extends: &'static str) -> EntityType {
    EntityType {
        name,
        extends: Some(extends),
        is_abstract: false,
        values: &[],
        value_references: &[],
    }
}

const fn end(entity_type: &'static str, role: &'static str, min: u32, max: Option<u32>) -> End {
    End {
        entity_type,
        role,
        min,
        max,
        navigable: true,
    }
}

pub static MODEL: Model = Model {
    types: &[
        EntityType {
            name: "EntityBase",
            extends: None,
            is_abstract: true,
            values: &[
                V::text("created").read_only(),
                V::text("creator").read_only(),
                V::text("lastEditor"),
                V::text("modified"),
            ],
            value_references: &[],
        },
        EntityType {
            name: "EntityBaseExtended",
            extends: Some("EntityBase"),
            is_abstract: true,
            values: &[V::text("name"), V::text("description")],
            value_references: &[],
        },
        EntityType {
            name: "Person",
            extends: Some("EntityBaseExtended"),
            is_abstract: true,
            values: &[V::text("surname"), V::text("birth"), V::text("nationality")],
            value_references: &[],
        },
        EntityType {
            name: "Image",
            extends: None,
            is_abstract: true,
            values: &[V::text("fileName")],
            value_references: &[],
        },
        EntityType {
            name: "Movie",
            extends: Some("EntityBaseExtended"),
            is_abstract: false,
            values: &[
                V::text("alias").restricted(&[Restriction::MaxChars(20)]),
                V::text("color"),
                V::text("country"),
                V::text("URL"),
                V::text("plot"),
                // Not 1 to 39, so the short_film_label rule does not apply to a default movie.
                V::integer("runtime"),
            ],
            value_references: &[ValueReference {
                name: "directorName",
                role: "director",
                value: "name",
            }],
        },
        concrete("Poster", "Image"),
        EntityType {
            name: "Date",
            extends: None,
            is_abstract: false,
            values: &[V::integer("year")
                .restricted(&[Restriction::Digits(4)])
                .default(Literal::Integer(2000))],
            value_references: &[],
        },
        concrete("Director", "Person"),
        concrete("Actor", "Person"),
    ],
    relationships: &[
        Relationship {
            name: "R1",
            kind: Kind::Composition,
            parent: end("Movie", "movie", 1, Some(1)),
            child: end("Poster", "primaryPoster", 1, Some(1)),
        },
        Relationship {
            name: "R2",
            kind: Kind::Aggregation,
            parent: end("Date", "releaseDate", 1, Some(1)),
            child: end("Movie", "released", 0, None),
        },
        Relationship {
            name: "R3",
            kind: Kind::Aggregation,
            parent: end("Date", "premiereDate", 0, Some(1)),
            child: end("Movie", "premiered", 0, None),
        },
        Relationship {
            name: "R4",
            kind: Kind::Aggregation,
            parent: end("Director", "director", 1, Some(1)),
            child: end("Movie", "movies", 0, None),
        },
        Relationship {
            name: "R5",
            kind: Kind::Association,
            parent: end("Movie", "appearsIn", 0, None),
            child: end("Actor", "cast", 0, None),
        },
    ],
};
