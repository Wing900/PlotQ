//! S2 lifecycle coverage on a real device.
#![allow(clippy::expect_used, clippy::unwrap_used)]
//!
//! These tests exercise the resident resource state machine rather than the
//! rasteriser: revision invalidation, buffer growth, bind group reuse, clear and
//! reuse, and resize. Every assertion reads a counter the candidate actually
//! produced, so a regression that silently re-uploads or re-allocates fails
//! here.

use earcut::Earcut;
use gx_spike_fill::candidate::mesh::{Mesh, tessellate_earcut};
use gx_spike_fill::candidate::precision::{DEFAULT_BUDGET_PX, check_budget, choose_anchor};
use gx_spike_fill::candidate::request::{FillColor, FillView, Tessellator};
use gx_spike_fill::candidate::resources::{
    ExpansionMode, FillResources, FrameLook, PrepareGpu, Revisions,
};
use gx_spike_fill::candidate::topology::normalise;
use gx_spike_fill::driver::device::FillDevice;

const WIDTH: u32 = 256;
const HEIGHT: u32 = 256;

fn view() -> FillView {
    FillView {
        scale_x: 64.0,
        scale_y: 64.0,
        origin: [128.0, 128.0],
        width: WIDTH,
        height: HEIGHT,
    }
}

fn square() -> Vec<[f64; 2]> {
    vec![[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]]
}

fn build(points: &[[f64; 2]]) -> (Mesh, Vec<[f64; 2]>) {
    let topology = normalise(points).expect("normalise");
    let anchor = choose_anchor(&topology.points);
    check_budget(&anchor, DEFAULT_BUDGET_PX).expect("budget");
    let mut scratch = Earcut::<f64>::new();
    let mut indices = Vec::new();
    let mesh = tessellate_earcut(&topology, &mut scratch, &mut indices).expect("earcut");
    let display = mesh.points.iter().map(|p| view().to_display(*p)).collect();
    (mesh, display)
}

fn device() -> FillDevice {
    FillDevice::new(WIDTH, HEIGHT, [0, 0, 0, 0]).expect("device")
}

fn look(rank: u32) -> FrameLook {
    FrameLook {
        viewport: [WIDTH as f32, HEIGHT as f32],
        colour: FillColor::new(30, 120, 200, 255),
        rank,
    }
}

fn prepare(
    resources: &mut FillResources,
    device: &FillDevice,
    mesh: &Mesh,
    display: &[[f64; 2]],
    revisions: Revisions,
) -> gx_spike_fill::candidate::resources::PrepareStats {
    let stats = resources
        .prepare(
            PrepareGpu {
                device: device.device(),
                queue: device.queue(),
                layout: device.layout(),
                uniform: device.uniform_buffer(),
            },
            mesh,
            display,
            revisions,
            look(0),
        )
        .expect("prepare");
    resources.commit();
    stats
}

#[test]
fn first_prepare_allocates_and_uploads_once() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    let stats = prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    assert_eq!(stats.buffer_creations, 2, "point and index buffers");
    assert_eq!(stats.bind_group_creations, 1);
    assert_eq!(stats.upload_calls, 2, "one point write, one index write");
    assert!(stats.point_upload_bytes > 0);
    assert!(stats.index_upload_bytes > 0);
    assert!(resources.bind_group().is_some());
}

#[test]
fn repeated_prepare_of_the_same_revisions_does_no_work() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    let revisions = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };
    prepare(&mut resources, &device, &mesh, &display, revisions);
    for _ in 0..5 {
        let stats = prepare(&mut resources, &device, &mesh, &display, revisions);
        assert_eq!(stats.upload_calls, 0, "steady state must not upload");
        assert_eq!(stats.buffer_creations, 0);
        assert_eq!(stats.bind_group_creations, 0);
        assert_eq!(stats.triangles_tessellated, 0);
    }
}

#[test]
fn transform_and_style_revisions_upload_nothing() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    for step in 1..=4 {
        let stats = prepare(
            &mut resources,
            &device,
            &mesh,
            &display,
            Revisions {
                data: 1,
                topology: 1,
                style: step,
                transform: step,
                order: step,
            },
        );
        assert_eq!(
            stats.upload_calls, 0,
            "style/transform/order must not upload"
        );
        assert_eq!(stats.point_upload_bytes, 0);
        assert_eq!(stats.index_upload_bytes, 0);
        assert_eq!(stats.buffer_creations, 0);
        assert_eq!(stats.bind_group_creations, 0);
    }
}

