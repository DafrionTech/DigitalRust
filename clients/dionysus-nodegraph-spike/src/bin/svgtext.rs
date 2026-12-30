//! Does an SVG image's `<text>` draw in Latin, Cyrillic, Arabic and Japanese? Prints the inked
//! pixels of each line. `cargo run --bin svgtext [--features svg-text] -- --snap /tmp/x.png [--no-fonts]`.
#![forbid(unsafe_code)]
use rune::{AppSpec, Cx, El, ImageCache, el};

const LINES: [(&str, &str); 4] = [("Latin", "Halifax"), ("Cyrillic", "Полевой"), ("Arabic", "محطة"), ("Japanese", "東京中継")];
const FONT: &str = "/usr/share/fonts/opentype/inter/Inter-Regular.otf";

/// From the first frame: Rune gives SVGs the app's fonts after `init`.
fn report() {
    let cache = ImageCache::new(std::sync::Arc::new(|| {}));
    for (script, words) in LINES {
        let svg = format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="240" height="60"><text x="4" y="42" font-family="Inter, sans-serif" font-size="32" fill="#f00">{words}</text></svg>"##);
        let image = cache.svg(svg.into_bytes(), 240.0, 1.0);
        while !image.is_ready() && image.error().is_none() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let ink = image.pixels().to_rgba().map(|(w, h, p)| (w, h, p.as_chunks::<4>().0.iter().filter(|c| c[3] > 0).count()));
        println!("{script}: {ink:?} {:?}", image.error());
    }
}

fn view(_: &(), _: &mut Cx<()>) -> El {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(report);
    el()
}

fn main() {
    let mut spec = AppSpec::new("SVG text", (240.0, 60.0), || (), view);
    if !std::env::args().any(|a| a == "--no-fonts") {
        let font: &'static [u8] = Box::leak(std::fs::read(FONT).expect(FONT).into_boxed_slice());
        spec.fonts = Box::leak(vec![font].into_boxed_slice());
        spec.families = ("Inter", "Inter");
    }
    rune::App::new(spec).run();
}
