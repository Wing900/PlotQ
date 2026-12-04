fn circle_distance(p: vec2<f32>, size_px: f32) -> f32 {
    return length(p) - size_px * 0.5;
}