#[test]
fn data_revision_rewrites_points_and_keeps_indices() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, mut display) = build(&square());
    prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    for point in display.iter_mut() {
        point[1] += 3.0;
    }
    let stats = prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 2,
            topology: 1,
            ..Revisions::default()
        },
    );
    assert!(stats.point_upload_bytes > 0, "points must be rewritten");
    assert_eq!(stats.index_upload_bytes, 0, "indices must stay resident");
    assert_eq!(stats.triangles_tessellated, 0, "no re-triangulation");
    assert_eq!(stats.buffer_creations, 0);
}

#[test]
fn topology_revision_rewrites_indices_only() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    let stats = prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 2,
            ..Revisions::default()
        },
    );
    assert_eq!(stats.point_upload_bytes, 0, "points must stay resident");
    assert!(stats.index_upload_bytes > 0, "indices must be rewritten");
    assert_eq!(stats.buffer_creations, 0);
}

#[test]
fn a_b_a_returns_to_zero_uploads() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh_a, display_a) = build(&square());
    let (mesh_b, display_b) = build(&[[-1.0, -1.0], [1.0, -1.0], [0.0, 1.0]]);
    let a = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };
    let b = Revisions {
        data: 2,
        topology: 2,
        ..Revisions::default()
    };
    prepare(&mut resources, &device, &mesh_a, &display_a, a);
    let to_b = prepare(&mut resources, &device, &mesh_b, &display_b, b);
    assert!(to_b.point_upload_bytes > 0 && to_b.index_upload_bytes > 0);
    let to_a = prepare(&mut resources, &device, &mesh_a, &display_a, a);
    assert!(
        to_a.point_upload_bytes > 0,
        "returning to A rewrites points"
    );
    assert!(
        to_a.index_upload_bytes > 0,
        "returning to A rewrites indices"
    );
    let again = prepare(&mut resources, &device, &mesh_a, &display_a, a);
    assert_eq!(again.upload_calls, 0, "a second A frame is resident");
    assert_eq!(resources.resident_points(), display_a.len());
}

#[test]
fn capacity_grows_by_doubling_and_is_reused() {
    let device = device();
    let mut resources = FillResources::new();
    let small = build(&square());
    prepare(
        &mut resources,
        &device,
        &small.0,
        &small.1,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    let first_capacity = resources.point_capacity();

    let ring: Vec<[f64; 2]> = (0..64)
        .map(|i| {
            let angle = std::f64::consts::TAU * f64::from(i) / 64.0;
            [angle.cos() * 1.2, angle.sin() * 1.2]
        })
        .collect();
    let big = build(&ring);
    let grown = prepare(
        &mut resources,
        &device,
        &big.0,
        &big.1,
        Revisions {
            data: 2,
            topology: 2,
            ..Revisions::default()
        },
    );
    assert!(grown.buffer_creations >= 1, "growth allocates");
    assert!(
        resources.point_capacity() > first_capacity,
        "capacity increased"
    );
    assert!(resources.point_capacity() >= first_capacity * 2, "doubling");

    let reused = prepare(
        &mut resources,
        &device,
        &big.0,
        &big.1,
        Revisions {
            data: 3,
            topology: 2,
            ..Revisions::default()
        },
    );
    assert_eq!(reused.buffer_creations, 0, "grown buffer is reused");
    assert_eq!(reused.bind_group_creations, 0, "bind group survives growth");
}

#[test]
fn clear_forces_reallocation_and_reupload() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    let revisions = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };
    prepare(&mut resources, &device, &mesh, &display, revisions);
    resources.clear();
    assert!(resources.bind_group().is_none());
    assert_eq!(resources.point_capacity(), 0);
    let stats = prepare(&mut resources, &device, &mesh, &display, revisions);
    assert_eq!(stats.buffer_creations, 2, "clear forces fresh buffers");
    assert_eq!(stats.bind_group_creations, 1);
    assert!(stats.point_upload_bytes > 0 && stats.index_upload_bytes > 0);
}

