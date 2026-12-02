//! CPU restricted scientific text declarations.
use crate::protocol::value;
use crate::text_authority::{TextAuthority, style};
use matplotlib_gx_core::text::ScientificFamily;
use pyo3::prelude::*;
pub(crate) type ScientificGlyphs = Vec<(u32, u16, f64, f64, f64, usize)>;
pub(crate) type ScientificOutput = (f64, f64, f64, ScientificGlyphs, Vec<[f64; 4]>, u64);
pub(crate) fn vector_output(
    output: matplotlib_gx_core::text::ScientificLayout,
    generation: u64,
) -> PyResult<ScientificOutput> {
    let mut glyphs = Vec::new();
    glyphs
        .try_reserve_exact(output.glyphs.len())
        .map_err(value)?;
    glyphs.extend(output.glyphs.into_iter().map(|g| {
        (
            g.character as u32,
            g.glyph_id,
            g.font_size_pt,
            g.x,
            g.y,
            g.face_index,
        )
    }));
    Ok((
        output.width,
        output.height,
        output.depth,
        glyphs,
        output.rules,
        generation,
    ))
}
impl TextAuthority {
    pub(crate) fn measure_scientific_impl(
        &mut self,
        text: &str,
        dpi: f64,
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
            .ok_or_else(|| value("Figure fonts not configured"))?
            .layout_scientific_candidates(text, style(size, dpi), family, &candidates)
            .map_err(value)?;
        vector_output(output, self.generation)
    }
}
