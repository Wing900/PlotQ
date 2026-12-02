// prototype-indirect: 16-byte static instances plus a variant descriptor table.
//
// The instance holds only what is static about a glyph: its local position, the
// family it belongs to, and the label it draws for. The screen position lives in
// the label uniform, and the bitmap rectangle lives in the descriptor table, so
// a subpixel move rewrites label uniforms and nothing else.
//
// # Where the bucket is chosen
//
// The shader computes the physical position exactly as cosmic-text's
// `LayoutGlyph::physical` does — `fma(glyph_x + font_size*x_offset, scale,
// origin.x)` with `trunc` on Y — then bins it with cosmic's own branch order,
// including the negative branches. It then reads
// `desc[family_slot*PHASES + phase]`, so one instance draws whichever bitmap
// that phase needs.
//
// # Where the bearings come from
//
// `bearing` and `size` come from the descriptor, which means switching phase
// switches geometry and UV together, exactly as the reference's bitmap differs
// per bucket. Switching only the UV would sample the right bitmap through the
// wrong rectangle: the negative control in the runner builds that case and
// requires it to differ.
//
// The chain: instance -> (label origin + local) -> physical position -> bucket
// -> descriptor -> quad.

// 48 bytes, byte-identical to the product's `LabelUniformGpu`:
// origin(8) + sin_cos(8) + color(4) + visible(4) + clip(16).
struct Label {
    origin: vec2<f32>,
    sin_cos: vec2<f32>,
    color: u32,
    visible: u32,
    // The product's `LabelUniformGpu` is 48 bytes with two `u32` pads between
    // `visible` and `clip`. Without them the shader reads `clip` eight bytes
    // early, picks up the colour and visibility words, and the clip test
    // discards every fragment.
    _pad0: u32,
    _pad1: u32,
    clip: vec4<f32>,
};

struct StaticInstance {
    // Local position of the glyph's pen origin inside the label, GX +Y up.
    local_x: f32,
    local_y: f32,
    // `generation << 16 | slot`.
    family_handle: u32,
    label_slot: u32,
};

struct VariantDesc {
    atlas_xy: vec2<u32>,
    size: vec2<u32>,
    bearing: vec2<i32>,
    slot_generation: u32,
    flags: u32,
};

struct FamilyMeta {
    family_generation: u32,
    atlas_generation: u32,
    valid_bucket_mask: u32,
    reserved: u32,
};

struct Params {
    viewport: vec2<f32>,
    atlas: vec2<f32>,
    // `x` = phases per family (1, 4 or 16), `y` = Y binned (0/1),
    // `z` = negative-control mode, `w` = reserved.
    config: vec4<u32>,
};

@group(0) @binding(0) var mask_texture: texture_2d<f32>;
@group(0) @binding(1) var mask_sampler: sampler;
@group(1) @binding(0) var<storage, read> labels: array<Label>;
@group(2) @binding(0) var<uniform> params: Params;
// The device advertises four bind groups (0..3), so the descriptor table shares
// group 3 with the instances: same stage, same access, no conflict.
@group(3) @binding(0) var<storage, read> instances: array<StaticInstance>;
@group(3) @binding(1) var<storage, read> descs: array<VariantDesc>;
@group(3) @binding(2) var<storage, read> metas: array<FamilyMeta>;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world: vec2<f32>,
    @location(3) clip: vec4<f32>,
    @location(4) @interpolate(flat) visible: u32,
    @location(5) @interpolate(flat) invalid: u32,
};

