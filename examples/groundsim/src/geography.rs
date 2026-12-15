//! Small local grids (legacy square, SimManager odd-r hex) anchored to real geographic coordinates.
//! These are display/integration projections, not navigation or terrain modelling.
#[cfg(test)]
const EARTH_RADIUS_M: f64 = 6_371_008.8;
const MAX_OFFSET_M: f64 = 10_000.0;
/// Hex boards are larger (60x43); a local azimuthal projection stays display-accurate at 50 km.
const MAX_HEX_OFFSET_M: f64 = 50_000.0;

/// The origin is the south-west corner of cell (0, 0), in WGS84 degrees.
#[derive(Debug, Clone, Copy)]
pub struct GeoGrid {
    lat: f64,
    lon: f64,
    cell_m: f64,
}
impl GeoGrid {
    pub fn new(lat: f64, lon: f64, cell_m: f64) -> Result<Self, &'static str> {
        if !lat.is_finite()
            || !lon.is_finite()
            || !cell_m.is_finite()
            || !(-80.0..=80.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
            || !(0.0..=MAX_OFFSET_M).contains(&cell_m)
            || cell_m == 0.0
        {
            return Err("invalid geographic grid origin or cell size");
        }
        Ok(Self { lat, lon, cell_m })
    }

    /// A marker location 500 km southwest of the exercise origin.
    pub fn removal_position(&self) -> Result<(f64, f64), &'static str> {
        let origin =
            r3akt_map_core::Position::new(self.lat, self.lon).map_err(|_| "invalid origin")?;
        let p = r3akt_map_core::sensor_geometry::destination(origin, 225.0, 500_000.0)?;
        Ok((p.lat(), p.lon()))
    }
    /// Project the centre of a non-negative cell; x is east and y is north.
    /// Uses a spherical local azimuthal equidistant projection, bounded to 10 km.
    pub fn cell_center(&self, x: i64, y: i64) -> Result<(f64, f64), &'static str> {
        if x < 0 || y < 0 {
            return Err("negative cell coordinate");
        }
        let east = (x as f64 + 0.5) * self.cell_m;
        let north = (y as f64 + 0.5) * self.cell_m;
        let distance = east.hypot(north);
        if !distance.is_finite() || distance > MAX_OFFSET_M {
            return Err("cell is outside the local projection");
        }
        let origin =
            r3akt_map_core::Position::new(self.lat, self.lon).map_err(|_| "invalid origin")?;
        let bearing = east.atan2(north).to_degrees();
        let position = r3akt_map_core::sensor_geometry::destination(origin, bearing, distance)?;
        Ok((position.lat(), position.lon()))
    }
}

/// A board cell and its projected `(lat, lon)`.
pub type Corner = ((i64, i64), (f64, f64));

/// Odd-r hex board as SimManager/Rune draws it: row 0 at the top, odd rows shifted half a hex
/// east, north up. The origin is the centre of cell (0, 0) (top-left); `spacing_m` is the
/// distance between neighbouring hex centres. Only cells on the declared board project.
#[derive(Debug, Clone, Copy)]
pub struct HexGrid {
    lat: f64,
    lon: f64,
    spacing_m: f64,
    width: i64,
    height: i64,
}
impl HexGrid {
    /// Validates the origin, spacing and the whole board footprint before any marker is sent.
    pub fn new(
        lat: f64,
        lon: f64,
        spacing_m: f64,
        width: i64,
        height: i64,
    ) -> Result<Self, String> {
        if !lat.is_finite()
            || !lon.is_finite()
            || !spacing_m.is_finite()
            || !(-80.0..=80.0).contains(&lat)
            || !(-180.0..=180.0).contains(&lon)
            || spacing_m <= 0.0
            || !(1..=1000).contains(&width)
            || !(1..=1000).contains(&height)
        {
            return Err("invalid hex grid origin, centre spacing or board size".into());
        }
        let grid = Self {
            lat,
            lon,
            spacing_m,
            width,
            height,
        };
        grid.footprint()?;
        Ok(grid)
    }
    /// Corner cells plus the east edge of the first odd row (odd rows extend half a hex further).
    pub fn footprint(&self) -> Result<Vec<Corner>, String> {
        let (w, h) = (self.width - 1, self.height - 1);
        let mut cells = vec![(0, 0), (w, 0), (0, h), (w, h)];
        if h >= 1 {
            cells.push((w, 1));
        }
        cells.dedup();
        cells
            .into_iter()
            .map(|(x, y)| {
                self.cell_center(x, y)
                    .map(|p| ((x, y), p))
                    .map_err(|e| format!("invalid board corner ({x},{y}): {e}"))
            })
            .collect()
    }
    /// Project the centre of an on-board cell.
    pub fn cell_center(&self, x: i64, y: i64) -> Result<(f64, f64), &'static str> {
        if !(0..self.width).contains(&x) || !(0..self.height).contains(&y) {
            return Err("cell is outside the hex board");
        }
        let (cx, cy) = crate::hex_center(x, y);
        let east = cx * self.spacing_m;
        let north = -cy * self.spacing_m;
        let distance = east.hypot(north);
        if !distance.is_finite() || distance > MAX_HEX_OFFSET_M {
            return Err("cell is outside the local projection");
        }
        let origin =
            r3akt_map_core::Position::new(self.lat, self.lon).map_err(|_| "invalid origin")?;
        if distance == 0.0 {
            return Ok((origin.lat(), origin.lon()));
        }
        let bearing = east.atan2(north).to_degrees();
        let p = r3akt_map_core::sensor_geometry::destination(origin, bearing, distance)?;
        Ok((p.lat(), p.lon()))
    }
}

