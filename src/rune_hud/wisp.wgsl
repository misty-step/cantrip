// The Inter strip from scripts/generate-readout.swift. Ten mixed-case
// labels followed by 10 tabular figures and a colon. Row zero stores
// byte advances and 16-bit horizontal offsets. One texel is half a point.
@group(0) @binding(2) var<uniform> readout_mask: array<vec4u, 1024>;

fn readout_word(i: u32) -> u32 {
    return readout_mask[i / 4u][i % 4u];
}

fn wisp_length(value: i32) -> f32 {
    if (value < 0) {
        let i = u32(-1 - value);
        return f32((readout_word(i / 4u) >> ((i % 4u) * 8u)) & 255u);
    }
    if (value >= 360000) { return 128.0; }
    if (value >= 36000) { return 112.0; }
    if (value >= 3600) { return 96.0; }
    return 72.0;
}

fn readout_texel(x: u32, y: u32, value: i32) -> f32 {
    var column = x;
    if (value < 0) {
        let slot = u32(-1 - value);
        column += (readout_word(4u + slot / 2u) >> ((slot % 2u) * 16u)) & 65535u;
    } else {
        // Right-align HHH:MM:SS. Each colon takes half a digit.
        let n = u32(value);
        let h = n / 3600u;
        let m = n / 60u % 60u;
        let glyphs = array<u32, 9>(h / 100u % 10u, h / 10u % 10u, h % 10u, 10u,
                                    m / 10u, m % 10u, 10u, n / 10u % 6u, n % 10u);
        var index = x + 128u - u32(wisp_length(value));
        if (index >= 48u) { index += select(8u, 4u, index < 56u); }
        if (index >= 96u) { index += select(8u, 4u, index < 104u); }
        column = 828u + 16u * glyphs[index / 16u] + index % 16u;
    }
    let pos = 1024u * y + column;
    return f32((readout_word(pos / 8u) >> ((pos % 8u) * 4u)) & 15u);
}

const INK: vec3f = vec3f(0.101, 0.067, 0.130);
const PEARL: vec3f = vec3f(1.0, 0.966, 0.880);
const FIRE: vec3f = vec3f(1.0, 0.326, 0.147);
const GOLD: vec3f = vec3f(1.0, 0.744, 0.389);
const IRIS: vec3f = vec3f(0.601, 0.541, 1.0);

