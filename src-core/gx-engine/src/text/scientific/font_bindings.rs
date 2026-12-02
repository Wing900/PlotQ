//! Declarative font-role resources, indexed in the existing verified manifest.
use super::syntax::FontRole;
use super::{ScientificError, ScientificFamily};

const ROLES: &[&str] = &[
    "normal", "rm", "it", "bf", "nonunirm", "nonuniit", "nonunibf", "cmmi10", "cmr10", "cmti10",
    "cmsy10", "cmb10", "cmex10", "cmss10", "cmtt10",
];
fn family_index(family: ScientificFamily) -> usize {
    match family {
        ScientificFamily::DejaVuSans => 0,
        ScientificFamily::DejaVuSerif => 1,
        ScientificFamily::Stix => 2,
        ScientificFamily::StixSans => 3,
        ScientificFamily::ComputerModern => 4,
        ScientificFamily::Custom => 5,
    }
}

/// Math font role declarations; this contains identities, never font bytes.
#[derive(Debug, Clone)]
pub struct ScientificFontBindings {
    slots: [[Option<usize>; 15]; 6],
    pub(crate) default: FontRole,
    pub(crate) fallback: Option<ScientificFamily>,
}
impl ScientificFontBindings {
    /// Parse the declared MathText default and custom-font fallback policy.
    pub fn new(default: &str, fallback: Option<&str>) -> Result<Self, ScientificError> {
        let default = match default {
            "normal" => FontRole::Normal,
            "rm" => FontRole::Roman,
            "it" => FontRole::Italic,
            "bf" => FontRole::Bold,
            "default" | "regular" => FontRole::Default,
            _ => return Err(ScientificError::UnsupportedSyntax),
        };
        let fallback = fallback.map(str::parse).transpose()?;
        if fallback.is_some_and(|family| {
            !matches!(
                family,
                ScientificFamily::ComputerModern
                    | ScientificFamily::Stix
                    | ScientificFamily::StixSans
            )
        }) {
            return Err(ScientificError::UnsupportedFont);
        }
        Ok(Self {
            slots: [[None; 15]; 6],
            default,
            fallback,
        })
    }
    /// Bind `family.role` to a verified manifest position. No font is loaded here.
    pub fn bind(&mut self, name: &str, position: usize) -> Result<(), ScientificError> {
        let (family, role) = name
            .split_once('.')
            .ok_or(ScientificError::UnsupportedFont)?;
        let family: ScientificFamily = family.parse()?;
        let slot = ROLES
            .iter()
            .position(|&name| name == role)
            .ok_or(ScientificError::UnsupportedFont)?;
        self.slots[family_index(family)][slot] = Some(position);
        Ok(())
    }
    pub(crate) fn position(&self, family: ScientificFamily, role: &str) -> Option<usize> {
        if role == "primary" {
            return Some(0);
        }
        let slot = ROLES.iter().position(|&name| name == role)?;
        self.slots[family_index(family)][slot]
    }
}
