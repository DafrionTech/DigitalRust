//! A pack's tiles for Galileo (ADR-037 decision 2).

use std::pin::Pin;
use std::sync::Arc;

use dionysus_map_pack::Pack;
use galileo::layer::vector_tile_layer::tile_provider::loader::{TileLoadError, VectorTileLoader};
use galileo::tile_schema::TileIndex;
use galileo_mvt::MvtTile;

pub(crate) struct PackTiles(pub Arc<Pack>);

impl PackTiles {
    fn read(&self, at: TileIndex) -> Result<MvtTile, TileLoadError> {
        let (Ok(z), Ok(x), Ok(y)) = (at.z.try_into(), at.x.try_into(), at.y.try_into()) else {
            return Err(TileLoadError::DoesNotExist);
        };
        match self.0.tile(z, x, y) {
            Ok(Some(bytes)) => MvtTile::decode(&*bytes, true).map_err(|_| TileLoadError::Decoding),
            Ok(None) => Err(TileLoadError::DoesNotExist),
            Err(_) => Err(TileLoadError::Decoding),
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
