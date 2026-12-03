use serde::{Deserialize, Deserializer, Serialize};
use thiserror::Error;

/// A renderer-neutral geometry validation failure.
#[derive(Debug, Clone, PartialEq, Error)]
pub enum GeometryError {
    /// A coordinate or dimension is NaN or infinite.
    #[error("{field} must be finite, got {value}")]
    NonFinite {
        /// Invalid field name.
        field: &'static str,
        /// Invalid value.
        value: f64,
    },
    /// A size, scale, or line width is zero or negative.
    #[error("{field} must be greater than zero, got {value}")]
    NonPositive {
        /// Invalid field name.
        field: &'static str,
        /// Invalid value.
        value: f64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(transparent)]
pub(crate) struct Finite(f64);

impl Finite {
    pub(crate) fn new(field: &'static str, value: f64) -> Result<Self, GeometryError> {
        if value.is_finite() {
            Ok(Self(value))
        } else {
            Err(GeometryError::NonFinite { field, value })
        }
    }

    pub(crate) const fn get(self) -> f64 {
        self.0
    }
}

impl<'de> Deserialize<'de> for Finite {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = f64::deserialize(deserializer)?;
        Self::new("value", value).map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(transparent)]
pub(crate) struct PositiveFinite(f64);

impl PositiveFinite {
    pub(crate) fn new(field: &'static str, value: f64) -> Result<Self, GeometryError> {
        let value = Finite::new(field, value)?.get();
        if value > 0.0 {
            Ok(Self(value))
        } else {
            Err(GeometryError::NonPositive { field, value })
        }
    }

    pub(crate) const fn new_unchecked(value: f64) -> Self {
        Self(value)
    }

    pub(crate) const fn get(self) -> f64 {
        self.0
    }
}

impl<'de> Deserialize<'de> for PositiveFinite {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = f64::deserialize(deserializer)?;
        Self::new("value", value).map_err(serde::de::Error::custom)
    }
}

/// A point in logical view coordinates, independent of pixels or UI toolkits.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    x: Finite,
    y: Finite,
}

impl Point {
    /// Creates a point with finite logical coordinates.
    pub fn new(x: f64, y: f64) -> Result<Self, GeometryError> {
        Ok(Self {
            x: Finite::new("x", x)?,
            y: Finite::new("y", y)?,
        })
    }

    /// Logical horizontal coordinate.
    #[must_use]
    pub const fn x(self) -> f64 {
        self.x.get()
    }

    /// Logical vertical coordinate.
    #[must_use]
    pub const fn y(self) -> f64 {
        self.y.get()
    }
}

/// Positive logical bounds for one graphical occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    x: Finite,
    y: Finite,
    width: PositiveFinite,
    height: PositiveFinite,
}

impl Bounds {
    /// Creates bounds with finite coordinates and positive dimensions.
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Result<Self, GeometryError> {
        Ok(Self {
            x: Finite::new("x", x)?,
            y: Finite::new("y", y)?,
            width: PositiveFinite::new("width", width)?,
            height: PositiveFinite::new("height", height)?,
        })
    }

    /// Logical horizontal origin.
    #[must_use]
    pub const fn x(self) -> f64 {
        self.x.get()
    }

    /// Logical vertical origin.
    #[must_use]
    pub const fn y(self) -> f64 {
        self.y.get()
    }

    /// Positive logical width.
    #[must_use]
    pub const fn width(self) -> f64 {
        self.width.get()
    }

    /// Positive logical height.
    #[must_use]
    pub const fn height(self) -> f64 {
        self.height.get()
    }
}

/// Optional logical canvas extent and renderer-independent scale.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ViewCanvas {
    width: Option<PositiveFinite>,
    height: Option<PositiveFinite>,
    scale: PositiveFinite,
}

impl ViewCanvas {
    /// Creates canvas metadata. Omitted dimensions allow the canvas to grow dynamically.
    pub fn new(width: Option<f64>, height: Option<f64>, scale: f64) -> Result<Self, GeometryError> {
        Ok(Self {
            width: width
                .map(|value| PositiveFinite::new("canvas width", value))
                .transpose()?,
            height: height
                .map(|value| PositiveFinite::new("canvas height", value))
                .transpose()?,
            scale: PositiveFinite::new("canvas scale", scale)?,
        })
    }

    /// Optional logical width.
    #[must_use]
    pub const fn width(self) -> Option<f64> {
        match self.width {
            Some(width) => Some(width.get()),
            None => None,
        }
    }

    /// Optional logical height.
    #[must_use]
    pub const fn height(self) -> Option<f64> {
        match self.height {
            Some(height) => Some(height.get()),
            None => None,
        }
    }

    /// Positive logical scale.
    #[must_use]
    pub const fn scale(self) -> f64 {
        self.scale.get()
    }
}

impl Default for ViewCanvas {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            scale: PositiveFinite::new_unchecked(1.0),
        }
    }
}
