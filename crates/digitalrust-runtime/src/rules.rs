//! Production rule evaluator (Aphrodites 1.16–1.19).
//!
//! Rules run in rounds. The first round looks at what changed from `before` to `after`; each
//! later round looks only at what the previous round's rules changed. Every rule of a round
//! sees the graph as the round started. Evaluation ends when a round fires nothing, and is
//! refused after [`MAX_ROUNDS`]. Either every rule change is kept or none is: on a refusal
//! `after` is left as it was given, and the caller rolls back the whole request (spec "Action 20").

use digitalrust_core::concept::Value;
use digitalrust_core::entity::ValueType;
use digitalrust_core::graph::Graph;
use digitalrust_core::id::Id;
use digitalrust_core::rule::{Condition, Expression, ProductionRule, Read, Scope, Trigger};
use digitalrust_core::validation::Refusal;

/// How many rounds of rules may trigger further rules before evaluation is refused.
pub const MAX_ROUNDS: usize = 8;

pub fn evaluate(
    rules: &[ProductionRule],
    before: &Graph,
    after: &mut Graph,
) -> Result<(), Refusal> {
    let mut previous = before.clone();
    let mut next = after.clone();
    let mut last_fired = "";
    for _ in 0..MAX_ROUNDS {
        let current = next.clone();
        let mut fired = false;
        for entity in current.entities() {
            let id = entity.id();
            for rule in rules {
                if !current.model().is_a(entity.entity_type(), rule.entity_type)
                    || !triggered(rule, &previous, &current, id)?
                {
                    continue;
                }
                check_scope(rule)?;
                if holds(&rule.condition, &current, id)? {
                    fire(rule, &current, &mut next, id)?;
                    fired = true;
                    last_fired = rule.key;
                }
            }
        }
        if !fired {
            *after = next;
            return Ok(());
        }
        previous = current;
    }
    Err(Refusal::RuleCycle(last_fired.to_owned()))
}

