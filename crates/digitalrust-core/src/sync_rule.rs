//! Synchronization rules: versioned, declarative "when an action completes, where a condition
//! holds, then invoke an action" (concept design, arXiv 2508.14511). Plain data with a text form
//! that parses and renders canonically; see docs/Concepts_and_Synchronization.md.

use std::collections::BTreeSet;
use std::fmt;

use crate::concept::Value;

/// The rule-file format this build reads and writes.
pub const SYNC_FORMAT_VERSION: u32 = 1;
/// The most retries a rule may declare.
pub const MAX_RETRIES: u32 = 5;

/// A field of the completion that triggered the rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldRef {
    Input(String),
    Output(String),
}

/// A field reference or a literal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Operand {
    Field(FieldRef),
    Literal(Value),
}

/// `concept.name(arg=operand, ...)`: an action to invoke or a query to ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub concept: String,
    pub name: String,
    pub args: Vec<(String, Operand)>,
}

/// What a `where` clause compares.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Subject {
    Field(FieldRef),
    Query(Call),
}

/// `where subject = literal`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Condition {
    pub subject: Subject,
    pub expected: Value,
}

/// Which ending of the `when` action the rule matches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Ok,
    /// Any failure, or only the failure with this code.
    Err(Option<String>),
}

/// One synchronization rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncRule {
    pub id: String,
    pub version: u32,
    /// Traceability identifier of the model element the rule was generated from.
    pub trace: Option<String>,
    pub when_concept: String,
    pub when_action: String,
    pub outcome: Outcome,
    pub conditions: Vec<Condition>,
    pub then: Call,
    pub retries: u32,
}

fn arg_refs(call: &Call) -> impl Iterator<Item = &FieldRef> {
    call.args.iter().filter_map(|(_, op)| match op {
        Operand::Field(f) => Some(f),
        Operand::Literal(_) => None,
    })
}

impl SyncRule {
    fn field_refs(&self) -> Vec<&FieldRef> {
        let mut refs: Vec<&FieldRef> = arg_refs(&self.then).collect();
        for c in &self.conditions {
            match &c.subject {
                Subject::Field(f) => refs.push(f),
                Subject::Query(q) => refs.extend(arg_refs(q)),
            }
        }
        refs
    }
}

/// A rule file: the format version and its rules in file order.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct SyncRules {
    pub rules: Vec<SyncRule>,
}

/// A rule file that cannot be loaded. `line` is 1-based.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleError {
    pub line: usize,
    pub message: String,
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for RuleError {}

fn err<T>(line: usize, message: impl Into<String>) -> Result<T, RuleError> {
    Err(RuleError {
        line,
        message: message.into(),
    })
}

impl SyncRules {
    /// Parses a rule file and checks what can be checked without the concepts:
    /// format version, required clauses, unique ids, retry bound, no output on failure.
    pub fn parse(text: &str) -> Result<Self, RuleError> {
        let mut lines = text
            .lines()
            .enumerate()
            .map(|(i, l)| (i + 1, l.trim()))
            .filter(|(_, l)| !l.is_empty() && !l.starts_with('#'));

        let Some((n, header)) = lines.next() else {
            return err(1, "empty rule file");
        };
        let mut c = Cursor::new(header);
        if c.word() != "synchronization" {
            return err(n, "expected `synchronization <format version>`");
        }
        let version = c.int().map_err(|m| RuleError {
            line: n,
            message: m,
        })?;
        if version != i64::from(SYNC_FORMAT_VERSION) {
            return err(n, format!("unsupported format version {version}"));
        }
        c.end().map_err(|m| RuleError {
            line: n,
            message: m,
        })?;

        let mut rules = Vec::new();
        let mut ids = BTreeSet::new();
        let mut current: Option<(usize, Draft)> = None;
        for (n, line) in lines {
            let mut c = Cursor::new(line);
            let keyword = c.word();
            let keyword = keyword.as_str();
            let at = |m: String| RuleError {
                line: n,
                message: m,
            };
            if keyword == "rule" {
                if let Some((start, draft)) = current.take() {
                    rules.push(draft.finish(start)?);
                }
                let id = c.name().map_err(at)?;
                if !ids.insert(id.clone()) {
                    return err(n, format!("rule {id} is declared twice"));
                }
                let version = c.int().map_err(at)?;
                c.end().map_err(at)?;
                let version = u32::try_from(version)
                    .ok()
                    .filter(|v| *v >= 1)
                    .ok_or_else(|| at(format!("rule {id}: version must be a positive integer")))?;
                current = Some((n, Draft::new(id, version)));
                continue;
            }
            let Some((_, draft)) = current.as_mut() else {
                return err(n, "expected `rule <id> <version>`");
            };
            draft.clause(keyword, &mut c).map_err(at)?;
            c.end().map_err(at)?;
        }
        if let Some((start, draft)) = current.take() {
            rules.push(draft.finish(start)?);
        }
        Ok(Self { rules })
    }
}

