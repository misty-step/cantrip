// Five by seven. Read four columns low byte first, then the fifth column.
// Keep a tabular advance for all digits and a narrower colon.
const GLYPH_A = vec2u(0x0909097eu, 0x7eu);
const GLYPH_C = vec2u(0x4141413eu, 0x22u);
const GLYPH_D = vec2u(0x4141417fu, 0x3eu);
const GLYPH_E = vec2u(0x4949497fu, 0x41u);
const GLYPH_F = vec2u(0x0909097fu, 0x01u);
const GLYPH_I = vec2u(0x417f4100u, 0x00u);
const GLYPH_L = vec2u(0x4040407fu, 0x40u);
const GLYPH_N = vec2u(0x3008067fu, 0x7fu);
const GLYPH_O = vec2u(0x4141413eu, 0x3eu);
const GLYPH_R = vec2u(0x2919097fu, 0x46u);
const GLYPH_S = vec2u(0x49494946u, 0x31u);
const GLYPH_T = vec2u(0x017f0101u, 0x01u);
const GLYPH_U = vec2u(0x4040403fu, 0x3fu);
const GLYPH_V = vec2u(0x3040300fu, 0x0fu);
const GLYPH_W = vec2u(0x4038403fu, 0x3fu);
const GLYPH_X = vec2u(0x14081463u, 0x63u);

fn wisp_length(value: i32) -> f32 {
    if (value >= 360000) { return 47.0; }
    if (value >= 36000) { return 41.0; }
    if (value >= 3600) { return 35.0; }
    if (value >= 0) { return 26.0; }
    switch value {
        case -5, -7: { return 29.0; } // AUDIO, CLEAN
        case -6: { return 17.0; } // RAW
        case -8: { return 41.0; } // ELEVATE
        default: { return 23.0; } // Processing stage
    }
}

// Readout and field codes from wisp.rs. Whole seconds display as MM:SS,
// H:MM:SS or HH:MM:SS. The clock's origin stays put through mode changes.
fn wisp_glyph(cell: u32, value: i32) -> vec2u {
    let colon = vec2u(0x00220000u, 0x00u);
    if (value < 0) {
        let labels = array<vec2u, 40>(
            GLYPH_T, GLYPH_E, GLYPH_X, GLYPH_T,
            GLYPH_E, GLYPH_D, GLYPH_I, GLYPH_T,
            GLYPH_D, GLYPH_O, GLYPH_N, GLYPH_E,
            GLYPH_F, GLYPH_A, GLYPH_I, GLYPH_L,
            GLYPH_A, GLYPH_U, GLYPH_D, GLYPH_I, GLYPH_O,
            GLYPH_R, GLYPH_A, GLYPH_W,
            GLYPH_C, GLYPH_L, GLYPH_E, GLYPH_A, GLYPH_N,
            GLYPH_E, GLYPH_L, GLYPH_E, GLYPH_V, GLYPH_A, GLYPH_T, GLYPH_E,
            GLYPH_S, GLYPH_A, GLYPH_V, GLYPH_E);
        let base = array<u32, 9>(0u, 4u, 8u, 12u, 16u, 21u, 24u, 29u, 36u);
        return labels[base[u32(-1 - value)] + cell];
    }
    let digits = array<vec2u, 10>(
        GLYPH_O, vec2u(0x407f4200u, 0x00u), vec2u(0x49516142u, 0x46u),
        vec2u(0x49494941u, 0x36u), vec2u(0x7f121418u, 0x10u),
        vec2u(0x4949494fu, 0x31u), vec2u(0x4949493eu, 0x30u),
        vec2u(0x05097101u, 0x03u), vec2u(0x49494936u, 0x36u),
        vec2u(0x49494906u, 0x3eu));
    let n = u32(value);
    let h = n / 3600u;
    let m = n / 60u % 60u;
    let stamp = array<vec2u, 9>(
        digits[h / 100u % 10u], digits[h / 10u % 10u], digits[h % 10u], colon,
        digits[m / 10u], digits[m % 10u], colon, digits[n / 10u % 6u], digits[n % 10u]);
    return stamp[cell];
}

