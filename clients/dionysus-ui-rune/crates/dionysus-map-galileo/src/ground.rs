//! Rune's compositor that fills the map's slot (ADR-037 decisions 2 and 3).

use std::f64::consts::TAU;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Once};
use std::time::Duration;

use dionysus_map_pack::Pack;
use dionysus_theme::Look;
use dionysus_visualization::map::Camera;
use galileo::galileo_types::cartesian::{CartesianPoint2d, Point2, Rect, Size};
use galileo::galileo_types::geo::impls::GeoPoint2d;
use galileo::galileo_types::geo::{Crs, NewGeoPoint};
use galileo::layer::VectorTileLayer;
use galileo::layer::vector_tile_layer::VectorTileLayerBuilder;
use galileo::layer::vector_tile_layer::tile_provider::VectorTileProvider;
use galileo::platform::native::vt_processor::ThreadVtProcessor;
use galileo::render::WgpuRenderer;
use galileo::render::text::RustybuzzRasterizer;
use galileo::render::text::text_service::TextService;
use galileo::tile_schema::TileSchemaBuilder;
use galileo::{Map, MapView, Messenger, TileSchema};
use rune::compose::DeviceKey;
use rune::render::EffectSite;
use rune::{Compositor, Frame};
use wgpu::{BindingResource, TextureFormat};

use crate::Colours;
use crate::style::{galileo_colour, style};
use crate::tiles::PackTiles;

/// The `El::effect` mark of the slot the map is drawn in. One map to a window.
pub const MAP_SLOT: u32 = 0x006d_6170;

/// The earth's radius at the equator, which Web Mercator uses, in metres.
const EQUATOR: f64 = 6_378_137.0;
/// The latitude Web Mercator ends at.
const EDGE: f64 = 85.051_128;
/// How many tiles Galileo keeps for a layer: 50 MB, each counted as 2 MB. A window that needs more
/// would load them over and over.
const KEPT_TILES: u32 = 25;

/// What of the host's state the map shows, or none while there is no map.
type Shown<S> = dyn Fn(&S) -> Option<(Camera, Look)>;

/// The packs the host has now.
type Packs<S> = dyn Fn(&S) -> &[Arc<Pack>];

/// Fills the element marked [`MAP_SLOT`] with the packs' map, under the host's camera and in its
/// theme, and draws the rest of the window as Rune does. Later packs lie over earlier ones.
pub struct MapCompositor<S> {
    packs: Box<Packs<S>>,
    shown: Box<Shown<S>>,
    redraw: Redraw,
    /// Reads and prepares tiles, off the UI thread.
    workers: tokio::runtime::Runtime,
    gpu: Option<Gpu>,
    drew: bool,
}

/// Galileo's word that a tile came or a name fades: says so to the window once until it is drawn.
#[derive(Clone)]
struct Redraw {
    wanted: Arc<AtomicBool>,
    wake: Arc<dyn Fn() + Send + Sync>,
}

impl Messenger for Redraw {
    fn request_redraw(&self) {
        if !self.wanted.swap(true, Relaxed) {
            (self.wake)();
        }
    }
}

/// What the map's texture shows.
#[derive(Clone, Copy, PartialEq)]
struct Drawn {
    camera: Camera,
    colours: Colours,
    size: (u32, u32),
    scale: f32,
}

/// Everything made on one device.
struct Gpu {
    key: DeviceKey,
    /// What the map's layers read.
    packs: Vec<Arc<Pack>>,
    renderer: WgpuRenderer,
    map: Map,
    /// The width of the layers' tiles in points.
    side: u32,
    shader: wgpu::ShaderModule,
    /// One for each kind of target Rune draws the slot in: its format, and whether it is linear.
    pipelines: Vec<((TextureFormat, bool), wgpu::RenderPipeline)>,
    texture: wgpu::BindGroup,
    layout: wgpu::BindGroupLayout,
    drawn: Drawn,
}

