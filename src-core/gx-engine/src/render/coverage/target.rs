//! Coverage texture format, sample policy and byte accounting.
//!
//! The accounting names the textures that actually exist. With `sample_count ==
//! 1` there is one single-sample texture; with 4x MSAA there are two, the
//! multisampled attachment and the single-sample resolve. A budget that counted
//! a phantom MSAA texture for the single-sample case would misreport every
//! non-antialiased frame.

use super::CoverageError;

/// Storage format of the coverage target.
///
/// `R8Unorm` stores one normalized coverage value per sample in 8 bits. The
/// resolved value is only consumed as a multiplier for the source alpha. Wider
/// formats would cost bandwidth without adding information: with 4x MSAA the
/// resolved coverage can only take the values `k / 4`.
///
/// This is not the Agg coverage space. Agg carries an 8-bit *area* estimate per
/// pixel (`agg_basics.h:238 cover_scale_e`, `cover_mask = cover_full = 255`);
/// `k / 4` sample coverage only approximates it, and boundary pixels can
/// disagree. See `report` §Divergences in `tmp/c04-alpha-fix/handoff.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoverageFormat {
    /// One unsigned normalized 8-bit channel.
    R8Unorm,
}

impl CoverageFormat {
    /// Bytes occupied by one sample.
    pub const fn bytes_per_sample(self) -> u64 {
        match self {
            Self::R8Unorm => 1,
        }
    }

    /// Human-readable format name used in diagnostics and cost reports.
    pub const fn label(self) -> &'static str {
        match self {
            Self::R8Unorm => "r8unorm",
        }
    }
}

/// Identity of one coverage target.
///
/// Two frames that produce the same key reuse the same textures. The key is the
/// whole cache key: coverage content is never cached across frames, only the
/// allocation is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CoverageTargetKey {
    /// Target width in physical pixels.
    pub width: u32,
    /// Target height in physical pixels.
    pub height: u32,
    /// Samples per pixel of the coverage attachment.
    pub sample_count: u32,
    /// Coverage storage format.
    pub format: CoverageFormat,
}

/// Validated coverage target request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverageTargetSpec {
    key: CoverageTargetKey,
}

impl CoverageTargetSpec {
    /// Validate a coverage target request.
    ///
    /// The sample count is the coverage attachment's count, which also selects
    /// the anti-aliasing quality of the coverage edge. The existing stroke
    /// pipelines accept 1 or 4 samples only, so those are the accepted values.
    pub fn new(
        width: u32,
        height: u32,
        sample_count: u32,
        format: CoverageFormat,
    ) -> Result<Self, CoverageError> {
        if width == 0 || height == 0 {
            return Err(CoverageError::InvalidSize);
        }
        if sample_count != 1 && sample_count != 4 {
            return Err(CoverageError::UnsupportedSampleCount {
                requested: sample_count,
            });
        }
        Ok(Self {
            key: CoverageTargetKey {
                width,
                height,
                sample_count,
                format,
            },
        })
    }

    /// Cache key of this request.
    pub const fn key(self) -> CoverageTargetKey {
        self.key
    }

    /// Target width in physical pixels.
    pub const fn width(self) -> u32 {
        self.key.width
    }

    /// Target height in physical pixels.
    pub const fn height(self) -> u32 {
        self.key.height
    }

    /// Samples per pixel.
    pub const fn sample_count(self) -> u32 {
        self.key.sample_count
    }

    /// Whether the coverage attachment is multisampled.
    pub const fn is_multisampled(self) -> bool {
        self.key.sample_count > 1
    }

    /// Coverage storage format.
    pub const fn format(self) -> CoverageFormat {
        self.key.format
    }

    /// Number of pixels in the target.
    pub const fn texels(self) -> u64 {
        (self.key.width as u64).saturating_mul(self.key.height as u64)
    }

    /// Bytes of the multisampled attachment.
    ///
    /// Zero when `sample_count == 1`: that configuration allocates only the
    /// single-sample texture, which [`Self::resolve_bytes`] already counts.
    pub const fn attachment_bytes(self) -> u64 {
        if !self.is_multisampled() {
            return 0;
        }
        self.texels()
            .saturating_mul(self.key.sample_count as u64)
            .saturating_mul(self.key.format.bytes_per_sample())
    }

    /// Bytes of the single-sample texture.
    ///
    /// With `sample_count == 1` this is the attachment itself; with MSAA it is
    /// the resolve target the composite pass samples.
    pub const fn resolve_bytes(self) -> u64 {
        self.texels()
            .saturating_mul(self.key.format.bytes_per_sample())
    }

    /// Bytes of every texture this configuration allocates.
    pub const fn total_bytes(self) -> u64 {
        self.attachment_bytes().saturating_add(self.resolve_bytes())
    }

    /// Bytes the per-artist clear writes.
    ///
    /// The clear targets the multisampled attachment when one exists and the
    /// single-sample texture otherwise.
    pub const fn clear_bytes(self) -> u64 {
        if self.is_multisampled() {
            self.attachment_bytes()
        } else {
            self.resolve_bytes()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CoverageFormat, CoverageTargetSpec};

    #[test]
    fn rejects_zero_size_and_bad_sample_count() {
        assert!(CoverageTargetSpec::new(0, 10, 4, CoverageFormat::R8Unorm).is_err());
        assert!(CoverageTargetSpec::new(10, 0, 4, CoverageFormat::R8Unorm).is_err());
        assert!(CoverageTargetSpec::new(10, 10, 2, CoverageFormat::R8Unorm).is_err());
    }

    #[test]
    fn four_sample_accounting_names_both_textures() {
        let spec = CoverageTargetSpec::new(640, 480, 4, CoverageFormat::R8Unorm)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(spec.texels(), 307_200);
        assert_eq!(spec.attachment_bytes(), 1_228_800);
        assert_eq!(spec.resolve_bytes(), 307_200);
        assert_eq!(spec.total_bytes(), 1_536_000);
        assert_eq!(spec.clear_bytes(), 1_228_800);
    }

    #[test]
    fn single_sample_allocates_only_one_texture() {
        let spec = CoverageTargetSpec::new(640, 480, 1, CoverageFormat::R8Unorm)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(!spec.is_multisampled());
        assert_eq!(spec.attachment_bytes(), 0);
        assert_eq!(spec.resolve_bytes(), 307_200);
        assert_eq!(spec.total_bytes(), 307_200);
        assert_eq!(spec.clear_bytes(), 307_200);
    }
}
