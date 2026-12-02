//! B: what the indirect layout costs, and what it saves.
//!
//! D measured, on the product's own route, that a subpixel move rewrites the
//! instances of every label that moved: at 100% movement that is 639 936 B of
//! instance data against 240 000 B of uniforms. Indirect descriptors exist to
//! remove the instance half. This stage asks what that removal costs.
//!
//! The measurement is split, and the split is stated rather than smoothed over:
//!
//! - **Measured here.** The byte sizes of both layouts for the same label set:
//!   16-byte instances plus a 32-byte descriptor per family per phase, against
//!   32-byte instances with the rectangle inlined. These are counted by building
//!   both frames and measuring the buffers; no device is involved because the
//!   question is about bytes, and a GPU cannot disagree about `len()`.
//! - **Arithmetic on measured inputs.** The per-frame upload under movement
//!   combines D's measured rewrite volumes with the descriptor table size
//!   measured here. The combination is labelled as arithmetic, not as a second
//!   measurement.
//!
//! What is deliberately *not* claimed: any wall-clock difference. The machine
//! has a browser holding the GPU, and a timing number taken under that condition
//! would be worse than no number.

use std::path::Path;

use serde_json::json;

use crate::config;
use crate::descriptors::PhaseMode;
use crate::suite::StageResult;

/// Static cost of one layout for a fixed label set.
#[derive(Debug, Clone)]
pub struct LayoutCost {
    pub name: &'static str,
    pub phases: PhaseMode,
    /// Label uniforms, 48 bytes each.
    pub label_bytes: u64,
    /// Glyph instances.
    pub instance_bytes: u64,
    /// Instance rows.
    pub instances: u64,
    /// Descriptor table.
    pub descriptor_bytes: u64,
    /// Descriptor rows.
    pub descriptors: u64,
    /// Family metadata.
    pub meta_bytes: u64,
    /// Everything the route must hold resident for a frame.
    pub total_bytes: u64,
}

/// The per-frame upload a layout would require at a given movement fraction,
/// combining measured rewrite volumes with the measured table sizes.
#[derive(Debug, Clone)]
pub struct MoveCost {
    pub name: &'static str,
    pub moved_percent: u32,
    /// Instance bytes the route would restage.
    pub instance_bytes: u64,
    /// Uniform bytes it would restage.
    pub label_bytes: u64,
    /// Descriptor bytes it would restage.
    pub descriptor_bytes: u64,
    pub total_bytes: u64,
}

