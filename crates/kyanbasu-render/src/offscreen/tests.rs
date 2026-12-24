use super::*;
use kyanbasu_core::*;
use nsh_gpu::GpuWaker;
use std::{
    io::Cursor,
    sync::atomic::{AtomicUsize, Ordering},
};

fn create(id: &str, parent: Option<&str>, node: NodeInit) -> Command {
    Command::CreateNode {
        page: None,
        id: Some(id.into()),
        parent: parent.map(String::from),
        index: None,
        node,
    }
}

fn effect(id: &str, kind: EffectKind) -> Effect {
    Effect {
        id: id.into(),
        visible: true,
        kind,
    }
}

fn drop_shadow(shadow: DropShadow) -> Effect {
    effect("shadow", EffectKind::DropShadow { shadow })
}

fn layer(radius: f32) -> Effect {
    effect(
        "layer",
        EffectKind::LayerBlur {
            blur: Blur {
                radius,
            },
        },
    )
}

fn solid(color: &str) -> Paint {
    Paint::Solid {
        color: color.into(),
    }
}

fn fixture() -> Arc<Session> {
    let session = Arc::new(Session::new());
    let mut commands = vec![
        Command::SetViewportSize {
            width: 241.,
            height: 191.,
        },
        create(
            "alpha",
            None,
            NodeInit {
                x: 10.3,
                y: 10.,
                width: 40.,
                height: 40.,
                fills: vec![solid("#ff804080")],
                opacity: 0.5,
                ..Default::default()
            },
        ),
        create(
            "rounded",
            None,
            NodeInit {
                x: 65.,
                y: 10.,
                width: 40.,
                height: 40.,
                corner_radius: [16., 0., 10., 0.],
                ..Default::default()
            },
        ),
        create(
            "gradient",
            None,
            NodeInit {
                x: 120.,
                y: 10.,
                width: 100.,
                height: 40.,
                fills: vec![Paint::LinearGradient {
                    from: [0., 0.],
                    to: [1., 0.],
                    stops: [(0.05, "#ff0000ff"), (0.5, "#4000bfff"), (0.95, "#0000ffff")]
                        .into_iter()
                        .map(|(offset, color)| GradientStop {
                            offset,
                            color: color.into(),
                        })
                        .collect(),
                }],
                ..Default::default()
            },
        ),
        create(
            "clip",
            None,
            NodeInit {
                kind: NodeKind::Frame {
                    component_set: None,
                    component: None,
                    layout: None,
                    children: vec![],
                    clip_content: true,
                },
                x: 15.,
                y: 130.,
                width: 35.,
                height: 30.,
                fills: vec![],
                ..Default::default()
            },
        ),
        create(
            "child",
            Some("clip"),
            NodeInit {
                x: -10.,
                y: -10.,
                width: 55.,
                height: 50.,
                fills: vec![solid("#00ff00ff")],
                ..Default::default()
            },
        ),
        create(
            "shadow",
            None,
            NodeInit {
                x: 80.,
                y: 130.,
                width: 30.,
                height: 30.,
                fills: vec![solid("#ffffffff")],
                effects: vec![drop_shadow(DropShadow {
                    color: "#000000ff".into(),
                    x: 20.,
                    y: 0.,
                    blur: 10.,
                    spread: 0.,
                })],
                ..Default::default()
            },
        ),
        create(
            "ellipse",
            None,
            NodeInit {
                kind: NodeKind::Ellipse,
                x: 170.,
                y: 130.,
                width: 50.,
                height: 30.,
                fills: vec![solid("#aa22ccff")],
                ..Default::default()
            },
        ),
        Command::SetSelection {
            ids: vec!["gradient".into()],
            mode: SelectionMode::Replace,
        },
    ];
    for (x, id, align) in [
        (15., "in", StrokeAlign::Inside),
        (85., "mid", StrokeAlign::Center),
        (155., "out", StrokeAlign::Outside),
    ] {
        commands.push(create(
            id,
            None,
            NodeInit {
                x,
                y: 70.,
                width: 40.,
                height: 30.,
                fills: vec![],
                stroke: Some(Stroke {
                    paint: solid("#ffffffff"),
                    width: 10.,
                    align,
                    ..Stroke::default()
                }),
                ..Default::default()
            },
        ));
    }
    session.dispatch(Origin::Ui, commands, None).unwrap();
    session
}

