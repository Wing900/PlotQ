//! P2 diagnostic: ttf-parser advance metrics vs official Agg/FreeType metrics.
//!
//! This measures one locked TTF at one size/DPI. It does not shape, hint, lay
//! out paragraphs or implement a font engine for the product.

use std::error::Error;
use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};
use ttf_parser::Face;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const TEXTS: [&str; 5] = ["Hello", "AV", "The quick", "gyp", "MW"];
const SIZE_POINTS: f64 = 12.0;
const DPI: f64 = 100.0;

fn main() -> Result<()> {
    let mut arguments = std::env::args_os().skip(1);
    let font_argument = arguments
        .next()
        .ok_or("usage: gx-text-metrics <font.ttf> <run-dir>")?;
    let run_argument = arguments.next().ok_or("missing run directory")?;
    let font_path = Path::new(&font_argument);
    let run = Path::new(&run_argument);
    if arguments.next().is_some() {
        return Err("unexpected extra arguments".into());
    }
    let data = fs::read(font_path)?;
    let face = Face::parse(&data, 0)?;
    let units_per_em = f64::from(face.units_per_em());
    let size_px = SIZE_POINTS / 72.0 * DPI;
    let scale = size_px / units_per_em;
    let mut measured = Vec::new();
    for text in TEXTS {
        let mut advance_units = 0_u32;
        let mut missing = 0_usize;
        for ch in text.chars() {
            match face.glyph_index(ch) {
                Some(glyph) => {
                    advance_units += u32::from(
                        face.glyph_hor_advance(glyph)
                            .ok_or("font has no horizontal advance")?,
                    );
                }
                None => missing += 1,
            }
        }
        measured.push(serde_json::json!({
            "text": text,
            "advance_units": advance_units,
            "width_px": f64::from(advance_units) * scale,
            "missing_glyphs": missing,
        }));
    }
    let official: serde_json::Value =
        serde_json::from_slice(&fs::read(run.join("official.json"))?)?;
    let mut comparisons = Vec::new();
    for entry in &measured {
        let text = entry["text"].as_str().ok_or("invalid text")?;
        let width = entry["width_px"].as_f64().ok_or("invalid width")?;
        let agg = official["texts"][text]["agg"]["width_px"]
            .as_f64()
            .ok_or("official agg width missing")?;
        let unhinted = official["texts"][text]["ft2font"]["no_hinting"]["width_px"]
            .as_f64()
            .ok_or("official unhinted width missing")?;
        let hinted = official["texts"][text]["ft2font"]["force_autohint"]["width_px"]
            .as_f64()
            .ok_or("official hinted width missing")?;
        comparisons.push(serde_json::json!({
            "text": text,
            "ttf_parser_width_px": width,
            "agg_width_px": agg,
            "agg_minus_ttf_parser_px": agg - width,
            "ft2font_no_hinting_width_px": unhinted,
            "no_hinting_minus_ttf_parser_px": unhinted - width,
            "ft2font_force_autohint_width_px": hinted,
            "force_autohint_minus_ttf_parser_px": hinted - width,
        }));
    }
    let payload = serde_json::json!({
        "schema_version": 1,
        "status": "DIAGNOSTIC_ONLY",
        "dependency": "ttf-parser 0.25.1 (MIT OR Apache-2.0), https://docs.rs/ttf-parser/0.25.1/",
        "font": {
            "path": font_path, "sha256": format!("{:x}", Sha256::digest(&data)),
            "units_per_em": units_per_em,
            "ascender_units": face.ascender(), "descender_units": face.descender(),
            "ascender_px": f64::from(face.ascender()) * scale,
            "descender_px": f64::from(face.descender()) * scale,
        },
        "protocol": {
            "size_points": SIZE_POINTS, "dpi": DPI, "size_px": size_px,
            "width": "sum of glyph_hor_advance * size_px / units_per_em; no kerning; no hinting",
            "official": "RendererAgg.get_text_width_height_descent + FT2Font.set_text flags"
        },
        "measured": measured,
        "comparison": comparisons,
        "limitations": [
            "one font, one size, five short strings; no shaping, bidi, fallback or glyph raster",
            "advance-only width cannot prove glyph bounds, baseline placement or hinting equivalence",
            "official uses FreeType 2.14.3; ttf-parser is a pure parser with unhinted advances"
        ],
        "not_run": ["glyph rasterization comparison", "hinting equivalence", "paragraph layout", "Mathtext"]
    });
    fs::write(
        run.join("comparison.json"),
        serde_json::to_vec_pretty(&payload)?,
    )?;
    for row in &comparisons {
        println!(
            "{:<10} ttf={:.4} agg={:.4} d_agg={:+.4} d_nohint={:+.4} d_autohint={:+.4}",
            row["text"].as_str().unwrap_or("?"),
            row["ttf_parser_width_px"].as_f64().unwrap_or(f64::NAN),
            row["agg_width_px"].as_f64().unwrap_or(f64::NAN),
            row["agg_minus_ttf_parser_px"].as_f64().unwrap_or(f64::NAN),
            row["no_hinting_minus_ttf_parser_px"]
                .as_f64()
                .unwrap_or(f64::NAN),
            row["force_autohint_minus_ttf_parser_px"]
                .as_f64()
                .unwrap_or(f64::NAN),
        );
    }
    Ok(())
}
