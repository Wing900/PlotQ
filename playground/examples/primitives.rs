//! Retained path, rectangle and 3D objects. Run explicitly to open the window.
use plotq::*;

fn main() -> Result<(), AppError> {
    App::new("PlotQ primitives", 960, 720).run(
        |ctx| {
            ctx.set_camera3d(Camera3dRequest {
                limits: [[-2., 2.]; 3],
                box_aspect: [1.; 3],
                zoom: 1.,
                elev_deg: 25.,
                azim_deg: -60.,
                roll_deg: 0.,
                distance: 10.,
                projection: Projection3d::Orthographic,
            })?;
            let rect = ctx.add_rect(
                [[16., 16.], [944., 70.]],
                FillStyle {
                    color: Color::rgba(235, 240, 250, 255),
                },
            )?;
            ctx.set_space(rect, Space::Screen)?;
            let mesh = ctx.add_mesh3d(
                [[-1., -1., 0.], [1., -1., 0.], [0., 1., 0.]],
                &[0, 1, 2],
                FillStyle {
                    color: Color::rgba(150, 200, 190, 255),
                },
            )?;
            let line = ctx.add_line3d(
                [[-1., 0., -1.], [0., 0., 1.], [1., 0., -1.]],
                LineStyle::new().width(3.).color(Color::BLUE),
            )?;
            let points = ctx.add_scatter3d(
                [[0., 0., 1.]],
                ScatterStyle::new().size(12.).color(Color::RED),
            )?;
            let path = ctx.add_path(
                [
                    PathCommand::MoveTo([30., 50.]),
                    PathCommand::CubicTo {
                        control1: [100., 5.],
                        control2: [170., 90.],
                        to: [240., 35.],
                    },
                ],
                LineStyle::new().width(3.).color(Color::BLUE),
            )?;
            ctx.set_space(path, Space::Screen)?;
            Ok((line, points, mesh, 0., false))
        },
        |(line, points, mesh, time, cleared), ctx| {
            if *cleared {
                return Ok(());
            }
            if ctx.key_down(KeyCode::KeyC) {
                ctx.clear()?;
                *cleared = true;
                return Ok(());
            }
            *time += f64::from(ctx.dt());
            let tip = [0., 0., time.cos()];
            ctx.set_line3d(*line, &[[-1., 0., -1.], tip, [1., 0., -1.]])?;
            ctx.set_scatter3d(*points, &[tip])?;
            if ctx.key_down(KeyCode::KeyD) {
                ctx.set_visible(*mesh, false)?;
            }
            Ok(())
        },
    )
}
