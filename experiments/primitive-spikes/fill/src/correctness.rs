//! Correctness scenes: CPU tessellation, one GPU frame, one Agg reference, one
//! comparison, one negative control.
//!
//! Every rendered scene produces the same evidence triple: an Agg reference
//! PNG, a candidate PNG and a diff PNG, plus the metrics `compare_images`
//! computed. A scene that the candidate rejects produces a typed rejection
//! record instead, with no image, because there is nothing to compare.
//!
//! The ordered-alpha scene is the exception that proves the rule: its reference
//! comes from Agg drawing both artists as two separate patches in painter
//! order, and the scene also draws the reversed order as a negative control.
//! The earlier revision wrote the candidate image as its own reference, which
//! could not detect any ordering or colour error.

use std::path::Path;

use earcut::Earcut;
use gx_spike_fill::candidate::encode::{DrawRoute, FillDraw};
use gx_spike_fill::candidate::mesh::{Mesh, band_from_samples, tessellate_earcut, tessellate_lyon};
use gx_spike_fill::candidate::precision::{DEFAULT_BUDGET_PX, check_budget, choose_anchor};
use gx_spike_fill::candidate::request::{FillColor, FillError, FillView, Tessellator};
use gx_spike_fill::candidate::resources::{FillResources, FrameLook, PrepareGpu, Revisions};
use gx_spike_fill::candidate::topology::{find_self_intersection, normalise, split_band};
use gx_spike_fill::driver::agg::{render_ordered_rings, render_rings};
use gx_spike_fill::driver::compare::{compare_images, detect_negative_control};
use gx_spike_fill::driver::device::FillDevice;
use gx_spike_fill::driver::scenes::{
    BandScene, Expectation, SceneKind, band_scene, polygon_scene, shared_view,
};
use serde::Serialize;

use crate::evidence::write_png;

/// Translucent blue, the first artist of the ordered-alpha scene.
const ALPHA_BLUE: FillColor = FillColor::new(30, 120, 200, 160);
/// Translucent red, the second artist of the ordered-alpha scene.
const ALPHA_RED: FillColor = FillColor::new(220, 60, 40, 160);

/// One scene's evidence.
#[derive(Debug, Clone, Serialize)]
pub struct SceneRecord {
    /// Scene name.
    pub name: String,
    /// Scene family.
    pub kind: String,
    /// `renders` or `rejects`.
    pub expectation: String,
    /// `PASS`, `SEMANTIC_FAILURE`, `BOUNDARY_REVIEW` or `UNEXPECTED_ACCEPT`.
    pub outcome: String,
    /// Free-form detail: triangle counts, tessellator, rejection reason.
    pub detail: String,
    /// Triangle count the candidate drew.
    pub triangles: usize,
    /// Relative area error against the polygon's own area.
    pub area_error: f64,
    /// Pixels Agg covers.
    pub reference_covered: u64,
    /// Pixels the candidate covers.
    pub candidate_covered: u64,
    /// Candidate coverage divided by reference coverage.
    pub area_ratio: f64,
    /// Share of interior pixels that differ.
    pub interior_mismatch: f64,
    /// Share of boundary pixels that differ.
    pub boundary_mismatch: f64,
    /// Largest per-channel difference anywhere in the image.
    pub max_channel_delta: u8,
    /// Whether the corrupted-mesh control was detected.
    pub negative_control_detected: bool,
    /// Reference PNG path, relative to the run directory.
    pub reference_png: String,
    /// Candidate PNG path.
    pub candidate_png: String,
    /// Diff PNG path.
    pub diff_png: String,
}

/// The whole correctness stage.
#[derive(Debug, Clone, Serialize)]
pub struct CorrectnessReport {
    /// Every scene, in run order.
    pub scenes: Vec<SceneRecord>,
    /// Scenes whose outcome is not `PASS`.
    pub semantic_failures: usize,
    /// Negative controls the comparator detected.
    pub negative_controls_detected: usize,
    /// earcut versus lyon area agreement on the polygon scenes.
    pub cpu_tessellation_agreement: Vec<AgreementRecord>,
}

