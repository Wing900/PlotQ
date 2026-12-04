// Shared conversion for targets that blend authored sRGB values like Agg.
// Input remains linear so resident geometry/style buffers need no re-encoding.
fn gx_encode_channel(value: f32) -> f32 {
    if value >= 1.0 { return 1.0; }
    if value <= 0.0031308 { return 12.92 * value; }
    return 1.055 * pow(value, 1.0 / 2.4) - 0.055;
}
fn gx_encode_rgb(value: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(gx_encode_channel(value.r), gx_encode_channel(value.g), gx_encode_channel(value.b));
}
