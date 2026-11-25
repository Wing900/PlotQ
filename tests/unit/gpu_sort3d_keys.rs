//! Compare executed WGSL depth keys with pinned upstream f64 permutations.
use std::{sync::mpsc, time::Duration};

use matplotlib_gx_core::solve::camera3d::{Camera3dRequest, Projection3d, solve_camera3d};
use wgpu::util::DeviceExt;

const CASES: &str = include_str!("../fixtures/c09-sort3d/depth_probe.tsv");
const SHADER: &str = include_str!("../fixtures/c09-sort3d/depth_probe.wgsl");

#[test]
#[ignore = "diagnostic hardware DX12 dispatch and readback"]
fn f32_gpu_keys_lose_strict_order() {
    compare_keys(CASES, false);
}

#[test]
#[ignore = "diagnostic hardware DX12 dispatch and readback"]
fn stress_adaptive_depth_envelope() {
    compare_keys(include_str!("../fixtures/c09-sort3d/stress.tsv"), true);
}

fn compare_keys(cases: &str, stress: bool) {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
        .into_iter()
        .find(|a| {
            matches!(
                a.get_info().device_type,
                wgpu::DeviceType::DiscreteGpu | wgpu::DeviceType::IntegratedGpu
            )
        })
        .expect("hardware DX12 adapter required");
    eprintln!("depth-key adapter: {:?}", adapter.get_info());
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())).unwrap();
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("C09 f32 key probe"),
        source: wgpu::ShaderSource::Wgsl(SHADER.into()),
    });
    let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: None,
        layout: None,
        module: &shader,
        entry_point: Some("project_keys"),
        compilation_options: Default::default(),
        cache: None,
    });
    let marker = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("C09 uncertainty probe"),
        layout: None,
        module: &shader,
        entry_point: Some("mark_boundaries"),
        compilation_options: Default::default(),
        cache: None,
    });
    let budgets = [[2e-6_f32, 0.0], [1e-12, 8.0 * f32::EPSILON]];
    let mut marked_total = [[0; 2]; 2];
    let mut missed_total = [[0; 2]; 2];
    let mut envelope_misses = [[0; 2]; 2];
    let mut unmatched = [[0; 2]; 2];
    let mut boundary_total = 0;
    let mut required_total = [0; 2];
    let mut collapsed_cases = [0; 2];
    let mut mismatches = [[0; 2]; 2];
    let mut reversals = [0; 2];
    let mut split_ties = [0; 2];
    let mut groups = [[0; 2]; 3];
    for (case_id, line) in cases.lines().enumerate() {
        let [projection, center, azim, name, depths, order, coordinates]: [&str; 7] =
            line.split('\t').collect::<Vec<_>>().try_into().unwrap();
        let reference = depths
            .split(',')
            .map(|s| (s != "mask").then(|| s.parse::<f64>().unwrap()))
            .collect::<Vec<_>>();
        let order = order
            .split(',')
            .map(|s| s.parse::<usize>().unwrap())
            .collect::<Vec<_>>();
        let coords = coordinates
            .split(',')
            .map(|s| s.parse::<f64>().unwrap())
            .collect::<Vec<_>>();
        let mode = match name {
            "scatter" => 0u32,
            "average" => 1,
            "min" => 2,
            "max" => 3,
            _ => panic!("unknown mode"),
        };
        assert_eq!(
            coords.len(),
            reference.len() * if mode == 0 { 3 } else { 9 }
        );
        let camera = solve_camera3d(Camera3dRequest {
            limits: [[-1., 1.]; 3],
            box_aspect: [4., 4., 3.],
            zoom: 1.,
            elev_deg: 0.,
            azim_deg: azim.parse().unwrap(),
            roll_deg: 0.,
            distance: 10.,
            projection: if projection == "ortho" {
                Projection3d::Orthographic
            } else {
                Projection3d::Perspective { focal_length: 1. }
            },
        })
        .unwrap();
        for (variant, centered) in [false, true].into_iter().enumerate() {
            // Use a fixed data-box center for this diagnostic, not a camera-dependent
            // anchor. For both projections, transform the numerator in f64
            // before narrowing: (z - bias*w)/w = z/w - bias.
            let anchor = if centered { &[0.; 3] } else { &coords[..3] };
            let bias = if centered {
                camera
                    .project_homogeneous([0.; 3])
                    .map(|c| c[2] / c[3])
                    .unwrap()
            } else {
                0.
            };
            let matrix = camera.local_to_clip_matrix();
            let mut data = Vec::new();
            let mut push = |row: [f32; 4]| data.extend(row.into_iter().flat_map(f32::to_le_bytes));
            let mut rows = [matrix[2], matrix[3]];
            for row in &mut rows {
                row[3] += (0..3)
                    .map(|i| row[i] * (anchor[i] - camera.data_origin()[i]))
                    .sum::<f64>();
            }
            if centered {
                for i in 0..3 {
                    rows[0][i] -= bias * rows[1][i];
                }
                rows[0][3] = 0.;
            }
            for row in rows {
                push(row.map(|x| x as f32));
            }
            push([mode as f32, 0., 0., 0.]);
            for p in coords.chunks_exact(3) {
                push(std::array::from_fn(|i| {
                    if i == 3 {
                        1.
                    } else {
                        (p[i] - anchor[i]) as f32
                    }
                }));
            }
            let input = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: None,
                contents: &data,
                usage: wgpu::BufferUsages::STORAGE,
            });
            let size = 4 * reference.len() as u64;
            let buffer = |usage| {
                device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size,
                    usage,
                    mapped_at_creation: false,
                })
            };
            let output = buffer(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
            let staging = buffer(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
            let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &pipeline.get_bind_group_layout(0),
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: input.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: output.as_entire_binding(),
                    },
                ],
            });
            let mut encoder = device.create_command_encoder(&Default::default());
            {
                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &group, &[]);
                pass.dispatch_workgroups((reference.len() as u32).div_ceil(32), 1, 1);
            }
            encoder.copy_buffer_to_buffer(&output, 0, &staging, 0, size);
            let submission = queue.submit([encoder.finish()]);
            let (tx, rx) = mpsc::channel();
            staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            device
                .poll(wgpu::PollType::Wait {
                    submission_index: Some(submission),
                    timeout: Some(Duration::from_secs(10)),
                })
                .unwrap();
            rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
            let keys = staging
                .slice(..)
                .get_mapped_range()
                .unwrap()
                .chunks_exact(4)
                .map(|raw| f32::from_le_bytes(raw.try_into().unwrap()))
                .collect::<Vec<_>>();
            staging.unmap();
            for (&gpu, &cpu) in keys.iter().zip(&reference) {
                assert!(gpu.is_finite(), "nonfinite stress or reference key");
                if let Some(cpu) = cpu.filter(|_| !stress) {
                    assert!(
                        (f64::from(gpu) - (cpu - bias)).abs() < 2e-6,
                        "{name}@{azim}: {gpu} vs {cpu}"
                    );
                }
            }
            let mut collapsed = 0;
            for (at, &i) in order.iter().enumerate() {
                for &j in &order[at + 1..] {
                    let cpu = reference[i]
                        .unwrap()
                        .partial_cmp(&reference[j].unwrap())
                        .unwrap();
                    let gpu = keys[i].partial_cmp(&keys[j]).unwrap();
                    use std::cmp::Ordering::Equal;
                    match (cpu, gpu) {
                        (Equal, g) if g != Equal => split_ties[variant] += 1,
                        (c, Equal) if c != Equal => collapsed += 1,
                        (c, g) if c != g => reversals[variant] += 1,
                        _ => {}
                    }
                }
            }
            collapsed_cases[variant] += usize::from(collapsed > 0);
            let group = if projection == "persp" {
                2
            } else if center.parse::<f64>().unwrap() == 0.0 {
                0
            } else {
                1
            };
            groups[group][variant] += collapsed;
            let mut sorted = [order.clone(), order.clone()];
            for (rule, indices) in sorted.iter_mut().enumerate() {
                indices.sort_unstable_by(|&i, &j| {
                    keys[j]
                        .total_cmp(&keys[i])
                        .then_with(|| if rule == 0 { i.cmp(&j) } else { j.cmp(&i) })
                });
                mismatches[variant][rule] += usize::from(*indices != order);
            }
            let indices = &sorted[0];
            let mut rank = vec![usize::MAX; keys.len()];
            for (i, &id) in order.iter().enumerate() {
                rank[id] = i;
            }
            for (policy, budget) in budgets.into_iter().enumerate() {
                let before = (
                    marked_total[policy][variant],
                    missed_total[policy][variant],
                    envelope_misses[policy][variant],
                );
                for &i in indices {
                    let error = (f64::from(keys[i]) - (reference[i].unwrap() - bias)).abs();
                    let envelope =
                        f64::from(budget[0]) + f64::from(budget[1]) * f64::from(keys[i].abs());
                    envelope_misses[policy][variant] += usize::from(error > envelope);
                }
                let flags = mark_boundaries(&device, &queue, &marker, &output, indices, budget);
                let mut block_start = 0;
                let mut refined = indices.clone();
                for (cut, &flag) in flags.iter().enumerate() {
                    let left_max = indices[..=cut].iter().map(|&i| rank[i]).max().unwrap();
                    let right_min = indices[cut + 1..].iter().map(|&i| rank[i]).min().unwrap();
                    let required = left_max > right_min;
                    if policy == 0 {
                        required_total[variant] += usize::from(required);
                    }
                    marked_total[policy][variant] += usize::from(flag != 0);
                    missed_total[policy][variant] += usize::from(flag == 0 && required);
                    if flag == 0 {
                        refined[block_start..=cut].sort_unstable_by_key(|&i| rank[i]);
                        block_start = cut + 1;
                    }
                }
                // Oracle ranks stand in for a future independent refinement stage.
                refined[block_start..].sort_unstable_by_key(|&i| rank[i]);
                unmatched[policy][variant] += usize::from(refined != order);
                if stress {
                    eprintln!(
                        "stress case={case_id} centered={centered} policy={policy}: marked={} missed={} envelope_misses={} / {} keys",
                        marked_total[policy][variant] - before.0,
                        missed_total[policy][variant] - before.1,
                        envelope_misses[policy][variant] - before.2,
                        indices.len()
                    );
                }
                if variant == 0 && policy == 0 {
                    boundary_total += flags.len();
                }
            }
            if !stress {
                eprintln!(
                    "centered={centered} {projection}/{center} {name}@{azim}: keys={keys:?} collapsed_pairs={collapsed} official={order:?} f32+asc={:?} f32+desc={:?}",
                    sorted[0], sorted[1]
                );
            }
        }
    }
    eprintln!(
        "variants raw,centered: collapsed_cases={collapsed_cases:?}; reversals={reversals:?}; split_ties={split_ties:?}; mismatches_asc_desc={mismatches:?}"
    );
    eprintln!(
        "collapsed pairs by group [ortho-center, ortho-off-center, perspective] (raw,centered)={groups:?}"
    );
    eprintln!(
        "uncertainty: boundaries_per_variant={boundary_total}, fixed/adaptive x raw/centered: marked={marked_total:?}, missed={missed_total:?}, envelope_misses={envelope_misses:?}, unmatched={unmatched:?}; required={required_total:?}"
    );
    if stress {
        assert!(
            envelope_misses[1][1] > 0,
            "stress witness must breach the adaptive envelope"
        );
        return;
    }
    assert_eq!(missed_total[0], [0; 2]);
    assert_eq!(unmatched[0], [0; 2]);
    assert!(required_total.into_iter().all(|n| n > 0));
    assert_eq!(groups[0], [16, 0]);
    assert!(
        groups[1][1] > 0,
        "off-center counterexample must retain a collision"
    );
    assert!(mismatches[0].into_iter().all(|n| n > 0));
}

