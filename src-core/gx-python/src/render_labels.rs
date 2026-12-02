//! Shared shaping/alignment for all Figure view categories.
pub(crate) mod layout;
pub(crate) mod scientific;
use crate::rendering::{FigureRenderer, required, rgba, style, value};
use matplotlib_gx_core::render::primitives::text::{TextLabelId, resident::OverlayLabel};
use pyo3::{prelude::*, types::PyDict};
struct LabelPlacement<'a> {
    text: &'a str,
    size: f64,
    anchor: [f64; 2],
    color: [f32; 4],
    ha: &'a str,
    va: &'a str,
    angle: f64,
}
impl FigureRenderer {
    pub(super) fn parse_label(
        &mut self,
        d: &Bound<'_, PyDict>,
        index: u32,
    ) -> PyResult<OverlayLabel> {
        let text: String = required(d, "text")?.extract()?;
        let size: f64 = required(d, "size")?.extract()?;
        let anchor: [f64; 2] = required(d, "position")?.extract()?;
        let color = rgba(d)?;
        let ha: String = required(d, "ha")?.extract()?;
        let va: String = required(d, "va")?.extract()?;
        let angle: f64 = required(d, "angle")?.extract()?;
        self.compose_label(
            LabelPlacement {
                text: &text,
                size,
                anchor,
                color,
                ha: &ha,
                va: &va,
                angle,
            },
            index,
        )
    }

    pub(super) fn parse_scientific_labels(
        &mut self,
        d: &Bound<'_, PyDict>,
        first: u32,
    ) -> PyResult<Vec<OverlayLabel>> {
        let glyphs: Vec<(u32, u16, f64, f64, f64)> = required(d, "glyphs")?.extract()?;
        let anchor: [f64; 2] = required(d, "position")?.extract()?;
        let color = rgba(d)?;
        let angle: f64 = required(d, "angle")?.extract()?;
        let rotation = matplotlib_gx_core::text::TextRotation::from_degrees(angle)
            .ok_or_else(|| value("text angle must be finite"))?;
        let mut labels = Vec::new();
        labels.try_reserve_exact(glyphs.len()).map_err(value)?;
        for (offset, (code, _glyph_id, size, x, y)) in glyphs.into_iter().enumerate() {
            let character =
                char::from_u32(code).ok_or_else(|| value("invalid scientific codepoint"))?;
            let [x, y] = rotation.rotate_point([x, y]);
            let index = first
                .checked_add(u32::try_from(offset).map_err(value)?)
                .ok_or_else(|| value("text label index overflow"))?;
            labels.push(self.compose_label(
                LabelPlacement {
                    text: &character.to_string(),
                    size,
                    anchor: [anchor[0] + x, anchor[1] + y],
                    color,
                    ha: "left",
                    va: "baseline",
                    angle,
                },
                index,
            )?);
        }
        Ok(labels)
    }

    fn compose_label(
        &mut self,
        placement: LabelPlacement<'_>,
        index: u32,
    ) -> PyResult<OverlayLabel> {
        let LabelPlacement {
            text,
            size,
            anchor,
            color,
            ha,
            va,
            angle,
        } = placement;
        let rotation = matplotlib_gx_core::text::TextRotation::from_degrees(angle)
            .ok_or_else(|| value("text angle must be finite"))?;
        if !anchor.iter().all(|v| v.is_finite()) {
            return Err(value("text anchor must be finite"));
        }
        let measured = crate::text_authority::borrow_text(&self.text)?
            .service_mut()?
            .measure(text, style(size, self.dpi))
            .map_err(value)?;
        let m = &measured.shaped.metrics;
        let ink = m.ink_or_empty();
        let dx = match ha {
            "left" => 0.,
            "center" => -m.advance_px / 2.,
            "right" => -m.advance_px,
            _ => return Err(value("unsupported horizontal alignment")),
        };
        let dy = match va {
            "baseline" => 0.,
            "bottom" => -ink.min_y,
            "top" => -ink.max_y,
            "center" => -(ink.min_y + ink.max_y) / 2.,
            "center_baseline" => -(m.ascent_px - m.descent_px) / 2.,
            _ => return Err(value("unsupported vertical alignment")),
        };
        let turn = rotation.raster_turn();
        let (dx, dy) = if rotation.is_arbitrary() {
            {
                let [x, y] = rotation.rotate_point([dx, dy]);
                (x, y)
            }
        } else {
            match turn {
                0 => (dx, dy),
                1 => (-dy, dx),
                2 => (-dx, -dy),
                _ => (dy, -dx),
            }
        };
        // Resident rotation consumes cosmic line-top glyph Y,
        // while the public descriptor anchor is baseline-relative.
        // place_rotated turns that ascent into -X/+X/-Y for turns
        // 1/3/2 respectively; undo only that coordinate convention.
        let (origin_x, origin_y) = match turn {
            1 => (m.ascent_px, 0.),
            2 => (0., m.ascent_px),
            3 => (-m.ascent_px, 0.),
            _ => (0., 0.),
        };
        let id = TextLabelId::new(index, 0);
        Ok(OverlayLabel {
            id,
            shaped: measured.shaped,
            pen_x: anchor[0] + dx + origin_x,
            baseline_y: anchor[1] + dy + origin_y,
            color: color.map(|v| (v * 255.).round() as u8),
            clip: None,
            painter_rank: 0,
            rotation,
        })
    }
}
