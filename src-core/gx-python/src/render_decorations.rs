//! Retained native identities for Figure-owned tick, spine and grid strokes.
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};
use pyo3::{PyResult, exceptions::PyValueError};

pub(crate) type Decoration = (Vec<[f64; 2]>, [f32; 4], f64);

#[derive(Default)]
pub(crate) struct Decorations {
    lines: Vec<Line2D>,
    retired: Vec<LineId>,
}

impl Decorations {
    pub fn clear(&mut self) {
        self.lines.clear();
        self.retired.clear();
    }

    pub fn lines(&self) -> &[Line2D] {
        &self.lines
    }

    pub fn take_retired(&mut self) -> Vec<LineId> {
        std::mem::take(&mut self.retired)
    }

    pub fn sync(&mut self, inputs: Vec<Decoration>, user_ids: &[LineId]) -> PyResult<()> {
        let error = |e: String| PyValueError::new_err(e);
        let mut ids = Vec::with_capacity(inputs.len());
        let mut next = u64::MAX;
        for _ in &inputs {
            while user_ids.contains(&LineId::new(next)) {
                next = next
                    .checked_sub(1)
                    .ok_or_else(|| error("decoration ID overflow".into()))?;
            }
            ids.push(LineId::new(next));
            next = next
                .checked_sub(1)
                .ok_or_else(|| error("decoration ID overflow".into()))?;
        }
        // A user identity entering the reserved tail changes the mapping.
        // Retire the old generation before reusing any of its identifiers.
        if self
            .lines
            .iter()
            .zip(&ids)
            .any(|(line, id)| line.id() != *id)
        {
            self.retired
                .extend(self.lines.drain(..).map(|line| line.id()));
        }
        if self.lines.len() > inputs.len() {
            self.retired
                .extend(self.lines.drain(inputs.len()..).map(|line| line.id()));
        }
        for (index, ((points, color, width_points), id)) in inputs.into_iter().zip(ids).enumerate()
        {
            let style = LineStyle {
                color,
                width_points,
                visible: true,
            };
            if let Some(line) = self.lines.get_mut(index) {
                let mut update = LineUpdate::new(line.revisions().commit);
                if line.data().points() != points.as_slice() {
                    update = update.with_data(LineData::from_points(points));
                }
                if line.style() != style {
                    update = update.with_style(style);
                }
                line.commit(update).map_err(|e| error(e.to_string()))?;
            } else {
                self.lines.push(
                    Line2D::new(id, LineData::from_points(points), style)
                        .map_err(|e| error(e.to_string()))?,
                );
            }
        }
        Ok(())
    }
}