// cosmic's `SubpixelBin::new`. Returns `(integer, bucket)`.
fn bin_of(pos: f32) -> vec2<i32> {
    let trunc = i32(pos);
    let fract = pos - f32(trunc);
    if (pos < 0.0) {
        if (fract > -0.125) {
            return vec2<i32>(trunc, 0);
        } else if (fract > -0.375) {
            return vec2<i32>(trunc - 1, 3);
        } else if (fract > -0.625) {
            return vec2<i32>(trunc - 1, 2);
        } else if (fract > -0.875) {
            return vec2<i32>(trunc - 1, 1);
        }
        return vec2<i32>(trunc - 1, 0);
    }
    if (fract < 0.125) {
        return vec2<i32>(trunc, 0);
    } else if (fract < 0.375) {
        return vec2<i32>(trunc, 1);
    } else if (fract < 0.625) {
        return vec2<i32>(trunc, 2);
    } else if (fract < 0.875) {
        return vec2<i32>(trunc, 3);
    }
    return vec2<i32>(trunc + 1, 0);
}

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> VertexOutput {
    let instance = instances[instance_index];
    let label = labels[instance.label_slot];
    let slot = instance.family_handle & 0xFFFFu;
    let generation = instance.family_handle >> 16u;

    // Physical position: the glyph's pen origin plus the label origin. The
    // instance's `local_x` is already the pen offset inside the label, so this
    // is the same sum the reference's `physical` produces with scale 1 and zero
    // text-area offset. The exact `fma` sequence is kept even though scale is 1,
    // so widening the scope later does not change the code path.
    let physical_x = fma(instance.local_x, 1.0, label.origin.x);
    let physical_y = fma(instance.local_y, 1.0, label.origin.y);

    let bx = bin_of(physical_x);
    // No extra truncation: the expanded arm's `local_y` is `glyph.y + top`
    // unrounded, and the reference `place_rotated` does not truncate either.
    // Truncating here shifted every bitmap relative to that arm.
    let by = bin_of(physical_y);

    var invalid = 0u;
    var x_phase = bx.y;
    var y_phase = by.y;
    if (params.config.y == 0u) {
        y_phase = 0;
    }
    var phases = params.config.x;
    if (phases == 0u) {
        phases = 1u;
    }

    // Negative control: shift a non-zero bucket to its neighbour. The image
    // comparison must then differ.
    if (params.config.z == 1u) {
        if (x_phase != 0) {
            x_phase = x_phase - 1;
        }
        if (y_phase != 0) {
            y_phase = y_phase - 1;
        }
    }

    var phase = 0u;
    if (phases >= 16u) {
        phase = u32(x_phase) + 4u * u32(y_phase);
    } else if (phases >= 4u) {
        phase = u32(x_phase);
    }

    let family = metas[slot];
    if (family.family_generation != generation) {
        // A handle from a released family must not draw the new one.
        invalid = 1u;
    }
    if ((family.valid_bucket_mask & (1u << phase)) == 0u) {
        // The phase is missing: refuse it instead of picking a neighbour.
        invalid = 1u;
    }

    let desc = descs[slot * phases + phase];
    let size = vec2<f32>(f32(desc.size.x), f32(desc.size.y));
    let bearing = vec2<f32>(f32(desc.bearing.x), f32(desc.bearing.y));

    // The bitmap's top-left corner in GX space: the binned integer position plus
    // the bitmap's bearing. Bearings and size come from the descriptor, so
    // switching phase switches geometry and UV together.
    // The reference zeroes the subpixel part on X only: `place_rotated` receives
    // an integer pen and the unrounded `glyph.y`, so the top edge keeps its
    // fraction and the later pixel-centre snap decides the row.
    let top_left = vec2<f32>(f32(bx.x) + bearing.x, physical_y + bearing.y);

    let corner = vec2<f32>(f32(vertex_index & 1u), f32((vertex_index >> 1u) & 1u));
    // +Y up in GX space, so the lower edge is `size.y` below the top-left.
    let world = top_left + vec2<f32>(size.x * corner.x, -size.y * corner.y);

    let snapped = vec2<f32>(floor(world.x) + 0.5, floor(world.y) + 0.5);
    var out: VertexOutput;
    out.position = vec4<f32>(
        2.0 * snapped.x / params.viewport.x - 1.0,
        2.0 * snapped.y / params.viewport.y - 1.0,
        0.0,
        1.0,
    );
    let atlas_xy = vec2<f32>(f32(desc.atlas_xy.x), f32(desc.atlas_xy.y));
    out.uv = (atlas_xy + corner * size) / params.atlas;
    let c = label.color;
    out.color = vec4<f32>(
        f32(c & 0xffu) / 255.0,
        f32((c >> 8u) & 0xffu) / 255.0,
        f32((c >> 16u) & 0xffu) / 255.0,
        f32((c >> 24u) & 0xffu) / 255.0,
    );
    out.world = world;
    out.clip = label.clip;
    // A blank descriptor is valid but covers no pixels; an invalid one must not
    // draw at all.
    var visible = label.visible;
    if ((desc.flags & 1u) == 0u || (desc.flags & 2u) != 0u) {
        visible = 0u;
    }
    if ((desc.slot_generation != family.atlas_generation) && (desc.slot_generation != 0u)) {
        // Diagnostic arm only: a stale atlas generation is reported, not drawn.
        visible = 0u;
    }
    out.visible = visible;
    out.invalid = invalid;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if in.visible == 0u || in.invalid != 0u {
        discard;
    }
    if in.world.x < in.clip.x
        || in.world.y < in.clip.y
        || in.world.x >= in.clip.z
        || in.world.y >= in.clip.w
    {
        discard;
    }
    let mask = textureSample(mask_texture, mask_sampler, in.uv).x;
    return vec4<f32>(in.color.rgb, in.color.a * mask);
}
