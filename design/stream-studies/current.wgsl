// Study patch inside stipple(). One phase per grain from one tip to
    // the other. A change of stage never resets or reverses its travel.
    if (index >= GRAINS) { return StippleVaryings(); }
    let i = index;
    let k = f32(i % 3u);
    let p = grain_phase(i, t);
    let x = p * 2.0 - 1.0;
    let envelope = 1.0 - x*x;
    let lift = (grain_seed(i, 4u) + grain_seed(i, 5u) + grain_seed(i, 6u) - 1.5) * 10.0;
    let seed = grain_seed(i, 3u);
    let salt = grain_seed(i, 2u);
    let lane = k * 2.0944;
    let noise = 0.8*sin(3.4*x - t*1.1) + 0.37*sin(5.0*x - t*1.62 + lane);
    let swell = (0.5 + 0.5*sin(5.6*x - 2.15*t + noise));
    let wave = sin(5.7*x - t*1.9 + lane + noise);
    let lead = sin(4.9*x - t*1.58 + 0.75*sin(4.3*x - t*1.44));
    let air = sin(2.7*x - t*0.92 + lane);
    // Four eased gains in output order. Mode affects the voice print,
    // while any work in flight has its own rhythm and ink.
    let mode = u.base;
    let talk = 1.0 - work;
    let power = 0.36 + voice*0.84;
    let height = dot(mode, vec4f(0.91, 0.92, 0.8, 1.1));
    let scatter = dot(mode, vec4f(0.86, 1.35, 0.52, 0.95));
    let warm = select(GOLD, FIRE, i % 3u == 1u);
    let cool = select(SLATE_BLUE, PEARL, i % 4u == 0u);
    let raw = select(SLATE_BLUE, FIRE, i % 5u == 1u);
    let clean = select(PEARL, SLATE_BLUE, i % 5u == 1u);
    let full = array<vec3f, 3>(FIRE, SLATE_BLUE, GOLD)[i % 3u];
    var listen_ink = warm * mode.x + raw * mode.y + clean * mode.z + full * mode.w;
    var edit_ink = array<vec3f, 3>(FIRE, GOLD, PEARL)[i % 3u];
    var listen = 0.0;
    var read = 0.0;
    var write = 0.0;
    var seal = 0.0;
    var pulse = 1.0;
    var depth = 1.0;
    var drift = 0.0;
    var size = 1.0;
    if (STUDY == 0u) {
        // A. Three loose threads. Keep the live texture of the listening
        // print. During recognition, draw them closer around a moving waist.
        let wind = sin(6.0*x - 1.45*t + k);
        let trace = array<f32, 3>(sin(8.4*x - 1.8*t + 0.45*sin(7.0*x-t)),
            0.85*cos(6.2*x - 1.4*t), 0.68*sin(7.0*x - 1.7*t + lane))[i % 3u];
        listen = (10.5*trace + 4.6*wind)*height*power
            + lift*scatter*(0.27 + 0.57*abs(wind));
        let spread = 0.46 + 0.83*sstep(0.03, 0.58, abs(x + 0.26*lead));
        read = 4.7*lead + spread*((k-1.0)*7.0 + 6.4*sin(8.2*x - 2.8*t + lane + air))
            + 0.53*lift;
        write = 6.8*lead + 8.6*sin(8.0*x - t*3.8 + lane + 1.45*air)
            + lift*(0.3 + 0.28*swell);
        seal = 6.4*sin(14.0*x - 6.2*t + 0.64*k + noise) + 0.34*lift;
        drift = 6.5*wind + 1.1*lift;
        pulse = 0.94 + 0.36*cos(x*11.0 - t*3.2) + 0.16*edit*wave;
        depth = 0.84 + 0.16*air;
    } else if (STUDY == 1u) {
        // B. A fine-running core. Different speeds of light run along
        // its edges, swelling the path like pressure on a pen.
        let crest = pow(swell, 2.0);
        let nip = sin(8.0*x - 2.55*t + noise);
        let tail = sin(5.0*x - t*1.74 + lane*0.84 + 1.4*lead);
        let comb = sin(14.0*x - t*6.1 + lane + lead);
        let width = (1.6 + 10.6*crest)*tail + lift*(0.24 + 0.59*crest);
        listen = (10.0*lead + 3.8*nip)*power*height + width * (0.54 + 0.40*power)*scatter;
        read = 5.6*lead + (k - 1.0)*(2.4 + 8.4*crest) + 0.28*lift + 2.1*nip;
        write = 9.0*sin(6.3*x - 2.4*t + 0.9*lead) + (2.0 + 5.3*swell)*comb
            + 0.29*lift + 1.7*tail;
        seal = 4.1*lead + 2.2*comb + lift*0.34;
        drift = 6.0*lead + lift*0.65;
        let glint = pow(0.5 + 0.5*cos(10.6*x - 4.7*t + noise), 4.0);
        pulse = 0.78 + 0.34*crest + 0.42*glint;
        depth = 0.65 + 0.35*salt;
        size = 0.94;
        listen_ink = mix(listen_ink, PEARL, 0.4*glint);
        edit_ink = mix(FIRE, PEARL, glint*0.68 + 0.28*salt);
    } else {
        // C. A slow plume of fine spray with brighter grains riding
        // the front. Work reorganizes the spray into strokes of light.
        let eddy = sin(3.85*x - t*1.7 + 1.14*air + lane);
        let puff = pow(0.5 + 0.5*cos(6.2*x - t*2.5 + 0.44*air), 1.6);
        let veil = (0.31 + 1.32*puff)*lift + 1.62*air;
        let mist = 8.0*eddy + 4.5*wave;
        listen = (6.3*lead + mist)*height*power + scatter*veil;
        read = 6.7*wave + 3.9*eddy + 0.65*veil + (k - 1.0)*(1.4 + 5.2*puff);
        write = 8.8*lead + 5.0*wave + (1.4 + 0.96*eddy)*lift*(0.28 + 0.70*puff)
            + 2.4*sin(10.0*x - 4.0*t + lane);
        seal = 7.5*lead + 0.5*veil + 1.6*wave;
        drift = 3.0*eddy + lift*1.08;
        depth = 0.55 + 0.45*salt;
        pulse = 0.98 + 0.31*puff - 0.16*air;
        size = 1.06;
        edit_ink = mix(FIRE, GOLD, 0.14 + 0.84*puff);
    }
    let failed = state == -4;
    let path = talk*listen + speech*read + edit*write + save*seal;
    let pos = vec2f(137.0*x + envelope*drift, envelope*path);
    let trails = select(2.0*lead, (k-1.0)*10.0, failed);
    let position = mix(pos, vec2f(119.0*x, envelope*(trails + 0.36*lift)), finish);
    let inset = select(16.0, 37.0, failed);
    let gap = mix(1.0, sstep(inset, inset+14.0, abs(position.x)), finish);
    let fade = clamp((23.0 - abs(position.y))*0.33, 0.0, 1.0);
    let taper = min(1.0, envelope*2.4);
    // A highlight passes along the same grains. Its pace increases during
    // editing, without changing the phase or origin of an individual dot.
    let light = speech*cos(x*6.6 - t*3.8 + noise) + edit*cos(x*10.8 - t*7.2 + 0.5*wave)
        + save*cos(6.2*x - t*7.7);
    let weight = depth;
    let radius = (0.28 + seed*seed*seed*0.82)*pulse*size*gap*fade*taper*(1.0 + 0.22*light*(1.0 - finish));
    if (radius < CUTOFF) { return StippleVaryings(); }
    let ink = listen_ink*talk + cool*speech + edit_ink*edit + mix(GOLD, PEARL, salt*0.49)*save;
    let color = mix(ink, select(GOLD, FIRE, failed), finish);
