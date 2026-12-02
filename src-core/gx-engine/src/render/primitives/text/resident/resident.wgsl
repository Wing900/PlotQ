//! Resident text shader: per-label transform plus per-glyph instances.
//!
//! One draw covers every label. Clip is evaluated in screen space, so an integer
//! move only changes the label origin and never the glyph geometry.
//!
//! GX display space is bottom-left origin with `+Y` up; clip rectangles arrive in
//! the same space. The instance stores the bitmap's top-left corner, so the
//! quad's lower edge is `local.y - size.y`.

struct Label {
    origin: vec2<f32>,
    sin_cos: vec2<f32>,
    color: u32,
    visible: u32,
    _pad0: u32,
    _pad1: u32,
    clip: vec4<f32>,
};

struct Instance {
    local: vec2<f32>,
    descriptor: u32,
    label: u32,
};

struct GlyphDescriptor {
    atlas_xy: vec2<u32>,
    size: vec2<u32>,
    bearing: vec2<i32>,
    generation: u32,
    axis: u32,
};

struct Params {
    size: vec2<f32>,
    _pad: vec2<f32>,
};

@group(0) @binding(0)
var mask_texture: texture_2d<f32>;

@group(0) @binding(1)
var mask_sampler: sampler;

@group(1) @binding(0)
var<storage, read> labels: array<Label>;

@group(2) @binding(0)
var<uniform> params: Params;

// Instances and their draw order share one group: the device advertises four
// bind groups, and group 3 is the last one available.
@group(3) @binding(0)
var<storage, read> instances: array<Instance>;

@group(3) @binding(1)
var<storage, read> draw_order: array<u32>;

@group(3) @binding(2)
var<storage, read> descriptors: array<GlyphDescriptor>;

// cosmic-text 0.19: preserve negative-coordinate comparisons and integer carry.
fn physical_bin(pos:f32)->vec2<i32> {
    let integral=i32(pos);
    let part=pos-f32(integral);
    if (bitcast<u32>(pos)&0x80000000u)!=0u {
        if part > -0.125 { return vec2<i32>(integral,0); }
        if part > -0.375 { return vec2<i32>(integral-1,3); }
        if part > -0.625 { return vec2<i32>(integral-1,2); }
        if part > -0.875 { return vec2<i32>(integral-1,1); }
        return vec2<i32>(integral-1,0);
    }
    if part < 0.125 { return vec2<i32>(integral,0); }
    if part < 0.375 { return vec2<i32>(integral,1); }
    if part < 0.625 { return vec2<i32>(integral,2); }
    if part < 0.875 { return vec2<i32>(integral,3); }
    return vec2<i32>(integral+1,0);
}


struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world: vec2<f32>,
    // Bounds belong to the label, not the vertex. Interpolating open bounds
    // performs arithmetic on infinities and can produce NaN on the GPU.
    @location(3) @interpolate(flat) clip: vec4<f32>,
    @location(4) @interpolate(flat) visible: u32,
    @location(5) @interpolate(flat) bitmap: vec4<u32>,
    @location(6) @interpolate(flat) sampling_mode: u32,
};

