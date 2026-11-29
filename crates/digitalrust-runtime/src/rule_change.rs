//! Changing a rule's content while the component runs (Aphrodites 6.1–6.3).
//!
//! DigitalRust writes changeable rule content as the declared rule's condition and assignments
//! ([`Content`]), over the same terms a rule is declared with: `less`, `between`, `empty` and `all`
//! conditions, and literal or `append` values. Its JSON form is read by
//! `digitalrust_codecs::package::rule_content`, for example
//! `{"if": [{"less": ["releaseDate.year", 1935]}, {"empty": "color"}], "set": {"color": "black and white"}}`.
//! The rule's key, entity type, triggers, reads and may-change stay as declared, so new content can
//! only re-tune what the rule already does.
//!
//! A host gives the component's [`LiveSettings`] its declared rules and that reader with
//! [`LiveSettings::with_rules`], and the component evaluates [`LiveSettings::rules`] once per
//! request, so one request sees one rule version. The change engine hands every authentic,
//! allowed L2 package to [`apply`]: the rule must be listed in the manifest's `control.rules`
//! (6.2), and the new content must stay within what the rule declares and within the model
//! (1.16, 1.17, 6.3). Otherwise the package is refused and the old content stays. Settings and
//! rules share one revision, which an applied rule change moves on.

use crate::configuration::{LiveSettings, SettingsRegistry};
use digitalrust_core::entity::{Model, ValueDescriptor, ValueType};
use digitalrust_core::manifest::{Control, Package};
use digitalrust_core::rule::{Condition, Content, Expression, ProductionRule, Read, Scope};
use digitalrust_core::validation::check_value;
use std::sync::Arc;

/// Reads rule content as written in a package, or says why it is not DigitalRust rule content.
pub type ContentReader = fn(&str) -> Result<Content, String>;

impl LiveSettings {
    /// The component's declared `rules` on `model`, in effect from now on and changeable by key,
    /// with new content read by `read`.
    pub fn with_rules(
        mut self,
        model: &'static Model,
        rules: &[ProductionRule],
        read: ContentReader,
    ) -> Self {
        self.current
            .get_mut()
            .unwrap_or_else(|e| e.into_inner())
            .rules = rules.into();
        self.rule_content = Some((model, read));
        self
    }

    /// The rules in effect now. Take them once per request, so one request sees one rule version.
    pub fn rules(&self) -> Arc<[ProductionRule]> {
        self.read().rules.clone()
    }
}

/// Puts `content` of rule `key` in `rules` again at a start. It was checked when its package was
/// applied; it is read again with the reader of `live`.
pub(crate) fn restore(
    live: &LiveSettings,
    rules: &mut [ProductionRule],
    key: &str,
    content: &str,
) -> Result<(), String> {
    let (Some(rule), Some((_, read))) =
        (rules.iter_mut().find(|r| r.key == key), live.rule_content)
    else {
        return Err(format!("the component has no changeable rule `{key}`"));
    };
    *rule = rule.with(read(content)?);
    Ok(())
}

/// Checks the rule content of the L2 `package` and, when it is allowed, puts it in effect with the
/// package's revision, both at once. Answers the settings unchanged, for the engine to keep.
pub(crate) fn apply(
    live: &LiveSettings,
    control: &Control,
    package: &Package,
) -> Result<SettingsRegistry, String> {
    let change = package
        .rule
        .as_ref()
        .ok_or("a class L2 package names a rule")?;
    let key = &change.key;
    if !control.rules.iter().any(|r| &r.key == key) {
        return Err(format!(
            "the manifest does not let the twin change rule `{key}`"
        ));
    }
    let rules = live.rules();
    let (Some(i), Some((model, read))) =
        (rules.iter().position(|r| r.key == key), live.rule_content)
    else {
        return Err(format!("the component has no changeable rule `{key}`"));
    };
    let content = read(&change.content)
        .map_err(|reason| format!("the content of rule `{key}` cannot be read: {reason}"))?;
    let candidate = rules[i].with(content);
    crate::rules::check_scope(&candidate)
        .map_err(|refusal| format!("the new content is refused: {refusal}"))?;
    fits(model, &candidate).map_err(|reason| format!("the new content is refused: {reason}"))?;

    let mut next = rules.to_vec();
    next[i] = candidate;
    let mut current = live.current.write().unwrap_or_else(|e| e.into_inner());
    (current.revision, current.rules) = (package.brings.clone(), next.into());
    Ok(current
        .settings
        .changed(&[])
        .expect("no change cannot fail"))
}

/// Every value the rule reads or sets is one the model gives its entity, of the type the rule uses
/// it as, so the content needs no new type, value or relationship (1.17) and cannot fail at every
/// request for a wrong type.
fn fits(model: &Model, rule: &ProductionRule) -> Result<(), String> {
    let descriptor = |on: Scope, value: &str| -> Result<&'static ValueDescriptor, String> {
        let ty = match on {
            Scope::This => rule.entity_type,
            Scope::Role(role) => {
                model
                    .side(rule.entity_type, role)
                    .map_err(|e| e.to_string())?
                    .far
                    .entity_type
            }
        };
        model.values(ty).find(|d| d.name == value).ok_or(format!(
            "`{ty}` has no value `{value}`: a new value is a change of the model, which arrives as a new build"
        ))
    };
    let typed = |read: Read, ty: ValueType| {
        let d = descriptor(read.on, read.value)?;
        if d.ty != ty {
            return Err(format!("`{}` is not {ty:?}", read.value));
        }
        Ok(())
    };
    fn reads(condition: &Condition, out: &mut Vec<(Read, ValueType)>) {
        match *condition {
            Condition::All(all) => all.iter().for_each(|c| reads(c, out)),
            Condition::IntLess(r, _) | Condition::IntBetween(r, ..) => {
                out.push((r, ValueType::Integer))
            }
            Condition::TextEmpty(r) => out.push((r, ValueType::Text)),
        }
    }
    let mut used = Vec::new();
    reads(&rule.condition, &mut used);
    for (read, ty) in used {
        typed(read, ty)?;
    }
    for a in rule.assignments {
        let d = descriptor(a.on, a.value)?;
        if d.read_only {
            return Err(format!("`{}` is read-only", a.value));
        }
        match a.to {
            Expression::Literal(literal) => {
                check_value(d, &literal.to_value()).map_err(|e| e.to_string())?
            }
            Expression::Append(read, _) => {
                typed(read, ValueType::Text)?;
                if d.ty != ValueType::Text {
                    return Err(format!("`{}` is not Text", a.value));
                }
            }
        }
    }
    Ok(())
}
