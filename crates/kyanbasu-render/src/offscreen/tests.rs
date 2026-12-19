use super::*;
use kyanbasu_core::*;
use nsh_gpu::GpuWaker;
use std::{
    io::Cursor,
    sync::atomic::{AtomicUsize, Ordering},
};

fn create(id: &str, parent: Option<&str>, node: NodeInit) -> Command {
    Command::CreateNode {
        id: Some(id.into()),
        parent: parent.map(String::from),
        index: None,
        node,
    }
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
                shadow: Some(DropShadow {
                    color: "#000000ff".into(),
                    x: 20.,
                    y: 0.,
                    blur: 10.,
                    spread: 0.,
                    visible: true,
                }),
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