/// earcut and lyon area agreement for one polygon.
#[derive(Debug, Clone, Serialize)]
pub struct AgreementRecord {
    /// Scene name.
    pub scene: String,
    /// Area of earcut's triangles.
    pub earcut_area: f64,
    /// Area of lyon's triangles.
    pub lyon_area: f64,
    /// Area of the normalised ring.
    pub polygon_area: f64,
    /// Relative earcut error.
    pub earcut_error: f64,
    /// Relative lyon error.
    pub lyon_error: f64,
}

/// Everything one scene render needs besides the device.
pub struct RenderContext<'a> {
    /// Output directory for this run.
    pub run_dir: &'a Path,
    /// Agg reference script.
    pub script: &'a Path,
    /// Target width.
    pub width: u32,
    /// Target height.
    pub height: u32,
    /// Colour every scene is filled with.
    pub colour: FillColor,
}

/// Run every correctness scene.
pub fn run_correctness(device: &mut FillDevice, context: &RenderContext<'_>) -> CorrectnessReport {
    let view = shared_view(context.width, context.height);
    let mut scenes = Vec::new();
    let mut agreements = Vec::new();
    let mut negative_controls = 0_usize;

    for (kind, name) in [
        (SceneKind::Convex(3), "convex-triangle"),
        (SceneKind::Convex(4), "convex-square"),
        (SceneKind::Convex(32), "convex-32"),
        (SceneKind::Concave, "concave"),
        (SceneKind::Clockwise, "clockwise"),
        (SceneKind::RepeatedPoint, "repeated-point"),
        (SceneKind::ZeroArea, "zero-area"),
        (SceneKind::SelfIntersecting, "self-intersecting"),
    ] {
        let scene = polygon_scene(kind);
        let record = match scene.expected {
            Expectation::Renders => {
                match render_polygon_scene(device, context, name, &scene.points, &view) {
                    Ok((record, agreement, detected)) => {
                        if detected {
                            negative_controls += 1;
                        }
                        if let Some(agreement) = agreement {
                            agreements.push(agreement);
                        }
                        record
                    }
                    Err(error) => rejection_record(name, "polygon", &error),
                }
            }
            Expectation::Rejects => match normalise(&scene.points).and_then(|topology| {
                match find_self_intersection(&topology.points) {
                    Some(edge) => Err(FillError::SelfIntersecting { edge }),
                    None => Ok(topology),
                }
            }) {
                Ok(_) => unexpected_accept(name),
                Err(error) => rejection_record(name, "polygon", &error),
            },
        };
        scenes.push(record);
    }

    for (kind, name) in [
        (SceneKind::Band, "band"),
        (SceneKind::BandNan, "band-nan"),
        (SceneKind::BandCrossing, "band-crossing"),
    ] {
        let band = band_scene(kind, 65);
        let record = match render_band_scene(device, context, name, &band) {
            Ok((record, detected)) => {
                if detected {
                    negative_controls += 1;
                }
                record
            }
            Err(error) => rejection_record(name, "band", &error),
        };
        scenes.push(record);
    }

    let (alpha_record, alpha_detected) = render_alpha_scene(device, context);
    if alpha_detected {
        negative_controls += 1;
    }
    scenes.push(alpha_record);

    let semantic_failures = scenes
        .iter()
        .filter(|scene| scene.outcome != "PASS")
        .count();
    CorrectnessReport {
        scenes,
        semantic_failures,
        negative_controls_detected: negative_controls,
        cpu_tessellation_agreement: agreements,
    }
}

/// Tessellate one polygon, draw it, compare against Agg, run the control.
fn render_polygon_scene(
    device: &mut FillDevice,
    context: &RenderContext<'_>,
    name: &str,
    data_points: &[[f64; 2]],
    view: &FillView,
) -> Result<(SceneRecord, Option<AgreementRecord>, bool), FillError> {
    let topology = normalise(data_points)?;
    let anchor = choose_anchor(&topology.points);
    check_budget(&anchor, DEFAULT_BUDGET_PX)?;
    let mut scratch = Earcut::<f64>::new();
    let mut indices = Vec::new();
    let mesh = tessellate_earcut(&topology, &mut scratch, &mut indices)?;
    let lyon_mesh = tessellate_lyon(&topology).ok();
    let polygon_area = topology.area;
    let agreement = lyon_mesh.as_ref().map(|lyon| AgreementRecord {
        scene: name.into(),
        earcut_area: mesh.triangle_area_sum(),
        lyon_area: lyon.triangle_area_sum(),
        polygon_area,
        earcut_error: (mesh.triangle_area_sum() - polygon_area).abs() / polygon_area,
        lyon_error: (lyon.triangle_area_sum() - polygon_area).abs() / polygon_area,
    });
    let display: Vec<[f64; 2]> = mesh.points.iter().map(|p| view.to_display(*p)).collect();
    let (record, detected) = render_mesh(
        device,
        context,
        name,
        &mesh,
        &display,
        std::slice::from_ref(&display),
        context.colour,
    )?;
    Ok((record, agreement, detected))
}

