use matplotlib_gx_core::render::{Scatter3dPoint, SurfaceRenderer};
use std::{io::Read, path::Path};

const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_POINTS: usize = 100_000;

fn parse(text: &str) -> Result<Vec<Scatter3dPoint>, String> {
    let mut points = Vec::new();
    for (line, row) in text.lines().enumerate() {
        if row.trim().is_empty() {
            continue;
        }
        let invalid = || format!("line {}: expected three finite x,y,z values", line + 1);
        let mut columns = row.split(',');
        let mut xyz = [0.; 3];
        for value in &mut xyz {
            *value = columns
                .next()
                .ok_or_else(invalid)?
                .trim()
                .parse::<f64>()
                .map_err(|_| invalid())?;
        }
        if columns.next().is_some() || xyz.iter().any(|v| !v.is_finite()) {
            return Err(invalid());
        }
        if points.len() == MAX_POINTS {
            return Err(format!("maximum {MAX_POINTS} points"));
        }
        points.push(Scatter3dPoint {
            xyz,
            rgba: [1., 0.90, 0.55, 1.],
        });
    }
    if points.is_empty() {
        return Err("no points in input".into());
    }
    Ok(points)
}

pub(super) fn install(gx: &mut SurfaceRenderer<'_>, path: &Path) -> Result<usize, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("input exceeds 16 MiB".into());
    }
    let points = parse(std::str::from_utf8(&bytes).map_err(|e| e.to_string())?)?;
    gx.set_scatter3d(&points, 6.).map_err(|e| e.to_string())?;
    Ok(points.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accepts_xyz_and_rejects_malformed_rows() {
        assert_eq!(parse("0,1,-2\r\n3,4,5\n").unwrap()[0].xyz, [0., 1., -2.]);
        for bad in ["", "1,2", "NaN,0,0", "0,0,inf", "1,2,3,4"] {
            assert!(parse(bad).is_err(), "{bad:?}");
        }
    }
}
