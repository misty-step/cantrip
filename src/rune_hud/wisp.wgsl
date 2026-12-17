// Instrument Serif labels and IBM Plex Mono figures from scripts/generate-readout.swift. Ten mixed-case
// labels, 10 tabular figures, a colon, an en dash and a slash. Row zero stores
// byte advances and 16-bit horizontal offsets. One texel is half a point.
@group(0) @binding(2) var<uniform> readout_mask: array<vec4u, 1024>;

fn readout_word(i: u32) -> u32 {
    return readout_mask[i / 4u][i % 4u];
}

// 13 figure cells at the end of each atlas row. The clock uses a half
// cell for each colon, and tabular figures for every other position.
const CELL: u32 = 14u;
const FIGURES: u32 = 1024u - 13u * CELL;

fn wisp_length(value: i32) -> f32 {
    if (value == -11) { return f32(CELL) * u.wing.w; }
    if (value < 0) {
        let i = u32(-1 - value);
        return f32((readout_word(i / 4u) >> ((i % 4u) * 8u)) & 255u);
    }
    if (value >= 360000) { return 8.0 * f32(CELL); }
    if (value >= 36000) { return 7.0 * f32(CELL); }
    if (value >= 3600) { return 6.0 * f32(CELL); }
    return 4.5 * f32(CELL);
}

