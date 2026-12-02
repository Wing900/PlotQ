//! CPU restricted scientific text declarations.
use crate::protocol::required;
use crate::protocol::value;
use crate::text_authority::{TextAuthority, style};
use matplotlib_gx_core::text::ScientificFamily;
use pyo3::{prelude::*, types::PyDict};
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
pub(crate) fn scientific_product(
    service: &mut matplotlib_gx_core::text::TextService,
    text: &str,
    style: matplotlib_gx_core::text::TextStyle,
    family: ScientificFamily,
    candidates: &[(usize, char)],
    fonts: Option<&Bound<'_, PyDict>>,
) -> PyResult<matplotlib_gx_core::text::ScientificLayout> {
    match service.layout_scientific_candidates(text, style, family, candidates) {
        Err(matplotlib_gx_core::text::ScientificError::UnsupportedSyntax) => {}
        result => return result.map_err(value),
    }
    let fonts = fonts.ok_or_else(|| value("mixed math text requires declared font roles"))?;
    let default: String = required(fonts, "default")?.extract()?;
    let fallback: Option<String> = required(fonts, "fallback")?.extract()?;
    let mut bindings =
        matplotlib_gx_core::text::ScientificFontBindings::new(&default, fallback.as_deref())
            .map_err(value)?;
    let faces: std::collections::HashMap<String, usize> = required(fonts, "faces")?.extract()?;
    for (name, position) in faces {
        bindings.bind(&name, position).map_err(value)?;
    }
    service
        .layout_scientific_resources(text, style, family, candidates, &bindings)
        .map_err(value)
}

impl TextAuthority {
    pub(crate) fn measure_scientific_impl(
        &mut self,
        text: &str,
        dpi: f64,
        size: f64,
        family: &str,
        quad_candidates: Vec<(usize, u32)>,
        fonts: Option<&Bound<'_, PyDict>>,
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
        let service = self
            .service
            .as_mut()
            .ok_or_else(|| value("Figure fonts not configured"))?;
        let output =
            scientific_product(service, text, style(size, dpi), family, &candidates, fonts)?;
        vector_output(output, self.generation)
    }
}
