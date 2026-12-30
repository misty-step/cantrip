mod streams;

use std::time::{Duration, Instant};

use super::watch::{FIRST_FRAME, FIRST_SURFACE, FirstFrame, HUD_BACKOFF, HUD_BACKOFF_MAX};
use super::*;
use crate::rune_hud::signal::Tuning;

#[test]
fn the_two_styles_share_the_same_signal_in_both_appearances() {
    let now = Instant::now();
    let mut model = IndicatorModel::new(Tuning::default(), now);
    model.handle(HudEvent::Started, now, false);
    let frame = model.step(now, 0.016, false);
    let target = Target::whole((640, 256), 2.);
    for dark in [true, false] {
        let data = |style| DotUniforms::new(&frame, Layout::default(), target, style, dark);
        let mut a = data(IndicatorStyle::Stipple);
        let b = data(IndicatorStyle::Eddy);
        assert_eq!(a.dark, f32::from(dark));
        assert_eq!((a.eddy, b.eddy), (0., 1.));
        a.eddy = b.eddy;
        assert_eq!(bytes(&a), bytes(&b));
    }
}

/// The macOS HUD's window, which the captures use on every OS so they line
/// up with the Metal reference frames.
const CAPTURE_DOT_WINDOW: (f32, f32) = (320.0, 128.0);

/// A dictation, as the listener reports it, at 60 fps: a synthetic
/// voice switching outputs, recognition, cleanup, then a WAV.
fn schedule(model: &mut IndicatorModel, start: Instant, reduce: bool) -> Vec<DotFrame> {
    use crate::dictation::DictationFlavour;
    let mut events = vec![
        (0.0, HudEvent::Started),
        (0.0, HudEvent::ListeningOutput(DictationFlavour::Audio)),
        (2.5, HudEvent::ListeningOutput(DictationFlavour::Clean)),
        (6.0, HudEvent::Submitted { job_id: 1 }),
        (7.4, HudEvent::Processing { job_id: 1 }),
        (8.9, HudEvent::JobCompleted { job_id: 1 }),
        (9.7, HudEvent::Started),
        (9.7, HudEvent::ListeningOutput(DictationFlavour::Audio)),
        (11.6, HudEvent::AudioSubmitted { job_id: 2 }),
        (12.7, HudEvent::JobCompleted { job_id: 2 }),
    ];
    let failure = std::env::var_os("HEX_HUD_FAILURE").is_some();
    if failure {
        events.truncate(1);
        events.push((
            0.3,
            HudEvent::Failed {
                message: Some("No microphone is available.".into()),
            },
        ));
    }
    let muted_start = std::env::var_os("CANTRIP_HUD_SILENCE").is_some();
    events.reverse();
    (0..if failure { 72 } else { 804 })
        .map(|n| {
            let t = n as f32 / 60.0;
            let now = start + Duration::from_secs_f32(t);
            while events.last().is_some_and(|(at, _)| *at <= t) {
                model.handle(events.pop().unwrap().1, now, reduce);
            }
            if !failure && (t < 6.0 || (9.7..11.6).contains(&t)) {
                // A microphone's RMS for the demo voice's loudness.
                let rms = if muted_start && t < 3.8 {
                    0.0
                } else {
                    10_f32.powf(signal::demo_loudness(t) / 20.0)
                };
                let meter = HudEvent::Meter {
                    average: rms,
                    peak: (rms * 3.0).min(1.0),
                };
                model.handle(meter, now, reduce);
            }
            model.step(now, 1.0 / 60.0, reduce)
        })
        .collect()
}

/// A 1512 × 982 point 14-inch MacBook Pro: a 32 pt housing under a 34 pt
/// menu bar, 185 pt wide.
fn macbook() -> crate::rune_hud::hud_placement::Screen {
    crate::rune_hud::hud_placement::Screen {
        frame: crate::rune_hud::hud_placement::Rect {
            x: 0.0,
            y: 0.0,
            width: 1512.0,
            height: 982.0,
        },
        visible: crate::rune_hud::hud_placement::Rect {
            x: 0.0,
            y: 0.0,
            width: 1512.0,
            height: 948.0,
        },
        safe_top: 32.0,
        aux_left: 663.5,
        aux_right: 663.5,
        bar: 24.0,
    }
}

/// An Apple Studio Display at its default 2560 × 1440 points: no notch, a
/// 24 pt menu bar.
fn studio_display() -> crate::rune_hud::hud_placement::Screen {
    crate::rune_hud::hud_placement::Screen {
        frame: crate::rune_hud::hud_placement::Rect {
            x: 0.0,
            y: 0.0,
            width: 2560.0,
            height: 1440.0,
        },
        visible: crate::rune_hud::hud_placement::Rect {
            x: 0.0,
            y: 0.0,
            width: 2560.0,
            height: 1416.0,
        },
        bar: 24.0,
        ..Default::default()
    }
}

/// Where `screen` puts the capture window on the default edge.
fn place_on(
    screen: &crate::rune_hud::hud_placement::Screen,
) -> crate::rune_hud::hud_placement::Placed {
    let (width, height) = CAPTURE_DOT_WINDOW;
    let content = crate::rune_hud::hud_placement::Content {
        window: (f64::from(width), f64::from(height)),
        plate: (f64::from(width) - 24.0, f64::from(plate_height())),
        island_spread: 0.,
    };
    // `HEX_HUD_EARS=1` places Labs' notch indicator instead.
    if std::env::var("HEX_HUD_EARS").as_deref() == Ok("1")
        && let Some(placed) =
            hud_placement::notch_placement(true, IndicatorPosition::Top, screen, content)
    {
        return placed;
    }
    crate::rune_hud::hud_placement::place(
        Default::default(),
        screen,
        content,
        false,
        crate::rune_hud::hud_placement::BOTTOM_OFFSET,
    )
}

#[test]
fn cantrip_indicator_is_visible_below_the_camera_with_the_notch_lab_enabled() {
    let screen = macbook();
    let content = hud_placement::Content {
        window: (320., 128.),
        plate: (288., plate_height().into()),
        island_spread: 28.,
    };
    let placed =
        hud_placement::notch_placement(true, IndicatorPosition::Top, &screen, content).unwrap();
    let island = placed.layout.island.unwrap();
    let top = placed.layout.center[1] + 64. - plate_height() / 2.;
    assert!(top >= island.notch[1]);
    assert!(top + plate_height() <= 128.);
    let start = Instant::now();
    let mut model = IndicatorModel::new(Tuning::default(), start);
    model.handle(HudEvent::Started, start, false);
    let frame = model.step(start + Duration::from_secs(2710), 0.016, false);
    let u = DotUniforms::new(
        &frame,
        placed.layout,
        Target::whole((640, 256), 2.0),
        IndicatorStyle::Eddy,
        true,
    );
    assert!(frame.no_audio);
    assert_eq!(u.level, 0.);
}

