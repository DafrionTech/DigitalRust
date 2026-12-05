//! The interactive crate map (#177, #178) from a crate-map JSON file, offline:
//! `cargo run --example crate_map -- [MAP.json] [--svg OUT.svg]`. Without a path it loads the
//! fixture `examples/crate_map/fixture.json`. `--svg` writes the map, its busiest crate selected,
//! as SVG and exits. Scenes for `--snap`: `crate` selects the busiest crate (the one that both
//! uses and is used by the most); `deep` turns function deep view on and selects the busiest
//! function the same way; `light`, `crate-light` and `deep-light` are the same in Enterprise Light.

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_ui_rune::architecture_view::{ArchitectureView, HasArchitectureView};
use dionysus_ui_rune::crate_map_view::{self, CrateMapView, HasCrateMapView};
use dionysus_ui_rune::render::Skin;
use dionysus_visualization::crate_map::CrateMap;
use rune::{AppSpec, Cx, El, col};

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/examples/crate_map/fixture.json"
);

struct Page {
    map: CrateMapView,
    look: Look,
}

impl HasArchitectureView for Page {
    fn arch(&self) -> &ArchitectureView {
        &self.map.arch
    }

    fn arch_mut(&mut self) -> &mut ArchitectureView {
        &mut self.map.arch
    }

    fn selection_changed(&mut self) {
        self.map.refresh();
    }
}

impl HasCrateMapView for Page {
    fn crate_map_mut(&mut self) -> &mut CrateMapView {
        &mut self.map
    }
}

/// The map named on the command line (the first argument that is not a flag or `--svg`'s
/// value), else the fixture.
fn init() -> Page {
    let args = rune::extra_args();
    let path = args
        .iter()
        .enumerate()
        .find(|(i, a)| !a.starts_with("--") && (*i == 0 || args[i - 1] != "--svg"))
        .map_or(FIXTURE, |(_, a)| a.as_str());
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("cannot read {path}: {e}"));
    let map = CrateMap::from_json(&text).unwrap_or_else(|e| panic!("{path}: {e}"));
    Page {
        map: CrateMapView::new(map, (880.0, 620.0)),
        look: Look::default(),
    }
}

/// Selects the crate that both uses and is used by the most.
fn busiest(p: &mut Page) {
    let m = &p.map.map;
    let key = |name: &str| {
        let (uses, used_by) = m.crate_neighbours(name);
        (
            !uses.is_empty() && !used_by.is_empty(),
            uses.len() + used_by.len(),
        )
    };
    let name = m
        .crates
        .iter()
        .max_by_key(|c| key(&c.name))
        .map(|c| c.name.clone());
    p.map.select(name);
}

/// Turns function deep view on and selects the function that both uses and is used by the most.
fn deep(p: &mut Page) {
    p.map.set_deep(true);
    let m = &p.map.map;
    let key = |id: &str| {
        let (uses, used_by) = m.function_neighbours(id);
        (
            !uses.is_empty() && !used_by.is_empty(),
            uses.len() + used_by.len(),
        )
    };
    let id = m
        .crates
        .iter()
        .flat_map(|c| &c.functions)
        .max_by_key(|f| key(&f.id))
        .map(|f| f.id.clone());
    p.map.select(id);
}

fn light(p: &mut Page) {
    p.look = Look::new(ThemeId::EnterpriseLight, Appearance::Light);
}

fn view(p: &Page, cx: &mut Cx<Page>) -> El {
    let mut look = p.look;
    look.motion.reduced |= cx.system_reduced_motion();
    let k = &Skin::new(look);
    let content = col()
        .w_full()
        .h_full()
        .fill(k.c.page)
        .padding(k.s(20.0))
        .child(crate_map_view::view::<Page>(&p.map, k));
    rune_kit::root(content, Vec::new())
}

fn main() {
    let args = rune::extra_args();
    if let Some(i) = args.iter().position(|a| a == "--svg") {
        let out = args.get(i + 1).expect("--svg needs a file");
        let mut p = init();
        busiest(&mut p);
        std::fs::write(out, p.map.arch.svg()).unwrap_or_else(|e| panic!("cannot write {out}: {e}"));
        return;
    }
    let spec = AppSpec {
        scenes: &[
            ("crate", busiest),
            ("light", light),
            ("crate-light", |p| {
                busiest(p);
                light(p);
            }),
            ("deep", deep),
            ("deep-light", |p| {
                deep(p);
                light(p);
            }),
        ],
        ..AppSpec::new("Crate map", (1280.0, 820.0), init, view)
    };
    rune::App::new(spec).run();
}