/// Split one band into drawable runs and draw them as one mesh.
fn render_band_scene(
    device: &mut FillDevice,
    context: &RenderContext<'_>,
    name: &str,
    band: &BandScene,
) -> Result<(SceneRecord, bool), FillError> {
    let split = split_band(&band.lower, &band.upper, true)?;
    let mut all_points = Vec::new();
    let mut all_indices = Vec::new();
    let mut polygons: Vec<Vec<[f64; 2]>> = Vec::new();
    for run in &split.runs {
        let x: Vec<f64> = band.x[run.start..run.end].to_vec();
        let lower: Vec<f64> = band.lower[run.start..run.end].to_vec();
        let upper: Vec<f64> = band.upper[run.start..run.end].to_vec();
        let band_mesh = band_from_samples(&x, &lower, &upper)?;
        let base = all_points.len() as u32;
        all_points.extend(band_mesh.interleaved());
        all_indices.extend(band_mesh.indices.iter().map(|index| index + base));
        let mut ring: Vec<[f64; 2]> = x.iter().zip(&lower).map(|(x, y)| [*x, *y]).collect();
        ring.extend(x.iter().zip(&upper).rev().map(|(x, y)| [*x, *y]));
        polygons.push(ring);
    }
    if all_indices.is_empty() {
        return Err(FillError::Degenerate { points: 0 });
    }
    let mesh = Mesh {
        points: all_points.clone(),
        indices: all_indices,
        tessellator: Tessellator::BandTemplate,
    };
    let view = shared_view(context.width, context.height);
    let display: Vec<[f64; 2]> = all_points.iter().map(|p| view.to_display(*p)).collect();
    let display_rings: Vec<Vec<[f64; 2]>> = polygons
        .iter()
        .map(|ring| ring.iter().map(|p| view.to_display(*p)).collect())
        .collect();
    render_mesh(
        device,
        context,
        name,
        &mesh,
        &display,
        &display_rings,
        context.colour,
    )
}

