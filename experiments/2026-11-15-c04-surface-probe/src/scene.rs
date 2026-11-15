//! Fixed resident short-line scene shared by every surface phase.
use matplotlib_gx_core::{
    draw::frame::{FrameSlot, FrameTarget},
    model::{Line2D, LineData, LineId, LineStyle},
    render::composite::{LayerPaint, Paint, Srgba8},
    render::{LineRenderRequest, LineView},
};
use std::error::Error;
pub(crate) fn lines() -> Result<Vec<Line2D>, Box<dyn Error>> {
    (0..3)
        .map(|i| {
            Ok(Line2D::new(
                LineId::new(i),
                LineData::from_points(vec![
                    [10., 20. + i as f64 * 20.],
                    [150., 110. - i as f64 * 15.],
                ]),
                LineStyle {
                    color: [0.8, 0.2, 0.1, 0.5],
                    width_points: 3.,
                    visible: true,
                },
            )?)
        })
        .collect()
}
pub(crate) fn requests(
    lines: &[Line2D],
    size: [u32; 2],
) -> Result<Vec<LineRenderRequest<'_>>, Box<dyn Error>> {
    let view = LineView::from_ranges(
        [0., 160.],
        [0., 120.],
        [size[0] as f64, size[1] as f64],
        100.,
    )?;
    Ok(lines
        .iter()
        .map(|line| LineRenderRequest {
            line,
            view,
            appearance: Default::default(),
            dash: None,
        })
        .collect())
}
pub(crate) fn slots() -> Vec<FrameSlot> {
    (0..3)
        .map(|i| FrameSlot {
            slot: i,
            target: FrameTarget::Line(i),
            zorder: i as f64,
            insertion_index: i as u64,
            clip: None,
        })
        .collect()
}
pub(crate) fn layers() -> Vec<LayerPaint> {
    (0..3)
        .map(|slot| LayerPaint {
            slot,
            paint: Paint::Color(Srgba8 {
                r: 204,
                g: 51,
                b: 26,
                a: 128,
            }),
            alpha: None,
        })
        .collect()
}
