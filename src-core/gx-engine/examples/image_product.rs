//! Explicit product probe for the image primitive.
//!
//! Renders frozen fixtures through the real product entry, which is
//! `OffscreenRenderer` driving a `SceneFrame`, and writes one PNG per fixture
//! plus a JSON manifest of the inputs, so an independent Agg oracle can be
//! compared against the same numbers. This program is never invoked by
//! compile checks.
//!
//! Usage:
//!     cargo run --release --example image_product -- --output <dir>

use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageDraw, ImageScene, ImageStyle, InterpMode, LutSpec, Origin,
};
use matplotlib_gx_core::render::{OffscreenRenderer, RendererConfig, SceneFrame, SceneItem};
use matplotlib_gx_core::solve::LinearTransform;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const WIDTH: u32 = 128;
const HEIGHT: u32 = 128;

/// The frozen 8-bin ramp the Agg oracle also builds.
fn ramp_lut(bins: u32) -> LutSpec {
    let mut data = Vec::with_capacity((bins as usize + 3) * 4);
    for i in 0..bins {
        let v = ((i * 255) / (bins - 1).max(1)) as u8;
        data.extend_from_slice(&[v, 0, 255 - v, 255]);
    }
    data.extend_from_slice(&[10, 20, 30, 40]);
    data.extend_from_slice(&[50, 60, 70, 80]);
    data.extend_from_slice(&[200, 210, 220, 0]);
    LutSpec::from_packed(bins, data).unwrap_or_else(|| panic!("ramp lut"))
}

fn style(origin: Origin) -> ImageStyle {
    ImageStyle {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        interp: InterpMode::Nearest,
        origin,
        lut: ramp_lut(8),
    }
}

/// Bit-faithful port of the oracle's `field`: an LCG plus two NaN plants.
fn field(rows: u32, cols: u32, seed: u64) -> Vec<f32> {
    const MASK: u64 = u64::MAX;
    let mut state = seed | 1;
    let mut values = Vec::with_capacity((rows * cols) as usize);
    for r in 0..rows {
        for c in 0..cols {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407)
                & MASK;
            let u = (state >> 33) as f64 / ((1u64 << 31) - 1) as f64;
            let v =
                c as f64 / (cols.max(2) - 1) as f64 * 0.75 + r as f64 / (rows.max(2) - 1) as f64;
            values.push((u * 0.25 + v * 0.75).clamp(0.0, 1.2) as f32);
        }
    }
    if rows > 4 && cols > 4 {
        let (cr, cc) = (rows / 2, cols / 2);
        values[(cr * cols + cc) as usize] = f32::NAN;
        if cc + 1 < cols {
            values[(cr * cols + cc + 1) as usize] = f32::NAN;
        }
    }
    values
}

fn transform() -> Result<LinearTransform, Box<dyn std::error::Error>> {
    Ok(LinearTransform::new(
        [0.0, WIDTH as f64],
        [0.0, HEIGHT as f64],
        [WIDTH as f64, HEIGHT as f64],
    )?)
}

struct Fixture {
    name: &'static str,
    dims: (u32, u32),
    data: ImageData,
    style: ImageStyle,
    extent: [f64; 4],
}