fn readout_texel(x: u32, y: u32, value: i32) -> f32 {
    var column = x;
    if (value == -11) {
        // Six atlas indices per word, prepared once per request batch.
        let i = x / CELL;
        let glyph = (u32(u.wing[i / 6u]) >> (4u * (i % 6u))) & 15u;
        column = FIGURES + CELL * glyph + x % CELL;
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
        var index = x + 8u * CELL - u32(wisp_length(value));
        if (index >= 3u * CELL) { index += select(CELL / 2u, CELL / 4u, index < 3u * CELL + CELL / 2u); }
        if (index >= 6u * CELL) { index += select(CELL / 2u, CELL / 4u, index < 6u * CELL + CELL / 2u); }
        column = FIGURES + CELL * glyphs[index / CELL] + index % CELL;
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

// Keep the centerline fixed. The mode and the clock occupy opposite ends
// of the field. Parts can use the full 15-character atlas without clipping.
fn margins(state: i32) -> vec2f {
    let recording = state >= 0;
    // The completed job keeps its last stage's margins on the first frame.
    // Release them over the same interval as the check mark gathers.
    let working = state == -1 || state == -2 || state == -9 || state == -3;
    let parts = working && u.wing.w > 0.0;
    let left = select(64.0, 78.0, working);
    let right = max(64.0, 8.0 + 7.0*u.wing.w);
    let clock = recording || (working && u.field.w >= 5.0);
    let label = working || u.field.y <= -5.0;
    let alpha = select(sstep(0.0, 1.0, u.glass.x), 1.0, parts);
    return vec2f(left*f32(label), right*f32(parts || clock)) * alpha * sstep(0.8, 0.0, u.glass.z);
}

// Listening wanders. Recognition draws two fans of thin lines toward
// a narrow central thread. Leave their ends open, even when frozen.
fn recognition(x: f32, k: f32, t: f32, lift: f32) -> vec2f {
    let v = abs(x);
    let fan = 2.0 + sstep(0.05, 0.9, v)*(17.5 + 1.4*sin(v*7.0 + t*1.9));
    let strand = k*0.5 - 1.0 + 0.10*sin(t*2.2 + v*9.0 + k*1.7);
    return vec2f(x*135.0, fan*strand + lift * (0.12 + 0.26*v) + 1.4*sin(x*8.0 - t));
}

// Travel all the way round a folded loop. The open counterforms survive
// Reduce Motion. Slightly different radii let the three inks overtake one another.
fn editing(phase: f32, k: f32, t: f32, lift: f32) -> vec2f {
    let a = TAU*phase;
    let x = sin(a);
    let depth = cos(a);
    let r = 108.0 + 8.0*sin(t*1.4 + k*1.9) + 0.74*lift;
    let h = 16.0 + 2.8*sin(t*1.2 - x*2.4 + k*2.1);
    let tilt = 2.8*sin(t*1.7 + k) + lift*0.34;
    return vec2f(x*r + depth*lift*0.55, sin(2.0*a)*h + x*tilt + lift*0.35);
}

// Three staggered ripples expand from the same point. Fade the outer
// grains before the phase wraps so the next ripple has no visible seam.
fn saving(phase: f32, k: f32, t: f32, lift: f32) -> vec3f {
    let age = fract(t*0.43 + k/3.0);
    let a = TAU*phase;
    let r = age*0.83 + 0.17;
    let position = vec2f((r*129.0 + 0.63*lift)*cos(a), (r*22.5 + 0.26*lift)*sin(a));
    return vec3f(position, sstep(0.0, 0.13, age)*sstep(1.0, 0.65, age));
}

// Stipple — the three filaments from the 288 × 46 Current Studio proof.
// A grain travels with its filament for the entire take. Draw one triangle
// per grain, so the cost of a pixel is local even on high-density displays.
struct StippleVaryings {
    @builtin(position) position: vec4f,
    @location(0) offset: vec2f,
    @location(1) color: vec4f,
    @location(2) radius: f32,
}

// Generated by scripts/stipple.py. Edit the shared signal there.
const GRAINS: u32 = 2110u;
const CUTOFF: f32 = 0.16;

fn grain_seed(index: u32, salt: u32) -> f32 {
    let state = (index * 6u + salt) * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return f32((word >> 22u) ^ word) / 4294967296.0;
}

fn grain_phase(i: u32, t: f32) -> f32 {
    let rate = grain_seed(i, 2u);
    let speed = 0.068 + rate * 0.067;
    return fract(grain_seed(i, 1u) + speed * t);
}

fn grain_live(i: u32, x: f32, t: f32, voice: f32) -> f32 {
    let k = f32(i % 3u);
    let trace = vec3f(sin(8.4 * x - 1.8 * t + 0.45 * sin(t + 7.0 * x)), 0.85 * cos(6.2 * x + 1.4 * t), 0.57 * sin(1.4 * t + 7.0 * x + 2.1 * k))[i % 3u];
    return (7.0 + 10.0 * voice) * trace;
}

fn grain_position(i: u32, x: f32, t: f32, path: f32) -> vec2f {
    let a = 1.0 - x * x;
    let k = f32(i % 3u);
    let l1 = grain_seed(i, 4u);
    let l2 = grain_seed(i, 5u);
    let l3 = grain_seed(i, 6u);
    let lift = (l1 + l2 + l3 - 1.5) * 10.0;
    let wake = sin(6.0 * x - 1.45 * t + k) * a;
    return vec2f(x * 137.0 + wake * (13.0 + lift), a * (0.72 * path + wake * 4.2 + lift * (0.34 + 0.65 * abs(wake))));
}

fn grain_radius(i: u32, x: f32, t: f32, py: f32, incoming: bool) -> f32 {
    let a = 1.0 - x * x;
    let pulse = select(cos(x * 11.0 - t * 3.2), cos(abs(x) * 13.0 + t * 4.3), incoming);
    let seed = grain_seed(i, 3u);
    let edge = clamp((23.0 - abs(py)) * 0.33, 0.0, 1.0);
    return (0.28 + seed * seed * seed * 0.82) * min(1.0, a * 2.2) * edge * (0.95 + 0.39 * pulse);
}
// End Stipple

@vertex
fn stipple_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> StippleVaryings {
    return stipple(vertex, index, false);
}

@vertex
fn meeting_vertex(@builtin(vertex_index) vertex: u32, @builtin(instance_index) index: u32) -> StippleVaryings {
    return stipple(vertex, index, true);
}

fn stipple(vertex: u32, index: u32, meeting: bool) -> StippleVaryings {
    let state = i32(u.ears.w);
    let still = u.field.x < 0.0;
    let t = select(u.field.x, 1.15, still);
    let level = sqrt(clamp(u.field.z, 0.0, 1.0));
    let voice = select(level, 0.7, still);
    // Preserve level feedback without moving the dots under Reduce Motion.
    let intensity = select(1.0, 0.56 + level * 0.44, still && state >= 0);
    let work = sstep(0.0, 1.0, u.glass.y);
    let save = work * f32(u.glass.w > 0.5);
    let edit = (work - save) * sstep(0.0, 1.0, u.glow);
    let speech = work - save - edit;
    let finish = max(sstep(0.0, 1.0, u.glass.z), f32(state == -4));

    // Blend two flows rather than reversing the right half in place. Both
    // clocks stay continuous even when recognition starts hours into a take.
    let incoming = index >= GRAINS;
    let inward = speech * (1.0 - finish);
    let weight = select(1.0 - inward, inward, incoming);
    if (weight <= 0.0) { return StippleVaryings(); }
    let i = index % GRAINS;
    let k = f32(i % 3u);
    let p = grain_phase(i, t);
    let side = select(-1.0, 1.0, i % 2u == 1u);
    let x = select(2.0 * p - 1.0, side * (1.0 - p), incoming);
    let v = abs(x);
    let lift = 10.0*(grain_seed(i, 4u) + grain_seed(i, 5u) + grain_seed(i, 6u) - 1.5);
    var position = grain_position(i, x, t, grain_live(i, x, t, voice)) * (1.0 - work);
    var ripple = vec3f(0.0);
    if (speech > 0.0) { position += speech * recognition(x, f32(i % 5u), t, lift); }
    if (edit > 0.0) { position += edit * editing(p, k, t, lift); }
    if (save > 0.0) {
        ripple = saving(p, k, t, lift);
        position += save * ripple.xy;
    }

    let failed = state == -4;
    let trails = select(2.0*sin(x*9.0 - t*2.0 + k), (k - 1.0)*12.0*(1.0 - v), failed);
    position = mix(position, vec2f(x*114.0, trails + 0.37*lift), finish);
    let inset = select(16.0, 37.0, failed);
    let gap = mix(1.0, sstep(inset, inset + 14.0, abs(position.x)), finish);
    // Closed orbits have no endpoints. Move the taper away from their seam.
    let closed = (edit + save) * (1.0 - finish);
    let taper = mix(x, 0.38*sin(p*TAU), closed);
    let radius = grain_radius(i, taper, t, position.y, incoming) * gap * (1.0 - 0.12*closed)
        * select(1.0, min(1.0, v*20.0), incoming) * mix(1.0, ripple.z, save*(1.0 - finish));
    if (radius < CUTOFF) { return StippleVaryings(); }

    let live_ink = array<vec3f, 3>(FIRE, SLATE_BLUE, GOLD)[i % 3u];
    let speech_ink = select(SLATE_BLUE, PEARL, i % 5u == 2u);
    let edit_ink = array<vec3f, 3>(FIRE, PEARL, GOLD)[i % 3u];
    let save_ink = mix(GOLD, FIRE, k*0.22);
    let ink = live_ink*(1.0 - work) + speech_ink*speech + edit_ink*edit + save_ink*save;
    let color = mix(ink, select(GOLD, FIRE, failed), finish);

    // Reflow the composition around its annotations. A meeting lives in
    // a separate window with its own clock and always uses the full print.
    let scale = max(u.scale, 0.001) * max(u.plate_layout.z, 0.01) * u.backing_scale;
    let rails = margins(state);
    let span = 1.0 - (rails.x + rails.y) / 288.0;
    let centre = vec2f(position.x*span + (rails.x - rails.y)*0.5, position.y);
    var centre_px = u.plate_layout.xy * u.backing_scale + centre * scale;
    var r = radius * scale;
    if (meeting) {
        // Use the whole listening band, centered independently of the
        // tabular timer. The short axis has no caption clearance to reserve.
        centre_px = position * u.resolution / vec2f(288.0, 46.0);
        r = radius * u.backing_scale * 0.67;
    }
    let offset = array<vec2f, 3>(vec2f(0.0, -2.0), vec2f(-1.733, 1.0), vec2f(1.733, 1.0))[vertex] * (r + 1.2);
    let ndc = (centre_px + offset) * vec2f(2.0, -2.0) / u.resolution;
    return StippleVaryings(vec4f(ndc, 0.0, 1.0), offset, vec4f(color, weight*u.opacity*intensity), r);
}

@fragment
fn stipple_fragment(grain: StippleVaryings) -> @location(0) vec4f {
    let d = length(grain.offset) - grain.radius;
    var result = vec4f(0.0);
    // A fine keyline keeps the lightest grains visible over a white document.
    composite(&result, INK, 0.50*coverage(d - 0.54, 0.6));
    composite(&result, grain.color.rgb, coverage(d, 0.6));
    return for_target(result * grain.color.a);
}

// The second draw carries the stationary signs and readout above the grains.
fn wisp(point: vec2f, pixel: f32) -> vec4f {
    let state = i32(u.ears.w);
    let output = i32(u.field.y);
    let silent = state >= 0 && output == -10;
    let p = point;
    if (abs(p.x) > 143.0 || abs(p.y) > 31.0) { return vec4f(0.0); }
    var result = vec4f(0.0);
    if (silent) {
        // The broken trace stays still. No stale gain can imply live input.
        let index = round(abs(p.x) / 2.6);
        if (index > 6.0 && index < 29.0 && i32(index) % 4 != 0) {
            let d = length(vec2f(abs(p.x) - 2.6*index, p.y));
            composite(&result, INK, coverage(d - 1.42, pixel*0.6));
            composite(&result, GOLD, coverage(d - 0.82, pixel*0.6));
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
    if (state == -4 || state == -3) {
        let error_icon = p + vec2f(20.0, 0.0);
        let cross = min(segment(error_icon, vec2f(-5.0), vec2f(5.0), 1.1),
            segment(error_icon, vec2f(-5.0, 5.0), vec2f(5.0, -5.0), 1.1));
        let joint = vec2f(-2.5, 5.5);
        let check = min(segment(p, vec2f(-8.0, 0.0), joint, 1.2),
            segment(p, joint, vec2f(8.5, -6.0), 1.2));
        let d = select(check, cross, state == -4);
        let opacity = select(sstep(0.1, 0.7, u.glass.z), 1.0, state == -4);
        composite(&result, INK, coverage(d - 1.0, pixel)*opacity);
        composite(&result, select(PEARL, FIRE, state == -4), coverage(d, pixel)*opacity);
    }
    let working = state == -1 || state == -2 || state == -9;
    let parts = working && u.wing.w > 0.0;
    let clock = select(state, i32(u.field.w), working);
    let timer = state >= 0 || (working && clock >= 5);
    let alpha = select(sstep(0.35, 1.0, u.glass.x), 1.0, parts);
    if (state == -4) {
        caption(&result, floor(p*2.0) + vec2f(16.0, 16.0), state, PEARL);
    } else if (alpha > 0.0 && (working || state >= 0)) {
        let under = result;
        let label = select(output, state, working);
        let picker = u.glass.w < -0.5;
        let pos = floor(p*2.0) + vec2f(0.0, 16.0);
        if (working || output <= -5) {
            let center = select(-112.0, -105.0, working);
            let offset = floor(wisp_length(label)*0.5) + select(0.0, 10.0, picker);
            caption(&result, pos + vec2f(offset - 2.0*center, 0.0), label, PEARL);
            if (picker) {
                let tip = p - vec2f(center + offset*0.5 - 7.0, 1.8);
                let chevron = segment(vec2f(abs(tip.x), tip.y), vec2f(0.0), vec2f(3.0, -3.0), 0.75);
                composite(&result, INK, coverage(chevron - 1.25, pixel));
                composite(&result, GOLD, coverage(chevron, pixel));
            }
        }
        let right = 288.0 - max(64.0, 8.0 + 7.0*u.wing.w);
        if (parts) {
            let count = pos - vec2f(right - floor(wisp_length(-11)*0.5), select(0.0, 14.0, timer));
            caption(&result, count, -11, select(SLATE_BLUE, GOLD, state == -2));
        }
        if (timer) {
            let time = pos - vec2f(right - floor(wisp_length(clock)*0.5), select(0.0, -14.0, parts));
            caption(&result, time, clock, PEARL);
        }
        result = mix(under, result, alpha);
    }
    // The real surface is transparent. Fade the last scattered pixels before
    // the camera clearance or overlay boundary can cut a straight edge.
    return result * (u.opacity * sstep(31.0, 29.0, abs(point.y)));
}