#[test]
fn cantrip_indicator_responds_to_samples_and_holds_still_with_motion_reduced() {
    use crate::dictation::indicator::Readout;
    for reduce in [false, true] {
        let mut now = Instant::now();
        let tuning = Tuning::default();
        let mut model = IndicatorModel::new(tuning, now);
        model.handle(HudEvent::Started, now, reduce);
        let mut second = |amplitude: f32| {
            let samples = [amplitude, -amplitude];
            for _ in 0..50 {
                now += Duration::from_millis(20);
                model.handle(HudEvent::meter(&samples).unwrap(), now, reduce);
                model.step(now, 0.02, reduce);
            }
            model.frame()
        };
        let rest = second(0.);
        let speech = second(0.25);
        let quiet = second(0.);
        let uniforms = |frame| {
            DotUniforms::new(
                frame,
                Layout::default(),
                Target::whole((640, 256), 2.0),
                IndicatorStyle::Eddy,
                true,
            )
        };
        assert!(uniforms(&speech).level > uniforms(&rest).level + 0.25);
        assert!(uniforms(&quiet).level < 0.01);
        assert_eq!(quiet.readout, Readout::Recording);
        if reduce {
            assert!(uniforms(&quiet).time < 0.);
            assert_eq!(quiet.pose.clock, 0.);
            assert_eq!(speech.pose.clock, 0.);
        } else {
            assert!(uniforms(&quiet).time > uniforms(&speech).time);
            assert!(quiet.pose.clock > speech.pose.clock);
        }
    }
}

#[test]
fn cantrip_indicator_tracks_work_during_overlapping_jobs_and_ignores_late_events() {
    use crate::dictation::indicator::Readout;
    let start = Instant::now();
    let mut model = IndicatorModel::new(Tuning::default(), start);
    let mut send = |seconds, event| {
        let now = start + Duration::from_secs(seconds);
        model.handle(event, now, true);
        model.step(now, 0.02, true)
    };
    send(0, HudEvent::Started);
    send(1, HudEvent::Submitted { job_id: 1 });
    send(2, HudEvent::Processing { job_id: 1 });
    send(3, HudEvent::Started);
    let take = send(5, HudEvent::JobCompleted { job_id: 1 });
    assert_eq!(take.readout, Readout::Recording);
    send(6, HudEvent::Submitted { job_id: 2 });
    let speech = send(12, HudEvent::Processing { job_id: 1 });
    assert_eq!(speech.readout, Readout::Transcribing);
    let edit = send(15, HudEvent::Processing { job_id: 2 });
    assert_eq!(edit.readout, Readout::Editing);
    assert_eq!(speech.edit_mix, 0.);
    assert_eq!(edit.edit_mix, 1.);
    let uniforms = DotUniforms::new(
        &edit,
        Layout::default(),
        Target::whole((640, 256), 2.),
        IndicatorStyle::Eddy,
        true,
    );
    assert_eq!(uniforms.edit, 1.);
    assert_eq!(
        send(16, HudEvent::JobCompleted { job_id: 2 }).readout,
        Readout::Done
    );
}

#[test]
fn delivery_light_advances_only_on_success_and_settles_immediately_with_reduced_motion() {
    for reduce in [false, true] {
        let mut now = Instant::now();
        let mut model = IndicatorModel::new(Tuning::default(), now);
        let mut advance = |event| {
            now += Duration::from_millis(16);
            if let Some(event) = event {
                model.handle(event, now, reduce);
            }
            DotUniforms::new(
                &model.step(now, 0.016, reduce),
                Layout::default(),
                Target::whole((640, 256), 2.),
                IndicatorStyle::Eddy,
                true,
            )
            .delivery
        };
        assert_eq!(advance(Some(HudEvent::Started)), 0.);
        assert_eq!(advance(Some(HudEvent::Submitted { job_id: 1 })), 0.);
        assert_eq!(advance(Some(HudEvent::Processing { job_id: 1 })), 0.);
        let first = advance(Some(HudEvent::JobCompleted { job_id: 1 }));
        if reduce {
            assert_eq!(first, 1.);
        } else {
            assert!(first > 0. && first < advance(None));
        }
        assert_eq!(advance(Some(HudEvent::Started)), 0.);
        assert_eq!(advance(Some(HudEvent::Submitted { job_id: 2 })), 0.);
        let failure = HudEvent::JobFailed {
            job_id: 2,
            message: None,
        };
        assert_eq!(advance(Some(failure)), 0.);
    }
}

/// What the screen shows behind the window.
#[derive(Clone, Copy)]
struct Backdrop {
    /// How far the window's top sits below the screen's, pt.
    drop: f32,
    /// The menu bar's height.
    bar: f32,
    /// The notch's width and height, if any.
    notch: Option<(f32, f32)>,
}

fn backdrop(
    screen: &crate::rune_hud::hud_placement::Screen,
    placed: &crate::rune_hud::hud_placement::Placed,
) -> Backdrop {
    Backdrop {
        drop: (screen.frame.y + screen.frame.height - placed.top_left.1) as f32,
        bar: screen.bar_height() as f32,
        notch: screen
            .notch()
            .map(|notch| (notch.width as f32, notch.height as f32)),
    }
}