#[test]
fn a_failed_prepare_leaves_resources_retryable() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    let revisions = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };
    prepare(&mut resources, &device, &mesh, &display, revisions);

    // The indexed route uploads one record per ring point and lets the GPU
    // index it, so an out-of-range index is the rasteriser's problem there. The
    // expanded route materialises the index list on the CPU, which is where the
    // bounds check lives. This test covers the arm that can reject.
    resources.set_mode(ExpansionMode::Expanded);
    let mut broken = mesh.clone();
    broken.indices[0] = 9999;
    let error = resources.prepare(
        PrepareGpu {
            device: device.device(),
            queue: device.queue(),
            layout: device.layout(),
            uniform: device.uniform_buffer(),
        },
        &broken,
        &display,
        Revisions {
            data: 2,
            topology: 1,
            ..Revisions::default()
        },
        look(0),
    );
    assert!(error.is_err(), "out-of-range index is rejected");
    assert!(
        resources.bind_group().is_some(),
        "existing bind group survives"
    );

    let retry = prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 3,
            topology: 1,
            ..Revisions::default()
        },
    );
    assert!(retry.point_upload_bytes > 0, "retry after failure uploads");
    assert_eq!(retry.buffer_creations, 0, "retry reuses buffers");

    // The indexed route accepts the same mesh without a CPU bounds check, so
    // the same broken index list is not a prepare-time rejection there.
    resources.set_mode(ExpansionMode::Indexed);
    let accepted = prepare(
        &mut resources,
        &device,
        &broken,
        &display,
        Revisions {
            data: 4,
            topology: 2,
            ..Revisions::default()
        },
    );
    assert!(accepted.point_upload_bytes > 0);
}

#[test]
fn resize_keeps_device_and_pipeline() {
    let mut device = device();
    let (mesh, display) = build(&square());
    let mut resources = FillResources::new();
    prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    let before = resources.point_capacity();
    device.resize(512, 384);
    assert_eq!(device.size(), (512, 384));
    let stats = prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 2,
            topology: 1,
            ..Revisions::default()
        },
    );
    assert_eq!(
        stats.buffer_creations, 0,
        "resize does not touch artist buffers"
    );
    assert_eq!(resources.point_capacity(), before);
}

#[test]
fn topology_invalidation_follows_the_index_list() {
    let device = device();
    let mut resources = FillResources::new();

    let square_points = square();
    let (mesh_a, display_a) = build(&square_points);
    prepare(
        &mut resources,
        &device,
        &mesh_a,
        &display_a,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );

    // A pure translation keeps the index list, so the topology revision stays
    // and only points are rewritten.
    let moved: Vec<[f64; 2]> = square_points.iter().map(|p| [p[0] + 0.25, p[1]]).collect();
    let (mesh_moved, display_moved) = build(&moved);
    assert_eq!(
        mesh_moved.indices, mesh_a.indices,
        "translation keeps indices"
    );
    let translated = prepare(
        &mut resources,
        &device,
        &mesh_moved,
        &display_moved,
        Revisions {
            data: 2,
            topology: 1,
            ..Revisions::default()
        },
    );
    assert_eq!(
        translated.index_upload_bytes, 0,
        "translation must not rewrite indices"
    );

    // A deformation that changes the vertex count changes the index list, so
    // the topology revision must move.
    let deformed = vec![
        [-1.0, -1.0],
        [1.0, -1.0],
        [1.0, 1.0],
        [0.0, 1.0],
        [-1.0, 1.0],
    ];
    let (mesh_deformed, display_deformed) = build(&deformed);
    assert_ne!(
        mesh_deformed.indices, mesh_a.indices,
        "deformation changes indices"
    );
    let invalidated = prepare(
        &mut resources,
        &device,
        &mesh_deformed,
        &display_deformed,
        Revisions {
            data: 3,
            topology: 2,
            ..Revisions::default()
        },
    );
    assert!(
        invalidated.index_upload_bytes > 0,
        "deformation rewrites indices"
    );
    assert_eq!(
        invalidated.buffer_creations, 0,
        "growth fits the existing capacity"
    );
}

