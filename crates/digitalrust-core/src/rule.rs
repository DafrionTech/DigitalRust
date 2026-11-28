//! Rule declarations: statement, entities read, entities changed (Aphrodites 1.16–1.19).
//!
//! Declarations are `'static` so generated code can emit them as constants. A rule can only
//! set values, so it cannot change what an entity is or how entities relate (1.17).

use crate::entity::Literal;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RuleKind {
    /// "If this holds, change that" (1.18).
    Production,
}

/// An entity a rule reaches from the one it applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The entity the rule applies to.
    This,
    /// The entities reached through this role.
    Role(&'static str),
}

/// What makes a rule look at an entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Created,
    ValueChanged(&'static str),
    /// The entities held on this role changed.
    RoleChanged(&'static str),
}

/// A value read from an entity in scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    pub on: Scope,
    pub value: &'static str,
}

impl Read {
    pub const fn this(value: &'static str) -> Self {
        Self {
            on: Scope::This,
            value,
        }
    }

    pub const fn through(role: &'static str, value: &'static str) -> Self {
        Self {
            on: Scope::Role(role),
            value,
        }
    }
}

/// A condition holds only when the values it reads exist and have the type it compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    All(&'static [Condition]),
    IntLess(Read, i64),
    /// Both bounds included.
    IntBetween(Read, i64, i64),
    TextEmpty(Read),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expression {
    Literal(Literal),
    /// The text of a value followed by a literal.
    Append(Read, &'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub on: Scope,
    pub value: &'static str,
    pub to: Expression,
}

impl Assignment {
    pub const fn this(value: &'static str, to: Expression) -> Self {
        Self {
            on: Scope::This,
            value,
            to,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProductionRule {
    pub key: &'static str,
    pub kind: RuleKind,
    pub statement: &'static str,
    /// Applies to entities of this type or a type extending it.
    pub entity_type: &'static str,
    pub triggers: &'static [Trigger],
    pub reads: &'static [Scope],
    pub may_change: &'static [Scope],
    pub condition: Condition,
    pub assignments: &'static [Assignment],
}

impl ProductionRule {
    /// Every scope the rule reads from, in its condition and its assignments.
    pub fn read_scopes(&self) -> Vec<Scope> {
        let mut out = Vec::new();
        collect_reads(&self.condition, &mut out);
        out.extend(self.assignments.iter().filter_map(|a| match a.to {
            Expression::Append(read, _) => Some(read.on),
            Expression::Literal(_) => None,
        }));
        out
    }
}

fn collect_reads(condition: &Condition, out: &mut Vec<Scope>) {
    match condition {
        Condition::All(all) => all.iter().for_each(|c| collect_reads(c, out)),
        Condition::IntLess(read, _)
        | Condition::IntBetween(read, ..)
        | Condition::TextEmpty(read) => out.push(read.on),
    }
}