/// Renders a dictation through the real shaders offscreen, as PNG frames
/// at 60 fps over a desktop colour, from a fixed schedule:
///
/// ```sh
/// HEX_HUD_FRAMES=/tmp/frames scripts/check --run-ignored only rune_hud_frames
/// ```
///
/// Set `HEX_HUD_FAILURE=1` for the short microphone-loss sequence.
/// Use HEX_HUD_STYLE=eddy for the rolling particles on a 14-inch
/// MacBook Pro, or with `HEX_HUD_SCREEN=studio` on a Studio Display (no
/// notch). `HEX_HUD_EARS=1` enables the notch indicator. `HEX_HUD_THEME=light`
/// draws over a light desktop. `HEX_HUD_BACKGROUND=editor` adds synthetic code
/// in either theme. `HEX_HUD_REDUCE_MOTION=1` renders the same timeline with
/// reduced motion. `CANTRIP_HUD_SCALE=1` renders at one pixel per point.
/// `HEX_HUD_DUMP=<file>` writes
/// every frame's shader inputs, for rendering the same frames elsewhere.
/// `CANTRIP_STREAM_STUDY=a|b|c` uses the design study's shader and 27 s
/// schedule. Use `CANTRIP_STREAM_STUDY=overlay` for the same four modes with
/// the platform compositor. Add `CANTRIP_STREAM_STILLS=1` to sample frame IDs.
#[test]
#[ignore = "writes frames for a review clip"]
fn rune_hud_frames() {
    let out = std::path::PathBuf::from(std::env::var("HEX_HUD_FRAMES").expect("HEX_HUD_FRAMES"));
    std::fs::create_dir_all(&out).unwrap();
    let dark = std::env::var("HEX_HUD_THEME").as_deref() != Ok("light");
    let style = if std::env::var("HEX_HUD_STYLE").as_deref() == Ok("eddy") {
        IndicatorStyle::Eddy
    } else {
        IndicatorStyle::Stipple
    };
    let tuning = Tuning::default();
    let start = Instant::now();
    let screen = if std::env::var("HEX_HUD_SCREEN").as_deref() == Ok("studio") {
        studio_display()
    } else {
        macbook()
    };
    let placed = place_on(&screen);
    let study = std::env::var("CANTRIP_STREAM_STUDY").ok();
    let stills = study.is_some() && std::env::var("CANTRIP_STREAM_STILLS").as_deref() == Ok("1");
    let (layout, backdrop) = if study.is_some() {
        (
            Layout::default(),
            Backdrop {
                drop: 0.,
                bar: 0.,
                notch: None,
            },
        )
    } else {
        (placed.layout, backdrop(&screen, &placed))
    };
    let mut model = IndicatorModel::new(tuning, start);
    let reduce = std::env::var("HEX_HUD_REDUCE_MOTION").as_deref() == Ok("1");
    let frames = if study.is_some() {
        streams::timeline(&mut model, start, reduce)
    } else {
        schedule(&mut model, start, reduce)
    };

    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = block_on(instance.request_adapter(&Default::default())).expect("a GPU adapter");
    // `HEX_HUD_BUFFERS=1` draws through the uniform buffer, as a device
    // without immediates does.
    let features = if std::env::var("HEX_HUD_BUFFERS").as_deref() == Ok("1") {
        wgpu::Features::empty()
    } else {
        adapter.features() & Painter::FEATURES
    };
    let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: features,
        required_limits: wgpu::Limits {
            max_immediate_size: if features.is_empty() {
                0
            } else {
                adapter.limits().max_immediate_size
            },
            ..Default::default()
        },
        ..Default::default()
    }))
    .unwrap();
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let gpu = match study.as_deref() {
        None | Some("overlay") => Painter::new(&device, format),
        Some(variant) => Painter::study(&device, format, &streams::shader(variant)),
    };
    let scale = if std::env::var("CANTRIP_HUD_SCALE").as_deref() == Ok("1") {
        1.0
    } else {
        2.0
    };
    let window = CAPTURE_DOT_WINDOW;
    let size = ((window.0 * scale) as u32, (window.1 * scale) as u32);
    let extent = wgpu::Extent3d {
        width: size.0,
        height: size.1,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: extent,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let view = texture.create_view(&Default::default());
    let row = (size.0 * 4).div_ceil(256) * 256;
    let readback = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row * size.1),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let target = Target::whole(size, scale);
    let editor = (std::env::var("HEX_HUD_BACKGROUND").as_deref() == Ok("editor"))
        .then(|| editor_pixels(&device, &queue, size, scale, dark));
    let background = desktop_pixels(size, scale, dark, backdrop, editor.as_deref());
    let mut dump = Vec::new();
    dump.extend(size.0.to_le_bytes());
    dump.extend(size.1.to_le_bytes());
    for (n, frame) in frames.iter().enumerate() {
        if stills && !streams::still(n) {
            continue;
        }
        let uniforms = gpu.write_preview(frame, layout, target, style, dark, |buffer, data| {
            queue.write_buffer(buffer, 0, data)
        });
        dump.extend(bytes(&uniforms));
        let mut encoder = device.create_command_encoder(&Default::default());
        gpu.draw(&mut encoder, &view, &uniforms);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: None,
                },
            },
            extent,
        );
        queue.submit([encoder.finish()]);
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let mapped = readback.slice(..).get_mapped_range().unwrap();
        let mut rgba = Vec::with_capacity((size.0 * size.1 * 4) as usize);
        for y in 0..size.1 {
            rgba.extend_from_slice(&mapped[(y * row) as usize..][..(size.0 * 4) as usize]);
        }
        drop(mapped);
        readback.unmap();
        if std::env::var_os("HEX_HUD_RGBA").is_some() {
            std::fs::write(out.join(format!("{n:04}.rgba")), &rgba).unwrap();
            continue;
        }
        write_over_desktop(
            &out.join(format!("{n:04}.png")),
            size,
            &rgba,
            &background,
            study.is_some(),
        );
    }
    if let Ok(path) = std::env::var("HEX_HUD_DUMP") {
        std::fs::write(path, dump).unwrap();
    }
}

/// Render the fixture once using bundled fonts. No screen capture or user data.
fn editor_pixels(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: (u32, u32),
    scale: f32,
    dark: bool,
) -> Vec<u8> {
    use rune::render::{Offscreen, Renderer};
    let mut rt = rune::Runtime::with_text(
        dark,
        |dark: &bool, _| {
            let kit = rune_theme_opencode::kit(*dark);
            let lines = [
                "let mut field = Field::new(seed);",
                "for point in field.points_mut() {",
                "    let axis = origin - point.position;",
                "    let turn = axis.perp().normalize();",
                "    point.velocity += turn * energy;",
                "    point.position += point.velocity;",
                "    point.opacity *= falloff;",
                "}",
            ];
            rune::col().w_full().h_full().fill(kit.c.bg_base).children(
                lines.into_iter().enumerate().map(|(i, line)| {
                    rune::row()
                        .key(format!("line-{i}"))
                        .h(16.)
                        .center_y()
                        .gap(12.)
                        .child(
                            rune::text(format!("{}", 18 + i))
                                .font(kit.ty.mono)
                                .color(kit.c.text_muted),
                        )
                        .child(rune::text(line).font(kit.ty.mono).color(kit.c.text_base))
                }),
            )
        },
        (size.0 as f32 / scale, size.1 as f32 / scale),
        rune::Env {
            system_dark: dark,
            scale,
        },
        rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES),
    );
    rt.frame(0.);
    let target = Offscreen::new(device, size.0, size.1);
    let mut renderer = Renderer::new(device, target.format());
    renderer.render_runtime_to_offscreen(device, queue, &target, &mut rt);
    target.read(device)
}