fn exporter(session: &Session) -> Option<Offscreen> {
    let mut export = Offscreen::new(session.fonts());
    match export.gpu() {
        Ok(_) => Some(export),
        Err(ExportError::NoAdapter) => {
            eprintln!("SKIP: no GPU adapter");
            None
        }
        Err(e) => panic!("{e}"),
    }
}

fn pixels(
    gpu: &mut Gpu,
    session: &Session,
    format: TextureFormat,
    scale: f32,
    width: u32,
    height: u32,
) -> Vec<u8> {
    let mut raw = gpu
        .read(
            session.snapshot(),
            (width, height),
            scale,
            format,
            DrawOptions {
                overlays: false,
                background: Some([0; 4]),
            },
        )
        .unwrap();
    if format.remove_srgb_suffix() == TextureFormat::Bgra8Unorm {
        for pixel in raw.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
    }
    raw
}

fn pixel(raw: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    raw[((y * width + x) * 4) as usize..((y * width + x) * 4 + 4) as usize]
        .try_into()
        .unwrap()
}

#[test]
fn gpu_pixels() {
    let session = fixture();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let gpu = export.gpu().unwrap();
    for format in [TextureFormat::Rgba8Unorm, TextureFormat::Bgra8Unorm] {
        for scale in [1., 2., 1.6] {
            eprintln!("Probing {format:?} at {scale}x");
            let px = |p: f32| (p * scale).round() as usize;
            let size = (px(241.) as u32, px(191.) as u32);
            let raw = gpu
                .read(
                    session.snapshot(),
                    size,
                    scale,
                    format,
                    DrawOptions {
                        overlays: false,
                        background: Some([0; 4]),
                    },
                )
                .unwrap();
            let pixel = |x: usize, y: usize| {
                let off = (y * size.0 as usize + x) * 4;
                let mut c: [u8; 4] = raw[off..off + 4].try_into().unwrap();
                if format == TextureFormat::Bgra8Unorm {
                    c.swap(0, 2);
                }
                c
            };
            let at = |x, y| pixel(px(x), px(y));
            assert_eq!(at(25., 25.), [64, 32, 16, 64]);
            assert!((1..64).contains(&at(10., 25.)[3]));
            assert_eq!(at(66., 11.)[3], 0);
            assert_eq!(at(103., 11.)[3], 255);
            assert_eq!(at(103., 48.)[3], 0);
            assert_eq!(at(66., 48.)[3], 255);
            assert_eq!(at(121., 20.), [255, 0, 0, 255]);
            assert_eq!(at(218., 20.), [0, 0, 255, 255]);
            assert!((62..=65).contains(&at(170., 20.)[0]));
            for x in px(120.) + 1..px(220.) {
                let prev = pixel(x - 1, px(30.));
                let c = pixel(x, px(30.));
                assert!(prev[0] >= c[0] && prev[2] <= c[2]);
            }
            for (edge, start) in [(15., 15.), (85., 80.), (155., 145.)] {
                for x in px(edge - 12.)..px(edge + 14.) {
                    let ink = (px(start)..px(start + 10.)).contains(&x);
                    assert_eq!(
                        pixel(x, px(85.))[3],
                        if ink { 255 } else { 0 },
                        "stroke at {x}"
                    );
                }
            }
            assert_eq!(at(15., 140.), [0, 255, 0, 255]);
            assert_eq!(pixel(px(15.) - 1, px(140.))[3], 0);
            assert_eq!(at(50., 140.)[3], 0);
            assert_eq!(at(25., 161.)[3], 0);
            assert_eq!(at(105., 145.), [255; 4]);
            assert_eq!(at(75., 145.)[3], 0);
            assert!(at(115., 145.)[3] > 245);
            assert!((100..=130).contains(&at(130., 145.)[3]));
            for x in px(125.) + 1..px(150.) {
                assert!(pixel(x - 1, px(145.))[3] >= pixel(x, px(145.))[3]);
            }
            assert_eq!(at(145., 145.)[3], 0);
            assert_eq!(at(195., 145.), [170, 34, 204, 255]);
            assert_eq!(at(171., 131.)[3], 0);
        }
    }
}