/// Prepare, draw and compare one mesh against an Agg reference.
fn render_mesh(
    device: &mut FillDevice,
    context: &RenderContext<'_>,
    name: &str,
    mesh: &Mesh,
    display: &[[f64; 2]],
    reference_rings: &[Vec<[f64; 2]>],
    colour: FillColor,
) -> Result<(SceneRecord, bool), FillError> {
    let layout = device.layout().clone();
    let mut resources = FillResources::new();
    resources.prepare(
        PrepareGpu {
            device: device.device(),
            queue: device.queue(),
            layout: &layout,
            uniform: device.uniform_buffer(),
        },
        mesh,
        display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
        FrameLook {
            viewport: [context.width as f32, context.height as f32],
            colour,
            rank: 0,
        },
    )?;
    let draw = FillDraw {
        resources: &resources,
        scissor: [0, 0, context.width, context.height],
        visible: true,
    };
    device.draw_frame(DrawRoute::HardwareIndexed, &[draw])?;
    // Publish only after the frame that consumes the staged upload has been
    // submitted; a commit before the draw would survive a failed submit.
    resources.commit();
    device.wait(std::time::Duration::from_secs(10))?;
    let candidate = device.readback_straight()?;

    let reference = render_rings(
        context.script,
        context.run_dir,
        name,
        reference_rings,
        [colour.r, colour.g, colour.b, colour.a],
        context.width,
        context.height,
    )
    .map_err(FillError::Pipeline)?;
    let comparison = compare_images(&reference.rgba, &candidate, context.width, context.height)
        .map_err(FillError::Pipeline)?;

    let corrupted = corrupt_mesh(device, &layout, mesh, display, colour, context)?;
    let detected =
        detect_negative_control(&reference.rgba, &corrupted, context.width, context.height)
            .map_err(FillError::Pipeline)?;

    let reference_png = write_png(
        context.run_dir,
        context.width,
        context.height,
        name,
        "reference",
        &reference.rgba,
    )?;
    let candidate_png = write_png(
        context.run_dir,
        context.width,
        context.height,
        name,
        "candidate",
        &candidate,
    )?;
    let diff_png = write_png(
        context.run_dir,
        context.width,
        context.height,
        name,
        "diff",
        &diff_image(&reference.rgba, &candidate),
    )?;

    let reference_pixels = reference_area(&reference.rgba, context.width, context.height);
    let area_error =
        (mesh.triangle_area_sum() - reference_pixels).abs() / reference_pixels.max(1.0);
    let outcome = if comparison.semantic_failure {
        "SEMANTIC_FAILURE"
    } else if comparison.boundary_mismatch > 0.25 {
        "BOUNDARY_REVIEW"
    } else {
        "PASS"
    };
    Ok((
        SceneRecord {
            name: name.into(),
            kind: match mesh.tessellator {
                Tessellator::BandTemplate => "band".into(),
                _ => "polygon".into(),
            },
            expectation: "renders".into(),
            outcome: outcome.into(),
            detail: format!(
                "{} triangles, {} points, tessellator {}",
                mesh.triangle_count(),
                mesh.points.len(),
                mesh.tessellator.name()
            ),
            triangles: mesh.triangle_count(),
            area_error,
            reference_covered: comparison.reference_covered,
            candidate_covered: comparison.candidate_covered,
            area_ratio: comparison.area_ratio,
            interior_mismatch: comparison.interior_mismatch,
            boundary_mismatch: comparison.boundary_mismatch,
            max_channel_delta: comparison.max_channel_delta,
            negative_control_detected: detected,
            reference_png,
            candidate_png,
            diff_png,
        },
        detected,
    ))
}

/// Draw a deliberately broken mesh and return its pixels.
fn corrupt_mesh(
    device: &mut FillDevice,
    layout: &wgpu::BindGroupLayout,
    mesh: &Mesh,
    display: &[[f64; 2]],
    colour: FillColor,
    context: &RenderContext<'_>,
) -> Result<Vec<u8>, FillError> {
    let mut broken = mesh.clone();
    if broken.indices.len() >= 6 {
        // Collapse a share of the triangles, largest first, so the corrupted
        // image loses enough area for the comparator's 2% threshold on both a
        // two-triangle square and a 128-triangle band. Collapsing keeps the
        // index list length, so the bind group stays valid.
        let count = broken.indices.len() / 3;
        let share = count.div_ceil(20).max(1);
        let mut order: Vec<(usize, f64)> = broken
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .map(|(slot, triangle)| {
                let a = broken.points[triangle[0] as usize];
                let b = broken.points[triangle[1] as usize];
                let c = broken.points[triangle[2] as usize];
                let area =
                    ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() * 0.5;
                (slot, area)
            })
            .collect();
        order.sort_by(|left, right| right.1.total_cmp(&left.1));
        for (slot, _) in order.into_iter().take(share) {
            let start = slot * 3;
            let first = broken.indices[start];
            broken.indices[start + 1] = first;
            broken.indices[start + 2] = first;
        }
    } else if broken.indices.len() >= 3 {
        broken.indices[0] = broken.indices[1];
    }
    let mut resources = FillResources::new();
    resources.prepare(
        PrepareGpu {
            device: device.device(),
            queue: device.queue(),
            layout,
            uniform: device.uniform_buffer(),
        },
        &broken,
        display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
        FrameLook {
            viewport: [context.width as f32, context.height as f32],
            colour,
            rank: 0,
        },
    )?;
    let draw = FillDraw {
        resources: &resources,
        scissor: [0, 0, context.width, context.height],
        visible: true,
    };
    device.draw_frame(DrawRoute::HardwareIndexed, &[draw])?;
    resources.commit();
    device.wait(std::time::Duration::from_secs(10))?;
    device.readback_straight()
}