fn desktop_pixels(
    size: (u32, u32),
    scale: f32,
    dark: bool,
    backdrop: Backdrop,
    editor: Option<&[u8]>,
) -> Vec<[f32; 3]> {
    let (desktop, menu_bar): ([f32; 3], [f32; 3]) = if dark {
        ([0.11, 0.11, 0.13], [0.2, 0.2, 0.22])
    } else {
        ([0.93, 0.93, 0.94], [0.98, 0.98, 0.98])
    };
    let behind = |x: u32, y: u32| {
        // In points from the screen's top middle.
        let px = (x as f32 + 0.5) / scale - size.0 as f32 / scale / 2.0;
        let py = (y as f32 + 0.5) / scale + backdrop.drop;
        if let Some((width, height)) = backdrop.notch {
            // The notch's bottom corners are rounded 8 pt.
            let radius = 8.0;
            let dx = (px.abs() - (width / 2.0 - radius)).max(0.0);
            let dy = (py - (height - radius)).max(0.0);
            if px.abs() <= width / 2.0 && py <= height && dx.hypot(dy) <= radius {
                return [0.0; 3];
            }
        }
        if py < backdrop.bar {
            menu_bar
        } else if let Some(pixels) = editor {
            let offset = ((y * size.0 + x) * 4) as usize;
            std::array::from_fn(|i| f32::from(pixels[offset + i]) / 255.)
        } else {
            desktop
        }
    };
    (0..size.0 * size.1)
        .map(|i| behind(i % size.0, i / size.0))
        .collect()
}

/// Premultiplied RGBA over the desktop, menu bar and camera cutout.
fn write_over_desktop(
    path: &std::path::Path,
    size: (u32, u32),
    rgba: &[u8],
    background: &[[f32; 3]],
    quick: bool,
) {
    let rgb: Vec<u8> = rgba
        .chunks(4)
        .zip(background)
        .flat_map(|(p, under)| {
            let a = f32::from(p[3]) / 255.0;
            (0..3).map(move |c| {
                let v = f32::from(p[c]) / 255.0 + under[c] * (1.0 - a);
                (v * 255.0).round().clamp(0.0, 255.0) as u8
            })
        })
        .collect();
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(file, size.0, size.1);
    if quick {
        encoder.set_compression(png::Compression::Fastest);
    }
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&rgb)
        .unwrap();
}

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    let mut future = std::pin::pin!(future);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(output) = future.as_mut().poll(&mut cx) {
            return output;
        }
        std::thread::yield_now();
    }
}

#[test]
fn a_frame_less_start_hides_once() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 7, true);
    let early = first_frame.poll(start + Duration::from_millis(100), 7, None, None);
    assert!(early.hide.is_none());
    assert_eq!(early.reason, None);
    let resolved = first_frame.poll(start + FIRST_FRAME, 7, None, Some("dx12 on Intel"));
    assert!(resolved.hide.is_some(), "the attempt presented nothing");
    assert!(
        resolved
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains("presented no frame")),
        "{:?}",
        resolved.reason
    );
    let after = first_frame.poll(start + FIRST_FRAME + Duration::from_secs(1), 7, None, None);
    assert!(after.hide.is_none());
}

#[test]
fn a_new_start_does_not_hide_on_the_previous_reason() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, true);
    assert!(
        first_frame
            .poll(start + FIRST_FRAME, 0, None, None)
            .hide
            .is_some()
    );
    // The last known reason stays in Settings, but it can't hide the next
    // start before that start has had its own first-frame window.
    let next = start + FIRST_FRAME + Duration::from_millis(1);
    first_frame.start(next, 0, true);
    let tick = first_frame.poll(next + Duration::from_millis(250), 0, None, None);
    assert!(tick.hide.is_none());
    assert!(
        tick.reason.is_some(),
        "the last attempt's reason still shows"
    );
    let just_before =
        first_frame.poll(next + FIRST_FRAME - Duration::from_millis(1), 0, None, None);
    assert!(just_before.hide.is_none());
}

#[test]
fn a_second_start_while_pending_restarts_the_attempt() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 5, true);
    let second = start + Duration::from_millis(900);
    first_frame.start(second, 5, true);
    // 1.5 s after the first start is only 600 ms into the second.
    let early = first_frame.poll(start + FIRST_FRAME, 5, None, None);
    assert!(
        early.hide.is_none(),
        "the second start gets its own first-frame window"
    );
    // The second attempt's baseline is its own: one frame since then presents.
    let resolved = first_frame.poll(second + FIRST_FRAME, 6, None, None);
    assert!(resolved.hide.is_none());
    assert_eq!(resolved.reason, None);
}

#[test]
fn an_overlay_failure_never_hides_on_its_own() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, true);
    // Rune clears the failure it replaced on the overlay thread; a poll right
    // after the start still sees the previous attempt's. A failure is only a
    // reason for Settings and the log: it never hides anything by itself.
    for at in [
        Duration::from_millis(1),
        Duration::from_millis(250),
        FIRST_FRAME - Duration::from_millis(1),
    ] {
        let check = first_frame.poll(start + at, 0, Some("device lost"), None);
        assert!(check.hide.is_none());
        assert_eq!(check.reason.as_deref(), Some("device lost"));
    }
    // Even after the attempt resolves, a failure still set doesn't hide on its
    // own: the frame that presented is what matters.
    let presented = first_frame.poll(start + FIRST_FRAME, 1, Some("device lost"), None);
    assert!(presented.hide.is_none());
    assert_eq!(presented.reason.as_deref(), Some("device lost"));
}

