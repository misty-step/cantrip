
// A point-aligned LED lattice. Sample the signal once per cell, never per
// subpixel, so a moving crest changes brightness instead of moving the grid.
@fragment
fn matrix_fragment(in: Varyings) -> @location(0) vec4f {
    let scale = max(0.01, u.scale * u.backing_scale);
    let p = ((in.uv - 0.5) * u.resolution - u.center * u.backing_scale) / scale;
    let dark = u.dark > 0.5;
    let paper = select(PEARL, INK, dark);
    let print = select(INK, PEARL, dark);
    let half_size = vec2f(113.0, 24.0);
    let edge = rounded_box(p, half_size, half_size.y);
    let pixel = 0.55 / scale;
    let shadow = rounded_box(p - vec2f(0.0, 2.0), half_size, half_size.y);
    var result = vec4f(0.0);
    composite(&result, INK, 0.15 * sstep(9.0, -2.0, shadow));
    composite(&result, paper, 0.95 * coverage(edge, pixel));
    composite(&result, print, 0.22 * coverage(abs(edge + 0.5) - 0.45, pixel));

    let cell = round(p / 4.0);
    if (abs(cell.x) <= 23.0 && abs(cell.y) <= 4.0) {
        let local = abs(p - 4.0 * cell);
        let led = coverage(max(local.x, local.y) - 1.15, pixel);
        let still = u.time < 0.0;
        let t = select(u.time, 1.15, still);
        let level = sqrt(clamp(u.level, 0.0, 1.0));
        let voice = select(level, 0.75, still);
        let x = cell.x / 23.0;
        let y = cell.y;
        let taper = 1.0 - x*x;
        // Two fine oscillating traces braid into three even paths during work.
        let wave = 4.0*voice*taper*sin(8.0*x - t*2.7 + sin(3.0*x+t));
        let echo = 2.8*voice*taper*sin(6.0*x - t*2.1 + 1.5);
        let recording = max(sstep(1.35,0.12,abs(y-wave)),0.65*sstep(1.15,0.2,abs(y-echo)));
        let strand = y - 1.6*sin(5.8*x - t*2.3);
        let processing = max(sstep(1.25,0.2,abs(strand)),0.85*sstep(1.2,0.1,abs(abs(strand)-2.5)));
        let live = recording * select(1.0, 0.42 + 0.58*level, still);
        var power = mix(live, processing, u.work);
        let red = select(vec3f(0.733, 0.220, 0.106), FIRE, dark);
        let blue = select(vec3f(0.19, 0.32, 0.64), SLATE_BLUE, dark);
        let amber = select(vec3f(0.66, 0.36, 0.06), GOLD, dark);
        var ink = mix(mix(red, amber, 0.22*abs(y)), mix(blue, print, 0.38*u.edit), u.work);
        if (u.delivery > 0.0) {
            let crest = 2.8*u.delivery - 1.4 - x;
            power = select(max(power*0.6, sstep(0.55, 0.0, abs(crest))) * sstep(0.65, 0.0, crest), 1.0, still);
            ink = amber;
        }
        if (u.failed > 0.5) {
            power = f32(abs(cell.x) < 5.0 && abs(cell.x) == abs(y));
            ink = red;
        }
        composite(&result, print, 0.14 * led);
        composite(&result, ink, led * power);
    }
    return for_target(result * u.opacity);
}