impl<S: 'static> MapCompositor<S> {
    /// `packs` and `shown` read the packs, the camera and the look from the host's state. `wake`
    /// makes the window draw a frame; it is called from any thread, when a tile has come:
    /// `AppHandle::update` does it.
    ///
    /// # Errors
    /// When the operating system gives no threads to read tiles on.
    pub fn new(
        packs: impl Fn(&S) -> &[Arc<Pack>] + 'static,
        shown: impl Fn(&S) -> Option<(Camera, Look)> + 'static,
        wake: impl Fn() + Send + Sync + 'static,
    ) -> std::io::Result<Self> {
        static FONT: Once = Once::new();
        FONT.call_once(|| {
            TextService::initialize(RustybuzzRasterizer::default()).load_font(Arc::new(
                include_bytes!("../assets/Inter-Medium.ttf").to_vec(),
            ))
        });
        Ok(MapCompositor {
            packs: Box::new(packs),
            shown: Box::new(shown),
            redraw: Redraw {
                wanted: Arc::default(),
                wake: Arc::new(wake),
            },
            // Few, so that a fast pan over a city leaves the processor to the window.
            workers: tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .max_blocking_threads(4)
                .build()?,
            gpu: None,
            drew: false,
        })
    }

    /// Brings the map's texture up to date, if the camera, the tiles, the style or the size changed.
    fn update(&mut self, f: &Frame<'_, S>) -> bool {
        let packs = (self.packs)(&f.rt.state);
        // Also while no map shows: a pack that was removed is closed.
        let same = |gpu: &Gpu| {
            gpu.packs.len() == packs.len()
                && gpu.packs.iter().zip(packs).all(|(a, b)| Arc::ptr_eq(a, b))
        };
        self.gpu = self.gpu.take().filter(same);
        let Some(slot) = f.effect_slot(MAP_SLOT) else {
            return false;
        };
        let Some((camera, look)) = (self.shown)(&f.rt.state) else {
            return false;
        };
        let size = (slot.rect[2].round() as u32, slot.rect[3].round() as u32);
        let most = f.device.limits().max_texture_dimension_2d;
        if size.0 == 0 || size.1 == 0 || size.0 > most || size.1 > most {
            return false;
        }
        let now = Drawn {
            camera,
            colours: Colours::new(&look),
            size,
            scale: slot.scale,
        };
        let side = tile_side(size, slot.scale);
        let asked = self.redraw.wanted.swap(false, Relaxed);
        let gpu = match &mut self.gpu {
            Some(gpu) if gpu.key == f.device_key() => {
                if gpu.drawn == now && !asked {
                    return true;
                }
                gpu
            }
            other => other.insert(Gpu::new(f, packs, &self.redraw, side, now)),
        };
        gpu.show(now, side, &self.redraw, f.device);
        let _in = self.workers.enter();
        gpu.map.load_layers();
        gpu.renderer
            .render(&gpu.map)
            .expect("a texture is always there to draw on");
        true
    }
}

impl<S: 'static> Compositor<S> for MapCompositor<S> {
    fn render(&mut self, f: &mut Frame<'_, S>) {
        self.drew = self.update(f);
        let Some(gpu) = self.gpu.as_mut().filter(|_| self.drew) else {
            return f.draw_ui();
        };
        let clear = f.rt.clear_color();
        f.ui.set_fade_stops(f.rt.fade_stops());
        f.ui.prepare(
            f.device,
            f.queue,
            &mut f.rt.text.atlas,
            &f.rt.instances,
            f.size,
        );
        f.ui.draw_with(f.encoder, f.target, clear, &mut |pass, site| {
            if site.mark == MAP_SLOT {
                gpu.blit(f.device, pass, site);
            }
        });
    }

    fn release_gpu(&mut self) {
        self.gpu = None;
    }

    fn draws_own(&self) -> bool {
        self.drew
    }
}

