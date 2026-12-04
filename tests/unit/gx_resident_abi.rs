//! Resident text ABI contract.
//!
//! The resident path has three cross-language structs: `Instance`, `Label` and
//! `Params`. A drifted field order misreads every glyph without raising an error,
//! so the layout is asserted against the shader source the same way the line
//! uniform is.
//!
//! These cases read declarations as text and need no GPU. What they do not prove:
//! that the packed bytes match at runtime, that the pipeline validates, or that a
//! frame is correct. Those need a device.

use std::path::PathBuf;

fn engine_root() -> PathBuf {
    match std::env::var_os("GX_ENGINE_ROOT") {
        Some(root) => PathBuf::from(root),
        None => PathBuf::from(env!("CARGO_MANIFEST_DIR")),
    }
}

fn shader() -> String {
    let path = engine_root()
        .join("src/render/primitives/text/resident/resident.wgsl");
    std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
        .replace("\r\n", "\n")
}

/// Field names of `struct <name>` in declaration order.
fn wgsl_fields(source: &str, name: &str) -> Vec<String> {
    let marker = format!("struct {name}");
    let start = source
        .find(&marker)
        .unwrap_or_else(|| panic!("struct {name} not found"));
    let body = &source[start..];
    let open = body.find('{').expect("struct body");
    let close = body.find("\n}").expect("struct close");
    body[open + 1..close]
        .lines()
        .filter_map(|line| {
            let code = line.split("//").next().unwrap_or("").trim().trim_end_matches(',');
            if code.is_empty() || !code.contains(':') {
                return None;
            }
            Some(code.split(':').next().unwrap_or("").trim().to_string())
        })
        .collect()
}

/// WGSL byte size of one scalar or vector type.
fn wgsl_bytes(field_type: &str) -> u64 {
    let compact: String = field_type.chars().filter(|c| !c.is_whitespace()).collect();
    match compact.as_str() {
        "f32" | "u32" | "i32" => 4,
        "vec2<f32>" | "vec2<u32>" | "vec2<i32>" => 8,
        "vec4<f32>" => 16,
        other => panic!("unexpected WGSL type `{other}`; update this contract"),
    }
}

fn struct_bytes(source: &str, name: &str) -> u64 {
    let marker = format!("struct {name}");
    let start = source.find(&marker).expect("struct");
    let body = &source[start..];
    let open = body.find('{').expect("body");
    let close = body.find("\n}").expect("close");
    body[open + 1..close]
        .lines()
        .filter_map(|line| {
            let code = line.split("//").next().unwrap_or("").trim().trim_end_matches(',');
            if code.is_empty() || !code.contains(':') {
                return None;
            }
            let ty = code.split(':').nth(1).unwrap_or("").trim();
            Some(wgsl_bytes(ty))
        })
        .sum()
}

#[test]
fn instance_layout_matches_the_rust_struct() {
    // `GlyphInstance` is #[repr(C)] with local, size, uv, label, _pad.
    assert_eq!(
        wgsl_fields(&shader(), "Instance"),
        vec!["local", "descriptor", "label"],
        "Instance field order drifted from GlyphInstance"
    );
    assert_eq!(
        struct_bytes(&shader(), "Instance"),
        16,
        "Instance must stay 16 bytes (INSTANCE_BYTES)"
    );
}

#[test]
fn label_layout_matches_the_rust_struct() {
    assert_eq!(
        wgsl_fields(&shader(), "Label"),
        vec!["origin", "sin_cos", "color", "visible", "_pad0", "_pad1", "clip"],
        "Label field order drifted from LabelUniformGpu"
    );
    assert_eq!(
        struct_bytes(&shader(), "Label"),
        48,
        "Label must stay 48 bytes (LABEL_UNIFORM_BYTES)"
    );
}

#[test]
fn params_is_sixteen_bytes() {
    assert_eq!(wgsl_fields(&shader(), "Params"), vec!["size", "_pad"]);
    assert_eq!(struct_bytes(&shader(), "Params"), 16);
}

