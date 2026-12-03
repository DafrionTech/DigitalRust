//! Writes every catalogue notation's example as SVG: `cargo run --example catalogue_svg -- DIR`.

use dionysus_visualization::architecture::{Notation, svg};
use dionysus_visualization::models::example;

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "catalogue-svg".into()));
    std::fs::create_dir_all(&dir).expect("the output folder can be made");
    for n in Notation::ALL {
        match example(n) {
            Ok(f) => {
                let path = dir.join(format!("{}.svg", n.key()));
                std::fs::write(&path, svg(&f)).expect("the SVG can be written");
                println!("{}{}", path.display(), if f.notes.is_empty() { String::new() } else { format!("  notes: {:?}", f.notes) });
            }
            Err(e) => println!("{}: {e}", n.word()),
        }
    }
}
