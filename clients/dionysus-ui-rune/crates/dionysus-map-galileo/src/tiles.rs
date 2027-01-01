//! A pack's tiles for Galileo (ADR-037 decision 2).

use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use dionysus_map_pack::{Pack, Refusal};
use galileo::layer::vector_tile_layer::tile_provider::loader::{TileLoadError, VectorTileLoader};
use galileo::tile_schema::TileIndex;
use galileo_mvt::MvtTile;

/// The open packs with a tile that could not be read, and why the first one could not.
static DAMAGED: Mutex<Vec<(Weak<Pack>, Refusal)>> = Mutex::new(Vec::new());

/// Why a tile of `pack` could not be read, once the map has met one; until the pack is closed.
/// Reads nothing, so the UI thread may ask for every frame.
pub fn damaged(pack: &Arc<Pack>) -> Option<Refusal> {
    let all = DAMAGED.lock().unwrap_or_else(PoisonError::into_inner);
    let found = all.iter().find(|d| d.0.as_ptr() == Arc::as_ptr(pack))?;
    Some(found.1.clone())
}

pub(crate) struct PackTiles {
    pub pack: Arc<Pack>,
    /// Has the window say that the pack is damaged.
    pub wake: Arc<dyn Fn() + Send + Sync>,
}

impl PackTiles {
    fn damaged(&self, why: Refusal) -> TileLoadError {
        let mut all = DAMAGED.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|d| d.0.strong_count() > 0);
        let new = all.iter().all(|d| d.0.as_ptr() != Arc::as_ptr(&self.pack));
        if new {
            all.push((Arc::downgrade(&self.pack), why));
        }
        drop(all);
        if new {
            (self.wake)();
        }
        TileLoadError::Decoding
    }

    fn read(&self, at: TileIndex) -> Result<MvtTile, TileLoadError> {
        let (Ok(z), Ok(x), Ok(y)) = (at.z.try_into(), at.x.try_into(), at.y.try_into()) else {
            return Err(TileLoadError::DoesNotExist);
        };
        match self.pack.tile(z, x, y) {
            // No layers is a valid tile of nothing, which Galileo takes for an error.
            Ok(Some(bytes)) if bytes.is_empty() => Err(TileLoadError::DoesNotExist),
            Ok(Some(bytes)) => MvtTile::decode(&*bytes, true)
                .map_err(|why| self.damaged(Refusal::Damaged(format!("tile: {why}")))),
            Ok(None) => Err(TileLoadError::DoesNotExist),
            Err(why) => Err(self.damaged(why)),
        }
    }
}

impl VectorTileLoader for PackTiles {
    // What `async_trait` makes of `async fn load`. Galileo calls it on a thread of the map's own
    // runtime, which does nothing else, so the read may block there.
    fn load<'a, 'f>(
        &'a self,
        at: TileIndex,
    ) -> Pin<Box<dyn Future<Output = Result<MvtTile, TileLoadError>> + Send + 'f>>
    where
        'a: 'f,
        Self: 'f,
    {
        Box::pin(async move { self.read(at) })
    }
}
