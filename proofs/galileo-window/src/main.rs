//! Proof: a Galileo map drawn inside a Rune window, on Rune's own GPU device, with Rune's elements over it.
//! Not product code (ADR-037, order of work 1). Tiles: a folder of `z/x/y.mvt`, unpacked from a pack.
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use dionysus_theme::{Appearance, Look, ThemeId};
use dionysus_visualization::map::{Camera, Place};
use dionysus_visualization::pt;
use galileo::expr::{Expr, ExprValue};
use galileo::layer::vector_tile_layer::style::*;
use galileo::layer::vector_tile_layer::VectorTileLayerBuilder;
use galileo::layer::vector_tile_layer::tile_provider::VectorTileProvider;
use galileo::layer::vector_tile_layer::tile_provider::loader::{TileLoadError, VectorTileLoader};
use galileo::layer::FeatureLayer;
use galileo::render::WgpuRenderer;
use galileo::render::text::{RustybuzzRasterizer, text_service::TextService};
use galileo::symbol::CirclePointSymbol;
use galileo::tile_schema::{TileIndex, TileSchemaBuilder};
use galileo::{Color as GC, Map, MapView, Messenger};
use galileo_mvt::MvtTile;
use galileo_types::cartesian::Size;
use galileo_types::geo::{Crs, NewGeoPoint, impls::GeoPoint2d};
use rune::compose::DeviceKey;
use rune::{App, AppSpec, Color, Compositor, Cx, Drag, El, Frame, Phase, Tx, WheelEvent, col, effect, el, row, text};

const MAP: u32 = 1;
const DUOMO: (f64, f64) = (43.77314, 11.25600);

fn var(k: &str, d: f64) -> f64 {
    std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d)
}

struct Files(PathBuf);

#[async_trait::async_trait]
impl VectorTileLoader for Files {
    async fn load(&self, i: TileIndex) -> Result<MvtTile, TileLoadError> {
        let raw = std::fs::read(self.0.join(format!("{}/{}/{}.mvt", i.z, i.x, i.y))).map_err(|_| TileLoadError::DoesNotExist)?;
        MvtTile::decode(raw.as_slice(), false).map_err(|_| TileLoadError::Decoding)
    }
}

static WAKE: OnceLock<rune::Waker> = OnceLock::new();
struct Wake;
impl Messenger for Wake {
    fn request_redraw(&self) {
        if let Some(w) = WAKE.get() {
            w();
        }
    }
}

fn kind(is: &[&str]) -> Option<galileo::expr::BoolExpr> {
    let s = |v: &str| Expr::Value(ExprValue::String(v.to_owned().into()));
    Some(Expr::In { needle: Box::new(Expr::Get("pmap:kind".into())), haystack: is.iter().map(|k| s(k)).collect() }.into())
}

/// The map's colours, mixed from a Dionysus look so that every theme has one. Amber and red stay with the
/// marks: on this map they mean urgent and Mayday, so no road wears them.
struct Inks { nothing: Color, land: Color, water: Color, green: Color, built: Color, road: Color, main_road: Color, highway: Color, rail: Color, border: Color, name: Color, halo: Color }

impl Inks {
    fn new(look: &Look) -> Inks {
        let p = look.palette();
        let c = |h: &str| rune::color::hex(h).expect("a colour");
        let (ground, surface, raised, ink, muted) = (c(p.ground), c(p.surface), c(p.raised), c(p.foreground), c(p.muted));
        // Water is the theme's accent where that is a blue, else its pending blue: R3AKT's accent is green.
        let water = if c(p.accent).to_oklab()[2] < -0.02 { c(p.accent) } else { c(p.pending) };
        let wood = c(p.success);
        if look.appearance == Appearance::Dark {
            // Yara and Aurora have one colour for ground and surface, so land is lifted off the ground here.
            let land = mix(mix(ground, surface, 0.6), muted, 0.10);
            Inks { nothing: mix(ground, c("#000000"), 0.25), land, water: mix(ground, mix(water, c(p.pending), 0.35), 0.34), green: mix(land, wood, 0.17), built: mix(land, muted, 0.13), road: mix(land, muted, 0.20), main_road: mix(land, muted, 0.27), highway: mix(land, muted, 0.34), rail: mix(land, muted, 0.27), border: mix(land, muted, 0.8), name: mix(ink, muted, 0.15), halo: ground }
        } else {
            let land = mix(ground, ink, 0.035);
            Inks { nothing: mix(ground, ink, 0.17), land, water: mix(surface, water, 0.27), green: mix(land, wood, 0.16), built: mix(land, muted, 0.14), road: raised, main_road: raised, highway: mix(land, muted, 0.22), rail: mix(land, muted, 0.22), border: mix(land, muted, 0.7), name: mix(ink, muted, 0.3), halo: raised }
        }
    }
}