#[test]
fn png_crops_unpremultiply_and_isolate_subtrees() {
    let session = fixture();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let mut decode = |region, scale, expected| {
        let image = export
            .render_png(&session.snapshot(), region, scale, Some([0; 4]))
            .unwrap();
        assert_eq!((image.width, image.height), expected);
        let mut reader = png::Decoder::new(Cursor::new(image.bytes))
            .read_info()
            .unwrap();
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).unwrap();
        assert_eq!((info.width, info.height), expected);
        move |x: usize, y: usize| -> [u8; 4] {
            let offset = (y * info.width as usize + x) * 4;
            buf[offset..offset + 4].try_into().unwrap()
        }
    };
    let viewport = decode(Region::Viewport, 1.6, (386, 306));
    assert_eq!(viewport(0, 0), [0; 4]);
    assert_eq!(viewport(32, 32), [255, 128, 64, 64]);
    assert_eq!(viewport(192, 16), [255, 0, 0, 255]); // no selection handle
    session
        .dispatch(
            Origin::Ui,
            vec![
                create(
                    "cover",
                    None,
                    NodeInit {
                        x: 15.,
                        y: 130.,
                        width: 35.,
                        height: 30.,
                        ..Default::default()
                    },
                ),
                Command::SetCamera {
                    x: 10.,
                    y: 5.,
                    zoom: 2.,
                },
            ],
            None,
        )
        .unwrap();
    let node = decode(
        Region::Node {
            id: "clip".into(),
            padding: 3.,
        },
        2.,
        (82, 72),
    );
    assert_eq!(node(6, 6), [0, 255, 0, 255]);
    assert_eq!(node(5, 6), [0; 4]);
    let rect = decode(
        Region::Rect {
            x: 15.,
            y: 130.,
            width: 35.,
            height: 30.,
        },
        1.,
        (35, 30),
    );
    assert_eq!(rect(0, 0), [0, 0, 0, 255]);
    let viewport = decode(Region::Viewport, 1., (241, 191));
    assert_eq!(viewport(31, 26), [255, 128, 64, 64]);
}

#[test]
fn invalid_exports_fail_before_opening_a_device() {
    let session = fixture();
    let mut export = Offscreen::default();
    let rect = Region::Rect {
        x: 0.,
        y: 0.,
        width: 4096.,
        height: 4097.,
    };
    assert!(matches!(
        export.render_png(&session.snapshot(), rect, 1., None),
        Err(ExportError::TooLarge { .. })
    ));
    assert!(matches!(
        export.render_png(&session.snapshot(), Region::Viewport, f64::NAN, None),
        Err(ExportError::InvalidRegion)
    ));
    assert!(export.gpu.is_none());
}

#[test]
fn prepare_replaces_waker_and_drop_unregisters_it() {
    let session = fixture();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let gpu = export.gpu().unwrap();
    let mut canvas = CanvasRenderer::new(session.clone(), session.fonts());
    assert!(!canvas.animating());
    let counts = [Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0))];
    for count in &counts {
        let count = count.clone();
        let wake = GpuWaker::new(move || {
            count.fetch_add(1, Ordering::Relaxed);
        });
        canvas.prepare(&GpuContext::new(&gpu.device, &gpu.queue).with_waker(wake));
    }
    let pan = |x| {
        session
            .dispatch(
                Origin::Ui,
                vec![Command::SetCamera { x, y: 0., zoom: 1. }],
                None,
            )
            .unwrap()
    };
    pan(1.);
    drop(canvas);
    pan(2.);
    assert_eq!(counts.map(|c| c.load(Ordering::Relaxed)), [0, 1]);
}

