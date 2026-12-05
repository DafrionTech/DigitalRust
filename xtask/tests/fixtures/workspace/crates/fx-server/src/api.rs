pub fn start_run() -> u64 {
    if crate::health::ok() {
        fx_store::records::save(&fx_core::runs::Run::first())
    } else {
        0
    }
}

pub fn status() -> bool {
    super::health::ok()
}