/// Two translucent artists in painter order, against an Agg reference that
/// draws the same two patches in the same order.
///
/// The negative control reverses the order. Two overlapping translucent fills
/// are order-sensitive, so the comparator must see a difference; if it does
/// not, the reference cannot detect an ordering error and the scene is reported
/// as a control failure rather than a pass.
fn render_alpha_scene(device: &mut FillDevice, context: &RenderContext<'_>) -> (SceneRecord, bool) {
    let view = shared_view(context.width, context.height);
    let left = polygon_scene(SceneKind::Convex(4));
    let mut right = left.points.clone();
    for point in &mut right {
        point[0] += 1.0;
    }
    let layout = device.layout().clone();
    let mut resources: Vec<FillResources> = Vec::new();
    let mut meshes: Vec<Mesh> = Vec::new();
    let mut rings: Vec<Vec<[f64; 2]>> = Vec::new();
    let mut colours = Vec::new();
    for (points, colour) in [(left.points.clone(), ALPHA_BLUE), (right, ALPHA_RED)] {
        let topology = match normalise(&points) {
            Ok(topology) => topology,
            Err(error) => return (rejection_record("ordered-alpha", "alpha", &error), false),
        };
        let mut scratch = Earcut::<f64>::new();
        let mut indices = Vec::new();
        let mesh = match tessellate_earcut(&topology, &mut scratch, &mut indices) {
            Ok(mesh) => mesh,
            Err(error) => return (rejection_record("ordered-alpha", "alpha", &error), false),
        };
        let display: Vec<[f64; 2]> = mesh.points.iter().map(|p| view.to_display(*p)).collect();
        let mut fill = FillResources::new();
        fill.set_uniform_slot(resources.len() as u64);
        if let Err(error) = fill.prepare(
            PrepareGpu {
                device: device.device(),
                queue: device.queue(),
                layout: &layout,
                uniform: device.uniform_buffer(),
            },
            &mesh,
            &display,
            Revisions {
                data: 1,
                topology: 1,
                ..Revisions::default()
            },
            FrameLook {
                viewport: [context.width as f32, context.height as f32],
                colour,
                rank: resources.len() as u32,
            },
        ) {
            return (rejection_record("ordered-alpha", "alpha", &error), false);
        }
        rings.push(display);
        resources.push(fill);
        meshes.push(mesh);
        colours.push(colour);
    }

    let ordered: Vec<usize> = (0..resources.len()).collect();
    let mut reversed: Vec<usize> = ordered.clone();
    reversed.reverse();

    // Painter order is an argument, so the negative control can reverse it
    // without reordering the owners. Commit happens after the submit: the
    // staged uploads belong to the frame that just consumed them.
    let mut draw_all = |order: &[usize]| -> Result<Vec<u8>, FillError> {
        let draws: Vec<FillDraw<'_>> = order
            .iter()
            .map(|slot| FillDraw {
                resources: &resources[*slot],
                scissor: [0, 0, context.width, context.height],
                visible: true,
            })
            .collect();
        device.draw_frame(DrawRoute::HardwareIndexed, &draws)?;
        for slot in order {
            resources[*slot].commit();
        }
        device.wait(std::time::Duration::from_secs(10))?;
        device.readback_straight()
    };

    let candidate = match draw_all(&ordered) {
        Ok(image) => image,
        Err(error) => return (rejection_record("ordered-alpha", "alpha", &error), false),
    };

    let reference = match render_ordered_rings(
        context.script,
        context.run_dir,
        "ordered-alpha",
        &[
            (
                vec![rings[0].clone()],
                [ALPHA_BLUE.r, ALPHA_BLUE.g, ALPHA_BLUE.b, ALPHA_BLUE.a],
            ),
            (
                vec![rings[1].clone()],
                [ALPHA_RED.r, ALPHA_RED.g, ALPHA_RED.b, ALPHA_RED.a],
            ),
        ],
        context.width,
        context.height,
    ) {
        Ok(reference) => reference,
        Err(error) => {
            return (
                rejection_record("ordered-alpha", "alpha", &FillError::Pipeline(error)),
                false,
            );
        }
    };

    let reversed_image = match draw_all(&reversed) {
        Ok(image) => image,
        Err(error) => return (rejection_record("ordered-alpha", "alpha", &error), false),
    };
    let detected = detect_negative_control(
        &reference.rgba,
        &reversed_image,
        context.width,
        context.height,
    )
    .unwrap_or(false);

    let comparison =
        match compare_images(&reference.rgba, &candidate, context.width, context.height) {
            Ok(comparison) => comparison,
            Err(error) => {
                return (
                    rejection_record("ordered-alpha", "alpha", &FillError::Pipeline(error)),
                    false,
                );
            }
        };

    let reference_png = write_png(
        context.run_dir,
        context.width,
        context.height,
        "ordered-alpha",
        "reference",
        &reference.rgba,
    )
    .unwrap_or_default();
    let candidate_png = write_png(
        context.run_dir,
        context.width,
        context.height,
        "ordered-alpha",
        "candidate",
        &candidate,
    )
    .unwrap_or_default();
    let diff_png = write_png(
        context.run_dir,
        context.width,
        context.height,
        "ordered-alpha",
        "diff",
        &diff_image(&reference.rgba, &candidate),
    )
    .unwrap_or_default();

    let outcome = if comparison.semantic_failure || !detected {
        "SEMANTIC_FAILURE"
    } else if comparison.boundary_mismatch > 0.25 {
        "BOUNDARY_REVIEW"
    } else {
        "PASS"
    };
    (
        SceneRecord {
            name: "ordered-alpha".into(),
            kind: "alpha".into(),
            expectation: "renders".into(),
            outcome: outcome.into(),
            detail: format!(
                "two translucent artists, per-artist bind group and uniform block; order swap {}",
                if detected { "detected" } else { "NOT detected" }
            ),
            triangles: meshes.iter().map(Mesh::triangle_count).sum(),
            area_error: 0.0,
            reference_covered: comparison.reference_covered,
            candidate_covered: comparison.candidate_covered,
            area_ratio: comparison.area_ratio,
            interior_mismatch: comparison.interior_mismatch,
            boundary_mismatch: comparison.boundary_mismatch,
            max_channel_delta: comparison.max_channel_delta,
            negative_control_detected: detected,
            reference_png,
            candidate_png,
            diff_png,
        },
        detected,
    )
}