#[test]
fn an_attempt_hides_only_once() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, true);
    assert!(
        first_frame
            .poll(start + FIRST_FRAME, 0, None, None)
            .hide
            .is_some()
    );
    assert!(
        first_frame
            .poll(
                start + FIRST_FRAME + Duration::from_millis(250),
                0,
                None,
                None
            )
            .hide
            .is_none()
    );
    assert!(
        first_frame
            .poll(
                start + FIRST_FRAME + Duration::from_millis(500),
                0,
                Some("device lost"),
                None
            )
            .hide
            .is_none(),
        "a later failure doesn't hide the attempt again"
    );
}

#[test]
fn the_next_start_hides_again_after_a_hide() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 3, true);
    assert!(
        first_frame
            .poll(start + FIRST_FRAME, 3, None, None)
            .hide
            .is_some(),
        "the first attempt presented nothing"
    );
    // A start during the backoff opens no attempt, so there is no second hide
    // to make: the blocked show builds nothing, and the HUD is shown nothing.
    let during = start + FIRST_FRAME + Duration::from_secs(1);
    assert!(
        !first_frame.start(during, 4, true),
        "the HUD is backing off"
    );
    assert!(
        first_frame
            .poll(during + FIRST_FRAME, 4, None, None)
            .hide
            .is_none(),
        "a refused start has no attempt to hide"
    );

    // After the cooldown the recovery is per start: that one gets its own hide
    // if it is frame-less too.
    let next = start + FIRST_FRAME + HUD_BACKOFF;
    assert!(first_frame.start(next, 4, true), "the cooldown ended");
    assert!(
        first_frame
            .poll(next + FIRST_FRAME, 4, None, None)
            .hide
            .is_some(),
        "the next attempt presented nothing either"
    );
}

/// A recovery hide is queued for the runtime thread to apply on the overlay's
/// own thread, so a dictation that starts in between must keep the HUD its own
/// start asked for (#1793).
#[test]
fn a_stale_attempts_hide_leaves_a_newer_start_alone() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 4, true);
    let hide = first_frame
        .poll(start + FIRST_FRAME, 4, None, None)
        .hide
        .expect("the attempt presented nothing");
    assert!(first_frame.should_apply_hide(hide, 4));

    // A start during the backoff opens no attempt, so it does not take the HUD
    // over: the stale hide still applies to the attempt that decided it. That
    // is harmless, since the refused start shows nothing (#2175).
    let during = start + FIRST_FRAME + Duration::from_millis(120);
    assert!(
        !first_frame.start(during, 4, true),
        "the HUD is backing off"
    );
    assert!(
        first_frame.should_apply_hide(hide, 4),
        "no later attempt owns the HUD"
    );

    // A stale hide can still land after the cooldown, once a later dictation
    // has opened its own attempt: that start re-asserts the HUD, so the stale
    // hide must not run.
    let next = start + FIRST_FRAME + HUD_BACKOFF;
    assert!(first_frame.start(next, 4, true), "the cooldown ended");
    assert!(
        !first_frame.should_apply_hide(hide, 4),
        "a later start owns the HUD now"
    );

    // That start's own frame-less attempt still hides, and only it.
    let next_hide = first_frame
        .poll(next + FIRST_FRAME, 4, None, None)
        .hide
        .expect("the new attempt presented nothing either");
    assert_ne!(next_hide.attempt, hide.attempt, "each attempt has its tag");
    assert!(first_frame.should_apply_hide(next_hide, 4));
}

/// The hide is applied a turn after it is decided, and a HUD that presented its
/// first frame in between is up: hiding it would take away the HUD the user is
/// watching, and report a failure that did not happen (#1793).
#[test]
fn a_hide_is_dropped_when_a_frame_presented_after_the_poll() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, true);
    let hide = first_frame
        .poll(start + FIRST_FRAME, 0, None, None)
        .hide
        .expect("the attempt presented nothing");

    // The first frame lands between the poll and the queued hide.
    assert!(
        !first_frame.should_apply_hide(hide, 1),
        "one frame since the poll means the HUD is drawing"
    );
    // The same poll's hide still applies when nothing presented.
    assert!(first_frame.should_apply_hide(hide, 0));
}

/// The poll runs every 250 ms, so a slow first frame can present just after its
/// attempt resolved frame-less. The queued recovery hide must not run, and the
/// backoff stays: the show was still too slow to trust, but the HUD it put up
/// belongs to this recording (#2175).
#[test]
fn a_late_first_frame_keeps_its_backoff_and_its_hud() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, true);
    let failed = first_frame.poll(start + FIRST_FRAME, 0, None, None);
    let hide = failed.hide.expect("the attempt presented nothing");
    assert_eq!(failed.backoff, Some(HUD_BACKOFF));

    // The first frame presents before the hide, queued for Rune's thread, lands.
    assert!(
        !first_frame.should_apply_hide(hide, 1),
        "the HUD is drawing, only late"
    );
    assert!(first_frame.backing_off(start + FIRST_FRAME + Duration::from_secs(1)));
    assert!(first_frame.failed(), "the show was still too slow to trust");
    // A dictation during the backoff opens no attempt, so it shows nothing.
    assert!(!first_frame.start(start + FIRST_FRAME + Duration::from_secs(2), 1, true));
}

/// A blocked show only stops Hex from creating one; it never takes down a HUD a
/// late frame put up. A fresh start tears down whatever an older recording left,
/// while building nothing (#2175).
#[test]
fn a_blocked_show_keeps_a_hud_that_is_up() {
    assert!(
        !blocked_show_hides(false, true),
        "a late frame keeps its HUD"
    );
    assert!(
        blocked_show_hides(false, false),
        "nothing is up, so hide is harmless"
    );
    assert!(
        blocked_show_hides(true, true),
        "a blocked fresh start tears down what an older recording left"
    );
    assert!(
        blocked_show_hides(true, false),
        "a blocked fresh start hides what nothing shows"
    );
}

/// A HUD that presented nothing is not rebuilt for at least a minute: the next
/// show would make another window, swapchain and device on the thread that
/// pumps Windows' messages (#2175).
#[test]
fn a_failed_show_backs_off_for_a_minute() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    assert!(first_frame.start(start, 0, true));
    let failed = first_frame.poll(start + FIRST_FRAME, 0, None, None);
    assert_eq!(failed.backoff, Some(HUD_BACKOFF));
    assert!(first_frame.backing_off(start + FIRST_FRAME));
    assert!(first_frame.backing_off(start + FIRST_FRAME + HUD_BACKOFF - Duration::from_millis(1)));
    assert!(!first_frame.backing_off(start + FIRST_FRAME + HUD_BACKOFF));
    assert!(first_frame.failed(), "its recording gets no further show");
    assert_eq!(first_frame.failed_attempts(), 1);
}