/// The projection a marker sender uses: the legacy square grid or the SimManager hex board.
#[derive(Debug, Clone, Copy)]
pub enum Grid {
    Square(GeoGrid),
    Hex(HexGrid),
}
impl Grid {
    pub fn cell_center(&self, x: i64, y: i64) -> Result<(f64, f64), &'static str> {
        match self {
            Self::Square(g) => g.cell_center(x, y),
            Self::Hex(g) => g.cell_center(x, y),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn square_steps_move_east_and_north_by_about_one_cell() {
        let grid = GeoGrid::new(44.65, -63.58, 100.0).unwrap();
        let (lat, lon) = grid.cell_center(0, 0).unwrap();
        let (east_lat, east_lon) = grid.cell_center(1, 0).unwrap();
        let (north_lat, north_lon) = grid.cell_center(0, 1).unwrap();
        assert!((east_lat - lat).abs() < 0.00001);
        assert!((north_lon - lon).abs() < 0.00001);
        let east_m = (east_lon - lon).to_radians() * EARTH_RADIUS_M * lat.to_radians().cos();
        let north_m = (north_lat - lat).to_radians() * EARTH_RADIUS_M;
        assert!((east_m - 100.0).abs() < 0.1);
        assert!((north_m - 100.0).abs() < 0.1);
    }
    #[test]
    fn rejects_invalid_and_distant_cells_and_wraps_longitude() {
        assert!(GeoGrid::new(f64::NAN, 0.0, 1.0).is_err());
        assert!(GeoGrid::new(81.0, 0.0, 1.0).is_err());
        assert!(GeoGrid::new(0.0, 0.0, 0.0).is_err());
        let grid = GeoGrid::new(0.0, 179.9999, 100.0).unwrap();
        assert!(grid.cell_center(-1, 0).is_err());
        assert!(grid.cell_center(100, 0).is_err());
        assert!(grid.cell_center(0, 0).unwrap().1 < -179.0);
    }

    fn metres(a: (f64, f64), b: (f64, f64)) -> f64 {
        let p = |(lat, lon)| r3akt_map_core::Position::new(lat, lon).unwrap();
        r3akt_map_core::sensor_geometry::distance_and_bearing(p(a), p(b)).0
    }
    #[test]
    fn hex_neighbours_are_one_spacing_apart_on_both_row_parities() {
        let grid = HexGrid::new(44.65, -63.58, 100.0, 60, 43).unwrap();
        for (x, y) in [(10, 10), (10, 11)] {
            let c = grid.cell_center(x, y).unwrap();
            for (nx, ny) in crate::hex_neighbors(x, y) {
                let d = metres(c, grid.cell_center(nx, ny).unwrap());
                assert!((d - 100.0).abs() < 0.5, "({x},{y})->({nx},{ny}) {d}");
            }
        }
        // Row 0 at the top and north up: higher rows are further south; odd rows shift east.
        let (lat0, lon0) = grid.cell_center(0, 0).unwrap();
        let (lat1, lon1) = grid.cell_center(0, 1).unwrap();
        assert!(lat1 < lat0 && lon1 > lon0);
        assert!((lat0 - 44.65).abs() < 1e-9 && (lon0 + 63.58).abs() < 1e-9);
    }
    #[test]
    fn hex_board_rejects_off_board_cells_and_oversized_footprints() {
        let grid = HexGrid::new(44.65, -63.58, 100.0, 60, 43).unwrap();
        for (x, y) in [(-1, 0), (0, -1), (60, 0), (0, 43)] {
            assert!(grid.cell_center(x, y).is_err());
        }
        assert!(grid.cell_center(59, 42).is_ok());
        assert_eq!(grid.footprint().unwrap().len(), 5);
        let original = HexGrid::new(44.65, -63.58, 100.0, 50, 25).unwrap();
        assert!(original.cell_center(49, 24).is_ok() && original.cell_center(50, 24).is_err());
        assert!(HexGrid::new(44.65, -63.58, 1000.0, 60, 43).is_err());
        assert!(HexGrid::new(44.65, -63.58, 0.0, 60, 43).is_err());
        assert!(HexGrid::new(85.0, -63.58, 100.0, 60, 43).is_err());
        assert!(HexGrid::new(44.65, -63.58, 100.0, 0, 43).is_err());
    }
    #[test]
    fn hex_board_wraps_longitude_east_of_the_antimeridian() {
        let grid = HexGrid::new(0.0, 179.999, 100.0, 60, 43).unwrap();
        assert!(grid.cell_center(59, 1).unwrap().1 < -179.0);
    }
}
