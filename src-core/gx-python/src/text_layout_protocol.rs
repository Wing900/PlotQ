//! Mixed line layout uses the same native text owner as glyph preparation.
use crate::protocol::{required, value};
use crate::text_authority::{TextAuthority, style};
use matplotlib_gx_core::text::{
    ScientificFamily,
    line_layout::{self, FontHeight, LineMeasurement},
};
use pyo3::{prelude::*, types::PyDict};

type ScientificGlyphs = Vec<(u32, u16, f64, f64, f64)>;
pub(crate) type TextLayoutOutput = (
    [f64; 4],
    Vec<(f64, f64, f64, f64, f64)>,
    [f64; 2],
    [f64; 2],
    Vec<Option<(f64, f64, f64, ScientificGlyphs)>>,
);

impl TextAuthority {
    pub(crate) fn font_height_metrics_impl(
        &mut self,
        size: f64,
        dpi: f64,
    ) -> PyResult<(f64, f64, f64)> {
        let FontHeight {
            ascent,
            descent,
            gap,
        } = self
            .service
            .as_mut()
            .ok_or_else(|| value("Figure fonts not configured"))?
            .font_height_metrics(style(size, dpi))
            .map_err(value)?;
        Ok((ascent, descent, gap))
    }

    pub(crate) fn layout_text_impl(
        &mut self,
        d: &Bound<'_, PyDict>,
        dpi: f64,
    ) -> PyResult<TextLayoutOutput> {
        let lines: Vec<(String, bool)> = required(d, "lines")?.extract()?;
        let size: f64 = required(d, "size")?.extract()?;
        let family: String = required(d, "family")?.extract()?;
        let family: ScientificFamily = family.parse().map_err(value)?;
        let candidates: Vec<(usize, u32)> = required(d, "quad_candidates")?.extract()?;
        let candidates = candidates
            .into_iter()
            .map(|(i, c)| {
                char::from_u32(c)
                    .map(|c| (i, c))
                    .ok_or_else(|| value("invalid metric character"))
            })
            .collect::<PyResult<Vec<_>>>()?;
        let options = crate::text_layout_options::decode(d)?;
        let text_style = style(size, dpi);
        let service = self
            .service
            .as_mut()
            .ok_or_else(|| value("Figure fonts not configured"))?;
        let font = service.font_height_metrics(text_style).map_err(value)?;
        let mut measured = Vec::new();
        let mut scientific = Vec::new();
        measured.try_reserve_exact(lines.len()).map_err(value)?;
        scientific.try_reserve_exact(lines.len()).map_err(value)?;
        for (text, math) in &lines {
            if text.is_empty() {
                measured.push(LineMeasurement {
                    width: 0.,
                    height: 0.,
                    descent: 0.,
                });
                scientific.push(None);
            } else if *math {
                let product = service
                    .layout_scientific_candidates(text, text_style, family, &candidates)
                    .map_err(value)?;
                measured.push(LineMeasurement {
                    width: product.width,
                    height: product.height,
                    descent: product.depth,
                });
                let mut glyphs = Vec::new();
                glyphs
                    .try_reserve_exact(product.glyphs.len())
                    .map_err(value)?;
                glyphs.extend(
                    product
                        .glyphs
                        .into_iter()
                        .map(|g| (g.character as u32, g.glyph_id, g.font_size_pt, g.x, g.y)),
                );
                scientific.push(Some((product.width, product.height, product.depth, glyphs)));
            } else {
                let product = service.measure(text, text_style).map_err(value)?;
                let metrics = &product.shaped.metrics;
                let (height, descent) = metrics
                    .ink
                    .map(|ink| (ink.height(), (-ink.min_y).max(0.)))
                    .unwrap_or((0., 0.));
                measured.push(LineMeasurement {
                    width: metrics.advance_px,
                    height,
                    descent,
                });
                scientific.push(None);
            }
        }
        let product = line_layout::compose_lines(&measured, font, options).map_err(value)?;
        let output = product
            .lines
            .into_iter()
            .map(|line| {
                (
                    line.width,
                    line.ascent,
                    line.descent,
                    line.origin[0],
                    line.origin[1],
                )
            })
            .collect();
        Ok((
            product.bounds,
            output,
            product.box_corner,
            product.unrotated_size,
            scientific,
        ))
    }
}