// Retrieve one vertical strip. The two spare bits above and below the
// seven rows are space for the dark ink following the contours.
fn wisp_column(px: f32, value: i32) -> u32 {
    let width = wisp_length(value);
    if (px < 0.0 || px >= width) { return 0u; }
    var x = u32(px);
    if (value >= 0) {
        // Right-align the time in HHH:MM:SS, skipping three empty
        // columns per colon to give punctuation a narrower advance.
        x += u32(47.0 - width);
        if (x >= 18u) { x += select(3u, 1u, x < 21u); }
        if (x >= 36u) { x += select(3u, 1u, x < 39u); }
    }
    let column = x % 6u;
    if (column == 5u) { return 0u; }
    let glyph = wisp_glyph(x / 6u, value);
    if (column == 4u) { return glyph.y << 2u; }
    return ((glyph.x >> (column * 8u)) & 127u) << 2u;
}

// Contrast travels with each glyph, so a bright editor and a dark desktop
// both work without a background plate.
const INK: vec3f = vec3f(0.101, 0.067, 0.130);
const PEARL: vec3f = vec3f(1.0, 0.966, 0.820);
const FIRE: vec3f = vec3f(1.0, 0.326, 0.147);
const GOLD: vec3f = vec3f(1.0, 0.704, 0.289);
const IRIS: vec3f = vec3f(0.601, 0.541, 1.0);