fn mark_boundaries(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    pipeline: &wgpu::ComputePipeline,
    keys: &wgpu::Buffer,
    indices: &[usize],
    budget: [f32; 2],
) -> Vec<u32> {
    let ids = indices
        .iter()
        .flat_map(|&i| (i as u32).to_le_bytes())
        .collect::<Vec<_>>();
    let upload = |contents| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: None,
            contents,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    let ids = upload(&ids);
    let radius = upload(
        &budget
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect::<Vec<_>>(),
    );
    let size = (indices.len() - 1) as u64 * 4;
    let make = |usage| {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size,
            usage,
            mapped_at_creation: false,
        })
    };
    let flags = make(wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC);
    let staging = make(wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ);
    let entries = [keys, &ids, &flags, &radius]
        .into_iter()
        .zip(1..)
        .map(|(buffer, binding)| wgpu::BindGroupEntry {
            binding,
            resource: buffer.as_entire_binding(),
        })
        .collect::<Vec<_>>();
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &entries,
    });
    let mut encoder = device.create_command_encoder(&Default::default());
    {
        let mut pass = encoder.begin_compute_pass(&Default::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups((indices.len() as u32 - 1).div_ceil(32), 1, 1);
    }
    encoder.copy_buffer_to_buffer(&flags, 0, &staging, 0, size);
    let submission = queue.submit([encoder.finish()]);
    let (tx, rx) = mpsc::channel();
    staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: Some(Duration::from_secs(10)),
        })
        .unwrap();
    rx.recv_timeout(Duration::from_secs(10)).unwrap().unwrap();
    let result = staging
        .slice(..)
        .get_mapped_range()
        .unwrap()
        .chunks_exact(4)
        .map(|x| u32::from_le_bytes(x.try_into().unwrap()))
        .collect();
    staging.unmap();
    result
}
