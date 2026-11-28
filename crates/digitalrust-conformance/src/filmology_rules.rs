//! Filmology's two production rules, owned by MovieController (Aphrodites reference §5).

use digitalrust_core::entity::Literal;
use digitalrust_core::rule::{
    Assignment, Condition, Expression, ProductionRule, Read, RuleKind, Scope, Trigger,
};

pub const SILENT_ERA_COLOR: ProductionRule = ProductionRule {
    key: "silent_era_color",
    kind: RuleKind::Production,
    statement: "When a movie is created or its release date changes: if the year of its release \
                date is before 1930 and its color is empty, set its color to \"black and white\".",
    entity_type: "Movie",
    triggers: &[Trigger::Created, Trigger::RoleChanged("releaseDate")],
    reads: &[Scope::This, Scope::Role("releaseDate")],
    may_change: &[Scope::This],
    condition: Condition::All(&[
        Condition::IntLess(Read::through("releaseDate", "year"), 1930),
        Condition::TextEmpty(Read::this("color")),
    ]),
    assignments: &[Assignment::this(
        "color",
        Expression::Literal(Literal::Text("black and white")),
    )],
};

pub const SHORT_FILM_LABEL: ProductionRule = ProductionRule {
    key: "short_film_label",
    kind: RuleKind::Production,
    statement: "When a movie is created or its runtime changes: if its runtime is from 1 to 39 \
                minutes, set its description to \"short film\" and set its alias to its name \
                followed by \" (short)\".",
    entity_type: "Movie",
    triggers: &[Trigger::Created, Trigger::ValueChanged("runtime")],
    reads: &[Scope::This],
    may_change: &[Scope::This],
    condition: Condition::IntBetween(Read::this("runtime"), 1, 39),
    assignments: &[
        Assignment::this(
            "description",
            Expression::Literal(Literal::Text("short film")),
        ),
        Assignment::this("alias", Expression::Append(Read::this("name"), " (short)")),
    ],
};

pub static RULES: [ProductionRule; 2] = [SILENT_ERA_COLOR, SHORT_FILM_LABEL];
