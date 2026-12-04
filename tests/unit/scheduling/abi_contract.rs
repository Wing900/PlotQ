//! Round-3 unified ABI contract (C, independent verification).
//!
//! `product-abi.md` section 5 fixes one 80-byte line uniform shared by the
//! solid, depth and arena paths. The failure mode it calls out is silent:
//! `depth_fs.wgsl` and `line.wgsl` must stay field-identical, because a drifted
//! declaration misreads `point_base` and every line samples the wrong point
//! range without any error.
//!
//! These cases read the declarations as text. That is deliberate: the layout is
//! a cross-language contract, so asserting it against the source catches drift
//! that a Rust-only unit test cannot see. They need no GPU and no feature flag.
//!
//! What this file does not prove: that the packed bytes match the declared
//! layout at runtime, that the dynamic offset is honoured by the driver, or
//! that a rendered frame is correct. Those need a device and are covered by the
//! GPU run, not here.

use std::path::{Path, PathBuf};

const EXPECTED_FIELDS: [&str; 11] = [
    "anchor_offset",
    "scale",
    "viewport",
    "half_width",
    "miter_limit",
    "color",
    "point_count",
    "join_mode",
    "cap_mode",
    "arc_segments",
    "point_base",
];

const EXPECTED_UNIFORM_BYTES: u64 = 80;
const EXPECTED_POINT_BASE_OFFSET: u64 = 64;
const DYNAMIC_OFFSET_ALIGNMENT: u64 = 256;

/// `src-core/plotq-core`. `GX_ENGINE_ROOT` overrides it so the same file can be
/// exercised from a scratch crate before A registers the real test target.
fn engine_root() -> PathBuf {
    match std::env::var_os("GX_ENGINE_ROOT") {
        Some(root) => PathBuf::from(root),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")),
    }
}

fn read(relative: &str) -> String {
    let path = engine_root().join(relative);
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
}

/// Field names of `struct Uniforms` in one WGSL file, in declaration order.
fn wgsl_uniform_fields(source: &str, label: &str) -> Vec<String> {
    let start = source
        .find("struct Uniforms")
        .unwrap_or_else(|| panic!("{label}: struct Uniforms not found"));
    let body = &source[start..];
    let open = body
        .find('{')
        .unwrap_or_else(|| panic!("{label}: struct Uniforms has no body"));
    let close = body
        .find("\n}")
        .unwrap_or_else(|| panic!("{label}: struct Uniforms is not closed"));
    body[open + 1..close]
        .lines()
        .filter_map(|line| {
            let code = line
                .split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(',');
            if code.is_empty() || !code.contains(':') {
                return None;
            }
            Some(code.split(':').next().unwrap_or("").trim().to_string())
        })
        .collect()
}

/// Byte width of one Rust field type as declared in `LineUniforms`.
fn rust_field_bytes(field_type: &str) -> u64 {
    let compact: String = field_type.chars().filter(|c| !c.is_whitespace()).collect();
    match compact.as_str() {
        "f32" | "u32" => 4,
        "[f32;2]" => 8,
        "[f32;4]" => 16,
        other => panic!("unexpected LineUniforms field type `{other}`; update this contract"),
    }
}

/// Field name and type pairs of `struct LineUniforms` in `encoding.rs`.
fn rust_uniform_fields(source: &str) -> Vec<(String, String)> {
    let start = source
        .find("struct LineUniforms")
        .unwrap_or_else(|| panic!("struct LineUniforms not found in encoding.rs"));
    let body = &source[start..];
    let open = body
        .find('{')
        .unwrap_or_else(|| panic!("LineUniforms has no body"));
    let close = body
        .find("\n}")
        .unwrap_or_else(|| panic!("LineUniforms is not closed"));
    body[open + 1..close]
        .lines()
        .filter_map(|line| {
            let code = line
                .split("//")
                .next()
                .unwrap_or("")
                .trim()
                .trim_end_matches(',');
            if code.is_empty() || !code.contains(':') {
                return None;
            }
            let (name, field_type) = code.split_once(':')?;
            Some((name.trim().to_string(), field_type.trim().to_string()))
        })
        .collect()
}

fn uniform_bytes_constant() -> u64 {
    let source = read("src/render/line/resources/mod.rs");
    for line in source.lines() {
        let code = line.split("//").next().unwrap_or("").trim();
        if let Some(rest) = code.strip_prefix("pub const UNIFORM_BYTES: u64 =") {
            let value = rest.trim().trim_end_matches(';').trim();
            return value
                .parse()
                .unwrap_or_else(|_| panic!("UNIFORM_BYTES is not a literal: `{value}`"));
        }
    }
    panic!("UNIFORM_BYTES not found in line/resources/mod.rs");
}