fn fixtures() -> Vec<Fixture> {
    let mut out = Vec::new();
    // Nearest magnification 4x2, both origins.
    for (name, origin) in [
        ("nearest_upper_8x16", Origin::Upper),
        ("nearest_lower_8x16", Origin::Lower),
    ] {
        out.push(Fixture {
            name,
            dims: (8, 16),
            data: ImageData::Scalar(field(8, 16, 7)),
            style: style(origin),
            extent: [0.0, 128.0, 0.0, 128.0],
        });
    }
    // One row of 16 distinct columns: isolates the horizontal mapping.
    let mut row = Vec::with_capacity(16);
    for c in 0..16 {
        row.push(c as f32 / 15.0);
    }
    out.push(Fixture {
        name: "row1x16_upper",
        dims: (1, 16),
        data: ImageData::Scalar(row),
        style: style(Origin::Upper),
        extent: [0.0, 128.0, 0.0, 128.0],
    });
    // One row at Lower origin: a vertical flip is invisible, so this isolates
    // the origin branch from the row mapping.
    let mut row_lower = Vec::with_capacity(16);
    for c in 0..16 {
        row_lower.push(c as f32 / 15.0);
    }
    out.push(Fixture {
        name: "row1x16_lower",
        dims: (1, 16),
        data: ImageData::Scalar(row_lower),
        style: style(Origin::Lower),
        extent: [0.0, 128.0, 0.0, 128.0],
    });
    // Same geometry with no NaN plants, so sentinel handling cannot mask a
    // sampling error.
    let mut clean = field(8, 16, 7);
    for v in clean.iter_mut() {
        if v.is_nan() {
            *v = 0.5;
        }
    }
    out.push(Fixture {
        name: "nearest_upper_8x16_clean",
        dims: (8, 16),
        data: ImageData::Scalar(clean),
        style: style(Origin::Upper),
        extent: [0.0, 128.0, 0.0, 128.0],
    });
    // Non-square source, non-integer scale.
    out.push(Fixture {
        name: "nearest_13x29_upper",
        dims: (13, 29),
        data: ImageData::Scalar(field(13, 29, 11)),
        style: style(Origin::Upper),
        extent: [0.0, 128.0, 0.0, 128.0],
    });
    // Reversed extent: right-to-left and top-to-bottom.
    out.push(Fixture {
        name: "reversed_extent_8x16",
        dims: (8, 16),
        data: ImageData::Scalar(field(8, 16, 7)),
        style: style(Origin::Upper),
        extent: [128.0, 0.0, 128.0, 0.0],
    });
    // Local quad: the image occupies only the lower-left quarter.
    out.push(Fixture {
        name: "local_quad_8x16",
        dims: (8, 16),
        data: ImageData::Scalar(field(8, 16, 7)),
        style: style(Origin::Upper),
        extent: [0.0, 64.0, 0.0, 64.0],
    });
    // RGBA8 with a translucent column, uploaded verbatim.
    let mut rgba = vec![0u8; 8 * 16 * 4];
    for r in 0..8u32 {
        for c in 0..16u32 {
            let i = ((r * 16 + c) * 4) as usize;
            let alpha = if c < 4 { 128u16 } else { 255 };
            let (cr, cg, cb) = ((c * 16) as u16, (r * 32) as u16, 200u16);
            rgba[i] = ((cr as u32 * alpha as u32) / 255) as u8;
            rgba[i + 1] = ((cg as u32 * alpha as u32) / 255) as u8;
            rgba[i + 2] = ((cb as u32 * alpha as u32) / 255) as u8;
            rgba[i + 3] = alpha as u8;
        }
    }
    out.push(Fixture {
        name: "rgba8_translucent_column",
        dims: (8, 16),
        data: ImageData::Rgba8(rgba),
        style: style(Origin::Upper),
        extent: [0.0, 128.0, 0.0, 128.0],
    });
    out
}

