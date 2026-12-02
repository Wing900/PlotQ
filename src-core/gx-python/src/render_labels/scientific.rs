//! Declarative scientific metric resources and the restricted native vector ABI.
use crate::rendering::{FigureRenderer, runtime, style, value};
use matplotlib_gx_core::text::{
    FontFaceRecord, FontManifest, FontRole, ScientificFamily, TextLimits, TextService,
};
use pyo3::prelude::*;

pub(crate) type MetricFont = (String, String, String, u32, u16);
pub(crate) type ScientificOutput = (f64, f64, f64, Vec<(u32, u16, f64, f64, f64)>);

impl FigureRenderer {
    pub(crate) fn configure_scientific_fonts_impl(
        &mut self,
        fonts: Vec<MetricFont>,
    ) -> PyResult<()> {
        let service = self
            .service
            .as_ref()
            .ok_or_else(|| runtime("target not configured"))?;
        let primary = service
            .fonts()
            .iter()
            .find(|f| f.role == FontRole::Primary)
            .ok_or_else(|| runtime("primary font missing"))?
            .clone();
        let mut manifest = FontManifest::new().with_face(primary).map_err(value)?;
        for (family, path, sha256, face_index, weight) in fonts {
            manifest = manifest
                .with_face(FontFaceRecord {
                    role: FontRole::Metrics,
                    family,
                    path: path.into(),
                    sha256,
                    face_index,
                    weight,
                    license: "caller-provided licensed font".into(),
                    covers_han: false,
                })
                .map_err(value)?;
        }
        if service.fonts() == manifest.faces() {
            return Ok(());
        }
        let replacement = TextService::new(&manifest, TextLimits::default()).map_err(value)?;
        // Replace atomically after validation. All products belong to this
        // service revision; metrics never enter the glyph fallback sequence.
        self.service = Some(replacement);
        self.text_resources = Default::default();
        self.valid = false;
        Ok(())
    }

    pub(crate) fn measure_scientific_impl(
        &mut self,
        text: &str,
        size: f64,
        family: &str,
        quad_candidates: Vec<(usize, u32)>,
    ) -> PyResult<ScientificOutput> {
        let family: ScientificFamily = family.parse().map_err(value)?;
        let candidates = quad_candidates
            .into_iter()
            .map(|(index, code)| {
                char::from_u32(code)
                    .map(|ch| (index, ch))
                    .ok_or_else(|| value("invalid metrics codepoint"))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let output = self
            .service
            .as_mut()
            .ok_or_else(|| runtime("target not configured"))?
            .layout_scientific_candidates(text, style(size, self.dpi), family, &candidates)
            .map_err(value)?;
        let mut glyphs = Vec::new();
        glyphs
            .try_reserve_exact(output.glyphs.len())
            .map_err(value)?;
        glyphs.extend(
            output
                .glyphs
                .into_iter()
                .map(|g| (g.character as u32, g.glyph_id, g.font_size_pt, g.x, g.y)),
        );
        Ok((output.width, output.height, output.depth, glyphs))
    }
}
