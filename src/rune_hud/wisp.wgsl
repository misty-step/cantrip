// The IBM Plex Sans strip from scripts/generate-readout.swift. Ten mixed-case
// labels, 10 tabular figures, a colon, an en dash and a slash. Row zero stores
// byte advances and 16-bit horizontal offsets. One texel is half a point.
@group(0) @binding(2) var<uniform> readout_mask: array<vec4u, 1024>;

fn readout_word(i: u32) -> u32 {
    return readout_mask[i / 4u][i % 4u];
}

fn wisp_length(value: i32) -> f32 {
    if (value == -11) { return 16.0 * u.wing.w; }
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
    if (value == -11) {
        // Six atlas indices per word, prepared once per request batch.
        let i = x / 16u;
        let glyph = (u32(u.wing[i / 6u]) >> (4u * (i % 6u))) & 15u;
        column = 816u + 16u * glyph + x % 16u;
    } else if (value < 0) {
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
        column = 816u + 16u * glyphs[index / 16u] + index % 16u;
    }
    let pos = 1024u * y + column;
    return f32((readout_word(pos / 8u) >> ((pos % 8u) * 4u)) & 15u);
}

const INK: vec3f = vec3f(0.055, 0.067, 0.082);
const PEARL: vec3f = vec3f(0.953, 0.937, 0.898);
const FIRE: vec3f = vec3f(0.910, 0.357, 0.227);
const GOLD: vec3f = vec3f(1.0, 0.744, 0.389);
const SLATE_BLUE: vec3f = vec3f(0.494, 0.635, 1.0);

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
    // Downsampling spreads the outline. Thin only its translucent fringe.
    let edge = select(mask.x, mask.x * (0.6 + 0.4*mask.x), count == 2u);
    composite(dst, INK, 0.94 * edge);
    composite(dst, color, mask.y);
}

fn divider(dst: ptr<function, vec4f>, p: vec2f) {
    let separator = length(p - vec2f(0.0, 15.0));
    composite(dst, INK, sstep(4.0, 2.0, separator));
    composite(dst, GOLD, sstep(2.5, 1.0, separator));
}

