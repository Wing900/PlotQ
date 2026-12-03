//! Pixel guards and failure recovery outside measured performance samples.
use super::{Result, Workload, scene};
use matplotlib_gx_core::render::chart::figure::{FigureFrame, FigurePrimitive};

pub fn validate(work: &mut Workload) -> Result<()> {
    let image = work.renderer.readback()?;
    let mut scene_index = 0;
    for (index, &three) in work.kinds.iter().enumerate() {
        let [x, y, w, h] = scene::clip(index, work.kinds.len(), work.overlap);
        let pixel = ((y + h / 2) * image.width + x + w / 2) as usize * 4;
        let expected = if three {
            let rgb = scene::color(scene_index);
            scene_index += 1;
            [
                rgb[0] as u8 * 255,
                rgb[1] as u8 * 255,
                rgb[2] as u8 * 255,
                255,
            ]
        } else {
            [0, 255, 0, 255]
        };
        assert_eq!(
            &image.rgba[pixel..pixel + 4],
            &expected,
            "view {index} center"
        );
    }
    if work.kinds == [true, false, true] {
        let output = format!(
            "output/mixed-axes-native/sample{}-3d-2d-3d.ppm",
            work.renderer.info().sample_count
        );
        std::fs::create_dir_all("output/mixed-axes-native")?;
        let mut bytes = format!("P6\n{} {}\n255\n", image.width, image.height).into_bytes();
        bytes.extend(
            image
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|pixel| pixel[..3].iter().copied()),
        );
        std::fs::write(output, bytes)?;
    }
    Ok(())
}

fn center(work: &mut Workload) -> Result<[u8; 4]> {
    let image = work.renderer.readback()?;
    let at = ((image.height / 2 * image.width + image.width / 2) * 4) as usize;
    Ok(image.rgba[at..at + 4].try_into()?)
}

pub fn failure_and_order(samples: u32) -> Result<()> {
    let mut work = Workload::new(&[true, true], samples, true)?;
    work.draw(true, 0.0, false, vec![])?;
    // The second camera/depth domain paints a farther blue mesh over near red.
    assert_eq!(center(&mut work)?, [0, 0, 255, 255]);
    work.items.reverse();
    work.draw(false, 0.0, false, vec![])?;
    assert_eq!(center(&mut work)?, [255, 0, 0, 255]);
    work.items.reverse();
    work.draw(false, 0.0, false, vec![])?;
    let before = work.renderer.readback()?.rgba;
    let mut invalid = scene::plane(1, -1.0, [0.0, 0.0, 1.0]);
    if let matplotlib_gx_core::render::backends::scene3d::Scene3dChange::Mesh { indices, .. } =
        &mut invalid
    {
        indices.push(u32::MAX);
    }
    assert!(
        work.draw(
            false,
            45.0,
            false,
            vec![vec![scene::plane(1, 1.0, [0.0, 1.0, 0.0])], vec![invalid]]
        )
        .is_err()
    );
    assert_eq!(
        work.renderer.readback()?.rgba,
        before,
        "failed last-view prepare changed pixels"
    );
    let (recovered, _) = work.draw(false, 0.0, false, vec![])?;
    assert!(
        recovered
            .scenes3d
            .iter()
            .all(|view| view.geometry_upload_bytes == 0)
    );
    assert_eq!(
        work.renderer.readback()?.rgba,
        before,
        "recovery changed accepted source geometry"
    );
    let mut cold = Workload::new(&[true, true], samples, true)?;
    cold.draw(true, 0.0, false, vec![])?;
    assert_eq!(
        cold.renderer.readback()?.rgba,
        before,
        "recovery differs from cold construction"
    );
    // Public single-3D API must be an exact wrapper over the same coordinator.
    let mut single = Workload::new(&[true], samples, false)?;
    single.draw(true, 0.0, false, vec![])?;
    let unified = single.renderer.readback()?.rgba;
    let receipt = single
        .renderer
        .draw_managed_scene3d(
            &mut single.scenes[0],
            matplotlib_gx_core::render::backends::scene3d::Scene3dFrame {
                camera: scene::camera(0, 0.0),
                bounds: scene::bounds(single.scene_clips[0]),
                clip: single.scene_clips[0],
                changes: vec![],
                active: scene::ACTIVE,
                labels: &single.labels,
            },
            &mut single.service,
            None,
        )?
        .expect("offscreen frame");
    assert_eq!(receipt.geometry_upload_bytes, 0);
    assert_eq!(receipt.camera_upload_bytes, 0);
    assert_eq!(
        single.renderer.readback()?.rgba,
        unified,
        "single-3D wrapper diverged"
    );
    #[cfg(feature = "hooks")]
    for failure in [
        matplotlib_gx_core::render::backends::composition::CompositionFailure::AfterView(1),
        matplotlib_gx_core::render::backends::composition::CompositionFailure::UploadPressure,
    ] {
        work.renderer.refuse_next_composition_for_probe(failure);
        let refused = work.draw(
            false,
            45.0,
            false,
            vec![vec![scene::plane(1, 1.0, [0.0, 1.0, 0.0])], vec![]],
        );
        assert!(refused.is_err(), "armed refusal did not fire: {failure:?}");
        let reason = refused.as_ref().err().expect("refusal");
        match failure {
            matplotlib_gx_core::render::backends::composition::CompositionFailure::UploadPressure => {
                assert!(matches!(reason.downcast_ref::<matplotlib_gx_core::render::RenderError>(),Some(matplotlib_gx_core::render::RenderError::FrameBusy)));
            }
            matplotlib_gx_core::render::backends::composition::CompositionFailure::AfterView(_) => {
                assert!(reason.to_string().contains("injected refusal after scene encoding"));
            }
        }
        assert_eq!(
            work.renderer.readback()?.rgba,
            before,
            "{failure:?} changed accepted pixels"
        );
        work.draw(false, 0.0, false, vec![])?;
        assert_eq!(
            work.renderer.readback()?.rgba,
            before,
            "{failure:?} recovery differs from cold"
        );
        eprintln!("sample{samples}: {failure:?} preserved pixels and recovered to cold result");
    }
    // Empty outer Figure must restore the background through the same owner.
    work.renderer.draw_figure(
        FigureFrame {
            strokes: &[],
            labels: &[],
            items: &[],
        },
        &mut work.service,
    )?;
    assert_eq!(center(&mut work)?, [255; 4]);
    // Reordering does not destroy retained scene geometry.
    let (restored, _) = work.draw(false, 0.0, false, vec![])?;
    assert!(
        restored
            .scenes3d
            .iter()
            .all(|view| view.geometry_upload_bytes == 0)
    );
    assert_eq!(work.renderer.readback()?.rgba, before);
    // A repeated native view reference must be rejected before submission.
    work.items.push(work.items[0]);
    assert!(matches!(
        work.items.last().map(|item| item.primitive),
        Some(FigurePrimitive::Scene3d(_))
    ));
    assert!(work.draw(false, 0.0, false, vec![]).is_err());
    assert_eq!(work.renderer.readback()?.rgba, before);
    eprintln!("sample{samples}: native depth/order/prepare failure/cold recovery guards passed");
    Ok(())
}