fn triggered(
    rule: &ProductionRule,
    previous: &Graph,
    current: &Graph,
    id: &Id,
) -> Result<bool, Refusal> {
    let Some(old) = previous.read(id) else {
        return Ok(rule.triggers.contains(&Trigger::Created));
    };
    for trigger in rule.triggers {
        let changed = match *trigger {
            Trigger::Created => false,
            Trigger::ValueChanged(name) => {
                old.get(name) != current.read(id).and_then(|e| e.get(name))
            }
            Trigger::RoleChanged(role) => {
                previous.related(id, role)? != current.related(id, role)?
            }
        };
        if changed {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A rule reads and changes only the entities it declares (1.16).
pub(crate) fn check_scope(rule: &ProductionRule) -> Result<(), Refusal> {
    let reads = rule.read_scopes().into_iter().map(|s| (s, rule.reads));
    let writes = rule.assignments.iter().map(|a| (a.on, rule.may_change));
    for (scope, declared) in reads.chain(writes) {
        if !declared.contains(&scope) {
            return Err(Refusal::OutOfScope {
                rule: rule.key.to_owned(),
                entity: match scope {
                    Scope::This => rule.entity_type,
                    Scope::Role(role) => role,
                }
                .to_owned(),
            });
        }
    }
    Ok(())
}

fn targets(graph: &Graph, id: &Id, scope: Scope) -> Result<Vec<Id>, Refusal> {
    match scope {
        Scope::This => Ok(vec![id.clone()]),
        Scope::Role(role) => graph.related(id, role),
    }
}

// shortcut: reads the first entity a role holds; right for to-one roles, define an aggregate before reading through to-many ones.
fn read(graph: &Graph, id: &Id, read: Read) -> Result<Option<Value>, Refusal> {
    match targets(graph, id, read.on)?.first() {
        Some(target) => graph.value(target, read.value),
        None => Ok(None),
    }
}

fn holds(condition: &Condition, graph: &Graph, id: &Id) -> Result<bool, Refusal> {
    Ok(match *condition {
        Condition::All(all) => {
            for c in all {
                if !holds(c, graph, id)? {
                    return Ok(false);
                }
            }
            true
        }
        Condition::IntLess(r, n) => matches!(read(graph, id, r)?, Some(Value::Int(i)) if i < n),
        Condition::IntBetween(r, lo, hi) => {
            matches!(read(graph, id, r)?, Some(Value::Int(i)) if (lo..=hi).contains(&i))
        }
        Condition::TextEmpty(r) => {
            matches!(read(graph, id, r)?, Some(Value::Text(t)) if t.is_empty())
        }
    })
}

/// Computes every assignment from `current`, then sets each through [`Graph::update`] so the usual checks run (1.19).
fn fire(rule: &ProductionRule, current: &Graph, next: &mut Graph, id: &Id) -> Result<(), Refusal> {
    let mut changes = Vec::new();
    for assignment in rule.assignments {
        let value = match assignment.to {
            Expression::Literal(literal) => literal.to_value(),
            Expression::Append(r, suffix) => match read(current, id, r)? {
                Some(Value::Text(text)) => Value::Text(text + suffix),
                _ => {
                    return Err(Refusal::WrongType {
                        value: r.value.to_owned(),
                        expected: ValueType::Text,
                    });
                }
            },
        };
        for target in targets(current, id, assignment.on)? {
            changes.push((target, assignment.value, value.clone()));
        }
    }
    for (target, name, value) in changes {
        next.update(&target, name, value)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use digitalrust_core::entity::{
        End, EntityType, Kind, Literal, Model, Relationship, Restriction, ValueDescriptor as V,
    };
    use digitalrust_core::graph::Related;
    use digitalrust_core::rule::{Assignment, RuleKind};

    static MODEL: Model = Model {
        types: &[
            EntityType {
                name: "Thing",
                extends: None,
                is_abstract: false,
                values: &[
                    V::integer("n"),
                    V::text("a"),
                    V::text("b").restricted(&[Restriction::MaxChars(3)]),
                ],
                value_references: &[],
            },
            EntityType {
                name: "Box",
                extends: None,
                is_abstract: false,
                values: &[V::text("a")],
                value_references: &[],
            },
        ],
        relationships: &[Relationship {
            name: "R",
            kind: Kind::Aggregation,
            parent: End {
                entity_type: "Box",
                role: "box",
                min: 0,
                max: Some(1),
                navigable: true,
            },
            child: End {
                entity_type: "Thing",
                role: "things",
                min: 0,
                max: None,
                navigable: true,
            },
        }],
    };

    const fn rule(
        triggers: &'static [Trigger],
        condition: Condition,
        assignments: &'static [Assignment],
    ) -> ProductionRule {
        ProductionRule {
            key: "test",
            kind: RuleKind::Production,
            statement: "",
            entity_type: "Thing",
            triggers,
            reads: &[Scope::This],
            may_change: &[Scope::This],
            condition,
            assignments,
        }
    }

    const ANY: Condition = Condition::All(&[]);

    fn text(graph: &Graph, id: &Id, name: &str) -> Value {
        graph.read(id).unwrap().get(name).unwrap().clone()
    }

    fn thing() -> (Graph, Id) {
        let mut g = Graph::new(&MODEL);
        let id = g.create("Thing", [], vec![]).unwrap();
        (g, id)
    }

    #[test]
    fn a_rule_change_triggers_the_next_round() {
        static RULES: [ProductionRule; 2] = [
            rule(
                &[Trigger::ValueChanged("a")],
                ANY,
                &[Assignment::this(
                    "b",
                    Expression::Literal(Literal::Text("ok")),
                )],
            ),
            rule(
                &[Trigger::ValueChanged("n")],
                ANY,
                &[Assignment::this(
                    "a",
                    Expression::Literal(Literal::Text("set")),
                )],
            ),
        ];
        let (before, id) = thing();
        let mut after = before.clone();
        after.update(&id, "n", Value::Int(1)).unwrap();
        evaluate(&RULES, &before, &mut after).unwrap();
        assert_eq!(text(&after, &id, "a"), Value::text("set"));
        assert_eq!(text(&after, &id, "b"), Value::text("ok"));
    }

    #[test]
    fn rules_that_keep_triggering_are_refused() {
        static RULES: [ProductionRule; 1] = [rule(
            &[Trigger::ValueChanged("a")],
            ANY,
            &[Assignment::this(
                "a",
                Expression::Append(Read::this("a"), "x"),
            )],
        )];
        let (before, id) = thing();
        let mut after = before.clone();
        after.update(&id, "a", Value::text("go")).unwrap();
        let kept = after.clone();
        assert_eq!(
            evaluate(&RULES, &before, &mut after),
            Err(Refusal::RuleCycle("test".into()))
        );
        assert_eq!(text(&after, &id, "a"), text(&kept, &id, "a"));
    }

    #[test]
    fn one_refused_assignment_keeps_none() {
        static RULES: [ProductionRule; 1] = [rule(
            &[Trigger::Created],
            ANY,
            &[
                Assignment::this("a", Expression::Literal(Literal::Text("kept?"))),
                Assignment::this("b", Expression::Literal(Literal::Text("too long"))),
            ],
        )];
        let before = Graph::new(&MODEL);
        let mut after = before.clone();
        let id = after.create("Thing", [], vec![]).unwrap();
        assert!(matches!(
            evaluate(&RULES, &before, &mut after),
            Err(Refusal::Restriction { .. })
        ));
        assert_eq!(text(&after, &id, "a"), Value::text(""));
    }

    #[test]
    fn reads_through_a_role_and_fires_when_the_role_changes() {
        static RULES: [ProductionRule; 1] = [ProductionRule {
            reads: &[Scope::This, Scope::Role("box")],
            ..rule(
                &[Trigger::RoleChanged("box")],
                Condition::TextEmpty(Read::through("box", "a")),
                &[Assignment::this(
                    "a",
                    Expression::Literal(Literal::Text("empty box")),
                )],
            )
        }];
        let (mut before, id) = thing();
        let full = before
            .create("Box", [("a", Value::text("full"))], vec![])
            .unwrap();
        let empty = before.create("Box", [], vec![]).unwrap();
        before.attach(&id, "box", &full).unwrap();
        let mut after = before.clone();
        after.replace(&id, "box", &empty).unwrap();
        evaluate(&RULES, &before, &mut after).unwrap();
        assert_eq!(text(&after, &id, "a"), Value::text("empty box"));

        // Created with the full box: the role did not change, so nothing fires.
        let mut after = before.clone();
        let other = after
            .create("Thing", [], vec![("box", Related::Existing(full))])
            .unwrap();
        evaluate(&RULES, &before, &mut after).unwrap();
        assert_eq!(text(&after, &other, "a"), Value::text(""));
    }

    #[test]
    fn undeclared_reads_and_writes_are_refused() {
        static READS: [ProductionRule; 1] = [rule(
            &[Trigger::Created],
            Condition::TextEmpty(Read::through("box", "a")),
            &[],
        )];
        static WRITES: [ProductionRule; 1] = [rule(
            &[Trigger::Created],
            ANY,
            &[Assignment {
                on: Scope::Role("box"),
                value: "a",
                to: Expression::Literal(Literal::Text("x")),
            }],
        )];
        for rules in [&READS, &WRITES] {
            let before = Graph::new(&MODEL);
            let mut after = before.clone();
            after.create("Thing", [], vec![]).unwrap();
            assert_eq!(
                evaluate(rules, &before, &mut after),
                Err(Refusal::OutOfScope {
                    rule: "test".into(),
                    entity: "box".into()
                })
            );
        }
    }
}