impl Gpu {
    fn new<S: 'static>(
        f: &Frame<'_, S>,
        packs: &[Arc<Pack>],
        redraw: &Redraw,
        side: u32,
        now: Drawn,
    ) -> Gpu {
        let mut renderer = WgpuRenderer::new_with_device_and_texture(
            f.device.clone(),
            f.queue.clone(),
            Size::new(now.size.0, now.size.1),
        );
        // A haze for tilted maps; ours looks straight down.
        renderer.set_horizon_options(None);
        renderer.set_background(galileo_colour(now.colours.no_map));
        let layout = f
            .device
            .create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("map"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                }],
            });
        Gpu {
            key: f.device_key(),
            packs: packs.to_vec(),
            map: Map::new(
                view(&now.camera, now.size, now.scale),
                layers(packs, redraw, side, &now),
                None,
            ),
            texture: bind(f.device, &layout, &renderer),
            renderer,
            side,
            shader: f.device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("map"),
                source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
            }),
            pipelines: Vec::new(),
            layout,
            drawn: now,
        }
    }

    /// Takes over what changed from what is drawn.
    fn show(&mut self, now: Drawn, side: u32, redraw: &Redraw, device: &wgpu::Device) {
        let was = std::mem::replace(&mut self.drawn, now);
        if was.size != now.size {
            self.renderer.resize(Size::new(now.size.0, now.size.1));
            self.texture = bind(device, &self.layout, &self.renderer);
        }
        // Without its messenger: the map would ask for another frame on every move.
        self.map.set_messenger(None::<Redraw>);
        self.map.set_view(view(&now.camera, now.size, now.scale));
        self.map.set_messenger(Some(redraw.clone()));
        if was.colours != now.colours {
            self.renderer
                .set_background(galileo_colour(now.colours.no_map));
        }
        if self.side != side {
            self.side = side;
            self.map = Map::new(
                view(&now.camera, now.size, now.scale),
                layers(&self.packs, redraw, side, &now),
                Some(Box::new(redraw.clone())),
            );
        } else if was.colours != now.colours || was.scale != now.scale {
            // Keeps the tiles in the old style on screen until the new ones are ready.
            for layer in self.map.layers_mut().iter_mut() {
                if let Some(tiles) = (**layer).as_any_mut().downcast_mut::<VectorTileLayer>() {
                    tiles.update_style(style(&now.colours, now.scale));
                }
            }
        }
        for (i, pack) in self.packs.iter().enumerate() {
            if too_far(pack, &now.camera) {
                self.map.layers_mut().hide(i);
            } else {
                self.map.layers_mut().show(i);
            }
        }
    }

    fn blit(
        &mut self,
        device: &wgpu::Device,
        pass: &mut wgpu::RenderPass<'_>,
        site: &EffectSite<'_>,
    ) {
        let target = (site.format, !site.srgb_blend);
        let at = self
            .pipelines
            .iter()
            .position(|p| p.0 == target)
            .unwrap_or_else(|| {
                self.pipelines
                    .push((target, pipeline(device, &self.shader, &self.layout, target)));
                self.pipelines.len() - 1
            });
        let [x, y, ..] = site.instance.rect;
        pass.set_viewport(
            (x - site.origin[0]).round(),
            (y - site.origin[1]).round(),
            self.drawn.size.0 as f32,
            self.drawn.size.1 as f32,
            0.0,
            1.0,
        );
        pass.set_pipeline(&self.pipelines[at].1);
        pass.set_bind_group(0, &self.texture, &[]);
        pass.draw(0..3, 0..1);
    }
}

fn bind(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    renderer: &WgpuRenderer,
) -> wgpu::BindGroup {
    let view = renderer
        .get_target_texture_view()
        .expect("the renderer draws in a texture");
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("map"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: BindingResource::TextureView(&view),
        }],
    })
}

fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::BindGroupLayout,
    (format, linear): (TextureFormat, bool),
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("map"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("map"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs"),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants: &[("LINEAR", f64::from(u8::from(linear)))],
                ..Default::default()
            },
            targets: &[Some(format.into())],
        }),
        primitive: Default::default(),
        depth_stencil: None,
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// The camera as Galileo's view: the same middle and the same metres to a device pixel.
fn view(camera: &Camera, size: (u32, u32), scale: f32) -> MapView {
    let middle = camera.centre();
    let points = 512.0 * camera.level().exp2();
    MapView::new(
        &GeoPoint2d::latlon(middle.lat(), middle.lon()),
        TAU * EQUATOR / points / f64::from(scale),
    )
    .with_size(Size::new(f64::from(size.0), f64::from(size.1)))
    .with_dpi_scale_factor(scale)
}