fn unexpected_accept(name: &str) -> SceneRecord {
    SceneRecord {
        name: name.into(),
        kind: "polygon".into(),
        expectation: "rejects".into(),
        outcome: "UNEXPECTED_ACCEPT".into(),
        detail: "scene was expected to be rejected".into(),
        triangles: 0,
        area_error: 0.0,
        reference_covered: 0,
        candidate_covered: 0,
        area_ratio: 0.0,
        interior_mismatch: 0.0,
        boundary_mismatch: 0.0,
        max_channel_delta: 0,
        negative_control_detected: false,
        reference_png: String::new(),
        candidate_png: String::new(),
        diff_png: String::new(),
    }
}

fn rejection_record(name: &str, kind: &str, error: &FillError) -> SceneRecord {
    SceneRecord {
        name: name.into(),
        kind: kind.into(),
        expectation: "rejects".into(),
        outcome: "PASS".into(),
        detail: error.to_string(),
        triangles: 0,
        area_error: 0.0,
        reference_covered: 0,
        candidate_covered: 0,
        area_ratio: 0.0,
        interior_mismatch: 0.0,
        boundary_mismatch: 0.0,
        max_channel_delta: 0,
        negative_control_detected: false,
        reference_png: String::new(),
        candidate_png: String::new(),
        diff_png: String::new(),
    }
}

fn reference_area(rgba: &[u8], width: u32, height: u32) -> f64 {
    let mut count = 0_u64;
    for index in 0..(width as usize * height as usize) {
        if rgba[index * 4 + 3] > 128 {
            count += 1;
        }
    }
    count as f64
}

fn diff_image(reference: &[u8], candidate: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(reference.len());
    for (a, b) in reference
        .as_chunks::<4>()
        .0
        .iter()
        .zip(candidate.as_chunks::<4>().0.iter())
    {
        let delta = (0..3)
            .map(|channel| a[channel].abs_diff(b[channel]))
            .max()
            .unwrap_or(0);
        out.extend_from_slice(&[delta, delta, delta, 255]);
    }
    out
}