// WGSL round uses ties-to-even; Rust f32::round uses ties away from zero.
fn round_away(value: vec2<f32>) -> vec2<f32> {
    let magnitude = abs(value);
    let base = floor(magnitude);
    return sign(value) * (base + select(vec2<f32>(0.0), vec2<f32>(1.0), magnitude - base >= vec2<f32>(0.5)));
}

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> VertexOutput {
    // Draw order is an indirect table: instance `instance_index` of the draw
    // samples `instances[draw_order[instance_index]]`. Chunk addresses are an
    // allocation detail and must never decide overlap.
    let instance = instances[draw_order[instance_index]];
    let label = labels[instance.label];
    let blank = instance.descriptor == 0xffffffffu;
    let base = select((instance.descriptor & 65535u)*4u,0u,blank);
    var descriptor = descriptors[base];
    var local = instance.local;
    if descriptor.axis != 0u && !blank {
        let binned = physical_bin(instance.local.x + label.origin.x);
        descriptor = descriptors[base+u32(binned.y)];
        local = vec2<f32>(f32(binned.x)-label.origin.x+f32(descriptor.bearing.x),instance.local.y+f32(descriptor.bearing.y));
    }
    let size = vec2<f32>(descriptor.size);
    let valid = !blank && descriptor.generation == (instance.descriptor >> 16u) && all(size>vec2<f32>(0.0));
    // Two triangles from one 4-corner strip: corner is (0,0), (1,0), (0,1), (1,1).
    let corner = vec2<f32>(f32(vertex_index & 1u), f32((vertex_index >> 1u) & 1u));
    // Bitmap top-left in GX (+Y up); the other corner is down by `size.y`.
    let local_pos = local + vec2<f32>(size.x * corner.x, -size.y * corner.y);
    let rotated = vec2<f32>(
        local_pos.x * label.sin_cos.y - local_pos.y * label.sin_cos.x,
        local_pos.x * label.sin_cos.x + local_pos.y * label.sin_cos.y,
    );
    var world = label.origin + rotated;

    // Snap to pixel centres: a quad edge at integer world y sits on a pixel
    // boundary and its coverage depends on the rasteriser's tie-break rule.
    // glyphon works in whole pixels and lands on the row above; placing the
    // resident quad on the same pixel centre makes both routes cover the same
    // rows.
    var snapped = floor(world) + vec2<f32>(0.5);
    if label._pad0 == 1u {
        // Undo the stored quarter-turn half-pixel offsets and round the
        // whole CustomGlyph corner in top-left device space, as glyphon does.
        let corner_px = round_away(label.origin + vec2<f32>(local.x - 0.5, -local.y - 0.5 + bitcast<f32>(label._pad1)));
        world = vec2<f32>(corner_px.x, params.size.y - corner_px.y)
            + corner * vec2<f32>(size.x, -size.y);
        snapped = world + vec2<f32>(0.5, -0.5);
    }
    if label._pad0 == 2u { snapped = world; }
    var out: VertexOutput;
    out.position = vec4<f32>(
        2.0 * snapped.x / params.size.x - 1.0,
        2.0 * snapped.y / params.size.y - 1.0,
        0.0,
        1.0,
    );
    // Interpolate within the glyph, independently of atlas placement. MSAA
    // edge fragments may evaluate outside this rectangle; never sample a
    // neighboring allocation there.
    out.uv = corner * size;
    if label._pad0 == 2u { out.uv -= vec2<f32>(0.5); }
    out.sampling_mode = label._pad0;
    out.bitmap = vec4<u32>(descriptor.atlas_xy, descriptor.size);
    let c = label.color;
    out.color = vec4<f32>(
        f32(c & 0xffu) / 255.0,
        f32((c >> 8u) & 0xffu) / 255.0,
        f32((c >> 16u) & 0xffu) / 255.0,
        f32((c >> 24u) & 0xffu) / 255.0,
    );
    out.world = world;
    out.clip = label.clip;
    out.visible = select(0u,label.visible,valid);
    return out;
}

fn glyph_sample(bitmap: vec4<u32>, pixel: vec2<i32>) -> f32 {
    if all(pixel >= vec2<i32>(0)) && all(pixel < vec2<i32>(bitmap.zw)) {
        return textureLoad(mask_texture, vec2<i32>(bitmap.xy) + pixel, 0).x;
    }
    return 0.0;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if in.visible == 0u {
        discard;
    }
    if in.world.x < in.clip.x
        || in.world.y < in.clip.y
        || in.world.x >= in.clip.z
        || in.world.y >= in.clip.w
    {
        discard;
    }
    // Quad edges sit at pixel centres, so fragment-centre coordinates are
    // integral texel indices. Round away interpolation error at those exact
    // boundaries instead of selecting the previous row/column with floor.
    var mask = glyph_sample(in.bitmap, vec2<i32>(round(in.uv)));
    if in.sampling_mode == 2u {
        let pixel = vec2<i32>(floor(in.uv));
        let f = fract(in.uv);
        mask = mix(mix(glyph_sample(in.bitmap, pixel), glyph_sample(in.bitmap, pixel + vec2<i32>(1, 0)), f.x),
                   mix(glyph_sample(in.bitmap, pixel + vec2<i32>(0, 1)), glyph_sample(in.bitmap, pixel + vec2<i32>(1, 1)), f.x), f.y);
    }
    // Straight Source-over: the hardware multiplies rgb by alpha, matching the
    // stroke pass' premultiplied resolve.
    return vec4<f32>(in.color.rgb, in.color.a * mask);
}
