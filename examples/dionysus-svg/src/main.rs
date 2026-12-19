//! Draws a flowchart from this program's own data with the published `dionysus-visualization`
//! crate, writes it as SVG, then lays out a graph and answers a click on it.
//!
//! `cargo run -- OUT_DIR` (default `out`).

use dionysus_visualization::architecture::{Notation, svg};
use dionysus_visualization::flow::{Arrow, Flow, Step, StepKind, flow};
use dionysus_visualization::{Item, Selection, Viewport, fixtures, layout};

fn step(id: &str, label: &str, kind: StepKind) -> Step {
    Step {
        id: id.into(),
        label: label.into(),
        kind,
        ..Step::default()
    }
}

fn arrow(from: &str, to: &str, label: &str) -> Arrow {
    Arrow {
        id: format!("{from}-{to}"),
        from: from.into(),
        to: to.into(),
        label: label.into(),
        ..Arrow::default()
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "out".into()));
    std::fs::create_dir_all(&out)?;

    // 1. A catalogue diagram from your own snapshot.
    let release = Flow {
        title: "Release approval".into(),
        steps: vec![
            step("start", "Change ready", StepKind::Start),
            step("test", "Run the tests", StepKind::Action),
            step("pass", "All pass?", StepKind::Decision),
            step("fix", "Fix the failures", StepKind::Action),
            step("ship", "Publish the release", StepKind::Action),
            step("end", "Released", StepKind::End),
        ],
        arrows: vec![
            arrow("start", "test", ""),
            arrow("test", "pass", ""),
            arrow("pass", "ship", "yes"),
            arrow("pass", "fix", "no"),
            arrow("fix", "test", ""),
            arrow("ship", "end", ""),
        ],
        ..Flow::default()
    };
    let figure = flow(Notation::Flowchart, &release)?;
    let path = out.join("release-approval.svg");
    std::fs::write(&path, svg(&figure))?;
    println!(
        "{}: {} blocks, {} wires",
        path.display(),
        figure.blocks.len(),
        figure.wires.len()
    );
    for note in &figure.notes {
        println!("  note: {note}");
    }

    // 2. A graph's layout and a press on it, as a renderer's event loop would do.
    let graph = fixtures::small();
    let placed = layout(&graph);
    let view = Viewport::fit((800.0, 600.0), &placed.bounds);
    let mut selection = Selection::default();
    let at = view.to_screen(placed.nodes[0].center());
    match selection.press(&placed, &view, at) {
        Some(Item::Node(i)) => {
            println!("pressed {}:", graph.nodes[i].name);
            for row in graph.properties(Item::Node(i)) {
                println!("  {}: {}", row.name, row.value);
            }
        }
        other => println!("pressed {other:?}"),
    }
    Ok(())
}