#[test]
fn overlay_tracks_camera_and_editor_without_document_edits() {
    let session = fixture();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let gpu = export.gpu().unwrap();
    let rev = session.snapshot().rev;
    let mut render = |overlays| {
        let snapshot = session.snapshot();
        assert_eq!(snapshot.rev, rev);
        let raw = gpu
            .read(
                snapshot,
                (500, 400),
                2.,
                offscreen_format(),
                DrawOptions {
                    overlays,
                    background: Some([0; 4]),
                },
            )
            .unwrap();
        move |x: usize, y: usize| -> [u8; 4] {
            let offset = (y * 500 + x) * 4;
            raw[offset..offset + 4].try_into().unwrap()
        }
    };
    let blue = [20, 125, 255, 255];
    let initial = render(true);
    assert_eq!(initial(270, 20), blue);
    assert_eq!(initial(270, 21), render(false)(270, 21));
    assert_eq!(initial(240, 20), [255; 4]); // handle centre
    assert_eq!(initial(232, 20), blue);
    session.dispatch(Origin::Input, vec![Command::Input { event: InputEvent::PointerDown {
        x: 230., y: 80., clicks: 1, modifiers: Modifiers::default(),
    } }], None).unwrap();
    session.dispatch(Origin::Input, vec![Command::Input { event: InputEvent::PointerMove {
        x: 260., y: 110., modifiers: Modifiers::default(),
    } }], None).unwrap();
    let marquee = render(true);
    let pixel = marquee(490, 190);
    assert!(pixel[2] > pixel[0] && pixel[3] > 0, "marquee overlay pixel: {pixel:?}");
    session.dispatch(Origin::Input, vec![Command::Input { event: InputEvent::PointerCancel }], None).unwrap();
    session
        .dispatch(
            Origin::Ui,
            vec![
                Command::SetCamera {
                    x: 5.,
                    y: 5.,
                    zoom: 1.,
                },
                Command::SetHover {
                    id: Some("ellipse".into()),
                },
            ],
            None,
        )
        .unwrap();
    let panned = render(true);
    assert_eq!(panned(270, 20), [0; 4]);
    assert_eq!(panned(270, 30), blue);
    assert_eq!(panned(350, 270), blue);
    let clean = render(false);
    assert_eq!(clean(350, 270), [0; 4]);
    assert_ne!(clean(270, 30), blue);
}

mod paths;
mod text;

#[test]
fn clip_chain_reads_every_frame_and_clips_rotated_frames() {
    let session = Arc::new(Session::new());
    let mut commands = vec![Command::SetViewportSize {
        width: 200.,
        height: 80.,
    }];
    for (i, x) in [10., 70., 130.].into_iter().enumerate() {
        let frame = format!("f{i}");
        commands.push(create(
            &frame,
            None,
            NodeInit {
                kind: NodeKind::Frame {
                    component_set: None,
                    component: None,
                    layout: None,
                    children: vec![],
                    clip_content: true,
                },
                x,
                y: 10.,
                width: 40.,
                height: 40.,
                rotation: if i == 2 { 45. } else { 0. },
                fills: vec![],
                ..Default::default()
            },
        ));
        commands.push(create(
            &format!("c{i}"),
            Some(&frame),
            NodeInit {
                x: -10.,
                y: -10.,
                width: 60.,
                height: 60.,
                fills: vec![solid("#00ff00ff")],
                ..Default::default()
            },
        ));
    }
    session.dispatch(Origin::Ui, commands, None).unwrap();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let gpu = export.gpu().unwrap();
    let raw = gpu
        .read(
            session.snapshot(),
            (200, 80),
            1.,
            offscreen_format(),
            DrawOptions {
                overlays: false,
                background: Some([0; 4]),
            },
        )
        .unwrap();
    let a = |x: usize, y: usize| raw[(y * 200 + x) * 4 + 3];
    for x0 in [10usize, 70] {
        assert_eq!(a(x0 + 20, 30), 255, "inside frame at {x0}");
        assert_eq!(a(x0 - 5, 30), 0, "left overflow clipped at {x0}");
        assert_eq!(a(x0 + 45, 30), 0, "right overflow clipped at {x0}");
    }
    assert_eq!(a(150, 30), 255, "rotated frame centre");
    assert_eq!(a(132, 12), 0, "outside the 45° frame, inside its child");
    assert!(
        a(150, 6) > 200,
        "inside the rotated frame near its top vertex: {}",
        a(150, 6)
    );
}

