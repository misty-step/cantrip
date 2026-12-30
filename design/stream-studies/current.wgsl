// Optional comparison paths for the offscreen frame fixture.
    let warm = select(gold, fire, i % 3u == 1u);
    let raw = select(blue, fire, i % 5u == 1u);
    let clean = select(pearl, blue, i % 5u == 1u);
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
    if (STUDY == 1u) {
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
    let cool = select(blue, pearl, i % 4u == 0u);
    let ink = listen_ink*talk + cool*speech + edit_ink*edit + mix(gold, pearl, salt*0.49)*save;