#[test]
fn two_artists_hold_independent_resident_state() {
    let device = device();
    let mut left = FillResources::new();
    let mut right = FillResources::new();
    let (mesh, display) = build(&square());
    prepare(
        &mut left,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    let right_stats = prepare(
        &mut right,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    assert_eq!(
        right_stats.buffer_creations, 2,
        "second artist allocates its own buffers"
    );
    assert!(left.bind_group().is_some() && right.bind_group().is_some());
    let left_point = left.point_buffer().map(std::ptr::from_ref);
    let right_point = right.point_buffer().map(std::ptr::from_ref);
    assert_ne!(
        left_point, right_point,
        "artists never share a point buffer"
    );
}

#[test]
fn an_aborted_prepare_is_not_resident() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    let first = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };
    prepare(&mut resources, &device, &mesh, &display, first);

    let second = Revisions {
        data: 2,
        topology: 1,
        ..Revisions::default()
    };
    let staged = resources
        .prepare(
            PrepareGpu {
                device: device.device(),
                queue: device.queue(),
                layout: device.layout(),
                uniform: device.uniform_buffer(),
            },
            &mesh,
            &display,
            second,
            look(0),
        )
        .expect("stage");
    assert!(staged.point_upload_bytes > 0, "the staged frame uploaded");
    assert!(resources.has_pending(), "work is staged, not published");
    assert!(
        resources.is_current(first),
        "an uncommitted frame must not look resident"
    );
    resources.abort();
    assert!(!resources.has_pending(), "abort clears the staged work");
    assert!(resources.is_current(first));

    let retry = prepare(&mut resources, &device, &mesh, &display, second);
    assert!(
        retry.point_upload_bytes > 0,
        "the retry redoes the work the abort discarded"
    );
    assert!(resources.is_current(second));
}

#[test]
fn the_indexed_route_draws_the_index_count() {
    use gx_spike_fill::candidate::encode::DrawRoute;

    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    assert_eq!(resources.mode(), ExpansionMode::Indexed);
    assert_eq!(
        resources.draw_vertex_count(DrawRoute::HardwareIndexed),
        Some(mesh.indices.len() as u32),
        "the indexed route draws one vertex per index"
    );
    assert_eq!(
        resources.draw_vertex_count(DrawRoute::StoragePull),
        Some(mesh.indices.len() as u32)
    );
    assert_eq!(
        resources.resident_points(),
        display.len(),
        "indexed mode uploads one record per ring point"
    );
}

#[test]
fn the_expanded_route_uploads_three_records_per_triangle() {
    let device = device();
    let mut resources = FillResources::new();
    resources.set_mode(ExpansionMode::Expanded);
    let (mesh, display) = build(&square());
    let stats = prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );
    assert_eq!(resources.mode(), ExpansionMode::Expanded);
    assert_eq!(
        stats.point_upload_bytes,
        mesh.indices.len() as u64 * 8,
        "the expanded arm uploads one point record per triangle corner"
    );
    assert_eq!(
        resources.resident_points(),
        display.len(),
        "the ring point count is still reported"
    );
}

#[test]
fn each_artist_binds_its_own_uniform_block() {
    let device = device();
    let mut left = FillResources::new();
    let mut right = FillResources::new();
    let (mesh, display) = build(&square());
    let revisions = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };
    left.set_uniform_slot(0);
    let left_stats = left
        .prepare(
            PrepareGpu {
                device: device.device(),
                queue: device.queue(),
                layout: device.layout(),
                uniform: device.uniform_buffer(),
            },
            &mesh,
            &display,
            revisions,
            look(0),
        )
        .expect("left");
    left.commit();
    right.set_uniform_slot(1);
    let right_stats = right
        .prepare(
            PrepareGpu {
                device: device.device(),
                queue: device.queue(),
                layout: device.layout(),
                uniform: device.uniform_buffer(),
            },
            &mesh,
            &display,
            revisions,
            look(1),
        )
        .expect("right");
    right.commit();
    assert_eq!(left_stats.bind_group_creations, 1);
    assert_eq!(right_stats.bind_group_creations, 1);
    assert_eq!(left.uniform_slot(), 0);
    assert_eq!(right.uniform_slot(), 1);
    assert!(left.uniform_is_bound() && right.uniform_is_bound());
    let left_group = left.bind_group().map(std::ptr::from_ref);
    let right_group = right.bind_group().map(std::ptr::from_ref);
    assert_ne!(
        left_group, right_group,
        "each artist owns the bind group that names its uniform block"
    );

    left.set_uniform_slot(5);
    let moved = left
        .prepare(
            PrepareGpu {
                device: device.device(),
                queue: device.queue(),
                layout: device.layout(),
                uniform: device.uniform_buffer(),
            },
            &mesh,
            &display,
            revisions,
            look(5),
        )
        .expect("left again");
    left.commit();
    assert_eq!(
        moved.bind_group_creations, 1,
        "a new uniform slot rebuilds the bind group"
    );
    assert_eq!(left.uniform_slot(), 5);
}