/// Between two colours as the eye sees it; `Color::mix` blends light, which greys dark themes.
fn mix(a: Color, b: Color, t: f32) -> Color {
    let (a, b) = (a.to_oklab(), b.to_oklab());
    Color::from_oklab(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t))
}

fn gal(c: Color) -> GC {
    GC::try_from_hex(&c.hex()[..7]).expect("a colour")
}

/// Galileo draws lines in points but names in device pixels, so names take the screen's scale.
fn style(i: &Inks, scale: f64) -> VectorTileStyle {
    let area = |layer: &str, filter, color: Color| StyleRule { layer_name: Some(layer.into()), filter, symbol: VectorTileSymbol::Polygon(VectorTilePolygonSymbol { fill_color: gal(color).into() }), ..Default::default() };
    let line = |layer: &str, filter, color: Color, width: f64| StyleRule { layer_name: Some(layer.into()), filter, symbol: VectorTileSymbol::Line(VectorTileLineSymbol { width: width.into(), stroke_color: gal(color).into(), dasharray: None }), ..Default::default() };
    let name = |filter, size: f64| StyleRule {
        layer_name: Some("places".into()),
        filter,
        symbol: VectorTileSymbol::Label(VectorTileLabelSymbol {
            pattern: "{name}".into(),
            text_style: VtTextStyle { font_family: vec!["Inter".into(), "DejaVu Sans".into()], font_size: (size * scale).into(), font_color: gal(i.name).into(), horizontal_alignment: Default::default(), vertical_alignment: Default::default(), weight: Default::default(), style: Default::default(), outline_width: (1.0 * scale).into(), outline_color: gal(i.halo).into() },
        }),
        ..Default::default()
    };
    VectorTileStyle {
        rules: vec![
            area("earth", None, i.land),
            area("natural", None, i.green),
            area("landuse", kind(&["park", "farmland", "cemetery"]), i.green),
            area("water", None, i.water),
            line("physical_line", kind(&["waterway"]), i.water, 2.0),
            area("buildings", None, i.built),
            line("roads", kind(&["highway"]), i.highway, 4.5),
            line("roads", kind(&["major_road"]), i.main_road, 4.0),
            line("roads", kind(&["medium_road"]), i.road, 2.6),
            line("roads", kind(&["minor_road"]), i.road, 1.5),
            line("transit", kind(&["railway"]), i.rail, 0.9),
            line("boundaries", None, i.border, 1.0),
            name(kind(&["city"]), 15.0),
            name(None, 11.5),
        ],
        background: gal(i.nothing).into(),
    }
}

fn look() -> Look {
    let theme = std::env::var("THEME").ok().and_then(|t| ThemeId::parse(&t)).unwrap_or(ThemeId::Dafrion);
    Look::new(theme, if var("DARK", 0.0) > 0.0 { Appearance::Dark } else { Appearance::Light })
}

struct State {
    camera: Camera,
    sized: bool,
    grab: Option<Camera>,
}

fn home(size: (f32, f32)) -> Camera {
    Camera::new(size, Place::new(var("LAT", DUOMO.0), var("LON", DUOMO.1)).unwrap(), var("LEVEL", 13.4))
}

