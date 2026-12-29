// Keep the PNG's soft silhouette. Restore a little contrast in the upscaled
// linework only where the whole sample footprint is opaque.
@fragment
fn fs_main(p: RuneShaderIn) -> @location(0) vec4<f32> {
    let c = rune_tex0(p.uv);
    let px = 1.0 / rune_tex0_size();
    let x = vec2<f32>(px.x * 0.65, 0.0);
    let y = vec2<f32>(0.0, px.y * 0.65);
    let around = (rune_tex0(p.uv - x) + rune_tex0(p.uv + x)
                + rune_tex0(p.uv - y) + rune_tex0(p.uv + y)) * 0.25;
    let zoom = clamp(u_rune.pixel_size.x * px.x - 1.0, 0.0, 1.0);
    let gain = 0.6 * zoom * smoothstep(0.94, 1.0, min(c.a, around.a));
    let rgb = clamp(c.rgb + gain * (c.rgb - around.rgb), vec3<f32>(0.0), vec3<f32>(c.a));
    return vec4<f32>(rgb, c.a);
}