/// A start during the cooldown shows nothing; the first start after it shows
/// again.
#[test]
fn show_is_skipped_while_backing_off_and_allowed_after() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, true);
    let failed_at = start + FIRST_FRAME;
    first_frame.poll(failed_at, 0, None, None);
    assert!(!first_frame.start(failed_at + Duration::from_secs(30), 0, true));
    assert!(!first_frame.start(failed_at + HUD_BACKOFF - Duration::from_millis(1), 0, true));
    assert!(
        first_frame.start(failed_at + HUD_BACKOFF, 0, true),
        "the cooldown ended"
    );
    assert!(!first_frame.backing_off(failed_at + HUD_BACKOFF));
}

/// Each further failed attempt doubles the wait, up to half an hour.
#[test]
fn consecutive_failures_double_up_to_thirty_minutes() {
    let mut at = Instant::now();
    let mut first_frame = FirstFrame::default();
    let mut cooldowns = Vec::new();
    for _ in 0..7 {
        assert!(
            first_frame.start(at, 0, true),
            "the cooldown ended before this start"
        );
        let failed_at = at + FIRST_FRAME;
        let cooldown = first_frame
            .poll(failed_at, 0, None, None)
            .backoff
            .expect("a frame-less attempt backs off");
        cooldowns.push(cooldown);
        at = failed_at + cooldown;
    }
    assert_eq!(
        cooldowns,
        [
            HUD_BACKOFF,
            Duration::from_secs(2 * 60),
            Duration::from_secs(4 * 60),
            Duration::from_secs(8 * 60),
            Duration::from_secs(16 * 60),
            HUD_BACKOFF_MAX,
            HUD_BACKOFF_MAX,
        ]
    );
}

/// A show that presents proves the HUD works: the backoff ends, and the next
/// failure starts from the first cooldown again.
#[test]
fn a_success_resets_the_backoff() {
    let mut at = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(at, 0, true);
    assert_eq!(
        first_frame.poll(at + FIRST_FRAME, 0, None, None).backoff,
        Some(HUD_BACKOFF)
    );
    at += FIRST_FRAME + HUD_BACKOFF;
    assert!(first_frame.start(at, 5, true));
    let presented = first_frame.poll(at + FIRST_FRAME, 6, None, None);
    assert_eq!(presented.backoff, None);
    assert!(!first_frame.backing_off(at + FIRST_FRAME));
    assert!(!first_frame.failed());
    assert_eq!(first_frame.failed_attempts(), 0);
    at += FIRST_FRAME;
    first_frame.start(at, 6, true);
    assert_eq!(
        first_frame.poll(at + FIRST_FRAME, 6, None, None).backoff,
        Some(HUD_BACKOFF),
        "the failures start over"
    );
}

/// A recording whose own attempt presented nothing asks for the HUD no more;
/// only a later dictation's start can, and only after the cooldown.
#[test]
fn a_failed_attempt_gets_no_second_show_in_its_capture() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, true);
    assert!(!first_frame.failed());
    first_frame.poll(start + FIRST_FRAME, 0, None, None);
    assert!(first_frame.failed());
    assert!(!first_frame.start(start + FIRST_FRAME + Duration::from_secs(1), 0, true));
    assert!(first_frame.failed());
    assert!(first_frame.start(start + FIRST_FRAME + HUD_BACKOFF, 0, true));
    assert!(!first_frame.failed());
}

/// Settings keeps the last failure's reason while the HUD backs off.
#[test]
fn a_backing_off_hud_still_reports_its_last_failure() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, true);
    first_frame.poll(start + FIRST_FRAME, 0, None, Some("dx12 on NVIDIA"));
    let during = first_frame.poll(
        start + FIRST_FRAME + Duration::from_secs(1),
        0,
        None,
        Some("dx12 on NVIDIA"),
    );
    assert_eq!(during.backoff, None, "only the resolving poll backs off");
    assert!(
        during
            .reason
            .as_deref()
            .is_some_and(|reason| reason.contains("dx12 on NVIDIA")),
        "{:?}",
        during.reason
    );
    assert!(first_frame.backing_off(start + FIRST_FRAME + Duration::from_secs(1)));
}

/// After an idle the HUD's GPU device is rebuilt and its shaders compiled
/// before any surface exists, which can take longer than [`FIRST_FRAME`] with
/// FXC: the first-frame clock starts once the surface appears (#3847).
#[test]
fn a_cold_hud_gets_its_first_frame_budget_once_its_surface_appears() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, false);
    let building = first_frame.poll(start + FIRST_FRAME, 0, None, None);
    assert!(building.hide.is_none(), "the surface is still being built");
    assert_eq!(building.backoff, None);
    let surfaced = start + Duration::from_secs(3);
    let early = first_frame.poll(surfaced, 0, None, Some("dx12 on NVIDIA"));
    assert!(early.hide.is_none());
    let late = surfaced + FIRST_FRAME - Duration::from_millis(1);
    let pending = first_frame.poll(late, 0, None, Some("dx12 on NVIDIA"));
    assert!(pending.hide.is_none());
    let drew = first_frame.poll(late, 1, None, Some("dx12 on NVIDIA"));
    assert!(drew.hide.is_none());
    let resolved = first_frame.poll(surfaced + FIRST_FRAME, 1, None, Some("dx12 on NVIDIA"));
    assert!(resolved.hide.is_none(), "the cold HUD presented");
    assert_eq!(resolved.backoff, None);
    assert!(!first_frame.failed());
}

/// A surfaced cold HUD that never presents still fails [`FIRST_FRAME`] after
/// its surface appeared.
#[test]
fn a_cold_hud_that_surfaces_but_never_draws_still_backs_off() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, false);
    let surfaced = start + Duration::from_secs(2);
    first_frame.poll(surfaced, 0, None, Some("dx12 on NVIDIA"));
    let resolved = first_frame.poll(surfaced + FIRST_FRAME, 0, None, None);
    assert!(resolved.hide.is_some());
    assert_eq!(resolved.backoff, Some(HUD_BACKOFF));
}

