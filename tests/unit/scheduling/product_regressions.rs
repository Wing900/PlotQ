//! Product integration regressions. GPU cases are compiled but opt-in to run.

use super::*;
use matplotlib_gx_core::render::primitives::stroke::{LineCap, LineDash, LineJoin};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
#[ignore = "requires DX12 hardware; run only when explicitly authorized"]
fn depth_arena_removals_recycle_after_completed_submissions() -> TestResult {
    let mut subject = arena_renderer()?;
    let sample = line(31, &[[10.0, 60.0], [150.0, 60.0]], [0.2, 0.4, 0.8, 0.5])?;
    let request = LineRenderRequest {
        line: &sample,
        view: view()?,
        appearance: Default::default(),
        dash: None,
    };
    let mut capacity = None;
    for _ in 0..4 {
        subject.draw_frame_depth(&[request], &[], &slots(1))?;
        subject.wait_for_last_draw(Duration::from_secs(10))?;
        assert!(subject.remove_line(sample.id()));
        // Submit an empty frame, then prepare once more to drain completion.
        subject.draw_frame_depth(&[], &[], &[])?;
        subject.wait_for_last_draw(Duration::from_secs(10))?;
        subject.draw_frame_depth(&[], &[], &[])?;
        subject.wait_for_last_draw(Duration::from_secs(10))?;
        let state = subject.arena_stats().ok_or("missing arena stats")?;
        assert_eq!(state.retired_ranges, 0, "{state:?}");
        assert_eq!(state.live_leases, 0, "{state:?}");
        let current = (state.total_capacity_bytes, state.growths);
        assert_eq!(*capacity.get_or_insert(current), current);
    }
    Ok(())
}

#[test]
#[ignore = "requires DX12 hardware; run only when explicitly authorized"]
fn unchanged_data_survives_arena_dash_backend_switches() -> TestResult {
    let mut subject = arena_renderer()?;
    let mut control = renderer()?;
    let sample = line(32, &[[10.0, 60.0], [150.0, 60.0]], [0.2, 0.4, 0.8, 1.0])?;
    let dash = LineDash::new(&[2.0, 1.0], 0.0, LineCap::Butt, LineJoin::Bevel, 4.0)?;
    for pattern in [None, Some(dash), None, Some(dash), None] {
        let request = LineRenderRequest {
            line: &sample,
            view: view()?,
            appearance: Default::default(),
            dash: pattern,
        };
        control.draw_frame(&[request])?;
        control.wait_for_last_draw(Duration::from_secs(10))?;
        subject.draw_frame(&[request])?;
        subject.wait_for_last_draw(Duration::from_secs(10))?;
        let expected = control.readback()?;
        let actual = subject.readback()?;
        assert!(
            expected
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .any(|px| px[..3] != [255; 3])
        );
        assert_eq!(actual.rgba, expected.rgba, "backend switch: {pattern:?}");
    }
    Ok(())
}