fn caption(dst: ptr<function, vec4f>, p: vec2f, value: i32, color: vec3f) {
    if (p.x < -2.0 || p.x >= wisp_length(value) + 2.0 || p.y < -2.0 || p.y >= 9.0) { return; }
    let bit = 1u << u32(p.y + 2.0);
    let face = wisp_column(p.x, value);
    let sides = wisp_column(p.x - 1.0, value) | face | wisp_column(p.x + 1.0, value);
    let stroke = sides | (sides >> 1u) | (sides << 1u);
    let outer = wisp_column(p.x - 2.0, value) | stroke | wisp_column(p.x + 2.0, value);
    let shade = outer | (outer >> 1u) | (outer << 1u);
    // A second, softer step keeps editor text out of the counters.
    composite(dst, INK, select(0.60 * f32((shade & bit) != 0u), 0.98, (stroke & bit) != 0u));
    composite(dst, color, f32((face & bit) != 0u));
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
    // Contract from the last visible shape, even if the job was shorter
    // than its formation time. The stage clock continues through the fade.
    let done = sstep(0.0, 0.29, u.glass.z);
    let gather = 1.0 - 0.93 * done;
    let saving = u.glass.w > 0.5;
    let fail = f32(state == -4);
    let processing = state == -1 || state == -2 || state == -9;
    let work_time = select(0.0, u.field.w, processing);
    let output = i32(u.field.y);
    let hands_free = state >= 0 && output <= -5;
    let show_time = (state >= 0 && u.glass.x > 0.0) || work_time >= 5.0;
    // Keep the spark still as the caption comes and goes.
    let p = point + vec2f(0.0, 4.0);
    if (abs(p.x) > 143.0 || abs(point.y) > 31.0) { return vec4f(0.0); }
    // Smaller screens use two whole pixels per square. Retina displays
    // resolve the finer three-pixel screen at 1.5 points.
    let pitch = select(2.0, 1.5, u.backing_scale >= 1.5);
    let cell = vec2i(round(p / pitch));
    let q = vec2f(cell) * pitch;
    let gate = threshold(cell);
    let reach = select(41.0 + 13.0 * edit, 32.0, saving);
    let radius = mix(91.0 + 22.0 * voice, reach, work) * gather * (1.0 - 0.56 * fail);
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
    // The outer tips curl in ahead of the centre. A direct file save
    // traces a compact diamond, skipping the transcription orbit.
    let curl = sstep(0.0, 1.0, work + 1.45 * (min(a, 1.0) - 0.5) * work * (1.0 - work));
    let arc = select(sqrt(max(0.0, 1.0 - x * x)), 1.34 * max(0.0, 1.0 - a), saving);
    let slope = select((9.0 - 2.5 * edit) * sin(t * 1.95), 0.0, saving);
    let tilt = slope * x;
    let turn = mix(1.0, x * 2.08, edit);
    let top = tilt - 12.0 * arc * turn;
    let bottom = tilt + 12.0 * arc * turn;
    let paths = mix(vec3f(y1, y2, y3), vec3f(top, bottom, -tilt + 6.0 * sin(-t * 3.1 + 2.25 * x)), curl) * gather;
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
    let density = (line + body + mist) * extent * volume * (1.0 - 0.85 * fail) * (1.0 - done);
    let tile = sstep(gate - 0.13, gate + 0.16, density) * sstep(0.0, 0.10, density);
    let edge = max(abs(p.x - q.x), abs(p.y - q.y));
    let block = coverage(edge - pitch * min(0.51, 0.253 + density * 0.24), pixel * 0.38);
    var result = vec4f(0.0);
    let aura = min(1.0, (mist + 0.55 * body + 0.27 * line) * extent);
    let color = mix(FIRE, IRIS, sstep(0.49, 1.07, fold + (dist.x - dist.y) * 0.074));
    let work_hue = select(mix(IRIS, GOLD, edit), GOLD, saving);
    let tone = mix(color, work_hue, work * 0.74);
    let hot = mix(tone, mix(GOLD, PEARL, sstep(0.85, 1.43, density)), sstep(0.42, 1.38, density));
    composite(&result, INK, 0.98 * aura);
    composite(&result, tone, 0.23 * aura);
    composite(&result, INK, tile * 0.64 * extent);
    composite(&result, hot, tile * block * sstep(0.0, 0.22, extent));
    let focus = vec2f(0.0, mix(2.5 * sin(t * 1.6) - 2.5 * sin(t * 1.1), 0.0, work)) * gather;
    let core = mix(mix(FIRE, work_hue, work), PEARL, done);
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
        let oy = select(cos(angle) * mix(1.0, ox * 2.08, edit),
                        sign(cos(angle)) * 1.34 * (1.0 - abs(ox)), saving);
        let orbit = vec2f(reach * ox, slope * ox + 12.0 * oy);
        let at = mix(origin, orbit, work) * gather;
        if (state == -4) { break; }
        let amount = (0.56 + 0.44 * sin(phi * 2.7)) * mix(sin(pos * 3.14159), 1.0, work) * (1.0 - done);
        if (amount < 0.05) { continue; }
        flare(&result, p - at, 0.8 + 3.6 * amount, mix(GOLD, PEARL, amount), pixel);
    }
    // Short work stays entirely pictorial. Leave an explicit state cue for
    // long jobs, errors and people who prefer a stationary animation.
    let show_stage = state == -4 || work_time >= 2.0 || (still && processing);
    if (show_stage || show_time) {
        let under = result;
        let label = select(state, output, hands_free);
        let clock = select(state, i32(work_time), processing);
        let line_pos = (point - vec2f(0.0, 16.5)) / 1.5;
        if ((hands_free || show_stage) && show_time) {
            // Align the seam with the spark. The glint and digits never
            // jitter sideways when the speaker chooses a different output.
            caption(&result, line_pos + vec2f(wisp_length(label) + 6.0, 0.0), label, GOLD);
            caption(&result, line_pos - vec2f(6.0, 0.0), clock, PEARL);
            let spark = abs(line_pos - vec2f(0.0, 3.5));
            composite(&result, INK, coverage(spark.x + spark.y - 2.25, pixel));
            composite(&result, PEARL, coverage(spark.x + spark.y - 1.25, pixel));
        } else if (show_time) {
            caption(&result, line_pos + vec2f(wisp_length(clock) * 0.5, 0.0), clock, PEARL);
        } else {
            caption(&result, line_pos + vec2f(wisp_length(label) * 0.5, 0.0), label, PEARL);
        }
        if (state >= 0) { result = mix(under, result, u.glass.x); }
    }
    // The real surface is transparent. Fade the last scattered pixels before
    // the camera clearance or overlay boundary can cut a straight edge.
    return result * (u.opacity * sstep(31.0, 29.0, abs(point.y)));
}