/// A surface that never appears fails after [`FIRST_SURFACE`], so a HUD that
/// can't build still backs off (#2175).
#[test]
fn a_hud_whose_surface_never_appears_backs_off_after_the_surface_budget() {
    let start = Instant::now();
    let mut first_frame = FirstFrame::default();
    first_frame.start(start, 0, false);
    let waiting = first_frame.poll(
        start + FIRST_SURFACE - Duration::from_millis(1),
        0,
        None,
        None,
    );
    assert!(waiting.hide.is_none());
    let resolved = first_frame.poll(start + FIRST_SURFACE, 0, None, None);
    assert!(resolved.hide.is_some());
    assert_eq!(resolved.backoff, Some(HUD_BACKOFF));
    let reason = resolved.reason.unwrap_or_default();
    assert!(
        reason.contains(&format!(
            "in {} ms; surface: none",
            FIRST_SURFACE.as_millis()
        )),
        "{reason}"
    );
}

/// `reshow_due` is the recording's own recovery: a HUD Rune declined or Hex hid
/// is asked for once, after its frames stop, and never again in that recording
/// (#1793).
#[test]
fn a_recording_asks_again_only_when_its_frames_stop() {
    let stale = RESHOW_AFTER + Duration::from_millis(1);
    let fresh = Duration::from_millis(16);
    // Frames are coming: nothing to do.
    assert!(!reshow_due(Some(fresh), false));
    // Frames stopped: ask, once.
    assert!(reshow_due(Some(stale), false));
    assert!(!reshow_due(Some(stale), true));
    // A start sets the clock, so a frame the previous dictation left can't make
    // it look late.
    assert!(!reshow_due(None, false));
    // A recovery hide re-arms the ask and restarts the clock: the meter right
    // after it is not late, and the next stale one asks once more (#1793).
    assert!(!reshow_due(Some(Duration::ZERO), false));
    assert!(reshow_due(Some(stale), false));
}

/// A HUD as `install` builds it, without its overlay: the state `handle`
/// touches, and no GPU or Rune. `shown` is what `Hud::reveal` records once Rune
/// took the show; a HUD with no overlay can't ask it.
pub(super) fn hud(shown: bool) -> Hud {
    let presence = if shown {
        HudPresence::Shown {
            #[cfg(target_os = "macos")]
            placed: None,
            #[cfg(not(target_os = "macos"))]
            edge_placed: None,
        }
    } else {
        HudPresence::Hidden
    };
    Hud {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        floating: Default::default(),
        #[cfg(not(target_os = "macos"))]
        take: None,
        model: IndicatorModel::new(Default::default(), Instant::now()),
        hovered: false,

        drawn: None,
        layout: Layout::default(),
        position: IndicatorPosition::Top,
        this: None,
        presence,
        #[cfg(target_os = "macos")]
        shown: Arc::new(AtomicBool::new(shown)),
        reduce: false,
        animating: Arc::new(AtomicBool::new(false)),
        #[cfg(not(target_os = "macos"))]
        followed: None,
        #[cfg(not(target_os = "macos"))]
        gpu: Arc::default(),
        #[cfg(target_os = "windows")]
        watch: Arc::default(),
        #[cfg(any(target_os = "windows", test))]
        last_drawn: None,
        #[cfg(any(target_os = "windows", test))]
        armed: false,
        #[cfg(any(target_os = "windows", test))]
        polled_at: None,
        #[cfg(target_os = "windows")]
        stepped_at: None,
        #[cfg(target_os = "windows")]
        reshown: false,
    }
}

/// An armed timer draws the next level itself, so a meter only updates the
/// model; a timer that isn't armed draws nothing, so the meter's update draws
/// one frame. Loudness moves either way.
#[test]
fn an_armed_timer_draws_for_meters_and_a_stopped_one_lets_a_meter_draw() {
    let mut hud = hud(true);
    hud.armed = true;
    let draws = windows_pacing::meter_update(
        &mut hud,
        HudEvent::Meter {
            average: 0.5,
            peak: 0.8,
        },
    );
    assert!(!draws, "the armed timer's frame shows the level");
    assert!((hud.model.loudness() - signal::loudness(0.5)).abs() < f32::EPSILON);

    hud.armed = false;
    let draws = windows_pacing::meter_update(
        &mut hud,
        HudEvent::Meter {
            average: 0.1,
            peak: 0.2,
        },
    );
    assert!(draws, "nothing else draws the level, so this meter does");
    assert!((hud.model.loudness() - signal::loudness(0.1)).abs() < f32::EPSILON);
}

/// The timer arms from a start's own time, before any frame it draws, so the
/// first frame after the show asks for the next one. It stops arming once no
/// frame has drawn for `RESHOW_AFTER`: a show that fails draws nothing, and an
/// always-asking timer would turn Rune's loop at 60 Hz with Hex idle. A hidden
/// HUD arms nothing either.
#[test]
fn the_timer_arms_from_a_start_and_stops_when_frames_stop() {
    let mut hud = hud(true);
    hud.animating.store(true, Ordering::Release);
    // Verify the reference came from this start, even if the test process
    // was descheduled while handling the event.
    let before = Instant::now();
    hud.handle(HudEvent::Started);
    let start = hud.last_drawn.expect("the start is the first reference");
    assert!((before..=Instant::now()).contains(&start));
    // With no newer frame, arming ends exactly at the inactivity threshold.
    let cutoff = start + RESHOW_AFTER;
    let arm_at = |now| windows_pacing::should_arm(true, Some(start), Some(start), now);
    assert!(arm_at(cutoff - Duration::from_nanos(1)));
    assert!(!arm_at(cutoff));
    windows_pacing::poll(&mut hud, 0.0, &mut rune::Tx::default());
    assert!(hud.armed, "the start's frame asks for the next");

    // Frames stop: the reference ages past `RESHOW_AFTER`.
    hud.last_drawn = Some(Instant::now() - RESHOW_AFTER - Duration::from_millis(1));
    windows_pacing::poll(&mut hud, 0.0, &mut rune::Tx::default());
    assert!(!hud.armed, "a stale reference asks for nothing");

    // Hidden, even a fresh reference arms nothing.
    hud.last_drawn = Some(Instant::now());
    hud.set_presence(HudPresence::Hidden);
    windows_pacing::poll(&mut hud, 0.0, &mut rune::Tx::default());
    assert!(!hud.armed);
}