fn view(s: &State, _: &mut Cx<State>) -> El {
    let p = look().palette();
    let c = |h: &str| rune::color::hex(h).expect("a colour");
    let (ink, muted, raised, accent) = (c(p.foreground), c(p.muted), c(p.raised), c(p.accent));
    let duomo = s.camera.to_screen(Place::new(DUOMO.0, DUOMO.1).unwrap());
    let map = effect(MAP)
        .key("map")
        .grow(1.0)
        .h_full()
        .clip_soft(0.0)
        .on_layout(|s: &mut State, [_, _, w, h]| {
            if s.sized { s.camera.resize((w, h)) } else { (s.camera, s.sized) = (home((w, h)), true) }
        })
        .on_drag(|s: &mut State, g: &mut Drag, _: &mut Tx| match g.phase {
            Phase::Down => s.grab = Some(s.camera),
            Phase::Move => if let Some(mut c) = s.grab { c.pan_by(g.dx, g.dy); s.camera = c },
            Phase::Up => s.grab = None,
        })
        .on_wheel(|s: &mut State, e: WheelEvent, _: &mut Tx| { s.camera.zoom_by(f64::from(e.dy) / 140.0, pt(e.x, e.y)); true })
        // Rune's own mark at the same place as the red dot Galileo draws.
        .child(el().key("ring").absolute(duomo.x - 13.0, duomo.y - 13.0).size(26.0, 26.0).radius(13.0).border(3.0, accent))
        .child(row().key("tag").absolute(duomo.x + 18.0, duomo.y - 14.0).h(28.0).px(10.0).center().radius(8.0).fill(raised).child(text("Duomo").color(ink)))
        .child(row().key("credit").absolute(8.0, 8.0).h(22.0).px(8.0).center().radius(6.0).fill(raised).child(text("© OpenStreetMap contributors").color(ink)));
    let panel = col().key("panel").w(220.0).h_full().padding(16.0).gap(10.0).fill(c(p.chrome))
        .child(text(look().name()).color(ink))
        .child(text(format!("level {:.2}", s.camera.level())).color(muted))
        .child(text(s.camera.centre().words()).color(muted));
    row().w_full().h_full().child(panel).child(map)
}

struct Gpu {
    key: DeviceKey,
    renderer: WgpuRenderer,
    target: wgpu::TextureView,
    size: (u32, u32),
    pipeline: wgpu::RenderPipeline,
    place: wgpu::Buffer,
    bind: wgpu::BindGroup,
    layout: wgpu::BindGroupLayout,
}

const QUAD: &str = r#"
struct P { rect: vec4<f32>, target_size: vec2<f32>, linear: f32, pad: f32 };
@group(0) @binding(0) var<uniform> p: P;
@group(0) @binding(1) var map: texture_2d<f32>;
@vertex fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
  let c = vec2<f32>(f32(i & 1u), f32(i >> 1u));
  let at = (p.rect.xy + c * p.rect.zw) / p.target_size;
  return vec4<f32>(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.0, 1.0);
}
@fragment fn fs(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
  let c = textureLoad(map, vec2<i32>(floor(at.xy - p.rect.xy)), 0);
  if (p.linear > 0.5) { return vec4<f32>(pow(c.rgb, vec3<f32>(2.2)), 1.0); }
  return vec4<f32>(c.rgb, 1.0);
}"#;

impl Gpu {
    fn new(f: &Frame<'_, State>, size: (u32, u32)) -> Gpu {
        let d = f.device;
        // Galileo gets clones of Rune's device and queue: no second device, no surface, no window.
        let mut renderer = WgpuRenderer::new_with_device_and_texture(d.clone(), f.queue.clone(), Size::new(size.0, size.1));
        renderer.set_horizon_options(None);
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: wgpu::ShaderStages::VERTEX_FRAGMENT, ty, count: None };
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries: &[
            entry(0, wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None }),
            entry(1, wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: false }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false }),
        ] });
        let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor { label: None, source: wgpu::ShaderSource::Wgsl(QUAD.into()) });
        let pl = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("galileo in a slot"), layout: Some(&pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), compilation_options: Default::default(), buffers: &[] },
            primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleStrip, ..Default::default() },
            depth_stencil: None, multisample: Default::default(),
            fragment: Some(wgpu::FragmentState { module: &shader, entry_point: Some("fs"), compilation_options: Default::default(), targets: &[Some(f.format.into())] }),
            multiview_mask: None, cache: None,
        });
        let place = d.create_buffer(&wgpu::BufferDescriptor { label: None, size: 32, usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
        let target = renderer.get_target_texture_view().expect("a texture target");
        let bind = Self::bind(d, &layout, &place, &target);
        Gpu { key: f.device_key(), renderer, target, size, pipeline, place, bind, layout }
    }

    fn bind(d: &wgpu::Device, layout: &wgpu::BindGroupLayout, place: &wgpu::Buffer, target: &wgpu::TextureView) -> wgpu::BindGroup {
        d.create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout, entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: place.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(target) },
        ] })
    }

    fn resize(&mut self, d: &wgpu::Device, size: (u32, u32)) {
        if self.size != size {
            self.renderer.resize(Size::new(size.0, size.1));
            self.target = self.renderer.get_target_texture_view().expect("a texture target");
            self.bind = Self::bind(d, &self.layout, &self.place, &self.target);
            self.size = size;
        }
    }
}