/// Far out from a pack's first level its tiles are specks, thousands to a window: not drawn.
fn too_far(pack: &Pack, camera: &Camera) -> bool {
    camera.level() + 2.0 < f64::from(pack.info().min_zoom)
}

/// What the packs draw under a camera, for the words that go with the map.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cover {
    /// Whether a pack reaches the middle of the window. Its tiles are whole, so far out it reaches
    /// past its bounds.
    pub middle: bool,
    /// Whether tiles of the levels with landcover show, whose makers want their own credit.
    pub landcover: bool,
}

/// The last level with the landcover layer.
const LANDCOVER: u32 = 7;

/// What `packs` draw under `camera`. Reads no tile.
pub fn cover(packs: &[Arc<Pack>], camera: &Camera) -> Cover {
    let size = camera.size();
    let size = (size.0.round() as u32, size.1.round() as u32);
    let mut cover = Cover::default();
    for pack in packs.iter().filter(|p| !too_far(p, camera)) {
        let schema = schema(pack, tile_side(size, 1.0));
        let Some(z) = schema
            .iter_tiles(&view(camera, size, 1.0))
            .and_then(|mut tiles| Some(tiles.next()?.z))
        else {
            continue;
        };
        let [west, south, east, north] = pack.info().bounds;
        let (low, high) = (tile_at(north, west, z), tile_at(south, east, z));
        let middle = camera.centre();
        let (x, y) = tile_at(middle.lat(), middle.lon(), z);
        cover.middle |= (low.0..=high.0).contains(&x) && (low.1..=high.1).contains(&y);
        cover.landcover |= z <= LANDCOVER;
    }
    cover
}

/// How many points wide a tile is at most on screen. 1024 shows level 12's tiles from camera level
/// 12 to 13, as the basemap is made for; larger windows take coarser ones, so that they fit in what
/// Galileo keeps.
fn tile_side(size: (u32, u32), scale: f32) -> u32 {
    let mut side = 1024;
    loop {
        // A tile is never drawn smaller than half its side, and one more shows at the edge.
        let across = |pixels: u32| (pixels as f32 / scale / (side / 2) as f32).ceil() as u32 + 1;
        if across(size.0) * across(size.1) <= KEPT_TILES {
            return side;
        }
        side *= 2;
    }
}

/// The tile of level `z` a place lies in, eastward and southward.
fn tile_at(lat: f64, lon: f64, z: u32) -> (i64, i64) {
    let n = f64::from(z).exp2();
    let y = 0.5 - lat.clamp(-EDGE, EDGE).to_radians().tan().asinh() / TAU;
    (
        ((lon / 360.0 + 0.5) * n).floor() as i64,
        (y * n).floor() as i64,
    )
}

/// The eastern or southern end of a pack, `end` metres from the map's corner, moved outward by at
/// most a few kilometres. Galileo takes an end less than a tenth of a pixel past any whole pixel for
/// the edge of a tile and leaves out the last tile, which far out is all of the pack.
fn past_whole_pixels(mut end: f64, side: u32, levels: std::ops::RangeInclusive<u8>) -> f64 {
    let world = TAU * EQUATOR;
    let short = |end: f64| {
        levels.clone().find_map(|z| {
            let pixel = world / f64::from(side) / f64::from(z).exp2();
            let past = (end / pixel).fract();
            (past < 0.1).then_some((0.11 - past) * pixel)
        })
    };
    while let Some(more) = short(end).filter(|_| end < world - 1.0) {
        end += more;
    }
    end
}