struct Draft {
    id: String,
    version: u32,
    trace: Option<String>,
    when: Option<(String, String, Outcome)>,
    conditions: Vec<Condition>,
    then: Option<Call>,
    retries: Option<u32>,
}

impl Draft {
    fn new(id: String, version: u32) -> Self {
        Self {
            id,
            version,
            trace: None,
            when: None,
            conditions: Vec::new(),
            then: None,
            retries: None,
        }
    }

    fn clause(&mut self, keyword: &str, c: &mut Cursor) -> Result<(), String> {
        let id = &self.id;
        match keyword {
            "trace" if self.trace.is_none() => self.trace = Some(c.rest()),
            "when" if self.when.is_none() => {
                let (concept, action) = c.path()?;
                let outcome = match c.word().as_str() {
                    "ok" => Outcome::Ok,
                    "err" => match c.word() {
                        code if code.is_empty() => Outcome::Err(None),
                        code => Outcome::Err(Some(code)),
                    },
                    _ => return Err(format!("rule {id}: `when` ends with `ok` or `err [code]`")),
                };
                self.when = Some((concept, action, outcome));
            }
            "where" => {
                let subject = c.subject()?;
                c.expect('=')?;
                let expected = c.literal()?;
                self.conditions.push(Condition { subject, expected });
            }
            "then" if self.then.is_none() => self.then = Some(c.call()?),
            "retries" if self.retries.is_none() => {
                let n = c.int()?;
                self.retries = u32::try_from(n)
                    .ok()
                    .filter(|n| *n <= MAX_RETRIES)
                    .map(Some)
                    .ok_or_else(|| format!("rule {id}: retries must be 0 to {MAX_RETRIES}"))?;
            }
            "trace" | "when" | "then" | "retries" => {
                return Err(format!("rule {id}: `{keyword}` appears twice"));
            }
            other => return Err(format!("rule {id}: unknown clause `{other}`")),
        }
        Ok(())
    }

    fn finish(self, line: usize) -> Result<SyncRule, RuleError> {
        let Some((when_concept, when_action, outcome)) = self.when else {
            return err(line, format!("rule {} has no `when`", self.id));
        };
        let Some(then) = self.then else {
            return err(line, format!("rule {} has no `then`", self.id));
        };
        let rule = SyncRule {
            id: self.id,
            version: self.version,
            trace: self.trace,
            when_concept,
            when_action,
            outcome,
            conditions: self.conditions,
            then,
            retries: self.retries.unwrap_or(0),
        };
        if matches!(rule.outcome, Outcome::Err(_))
            && rule
                .field_refs()
                .into_iter()
                .any(|f| matches!(f, FieldRef::Output(_)))
        {
            return err(
                line,
                format!("rule {} reads output of a failed action", rule.id),
            );
        }
        Ok(rule)
    }
}

/// Canonical text: one rule file always renders to the same bytes.
impl fmt::Display for SyncRules {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "synchronization {SYNC_FORMAT_VERSION}")?;
        for r in &self.rules {
            writeln!(f)?;
            writeln!(f, "rule {} {}", r.id, r.version)?;
            if let Some(t) = &r.trace {
                writeln!(f, "  trace {t}")?;
            }
            let outcome = match &r.outcome {
                Outcome::Ok => "ok".to_owned(),
                Outcome::Err(None) => "err".to_owned(),
                Outcome::Err(Some(code)) => format!("err {code}"),
            };
            writeln!(f, "  when {}.{} {outcome}", r.when_concept, r.when_action)?;
            for c in &r.conditions {
                match &c.subject {
                    Subject::Field(fr) => writeln!(f, "  where {} = {}", Show(fr), c.expected)?,
                    Subject::Query(q) => writeln!(f, "  where {} = {}", Show(q), c.expected)?,
                }
            }
            writeln!(f, "  then {}", Show(&r.then))?;
            if r.retries > 0 {
                writeln!(f, "  retries {}", r.retries)?;
            }
        }
        Ok(())
    }
}

