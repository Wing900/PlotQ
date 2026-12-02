//! Narrow B3 probe: persistent GPU buffers in both arms; indirect builds once.
use super::*;
use std::time::Instant;

pub(crate) fn reference_stability(out: &Path) -> StageResult {
    let result = (|| -> Result<_, String> {
        let gpu = Gpu::new(1600, 1000)?;
        let mut service = fixtures::service();
        let mut renderer = ResidentArm::new()?;
        let scene = fixtures::Scene::MoveEighth5000;
        let mut results = Vec::new();
        for phase in 0..8 {
            let labels: Vec<_> = (0..5000).map(|i| {
                let (x,y)=scene.pen(i,phase);
                ImageLabel {text:scene.text(i,0),pen_x:x,baseline_y:y,style:fixtures::scene_style(),clip:None,color:[0,0,0,255]}
            }).collect();
            let expected=renderer.draw(&gpu,&mut service,&labels)?;
            for repeat in 0..3 {
                let actual=renderer.draw(&gpu,&mut service,&labels)?;
                let diff=ImageDiff::compare(&expected,&actual,gpu.width,gpu.height)?;
                results.push(serde_json::json!({"phase":phase,"repeat":repeat,"differing_pixels":diff.differing_pixels,"max_abs_diff":diff.max_abs_diff,"first_difference":format!("{:?}",diff.first_difference)}));
            }
        }
        crate::suite::write_json(&out.join("reference-stability.json"),&serde_json::json!({"comparisons":results}))?;
        Ok(results.iter().filter(|r|r["differing_pixels"].as_u64().unwrap_or(1)>0).count())
    })();
    match result {
        Ok(0) => StageResult::pass("reference-stability","24 identical-input product renders match",vec![]),
        Ok(n) => StageResult::fail("reference-stability","product varies across identical inputs",format!("{n} comparisons differ")),
        Err(e) => StageResult::fail("reference-stability","probe failed",e),
    }
}

pub(crate) fn run(out: &Path) -> StageResult {
    match measure(out) {
        Ok(path) => StageResult::pass(
            "retained-B3",
            "eight phases match product; persistent motion measured",
            vec![path],
        ),
        Err(error) => StageResult::fail("retained-B3", "persistent motion probe failed", error),
    }
}

