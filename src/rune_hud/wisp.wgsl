// Unframed four-by-seven captions. Each hex digit is a row, top first.
// Drawing the clock on this pass keeps the native overlay input-free.
fn wisp_letter(index: u32, value: i32, long_clock: bool) -> u32 {
    if (value < 0) {
        // TEXT · EDIT · DONE · FAIL
        let labels = array<u32, 16>(
            0xf222222u, 0xf88e88fu, 0x9996999u, 0xf222222u,
            0xf88e88fu, 0xe99999eu, 0x7222227u, 0xf222222u,
            0xe99999eu, 0x6999996u, 0x9ddbb99u, 0xf88e88fu,
            0xf88e888u, 0x699f999u, 0x7222227u, 0x888888fu);
        return labels[u32(-value - 1) * 4u + index];
    }
    let digits = array<u32, 10>(
        0x6999996u, 0x2622227u, 0x691248fu, 0xe11611eu, 0x999f111u,
        0xf88e11eu, 0x688e996u, 0xf112244u, 0x6996996u, 0x6997116u);
    let n = u32(select(value, value / 60, value >= 60000));
    let m = n / 60u;
    let stamp = array<u32, 6>(digits[(m / 100u) % 10u], digits[(m / 10u) % 10u],
        digits[m % 10u], select(0x0020020u, 0x888e999u, value >= 60000), digits[n % 60u / 10u], digits[n % 10u]);
    return stamp[index + select(1u, 0u, long_clock)];
}

fn wisp_type(p: vec2f, value: i32) -> f32 {
    let long_clock = (value >= 6000 && value < 60000) || value >= 360000;
    let count = select(select(5u, 6u, long_clock), 4u, value < 0);
    let scale = select(1.5, 1.35, long_clock);
    let pos = p / scale + vec2f((f32(count) * 5.0 - 1.0) / 2.0, 3.5);
    if (any(pos < vec2f(0.0)) || pos.x >= f32(count) * 5.0 || pos.y >= 7.0) {
        return 0.0;
    }
    let cell = vec2u(pos);
    if (cell.x % 5u == 4u) { return 0.0; }
    let mask = wisp_letter(cell.x / 5u, value, long_clock);
    let bit = 27u - cell.y * 4u - cell.x % 5u;
    return f32((mask >> bit) & 1u);
}

// Contrast travels with each glyph, so a bright editor and a dark desktop
// both work without a background plate.
const INK: vec3f = vec3f(0.101, 0.067, 0.130);
const PEARL: vec3f = vec3f(1.0, 0.966, 0.820);
const FIRE: vec3f = vec3f(1.0, 0.326, 0.147);
const GOLD: vec3f = vec3f(1.0, 0.704, 0.289);
const IRIS: vec3f = vec3f(0.601, 0.541, 1.0);

fn caption(dst: ptr<function, vec4f>, p: vec2f, value: i32, alpha: f32) {
    if (abs(p.x) > 24.0 || abs(p.y) > 8.0) { return; }
    let face = wisp_type(p, value);
    var stroke = face;
    for (var i = -1; i <= 1; i++) {
        for (var j = -1; j <= 1; j++) {
            stroke = max(stroke, wisp_type(p + vec2f(f32(i), f32(j)), value));
        }
    }
    composite(dst, INK, alpha * stroke * 0.90);
    composite(dst, PEARL, alpha * face);
}

// Continuous light falling on a stationary ordered screen. The gap of a
// square opens first, then the whole cell disappears into transparent space.
fn threshold(cell: vec2i) -> f32 {
    let bayer = array<f32, 16>(0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5);
    return (bayer[(cell.y & 3) * 4 + (cell.x & 3)] + 0.5) / 16.0;
}

// Sum the travelling microphone traces at a particular horizontal position.
// This keeps a little of each syllable in the trailing curls after release.
fn wake(x: f32) -> f32 {
    let columns = i32(u.columns);
    let mid = i32(u.rows) / 2;
    let col = i32(clamp((x * 0.5 + 0.5) * u.columns, 0.0, u.columns - 1.0));
    var energy = 0.0;
    for (var j = -3; j <= 3; j++) {
        let row = clamp(mid + j, 0, i32(u.rows) - 1);
        energy += dot_value(row * columns + col).x;
    }
    return sstep(1.05, 3.6, energy);
}

