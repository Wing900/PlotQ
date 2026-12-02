//! Shared shaping/alignment for all Figure view categories.
pub(crate) mod layout;
pub(crate) mod scientific;
use crate::rendering::{FigureRenderer, required, rgba, runtime, style, value};
use matplotlib_gx_core::render::primitives::text::{TextLabelId, resident::OverlayLabel};
use pyo3::{prelude::*, types::PyDict};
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
        if ![0., 90., 180., 270.].contains(&angle.rem_euclid(360.))
            || !anchor.iter().all(|v| v.is_finite())
        {
            return Err(value("only quarter-turn finite text is supported"));
        }
        let measured = self
            .service
            .as_mut()
            .ok_or_else(|| runtime("target not configured"))?
            .measure(&text, style(size, self.dpi))
            .map_err(value)?;
        let m = &measured.shaped.metrics;
        let ink = m.ink_or_empty();
        let dx = match ha.as_str() {
            "left" => 0.,
            "center" => -m.advance_px / 2.,
            "right" => -m.advance_px,
            _ => return Err(value("unsupported horizontal alignment")),
        };
        let dy = match va.as_str() {
            "baseline" => 0.,
            "bottom" => -ink.min_y,
            "top" => -ink.max_y,
            "center" => -(ink.min_y + ink.max_y) / 2.,
            "center_baseline" => -(m.ascent_px - m.descent_px) / 2.,
            _ => return Err(value("unsupported vertical alignment")),
        };
        let turn = (angle.rem_euclid(360.) / 90.) as u8;
        let (dx, dy) = match turn {
            0 => (dx, dy),
            1 => (-dy, dx),
            2 => (-dx, -dy),
            _ => (dy, -dx),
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
            turn,
        })
    }
}