fn measure(out: &Path) -> Result<String, String> {
    let gpu = Gpu::new(1600, 1000)?;
    let scene = fixtures::Scene::MoveEighth5000;
    let mut labels: Vec<ImageLabel> = (0..5000)
        .map(|i| {
            let (x, y) = scene.pen(i, 0);
            ImageLabel {
                text: scene.text(i, 0),
                pen_x: x,
                baseline_y: y,
                style: fixtures::scene_style(),
                clip: None,
                color: [0, 0, 0, 255],
            }
        })
        .collect();
    let mut service = fixtures::service();
    let mut reference = ResidentArm::new()?;
    let mut expected = Vec::new();
    for phase in 0..8 {
        for (i, label) in labels.iter_mut().enumerate() {
            label.pen_x = scene.pen(i, phase).0;
        }
        expected.push(reference.draw(&gpu, &mut service, &labels)?);
    }
    if expected
        .iter()
        .any(|pixels| pixels.chunks_exact(4).all(|p| p == [255, 255, 255, 255]))
    {
        return Err("product reference has no ink".into());
    }
    let mut records = Vec::new();
    let mut comparisons = Vec::new();
    let mut pixel_failures = 0;
    for pair in 0..3 {
        let arms = if pair == 1 {
            [true, false]
        } else {
            [false, true]
        };
        for indirect in arms {
            let mut pipeline = Restricted::new(&gpu)?;
            let mut atlas = MaskAtlas::new(crate::config::ATLAS_INITIAL_EDGE);
            let mut service = fixtures::service();
            let layout = if indirect {
                LayoutChoice::Indirect
            } else {
                LayoutChoice::Expanded
            };
            // Populate all phases before capturing the persistent resources.
            for phase in 0..8 {
                for (i, label) in labels.iter_mut().enumerate() {
                    label.pen_x = scene.pen(i, phase).0;
                }
                pipeline.draw(&gpu, &mut service, &labels, &mut atlas, layout, "prewarm")?;
            }
            let shaped: Vec<_> = labels
                .iter()
                .map(|l| {
                    service
                        .measure_handle(&l.text, l.style)
                        .map(|(shaped, _)| shaped)
                        .map_err(|e| e.to_string())
                })
                .collect::<Result<_, _>>()?;
            let cache = pipeline
                .retained
                .as_mut()
                .ok_or("missing retained resources")?;
            let mut pixels_checked = 0;
            for frame in 0..420u32 {
                let start = Instant::now();
                for (i, label) in labels.iter_mut().enumerate() {
                    label.pen_x = scene.pen(i, frame).0;
                }
                let mut instance_bytes = Vec::new();
                let rebuilds;
                if indirect {
                    // Local layout and all four variant descriptors remain resident.
                    for (i, label) in labels.iter().enumerate() {
                        cache.label_bytes[i * 48..i * 48 + 4]
                            .copy_from_slice(&(label.pen_x as f32).to_le_bytes());
                    }
                    rebuilds = 0;
                } else {
                    let tuples: Vec<_> = labels
                        .iter()
                        .enumerate()
                        .map(|(i, l)| {
                            (
                                i as u32,
                                &*shaped[i],
                                l.pen_x,
                                l.baseline_y,
                                l.color,
                                l.clip,
                            )
                        })
                        .collect();
                    let expanded = crate::expanded::expand(
                        &tuples,
                        &mut atlas,
                        &mut service,
                        fixtures::scene_style(),
                        (gpu.width, gpu.height),
                    )?;
                    rebuilds = expanded.instances.len();
                    for row in &expanded.instances {
                        for v in row.local.into_iter().chain(row.size).chain(row.uv) {
                            instance_bytes.extend_from_slice(&v.to_le_bytes());
                        }
                        instance_bytes.extend_from_slice(&row.label.to_le_bytes());
                        instance_bytes.extend_from_slice(&0u32.to_le_bytes());
                    }
                    cache.label_bytes.clear();
                    for label in &expanded.labels {
                        cache.label_bytes.extend(crate::shared::label_bytes(label));
                    }
                    gpu.queue
                        .write_buffer(&cache.instance_buffer, 0, &instance_bytes);
                }
                if !atlas.take_uploads().is_empty() {
                    return Err("unexpected hot-path atlas upload".into());
                }
                gpu.queue
                    .write_buffer(&cache.label_buffer, 0, &cache.label_bytes);
                let mut encoder =
                    gpu.device
                        .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                            label: Some("retained B3"),
                        });
                gpu.clear_target(&mut encoder);
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("retained B3"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &gpu.target_view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    pass.set_pipeline(if indirect {
                        &pipeline.indirect_pipeline
                    } else {
                        &pipeline.expanded_pipeline
                    });
                    for (i, group) in cache.groups.iter().enumerate() {
                        pass.set_bind_group(i as u32, group, &[]);
                    }
                    pass.draw(0..4, 0..cache.count);
                }
                let submission = gpu.queue.submit([encoder.finish()]);
                let cpu = start.elapsed().as_secs_f64() * 1e6;
                gpu.device
                    .poll(wgpu::PollType::Wait {
                        submission_index: Some(submission),
                        timeout: Some(std::time::Duration::from_secs(10)),
                    })
                    .map_err(|e| e.to_string())?;
                let completion = start.elapsed().as_secs_f64() * 1e6;
                if (120..128).contains(&frame) {
                    let actual = gpu.read_target()?;
                    let diff = ImageDiff::compare(
                        &expected[(frame % 8) as usize],
                        &actual,
                        gpu.width,
                        gpu.height,
                    )?;
                    comparisons.push(serde_json::json!({"pair":pair,"indirect":indirect,"phase":frame%8,"differing_pixels":diff.differing_pixels,"max_abs_diff":diff.max_abs_diff,"first_difference":format!("{:?}",diff.first_difference)}));
                    if diff.differing_pixels != 0 {
                        pixel_failures += 1;
                    }
                    pixels_checked += 1;
                }
                if frame >= 120 {
                    records.push(serde_json::json!({"pair":pair,"frame":frame,"arm":if indirect {"indirect"} else {"expanded"},"phase":frame%8,"labels":5000,"glyphs":cache.count,"cpu_us":cpu,"completion_us":completion,"instance_rebuilds":rebuilds,"instance_upload_bytes":instance_bytes.len(),"label_upload_bytes":cache.label_bytes.len(),"descriptor_upload_bytes":0,"mask_upload_bytes":0}));
                }
            }
            eprintln!(
                "retained B3 pair={pair} indirect={indirect}: {pixels_checked} phases checked; cumulative pixel failures={pixel_failures}"
            );
        }
    }
    let path = out.join("runs/retained-b3.jsonl");
    let data = records
        .iter()
        .map(|r| r.to_string())
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    std::fs::create_dir_all(path.parent().ok_or("missing parent")?).map_err(|e| e.to_string())?;
    std::fs::write(&path, data).map_err(|e| e.to_string())?;
    crate::suite::write_json(
        &out.join("runs/retained-b3-pixels.json"),
        &serde_json::json!({"comparisons":comparisons,"failed_comparisons":pixel_failures}),
    )?;
    if pixel_failures > 0 {
        return Err(format!(
            "{pixel_failures} image comparisons failed; diagnostic timings saved in {}",
            path.display()
        ));
    }
    Ok(path.display().to_string())
}
