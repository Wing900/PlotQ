//! Explicit mathematical glyph products in the existing shared shape cache.
use super::*;
use crate::text::ShapeSource;

impl TextService {
    /// Resolve an exact declared glyph without Unicode remapping or shaping.
    ///
    /// Resource identity is part of the ordinary shape key. Font revision,
    /// capacity, eviction and raster ownership remain shared with plain text.
    pub fn measure_explicit_glyph(
        &mut self,
        position: usize,
        glyph_id: u16,
        mut style: TextStyle,
    ) -> Result<LayoutOutput, TextError> {
        self.validate_request("", style)?;
        let face_index = u8::try_from(position).map_err(|_| TextError::InvalidManifest {
            reason: "explicit glyph face exceeds the manifest index representation".into(),
        })?;
        let record =
            self.fonts
                .faces()
                .get(position)
                .ok_or_else(|| TextError::InvalidManifest {
                    reason: "explicit glyph face is not declared".into(),
                })?;
        style.weight = record.weight;
        let collection_index = record.face_index;
        let face_name = record.family.clone();
        let face_id =
            self.fonts
                .declared_face_id(position)
                .ok_or_else(|| TextError::InvalidManifest {
                    reason: "explicit glyph resource is not resolved".into(),
                })?;
        let source = ShapeSource::Glyph {
            face: face_index,
            glyph: glyph_id,
        };
        let mut key = ShapeKey::new("", self.font_revision(), style.key_bits(), style.wrap);
        key.source = source;
        if let Some(shaped) = self.shapes.get_by_text(key.style_key(), "") {
            return Ok(LayoutOutput {
                shaped,
                status: ShapeCacheStatus::Hit,
            });
        }
        let font = self
            .fonts
            .system_mut()
            .get_font(face_id, Weight(style.weight))
            .ok_or_else(|| TextError::FontFaceMissing {
                role: face_name.clone(),
                face_index: collection_index,
            })?;
        let parsed = ttf_parser::Face::parse(font.data(), collection_index).map_err(|_| {
            TextError::FontFaceMissing {
                role: face_name.clone(),
                face_index: collection_index,
            }
        })?;
        if glyph_id >= parsed.number_of_glyphs() {
            return Err(TextError::UnknownGlyph {
                face: face_name,
                glyph_id,
            });
        }
        let size = style.physical_px() as f32;
        if !size.is_finite() || size <= 0. {
            return Err(TextError::InvalidFontSize { font_size_pt: style.font_size_pt, dpi: style.dpi });
        }
        let swash = font.as_swash();
        let coords: Vec<swash::NormalizedCoord> = swash
            .variations()
            .normalized_coords(std::iter::empty::<swash::Setting<f32>>())
            .collect();
        let metrics = swash.glyph_metrics(&coords);
        let advance = size.mul_add(
            metrics.advance_width(glyph_id) / f32::from(metrics.units_per_em()),
            0.,
        );
        let facts = self.derive_numeric_face_facts(face_id, size, style.weight)?;
        let (ascent, descent) = facts.line_box;
        let ink = self.numeric_ink_cached(
            face_id,
            glyph_id,
            size,
            style.weight,
            SubpixelBucket::Zero,
            SubpixelBucket::from_fraction(f64::from(ascent)),
        );
        let glyphs = vec![GlyphPlacement {
            face_index,
            glyph_id,
            x: 0.,
            y: f64::from(ascent),
            advance_px: f64::from(advance),
            x_bucket: SubpixelBucket::Zero,
            y_bucket: SubpixelBucket::from_fraction(f64::from(ascent)),
            ink,
        }];
        let metrics = metrics_from_glyphs(
            &glyphs,
            f64::from(advance),
            f64::from(ascent),
            f64::from(descent),
            f64::from(ascent + descent),
            f64::from(ascent),
        );
        let shaped = Arc::new(ShapedText {
            text: Arc::from(""),
            style: key.style_key(),
            glyphs,
            metrics,
            used_fallback: position != 0,
        });
        let (status, shaped) = self.shapes.insert(key, shaped);
        Ok(LayoutOutput { shaped, status })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::text::{FontFaceRecord, FontManifest, FontRole, TextLimits};

    fn service() -> TextService {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures");
        let mut manifest = FontManifest::new();
        for (role, family, path, sha) in [
            (
                FontRole::Primary,
                "DejaVu Sans",
                "gx-t1-text/DejaVuSans.ttf",
                "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22",
            ),
            (
                FontRole::Metrics,
                "DejaVu Serif",
                "scientific-family-oracle/DejaVuSerif-Italic.ttf",
                "3e7994fbc54fa10ce3352a42d548fadd7d9cadb69cb1109bc9d960f6dac57f04",
            ),
        ] {
            manifest = manifest
                .with_face(FontFaceRecord {
                    role,
                    family: family.into(),
                    path: root.join(path),
                    sha256: sha.into(),
                    face_index: 0,
                    weight: 400,
                    license: "Bitstream Vera / DejaVu".into(),
                    covers_han: false,
                })
                .unwrap();
        }
        TextService::new(
            &manifest,
            TextLimits {
                shape_capacity: 2,
                ..Default::default()
            },
        )
        .unwrap()
    }

    #[test]
    fn explicit_resources_share_one_cache_and_never_alias_plain_text() {
        let mut service = service();
        let style = TextStyle {
            font_size_pt: 12.,
            dpi: 100.,
            weight: 400,
            italic: false,
            wrap: TextWrap::None,
        };
        let plain = service.measure("", style).unwrap();
        let first = service.measure_explicit_glyph(0, 36, style).unwrap();
        assert_ne!(plain.shaped.style, first.shaped.style);
        assert!(!Arc::ptr_eq(&plain.shaped, &first.shaped));
        let repeated = service.measure_explicit_glyph(0, 36, style).unwrap();
        assert!(Arc::ptr_eq(&first.shaped, &repeated.shaped));
        let other = service.measure_explicit_glyph(1, 36, style).unwrap();
        assert_eq!(other.shaped.glyphs[0].face_index, 1);
        assert_ne!(first.shaped.style, other.shaped.style);
        assert_eq!(service.shape_stats().resident, 2);
        assert_eq!(service.shape_stats().evictions, 1);
        assert!(matches!(
            service.measure("", style).unwrap().status,
            ShapeCacheStatus::MissEvicted
        ));
        assert!(service.measure_explicit_glyph(250, 36, style).is_err());
        assert!(service.measure_explicit_glyph(0, u16::MAX, style).is_err());
        service.clear_caches();
        assert_eq!(service.shape_stats().resident, 0);
        let fresh = service.measure_explicit_glyph(0, 36, style).unwrap();
        assert!(!Arc::ptr_eq(&first.shaped, &fresh.shaped));
    }
}
