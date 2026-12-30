// Developer preview. Return premultiplied RGBA.
fn panel(uv: vec2<f32>) -> vec4<f32> {
    let alpha = select(0.0, 0.8, uv.y < 0.02);
    return vec4<f32>(edge_color * alpha, alpha);
}