// Continuous light falling on a stationary ordered screen. The gap of a
// square opens first, then the whole cell disappears into transparent space.
fn threshold(cell: vec2i) -> f32 {
    // Manaburn’s 8 × 8 Bayer screen, interleaved by bit plane.
    let y = cell.y & 7;
    let r = (cell.x & 7) ^ y;
    let rank = ((r & 1) << 5u) | ((y & 1) << 4u) | ((r & 2) << 2u)
             | ((y & 2) << 1u) | ((r & 4) >> 1u) | ((y & 4) >> 2u);
    return (f32(rank) + 0.5) / 64.0;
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

fn flare_distance(q: vec2f) -> f32 {
    return max(q.x, q.y) + min(q.x, q.y) * (1.0 + 0.37 * max(q.x, q.y));
}

// A four-point, pixel-stepped flare with a hot centre and long fine tips.
fn flare(dst: ptr<function, vec4f>, p: vec2f, size: f32, hue: vec3f, pixel: f32) {
    if (size < 0.5 || max(abs(p.x), abs(p.y)) > size + 2.0) { return; }
    let q = abs(round(p)) * vec2f(1.18, 1.0);
    let r = flare_distance(q);
    // Extend the dark edge along the diagonals as well as the tips, so
    // the pale centre stays visible over white documents.
    let rim = sstep(4.0, 9.0, size);
    let outer = flare_distance(max(q - rim, vec2f(0.0)));
    let inner = sstep(size + 0.5, size - 0.7, r);
    composite(dst, INK, (0.65 + 0.21*rim) * sstep(size + 1.6, size - 0.3, outer));
    composite(dst, hue, inner);
    composite(dst, GOLD, rim * sstep(size * 0.93 + pixel, size * 0.78 - pixel, r));
    composite(dst, PEARL, sstep(size * 0.66 + pixel, size * 0.55 - pixel, r));
}

// Inverse-map a patch of ink through a turn, as in Manaburn's Currents.
// The turn falls off smoothly with distance, so one
// continuous stroke can curl back over itself without a separate particle.
fn eddy(point: vec2f, centre: vec2f, turn: f32) -> vec2f {
    let aspect = vec2f(0.49, 1.0);
    let v = (point - centre) * aspect;
    let angle = turn * exp(-dot(v, v) / 126.0);
    let c = cos(angle);
    let s = sin(angle);
    return centre + vec2f(c*v.x - s*v.y, s*v.x + c*v.y) / aspect;
}

fn currents(point: vec2f, t: f32, turn: f32) -> vec2f {
    if (turn <= 0.0) { return point; }
    let left = vec2f(-49.0 + 20.0*sin(0.97*t), 1.9*cos(1.23*t));
    let right = vec2f(43.0 + 18.0*cos(1.07*t), 2.5*sin(1.43*t));
    let sheet = point + vec2f(0.0, turn * 2.7*sin(0.062*point.x + 1.5*t));
    let ink = eddy(sheet, left, turn * (2.8 + 1.15*sin(1.74*t)));
    return eddy(ink, right, turn * (2.7 + 1.25*cos(1.39*t)));
}

// Three strands, in points above/below the centre of the field. The same
// clock drives each pose, even if a fast job skips a pose halfway through.
fn streams(x: f32, paper_x: f32, t: f32, amp: f32, speech: f32, edit: f32, save: f32) -> vec3f {
    let a = abs(x);
    let phase = 8.0*x - 1.5*t;
    let live = amp * (1.0 - 0.36 * exp(-6.0*a)) * vec3f(
        sin(phase) * (0.83 + 0.17*sin(12.0*x - t)),
        0.80*cos(6.0*x + 1.25*t),
        -0.57*sin(12.0*x - 1.82*t));

    // Two fine, open fans pull syllables toward a narrow, rolling seam.
    let seam = 2.6*sin(6.0*x - 1.8*t);
    let spread = 1.7 + 13.5*sstep(0.0, 0.55, a);
    let pull = 8.0*a + 2.5*t + 0.8*x;
    let fans = vec3f(seam) + spread * vec3f(
        0.58 + 0.42*sin(pull),
        -0.58 - 0.42*sin(pull + 1.7),
        0.42*cos(pull + 2.0*x));

    // Two strokes turn in the cross-draft. A loose thread brushes across
    // the turns in undistorted paper coordinates.
    let drift = 3.5*sin(4.2*x - 1.26*t) + 1.5*cos(7.1*x + 0.75*t);
    let weave = vec3f(
        drift + 5.8*sin(5.9*x + 1.8*t),
        drift + 6.6*cos(5.6*x - 1.45*t),
        8.7*sin(0.061*paper_x - 2.35*t) + 3.4*cos(0.11*paper_x + 1.06*t));
    let ripple = 8.5*vec3f(sin(phase), cos(7.0*x + t), 0.52*sin(phase*1.5));
    return live*(1.0 - speech - edit - save) + fans*speech + weave*edit + ripple*save;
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
    let landed = state == -3;
    let done = sstep(0.0, 1.0, u.glass.z);
    let saving = u.glass.w > 0.5;
    let fail = f32(state == -4);
    let processing = state == -1 || state == -2 || state == -9;
    let work_time = select(0.0, u.field.w, processing);
    let output = i32(u.field.y);
    let hands_free = state >= 0 && output <= -5;
    let show_time = (state >= 0 && u.glass.x > 0.0) || work_time >= 5.0;
    let silent = state >= 0 && output == -10;
    let save = work * f32(saving);
    let edit = (work - save) * sstep(0.0, 1.0, u.glow);
    let speech = work - save - edit;
    let p = point + vec2f(0.0, 6.0);
    if (abs(p.x) > 143.0 || abs(point.y) > 31.0) { return vec4f(0.0); }
    var result = vec4f(0.0);
    // Centre the ordered screen's odd-sized cells on physical pixels.
    // Only the ink moves.
    let pitch = select(1.0, 3.0, u.backing_scale >= 1.5) * pixel;
    let grid = p - vec2f(0.5 * pixel);
    let cell = vec2i(round(grid / pitch));
    if (!silent && done < 1.0) {
        let q = vec2f(cell) * pitch;
        let ink = currents(q, t, edit * (1.0 - done));
        let x = ink.x / (110.0 - 8.0*save);
        var trail = 0.0;
        if (!still && work < 1.0) { trail = wake(x) * (1.0 - work); }
        let paths = streams(x, q.x, t, 8.0 + 10.0*voice + 2.0*trail, speech, edit, save);
        let sample_y = vec3f(ink.yy, mix(ink.y, q.y, edit));
        let dist = abs(paths * (1.0 - done) - sample_y);
        let d = min(min(dist.x, dist.y), dist.z + 0.65);

        // A travelling ridge of ink and the finer lines it sheds.
        // Blend the light, never the angles. Even after an hour the
        // transition between two travelling waves must not spin through time.
        let across = cos(10.0*x - 3.0*t + 0.10*ink.y);
        let inward = cos(11.0*abs(x) + 5.0*t + 0.10*ink.y);
        let front = 0.5 + 0.5*mix(across, inward, speech);
        let width = 2.9 + 1.55*front + trail - 0.94*speech;
        let body = sstep(width, 0.0, d);
        let mist = sstep(2.55*width, 0.0, d) * 0.34;
        let line = sstep(1.65, 0.0, d);
        let offset = 3.0 + 1.8*front;
        let echo = sstep(1.38, 0.0, abs(min(dist.x, dist.y) - offset));
        let silk = line*0.58 + body*0.57 + mist;
        let light = silk*(1.0 + 0.42*front*front) + echo*(0.57*speech + 0.37*edit);
        let edge_x = abs(q.x)/110.0;
        let extent = sstep(1.16, 0.52, edge_x) * sstep(20.0, 15.0, abs(q.y + 1.0));
        let volume = mix(0.73 + 0.46*sqrt(level), 1.0, work);
        // A warm pulse travels from the tips into the final spark.
        let rim = edge_x - 1.24*(1.0 - done);
        let retreat = sstep(0.14, -0.19, rim) * sstep(1.0, 0.86, done);
        let gathering = sstep(0.25, 0.0, abs(rim)) * sstep(0.0, 0.35, done);
        let density = light * extent * volume * retreat * (1.0 - 0.24*done - 0.85*fail - 0.06*edit);
        let gate = threshold(cell);
        let tile = sstep(gate - 0.13, gate + 0.16, density) * sstep(0.0, 0.10, density);
        let edge = max(abs(grid.x - q.x), abs(grid.y - q.y));
        let block = coverage(edge - pitch * min(0.50, 0.14 + density*0.245 + 0.18*done), pixel*0.48);
        let aura = min(1.0, (mist + 0.66*body + 0.30*line) * extent * retreat);
        let color = mix(FIRE, SLATE_BLUE, sstep(-1.0, 1.0, min(dist.x, dist.z) - dist.y));
        let tone = mix(color, SLATE_BLUE, 0.34*speech);
        let warm = mix(tone, GOLD, mix(0.85*save + 0.24*edit, 1.0, max(done, gathering)));
        let hot = mix(warm, mix(GOLD, PEARL, sstep(0.92, 1.65, density)), sstep(0.61, 1.56, density));
        composite(&result, INK, 0.98*aura);
        composite(&result, warm, 0.16*aura);
        composite(&result, INK, tile * 0.64*extent);
        composite(&result, hot, tile * block * sstep(0.0, 0.22, extent));
    }
    if (silent) {
        // A still, broken trace with a crossed microphone. Neither the
        // passive animation nor stale gain can imply live input here.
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
    if (state == -4) {
        let cross = max(abs(abs(p.x) - abs(p.y)) - 1.6, length(p) - 8.0);
        composite(&result, INK, coverage(cross - 1.0, pixel));
        composite(&result, FIRE, coverage(cross, pixel));
    } else if (landed) {
        let size = 14.0*sstep(0.10, 0.70, done) - 3.0*sstep(0.70, 1.0, done);
        flare(&result, p, size, FIRE, pixel);
    }
    for (var i = 0; i < 4; i++) {
        if (state == -4 || silent || done >= 1.0 || speech >= 1.0) { break; }
        let f = f32(i);
        let phi = f * 1.69 + t * (0.82 + 0.17 * f);
        let s = select(-1.0, 1.0, (i & 1) == 1);
        let age = fract(t * (0.28 + 0.045 * f) + f * 0.37);
        let origin = vec2f(s * (12.0 + 104.0 * age), (11.0 + 6.0 * sin(phi)) * cos(phi * 1.71 + f));
        let amount = (0.56 + 0.44 * sin(phi * 2.7)) * sin(age * 3.14159) * (1.0 - done) * (1.0 - speech);
        flare(&result, p - origin, 4.5 * amount, mix(GOLD, PEARL, amount), pixel);
    }
    // Short work stays entirely pictorial. Leave an explicit state cue for
    // long jobs, errors and people who prefer a stationary animation.
    let parts = processing && u.wing.w > 0.0;
    let show_stage = parts || state == -4 || work_time >= 2.0 || (still && processing);
    if (show_stage || show_time) {
        let under = result;
        let label = select(state, output, hands_free);
        let clock = select(state, i32(work_time), processing);
        let line_pos = floor(point * 2.0) - vec2f(0.0, 12.0 * 2.0);
        if (parts) {
            // One baseline across a full batch and the last partial batch.
            let count_width = wisp_length(-11);
            let tail = select(0.0, 17.0 + wisp_length(clock), show_time);
            let start = line_pos + vec2f(floor((wisp_length(label) + 17.0 + count_width + tail) * 0.5), 0.0);
            let count = start - vec2f(wisp_length(label) + 17.0, 0.0);
            caption(&result, start, label, GOLD);
            divider(&result, count + vec2f(10.0, 0.0));
            caption(&result, count, -11, PEARL);
            if (show_time) {
                let timer = count - vec2f(count_width + 17.0, 0.0);
                divider(&result, timer + vec2f(10.0, 0.0));
                caption(&result, timer, clock, PEARL);
            }
        } else if ((hands_free || show_stage) && show_time) {
            // Align the seam with the center. The glint and digits never
            // jitter sideways when the speaker chooses a different output.
            caption(&result, line_pos + vec2f(wisp_length(label) + 7.0, 0.0), label, GOLD);
            caption(&result, line_pos - vec2f(10.0, 0.0), clock, PEARL);
            divider(&result, line_pos);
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