fn write_png(path: &Path, rgba: &[u8], width: u32, height: u32) -> std::io::Result<()> {
    let mut raw = Vec::with_capacity(rgba.len() + height as usize);
    for y in 0..height as usize {
        raw.push(0);
        let start = y * width as usize * 4;
        raw.extend_from_slice(&rgba[start..start + width as usize * 4]);
    }
    let z = flate(&raw);
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out)
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, slot) in table.iter_mut().enumerate() {
        let mut c = i as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
        }
        *slot = c;
    }
    let mut crc = 0xffff_ffffu32;
    for &b in bytes {
        crc = table[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    crc ^ 0xffff_ffff
}

/// Stored (uncompressed) deflate blocks, so the driver needs no dependency.
fn flate(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    let mut offset = 0;
    while offset < data.len() {
        let len = (data.len() - offset).min(65535);
        let last = if offset + len == data.len() { 1 } else { 0 };
        out.push(last);
        out.extend_from_slice(&(len as u16).to_le_bytes());
        out.extend_from_slice(&(!(len as u16)).to_le_bytes());
        out.extend_from_slice(&data[offset..offset + len]);
        offset += len;
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + byte as u32) % 65521;
        b = (b + a) % 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|v| v == flag)
            .and_then(|i| args.get(i + 1))
    };
    let output =
        PathBuf::from(value("--output").map_or("output/image-integration/pixels", String::as_str));
    std::fs::create_dir_all(&output)?;

    let lock_path = PathBuf::from("tmp/primitive-spikes/gpu.lock");
    let deadline = Instant::now() + Duration::from_secs(1200);
    let mut notified = false;
    let mut lock = loop {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(file) => break file,
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists
                    && Instant::now() < deadline =>
            {
                if !notified {
                    eprintln!("waiting for shared GPU lock; no owner is interrupted");
                    notified = true;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            Err(error) => return Err(error.into()),
        }
    };
    writeln!(
        lock,
        "task=image-product-pixels pid={} utc_unix={}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs()
    )?;
    lock.flush()?;
    let _guard = GpuLock {
        path: lock_path,
        file: Some(lock),
    };

    if args.iter().any(|a| a == "--dump-field") {
        let f = field(8, 16, 7);
        let text: Vec<String> = f
            .iter()
            .map(|v| {
                if v.is_nan() {
                    "nan".to_string()
                } else {
                    format!("{v:.12}")
                }
            })
            .collect();
        std::fs::write(
            "output/image-integration/pixels/field_8x16.txt",
            text.join(
                "
",
            ),
        )?;
        return Ok(());
    }
    let mut renderer = OffscreenRenderer::new(RendererConfig::new(WIDTH, HEIGHT, [255; 4]))?;
    let view = transform()?;
    let mut manifest = Vec::new();
    let only = value("--only").map(|s| s.to_string());
    for fixture in fixtures() {
        if let Some(ref want) = only
            && fixture.name != want.as_str()
        {
            continue;
        }
        let mut scene = ImageScene::new();
        let id = scene.insert(fixture.dims, fixture.data.clone(), fixture.style.clone())?;
        let handles = [id];
        let draws = [ImageDraw::new(fixture.extent)];
        let order = [SceneItem::Image(0)];
        let mut frame = SceneFrame::new(view, &order);
        frame.images = &scene;
        frame.image_order = &handles;
        frame.image_draws = &draws;
        if let ImageData::Scalar(_) = &fixture.data
            && let Ok(params) = matplotlib_gx_core::render::primitives::image::build_params(
                &matplotlib_gx_core::render::primitives::image::ImageRequest {
                    dims: fixture.dims,
                    extent: fixture.extent,
                    origin: fixture.style.origin,
                    interp: fixture.style.interp,
                    path: fixture.data.path(),
                    vmin: fixture.style.vmin,
                    vmax: fixture.style.vmax,
                    clip: fixture.style.clip,
                    lut: fixture.style.lut.clone(),
                },
                [-1.0, -1.0, 1.0, 1.0],
                1.0,
                0.5,
            )
        {
            println!(
                "PARAMS {} origin={:?} data_scale={:?} bins_mode={:?}",
                fixture.name, fixture.style.origin, params.data_scale, params.bins_mode
            );
        }
        let report = renderer.draw_scene_depth(frame)?;
        let image = renderer.readback_depth()?;
        let png = output.join(format!("{}.png", fixture.name));
        write_png(&png, &image.rgba, WIDTH, HEIGHT)?;
        if let ImageData::Scalar(values) = &fixture.data {
            let text: Vec<String> = values
                .iter()
                .map(|v| {
                    if v.is_nan() {
                        "nan".to_string()
                    } else {
                        format!("{v:.12}")
                    }
                })
                .collect();
            std::fs::write(
                output.join(format!("{}.txt", fixture.name)),
                text.join(
                    "
",
                ),
            )?;
        }
        manifest.push(format!(
            r#"{{"name":"{}","dims":[{},{}],"extent":[{},{},{},{}],"origin":"{:?}","interp":"{:?}","draws":{},"textures_created":{},"matrix_bytes":{},"lut_bytes":{},"params_bytes":{}}}"#,
            fixture.name,
            fixture.dims.0,
            fixture.dims.1,
            fixture.extent[0],
            fixture.extent[1],
            fixture.extent[2],
            fixture.extent[3],
            fixture.style.origin,
            fixture.style.interp,
            report.image.draws,
            report.image.textures_created,
            report.image.matrix_bytes,
            report.image.lut_bytes,
            report.image.params_bytes,
        ));
        println!("{} -> {}", fixture.name, png.display());
    }
    std::fs::write(
        output.join("manifest.json"),
        format!("[\n{}\n]\n", manifest.join(",\n")),
    )?;
    Ok(())
}

struct GpuLock {
    path: PathBuf,
    file: Option<std::fs::File>,
}

impl Drop for GpuLock {
    fn drop(&mut self) {
        self.file.take();
        let _ = std::fs::remove_file(&self.path);
    }
}
