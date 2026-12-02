// Oracle compute probes: reproduce `LayoutGlyph::physical` and
// `SubpixelBin::new` on the device.
//
// Two implementations live in one file because they must be told apart, not
// merged. The reference computes:
//
//   px = (glyph.x + font_size * x_offset).mul_add(scale, origin.x)
//   py = trunc((glyph.y - font_size * y_offset).mul_add(scale, origin.y))
//
// cosmic's `mul_add` is an explicit FMA. WGSL's `fma()` is required to be a
// single rounding step, so `fma` should match it exactly; writing the
// multiplication and addition separately rounds twice and can differ by one
// ulp near a threshold. Both are measured: the run reports each one and never
// picks whichever happens to pass on a subset.
//
// Bucket binning follows cosmic's branch order for both signs. The negative
// branches are not a mirror of the positive ones: they compare with `>` on the
// negative fraction and decrement the integer.

struct Row {
    glyph_x: f32,
    glyph_y: f32,
    x_offset: f32,
    y_offset: f32,
    font_size: f32,
    scale: f32,
    origin_x: f32,
    origin_y: f32,
};

struct Answer {
    x: i32,
    y: i32,
    x_bin: u32,
    y_bin: u32,
};

@group(0) @binding(0) var<storage, read> rows: array<Row>;
@group(0) @binding(1) var<storage, read_write> answers: array<Answer>;
@group(0) @binding(2) var<uniform> config: vec4<u32>;

// `config.x` = row count, `config.y` = implementation (0 = fma, 1 = mul+add),
// `config.z` = negative-control mode (1 = shift a non-zero bucket to its
// neighbour).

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

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let index = id.x;
    if (index >= config.x) {
        return;
    }
    let row = rows[index];

    let x_offset = row.font_size * row.x_offset;
    let y_offset = row.font_size * row.y_offset;

    var px: f32;
    var py: f32;
    if (config.y == 0u) {
        px = fma(row.glyph_x + x_offset, row.scale, row.origin_x);
        py = fma(row.glyph_y - y_offset, row.scale, row.origin_y);
    } else {
        px = (row.glyph_x + x_offset) * row.scale + row.origin_x;
        py = (row.glyph_y - y_offset) * row.scale + row.origin_y;
    }
    // cosmic truncates Y before binning; X is binned from the raw float.
    let trunc_y = trunc(py);

    let bx = bin_of(px);
    let by = bin_of(trunc_y);

    var x_bin = bx.y;
    var y_bin = by.y;
    if (config.z == 1u) {
        // Negative control: move a non-zero bucket to its neighbour. The numeric
        // comparison must then fail; a run where it does not is not measuring.
        if (x_bin != 0) {
            x_bin = x_bin - 1;
        }
        if (y_bin != 0) {
            y_bin = y_bin - 1;
        }
    }

    answers[index] = Answer(bx.x, by.x, u32(x_bin), u32(y_bin));
}
