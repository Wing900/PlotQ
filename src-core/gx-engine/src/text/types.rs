//! Request types and cache keys of the text service.
//!
//! A [`ShapeKey`] holds every input that can change the shaped result. Color
//! and position are deliberately absent: moving or recoloring a label reuses
//! the cached layout. The physical font size is stored as the exact `f64`
//! ratio `pt * dpi / 72` converted once, so a DPI change is a different key
//! and a repeated measurement is the same key.

use std::sync::Arc;

/// Text wrapping policy of one shaped label.
///
/// The first version shapes single-line labels. `None` keeps the whole string
/// on one line; `Width` enables word-or-glyph wrapping at the given width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextWrap {
    /// No wrapping: the line keeps its natural width.
    None,
    /// Wrap at `width_px` physical pixels, breaking at words first.
    Width {
        /// Wrap width in physical pixels, finite and positive.
        width_px: f64,
    },
}

impl TextWrap {
    /// Cache-key form of the wrap policy.
    ///
    /// `None` and a width are distinct keys. The width is stored as raw bits
    /// so equal requests hash equally and different widths never collide.
    pub(crate) fn key_bits(self) -> (u8, u64) {
        match self {
            Self::None => (0, 0),
            Self::Width { width_px } => (1, width_px.to_bits()),
        }
    }
}

/// Font selection and physical sizing for one label.
///
/// `font_size_pt` is the typographic size; `dpi` is the render resolution.
/// The service converts them once with `physical_px = pt * dpi / 72` and never
/// scales again.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    /// Font size in typographic points, finite and positive.
    pub font_size_pt: f64,
    /// Dots per inch, finite and positive.
    pub dpi: f64,
    /// Font weight in the OpenType `usWeightClass` scale.
    pub weight: u16,
    /// Whether the face is asked for italic/oblique style.
    pub italic: bool,
    /// Wrapping policy for this label.
    pub wrap: TextWrap,
}

impl TextStyle {
    /// Physical font size in pixels.
    ///
    /// This is the only place the point-to-pixel conversion happens.
    pub fn physical_px(self) -> f64 {
        self.font_size_pt * self.dpi / 72.0
    }

    /// Whether both size inputs are finite and positive.
    pub fn is_valid(self) -> bool {
        self.font_size_pt.is_finite()
            && self.font_size_pt > 0.0
            && self.dpi.is_finite()
            && self.dpi > 0.0
            && self.weight > 0
    }

    /// Cache-key form of the style.
    pub(crate) fn key_bits(self) -> FontKey {
        FontKey {
            font_size_px_bits: self.physical_px().to_bits(),
            weight: self.weight,
            italic: self.italic,
        }
    }
}

/// Font-dependent part of a shape cache key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FontKey {
    /// Physical font size in pixels, as raw `f64` bits.
    pub font_size_px_bits: u64,
    /// Font weight.
    pub weight: u16,
    /// Italic/oblique request.
    pub italic: bool,
}

/// Input identity within the single shared shape cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ShapeSource {
    /// Unicode text shaped by the declared font chain.
    #[default]
    Text,
    /// Exact glyph resource selected by native mathematical layout.
    Glyph {
        /// Position in the verified font manifest.
        face: u8,
        /// Glyph index in that face.
        glyph: u16,
    },
}

/// Stable identity of one text style.
///
/// This is the key a consumer outside the service uses to tell two styles
/// apart: the font database revision, the physical size in pixels, the weight,
/// the italic flag and the wrap policy. Color and position are deliberately
/// absent, so recoloring or moving a label keeps the same style identity.
///
/// Two requests with equal [`StyleKey`]s shape to byte-identical glyphs, so a
/// GPU text backend may cache one buffer per key. Two different sizes, DPIs or
/// weights are different keys even when the label string is identical.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StyleKey {
    /// Typed shaping input, independent of its display string.
    pub source: ShapeSource,
    /// Font database revision from [`super::ResolvedFonts::revision`].
    pub font_revision: u64,
    /// Physical font size in pixels, as raw `f64` bits.
    pub font_size_px_bits: u64,
    /// Font weight.
    pub weight: u16,
    /// Italic/oblique request.
    pub italic: bool,
    /// Wrap policy, encoded as `(tag, width bits)`.
    pub wrap: (u8, u64),
}

impl StyleKey {
    /// Build a key from a database revision and a style.
    pub fn new(font_revision: u64, style: TextStyle) -> Self {
        let font = style.key_bits();
        Self {
            source: ShapeSource::Text,
            font_revision,
            font_size_px_bits: font.font_size_px_bits,
            weight: font.weight,
            italic: font.italic,
            wrap: style.wrap.key_bits(),
        }
    }

    /// Physical font size in pixels this key was built from.
    pub fn font_size_px(self) -> f64 {
        f64::from_bits(self.font_size_px_bits)
    }

    /// The style this key describes.
    ///
    /// The physical pixel size is recovered exactly, so the returned style
    /// re-derives the same key. `dpi` is reported as the identity value with
    /// the physical size already applied, which keeps
    /// [`TextStyle::physical_px`] equal to [`Self::font_size_px`].
    pub fn to_text_style(self) -> TextStyle {
        TextStyle {
            font_size_pt: self.font_size_px(),
            dpi: 72.0,
            weight: self.weight,
            italic: self.italic,
            wrap: match self.wrap {
                (0, _) => TextWrap::None,
                (_, width_bits) => TextWrap::Width {
                    width_px: f64::from_bits(width_bits),
                },
            },
        }
    }
}

/// Complete identity of one shaped layout.
///
/// Two requests with equal keys must produce byte-identical glyph output.
/// Color, position and z-order are intentionally not part of the key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ShapeKey {
    /// Typed shaping input; shares the same capacity and eviction queue.
    pub source: ShapeSource,
    /// Label text exactly as supplied.
    pub text: Arc<str>,
    /// Font database revision from [`super::ResolvedFonts::revision`].
    pub font_revision: u64,
    /// Physical size, weight and italic flag.
    pub font: FontKey,
    /// Wrap policy, encoded as `(tag, width bits)`.
    pub wrap: (u8, u64),
}

impl ShapeKey {
    /// Build a key from its parts.
    pub fn new(text: &str, font_revision: u64, font: FontKey, wrap: TextWrap) -> Self {
        Self {
            source: ShapeSource::Text,
            text: Arc::from(text),
            font_revision,
            font,
            wrap: wrap.key_bits(),
        }
    }

    /// Style identity of this layout, without the label text.
    ///
    /// The result equals [`StyleKey::new`] for the style that produced the
    /// layout, so a consumer can recover the key from a shaped handle.
    pub fn style_key(&self) -> StyleKey {
        StyleKey {
            source: self.source,
            font_revision: self.font_revision,
            font_size_px_bits: self.font.font_size_px_bits,
            weight: self.font.weight,
            italic: self.font.italic,
            wrap: self.wrap,
        }
    }
}
