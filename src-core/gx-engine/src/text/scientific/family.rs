use super::{ScientificError, ScientificMetric, ScientificParameters};

/// Builtin MathText policy; the output glyph face stays the regular primary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ScientificFamily {
    /// DejaVu Sans constants, italic metrics-face quad.
    DejaVuSans,
    /// DejaVu Serif constants, italic metrics-face quad.
    DejaVuSerif,
    /// STIX constants.
    Stix,
    /// STIX Sans constants.
    StixSans,
    /// Computer Modern constants.
    ComputerModern,
    /// User configured italic metrics face and primary glyph x-height.
    Custom,
}

impl std::str::FromStr for ScientificFamily {
    type Err = ScientificError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "dejavusans" => Ok(Self::DejaVuSans),
            "dejavuserif" => Ok(Self::DejaVuSerif),
            "stix" => Ok(Self::Stix),
            "stixsans" => Ok(Self::StixSans),
            "cm" => Ok(Self::ComputerModern),
            "custom" => Ok(Self::Custom),
            _ => Err(ScientificError::UnsupportedFont),
        }
    }
}

impl ScientificFamily {
    /// Whether this policy requires an explicitly declared metric-face quad.
    pub fn needs_quad_face(self) -> bool {
        matches!(self, Self::DejaVuSans | Self::DejaVuSerif | Self::Custom)
    }

    pub(crate) fn parameters(self, quad: ScientificMetric) -> ScientificParameters {
        match self {
            Self::DejaVuSans => ScientificParameters {
                quad,
                ..Default::default()
            },
            Self::DejaVuSerif => ScientificParameters {
                x_height: ScientificMetric::Em(1063.0 / 2048.0),
                quad,
                script_space: 0.05,
                delta: 0.025,
                sup1: 845.824 / 1063.0,
            },
            Self::Stix | Self::StixSans => ScientificParameters {
                x_height: ScientificMetric::Em(0.45),
                quad: ScientificMetric::Em(1.0),
                script_space: if self == Self::Stix { 0.1 } else { 0.05 },
                delta: 0.05,
                sup1: 413.0 / 450.0,
            },
            Self::ComputerModern => ScientificParameters {
                x_height: ScientificMetric::Em(451470.0 / 1048576.0),
                quad: ScientificMetric::Em(1048579.0 / 1048576.0),
                script_space: 0.132861328125,
                delta: 0.132861328125,
                sup1: 432949.0 / 451470.0,
            },
            Self::Custom => ScientificParameters {
                x_height: ScientificMetric::Glyph('x'),
                quad,
                script_space: 0.05,
                delta: 0.025,
                sup1: 0.7,
            },
        }
    }
}