#[test]
fn a_style_change_rebuilds_only_the_uniform_binding() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    let revisions = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };
    prepare(&mut resources, &device, &mesh, &display, revisions);
    let recoloured = FillColor::new(200, 60, 40, 255);
    let stats = resources
        .prepare(
            PrepareGpu {
                device: device.device(),
                queue: device.queue(),
                layout: device.layout(),
                uniform: device.uniform_buffer(),
            },
            &mesh,
            &display,
            Revisions {
                style: 2,
                ..revisions
            },
            FrameLook {
                viewport: [WIDTH as f32, HEIGHT as f32],
                colour: recoloured,
                rank: 0,
            },
        )
        .expect("restyle");
    resources.commit();
    assert_eq!(stats.point_upload_bytes, 0, "style never uploads points");
    assert_eq!(stats.index_upload_bytes, 0, "style never uploads indices");
    assert_eq!(
        stats.bind_group_creations, 0,
        "the same slot keeps the bind group"
    );
    assert_eq!(resources.uniform().color, recoloured.encoded());
}

#[test]
fn band_template_reuses_indices_across_data_updates() {
    use gx_spike_fill::candidate::mesh::band_from_samples;

    let device = device();
    let mut resources = FillResources::new();
    let x: Vec<f64> = (0..17).map(|i| -1.2 + 2.4 * f64::from(i) / 16.0).collect();
    let lower: Vec<f64> = x.iter().map(|x| x.sin() * 0.2 - 0.3).collect();
    let upper: Vec<f64> = x.iter().map(|x| x.sin() * 0.2 + 0.3).collect();
    let band = band_from_samples(&x, &lower, &upper).expect("band");
    let mesh = Mesh {
        points: band.interleaved(),
        indices: band.indices.clone(),
        tessellator: Tessellator::BandTemplate,
    };
    let display: Vec<[f64; 2]> = mesh.points.iter().map(|p| view().to_display(*p)).collect();
    prepare(
        &mut resources,
        &device,
        &mesh,
        &display,
        Revisions {
            data: 1,
            topology: 1,
            ..Revisions::default()
        },
    );

    let mut moved = display.clone();
    for point in moved.iter_mut() {
        point[1] += 5.0;
    }
    let stats = prepare(
        &mut resources,
        &device,
        &mesh,
        &moved,
        Revisions {
            data: 2,
            topology: 1,
            ..Revisions::default()
        },
    );
    assert_eq!(
        stats.index_upload_bytes, 0,
        "band index list is a function of the sample count"
    );
    assert!(stats.point_upload_bytes > 0);
    assert_eq!(
        mesh.indices.len(),
        (x.len() - 1) * 6,
        "six indices per interval"
    );
}

#[test]
fn sparse_unordered_uniform_slots_land_at_their_own_offsets() {
    use gx_spike_fill::candidate::encode::{FillDraw, pack_uniforms};
    use gx_spike_fill::candidate::pipeline::{UNIFORM_SLOT_BYTES, UNIFORM_STRIDE_BYTES};

    let device = device();
    let (mesh, display) = build(&square());
    let revisions = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };

    // Slot 7 first, slot 2 second: the list order is the reverse of the slot
    // order, which is exactly the case a positional append gets wrong. The
    // two artists carry different ranks so their uniform blocks differ and a
    // block placed at the wrong offset is visible.
    let mut high = FillResources::new();
    high.set_uniform_slot(7);
    high.prepare(
        PrepareGpu {
            device: device.device(),
            queue: device.queue(),
            layout: device.layout(),
            uniform: device.uniform_buffer(),
        },
        &mesh,
        &display,
        revisions,
        look(7),
    )
    .expect("prepare slot 7");
    high.commit();
    let mut low = FillResources::new();
    low.set_uniform_slot(2);
    low.prepare(
        PrepareGpu {
            device: device.device(),
            queue: device.queue(),
            layout: device.layout(),
            uniform: device.uniform_buffer(),
        },
        &mesh,
        &display,
        revisions,
        look(2),
    )
    .expect("prepare slot 2");
    low.commit();
    assert_eq!(high.uniform_slot(), 7);
    assert_eq!(low.uniform_slot(), 2);

    let artists = vec![
        FillDraw {
            resources: &high,
            scissor: [0, 0, WIDTH, HEIGHT],
            visible: true,
        },
        FillDraw {
            resources: &low,
            scissor: [0, 0, WIDTH, HEIGHT],
            visible: true,
        },
    ];
    let required = 7 * UNIFORM_SLOT_BYTES + UNIFORM_STRIDE_BYTES;
    let packed = pack_uniforms(&artists, required);
    assert_eq!(packed.len() as u64, required);

    let stride = UNIFORM_STRIDE_BYTES as usize;
    let slot_bytes = UNIFORM_SLOT_BYTES as usize;
    let high_offset = 7 * slot_bytes;
    let low_offset = 2 * slot_bytes;
    assert_eq!(
        &packed[high_offset..high_offset + stride],
        &high.uniform().to_bytes(),
        "slot 7 holds the artist that owns slot 7"
    );
    assert_eq!(
        &packed[low_offset..low_offset + stride],
        &low.uniform().to_bytes(),
        "slot 2 holds the artist that owns slot 2"
    );
    assert_ne!(
        high.uniform().to_bytes(),
        low.uniform().to_bytes(),
        "the two blocks must be distinguishable for this test to mean anything"
    );

    // Every byte outside the two written blocks stays zero.
    for (index, byte) in packed.iter().enumerate() {
        let in_high = (high_offset..high_offset + stride).contains(&index);
        let in_low = (low_offset..low_offset + stride).contains(&index);
        if !in_high && !in_low {
            assert_eq!(*byte, 0, "byte {index} outside both blocks is zero");
        }
    }
}

