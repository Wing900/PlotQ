//! Retained path and rectangle adapters; all GPU work stays in the engine.
use crate::{
    FrameCtx, InitCtx,
    scene::{Kind, model_style},
    types::*,
};
use matplotlib_gx_core::model::{Path2D, PathData, PathUpdate};

pub(crate) fn path_style(style: LineStyle) -> Result<(), AppError> {
    crate::context::nonnegative(style.width)?;
    style.appearance.validate().map_err(AppError::input)?;
    if style.dash.is_some() {
        return Err(AppError::unsupported("curve paths do not support dashes"));
    }
    Ok(())
}

pub(crate) fn bounds(corners: [[f64; 2]; 2]) -> Result<[[f64; 2]; 2], AppError> {
    crate::scene::validate_points(&corners)?;
    Ok([
        std::array::from_fn(|i| corners[0][i].min(corners[1][i])),
        std::array::from_fn(|i| corners[0][i].max(corners[1][i])),
    ])
}

impl InitCtx<'_> {
    /// Create a stroked path using finite MoveTo/LineTo/Bezier/ClosePath commands.
    /// Dashes are rejected by the current engine; empty paths are legal.
    pub fn add_path(
        &mut self,
        commands: impl AsRef<[PathCommand]>,
        style: LineStyle,
    ) -> Result<PathId, AppError> {
        path_style(style)?;
        let model = Path2D::new(
            matplotlib_gx_core::model::PathId::new(self.scene.next_index() as u64 + 1),
            PathData::new(commands.as_ref().to_vec()).map_err(AppError::input)?,
            model_style(style),
        )
        .map_err(AppError::input)?;
        self.scene.push(Kind::Path { model, style }).map(PathId)
    }
    /// Create an axis-aligned filled rectangle from two corners in object space.
    /// Reversed corners are normalized; zero area is legal.
    pub fn add_rect(
        &mut self,
        corners: [[f64; 2]; 2],
        style: FillStyle,
    ) -> Result<RectId, AppError> {
        self.scene
            .push(Kind::Rect {
                corners: bounds(corners)?,
                color: style.color,
            })
            .map(RectId)
    }
}

impl FrameCtx<'_> {
    /// Commit replacement path commands, preserving its identity and style revision.
    pub fn set_path(&mut self, id: PathId, commands: &[PathCommand]) -> Result<(), AppError> {
        let data = PathData::new(commands.to_vec()).map_err(AppError::input)?;
        let Kind::Path { model, .. } = &mut self.scene.node_mut(id.0)?.kind else {
            return Err(AppError::handle("handle is not a path"));
        };
        model
            .commit(PathUpdate::new(model.revisions().commit).with_data(data))
            .map(|_| ())
            .map_err(AppError::backend)
    }
    /// Change path width/color/cap/join without committing new command data.
    pub fn set_path_style(&mut self, id: PathId, style: LineStyle) -> Result<(), AppError> {
        path_style(style)?;
        let Kind::Path {
            model,
            style: target,
        } = &mut self.scene.node_mut(id.0)?.kind
        else {
            return Err(AppError::handle("handle is not a path"));
        };
        model
            .commit(PathUpdate::new(model.revisions().commit).with_style(model_style(style)))
            .map_err(AppError::backend)?;
        *target = style;
        Ok(())
    }
    /// Replace rectangle corners in the current object space, keeping its handle.
    pub fn set_rect(&mut self, id: RectId, corners: [[f64; 2]; 2]) -> Result<(), AppError> {
        let corners = bounds(corners)?;
        let Kind::Rect {
            corners: target, ..
        } = &mut self.scene.node_mut(id.0)?.kind
        else {
            return Err(AppError::handle("handle is not a rectangle"));
        };
        *target = corners;
        Ok(())
    }
    /// Update rectangle fill without replacing its bounds or identity.
    pub fn set_rect_style(&mut self, id: RectId, style: FillStyle) -> Result<(), AppError> {
        self.set_color(id, style.color)
    }
}
