// Manaburn Currents. Bend the strands along the advancing wave and move
// in integral physical pixels to preserve the ordered halftone screen.
@fragment
fn fs_main(input: RuneShaderIn) -> @location(0) vec4<f32> {
    let x = input.uv.x;
    let t = u_rune.time;
    let y = input.uv.y;
    let edge = smoothstep(0.0, 0.14, x) * (1.0 - smoothstep(0.86, 1.0, x));
    let sway = 4.0 * sin(9.0*x - 0.70*t + 2.0*y);
    let ripple = 1.6 * sin(16.0*x + 4.0*y - 1.16*t);
    let drift = 7.0 * sin(6.5*x + 0.48*t - 3.3*y);
    let displacement = round(vec2<f32>(drift, sway + ripple) * edge * u_rune.scale);
    return rune_sample(input.uv + displacement / u_rune.pixel_size);
}
