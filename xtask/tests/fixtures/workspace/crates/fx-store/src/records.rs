use fx_core::Run;

pub fn save(run: &Run) -> u64 {
    crate::files::write(run.id.0)
}
