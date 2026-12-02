// prototype-expanded: 32-byte CPU-expanded instances, one per glyph.
//
// This arm is the layout the product already uses in spirit: the CPU resolves
// the subpixel bucket, looks up the bitmap, and writes the atlas rectangle into
// the instance. Moving a label by a fraction of a pixel therefore rewrites every
// instance row, which is the cost the indirect arm is meant to remove.
//
// Both prototype arms share the mask atlas, the sampler, the target format and
// the clip rectangle, so a pixel comparison between them isolates layout.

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

struct Expanded {
    // Bitmap top-left relative to the label origin, GX +Y up.
    local: vec2<f32>,
    size: vec2<f32>,
    // Atlas top-left in pixels.
    uv: vec2<f32>,
    label: u32,
    _pad: u32,
};

struct Params {
    viewport: vec2<f32>,
    atlas: vec2<f32>,
};

@group(0) @binding(0) var mask_texture: texture_2d<f32>;
@group(0) @binding(1) var mask_sampler: sampler;
@group(1) @binding(0) var<storage, read> labels: array<Label>;
@group(2) @binding(0) var<uniform> params: Params;
@group(3) @binding(0) var<storage, read> instances: array<Expanded>;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) world: vec2<f32>,
    @location(3) clip: vec4<f32>,
    @location(4) @interpolate(flat) visible: u32,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
    @builtin(instance_index) instance_index: u32,
) -> VertexOutput {
    let instance = instances[instance_index];
    let label = labels[instance.label];
    let corner = vec2<f32>(f32(vertex_index & 1u), f32((vertex_index >> 1u) & 1u));
    let local_pos = instance.local + vec2<f32>(instance.size.x * corner.x, -instance.size.y * corner.y);
    // Rotation is out of this round's scope; the identity pair keeps the
    // arithmetic honest instead of hard-coding the unrotated case.
    let rotated = vec2<f32>(
        local_pos.x * label.sin_cos.y - local_pos.y * label.sin_cos.x,
        local_pos.x * label.sin_cos.x + local_pos.y * label.sin_cos.y,
    );
    let world = label.origin + rotated;

    // Same pixel-centre snap as the product resident shader, so the two routes
    // cover the same rows.
    let snapped = vec2<f32>(floor(world.x) + 0.5, floor(world.y) + 0.5);
    var out: VertexOutput;
    out.position = vec4<f32>(
        2.0 * snapped.x / params.viewport.x - 1.0,
        2.0 * snapped.y / params.viewport.y - 1.0,
        0.0,
        1.0,
    );
    out.uv = (instance.uv + corner * instance.size) / params.atlas;
    let c = label.color;
    out.color = vec4<f32>(
        f32(c & 0xffu) / 255.0,
        f32((c >> 8u) & 0xffu) / 255.0,
        f32((c >> 16u) & 0xffu) / 255.0,
        f32((c >> 24u) & 0xffu) / 255.0,
    );
    out.world = world;
    out.clip = label.clip;
    out.visible = label.visible;
    return out;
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
    let mask = textureSample(mask_texture, mask_sampler, in.uv).x;
    return vec4<f32>(in.color.rgb, in.color.a * mask);
}