/// Draw order is an indirect table, so the vertex stage takes no vertex buffer
/// and reads the instance through `instances[draw_order[instance_index]]`.
/// A regression to per-vertex attributes would make overlap depend on chunk
/// addresses again, which is exactly the R4 defect.
#[test]
fn instances_are_reached_through_the_draw_order_table() {
    let source = shader();
    assert!(
        source.contains("@builtin(instance_index) instance_index: u32"),
        "the vertex stage must address instances by draw index"
    );
    assert!(
        source.contains("let instance = instances[draw_order[instance_index]];"),
        "instance `i` must sample `instances[draw_order[i]]`"
    );
    assert!(
        !source.contains("@location(0) local:"),
        "instances must not come back as a vertex buffer"
    );
    assert!(
        source.contains("var local = instance.local;"),
        "the shader must read the quad from the indirect instance"
    );
}

#[test]
fn draw_order_and_instances_are_storage_bindings() {
    let source = shader();
    assert!(
        source.contains("@group(3) @binding(0)
var<storage, read> instances: array<Instance>"),
        "instances are a read-only storage binding at group 3"
    );
    assert!(
        source.contains("@group(3) @binding(1)
var<storage, read> draw_order: array<u32>"),
        "the draw order shares group 3 with the instances (the device caps bind groups at 4)"
    );
}

#[test]
fn bind_groups_match_the_layout_functions() {
    let source = shader();
    assert!(source.contains("@group(0) @binding(0)\nvar mask_texture: texture_2d<f32>"));
    assert!(source.contains("@group(0) @binding(1)\nvar mask_sampler: sampler"));
    assert!(source.contains("@group(1) @binding(0)\nvar<storage, read> labels: array<Label>"));
    assert!(source.contains("@group(2) @binding(0)\nvar<uniform> params: Params"));
}

#[test]
fn mask_is_sampled_as_single_channel() {
    let source = shader();
    assert!(
        source.contains("textureLoad(mask_texture, vec2<i32>(in.bitmap.xy) + pixel, 0).x"),
        "the R8 mask must load its single channel at the glyph's atlas pixel"
    );
    assert!(
        source.contains("all(pixel >= vec2<i32>(0))")
            && source.contains("all(pixel < vec2<i32>(in.bitmap.zw))"),
        "glyph-local bounds must prevent reads from neighboring atlas allocations"
    );
}

#[test]
fn blend_writes_straight_colour_and_scaled_alpha() {
    let source = shader();
    assert!(
        source.contains("vec4<f32>(in.color.rgb, in.color.a * mask)"),
        "the fragment stage must write straight rgb and alpha * mask, \
         which the fixed ALPHA_BLENDING premultiplies on write"
    );
}

#[test]
fn clip_is_evaluated_in_screen_space() {
    let source = shader();
    assert!(
        source.contains("in.world.x < in.clip.x"),
        "clip must be tested against interpolated world position, \
         so an integer move never re-clips on the CPU"
    );
}

#[test]
fn instance_quads_use_a_triangle_strip() {
    let source = shader();
    assert!(
        source.contains("f32(vertex_index & 1u)") && source.contains("f32((vertex_index >> 1u) & 1u)"),
        "four corners must come from the vertex index as a strip"
    );
}

#[test]
fn uv_is_glyph_local_and_bitmap_carries_atlas_bounds() {
    let source = shader();
    assert!(
        source.contains("out.uv = corner * size;"),
        "UV must interpolate glyph-local pixel coordinates"
    );
    assert!(
        source.contains("out.bitmap = vec4<u32>(descriptor.atlas_xy, descriptor.size);")
            && source.contains("@location(5) @interpolate(flat) bitmap: vec4<u32>"),
        "atlas origin and bitmap size must reach the fragment stage without interpolation"
    );
}

#[test]
fn local_quad_grows_downward_from_the_top_left() {
    let source = shader();
    assert!(
        source.contains("-size.y * corner.y"),
        "PlotQ +Y is up, so the bitmap's other corner is below its top-left"
    );
}

#[test]
fn descriptor_layout_is_a_versioned_complete_variant() {
    assert_eq!(wgsl_fields(&shader(),"GlyphDescriptor"),vec!["atlas_xy","size","bearing","generation","axis"]);
    assert_eq!(struct_bytes(&shader(),"GlyphDescriptor"),32);
    assert!(shader().contains("descriptor.generation == (instance.descriptor >> 16u)"));
}
