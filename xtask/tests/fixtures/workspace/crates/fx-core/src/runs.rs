use crate::ids::RunId;

pub struct Run {
    pub id: RunId,
}

impl Run {
    pub fn first() -> Self {
        Run { id: super::ids::RunId(1) }
    }
}