// A four-point, pixel-stepped flare with a hot centre and long fine tips.
fn flare(dst: ptr<function, vec4f>, p: vec2f, size: f32, hue: vec3f, pixel: f32) {
    if (max(abs(p.x), abs(p.y)) > size + 5.0) { return; }
    let q = abs(round(p)) * vec2f(1.18, 1.0);
    let r = max(q.x, q.y) + min(q.x, q.y) * (1.0 + 0.37 * max(q.x, q.y));
    let outer = sstep(size + 1.6, size - 0.3, r);
    let inner = sstep(size + 0.5, size - 0.7, r);
    composite(dst, INK, 0.65 * outer);
    composite(dst, hue, inner);
    composite(dst, PEARL, sstep(size * 0.66 + pixel, size * 0.55 - pixel, r));
}

// The ambient clock runs through release. Readout values come from
// wisp::readout, with non-negative values reserved for recording.
fn wisp(point: vec2f, pixel: f32) -> vec4f {
    let state = i32(u.ears.w);
    let still = u.field.x < 0.0;
    let t = max(0.0, u.field.x);
    let level = u.field.z;
    let voice = select(sqrt(level), 0.22, still);
    let work = select(u.cool, f32(state < 0 && state != -4), still);
    let edit = u.glow;
    let done = u.ears.x * sstep(1.0, 0.16, u.opacity);
    let fail = f32(state == -4);
    let processing = state == -1 || state == -2;
    let work_time = select(0.0, u.field.w, processing);
    let show_time = state >= 5 || work_time >= 5.0;
    // Reserve room below the wisps for a quiet caption on longer takes.
    let p = point + vec2f(0.0, 4.0);
    if (abs(p.x) > 143.0 || abs(point.y) > 31.0) { return vec4f(0.0); }
    // Smaller screens use two whole pixels per square. Retina displays
    // resolve the finer three-pixel screen at 1.5 points.
    let pitch = select(2.0, 1.5, u.backing_scale >= 1.5);
    let cell = vec2i(round(p / pitch));
    let q = vec2f(cell) * pitch;
    let gate = threshold(cell);
    let radius = mix(91.0 + 22.0 * voice, 41.0 + 13.0 * edit, work) * (1.0 - 0.80 * done - 0.56 * fail);
    let x = q.x / radius;
    let a = abs(x);
    let trail = select(wake(x), 0.0, still);
    let strength = 0.27 + 0.60 * voice + trail * 0.27;
    // Three fine threads pass through a star. Give the ends different phase
    // velocities so they curl around one another without mirroring the mic.
    let drift = 2.5 * sin(x * 3.2 + t * 1.6) + 2.5 * sin(x * 6.1 - t * 1.1);
    let braid = x + 0.07 * sin(1.8 * t + 2.0 * x);
    let off = x * 8.7 - 1.85 * t + 1.14 * sin(3.0 * x + 1.41 * t);
    let swell = strength * (1.0 - 0.74 * a) * sstep(0.0, 0.28, a);
    let y1 = drift + 16.5 * swell * sin(off);
    let y2 = drift + 18.5 * swell * sin(off - 1.15 + 1.67 * sin(x * 3.1 - t * 1.47));
    let y3 = 0.7 * drift - 13.0 * swell * cos(5.7 * braid + 2.4 * t);
    // The trails gather into an orbit, then twist into an infinity
    // loop as cleanup begins. Distant ends taper into individual motes.
    let arc = sqrt(max(0.0, 1.0 - x * x));
    let slope = (9.0 - 2.5 * edit) * sin(t * 1.95);
    let tilt = slope * x;
    let turn = mix(1.0, x * 2.08, edit);
    let top = tilt - 12.0 * arc * turn;
    let bottom = tilt + 12.0 * arc * turn;
    let paths = mix(vec3f(y1, y2, y3), vec3f(top, bottom, -tilt + 6.0 * sin(-t * 3.1 + 2.25 * x)), work);
    let dist = abs(paths - q.y);
    let ring = min(dist.x, dist.y) + 0.4 * work;
    let d = min(ring, dist.z + 0.54 + work * sstep(0.24, 1.0, a) * 6.0);
    let front = 0.5 + 0.5 * cos(9.0 * x - t * 4.0 + q.y * 0.12);
    let fold = 0.5 + 0.5 * sin(x * 6.1 + 2.2 * t);
    let width = mix(2.15 + 2.65 * strength + 1.9 * trail, 3.1 + 2.4 * front, work);
    let extent = mix(sstep(1.14, 0.41, a), sstep(1.06, 0.93, a), work);
    let volume = mix(0.59 + 0.51 * sqrt(level), 1.02, work);
    let body = sstep(width, 0.0, d) * (0.50 + 0.42 * front);
    let mist = sstep(width * 2.4, 0.0, d) * (0.08 + 0.25 * fold);
    let line = sstep(1.6, 0.0, d) * 0.76;
    let density = (line + body + mist) * extent * volume * (1.0 - 0.85 * fail);
    let tile = sstep(gate - 0.13, gate + 0.16, density) * sstep(0.0, 0.10, density);
    let edge = max(abs(p.x - q.x), abs(p.y - q.y));
    let block = coverage(edge - pitch * min(0.51, 0.253 + density * 0.24), pixel * 0.38);
    var result = vec4f(0.0);
    let aura = min(1.0, (mist + 0.55 * body + 0.27 * line) * extent);
    let color = mix(FIRE, IRIS, sstep(0.49, 1.07, fold + (dist.x - dist.y) * 0.074));
    let tone = mix(color, mix(IRIS, GOLD, edit), work * 0.74);
    let hot = mix(tone, mix(GOLD, PEARL, sstep(0.85, 1.43, density)), sstep(0.42, 1.38, density));
    composite(&result, INK, 0.98 * aura);
    composite(&result, tone, 0.23 * aura);
    composite(&result, INK, tile * 0.64 * extent);
    composite(&result, hot, tile * block * sstep(0.0, 0.22, extent));
    let focus = vec2f(0.0, mix(2.5 * sin(t * 1.6) - 2.5 * sin(t * 1.1), 0.0, work));
    let core = mix(FIRE, mix(IRIS, GOLD, edit), work);
    let light = length(p - focus);
    composite(&result, INK, 0.42 * sstep(12.0, 2.0, light));
    composite(&result, core, 0.55 * sstep(12.0, 0.0, light));
    let size = mix(7.5 + 5.0 * voice, 8.0 + sin(t * 3.0), work) + 4.0 * done;
    if (state == -4) {
        let cross = max(abs(abs(p.x) - abs(p.y)) - 1.6, length(p) - 8.0);
        composite(&result, INK, coverage(cross - 1.0, pixel));
        composite(&result, FIRE, coverage(cross, pixel));
    } else {
        flare(&result, p - focus, size, core, pixel);
    }
    for (var i = 0; i < 4; i++) {
        let f = f32(i);
        let phi = f * 1.69 + t * (0.82 + 0.17 * f);
        let s = select(-1.0, 1.0, (i & 1) == 1);
        let pos = fract(t * (0.28 + 0.045 * f) + f * 0.37);
        let origin = vec2f(s * (12.0 + 104.0 * pos), (11.0 + 6.0 * sin(phi)) * cos(phi * 1.71 + f));
        let angle = f * 1.570796 + t * 2.85;
        let ox = sin(angle);
        let orbit = vec2f(radius * ox, slope * ox + 12.0 * cos(angle) * mix(1.0, ox * 2.08, edit));
        let at = mix(origin, orbit, work);
        if (state == -4) { break; }
        let amount = (0.56 + 0.44 * sin(phi * 2.7)) * mix(sin(pos * 3.14159), 1.0, work);
        if (amount < 0.05) { continue; }
        flare(&result, p - at, 0.8 + 3.6 * amount, mix(GOLD, PEARL, amount), pixel);
    }
    // Short work stays entirely pictorial. Leave an explicit state cue for
    // long jobs, errors and people who prefer a stationary animation.
    let show_stage = state == -4 || work_time >= 2.0 || (still && processing);
    if (show_stage || show_time) {
        let offset = select(0.0, 22.0, work_time >= 5.0);
        let pos = point - vec2f(offset, 23.0);
        caption(&result, pos, state, 1.0);
        if (work_time >= 5.0) {
            caption(&result, point + vec2f(19.0, -23.0), i32(work_time), 1.0);
        }
    }
    // The real surface is transparent. Fade the last scattered pixels before
    // the camera clearance or overlay boundary can cut a straight edge.
    return result * (u.opacity * sstep(31.0, 29.0, abs(point.y)));
}
