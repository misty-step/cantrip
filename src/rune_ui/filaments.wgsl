// A shallow swell and a finer wave travel along the printed strands.
@fragment
fn fs_main(input: RuneShaderIn) -> @location(0) vec4<f32> {
    let x = (input.uv.x - 0.40) / 0.60;
    if x <= 0.0 {
        return vec4<f32>(0.0);
    }
    let swell = 2.4 * sin(8.0 * x - 0.78 * u_rune.time);
    let ripple = 0.9 * sin(13.0 * x + 3.0 * input.uv.y - 1.19 * u_rune.time);
    let taper = smoothstep(0.0, 0.14, x) * (1.0 - smoothstep(0.86, 1.0, x));

    // Move by whole physical pixels so the Bayer dots stay sharp at any scale.
    let dy = round((swell + ripple) * taper * u_rune.scale);
    return rune_sample(input.uv + vec2<f32>(0.0, dy / u_rune.pixel_size.y));
}
