//! Writes every catalogue notation's example as SVG, and every figure of the two example system
//! dynamics studies at month 12, wide and narrow: `cargo run --example catalogue_svg -- DIR`.

use dionysus_visualization::architecture::{Notation, svg};
use dionysus_visualization::models::example;
use dionysus_visualization::study::{self, Focus, figures};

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
    for (s, scenario) in [(study::licensing::study(), "replace-18"), (study::reservoir::study(), "restricted")] {
        for (form, width) in [("", 940.0), ("-narrow", 360.0)] {
            let mut f = Focus { width, ..Focus::new(&s) };
            f.pick(&s, scenario);
            f.seek(&s, 12.0);
            let names = std::iter::once(&s.id).chain(s.treatments.iter().map(|t| &t.id)).chain(s.overviews.iter().map(|o| &o.id));
            for (name, fig) in names.zip(figures(&s, &f).expect("the example studies add up")) {
                let path = dir.join(format!("study-{name}{form}.svg"));
                std::fs::write(&path, svg(&fig)).expect("the SVG can be written");
                println!("{}", path.display());
            }
        }
    }
}
