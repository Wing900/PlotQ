//! Manual module caller. No rendering, assertions or performance claims.

use matplotlib_gx_core::geometry::finite_runs;
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle, LineUpdate};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut line = Line2D::new(
        LineId::new(1),
        LineData::from_points(vec![[0.0, 0.0], [1.0, 1.0], [2.0, 0.0]]),
        LineStyle::default(),
    )?;
    println!(
        "created line={} points={} revisions={:?}",
        line.id().value(),
        line.data().points().len(),
        line.revisions()
    );

    let update = LineUpdate::new(line.revisions().commit)
        .with_data(LineData::from_points(vec![
            [0.0, 1.0],
            [1.0, 2.0],
            [f64::NAN, 0.0],
            [3.0, 1.0],
            [4.0, 2.0],
        ]))
        .with_style(LineStyle {
            width_points: 2.0,
            ..line.style()
        });
    let committed = line.commit(update)?;
    let runs = finite_runs(line.data()).count();
    println!("committed revisions={committed:?} finite_runs={runs}");
    println!(
        "scope=owned-input-and-segmentation rendering=NOT_IMPLEMENTED performance=NOT_MEASURED"
    );
    Ok(())
}