struct Show<'a, T>(&'a T);

impl fmt::Display for Show<'_, FieldRef> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            FieldRef::Input(n) => write!(f, "input.{n}"),
            FieldRef::Output(n) => write!(f, "output.{n}"),
        }
    }
}

impl fmt::Display for Show<'_, Call> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}(", self.0.concept, self.0.name)?;
        for (i, (name, op)) in self.0.args.iter().enumerate() {
            if i > 0 {
                f.write_str(", ")?;
            }
            match op {
                Operand::Field(fr) => write!(f, "{name}={}", Show(fr))?,
                Operand::Literal(v) => write!(f, "{name}={v}")?,
            }
        }
        f.write_str(")")
    }
}

/// A character cursor over one line of a rule file.
struct Cursor {
    chars: Vec<char>,
    pos: usize,
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

impl Cursor {
    fn new(line: &str) -> Self {
        Self {
            chars: line.chars().collect(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.chars.get(self.pos).is_some_and(|c| c.is_whitespace()) {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<char> {
        self.skip_ws();
        self.chars.get(self.pos).copied()
    }

    /// The next keyword or code, or "" when there is none.
    fn word(&mut self) -> String {
        self.take_name()
    }

    fn take_name(&mut self) -> String {
        self.skip_ws();
        let start = self.pos;
        while self.chars.get(self.pos).copied().is_some_and(is_name) {
            self.pos += 1;
        }
        self.chars[start..self.pos].iter().collect()
    }

    fn name(&mut self) -> Result<String, String> {
        let n = self.take_name();
        if n.is_empty() {
            Err("expected a name".to_owned())
        } else {
            Ok(n)
        }
    }

    fn rest(&mut self) -> String {
        self.skip_ws();
        let s: String = self.chars[self.pos..].iter().collect();
        self.pos = self.chars.len();
        s.trim_end().to_owned()
    }

    fn expect(&mut self, c: char) -> Result<(), String> {
        if self.peek() == Some(c) {
            self.pos += 1;
            Ok(())
        } else {
            Err(format!("expected `{c}`"))
        }
    }

    fn end(&mut self) -> Result<(), String> {
        match self.peek() {
            None => Ok(()),
            Some(c) => Err(format!("unexpected `{c}`")),
        }
    }

    fn int(&mut self) -> Result<i64, String> {
        self.skip_ws();
        let start = self.pos;
        if self.chars.get(self.pos) == Some(&'-') {
            self.pos += 1;
        }
        while self.chars.get(self.pos).is_some_and(char::is_ascii_digit) {
            self.pos += 1;
        }
        let s: String = self.chars[start..self.pos].iter().collect();
        s.parse().map_err(|_| "expected an integer".to_owned())
    }

    fn path(&mut self) -> Result<(String, String), String> {
        let a = self.name()?;
        self.expect('.')?;
        Ok((a, self.name()?))
    }

    fn field(first: String, second: String) -> Result<FieldRef, String> {
        match first.as_str() {
            "input" => Ok(FieldRef::Input(second)),
            "output" => Ok(FieldRef::Output(second)),
            _ => Err(format!(
                "`{first}.{second}` is neither input.<field> nor output.<field>"
            )),
        }
    }

    fn subject(&mut self) -> Result<Subject, String> {
        let (a, b) = self.path()?;
        if self.peek() == Some('(') {
            Ok(Subject::Query(self.args(a, b)?))
        } else {
            Ok(Subject::Field(Self::field(a, b)?))
        }
    }

    fn call(&mut self) -> Result<Call, String> {
        let (a, b) = self.path()?;
        self.args(a, b)
    }

    fn args(&mut self, concept: String, name: String) -> Result<Call, String> {
        self.expect('(')?;
        let mut args: Vec<(String, Operand)> = Vec::new();
        if self.peek() == Some(')') {
            self.pos += 1;
        } else {
            loop {
                let key = self.name()?;
                if args.iter().any(|(k, _)| *k == key) {
                    return Err(format!("argument {key} given twice"));
                }
                self.expect('=')?;
                args.push((key, self.operand()?));
                match self.peek() {
                    Some(',') => self.pos += 1,
                    Some(')') => {
                        self.pos += 1;
                        break;
                    }
                    _ => return Err("expected `,` or `)`".to_owned()),
                }
            }
        }
        Ok(Call {
            concept,
            name,
            args,
        })
    }

    fn operand(&mut self) -> Result<Operand, String> {
        match self.peek() {
            Some(c) if c == '"' || c == '-' || c.is_ascii_digit() => {
                Ok(Operand::Literal(self.literal()?))
            }
            _ => {
                let save = self.pos;
                let a = self.name()?;
                if a == "true" || a == "false" {
                    self.pos = save;
                    return Ok(Operand::Literal(self.literal()?));
                }
                self.expect('.')?;
                Ok(Operand::Field(Self::field(a, self.name()?)?))
            }
        }
    }

    fn literal(&mut self) -> Result<Value, String> {
        match self.peek() {
            Some('"') => {
                self.pos += 1;
                let mut s = String::new();
                loop {
                    let Some(c) = self.chars.get(self.pos).copied() else {
                        return Err("unterminated text".to_owned());
                    };
                    self.pos += 1;
                    match c {
                        '"' => return Ok(Value::Text(s)),
                        '\\' => {
                            let e = self.chars.get(self.pos).copied();
                            self.pos += 1;
                            s.push(match e {
                                Some('"') => '"',
                                Some('\\') => '\\',
                                Some('n') => '\n',
                                _ => return Err("unknown escape".to_owned()),
                            });
                        }
                        c => s.push(c),
                    }
                }
            }
            Some(c) if c == '-' || c.is_ascii_digit() => Ok(Value::Int(self.int()?)),
            _ => match self.take_name().as_str() {
                "true" => Ok(Value::Bool(true)),
                "false" => Ok(Value::Bool(false)),
                _ => Err("expected a literal: text, integer, true or false".to_owned()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"synchronization 1

rule notify-team 2
  trace model:sync-7
  when checklist.complete ok
  where output.team = "red"
  where notify.has_members(team=output.team) = true
  then notify.send(team=output.team, task=input.task, text="Task \"done\"", urgent=false, level=-3)
  retries 2

rule reopen-unsent 1
  when notify.send err no_recipients
  then checklist.reopen(task=input.task)
"#;

    #[test]
    fn a_rule_file_renders_back_to_the_same_bytes() {
        let rules = SyncRules::parse(SAMPLE).expect("sample parses");
        assert_eq!(rules.rules.len(), 2);
        assert_eq!(rules.to_string(), SAMPLE);
        assert_eq!(SyncRules::parse(&rules.to_string()), Ok(rules));
    }

    fn rejected(text: &str) -> RuleError {
        SyncRules::parse(text).expect_err("rule file must be refused")
    }

    #[test]
    fn invalid_rule_files_are_refused_with_the_line() {
        assert_eq!(
            rejected("synchronization 2\n").message,
            "unsupported format version 2"
        );
        assert_eq!(rejected("rule a 1\n").line, 1);
        assert!(
            rejected("synchronization 1\nrule a 1\n  then b.c()\n")
                .message
                .contains("no `when`")
        );
        assert!(
            rejected("synchronization 1\nrule a 1\n  when b.c ok\n")
                .message
                .contains("no `then`")
        );
        let e = rejected("synchronization 1\nrule a 1\n  when b.c ok\n  then b.d(x=nope)\n");
        assert_eq!(e.line, 4);
        assert!(
            rejected("synchronization 1\nrule a 1\n  when b.c ok\n  then b.d()\n  retries 9\n")
                .message
                .contains("retries")
        );
        assert!(
            rejected("synchronization 1\nrule a 1\n  when b.c ok\n  then b.d()\n  retries 1\n  retries 5\n")
                .message
                .contains("appears twice")
        );
        assert!(
            rejected("synchronization 1\nrule a 0\n  when b.c ok\n  then b.d()\n")
                .message
                .contains("version")
        );
        assert!(
            rejected("synchronization 1\nrule a 1\n  when b.c err\n  then b.d(x=output.y)\n")
                .message
                .contains("output of a failed")
        );
        let twice = "synchronization 1\nrule a 1\n  when b.c ok\n  then b.d()\nrule a 2\n  when b.c ok\n  then b.d()\n";
        assert_eq!(rejected(twice).line, 5);
        assert!(
            rejected("synchronization 1\nrule a 1\n  when b.c ok\n  then b.d(x=1, x=2)\n")
                .message
                .contains("twice")
        );
        assert!(
            rejected("synchronization 1\nrule a 1\n  when b.c ok\n  then b.d(x=\"open)\n")
                .message
                .contains("unterminated")
        );
        assert!(
            rejected("synchronization 1\nrule a 1\n  when b.c maybe\n  then b.d()\n")
                .message
                .contains("ok")
        );
    }
}