#[test]
fn rotated_rect_has_diagonal_aa_and_format_stable_pixels() {
    let session = Arc::new(Session::new());
    session
        .dispatch(
            Origin::Ui,
            vec![
                Command::SetViewportSize {
                    width: 100.,
                    height: 100.,
                },
                create(
                    "rotated",
                    None,
                    NodeInit {
                        x: 35.,
                        y: 35.,
                        width: 30.,
                        height: 30.,
                        rotation: 45.,
                        fills: vec![solid("#ff0000ff")],
                        ..Default::default()
                    },
                ),
            ],
            None,
        )
        .unwrap();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let image = export
        .render_png(
            &session.snapshot(),
            Region::Node {
                id: "rotated".into(),
                padding: 0.,
            },
            1.,
            None,
        )
        .unwrap();
    assert_eq!((image.width, image.height), (43, 43));
    for scale in [1., 1.6, 2.] {
        let size = ((100. * scale) as u32, (100. * scale) as u32);
        let rgba = pixels(
            export.gpu().unwrap(),
            &session,
            TextureFormat::Rgba8Unorm,
            scale,
            size.0,
            size.1,
        );
        let bgra = pixels(
            export.gpu().unwrap(),
            &session,
            TextureFormat::Bgra8Unorm,
            scale,
            size.0,
            size.1,
        );
        assert_eq!(rgba, bgra, "rotated pixels differ at {scale}x");
        let centre = pixel(&rgba, size.0, (50. * scale) as u32, (50. * scale) as u32);
        assert_eq!(centre, [255, 0, 0, 255]);
        assert_eq!(pixel(&rgba, size.0, (35. * scale) as u32, (35. * scale) as u32)[3], 0);
        let aa = rgba
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[3] > 0 && p[3] < 255)
            .count();
        assert!(aa > 8, "45 degree edge has no AA ramp at {scale}x");
    }
}

#[test]
fn rounded_rotated_frame_clips_child_at_corner() {
    let session = Arc::new(Session::new());
    session
        .dispatch(
            Origin::Ui,
            vec![
                Command::SetViewportSize {
                    width: 100.,
                    height: 100.,
                },
                create(
                    "frame",
                    None,
                    NodeInit {
                        kind: NodeKind::Frame {
                            component_set: None,
                            component: None,
                            layout: None,
                            children: vec![],
                            clip_content: true,
                        },
                        x: 25.,
                        y: 25.,
                        width: 40.,
                        height: 40.,
                        rotation: 22.,
                        corner_radius: [12.; 4],
                        fills: vec![],
                        ..Default::default()
                    },
                ),
                create(
                    "child",
                    Some("frame"),
                    NodeInit {
                        x: -10.,
                        y: -10.,
                        width: 60.,
                        height: 60.,
                        fills: vec![solid("#00ff00ff")],
                        ..Default::default()
                    },
                ),
            ],
            None,
        )
        .unwrap();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let raw = pixels(
        export.gpu().unwrap(),
        &session,
        TextureFormat::Rgba8Unorm,
        1.,
        100,
        100,
    );
    assert_eq!(pixel(&raw, 100, 50, 50)[3], 255);
    assert_eq!(pixel(&raw, 100, 35, 21)[3], 0);
}