fn caption(dst: ptr<function, vec4f>, p: vec2f, value: i32, color: vec3f) {
    if (p.x < 0.0 || p.x >= wisp_length(value) || p.y < 1.0 || p.y >= 32.0) { return; }
    var mask = vec2f(0.0);
    let count = select(1u, 2u, u.backing_scale < 1.5);
    for (var j = 0u; j < count; j++) {
        for (var i = 0u; i < count; i++) {
            let x = min(u32(p.x) + i, u32(wisp_length(value)) - 1u);
            let v = readout_texel(x, min(u32(p.y) + j, 31u), value);
            mask += clamp(vec2f(v, v - 8.0) / 7.0, vec2f(0.0), vec2f(1.0));
        }
    }
    mask /= f32(count * count);
    composite(dst, INK, 0.94 * mask.x);
    composite(dst, color, mask.y);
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
    let work = sstep(0.0, 1.0, u.glass.y);
    let edit = u.glow;
    let done = sstep(0.0, 0.29, u.glass.z);
    let saving = u.glass.w > 0.5;
    let fail = f32(state == -4);
    let processing = state == -1 || state == -2 || state == -9;
    let work_time = select(0.0, u.field.w, processing);
    let output = i32(u.field.y);
    let hands_free = state >= 0 && output <= -5;
    let show_time = (state >= 0 && u.glass.x > 0.0) || work_time >= 5.0;
    let silent = state >= 0 && output == -10;
    let p = point + vec2f(0.0, 4.0);
    if (abs(p.x) > 143.0 || abs(point.y) > 31.0) { return vec4f(0.0); }
    // Smaller screens use two whole pixels per square. Retina displays
    // resolve the finer three-pixel screen at 1.5 points.
    let pitch = select(2.0, 1.5, u.backing_scale >= 1.5);
    let cell = vec2i(round(p / pitch));
    let q = vec2f(cell) * pitch;
    let gate = threshold(cell);
    // Each phase samples the same continuous carrier. The crest travels
    // through the centre while the print shifts between silk, lines and bars.
    let save = work * f32(saving);
    let bars = work * edit * (1.0 - save);
    let lines = work * (1.0 - edit) * (1.0 - save);
    let x = q.x / (110.0 - 8.0 * save);
    let a = abs(x);
    let trail = select(wake(x), 0.0, still) * (1.0 - work);
    let amp = mix(8.0 + 10.0 * voice + 2.0 * trail, 14.5 - 4.0 * save, work);
    let lift = select((1.0 - 0.36 * exp(-6.0 * a)) * amp, 0.0, silent);
    let phase = x * (8.0 + 4.0 * bars + 2.0 * save);
    let first = sin(phase - 1.5*t) * (0.83 + 0.17*sin(12.0*x - t));
    let second = cos(6.0*x + 1.25*t + 2.0*bars*x) * 0.8;
    let third = -sin(12.0*x - 1.82*t) * 0.57;
    let paths = lift * vec3f(first, second, third);
    let dist = abs(paths - q.y);
    let d = min(min(dist.x, dist.y), dist.z + 0.6);
    let front = 0.5 + 0.5 * cos(10.0*x - t*3.0 + q.y*0.1);
    let width = 3.2 + 1.45*front + trail;
    let extent = sstep(1.14, 0.51, a) * sstep(21.0, 16.5, abs(q.y));
    let volume = mix(0.73 + 0.46 * sqrt(level), 1.0, work);
    let body = sstep(width, 0.0, d);
    let mist = sstep(width * 2.3, 0.0, d) * 0.29;
    let line = sstep(1.65, 0.0, d);
    let silk = line * 0.66 + body * 0.63 + mist;
    let echo = sstep(1.35, 0.0, abs(dist.y - 4.5)) * 0.72;
    let parallel = line + echo + mist * 0.48;
    let comb = sstep(8.5, 0.0, d) * select(0.23, 1.6, (cell.x & 1) == 0);
    let lightness = mix(mix(silk, parallel, lines), comb, bars);
    let density = lightness * extent * volume * (1.0 - 0.85 * fail) * (1.0 - done);
    let tile = sstep(gate - 0.13, gate + 0.16, density) * sstep(0.0, 0.10, density);
    let edge = max(abs(p.x - q.x), abs(p.y - q.y));
    let block = coverage(edge - pitch * min(0.51, 0.253 + density * 0.24), pixel * 0.38);
    var result = vec4f(0.0);
    let aura = min(1.0, (mist + 0.55 * body + 0.27 * line) * extent);
    let color = mix(FIRE, IRIS, sstep(-1.0, 1.0, min(dist.x, dist.z) - dist.y));
    let work_hue = select(mix(IRIS, GOLD, edit), GOLD, saving);
    let tone = mix(color, work_hue, 0.4 * work + 0.4 * save);
    let hot = mix(tone, mix(GOLD, PEARL, sstep(0.85, 1.43, density)), sstep(0.54, 1.54, density));
    composite(&result, INK, 0.98 * aura);
    composite(&result, tone, 0.23 * aura);
    composite(&result, INK, tile * 0.64 * extent);
    composite(&result, hot, tile * block * sstep(0.0, 0.22, extent));
    if (silent) {
        // A still, broken trace with a crossed microphone. Neither the
        // passive animation nor stale gain can imply live input here.
        result = vec4f(0.0);
        if (abs(p.x) > 16.0 && abs(p.x) < 82.0 && (cell.x & 3) != 0) {
            composite(&result, INK, coverage(abs(p.y) - 1.8, pixel));
            composite(&result, GOLD, coverage(abs(p.y) - 0.7, pixel));
        }
        let shaft = abs(length(vec2f(p.x, p.y - clamp(p.y, -6.0, -1.0))) - 3.5);
        let arc = abs(length(vec2f(p.x, max(0.0,p.y + 1.0))) - 7.0);
        let stem = max(abs(p.x), abs(p.y - 8.0) - 2.6);
        let base = max(abs(p.y - 10.0), abs(p.x) - 3.0);
        let mic = min(min(shaft, select(30.0, arc, p.y >= -2.0)),min(stem,base));
        let slash = max(abs(p.x-p.y)*0.707, length(p)-13.0);
        composite(&result, INK, coverage(min(slash, mic)-2.3, pixel));
        composite(&result, PEARL, coverage(mic-0.9, pixel));
        composite(&result, INK, coverage(slash-2.1, pixel));
        composite(&result, FIRE, coverage(slash-1.15, pixel));
    }
    let core = mix(mix(FIRE, work_hue, work), PEARL, done);

    let size = mix(10.5 + 4.0 * voice, 12.0 + sin(t * 2.0), work);
    if (state == -4) {
        let cross = max(abs(abs(p.x) - abs(p.y)) - 1.6, length(p) - 8.0);
        composite(&result, INK, coverage(cross - 1.0, pixel));
        composite(&result, FIRE, coverage(cross, pixel));
    } else if (state == -3) {
        flare(&result, p, size * done, core, pixel);
    }
    for (var i = 0; i < 4; i++) {
        let f = f32(i);
        let phi = f * 1.69 + t * (0.82 + 0.17 * f);
        let s = select(-1.0, 1.0, (i & 1) == 1);
        let pos = fract(t * (0.28 + 0.045 * f) + f * 0.37);
        let origin = vec2f(s * (12.0 + 104.0 * pos), (11.0 + 6.0 * sin(phi)) * cos(phi * 1.71 + f));
        if (state == -4 || silent) { break; }
        let amount = (0.56 + 0.44 * sin(phi * 2.7)) * sin(pos * 3.14159) * (1.0 - done);
        if (amount < 0.05) { continue; }
        flare(&result, p - origin, 0.8 + 3.6 * amount, mix(GOLD, PEARL, amount), pixel);
    }
    // Short work stays entirely pictorial. Leave an explicit state cue for
    // long jobs, errors and people who prefer a stationary animation.
    let show_stage = state == -4 || work_time >= 2.0 || (still && processing);
    if (show_stage || show_time) {
        let under = result;
        let label = select(state, output, hands_free);
        let clock = select(state, i32(work_time), processing);
        let line_pos = floor(point * 2.0) - vec2f(0.0, 12.0 * 2.0);
        if ((hands_free || show_stage) && show_time) {
            // Align the seam with the center. The glint and digits never
            // jitter sideways when the speaker chooses a different output.
            caption(&result, line_pos + vec2f(wisp_length(label) + 7.0, 0.0), label, GOLD);
            caption(&result, line_pos - vec2f(10.0, 0.0), clock, PEARL);
            let separator = length(line_pos - vec2f(0.0, 15.0));
            composite(&result, INK, sstep(4.0, 2.0, separator));
            composite(&result, GOLD, sstep(2.5, 1.0, separator));
        } else if (show_time) {
            caption(&result, line_pos + vec2f(floor(wisp_length(clock) * 0.5), 0.0), clock, PEARL);
        } else {
            caption(&result, line_pos + vec2f(floor(wisp_length(label) * 0.5), 0.0), label, PEARL);
        }
        if (state >= 0) { result = mix(under, result, u.glass.x); }
    }
    // The real surface is transparent. Fade the last scattered pixels before
    // the camera clearance or overlay boundary can cut a straight edge.
    return result * (u.opacity * sstep(31.0, 29.0, abs(point.y)));
}