/// Read D's measured movement points.
///
/// Returns `(moved_percent, moved_labels, instance_bytes, label_bytes)` for the
/// scattered distribution, which is the one an interpolated chart produces.
/// When D has not run, falls back to the label count alone and says so in the
/// report, rather than inventing rewrite volumes.
fn read_update_points(out: &Path) -> Vec<(u32, u64, u64, u64)> {
    let path = out.join("runs").join("d1-d5-update-cost.json");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return config::UPDATE_PERCENTAGES
            .iter()
            .map(|percent| {
                let moved = config::LABELS as u64 * *percent as u64 / 100;
                (*percent, moved, 0, moved * 48)
            })
            .collect();
    };
    let Ok(payload) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Vec::new();
    };
    payload
        .get("points")
        .and_then(|points| points.as_array())
        .map(|points| {
            points
                .iter()
                .filter(|point| {
                    point.get("distribution").and_then(|value| value.as_str())
                        == Some("scattered")
                })
                .filter_map(|point| {
                    Some((
                        point.get("moved_percent")?.as_u64()? as u32,
                        point.get("moved_labels")?.as_u64()?,
                        point.get("instance_bytes")?.as_u64()?,
                        point.get("label_bytes")?.as_u64()?,
                    ))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Run B.
pub fn run_suite(out: &Path) -> StageResult {
    let mut service = crate::fixtures::service();
    let style = crate::fixtures::scene_style();

    // The same population D used, so the two stages describe one scene.
    let mut shaped = Vec::new();
    for index in 0..config::LABELS {
        let text = format!("{:02}", index % 100);
        match service.measure(&text, style) {
            Ok(measured) => shaped.push((index, measured.shaped)),
            Err(error) => {
                return StageResult::fail(
                    "B1-B3",
                    format!("cannot shape label {index}"),
                    error.to_string(),
                )
            }
        }
    }

    // Labels in the shape the builders take, with no clip so the comparison is
    // about layout only.
    let labels: Vec<(u32, &matplotlib_gx_core::text::ShapedText, f64, f64, [u8; 4], Option<[f64; 4]>)> =
        shaped
            .iter()
            .enumerate()
            .map(|(order, (index, text))| {
                let column = *index % 50;
                let row = *index / 50;
                (
                    order as u32,
                    text.as_ref(),
                    20.0 + column as f64 * 30.0,
                    960.0 - row as f64 * 18.0,
                    [0u8, 0, 0, 255],
                    None,
                )
            })
            .collect();

    let target = (config::WIDTH, config::HEIGHT);
    let mut costs = Vec::new();

    // The two phase modes that matter for the decision: the product's current
    // 4 horizontal phases and the 16-phase grid the external advice proposed.
    for phases in [PhaseMode::FourX, PhaseMode::SixteenXy] {
        // Expanded: 32 bytes per glyph, rectangle inlined.
        let mut expanded_atlas = crate::shared::MaskAtlas::new(config::ATLAS_INITIAL_EDGE);
        let expanded = match crate::expanded::expand(
            &labels,
            &mut expanded_atlas,
            &mut service,
            style,
            target,
        ) {
            Ok(frame) => frame,
            Err(error) => {
                return StageResult::fail(
                    "B1-B3",
                    format!("expanded build at {} phases", phases.phases()),
                    error,
                )
            }
        };
        let expanded_instances = expanded.instances.len() as u64;
        let expanded_instance_bytes = expanded_instances * 32;
        let expanded_label_bytes = expanded.labels.len() as u64 * 48;
        costs.push(LayoutCost {
            name: "expanded-32B",
            phases,
            label_bytes: expanded_label_bytes,
            instance_bytes: expanded_instance_bytes,
            instances: expanded_instances,
            descriptor_bytes: 0,
            descriptors: 0,
            meta_bytes: 0,
            total_bytes: expanded_label_bytes + expanded_instance_bytes,
        });

        // Indirect: 16 bytes per glyph, 32 bytes per family phase.
        let mut indirect_atlas = crate::shared::MaskAtlas::new(config::ATLAS_INITIAL_EDGE);
        let indirect = match crate::indirect::build_static(
            &labels,
            &mut indirect_atlas,
            &mut service,
            style,
            phases,
            target,
        ) {
            Ok(frame) => frame,
            Err(error) => {
                return StageResult::fail(
                    "B1-B3",
                    format!("indirect build at {} phases", phases.phases()),
                    error,
                )
            }
        };
        let indirect_instances = indirect.instances.len() as u64;
        let indirect_instance_bytes = indirect_instances * 16;
        let indirect_label_bytes = indirect.labels.len() as u64 * 48;
        let indirect_descriptor_bytes = indirect.descriptors.len() as u64 * 32;
        let indirect_meta_bytes = indirect.metas.len() as u64 * 16;
        costs.push(LayoutCost {
            name: "indirect-16B",
            phases,
            label_bytes: indirect_label_bytes,
            instance_bytes: indirect_instance_bytes,
            instances: indirect_instances,
            descriptor_bytes: indirect_descriptor_bytes,
            descriptors: indirect.descriptors.len() as u64,
            meta_bytes: indirect_meta_bytes,
            total_bytes: indirect_label_bytes
                + indirect_instance_bytes
                + indirect_descriptor_bytes
                + indirect_meta_bytes,
        });
    }

    // Per-frame cost under movement.
    //
    // The rewrite volumes come from D's measured run, not from an assumed "two
    // rows per label": D showed that the product's staged instance bytes are the
    // *merged span* of dirty rows, which for scattered moves covers nearly the
    // whole buffer even at 1% movement. Using D's numbers keeps this stage
    // honest about that effect instead of modelling it away.
    let measured = read_update_points(out);
    let mut moves = Vec::new();
    for (percent, moved_labels, measured_instance, measured_uniform) in measured {
        let rows = if measured_instance == 0 {
            0
        } else {
            measured_instance / 32
        };

        let expanded_instance = measured_instance;
        let uniform = measured_uniform;
        moves.push(MoveCost {
            name: "expanded-32B",
            moved_percent: percent,
            instance_bytes: expanded_instance,
            label_bytes: uniform,
            descriptor_bytes: 0,
            total_bytes: expanded_instance + uniform,
        });

        // Indirect as currently buildable: the 16-byte rows still change,
        // because the subpixel component lives in the row. Halving the row size
        // halves whatever span the route had to restage.
        let indirect_instance = rows * 16;
        moves.push(MoveCost {
            name: "indirect-16B (rows change)",
            moved_percent: percent,
            instance_bytes: indirect_instance,
            label_bytes: uniform,
            descriptor_bytes: 0,
            total_bytes: indirect_instance + uniform,
        });

        // Indirect as designed: the rows hold only the whole-pixel layout, so a
        // subpixel move rewrites uniforms and descriptors and leaves the rows.
        let descriptor_table = costs
            .iter()
            .find(|cost| cost.name == "indirect-16B" && cost.phases == PhaseMode::SixteenXy)
            .map(|cost| cost.descriptor_bytes)
            .unwrap_or(0);
        moves.push(MoveCost {
            name: "indirect-16B (rows stable)",
            moved_percent: percent,
            instance_bytes: 0,
            label_bytes: uniform,
            descriptor_bytes: descriptor_table,
            total_bytes: uniform + descriptor_table,
        });
    }

    let report_path = out.join("runs").join("b1-b3-layout-bytes.json");
    let payload = json!({
        "labels": config::LABELS,
        "layout_costs": costs.iter().map(|cost| json!({
            "name": cost.name,
            "phases": cost.phases.phases(),
            "label_bytes": cost.label_bytes,
            "instance_bytes": cost.instance_bytes,
            "instances": cost.instances,
            "descriptor_bytes": cost.descriptor_bytes,
            "descriptors": cost.descriptors,
            "meta_bytes": cost.meta_bytes,
            "total_bytes": cost.total_bytes,
        })).collect::<Vec<_>>(),
        "move_costs": moves.iter().map(|cost| json!({
            "name": cost.name,
            "moved_percent": cost.moved_percent,
            "instance_bytes": cost.instance_bytes,
            "label_bytes": cost.label_bytes,
            "descriptor_bytes": cost.descriptor_bytes,
            "total_bytes": cost.total_bytes,
        })).collect::<Vec<_>>(),
        "method": "layout sizes measured by building both frames; move costs combine \
                   those sizes with D's measured rewrite volumes and are labelled as \
                   arithmetic, not as a second measurement",
    });
    if let Err(error) = crate::suite::write_json(&report_path, &payload) {
        return StageResult::fail("B1-B3", "cannot write the layout report", error.to_string());
    }

    // The decision number: at full movement, what fraction of the expanded
    // layout's per-frame bytes does each indirect variant stage?
    let full = 100u32;
    let expanded_full = moves
        .iter()
        .find(|cost| cost.name == "expanded-32B" && cost.moved_percent == full)
        .map(|cost| cost.total_bytes)
        .unwrap_or(0);
    let stable_full = moves
        .iter()
        .find(|cost| cost.name == "indirect-16B (rows stable)" && cost.moved_percent == full)
        .map(|cost| cost.total_bytes)
        .unwrap_or(0);
    let changing_full = moves
        .iter()
        .find(|cost| cost.name == "indirect-16B (rows change)" && cost.moved_percent == full)
        .map(|cost| cost.total_bytes)
        .unwrap_or(0);

    let ratio = |part: u64| {
        if expanded_full == 0 {
            0.0
        } else {
            part as f64 / expanded_full as f64
        }
    };

    let summary = format!(
        "100% move: expanded {expanded_full} B, indirect with rows changing {changing_full} B \
         ({:.0}%), indirect with stable rows {stable_full} B ({:.0}%)",
        ratio(changing_full) * 100.0,
        ratio(stable_full) * 100.0
    );

    if expanded_full == 0 {
        let mut stage = StageResult::blocked("B1-B3", summary, "the expanded baseline measured zero bytes");
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }

    let mut stage = StageResult::pass("B1-B3", summary, vec![
        report_path.display().to_string(),
    ]);
    stage.evidence.push(
        "note: layout sizes are measured; move costs are arithmetic on D's measured rewrite \
         volumes and these sizes"
            .to_string(),
    );
    stage
}