#[test]
fn rotated_text_stays_inside_oriented_box_and_shadow_offset_rotates() {
    let session = Arc::new(Session::new());
    session
        .dispatch(
            Origin::Ui,
            vec![
                Command::SetViewportSize {
                    width: 180.,
                    height: 140.,
                },
                create(
                    "text",
                    None,
                    NodeInit {
                        kind: NodeKind::Text {
                            content: "Rotated".into(),
                            font_family: "Inter".into(),
                            font_size: 32.,
                            italic: false,
                            underline: false,
                            strikethrough: false,
                            spans: vec![],
                            font_weight: 400,
                            line_height: None,
                            letter_spacing: 0.,
                            align: TextAlign::Left,
                            sizing: TextSizing::AutoWidth,
                        },
                        x: 20.,
                        y: 15.,
                        rotation: 31.,
                        fills: vec![solid("#ff4000ff")],
                        ..Default::default()
                    },
                ),
                create(
                    "shadow",
                    None,
                    NodeInit {
                        x: 90.,
                        y: 30.,
                        width: 20.,
                        height: 20.,
                        rotation: 90.,
                        fills: vec![solid("#ffffffff")],
                        effects: vec![drop_shadow(DropShadow {
                            color: "#000000ff".into(),
                            x: 20.,
                            y: 0.,
                            blur: 2.,
                            spread: 0.,
                        })],
                        ..Default::default()
                    },
                ),
            ],
            None,
        )
        .unwrap();
    let text_item = session
        .snapshot()
        .display_list
        .iter()
        .find(|item| item.node.id == "text")
        .unwrap()
        .clone();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let raw = pixels(
        export.gpu().unwrap(),
        &session,
        TextureFormat::Rgba8Unorm,
        1.,
        180,
        140,
    );
    let inverse = text_item.transform.inverse().unwrap();
    for (i, p) in raw.as_chunks::<4>().0.iter().enumerate() {
        if p[3] == 0 || p[0] < 200 {
            continue;
        }
        let world = inverse.apply(Point {
            x: (i as u32 % 180) as f64 + 0.5,
            y: (i as u32 / 180) as f64 + 0.5,
        });
        assert!(
            world.x >= -4. && world.x <= text_item.size.0 + 4.,
            "ink outside x: {world:?} size {:?}",
            text_item.size
        );
        assert!(
            world.y >= -4. && world.y <= text_item.size.1 + 4.,
            "ink outside y: {world:?} size {:?}",
            text_item.size
        );
    }
    assert!(pixel(&raw, 180, 100, 55)[3] > 10, "local x shadow did not rotate down");
    assert_eq!(pixel(&raw, 180, 130, 40)[3], 0, "shadow leaked along world x");
}

#[test]
fn translation_snapping_keeps_text_and_outline_crisp() {
    let make = |camera_x| {
        let session = Arc::new(Session::new());
        session
            .dispatch(
                Origin::Ui,
                vec![
                    Command::SetViewportSize {
                        width: 100.,
                        height: 70.,
                    },
                    Command::SetCamera {
                        x: camera_x,
                        y: 0.,
                        zoom: 1.,
                    },
                    create(
                        "text",
                        None,
                        NodeInit {
                            kind: NodeKind::Text {
                                content: "H".into(),
                                font_family: "Inter".into(),
                                font_size: 24.,
                                italic: false,
                                underline: false,
                                strikethrough: false,
                                spans: vec![],
                                font_weight: 400,
                                line_height: None,
                                letter_spacing: 0.,
                                align: TextAlign::Left,
                                sizing: TextSizing::AutoWidth,
                            },
                            x: 10.,
                            y: 10.,
                            fills: vec![solid("#ff4000ff")],
                            ..Default::default()
                        },
                    ),
                    Command::SetSelection {
                        ids: vec!["text".into()],
                        mode: SelectionMode::Replace,
                    },
                ],
                None,
            )
            .unwrap();
        session
    };
    let a = make(0.);
    let b = make(0.3);
    let Some(mut ea) = exporter(&a) else {
        return;
    };
    let Some(mut eb) = exporter(&b) else {
        return;
    };
    for format in [TextureFormat::Rgba8Unorm, TextureFormat::Bgra8Unorm] {
        let pa = pixels(ea.gpu().unwrap(), &a, format, 1., 100, 70);
        let pb = pixels(eb.gpu().unwrap(), &b, format, 1., 100, 70);
        let alpha = |data: &[u8]| data.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
        let max_alpha = |data: &[u8]| data.as_chunks::<4>().0.iter().map(|p| p[3]).max().unwrap();
        let outline = |data: &[u8]| {
            data.as_chunks::<4>()
                .0
                .iter()
                .filter(|p| p[2] > 200 && p[1] > 80)
                .count()
        };
        assert_eq!(alpha(&pa), alpha(&pb), "text changed ink count in {format:?}");
        assert_eq!(max_alpha(&pa), max_alpha(&pb), "text softened in {format:?}");
        assert_eq!(outline(&pa), outline(&pb), "outline softened in {format:?}");
    }
}

