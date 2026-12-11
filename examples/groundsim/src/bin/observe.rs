use digitalrust_simulation_fabric::Observer;
use std::{env, thread, time::Duration};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: observe JOURNAL RUN_ID".into());
    }
    let mut observer = Observer::open(
        &args[0],
        &args[1],
        &format!("observer-{}", std::process::id()),
    )?;
    loop {
        let events = observer.fetch()?;
        let stopped = events
            .iter()
            .any(|event| event.event_type == "simulation.stopped");
        for event in events {
            println!("{}", serde_json::to_string(&event)?);
        }
        if stopped {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(100));
    }
}
