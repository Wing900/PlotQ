//! Source logarithm domain and clipped masked assignment declarations.

/// One source element's logarithm domain and subsequent assignment masks.
pub struct Masks {
    /// Mask used to replace invalid logarithm storage with its source fill.
    pub domain: bool,
    /// Whether the clip assignment writes this element's storage.
    pub clip_write: bool,
    /// Mask after the optional clip assignment.
    pub result: bool,
}

/// A masked boolean index changes storage without clearing the result mask.
pub fn element(value: f64, source_mask: bool, masked: bool, clip: bool, hard: bool) -> Masks {
    let below = value <= 0.;
    let domain = masked && (source_mask || below);
    Masks {
        domain,
        clip_write: clip && below && (!hard || !domain),
        result: domain,
    }
}