#[test]
fn a_committed_frame_survives_a_staged_and_aborted_successor() {
    let device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    let first = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };
    prepare(&mut resources, &device, &mesh, &display, first);
    assert!(resources.is_current(first));
    assert!(!resources.has_pending());

    // Stage B, then abort it. A is still resident and must not be re-uploaded
    // by a prepare that asks for A again.
    let second = Revisions {
        data: 2,
        topology: 1,
        ..Revisions::default()
    };
    let staged = resources
        .prepare(
            PrepareGpu {
                device: device.device(),
                queue: device.queue(),
                layout: device.layout(),
                uniform: device.uniform_buffer(),
            },
            &mesh,
            &display,
            second,
            look(0),
        )
        .expect("stage B");
    assert!(staged.point_upload_bytes > 0, "B staged a real upload");
    assert!(resources.has_pending());
    resources.abort();
    assert!(!resources.has_pending());
    assert!(resources.is_current(first), "aborting B leaves A resident");

    // Re-asking for A must be free: A's upload already landed and B's abort
    // discarded only B's staged revisions.
    let again = prepare(&mut resources, &device, &mesh, &display, first);
    assert_eq!(
        again.point_upload_bytes, 0,
        "A is still resident, so re-preparing it uploads nothing"
    );
    assert_eq!(again.upload_calls, 0);
    assert_eq!(again.bind_group_creations, 0);
    assert!(resources.is_current(first));
}

#[test]
fn a_frame_commits_only_after_its_draw_is_submitted() {
    use gx_spike_fill::candidate::encode::{DrawRoute, FillDraw};

    let mut device = device();
    let mut resources = FillResources::new();
    let (mesh, display) = build(&square());
    let revisions = Revisions {
        data: 1,
        topology: 1,
        ..Revisions::default()
    };

    // Prepare without committing, draw, then commit. The frame must render the
    // staged geometry, and the commit must land only after the submit.
    resources
        .prepare(
            PrepareGpu {
                device: device.device(),
                queue: device.queue(),
                layout: device.layout(),
                uniform: device.uniform_buffer(),
            },
            &mesh,
            &display,
            revisions,
            look(0),
        )
        .expect("prepare");
    assert!(resources.has_pending(), "work is staged before the draw");
    assert!(!resources.is_current(revisions));

    let draw = FillDraw {
        resources: &resources,
        scissor: [0, 0, WIDTH, HEIGHT],
        visible: true,
    };
    device
        .draw_frame(DrawRoute::HardwareIndexed, &[draw])
        .expect("draw");
    resources.commit();
    device
        .wait(std::time::Duration::from_secs(10))
        .expect("wait");

    assert!(!resources.has_pending(), "the commit published the work");
    assert!(resources.is_current(revisions));

    let image = device.readback_straight().expect("readback");
    let covered = image
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|texel| texel[3] > 128)
        .count();
    assert!(covered > 0, "the committed frame drew the fill");
}