struct Ground {
    map: Map,
    gpu: Option<Gpu>,
    loaded: bool,
    times: Arc<Mutex<Vec<f64>>>,
}

impl Ground {
    fn new(times: Arc<Mutex<Vec<f64>>>) -> Ground {
        let deepest = var("DEEPEST", 14.0) as u32;
        let schema = TileSchemaBuilder::web_mercator(0..=deepest).rect_tile_size(512).build().expect("a tile schema");
        let processor = galileo::platform::native::vt_processor::ThreadVtProcessor::new(schema.clone());
        let files = Files(std::env::var("TILES").expect("TILES").into());
        let provider = VectorTileProvider::new(Arc::new(files), Arc::new(processor));
        let mut tiles = VectorTileLayerBuilder::new_with_provider(provider).with_tile_schema(schema).with_style(style(&Inks::new(&look()), var("SCALE", 2.0))).with_fade_in_duration(Duration::ZERO).build().expect("a tile layer");
        galileo::layer::Layer::set_messenger(&mut tiles, Arc::new(Wake));
        let dot = FeatureLayer::new(vec![GeoPoint2d::latlon(DUOMO.0, DUOMO.1)], CirclePointSymbol::new(GC::from_hex("#d92d20"), 10.0), Crs::WGS84);
        let map = Map::new(MapView::new(&GeoPoint2d::latlon(0.0, 0.0), 1.0), if var("DOT", 1.0) > 0.0 { vec![Box::new(tiles), Box::new(dot)] } else { vec![Box::new(tiles)] }, Some(Box::new(Wake)));
        Ground { map, gpu: None, loaded: false, times }
    }
}

impl Compositor<State> for Ground {
    fn render(&mut self, f: &mut Frame<'_, State>) {
        let slot = f.effect_slot(MAP).map(|s| (s.rect, s.scale));
        if let Some((rect, scale)) = slot && rect[2] >= 1.0 && rect[3] >= 1.0 {
            let size = (rect[2].round() as u32, rect[3].round() as u32);
            if self.gpu.as_ref().is_none_or(|g| g.key != f.device_key()) {
                self.gpu = Some(Gpu::new(f, size));
                f.restore_device_callbacks();
            }
            let g = self.gpu.as_mut().unwrap();
            g.resize(f.device, size);
            // Dionysus's camera decides; Galileo follows it.
            let c = &f.rt.state.camera;
            let p = c.centre();
            let resolution = std::f64::consts::TAU * 6_378_137.0 / (512.0 * c.level().exp2()) / f64::from(scale);
            self.map.set_view(MapView::new(&GeoPoint2d::latlon(p.lat(), p.lon()), resolution).with_size(Size::new(f64::from(size.0), f64::from(size.1))).with_dpi_scale_factor(scale));
            self.map.load_layers();
            if !self.loaded {
                // Headless pictures wait for the tiles; a window would draw what it has.
                let until = Instant::now() + Duration::from_millis(var("LOAD_MS", 0.0) as u64);
                while Instant::now() < until {
                    g.renderer.render_to_texture_view(&self.map, &g.target);
                    let _ = f.device.poll(wgpu::PollType::wait_indefinitely());
                    std::thread::sleep(Duration::from_millis(50));
                }
                self.loaded = true;
            }
            // This thread's own processor time, so that a software rasterizer's threads do not count.
            let own = || std::fs::read_to_string("/proc/thread-self/schedstat").ok().and_then(|s| s.split(' ').next()?.parse::<f64>().ok()).unwrap_or(0.0) / 1e6;
            let (t, before) = (Instant::now(), own());
            g.renderer.render_to_texture_view(&self.map, &g.target);
            let cpu = own() - before;
            if var("BENCH", 0.0) > 0.0 {
                let _ = f.device.poll(wgpu::PollType::wait_indefinitely());
                let mut times = self.times.lock().unwrap();
                times.push(cpu);
                times.push(t.elapsed().as_secs_f64() * 1e3);
            }
            let u = [rect[0].round(), rect[1].round(), size.0 as f32, size.1 as f32, f.size.0 as f32, f.size.1 as f32, if f.srgb_blend() { 0.0 } else { 1.0 }, 0.0];
            let bytes: Vec<u8> = u.iter().flat_map(|v| v.to_le_bytes()).collect();
            f.queue.write_buffer(&g.place, 0, &bytes);
        }
        let clear = f.rt.clear_color();
        f.ui.prepare(f.device, f.queue, &mut f.rt.text.atlas, &f.rt.instances, f.size);
        let gpu = self.gpu.as_ref();
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if let (MAP, Some(g)) = (site.mark, gpu) {
                pass.set_pipeline(&g.pipeline);
                pass.set_bind_group(0, &g.bind, &[]);
                pass.draw(0..4, 0..1);
            }
        });
    }

    fn release_gpu(&mut self) {
        self.gpu = None;
    }
}

