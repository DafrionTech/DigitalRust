//! Labelled fixture models for the linked catalogue, where no real model has the data.
//!
//! Fixture models for the linked catalogue (ADR-023 step 9): for every notation [`crate::linked`]
//! builds, a small model (elements, property values, relationships) and the role bindings a saved
//! diagram of it would carry. They are fixtures, not anyone's architecture: every element IRI is
//! `urn:fixture:…`, every title says "(fixture)", and the proof uses them only where the EuroCom
//! twin does not assert what a notation needs.

use std::collections::BTreeMap;

use digitalrust_view::{BindingDirection, BindingSpec, CustomBinding, MemoryModel, ModelElementV1, ModelRelationshipV1, RoleName};

use crate::architecture::Notation;

/// One fixture diagram: its notation, title, saved bindings and parameters, and model.
#[derive(Clone, Debug)]
pub struct Fixture {
    /// The diagram type.
    pub notation: Notation,
    /// Ends in "(fixture)".
    pub title: String,
    /// The role bindings a saved definition of it would carry.
    pub bindings: Vec<CustomBinding>,
    /// The parameters that definition would carry.
    pub parameters: BTreeMap<String, String>,
    /// The elements and relationships it is drawn from.
    pub model: MemoryModel,
}

/// A fixture element type, `urn:fixture:class:<name>`.
pub fn class(name: &str) -> String {
    format!("urn:fixture:class:{name}")
}

/// A fixture property, `urn:fixture:prop:<name>`: bindings name properties by IRI.
pub fn prop(name: &str) -> String {
    format!("urn:fixture:prop:{name}")
}

/// A fixture relationship type, `urn:fixture:rel:<name>`.
pub fn rel(name: &str) -> String {
    format!("urn:fixture:rel:{name}")
}

struct F {
    key: &'static str,
    fx: Fixture,
}

impl F {
    fn new(n: Notation, title: &str) -> F {
        F { key: n.key(), fx: Fixture { notation: n, title: format!("{title} (fixture)"), bindings: Vec::new(), parameters: BTreeMap::new(), model: MemoryModel::default() } }
    }

    fn bind(mut self, role: &str, classes: &[&str], binding: BindingSpec) -> F {
        self.fx.bindings.push(CustomBinding { role: RoleName::new(role).expect("a snake_case role"), class_iris: classes.iter().map(|c| class(c)).collect(), binding });
        self
    }

    fn res(self, role: &str, classes: &[&str]) -> F {
        self.bind(role, classes, BindingSpec::Resource {})
    }

    fn prop(self, role: &str, classes: &[&str], predicate: &str) -> F {
        self.bind(role, classes, BindingSpec::Property { predicate: prop(predicate) })
    }

    /// A relationship role; `out` when the bound element is the relationship's source.
    fn link_role(self, role: &str, classes: &[&str], ty: &str, out: bool) -> F {
        self.bind(role, classes, BindingSpec::Relationship { relationship_type: rel(ty), direction: if out { BindingDirection::Outgoing } else { BindingDirection::Incoming } })
    }

    fn param(mut self, k: &str, v: &str) -> F {
        self.fx.parameters.insert(k.into(), v.into());
        self
    }

    fn iri(&self, slug: &str) -> String {
        format!("urn:fixture:{}:{slug}", self.key)
    }

    fn el(mut self, slug: &str, c: &str, label: &str, props: &[(&str, &str)]) -> F {
        let iri = self.iri(slug);
        self.fx.model.elements.push(ModelElementV1 { iri, kind: class(c), label: label.into(), properties: props.iter().map(|(k, v)| (prop(k), (*v).into())).collect() });
        self
    }

    fn ln(self, ty: &str, from: &str, to: &str, label: &str) -> F {
        self.ln_props(ty, from, to, label, &[])
    }

