//! Minimal caller for the experimental linear-axis tick module.
//!
//! This binary does not render text, claim Matplotlib compatibility or measure
//! performance. Validation commands are documented in the experiment README.

use matplotlib_gx_core::solve::{AutoLocator, AxisRange, MaxNLocator, ScalarFormatter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cases = [
        ("auto-0-10", AxisRange::new(0.0, 10.0)?),
        ("offset-large", AxisRange::new(1_000_000.0, 1_000_010.0)?),
        ("degenerate", AxisRange::new(2.0, 2.0)?),
    ];

    let auto = AutoLocator::with_tick_space(9);
    let formatter = ScalarFormatter::new();
    for (name, view) in cases {
        let ticks = auto.tick_values(view)?;
        let formatted = formatter.format(&ticks, view)?;
        println!(
            "{name}: range=[{}, {}] ticks={ticks:?} labels={:?} offset={:?} order={} decimals={}",
            view.min(),
            view.max(),
            formatted.labels(),
            formatted.offset(),
            formatted.order_of_magnitude(),
            formatted.decimals()
        );
    }

    let mut integer = MaxNLocator::new(4)?;
    integer.set_integer(true);
    let view = AxisRange::new(0.2, 9.7)?;
    let ticks = integer.tick_values(view)?;
    let formatted = formatter.format(&ticks, view)?;
    println!(
        "integer: ticks={ticks:?} labels={:?} offset={:?}",
        formatted.labels(),
        formatted.offset()
    );
    Ok(())
}
