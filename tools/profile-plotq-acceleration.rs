use plotq::*;
use plotq_core::render::FrameReadback;
use std::time::Instant;
fn app() -> App {
    App::new("bench", 1200, 800).view_world([0., 0.], 2.)
}
fn setup(ctx: &mut InitCtx<'_>, count: usize) -> Result<(ScatterId, TextId), AppError> {
    for i in -9..=9 {
        let y = f64::from(i) / 10.;
        ctx.add_line(
            [[-1.5, y], [1.5, y]],
            LineStyle::new().color(Color([210, 210, 210, 255])),
        )?;
        ctx.add_line(
            [[y, -1.], [y, 1.]],
            LineStyle::new().color(Color([210, 210, 210, 255])),
        )?;
    }
    for i in 0..20 {
        let pts: Vec<_> = (0..count)
            .map(|j| {
                let x = j as f64 / (count - 1) as f64;
                [x * 2.8 - 1.4, 0.6 * (x * 13. + i as f64 * 0.07).sin()]
            })
            .collect();
        ctx.add_line(pts, LineStyle::new().color(Color::BLUE))?;
    }
    let mut tag = None;
    for i in 0..200 {
        tag = Some(ctx.add_text(
            &format!("x{i}"),
            [(i % 20) as f64 * 0.14 - 1.4, (i / 20) as f64 * 0.18 - 0.85],
            TextStyle::default(),
        )?);
    }
    let point = ctx.add_scatter(
        [[0., 0.]],
        ScatterStyle::new()
            .size(25.)
            .color(Color([210, 30, 50, 160])),
    )?;
    ctx.set_z_index(point, 1)?;
    Ok((point, tag.unwrap()))
}
fn main() -> Result<(), AppError> {
    let mut reader = FrameReadback::default();
    let now = Instant::now();
    let gpu = GpuRuntime::new()?;
    eprintln!("device {:?}", now.elapsed());
    for i in 0..8 {
        for shared in [false, true] {
            let now = Instant::now();
            let init = |a: &mut InitCtx<'_>| a.add_line([[-1., 0.], [1., 0.]], LineStyle::new());
            let (mut c, _) = if shared {
                app().offscreen_with(&gpu, init)?
            } else {
                app().offscreen(init)?
            };
            let init_ms = now.elapsed().as_nanos();
            c.render()?;
            reader.read(c.probe()).unwrap();
            println!(
                "init{shared},0,{i},{},{init_ms},0",
                now.elapsed().as_nanos()
            );
            if i == 0 {
                eprintln!("{:?}", c.probe().info());
            }
        }
    }
    let (mut a, (pa, ta)) = app().offscreen_with(&gpu, |ctx| setup(ctx, 1000))?;
    let (mut b, (pb, tb)) = app().offscreen_with(&gpu, |ctx| setup(ctx, 1000))?;
    b.update(0., |x| {
        x.cache_background(Some(0));
        Ok(())
    })?;
    for i in 0..9 {
        let mut pixels = vec![];
        for (c, p, t) in [(&mut a, pa, ta), (&mut b, pb, tb)] {
            c.update(0., |x| {
                match i {
                    2 => x.set_text(t, "change")?,
                    4 => x.set_view([0.1, 0.], 2.)?,
                    6 => x.set_z_index(p, 0)?,
                    8 => x.set_z_index(p, 1)?,
                    _ => {}
                }
                if i != 7 {
                    x.set_scatter(p, &[[i as f64 * 0.02, 0.]])?;
                }
                Ok(())
            })?;
            c.render()?;
            pixels.push(reader.read(c.probe()).unwrap().to_vec());
        }
        assert_eq!(
            pixels[0]
                .iter()
                .zip(&pixels[1])
                .filter(|(u, v)| u != v)
                .count(),
            0,
            "frame {i}"
        );
    }
    eprintln!("9 matching frames");
    for count in [1000, 20000] {
        for round in 0..3 {
            for cache in [round % 2 == 1, round % 2 == 0] {
                let (mut c, (p, _)) = app().offscreen_with(&gpu, |ctx| setup(ctx, count))?;
                c.update(0., |x| {
                    x.cache_background(cache.then_some(0));
                    Ok(())
                })?;
                for i in 0..70 {
                    let now = Instant::now();
                    c.update(0.016, |x| x.set_scatter(p, &[[i as f64 / 70. - 0.5, 0.]]))?;
                    c.render()?;
                    reader.read(c.probe()).unwrap();
                    println!(
                        "cache{count}_{cache},{round},{i},{},0,0",
                        now.elapsed().as_nanos()
                    );
                }
            }
        }
    }
    for noise in [0.04, 0.] {
        let data: Vec<Vec<_>> = (0..2)
            .map(|k| {
                (0..100000)
                    .map(|i| {
                        let x = i as f64 / 99999.;
                        [
                            2.8 * x - 1.4,
                            0.6 * (31. * x + k as f64 * 0.1).sin()
                                + noise * (i as f64 * 2.17).sin(),
                        ]
                    })
                    .collect()
            })
            .collect();
        let mut edits = data[0].clone();
        edits[49000..50000].copy_from_slice(&data[1][49000..50000]);
        let mut moved = data[0].clone();
        for p in &mut moved {
            p[1] += 0.01;
        }
        let mut reference = None;
        for round in 0..3 {
            let mut names = [
                "exact",
                "preview",
                "fullEdit",
                "range",
                "fullMove",
                "transform",
            ];
            if round == 1 {
                names.reverse();
            }
            for name in names {
                let (mut c, id) = app().offscreen_with(&gpu, |x| {
                    let id = x.add_line(&data[0], LineStyle::new().width(1.5))?;
                    x.set_line_preview(id, name == "preview")?;
                    Ok(id)
                })?;
                for i in 0..70 {
                    let k = i % 2;
                    let now = Instant::now();
                    c.update(0.016, |x| match name {
                        "fullEdit" => x.set_line(id, if k == 0 { &data[0] } else { &edits }),
                        "range" => x.set_line_range(id, 49000, &data[k][49000..50000]),
                        "fullMove" => x.set_line(id, if k == 0 { &data[0] } else { &moved }),
                        "transform" => x.set_line_transform(id, [1.; 2], [0., 0.01 * k as f64]),
                        _ => x.set_line(id, &data[k]),
                    })?;
                    let u = now.elapsed().as_nanos();
                    c.render()?;
                    let pixels = reader.read(c.probe()).unwrap();
                    let end = now.elapsed().as_nanos();
                    if round == 0 && i == 69 {
                        if name == "fullEdit" {
                            reference = Some(pixels.to_vec());
                        }
                        if name == "range" {
                            assert_eq!(Some(pixels), reference.as_deref(), "range mismatch");
                        }
                    }
                    println!(
                        "{noise}_{name},{round},{i},{end},{u},{}",
                        c.probe().last_line_stats().unwrap().point_upload_bytes
                    );
                }
            }
        }
    }
    Ok(())
}