fn schema(pack: &Pack, side: u32) -> TileSchema {
    let info = pack.info();
    let [west, south, east, north] = info.bounds;
    let projection = Crs::EPSG3857
        .get_projection::<GeoPoint2d, Point2>()
        .expect("Galileo has Web Mercator");
    let corner = |lat: f64, lon: f64| {
        projection
            .project(&GeoPoint2d::latlon(lat.clamp(-EDGE, EDGE), lon))
            .expect("inside Web Mercator")
    };
    let (low, high) = (corner(south, west), corner(north, east));
    let half = TAU * EQUATOR / 2.0;
    let end = |metres: f64| past_whole_pixels(metres + half, side, info.min_zoom..=info.max_zoom);
    TileSchemaBuilder::web_mercator(u32::from(info.min_zoom)..=u32::from(info.max_zoom))
        .rect_tile_size(side)
        .tile_bounds(Rect::new(
            low.x(),
            half - end(-low.y()),
            end(high.x()) - half,
            high.y(),
        ))
        .build()
        .expect("an opened pack has levels and an area")
}

/// A layer for each pack, so that each goes as deep as it has tiles.
fn layers(
    packs: &[Arc<Pack>],
    redraw: &Redraw,
    side: u32,
    now: &Drawn,
) -> Vec<Box<dyn galileo::layer::Layer>> {
    let layer = |pack: &Arc<Pack>| {
        let schema = schema(pack, side);
        let provider = VectorTileProvider::new(
            Arc::new(PackTiles {
                pack: pack.clone(),
                wake: redraw.wake.clone(),
            }),
            Arc::new(ThreadVtProcessor::new(schema.clone())),
        );
        let layer = VectorTileLayerBuilder::new_with_provider(provider)
            .with_tile_schema(schema)
            .with_style(style(&now.colours, now.scale))
            .with_messenger(redraw.clone())
            // A tile that fades in would draw the whole map again for a third of a second.
            .with_fade_in_duration(Duration::ZERO)
            .build()
            .expect("without a cache there is nothing to fail");
        Box::new(layer) as Box<dyn galileo::layer::Layer>
    };
    packs.iter().map(layer).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tiny_pack;
    use dionysus_visualization::map::Place;
    use dionysus_visualization::pt;
    use rune::render::{Gpu as RuneGpu, OFFSCREEN_FORMAT, Offscreen, Renderer};
    use rune::{Cx, El, Env, Runtime, effect, el};

    /// Rune's marks lie on Galileo's map: both put a place on the same pixel.
    #[test]
    fn the_camera_and_the_map_agree() {
        for (scale, level, (w, h)) in [
            (1.0, 3.0, (1280, 800)),
            (1.0, 8.3, (1280, 800)),
            (1.5, 12.0, (1921, 1083)),
            (2.0, 16.4, (2561, 1601)),
            (1.25, 19.0, (901, 700)),
        ] {
            let size = (w as f32 / scale, h as f32 / scale);
            let mut camera = Camera::new(size, Place::new(44.65, -63.57).expect("Halifax"), level);
            camera.pan_by(31.3, -17.7);
            let now = Drawn {
                camera,
                colours: Colours::new(&Look::default()),
                size: (w, h),
                scale,
            };
            let galileo = view(&now.camera, now.size, now.scale);
            for (x, y) in [(0.0, 0.0), (0.5, 0.5), (0.9, 0.2), (1.0, 1.0)] {
                let at = pt(x * size.0, y * size.1);
                let place = camera.to_place(at);
                let drawn = galileo
                    .map_geo_to_screen(&GeoPoint2d::latlon(place.lat(), place.lon()))
                    .expect("in Web Mercator");
                let off = (drawn.x() - f64::from(at.x * scale))
                    .hypot(drawn.y() - f64::from(at.y * scale));
                // Galileo keeps its middle on a whole pixel, so that names stay sharp.
                assert!(
                    off <= 1.0,
                    "scale {scale} level {level} at {x},{y}: {off} px"
                );
            }
        }
    }

    /// Without the nudge Galileo draws none of Nova Scotia at level 5: its eastern end is there
    /// 0.08 pixels past a whole one.
    #[test]
    fn no_level_loses_a_packs_last_tiles() {
        let world = TAU * EQUATOR;
        for side in [1024, 2048] {
            for i in 0..2_000 {
                let end = world * f64::from(i) / 2_000.3;
                let moved = past_whole_pixels(end, side, 0..=15);
                assert!((0.0..8_000.0).contains(&(moved - end)), "{end}: {moved}");
                for z in 0..=15 {
                    let pixel = world / f64::from(side) / f64::from(z).exp2();
                    assert!((moved / pixel).fract() >= 0.1, "{end} at level {z}");
                }
            }
        }
    }

    /// One frame of a window 200 by 100.
    fn render<S: 'static>(
        gpu: &RuneGpu,
        target: &Offscreen,
        ui: &mut Renderer,
        map: &mut MapCompositor<S>,
        rt: &mut Runtime<S>,
    ) {
        rt.frame(1.0 / 60.0);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        map.render(&mut Frame {
            device: &gpu.device,
            queue: &gpu.queue,
            encoder: &mut encoder,
            target: &target.view,
            format: OFFSCREEN_FORMAT,
            size: (200, 100),
            dt: 0.0,
            update_ms: 0.0,
            rt,
            ui,
        });
        target.copy(&mut encoder);
        gpu.queue.submit([encoder.finish()]);
    }

    /// One tile of four is damaged, in its bytes or because the file ends in it: the pack is said to
    /// be damaged, and the other three are drawn.
    #[test]
    fn a_damaged_tile_is_told_and_the_rest_of_the_pack_drawn() {
        const WORLD: [f64; 4] = [-180.0, -85.0, 180.0, 85.0];
        let dir = std::env::temp_dir().join(format!("dionysus-map-damaged-{}", std::process::id()));
        let land = tiny_pack::LAND;
        let pack = |name: &str, tiles: &[&[u8]], cut: u64| {
            let file = tiny_pack::write_tiles(&dir, name, WORLD, "4.15.2", tiles);
            let pack = Arc::new(Pack::open(&file).expect("a pack"));
            let open = std::fs::File::options().write(true).open(&file);
            let open = open.expect("the pack's file");
            let bytes = open.metadata().expect("its size").len();
            open.set_len(bytes - cut).expect("cut it");
            pack
        };
        // North-west, south-west, south-east, north-east.
        let cases = [
            (pack("good", &[land; 4], 0), None, None),
            (
                pack("bytes", &[&[0xff; 9], land, land, land], 0),
                Some("tile: proto error"),
                Some(0),
            ),
            (
                pack("cut", &[land; 4], 1),
                Some("the file ends inside a tile"),
                Some(3),
            ),
        ];
        let colours = Colours::new(&Look::default());
        let gpu = RuneGpu::headless();
        let target = Offscreen::new(&gpu.device, 200, 100);
        for (pack, why, hole) in cases {
            let camera = Camera::new((200.0, 100.0), Place::new(0.0, 0.0).expect("there"), 1.2);
            let packs = vec![pack.clone()];
            let woken = Arc::new(AtomicBool::default());
            let wakes = woken.clone();
            let mut map = MapCompositor::new(
                |s: &Vec<Arc<Pack>>| s,
                move |_| Some((camera, Look::default())),
                move || wakes.store(true, Relaxed),
            )
            .expect("threads");
            let view = |_: &Vec<Arc<Pack>>, _: &mut Cx<Vec<Arc<Pack>>>| -> El {
                effect(MAP_SLOT).key("map").size(200.0, 100.0)
            };
            let env = Env {
                system_dark: true,
                scale: 1.0,
            };
            let mut rt = Runtime::new(packs, view, (200.0, 100.0), env);
            rt.track_marks = true;
            let mut ui = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
            let wanted: [bool; 4] = std::array::from_fn(|i| Some(i) != hole);
            let mut drawn = [false; 4];
            for _ in 0..500 {
                render(&gpu, &target, &mut ui, &mut map, &mut rt);
                let pixels = target.read(&gpu.device);
                let land = dionysus_theme::rgb(&colours.land.hex()[..7]);
                drawn = [(50, 25), (50, 75), (150, 75), (150, 25)].map(|(x, y)| {
                    let at = (y * 200 + x) * 4;
                    (0..3).all(|i| pixels[at + i].abs_diff(land[i]) <= 2)
                });
                if drawn == wanted && crate::damaged(&pack).is_some() == why.is_some() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            let said = crate::damaged(&pack);
            assert_eq!(drawn, wanted, "{said:?}");
            assert!(woken.load(Relaxed));
            match (&said, why) {
                (None, None) => {}
                (Some(said), Some(why)) => assert!(said.to_string().contains(why), "{said}"),
                other => panic!("{other:?}"),
            }
        }
        std::fs::remove_dir_all(dir).expect("remove the packs");
    }

    struct Host {
        packs: Vec<Arc<Pack>>,
        shows_map: bool,
    }

    /// What the host adds is drawn, and what it takes away is closed, map on screen or not.
    #[test]
    fn packs_come_and_go_while_the_map_is_open() {
        let dir = std::env::temp_dir().join(format!("dionysus-map-ground-{}", std::process::id()));
        let pack = |name: &str| {
            let file = tiny_pack::write(&dir, name, [-66.5, 43.3, -59.6, 47.1], "4.15.2");
            Arc::new(Pack::open(&file).expect("a pack"))
        };
        let view = |s: &Host, _: &mut Cx<Host>| -> El {
            let map = s
                .shows_map
                .then(|| effect(MAP_SLOT).key("map").size(200.0, 100.0));
            el().size(200.0, 100.0).children(map)
        };
        let host = Host {
            packs: vec![pack("a")],
            shows_map: true,
        };
        let env = Env {
            system_dark: true,
            scale: 1.0,
        };
        let mut rt = Runtime::new(host, view, (200.0, 100.0), env);
        rt.track_marks = true;
        let halifax = Place::new(44.65, -63.57).expect("Halifax");
        let camera = Camera::new((200.0, 100.0), halifax, 8.0);
        let mut map = MapCompositor::new(
            |s: &Host| &s.packs,
            move |_: &Host| Some((camera, Look::default())),
            || (),
        )
        .expect("threads");
        let gpu = RuneGpu::headless();
        let target = Offscreen::new(&gpu.device, 200, 100);
        let mut ui = Renderer::new(&gpu.device, OFFSCREEN_FORMAT);
        let mut draw = |rt: &mut Runtime<Host>| {
            render(&gpu, &target, &mut ui, &mut map, rt);
            map.gpu
                .as_mut()
                .map(|g| g.map.layers_mut().iter_mut().count())
        };
        // A tile on its way keeps its pack open until it has been read.
        let closed = |pack: &std::sync::Weak<Pack>| {
            (0..500).any(|_| {
                std::thread::sleep(Duration::from_millis(5));
                pack.strong_count() == 0
            })
        };
        assert_eq!(draw(&mut rt), Some(1));
        rt.update(|s, _| s.packs.push(pack("b")));
        assert_eq!(draw(&mut rt), Some(2));
        let first = Arc::downgrade(&rt.state.packs[0]);
        rt.update(|s, _| drop(s.packs.remove(0)));
        assert_eq!(draw(&mut rt), Some(1));
        assert!(closed(&first), "a pack removed while its map shows");
        let second = Arc::downgrade(&rt.state.packs[0]);
        rt.update(|s, _| s.shows_map = false);
        // Until it has faded out.
        for _ in 0..60 {
            draw(&mut rt);
        }
        rt.update(|s, _| s.packs.clear());
        assert_eq!(draw(&mut rt), None);
        assert!(closed(&second), "a pack removed while no map shows");
        std::fs::remove_dir_all(dir).expect("remove the packs");
    }

    #[test]
    fn a_window_never_needs_more_tiles_than_galileo_keeps() {
        assert_eq!(tile_side((1280, 800), 1.0), 1024);
        assert_eq!(tile_side((2560, 1600), 2.0), 1024);
        assert_eq!(tile_side((3840, 2160), 1.0), 2048);
    }
}
