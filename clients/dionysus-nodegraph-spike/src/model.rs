//! A generated graph shaped like RDO's: every object and every relationship has its own identity,
//! a relationship has a type, an owner and an optional role at each end, and two objects may have
//! several relationships with different owners. Test data; no RDO code and no network.

use dionysus_visualization::{Graph, fixtures};

pub struct Object {
    pub id: String,
    pub name: String,
    pub twin: String,
}

pub struct Relationship {
    pub id: String,
    /// Indices into [`Rdo::objects`].
    pub from: usize,
    pub to: usize,
    pub kind: &'static str,
    pub roles: Option<(&'static str, &'static str)>,
    pub owner: String,
}

pub struct Rdo {
    pub objects: Vec<Object>,
    pub relationships: Vec<Relationship>,
    /// The same graph for Dionysus's layout, and each node's cluster (here: its twin).
    pub graph: Graph,
    pub cluster: Vec<String>,
}

const KINDS: [(&str, Option<(&str, &str)>); 4] = [("reports to", Some(("report", "manager"))), ("owns", Some(("owner", "asset"))), ("located in", None), ("supplies", Some(("supplier", "customer")))];
/// Names in scripts a viewer must draw, on the first objects.
const NAMES: [&str; 6] = ["Halifax hub", "Полевой узел", "東京中継局", "محطة الشمال", "Relais Montréal", "ศูนย์กลาง"];

/// `n` objects in `twins` twins, about 1.5 relationships each, plus a second relationship with
/// another owner beside every fifth one and a third beside every tenth.
pub fn generate(n: usize, twins: usize) -> Rdo {
    let (graph, cluster) = fixtures::clustered(n, twins, 7);
    let objects = graph.nodes.iter().enumerate().map(|(i, x)| Object { id: x.id.clone(), name: NAMES.get(i).map_or_else(|| x.name.replace("Star", "Object"), |s| (*s).to_owned()), twin: cluster[i].replace("Cluster", "Twin") }).collect();
    let mut relationships = Vec::new();
    for (i, e) in graph.edges.iter().enumerate() {
        let copies = 1 + usize::from(i % 5 == 0) + usize::from(i % 10 == 0);
        for c in 0..copies {
            let (kind, roles) = KINDS[(i + c) % KINDS.len()];
            // The second runs the other way, as an independent statement may.
            let (from, to) = if c == 1 { (e.to, e.from) } else { (e.from, e.to) };
            let owner = if c == 0 { &cluster[from] } else { &cluster[(i + c * 3) % n] };
            relationships.push(Relationship { id: format!("r-{i:05}-{c}"), from, to, kind, roles, owner: owner.replace("Cluster", "Twin") });
        }
    }
    Rdo { objects, relationships, graph, cluster }
}