    fn ln_props(mut self, ty: &str, from: &str, to: &str, label: &str, props: &[(&str, &str)]) -> F {
        let (s, t) = (self.iri(from), self.iri(to));
        let iri = format!("urn:fixture:{}:rel:{from}:{ty}:{to}", self.key);
        self.fx.model.relationships.push(ModelRelationshipV1 { iri, kind: rel(ty), source: s, target: t, label: label.into(), properties: props.iter().map(|(k, v)| (prop(k), (*v).into())).collect() });
        self
    }
}

/// The fixture of `n`, for every notation [`crate::linked::build`] draws.
pub fn fixture(n: Notation) -> Option<Fixture> {
    use Notation::*;
    let f = F::new(n, n.word());
    let f = match n {
        Architecture | HighLevel => f
            .res("component", &["service", "store"])
            .res("scope", &["zone"])
            .link_role("contains", &["zone"], "contains", true)
            .link_role("link", &["service"], "calls", true)
            .el("edge", "zone", "Edge", &[])
            .el("core", "zone", "Core", &[])
            .el("web", "service", "Web shop", &[])
            .el("orders", "service", "Orders", &[])
            .el("db", "store", "Orders DB", &[])
            .ln("contains", "edge", "web", "")
            .ln("contains", "core", "orders", "")
            .ln("contains", "core", "db", "")
            .ln("calls", "web", "orders", "REST")
            .ln("calls", "orders", "db", "SQL"),
        CurrentState => f
            .res("component", &["app"])
            .prop("group", &["app"], "ApplicationType")
            .link_role("link", &["app"], "feeds", true)
            .el("crm", "app", "CRM", &[("ApplicationType", "Packaged")])
            .el("billing", "app", "Billing", &[("ApplicationType", "Custom")])
            .el("portal", "app", "Portal", &[("ApplicationType", "Custom")])
            .ln("feeds", "crm", "billing", "accounts")
            .ln("feeds", "portal", "crm", "leads"),
        Deployment => f
            .res("scope", &["zone"])
            .res("component", &["host"])
            .link_role("contains", &["zone"], "hosts", true)
            .link_role("artifact", &["host"], "runs", true)
            .el("dc", "zone", "Data centre", &[])
            .el("h1", "host", "app-01", &[])
            .el("h2", "host", "db-01", &[])
            .el("a1", "app", "Orders service", &[])
            .el("a2", "app", "PostgreSQL", &[])
            .ln("hosts", "dc", "h1", "")
            .ln("hosts", "dc", "h2", "")
            .ln("runs", "h1", "a1", "")
            .ln("runs", "h2", "a2", ""),
        Nested => f
            .res("scope", &["unit"])
            .res("component", &["team"])
            .link_role("contains", &["unit"], "contains", true)
            .el("org", "unit", "Engineering", &[])
            .el("plat", "unit", "Platform", &[])
            .el("sre", "team", "SRE", &[])
            .el("data", "team", "Data", &[])
            .ln("contains", "org", "plat", "")
            .ln("contains", "plat", "sre", "")
            .ln("contains", "org", "data", ""),
        Layers => f
            .res("scope", &["layer"])
            .prop("tag", &["layer"], "level")
            .prop("note", &["layer"], "technology")
            .el("ui", "layer", "User interface", &[("level", "L3"), ("technology", "Rune")])
            .el("domain", "layer", "Domain", &[("level", "L2"), ("technology", "concepts")])
            .el("store", "layer", "Storage", &[("level", "L1"), ("technology", "SQLite")]),
        Medallion => f
            .res("scope", &["tier"])
            .prop("tag", &["tier"], "bucket")
            .prop("fact", &["tier"], "Format")
            .link_role("link", &["tier"], "promotes", true)
            .el("raw", "tier", "Raw", &[("bucket", "raw"), ("Format", "CSV")])
            .el("clean", "tier", "Cleaned", &[("bucket", "clean"), ("Format", "Iceberg")])
            .el("agg", "tier", "Aggregated", &[("bucket", "agg"), ("Format", "Iceberg")])
            .ln("promotes", "raw", "clean", "")
            .ln("promotes", "clean", "agg", ""),
        Integration => f
            .res("scope", &["sources", "platform", "consumers"])
            .res("component", &["system"])
            .link_role("contains", &["sources", "platform", "consumers"], "contains", true)
            .link_role("link", &["system"], "feeds", true)
            .el("src", "sources", "Sources", &[])
            .el("plat", "platform", "Data platform", &[])
            .el("con", "consumers", "Consumers", &[])
            .el("db", "system", "Databases", &[])
            .el("lake", "system", "Lake", &[])
            .el("bi", "system", "BI", &[])
            .ln("contains", "src", "db", "")
            .ln("contains", "plat", "lake", "")
            .ln("contains", "con", "bi", "")
            .ln("feeds", "db", "lake", "JDBC")
            .ln("feeds", "lake", "bi", "SQL"),
        Sbgn => f
            .res("scope", &["compartment"])
            .res("component", &["species", "enzyme", "process"])
            .prop("kind", &["species", "enzyme", "process"], "sbgn")
            .prop("tag", &["species", "enzyme", "process"], "ref")
            .link_role("contains", &["compartment"], "contains", true)
            .link_role("link", &["species", "enzyme", "process"], "consumption", true)
            .link_role("link", &["species", "enzyme", "process"], "production", true)
            .link_role("link", &["species", "enzyme", "process"], "modulation", true)
            .el("cyt", "compartment", "Cytosol", &[])
            .el("a", "species", "β-carotene", &[("sbgn", "simple chemical"), ("ref", "")])
            .el("e", "enzyme", "CCD1", &[("sbgn", "macromolecule"), ("ref", "")])
            .el("v", "process", "cleavage", &[("sbgn", "process"), ("ref", "v1")])
            .el("b", "species", "β-ionone", &[("sbgn", "simple chemical"), ("ref", "")])
            .ln("contains", "cyt", "a", "")
            .ln("contains", "cyt", "e", "")
            .ln("contains", "cyt", "v", "")
            .ln("contains", "cyt", "b", "")
            .ln("consumption", "a", "v", "")
            .ln("modulation", "e", "v", "")
            .ln("production", "v", "b", ""),
        StockFlow => f
            .res("scope", &["sector"])
            .res("component", &["level", "rate", "boundary"])
            .prop("kind", &["level", "rate", "boundary"], "sd")
            .link_role("contains", &["sector"], "contains", true)
            .link_role("link", &["level", "rate", "boundary"], "flow", true)
            .link_role("link", &["level", "rate", "boundary"], "influence", true)
            .el("town", "sector", "Town", &[])
            .el("src", "boundary", "births source", &[("sd", "cloud")])
            .el("births", "rate", "births", &[("sd", "flow")])
            .el("pop", "level", "Population", &[("sd", "stock")])
            .ln("contains", "town", "src", "")
            .ln("contains", "town", "births", "")
            .ln("contains", "town", "pop", "")
            .ln("flow", "src", "births", "")
            .ln("flow", "births", "pop", "")
            .ln("influence", "pop", "births", ""),
        Schema => f
            .res("table", &["table"])
            .link_role("key", &["table"], "references", true)
            .el("customers", "table", "customers", &[])
            .el("orders", "table", "orders", &[])
            .ln("references", "customers", "orders", "customer_id"),
        Dependency => f
            .res("node", &["package"])
            .link_role("depends", &["package"], "depends", true)
            .el("web", "package", "web", &[])
            .el("api", "package", "api", &[])
            .el("core", "package", "core", &[])
            .ln("depends", "web", "api", "")
            .ln("depends", "api", "core", "")
            .ln("depends", "web", "core", ""),
        Trace => f
            .res("requirement", &["requirement"])
            .link_role("derives", &["requirement"], "derives", true)
            .link_role("satisfies", &["requirement"], "satisfies", false)
            .link_role("verifies", &["requirement"], "verifies", false)
            .prop("statement", &["requirement"], "statement")
            .prop("text", &["source", "design", "test"], "text")
            .el("r1", "requirement", "REQ-1", &[("statement", "Every account signs in with a second factor.")])
            .el("r2", "requirement", "REQ-2", &[("statement", "Sessions end after 15 minutes idle.")])
            .el("pol", "source", "POL-7", &[("text", "Access policy")])
            .el("d3", "design", "D-3", &[("text", "Sign-in service")])
            .el("t11", "test", "T-11", &[("text", "Second-factor test")])
            .ln("derives", "r1", "pol", "")
            .ln("derives", "r2", "pol", "")
            .ln("satisfies", "d3", "r1", "")
            .ln("satisfies", "d3", "r2", "")
            .ln("verifies", "t11", "r1", ""),
        Matrix => f
            .res("row", &["component"])
            .res("column", &["role"])
            .link_role("access", &["role"], "grants", true)
            .el("store", "component", "Object store", &[])
            .el("query", "component", "Query engine", &[])
            .el("admins", "role", "Admins", &[])
            .el("analysts", "role", "Analysts", &[])
            .ln("grants", "admins", "store", "Admin")
            .ln("grants", "admins", "query", "Admin")
            .ln("grants", "analysts", "query", "Read"),
        Sequence => f
            .res("participant", &["actor", "service"])
            .link_role("message", &["actor", "service"], "sends", true)
            .el("user", "actor", "User", &[])
            .el("app", "service", "Web app", &[])
            .el("idp", "service", "Identity provider", &[])
            .ln("sends", "user", "app", "open dashboard")
            .ln("sends", "app", "idp", "redirect to sign in")
            .ln("sends", "idp", "app", "authorization code"),
        Kanban => f
            .res("card", &["item"])
            .prop("column", &["item"], "status")
            .param("columns", "Backlog, In progress, Done")
            .el("a", "item", "Export to CSV", &[("status", "Backlog")])
            .el("b", "item", "Search filters", &[("status", "In progress")])
            .el("c", "item", "Sign-in page", &[("status", "Done")]),
        StoryMap => f
            .res("card", &["activity", "story"])
            .prop("column", &["activity", "story"], "activity")
            .prop("row", &["activity", "story"], "release")
            .param("rows", "Backbone, Release 1, Release 2")
            .el("find", "activity", "Find a restaurant", &[("activity", "Find"), ("release", "Backbone")])
            .el("pay", "activity", "Pay", &[("activity", "Pay"), ("release", "Backbone")])
            .el("search", "story", "Search by name", &[("activity", "Find"), ("release", "Release 1")])
            .el("card", "story", "Pay by card", &[("activity", "Pay"), ("release", "Release 1")])
            .el("wallet", "story", "Pay with wallet", &[("activity", "Pay"), ("release", "Release 2")]),
        ServiceBlueprint => f
            .res("card", &["action", "step"])
            .prop("column", &["action", "step"], "moment")
            .prop("row", &["action", "step"], "lane")
            .link_role("link", &["action", "step"], "leads", true)
            .param("rows", "Customer, Frontstage, Backstage")
            .param("columns", "Arrive, Stay")
            .el("in", "action", "Check in", &[("moment", "Arrive"), ("lane", "Customer")])
            .el("key", "step", "Receptionist hands key", &[("moment", "Arrive"), ("lane", "Frontstage")])
            .el("room", "step", "Room assigned", &[("moment", "Arrive"), ("lane", "Backstage")])
            .el("order", "action", "Order room service", &[("moment", "Stay"), ("lane", "Customer")])
            .ln("leads", "in", "key", ""),
        EventModeling => f
            .res("card", &["screen", "command", "event"])
            .prop("column", &["screen", "command", "event"], "slice")
            .prop("row", &["screen", "command", "event"], "kind")
            .link_role("link", &["screen", "command", "event"], "leads", true)
            .param("rows", "Screens, Commands, Events")
            .param("columns", "Register, Confirm")
            .el("form", "screen", "Registration form", &[("slice", "Register"), ("kind", "Screens")])
            .el("cmd", "command", "Register attendee", &[("slice", "Register"), ("kind", "Commands")])
            .el("ev", "event", "Attendee registered", &[("slice", "Confirm"), ("kind", "Events")])
            .ln("leads", "form", "cmd", "")
            .ln("leads", "cmd", "ev", ""),
        Tree => f
            .res("node", &["page"])
            .link_role("parent", &["page"], "contains", false)
            .el("docs", "page", "Documentation", &[])
            .el("start", "page", "Getting started", &[])
            .el("guides", "page", "Guides", &[])
            .el("deploy", "page", "Deploy", &[])
            .ln("contains", "docs", "start", "")
            .ln("contains", "docs", "guides", "")
            .ln("contains", "guides", "deploy", ""),
        OrgChart => f
            .res("node", &["person"])
            .prop("note", &["person"], "role")
            .link_role("parent", &["person"], "reports", true)
            .el("cto", "person", "Maria Rossi", &[("role", "CTO")])
            .el("plat", "person", "Jon Park", &[("role", "Head of platform")])
            .el("prod", "person", "Aisha Bello", &[("role", "Head of product")])
            .ln("reports", "plat", "cto", "")
            .ln("reports", "prod", "cto", ""),
        Pyramid => f
            .res("level", &["stage"])
            .prop("value", &["stage"], "visitors")
            .el("visit", "stage", "Visited", &[("visitors", "12000")])
            .el("signup", "stage", "Started sign-up", &[("visitors", "3400")])
            .el("first", "stage", "First project", &[("visitors", "1100")]),
        Venn => f
            .res("set", &["field"])
            .res("member", &["skill"])
            .link_role("in_set", &["skill"], "in", true)
            .el("maths", "field", "Maths", &[])
            .el("code", "field", "Code", &[])
            .el("stats", "skill", "Statistics", &[])
            .el("ml", "skill", "Machine learning", &[])
            .el("sw", "skill", "Software", &[])
            .ln("in", "stats", "maths", "")
            .ln("in", "ml", "maths", "")
            .ln("in", "ml", "code", "")
            .ln("in", "sw", "code", ""),
        Treemap => f
            .res("part", &["cost"])
            .prop("value", &["cost"], "amount")
            .prop("group", &["cost"], "area")
            .param("unit", "k€")
            .el("web", "cost", "Web servers", &[("amount", "18"), ("area", "Compute")])
            .el("batch", "cost", "Batch jobs", &[("amount", "9"), ("area", "Compute")])
            .el("store", "cost", "Object store", &[("amount", "12"), ("area", "Storage")]),
        Fishbone => f
            .res("effect", &["effect"])
            .res("category", &["category"])
            .res("cause", &["cause"])
            .link_role("causes", &["cause"], "under", true)
            .el("late", "effect", "Releases ship late", &[])
            .el("tools", "category", "Tools", &[])
            .el("process", "category", "Process", &[])
            .el("flaky", "cause", "Flaky tests", &[])
            .el("slow", "cause", "Slow CI", &[])
            .el("qa", "cause", "Late QA", &[])
            .ln("under", "flaky", "tools", "")
            .ln("under", "slow", "tools", "")
            .ln("under", "qa", "process", ""),
        Flywheel => f
            .res("stage", &["stage"])
            .res("hub", &["hub"])
            .link_role("next", &["stage"], "leads", true)
            .el("growth", "hub", "Growth", &[])
            .el("sellers", "stage", "More sellers", &[])
            .el("choice", "stage", "More choice", &[])
            .el("buyers", "stage", "More buyers", &[])
            .ln("leads", "sellers", "choice", "")
            .ln("leads", "choice", "buyers", "")
            .ln("leads", "buyers", "sellers", ""),
        Timeline => f
            .res("event", &["milestone"])
            .prop("date", &["milestone"], "startDate")
            .el("beta", "milestone", "Beta opens", &[("startDate", "2025-01-15")])
            .el("ga", "milestone", "1.0 released", &[("startDate", "2025-06-10")])
            .el("eu", "milestone", "EU region", &[("startDate", "2025-09-01")]),
        Gantt => f
            .res("task", &["task"])
            .prop("start", &["task"], "startDate")
            .prop("end", &["task"], "finishDate")
            .prop("phase", &["task"], "phase")
            .link_role("after", &["task"], "precedes", true)
            .el("research", "task", "User research", &[("startDate", "2025-01-01"), ("finishDate", "2025-04-01"), ("phase", "Discover")])
            .el("build", "task", "Front-end build", &[("startDate", "2025-04-01"), ("finishDate", "2025-10-01"), ("phase", "Build")])
            .ln("precedes", "research", "build", ""),
        ScheduleNetwork => f
            .res("activity", &["activity"])
            .prop("duration", &["activity"], "days")
            .link_role("after", &["activity"], "precedes", true)
            .el("permit", "activity", "Permit", &[("days", "10")])
            .el("found", "activity", "Foundations", &[("days", "6")])
            .el("frame", "activity", "Frame", &[("days", "8")])
            .ln("precedes", "permit", "found", "")
            .ln("precedes", "found", "frame", ""),
        Steps => f
            .res("step", &["step"])
            .prop("order", &["step"], "position")
            .prop("state", &["step"], "state")
            .el("create", "step", "Create account", &[("position", "1"), ("state", "done")])
            .el("verify", "step", "Verify email", &[("position", "2"), ("state", "current")])
            .el("invite", "step", "Invite your team", &[("position", "3")]),
        GitGraph => f
            .res("commit", &["commit"])
            .prop("branch", &["commit"], "branch")
            .prop("order", &["commit"], "position")
            .prop("tag", &["commit"], "tag")
            .link_role("parent", &["commit"], "parent", true)
            .el("c1", "commit", "Initial commit", &[("branch", "main"), ("position", "1")])
            .el("c2", "commit", "Start search", &[("branch", "feature"), ("position", "2")])
            .el("c3", "commit", "Merge search", &[("branch", "main"), ("position", "3"), ("tag", "v1.0")])
            .ln("parent", "c2", "c1", "")
            .ln("parent", "c3", "c1", "")
            .ln("parent", "c3", "c2", ""),
        UserJourney => f
            .res("moment", &["moment"])
            .prop("stage", &["moment"], "stage")
            .prop("feeling", &["moment"], "feeling")
            .prop("note", &["moment"], "pain")
            .prop("order", &["moment"], "position")
            .param("persona", "Business traveller")
            .el("book", "moment", "Book online", &[("stage", "Plan"), ("feeling", "1"), ("position", "1")])
            .el("queue", "moment", "Queue at desk", &[("stage", "Pick up"), ("feeling", "-2"), ("pain", "40 minutes"), ("position", "2")])
            .el("drive", "moment", "Drive away", &[("stage", "Drive"), ("feeling", "2"), ("position", "3")]),
        Bar | Line | Radar | Polar | Waterfall => {
            let f = f.res("category", &["channel"]).prop("value", &["channel"], "Q1").prop("order", &["channel"], "position");
            let f = if matches!(n, Bar | Line | Radar) { f.prop("value", &["channel"], "Q2") } else { f };
            f.el("email", "channel", "Email", &[("Q1", "420"), ("Q2", "380"), ("position", "1")])
                .el("chat", "channel", "Chat", &[("Q1", "310"), ("Q2", "460"), ("position", "2")])
                .el("phone", "channel", "Phone", &[("Q1", if n == Waterfall { "-180" } else { "180" }), ("Q2", "150"), ("position", "3")])
                .param("unit", "tickets")
        }
        Scatter => f
            .res("item", &["city"])
            .prop("x", &["city"], "cost")
            .prop("y", &["city"], "quality")
            .el("lis", "city", "Lisbon", &[("cost", "1800"), ("quality", "72")])
            .el("vie", "city", "Vienna", &[("cost", "2500"), ("quality", "86")])
            .el("zur", "city", "Zurich", &[("cost", "4200"), ("quality", "88")]),
        Heatmap => f
            .res("row", &["day"])
            .prop("value", &["day"], "morning")
            .prop("value", &["day"], "evening")
            .param("unit", "visits")
            .el("mon", "day", "Mon", &[("morning", "80"), ("evening", "40")])
            .el("tue", "day", "Tue", &[("morning", "85"), ("evening", "95")]),
        Sankey => f
            .res("node", &["source", "use"])
            .prop("value", &["flow"], "kWh")
            .link_role("flow", &["source"], "supplies", true)
            .param("unit", "kWh")
            .el("solar", "source", "Solar", &[])
            .el("grid", "source", "Grid", &[])
            .el("home", "use", "Home", &[])
            .ln_props("supplies", "solar", "home", "", &[("kWh", "180")])
            .ln_props("supplies", "grid", "home", "", &[("kWh", "220")]),
        UnitGrid => f
            .res("part", &["answer"])
            .prop("count", &["answer"], "respondents")
            .el("yes", "answer", "Yes", &[("respondents", "58")])
            .el("no", "answer", "No", &[("respondents", "15")]),
        Quadrant => f
            .res("item", &["feature"])
            .prop("x", &["feature"], "effort")
            .prop("y", &["feature"], "value")
            .param("top_left", "Quick wins")
            .param("top_right", "Big bets")
            .el("csv", "feature", "CSV export", &[("effort", "1"), ("value", "7")])
            .el("sso", "feature", "SSO", &[("effort", "8"), ("value", "9")])
            .el("dark", "feature", "Dark mode", &[("effort", "2"), ("value", "3")])
            .el("audit", "feature", "Audit log", &[("effort", "5"), ("value", "6")]),
        Wardley => f
            .res("capability", &["capability"])
            .prop("visibility", &["capability"], "visibility")
            .prop("evolution", &["capability"], "evolution")
            .link_role("needs", &["capability"], "needs", true)
            .el("cup", "capability", "Cup of tea", &[("visibility", "0.9"), ("evolution", "0.8")])
            .el("kettle", "capability", "Kettle", &[("visibility", "0.4"), ("evolution", "0.6")])
            .el("power", "capability", "Power", &[("visibility", "0.1"), ("evolution", "0.95")])
            .ln("needs", "cup", "kettle", "")
            .ln("needs", "kettle", "power", ""),
        Exploded => f
            .res("part", &["part"])
            .prop("order", &["part"], "position")
            .prop("width", &["part"], "width")
            .prop("depth", &["part"], "depth")
            .prop("height", &["part"], "height")
            .el("lid", "part", "Lid", &[("position", "1"), ("width", "4"), ("depth", "3"), ("height", "0.4")])
            .el("board", "part", "Circuit board", &[("position", "2"), ("width", "3.4"), ("depth", "2.4"), ("height", "0.3")])
            .el("base", "part", "Base", &[("position", "3"), ("width", "4"), ("depth", "3"), ("height", "1")]),
        Plan => f
            .res("room", &["room"])
            .prop("x", &["room"], "x")
            .prop("y", &["room"], "y")
            .prop("width", &["room"], "width")
            .prop("depth", &["room"], "depth")
            .el("living", "room", "Living", &[("x", "0"), ("y", "0"), ("width", "6"), ("depth", "4.5")])
            .el("kitchen", "room", "Kitchen", &[("x", "6"), ("y", "0"), ("width", "3.5"), ("depth", "4.5")]),
        Delta | Flowchart | Swimlane | Process | DataFlow | StateMachine => return None,
    };
    Some(f.fx)
}
