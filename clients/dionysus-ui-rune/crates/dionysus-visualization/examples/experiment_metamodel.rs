//! Export the proposed ADR-030 metamodel with Dionysus's UML class renderer.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use dionysus_visualization::class::{ClassModel, svg};
use dionysus_visualization::{Layout, Part, Point, Rect, labels};

const DESIGN: [(&str, f32, f32); 7] = [
    ("parameter", 135.0, 65.0),
    ("variable", 135.0, 340.0),
    ("template", 455.0, 160.0),
    ("definition", 805.0, 160.0),
    ("intervention", 1160.0, 160.0),
    ("hypothesis", 455.0, 420.0),
    ("measurement", 805.0, 420.0),
];

const EXECUTION: [(&str, f32, f32); 7] = [
    ("definition", 135.0, 200.0),
    ("batch", 510.0, 200.0),
    ("run", 840.0, 200.0),
    ("result", 1175.0, 200.0),
    ("sweep", 510.0, 430.0),
    ("intervention", 840.0, 425.0),
    ("comparison", 1175.0, 430.0),
];

fn main() -> Result<(), Box<dyn Error>> {
    let view = std::env::args().nth(1);
    let positions = match view.as_deref() {
        Some("design") => DESIGN,
        Some("execution") => EXECUTION,
        _ => return Err("choose design or execution".into()),
    };
    let positions: BTreeMap<_, _> = positions
        .into_iter()
        .map(|(id, x, y)| (id, Point { x, y }))
        .collect();

    let model = ClassModel::from_text(include_str!(
        "../../../../../docs/simulation/experiment-metamodel.uml"
    ))?;
    let hidden: BTreeSet<_> = model
        .classes
        .iter()
        .filter(|class| !positions.contains_key(class.id.as_str()))
        .map(|class| class.id.clone())
        .collect();
    let mut graph = model.graph(&BTreeSet::new()).without(&hidden);
    if view.as_deref() == Some("execution") {
        graph
            .edges
            .retain(|edge| edge.id != "definition-intervention");
    }
    let nodes: Vec<_> = graph
        .nodes
        .iter()
        .map(|node| {
            let center = positions[node.id.as_str()];
            let (w, h) = node.size;
            Rect {
                x: center.x - w / 2.0,
                y: center.y - h / 2.0,
                w,
                h,
            }
        })
        .collect();
    let edges = graph
        .edges
        .iter()
        .map(|edge| {
            let (from, to) = (nodes[edge.from], nodes[edge.to]);
            [from.port(to.center()), to.port(from.center())]
        })
        .collect();
    let bounds = nodes
        .iter()
        .copied()
        .reduce(|left, right| left.union(&right))
        .unwrap();
    let layout = Layout {
        nodes,
        edges,
        bounds,
    };
    let mut edge_labels = labels(&graph, &layout);
    edge_labels
        .retain(|label| label.part != Part::Name || !graph.edges[label.edge].name.is_empty());
    for label in edge_labels
        .iter_mut()
        .filter(|label| label.part == Part::Name)
    {
        label.text.clone_from(&graph.edges[label.edge].name);
        label.rect.y -= 12.0;
    }
    print!("{}", svg(&graph, &layout, &edge_labels));
    Ok(())
}