#[test]
fn pen_preview_grows_overlay_without_document_changes() {
    let session = Session::new();
    let Some(mut export) = exporter(&session) else { return };
    let gpu = export.gpu().unwrap();
    let input = |event| {
        session.dispatch(Origin::Input, vec![Command::Input { event }], None).unwrap();
    };
    let mut read = |overlays| {
        gpu.read(session.snapshot(), (400, 400), 1., offscreen_format(),
            DrawOptions { overlays, background: Some([0; 4]) }).unwrap()
    };
    let before = read(true);
    let rev = session.snapshot().rev;
    input(InputEvent::Key { key: "p".into(), down: true, modifiers: Modifiers::default() });
    input(InputEvent::PointerDown { x: 60., y: 200., clicks: 1, modifiers: Modifiers::default() });
    input(InputEvent::PointerUp { x: 60., y: 40. });
    input(InputEvent::PointerDown { x: 340., y: 200., clicks: 1, modifiers: Modifiers::default() });
    input(InputEvent::PointerMove { x: 340., y: 360., modifiers: Modifiers::default() });
    assert_eq!(session.snapshot().rev, rev);
    assert!(session.snapshot().overlay.stems.len() > 18);
    let raw = read(true);
    for (x, y) in [(60, 200), (60, 40), (60, 110), (200, 80)] {
        assert!(raw[(y * 400 + x) * 4 + 3] > 0, "missing overlay at {x}, {y}");
    }
    assert_eq!(read(false), before);
}

#[test]
fn inline_marks_follow_text_and_never_leak_into_exports() {
    for rotation in [0., 37.] {
        let session = Session::new();
        let create = create("t", None, NodeInit {
            x: 80., y: 80., rotation, fills: vec![solid("#ff0000ff")],
            kind: NodeKind::Text {
                content: "MMMM".into(), font_family: "Inter".into(), font_size: 32.,
                italic: false,
                underline: false,
                strikethrough: false,
                spans: vec![],
                font_weight: 400, line_height: None, letter_spacing: 0.,
                align: TextAlign::Left, sizing: TextSizing::AutoWidth,
            },
            ..Default::default()
        });
        session.dispatch(Origin::Input, vec![create,
            Command::BeginTextEdit { id: "t".into(), created_empty: false },
            Command::SetTextSelection { anchor: 1, caret: 3 },
        ], None).unwrap();
        let Some(mut export) = exporter(&session) else { return };
        let gpu = export.gpu().unwrap();
        let mut read = |overlays| gpu.read(session.snapshot(), (280, 220), 1., offscreen_format(),
            DrawOptions { overlays, background: Some([0; 4]) }).unwrap();
        let committed = read(false);
        for marked in [false, true] {
            if marked {
                session.dispatch(Origin::Input, vec![Command::SetComposition {
                    composition: Some(Composition { text: "ii".into(), cursor: 1 }),
                }], None).unwrap();
            }
            let raw = read(true);
            let snapshot = session.snapshot();
            let g = snapshot.overlay.text_edit.as_ref().unwrap();
            let inverse = snapshot.display_list[0].transform.inverse().unwrap();
            let area = if marked { g.underline[0] } else { g.selection[0] };
            let (mut caret, mut highlight, mut glyph) = (0, 0, 0);
            for (i, px) in raw.chunks_exact(4).enumerate() {
                if px[0] > 100 && committed[i*4] < 20 { glyph += 1; }
                if px[2] < 30 || px[2] <= px[0] { continue; }
                let p = inverse.apply(Point { x: (i%280) as f64 + 0.5, y: (i/280) as f64 + 0.5 });
                let near = |r: Rect| p.x >= r.x-1. && p.x <= r.x+r.width+1.
                    && p.y >= r.y-1. && p.y <= r.y+r.height+1.;
                assert!(near(g.caret) || near(area), "{p:?}");
                if near(g.caret) && px[3] > 100 { caret += 1; }
                if near(area) && !near(g.caret) { highlight += 1; }
            }
            assert!(caret > 8 && highlight > 4, "{rotation} {marked} {caret} {highlight}");
            if marked { assert!(glyph > 10); }
            assert_eq!(read(false), committed);
        }
    }
}
mod effects;
mod images;

