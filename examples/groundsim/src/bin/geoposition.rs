//! Project a synthetic Fabric journal into geographic positions on stdout.
use digitalrust_simulation_fabric::Observer;
use groundsim::geography::GeoGrid;
use std::{
    env,
    io::{self, Write},
    thread,
    time::Duration,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() != 5 {
        return Err("usage: geoposition JOURNAL RUN_ID LAT LON CELL_METRES".into());
    }
    let grid = GeoGrid::new(args[2].parse()?, args[3].parse()?, args[4].parse()?)?;
    let mut observer = Observer::open(&args[0], &args[1], &format!("geo-{}", std::process::id()))?;
    eprintln!("geographic observer ready");
    let mut expected = 1;
    loop {
        for mut event in observer.fetch()? {
            if event.sequence != expected {
                return Err(format!(
                    "missing simulation events: expected sequence {expected}, received {}",
                    event.sequence
                )
                .into());
            }
            expected += 1;
            let stopped = event.event_type == "simulation.stopped";
            let p = &event.payload;
            let pos = match event.event_type.as_str() {
                "entity.created" if p["kind"] == "GroundUnit" => Some((&p["properties"], true)),
                "entity.position" => Some((p, false)),
                _ => None,
            };
            if let Some((p, created)) = pos {
                let x = p["x"].as_i64().ok_or("missing x")?;
                let y = p["y"].as_i64().ok_or("missing y")?;
                let (lat, lon) = grid.cell_center(x, y)?;
                let team = if created {
                    p["team"].as_str().map(str::to_owned)
                } else {
                    None
                };
                event.event_type = "simulation.geographic_position".into();
                event.payload = serde_json::json!({"x":x,"y":y,"lat":lat,"lon":lon,"team":team,"cell_metres":args[4].parse::<f64>()?,"initial":created});
                println!("{}", serde_json::to_string(&event)?);
                io::stdout().flush()?;
            }
            if stopped {
                return Ok(());
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
}