/// Whether names and marks can be read on every ground, in every look.
fn check() {
    for look in Look::all() {
        let (i, p) = (Inks::new(&look), look.palette());
        let grounds = [("land", i.land), ("water", i.water), ("green", i.green), ("built", i.built), ("road", i.road), ("main road", i.main_road), ("highway", i.highway), ("rail", i.rail), ("nothing", i.nothing)];
        let least = |ink: &str| grounds.iter().map(|(n, g)| (dionysus_theme::contrast(ink, &g.hex()[..7]), *n)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        for (n, g) in &grounds { print!("{n}: {:.1} {:.1} {:.1} {:.1} {:.1}; ", dionysus_theme::contrast(&i.name.hex()[..7], &g.hex()[..7]), dionysus_theme::contrast(p.accent, &g.hex()[..7]), dionysus_theme::contrast(p.failure, &g.hex()[..7]), dionysus_theme::contrast(p.warning, &g.hex()[..7]), dionysus_theme::contrast(p.success, &g.hex()[..7])); }
        println!();
        println!("{}: name {:.1?} | accent {:.1?} failure {:.1?} warning {:.1?} success {:.1?} | {}", look.name(), least(&i.name.hex()[..7]), least(p.accent), least(p.failure), least(p.warning), least(p.success), grounds.map(|(n, g)| format!("{n} {}", &g.hex()[..7])).join(", "));
    }
}

fn main() {
    if std::env::args().any(|a| a == "check") {
        return check();
    }
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(3).build().unwrap();
    let _in = rt.enter();
    let text = TextService::initialize(RustybuzzRasterizer::default());
    for path in std::env::var("FONTS").unwrap_or_default().split(':') {
        if let Ok(font) = std::fs::read(path) {
            text.load_font(Arc::new(font));
        }
    }
    let times = Arc::new(Mutex::new(Vec::new()));
    let ground = Ground::new(times.clone());
    let mut spec = AppSpec::new("Galileo in Rune", (1100.0, 700.0), || State { camera: home((100.0, 100.0)), sized: false, grab: None }, view);
    spec.setup = Some(|_, w| { let _ = WAKE.set(w); });
    if var("PAN", 0.0) > 0.0 {
        // For the benchmark: move and zoom a little every frame.
        spec.poll = Some(|s, t, tx| { s.camera.pan_by(3.0, 1.5); s.camera.zoom_by((t * 2.0).sin() * 0.004, pt(400.0, 300.0)); tx.wake_after(Duration::from_millis(16)); true });
    }
    App::new(spec).compositor(ground).run();
    let all = times.lock().unwrap();
    if !all.is_empty() {
        let q = |k: usize, p: f64| { let mut v: Vec<f64> = all.chunks(2).skip(5).map(|c| c[k]).collect(); v.sort_by(f64::total_cmp); v.get(((v.len() as f64 - 1.0) * p) as usize).copied().unwrap_or(0.0) };
        println!("frames {} cpu ms median {:.2} p95 {:.2}; with gpu wait median {:.2} p95 {:.2}", all.len() / 2, q(0, 0.5), q(0, 0.95), q(1, 0.5), q(1, 0.95));
    }
}