#[test]
fn insertion_bar_follows_rotated_flow_and_stays_thin() {
    for rotation in [0_f64, 30.] {
        let child = NodeInit {
            width: 40.,
            height: 40.,
            ..Default::default()
        };
        let session = Session::with_initial_commands(vec![
            create(
                "f",
                None,
                NodeInit {
                    x: 50.,
                    y: 50.,
                    width: 200.,
                    height: 200.,
                    rotation,
                    kind: NodeKind::Frame {
                        component_set: None,
                        component: None,
                        children: vec![],
                        clip_content: true,
                        layout: Some(AutoLayout {
                            gap: 10.,
                            ..Default::default()
                        }),
                    },
                    ..Default::default()
                },
            ),
            create("a", Some("f"), child.clone()),
            create("b", Some("f"), child),
            Command::SetSelection {
                ids: vec!["a".into()],
                mode: SelectionMode::Replace,
            },
        ])
        .unwrap();
        let Some(mut export) = exporter(&session) else {
            return;
        };
        let (sin, cos) = rotation.to_radians().sin_cos();
        let world = |x: f64, y: f64| {
            (
                150. + cos * (x - 100.) - sin * (y - 100.),
                150. + sin * (x - 100.) + cos * (y - 100.),
            )
        };
        let (x, y) = world(20., 20.);
        let modifiers = Modifiers::default();
        let press = InputEvent::PointerDown {
            x,
            y,
            clicks: 1,
            modifiers,
        };
        let (x, y) = world(110., 20.);
        for event in [press, InputEvent::PointerMove { x, y, modifiers }] {
            session
                .dispatch(Origin::Input, vec![Command::Input { event }], None)
                .unwrap();
        }
        let raw = export
            .gpu()
            .unwrap()
            .read(
                session.snapshot(),
                (600, 600),
                2.,
                offscreen_format(),
                DrawOptions {
                    overlays: true,
                    background: Some([0; 4]),
                },
            )
            .unwrap();
        for y in [8., 20., 32.] {
            let accent = |x| {
                let (u, v) = world(x, y);
                let [r, _, b, _] = pixel(&raw, 600, (u * 2.) as u32, (v * 2.) as u32);
                b.saturating_sub(r)
            };
            assert!(accent(90.) > 50);
            assert_eq!(accent(92.), 0);
        }
    }
}

#[test]
fn inactive_page_viewport_has_its_own_background() {
    let s = fixture();
    let Some(mut export) = exporter(&s) else {
        return;
    };
    s.dispatch(
        Origin::Ui,
        vec![Command::CreatePage {
            id: Some("green".into()),
            name: None,
            index: None,
            background: Some("#00ff00ff".into()),
        }],
        None,
    )
    .unwrap();
    let page = s.page_snapshot(Some("green")).unwrap();
    let image = export
        .render_png(&page, Region::Viewport, 1., None)
        .unwrap();
    let mut reader = png::Decoder::new(Cursor::new(image.bytes))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut buf).unwrap();
    assert!(buf.chunks_exact(4).all(|pixel| pixel == [0, 255, 0, 255]));
    assert_eq!(s.editor_state().active_page, "p1");
}

mod guides;
