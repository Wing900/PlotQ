//! Coverage texture format, sample policy and byte accounting.

use super::CoverageError;

/// Storage format of the coverage target.
///
/// `R8Unorm` stores one linear coverage value per sample in 8 bits. That
/// matches the 0..255 `cover_type` resolution of the Agg reference
/// (`agg_basics.h:238 cover_scale_e`, `cover_mask = 255`), and the resolved
/// value is only consumed as a multiplier for the artist alpha. Wider formats
/// would cost bandwidth without adding information: with 4x MSAA the resolved
/// coverage can only take the values `k / 4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CoverageFormat {
    /// One unsigned normalized 8-bit channel, linear.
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
    /// Samples per pixel; must equal the scene target's count.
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
    /// The sample count must match the scene target, and the existing stroke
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

    /// Coverage storage format.
    pub const fn format(self) -> CoverageFormat {
        self.key.format
    }

    /// Number of pixels in the target.
    pub const fn texels(self) -> u64 {
        (self.key.width as u64).saturating_mul(self.key.height as u64)
    }

    /// Bytes of the multisampled attachment.
    pub const fn msaa_bytes(self) -> u64 {
        self.texels()
            .saturating_mul(self.key.sample_count as u64)
            .saturating_mul(self.key.format.bytes_per_sample())
    }

    /// Bytes of the single-sample resolve texture.
    pub const fn resolve_bytes(self) -> u64 {
        self.texels()
            .saturating_mul(self.key.format.bytes_per_sample())
    }

    /// Bytes of both textures together.
    pub const fn total_bytes(self) -> u64 {
        self.msaa_bytes().saturating_add(self.resolve_bytes())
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
    fn byte_accounting_counts_msaa_and_resolve() {
        let spec = CoverageTargetSpec::new(640, 480, 4, CoverageFormat::R8Unorm)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(spec.texels(), 307_200);
        assert_eq!(spec.msaa_bytes(), 1_228_800);
        assert_eq!(spec.resolve_bytes(), 307_200);
        assert_eq!(spec.total_bytes(), 1_536_000);
    }

    #[test]
    fn sample_count_one_has_no_msaa_traffic() {
        let spec = CoverageTargetSpec::new(16, 16, 1, CoverageFormat::R8Unorm)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(spec.msaa_bytes(), 256);
        assert_eq!(spec.total_bytes(), 512);
    }
}
