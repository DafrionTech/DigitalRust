use serde::{Deserialize, Serialize};

use crate::geometry::{GeometryError, PositiveFinite};

/// Renderer-independent RGBA color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Color {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
    /// Alpha channel.
    pub a: u8,
}

impl Color {
    /// Creates an RGBA color.
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Creates an opaque RGB color.
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::rgba(r, g, b, u8::MAX)
    }
}

/// Small, generic node-style overrides applied on top of canonical DAF notation.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct StyleOverrides {
    fill_color: Option<Color>,
    line_color: Option<Color>,
    text_color: Option<Color>,
    line_width: Option<PositiveFinite>,
}

impl StyleOverrides {
    /// Overrides the fill color.
    #[must_use]
    pub const fn with_fill_color(mut self, color: Color) -> Self {
        self.fill_color = Some(color);
        self
    }

    /// Overrides the line color.
    #[must_use]
    pub const fn with_line_color(mut self, color: Color) -> Self {
        self.line_color = Some(color);
        self
    }

    /// Overrides the text color.
    #[must_use]
    pub const fn with_text_color(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }

    /// Overrides the logical line width.
    pub fn with_line_width(mut self, width: f64) -> Result<Self, GeometryError> {
        self.line_width = Some(PositiveFinite::new("line width", width)?);
        Ok(self)
    }

    /// Fill-color override.
    #[must_use]
    pub const fn fill_color(&self) -> Option<Color> {
        self.fill_color
    }

    /// Line-color override.
    #[must_use]
    pub const fn line_color(&self) -> Option<Color> {
        self.line_color
    }

    /// Text-color override.
    #[must_use]
    pub const fn text_color(&self) -> Option<Color> {
        self.text_color
    }

    /// Positive logical line-width override.
    #[must_use]
    pub const fn line_width(&self) -> Option<f64> {
        match self.line_width {
            Some(width) => Some(width.get()),
            None => None,
        }
    }
}

/// Small, generic connector-style overrides applied on top of canonical DAF notation.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ConnectorStyleOverrides {
    line_color: Option<Color>,
    text_color: Option<Color>,
    line_width: Option<PositiveFinite>,
}

impl ConnectorStyleOverrides {
    /// Overrides the connector line color.
    #[must_use]
    pub const fn with_line_color(mut self, color: Color) -> Self {
        self.line_color = Some(color);
        self
    }

    /// Overrides connector-label text color.
    #[must_use]
    pub const fn with_text_color(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }

    /// Overrides the positive logical connector width.
    pub fn with_line_width(mut self, width: f64) -> Result<Self, GeometryError> {
        self.line_width = Some(PositiveFinite::new("connector line width", width)?);
        Ok(self)
    }

    /// Line-color override.
    #[must_use]
    pub const fn line_color(&self) -> Option<Color> {
        self.line_color
    }

    /// Text-color override.
    #[must_use]
    pub const fn text_color(&self) -> Option<Color> {
        self.text_color
    }

    /// Positive logical line-width override.
    #[must_use]
    pub const fn line_width(&self) -> Option<f64> {
        match self.line_width {
            Some(width) => Some(width.get()),
            None => None,
        }
    }
}

/// View-specific node state; canonical shapes and decorators remain in DAF notation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodePresentation {
    label_visible: bool,
    stereotype_visible: bool,
    collapsed: bool,
    rectangle_notation: bool,
    is_composite: bool,
    style_overrides: StyleOverrides,
}

impl NodePresentation {
    /// Sets label visibility.
    #[must_use]
    pub const fn with_label_visible(mut self, visible: bool) -> Self {
        self.label_visible = visible;
        self
    }

    /// Sets stereotype-label visibility.
    #[must_use]
    pub const fn with_stereotype_visible(mut self, visible: bool) -> Self {
        self.stereotype_visible = visible;
        self
    }

    /// Sets diagram-local collapsed state.
    #[must_use]
    pub const fn with_collapsed(mut self, collapsed: bool) -> Self {
        self.collapsed = collapsed;
        self
    }

    /// Selects the diagram-local rectangular notation switch.
    #[must_use]
    pub const fn with_rectangle_notation(mut self, enabled: bool) -> Self {
        self.rectangle_notation = enabled;
        self
    }

    /// Selects the diagram-local composite notation switch.
    #[must_use]
    pub const fn with_is_composite(mut self, enabled: bool) -> Self {
        self.is_composite = enabled;
        self
    }

    /// Sets generic view-specific style overrides.
    #[must_use]
    pub fn with_style_overrides(mut self, overrides: StyleOverrides) -> Self {
        self.style_overrides = overrides;
        self
    }

    /// Whether the semantic element label is visible.
    #[must_use]
    pub const fn label_visible(&self) -> bool {
        self.label_visible
    }

    /// Whether the stereotype label is visible.
    #[must_use]
    pub const fn stereotype_visible(&self) -> bool {
        self.stereotype_visible
    }

    /// Whether this occurrence is collapsed.
    #[must_use]
    pub const fn collapsed(&self) -> bool {
        self.collapsed
    }

    /// Whether rectangular notation is selected for this occurrence.
    #[must_use]
    pub const fn rectangle_notation(&self) -> bool {
        self.rectangle_notation
    }

    /// Whether composite notation is selected for this occurrence.
    #[must_use]
    pub const fn is_composite(&self) -> bool {
        self.is_composite
    }

    /// View-specific node style overrides.
    #[must_use]
    pub const fn style_overrides(&self) -> &StyleOverrides {
        &self.style_overrides
    }
}

impl Default for NodePresentation {
    fn default() -> Self {
        Self {
            label_visible: true,
            stereotype_visible: true,
            collapsed: false,
            rectangle_notation: false,
            is_composite: false,
            style_overrides: StyleOverrides::default(),
        }
    }
}

/// View-specific connector label and style state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConnectorPresentation {
    label_visible: bool,
    source_label_visible: bool,
    target_label_visible: bool,
    style_overrides: ConnectorStyleOverrides,
}

impl ConnectorPresentation {
    /// Sets main-label visibility.
    #[must_use]
    pub const fn with_label_visible(mut self, visible: bool) -> Self {
        self.label_visible = visible;
        self
    }

    /// Sets source-end label visibility.
    #[must_use]
    pub const fn with_source_label_visible(mut self, visible: bool) -> Self {
        self.source_label_visible = visible;
        self
    }

    /// Sets target-end label visibility.
    #[must_use]
    pub const fn with_target_label_visible(mut self, visible: bool) -> Self {
        self.target_label_visible = visible;
        self
    }

    /// Sets generic view-specific connector style overrides.
    #[must_use]
    pub fn with_style_overrides(mut self, overrides: ConnectorStyleOverrides) -> Self {
        self.style_overrides = overrides;
        self
    }

    /// Whether the main relationship label is visible.
    #[must_use]
    pub const fn label_visible(&self) -> bool {
        self.label_visible
    }

    /// Whether the source-end label is visible.
    #[must_use]
    pub const fn source_label_visible(&self) -> bool {
        self.source_label_visible
    }

    /// Whether the target-end label is visible.
    #[must_use]
    pub const fn target_label_visible(&self) -> bool {
        self.target_label_visible
    }

    /// View-specific connector style overrides.
    #[must_use]
    pub const fn style_overrides(&self) -> &ConnectorStyleOverrides {
        &self.style_overrides
    }
}

impl Default for ConnectorPresentation {
    fn default() -> Self {
        Self {
            label_visible: true,
            source_label_visible: true,
            target_label_visible: true,
            style_overrides: ConnectorStyleOverrides::default(),
        }
    }
}
