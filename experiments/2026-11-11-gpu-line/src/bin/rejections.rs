//! Typed rejection checks for the GPU line first-version boundary.
//!
//! This creates a real DX12 device and pipelines, then exercises unsupported
//! style, precision, target, duplicate-ID and stale-frame-plan paths. It does
//! not draw or read back pixels.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::TARGET_FORMAT;
use matplotlib_gx_core::render::line::{
    LineAppearance, LineCap, LineError, LineJoin, LineRenderRequest, LineRenderer, LineTargetInfo,
    LineView,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let run_dir = PathBuf::from(
        arguments
            .next()
            .ok_or("usage: gx-line-rejections <new-run-dir>")?,
    );
    if arguments.next().is_some() {
        return Err("unexpected extra arguments".into());
    }
    if run_dir.exists() {
        return Err(format!("run directory already exists: {}", run_dir.display()).into());
    }
    fs::create_dir_all(&run_dir)?;

    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
        .into_iter()
        .find(|adapter| {
            matches!(
                adapter.get_info().device_type,
                wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
            )
        })
        .ok_or("no hardware DX12 adapter")?;
    let adapter_info = adapter.get_info();
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("GX line rejection checks"),
        ..Default::default()
    }))?;
    let mut renderer = LineRenderer::new(&device, TARGET_FORMAT, 4)?;
    let target = LineTargetInfo {
        width: 640,
        height: 480,
        sample_count: 4,
    };
    let view = LineView::from_ranges([0.0, 10.0], [0.0, 10.0], [640.0, 480.0], 100.0)?;
    let base_appearance = LineAppearance {
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        miter_limit: 4.0,
    };

    let mut results = Vec::new();
    let mut next_id = 100_u64;
    let mut line = |color: [f32; 4]| -> Result<Line2D> {
        next_id += 1;
        Ok(Line2D::new(
            LineId::new(next_id),
            LineData::from_points(vec![[1.0, 5.0], [9.0, 5.0]]),
            LineStyle {
                color,
                width_points: 4.0,
                visible: true,
            },
        )?)
    };

    let transparent = line([0.0, 0.0, 0.0, 0.5])?;
    results.push(record(
        "transparency",
        renderer
            .prepare_frame(
                &device,
                &queue,
                target,
                &[LineRenderRequest {
                    line: &transparent,
                    view,
                    appearance: base_appearance,
                }],
            )
            .map(|_| ()),
    ));

    let round_cap_line = line([0.0, 0.0, 0.0, 1.0])?;
    results.push(record(
        "round_cap",
        renderer
            .prepare_frame(
                &device,
                &queue,
                target,
                &[LineRenderRequest {
                    line: &round_cap_line,
                    view,
                    appearance: LineAppearance {
                        cap: LineCap::Round,
                        ..base_appearance
                    },
                }],
            )
            .map(|_| ()),
    ));

    let round_join_line = line([0.0, 0.0, 0.0, 1.0])?;
    results.push(record(
        "round_join",
        renderer
            .prepare_frame(
                &device,
                &queue,
                target,
                &[LineRenderRequest {
                    line: &round_join_line,
                    view,
                    appearance: LineAppearance {
                        join: LineJoin::Round,
                        ..base_appearance
                    },
                }],
            )
            .map(|_| ()),
    ));

    let duplicate = line([0.0, 0.0, 0.0, 1.0])?;
    let duplicate_request = LineRenderRequest {
        line: &duplicate,
        view,
        appearance: base_appearance,
    };
    results.push(record(
        "duplicate_line_id",
        renderer
            .prepare_frame(
                &device,
                &queue,
                target,
                &[duplicate_request, duplicate_request],
            )
            .map(|_| ()),
    ));

    let target_line = line([0.0, 0.0, 0.0, 1.0])?;
    let wrong_target = LineTargetInfo {
        sample_count: 1,
        ..target
    };
    results.push(record(
        "target_sample_mismatch",
        renderer
            .prepare_frame(
                &device,
                &queue,
                wrong_target,
                &[LineRenderRequest {
                    line: &target_line,
                    view,
                    appearance: base_appearance,
                }],
            )
            .map(|_| ()),
    ));

    let far_view =
        LineView::from_ranges([1.0e12, 1.0e12 + 1.0], [-1.0, 1.0], [640.0, 480.0], 100.0)?;
    let precision_line = Line2D::new(
        LineId::new(9001),
        LineData::from_points(vec![[0.0, 0.0], [1.0, 0.0]]),
        LineStyle::default(),
    )?;
    results.push(record(
        "precision_boundary",
        renderer
            .prepare_frame(
                &device,
                &queue,
                target,
                &[LineRenderRequest {
                    line: &precision_line,
                    view: far_view,
                    appearance: base_appearance,
                }],
            )
            .map(|_| ()),
    ));

    let stale_a_line = line([0.0, 0.0, 0.0, 1.0])?;
    let stale_b_line = line([0.0, 0.0, 0.0, 1.0])?;
    let stale_a = renderer.prepare_frame(
        &device,
        &queue,
        target,
        &[LineRenderRequest {
            line: &stale_a_line,
            view,
            appearance: base_appearance,
        }],
    )?;
    let _stale_b = renderer.prepare_frame(
        &device,
        &queue,
        target,
        &[LineRenderRequest {
            line: &stale_b_line,
            view,
            appearance: base_appearance,
        }],
    )?;
    results.push(record(
        "stale_after_prepare",
        renderer.validate_plan(&stale_a),
    ));

    let remove_line = line([0.0, 0.0, 0.0, 1.0])?;
    let remove_id = remove_line.id();
    let remove_plan = renderer.prepare_frame(
        &device,
        &queue,
        target,
        &[LineRenderRequest {
            line: &remove_line,
            view,
            appearance: base_appearance,
        }],
    )?;
    let removed = renderer.remove_line(remove_id);
    results.push(serde_json::json!({
        "case": "stale_after_remove_line",
        "removed": removed,
        "result": record("stale_after_remove_line", renderer.validate_plan(&remove_plan)),
    }));

    let clear_line = line([0.0, 0.0, 0.0, 1.0])?;
    let clear_plan = renderer.prepare_frame(
        &device,
        &queue,
        target,
        &[LineRenderRequest {
            line: &clear_line,
            view,
            appearance: base_appearance,
        }],
    )?;
    renderer.clear();
    results.push(serde_json::json!({
        "case": "stale_after_clear",
        "result": record("stale_after_clear", renderer.validate_plan(&clear_plan)),
    }));

    let report = serde_json::json!({
        "schema_version": 1,
        "status": "REJECTION_CHECK_ONLY",
        "adapter": adapter_info.name,
        "backend": format!("{:?}", adapter_info.backend),
        "device_type": format!("{:?}", adapter_info.device_type),
        "format": format!("{TARGET_FORMAT:?}"),
        "sample_count": 4,
        "cases": results,
    });
    let path = run_dir.join("rejections.json");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    file.write_all(&serde_json::to_vec_pretty(&report)?)?;
    println!("wrote {}", path.display());
    Ok(())
}

fn record(case: &str, result: std::result::Result<(), LineError>) -> serde_json::Value {
    match result {
        Ok(()) => serde_json::json!({
            "case": case,
            "status": "UNEXPECTED_OK",
            "typed": null,
        }),
        Err(error) => serde_json::json!({
            "case": case,
            "status": error.to_string(),
            "typed": typed(&error),
        }),
    }
}

fn typed(error: &LineError) -> &'static str {
    match error {
        LineError::Unsupported { .. } => "Unsupported",
        LineError::UnsupportedTransparency => "UnsupportedTransparency",
        LineError::InvalidConfiguration { name } if *name == "duplicate line id" => {
            "DuplicateLineId"
        }
        LineError::InvalidConfiguration { .. } => "InvalidConfiguration",
        LineError::TargetMismatch { .. } => "TargetMismatch",
        LineError::PrecisionBudgetExceeded { .. } => "PrecisionBudgetExceeded",
        LineError::LimitExceeded { .. } => "LimitExceeded",
        LineError::AllocationFailed => "AllocationFailed",
        LineError::StaleFramePlan { .. } => "StaleFramePlan",
        LineError::Pipeline(_) => "Pipeline",
        LineError::Transform(_) => "Transform",
    }
}