/// Every start clears cached placement on every OS (and `reveal` calls
/// `overlay.show()` unconditionally), so a start isn't gated to the OSes whose
/// own recovery needed it and never leaves a stale placement standing (#873).
#[test]
fn a_start_clears_placement_on_every_os() {
    let mut hud = hud(true);
    #[cfg(target_os = "macos")]
    {
        hud.set_placed(place_on(&studio_display()));
        assert!(hud.placed().is_some());
    }
    #[cfg(not(target_os = "macos"))]
    {
        if let HudPresence::Shown { edge_placed } = &mut hud.presence {
            *edge_placed = Some((IndicatorPosition::Top, TOP_OFFSET));
        }
    }
    hud.handle(HudEvent::Started);
    #[cfg(target_os = "macos")]
    assert!(hud.placed().is_none());
    #[cfg(not(target_os = "macos"))]
    assert!(matches!(
        hud.presence,
        HudPresence::Shown { edge_placed: None }
    ));
}

/// Explicit 4-state lifecycle of `FirstFrame`: Idle -> Waiting -> Presented,
/// Waiting -> Failed (with backoff and single hide) -> Waiting (carrying prior
/// failure count and reason) -> Presented (clearing prior failure).
#[test]
fn first_frame_state_machine_transitions() {
    let t0 = Instant::now();
    let mut ff = FirstFrame::default();
    assert!(matches!(ff, FirstFrame::Idle));
    assert!(!ff.failed());
    assert!(!ff.backing_off(t0));
    assert_eq!(ff.failed_attempts(), 0);
    let idle_poll = ff.poll(t0, 0, None, None);
    assert!(idle_poll.hide.is_none());
    assert!(idle_poll.backoff.is_none());
    assert!(idle_poll.reason.is_none());

    // Idle -> Waiting (attempt 1)
    assert!(ff.start(t0, 10, true));
    assert!(matches!(
        ff,
        FirstFrame::Waiting {
            attempt: 1,
            presents: 10,
            prior: None,
            ..
        }
    ));

    // Waiting -> Presented (attempt 1)
    let ok = ff.poll(t0 + FIRST_FRAME, 11, None, None);
    assert!(ok.hide.is_none());
    assert!(ok.backoff.is_none());
    assert!(ok.reason.is_none());
    assert!(matches!(ff, FirstFrame::Presented { attempt: 1 }));
    assert!(!ff.failed());
    assert_eq!(ff.failed_attempts(), 0);

    // Presented -> Waiting (attempt 2) -> Failed (attempt 2)
    let t1 = t0 + FIRST_FRAME;
    assert!(ff.start(t1, 11, true));
    assert!(matches!(ff, FirstFrame::Waiting { attempt: 2, .. }));
    let fail = ff.poll(t1 + FIRST_FRAME, 11, None, Some("dx12"));
    let hide = fail
        .hide
        .expect("Waiting -> Failed emits one recovery hide");
    assert_eq!(hide.attempt, 2);
    assert_eq!(fail.backoff, Some(HUD_BACKOFF));
    assert!(matches!(
        ff,
        FirstFrame::Failed {
            attempt: 2,
            failures: 1,
            ..
        }
    ));
    assert!(ff.should_apply_hide(hide, 11));

    // Failed during backoff refuses start and stays Failed
    let t_during = t1 + FIRST_FRAME + Duration::from_secs(5);
    assert!(!ff.start(t_during, 11, true));
    assert!(matches!(
        ff,
        FirstFrame::Failed {
            attempt: 2,
            failures: 1,
            ..
        }
    ));

    // Failed after backoff -> Waiting (attempt 3), carrying prior failure
    let t2 = t1 + FIRST_FRAME + HUD_BACKOFF;
    assert!(ff.start(t2, 11, true));
    assert!(matches!(
        ff,
        FirstFrame::Waiting {
            attempt: 3,
            prior: Some(_),
            ..
        }
    ));
    assert!(!ff.failed());
    assert_eq!(ff.failed_attempts(), 1);
    assert!(
        !ff.should_apply_hide(hide, 11),
        "new attempt invalidates prior hide"
    );
    // Prior reason stays visible while attempt 3 waits, without hiding.
    let mid = ff.poll(t2 + Duration::from_millis(100), 11, None, None);
    assert!(mid.hide.is_none());
    assert!(mid.reason.is_some());

    // Waiting (with prior) -> Presented clears consecutive failures & reason.
    let recovered = ff.poll(t2 + FIRST_FRAME, 12, None, None);
    assert!(recovered.hide.is_none());
    assert!(recovered.reason.is_none());
    assert!(matches!(ff, FirstFrame::Presented { attempt: 3 }));
    assert_eq!(ff.failed_attempts(), 0);
}

/// Rune runs a poll before the frame's render, so a stall longer than
/// `RESHOW_AFTER` leaves the next poll looking at a stale `last_drawn` even
/// though the frame it is part of draws: that frame is the one the previous
/// poll drew. It must arm the next, or a HUD with no meters to restart it
/// (Transcribing, Completed, Failed) freezes on screen and never fades out.
#[test]
fn a_frame_drawn_since_the_last_poll_keeps_the_timer_armed() {
    let mut hud = hud(true);
    hud.animating.store(true, Ordering::Release);
    let polled = Instant::now() - RESHOW_AFTER - RESHOW_AFTER;
    hud.polled_at = Some(polled);
    // Older than RESHOW_AFTER, but the frame drew after that poll.
    hud.last_drawn = Some(polled + Duration::from_millis(1));
    assert!(
        hud.last_drawn
            .is_some_and(|at| at.elapsed() >= RESHOW_AFTER),
        "the reference is stale on its own"
    );
    windows_pacing::poll(&mut hud, 0.0, &mut rune::Tx::default());
    assert!(hud.armed, "a frame since the last poll keeps the timer");

    // Nothing drew since the last poll and the reference is stale: stop.
    hud.last_drawn = Some(Instant::now() - RESHOW_AFTER - Duration::from_millis(1));
    windows_pacing::poll(&mut hud, 0.0, &mut rune::Tx::default());
    assert!(!hud.armed, "no frame since the last poll, and a stale one");
}

#[test]
fn dismiss_clears_animating_and_hidden_hud_never_requests_frames() {
    let mut h = hud(false);
    h.animating.store(true, Ordering::Release);
    h.set_presence(HudPresence::shown());
    assert!(wants_frame(
        h.animating.load(Ordering::Acquire),
        h.is_shown()
    ));

    h.hide();
    assert!(!h.is_shown());
    assert!(
        !h.animating.load(Ordering::Acquire),
        "dismiss must clear animating so an off/hidden HUD never pins the 16 ms pump"
    );
    assert!(!wants_frame(true, false));
}