#[test]
fn uniform_size_is_eighty_bytes() {
    assert_eq!(
        uniform_bytes_constant(),
        EXPECTED_UNIFORM_BYTES,
        "the unified line uniform must stay 80 bytes"
    );
}

#[test]
fn rust_field_order_matches_the_frozen_layout() {
    let source = read("src/render/line/resources/encoding.rs");
    let fields = rust_uniform_fields(&source);
    let names: Vec<&str> = fields.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(
        names, EXPECTED_FIELDS,
        "LineUniforms field order drifted from product-abi.md section 5"
    );
}

#[test]
fn point_base_sits_at_offset_sixty_four() {
    let source = read("src/render/line/resources/encoding.rs");
    let fields = rust_uniform_fields(&source);
    let mut offset = 0_u64;
    for (name, field_type) in &fields {
        if name == "point_base" {
            assert_eq!(
                offset, EXPECTED_POINT_BASE_OFFSET,
                "point_base sits at {offset}, expected {EXPECTED_POINT_BASE_OFFSET}"
            );
            return;
        }
        offset += rust_field_bytes(field_type);
    }
    panic!("point_base not found in LineUniforms");
}

#[test]
fn declared_field_bytes_plus_padding_fill_the_uniform() {
    let source = read("src/render/line/resources/encoding.rs");
    let data: u64 = rust_uniform_fields(&source)
        .iter()
        .map(|(_, field_type)| rust_field_bytes(field_type))
        .sum();
    assert!(
        data <= EXPECTED_UNIFORM_BYTES,
        "declared fields need {data} bytes, more than the {EXPECTED_UNIFORM_BYTES}-byte uniform"
    );
    let padding = EXPECTED_UNIFORM_BYTES - data;
    assert_eq!(
        padding % 4,
        0,
        "padding of {padding} bytes is not a whole number of u32 slots"
    );
}

#[test]
fn both_shaders_declare_the_same_uniform() {
    let line = wgsl_uniform_fields(&read("src/render/line/line.wgsl"), "line.wgsl");
    let depth = wgsl_uniform_fields(&read("src/render/line/depth_fs.wgsl"), "depth_fs.wgsl");
    assert_eq!(
        line, depth,
        "line.wgsl and depth_fs.wgsl must declare field-identical Uniforms"
    );
}

#[test]
fn shader_fields_match_the_rust_layout() {
    let line = wgsl_uniform_fields(&read("src/render/line/line.wgsl"), "line.wgsl");
    let data: Vec<&str> = line
        .iter()
        .map(String::as_str)
        .filter(|name| !name.starts_with("padding"))
        .collect();
    assert_eq!(
        data, EXPECTED_FIELDS,
        "line.wgsl field order drifted from the Rust LineUniforms layout"
    );
    let padding = line.len() - data.len();
    assert_eq!(
        padding, 3,
        "expected three padding slots to reach 80 bytes, found {padding}"
    );
}

#[test]
fn shaders_index_points_through_point_base() {
    let line = read("src/render/line/line.wgsl");
    assert!(
        line.contains("points[u.point_base + index]"),
        "line.wgsl must offset point reads by point_base"
    );
    assert!(
        line.contains("run_ids[u.point_base + index]"),
        "line.wgsl must offset run id reads by point_base"
    );
}

/// The arena slot stride must be a whole number of dynamic offsets. Skipped
/// while B has not published the module; a missing module is not a pass.
#[test]
fn arena_slot_stride_is_a_whole_number_of_dynamic_offsets() {
    let arena = engine_root().join("src/render/buffer_arena");
    if !arena.is_dir() {
        eprintln!("skipped: buffer_arena is not published yet");
        return;
    }
    let mut found = Vec::new();
    for path in rust_files(&arena) {
        let source = std::fs::read_to_string(&path).unwrap_or_default();
        for line in source.lines() {
            let code = line.split("//").next().unwrap_or("").trim();
            for name in ["SLOT_BYTES", "SLOT_STRIDE", "UNIFORM_SLOT_BYTES"] {
                let Some(rest) = code
                    .split_once(&format!("{name}:"))
                    .and_then(|(_, rest)| rest.split_once('='))
                    .map(|(_, rest)| rest)
                else {
                    continue;
                };
                let value = rest.trim().trim_end_matches(';').trim();
                if let Ok(bytes) = value.parse::<u64>() {
                    found.push((name, bytes));
                }
            }
        }
    }
    if found.is_empty() {
        eprintln!("skipped: no slot stride constant in buffer_arena yet");
        return;
    }
    for (name, bytes) in found {
        assert_eq!(
            bytes % DYNAMIC_OFFSET_ALIGNMENT,
            0,
            "{name}={bytes} is not a multiple of the {DYNAMIC_OFFSET_ALIGNMENT}-byte dynamic offset"
        );
    }
}

fn rust_files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return found;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            found.extend(rust_files(&path));
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    found.sort();
    found
}
