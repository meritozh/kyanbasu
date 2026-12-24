use super::*;
use crate::{SceneRenderer, atlas::Atlas};

pub(super) fn text(content: &str, x: f64, y: f64, font_size: f32) -> NodeInit {
    NodeInit {
        x,
        y,
        kind: NodeKind::Text {
            content: content.into(),
            font_family: "Inter".into(),
            font_size,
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
        fills: vec![solid("#ff4000ff")],
        ..Default::default()
    }
}

fn read(
    gpu: &mut Gpu,
    session: &Session,
    scale: f32,
    format: TextureFormat,
    w: u32,
    h: u32,
) -> Vec<u8> {
    let px = |n| (n as f32 * scale).round() as u32;
    let mut raw = gpu
        .read(
            session.snapshot(),
            (px(w), px(h)),
            scale,
            format,
            DrawOptions {
                background: Some([0; 4]),
                overlays: false,
            },
        )
        .unwrap();
    if format == TextureFormat::Bgra8Unorm {
        for p in raw.as_chunks_mut::<4>().0 {
            p.swap(0, 2);
        }
    }
    raw
}

fn atlas(gpu: &Gpu) -> &Atlas {
    &gpu.canvas.scene.as_ref().unwrap().atlas
}

fn cases() -> impl Iterator<Item = (TextureFormat, f32)> {
    [TextureFormat::Rgba8Unorm, TextureFormat::Bgra8Unorm]
        .into_iter()
        .flat_map(|format| [1., 2., 1.6].into_iter().map(move |scale| (format, scale)))
}

#[test]
fn ink_bounds_japanese_painter_order_and_frame_scissor() {
    let session = Session::new();
    let label = |y| text("Hamburg", 10., y, 32.);
    let panel = |y| NodeInit {
        x: 5.,
        y,
        width: 190.,
        height: 50.,
        fills: vec![solid("#0000ffff")],
        ..Default::default()
    };
    session
        .dispatch(
            Origin::Ui,
            vec![
                create("latin", None, label(10.)),
                create("jp", None, text("キャンバス", 10., 70., 32.)),
                create("behind", None, label(130.)),
                create("cover", None, panel(125.)),
                create("base", None, panel(185.)),
                create("above", None, label(190.)),
                create(
                    "clip",
                    None,
                    NodeInit {
                        x: 40.,
                        y: 250.,
                        width: 60.,
                        height: 50.,
                        kind: NodeKind::Frame {
                            component_set: None,
                            component: None,
                            layout: None,
                            children: vec![],
                            clip_content: true,
                        },
                        opacity: 0.5,
                        fills: vec![],
                        ..Default::default()
                    },
                ),
                create("child", Some("clip"), text("Hamburg", -30., 0., 32.)),
            ],
            None,
        )
        .unwrap();
    let snapshot = session.snapshot();
    let runs = |i: usize| &snapshot.display_list[i].text.as_ref().unwrap().runs;
    let font = session.fonts().get(runs(0)[0].font).unwrap();
    assert_eq!(
        font.as_ref().as_ref(),
        include_bytes!("../../../../../assets/fonts/Inter-Regular.ttf")
    );
    assert!(
        runs(1)
            .iter()
            .flat_map(|r| r.glyphs.iter())
            .all(|g| g.id != 0)
    );
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let gpu = export.gpu().unwrap();
    for (format, scale) in cases() {
        eprintln!("Text pixels {format:?} at {scale}x");
        let raw = read(gpu, &session, scale, format, 200, 300);
        let px = |p: f32| (p * scale).round() as usize;
        let pixel = |x, y| -> [u8; 4] {
            let offset: usize = (y * px(200.) + x) * 4;
            raw[offset..offset + 4].try_into().unwrap()
        };
        for (row, id) in [(0, "latin"), (1, "jp")] {
            let bounds = snapshot.node(id).unwrap().bounds;
            let mut ink = 0;
            for y in row * px(60.)..(row + 1) * px(60.) {
                for x in 0..px(200.) {
                    if pixel(x, y)[3] > 0 {
                        assert!(
                            bounds.contains(Point {
                                x: (x as f64 + 0.5) / scale as f64,
                                y: (y as f64 + 0.5) / scale as f64,
                            }),
                            "{id} ink ({x},{y}) outside {bounds:?}"
                        );
                        ink += 1;
                    }
                }
            }
            assert!(ink > 300, "{id} had only {ink} ink pixels");
        }
        let mut clipped_ink = 0;
        let mut masked = 0;
        for y in 0..px(60.) {
            for x in 0..px(200.) {
                let reference = pixel(x, y);
                let clipped = pixel(x, y + px(240.));
                if (px(40.)..px(100.)).contains(&x) {
                    if reference[3] == 255 {
                        // Half coverage may round either way after filtering.
                        assert!((127..=128).contains(&clipped[3]));
                        assert_eq!(clipped, [clipped[3], 32, 0, clipped[3]]);
                        clipped_ink += 1;
                    }
                } else {
                    assert_eq!(clipped, [0; 4]);
                    masked += usize::from(reference[3] == 255);
                }
                if reference[3] == 255 {
                    assert_eq!(pixel(x, y + px(120.)), [0, 0, 255, 255]);
                    assert_eq!(pixel(x, y + px(180.)), [255, 64, 0, 255]);
                }
            }
        }
        assert!(clipped_ink > 50 && masked > 50);
    }
    let image = export
        .render_png(
            &snapshot,
            Region::Node {
                id: "behind".into(),
                padding: 0.,
            },
            2.,
            None,
        )
        .unwrap();
    let mut reader = png::Decoder::new(Cursor::new(image.bytes))
        .read_info()
        .unwrap();
    let mut data = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut data).unwrap();
    assert!(data.as_chunks::<4>().0.contains(&[255, 64, 0, 255]));
}

#[test]
fn atlas_pressure_preserves_all_glyphs() {
    let session = Session::new();
    session
        .dispatch(
            Origin::Ui,
            vec![
                create("first", None, text("ABCDEFGHIJKLM", 5., 0., 40.)),
                create("second", None, text("NOPQRSTUVWXYZ", 5., 55., 40.)),
                create("again", None, text("ABCDEFGHIJKLM", 5., 110., 40.)),
            ],
            None,
        )
        .unwrap();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let gpu = export.gpu().unwrap();
    for (format, scale) in cases() {
        let reference = read(gpu, &session, scale, format, 420, 165);
        assert!(reference.contains(&255));
        let scene = gpu.canvas.scene.as_mut().unwrap();
        *scene = SceneRenderer::with_fonts(&gpu.device, format, session.fonts());
        scene.atlas = Atlas::with_side(&gpu.device, session.fonts(), 128);
        // Prime the cache with a different size, then force both stale
        // eviction and growth while earlier quads are still in the stream.
        read(gpu, &session, 0.75, format, 420, 165);
        let actual = read(gpu, &session, scale, format, 420, 165);
        assert!(atlas(gpu).evictions > 0);
        assert!(atlas(gpu).page_count() > 1);
        assert!(
            actual == reference,
            "atlas changed {format:?} pixels at {scale}x"
        );
        gpu.canvas.scene = Some(SceneRenderer::with_fonts(
            &gpu.device,
            format,
            session.fonts(),
        ));
    }
}

#[test]
fn zoom_reuses_nearest_bucket_until_gesture_ends() {
    let session = Session::new();
    let dispatch = |commands| session.dispatch(Origin::Input, commands, None).unwrap();
    dispatch(vec![create("label", None, text("H", 0., 0., 20.))]);
    let bounds = session.node("label").unwrap().bounds;
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let gpu = export.gpu().unwrap();
    let camera = |zoom| Command::SetCamera { x: 0., y: 0., zoom };
    for (format, scale) in cases() {
        let mut check = |commands, zoom: f32| {
            dispatch(commands);
            let raw = read(gpu, &session, scale, format, 300, 360);
            assert_eq!(session.node("label").unwrap().bounds, bounds);
            let ppem = (20. * zoom * scale).round().min(256.) as u16;
            assert_eq!(atlas(gpu).buckets(), [ppem].into());
            raw.as_chunks::<4>().0.iter().filter(|p| p[3] > 128).count()
        };
        let initial = check(vec![camera(1.)], 1.);
        assert!(initial > 10);
        check(vec![camera(2.)], 2.);
        check(vec![camera(1.)], 1.);
        let stretched = check(
            vec![
                Command::BeginGesture {
                    label: "Pinch".into(),
                },
                camera(1.8),
            ],
            2.,
        );
        assert!(stretched > 2 * initial);
        let settled = check(vec![Command::CommitGesture], 1.8);
        assert!(settled > 2 * initial);
        assert!(check(vec![camera(16.)], 16.) > 100 * initial);
        gpu.canvas.scene = Some(SceneRenderer::with_fonts(
            &gpu.device,
            format,
            session.fonts(),
        ));
    }
}

#[test]
fn horizontal_bins_move_ink_by_quarter_pixels() {
    let session = Session::new();
    let commands = (0..4)
        .map(|bin| {
            create(
                &format!("bin{bin}"),
                None,
                text("H", 5. + bin as f64 / 4., 50. * bin as f64, 32.),
            )
        })
        .collect();
    session.dispatch(Origin::Ui, commands, None).unwrap();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let raw = read(
        export.gpu().unwrap(),
        &session,
        1.,
        offscreen_format(),
        40,
        200,
    );
    let centers: Vec<_> = raw
        .as_chunks::<{ 50 * 40 * 4 }>()
        .0
        .iter()
        .map(|row| {
            let mut mass = 0.;
            let mut moment = 0.;
            for (i, p) in row.as_chunks::<4>().0.iter().enumerate() {
                mass += p[3] as f32;
                moment += (i % 40) as f32 * p[3] as f32;
            }
            moment / mass
        })
        .collect();
    for pair in centers.windows(2) {
        assert!((pair[1] - pair[0] - 0.25).abs() < 0.03, "{centers:?}");
    }
}

#[test]
fn glyphs_obey_rotated_clip_with_oversized_corner_radius() {
    let session = Session::new();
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
                        x: 25.,
                        y: 25.,
                        width: 50.,
                        height: 50.,
                        rotation: 45.,
                        corner_radius: [100.; 4],
                        fills: vec![],
                        kind: NodeKind::Frame {
                            component_set: None,
                            component: None,
                            layout: None,
                            clip_content: true,
                            children: vec![],
                        },
                        ..Default::default()
                    },
                ),
                create("ink", Some("frame"), text("MMMMMMMMMMMM", -40., 7., 32.)),
            ],
            None,
        )
        .unwrap();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let raw = read(
        export.gpu().unwrap(),
        &session,
        1.,
        TextureFormat::Rgba8Unorm,
        100,
        100,
    );
    let mut ink = 0;
    for y in 0..100 {
        for x in 0..100 {
            if pixel(&raw, 100, x, y)[3] > 0 {
                ink += 1;
                assert!(
                    (x as f64 - 49.5).hypot(y as f64 - 49.5) < 26.,
                    "leak at {x},{y}"
                );
            }
        }
    }
    assert!(ink > 100);
}

#[test]
fn rich_runs_cache_scalar_ranges_and_paint_bars_on_opposite_sides_of_baseline() {
    let session = Session::new();
    let mut rich = text("éMMM", 0., 60., 24.);
    let NodeKind::Text { spans, .. } = &mut rich.kind else {
        unreachable!()
    };
    spans.push(TextSpan {
        start: 1,
        end: 3,
        style: TextSpanStyle {
            font_size: Some(36.),
            underline: Some(true),
            strikethrough: Some(true),
            color: Some("#00ff00ff".into()),
            ..Default::default()
        },
    });
    session
        .dispatch(
            Origin::Ui,
            vec![
                create("plain", None, text("éMMM", 0., 0., 24.)),
                create("rich", None, rich),
            ],
            None,
        )
        .unwrap();
    let snapshot = session.snapshot();
    let plain = snapshot.display_list[0].text.as_ref().unwrap();
    let rich = snapshot.display_list[1].text.as_ref().unwrap();
    assert!(plain.metrics.width < rich.metrics.width);
    assert!(
        plain
            .runs
            .iter()
            .all(|r| r.underline.is_none() && r.strikethrough.is_none())
    );
    let run = rich
        .runs
        .iter()
        .find(|r| r.color == [0, 255, 0, 255])
        .unwrap();
    assert_eq!(run.font_size, 36.);
    assert_eq!(run.glyphs.len(), 2);
    let baseline = rich.metrics.lines[0].baseline as f64;
    let underline = run.underline.unwrap();
    let strike = run.strikethrough.unwrap();
    assert!(strike.y < baseline && baseline < underline.y);
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let raw = read(
        export.gpu().unwrap(),
        &session,
        2.,
        TextureFormat::Rgba8Unorm,
        180,
        120,
    );
    for bar in [underline, strike] {
        let y = ((60. + bar.y + bar.height * 0.5) * 2.) as usize;
        for x in (bar.x * 2.) as usize + 2..((bar.x + bar.width) * 2.) as usize - 2 {
            let index = (y * 360 + x) * 4;
            assert!(
                raw[index + 1] > 128 && raw[index] == 0,
                "missing green bar at {x},{y}"
            );
        }
    }
}

#[test]
fn emoji_mixed_batch_decorations_and_shadow_masks() {
    let session = Session::new();
    let mut label = text("ABC        日本🎨🚀👨‍👩‍👧‍👦", 8., 8., 36.);
    label.fills = vec![solid("#ffffffff")];
    if let NodeKind::Text { spans, .. } = &mut label.kind {
        spans.push(TextSpan {
            start: 3,
            end: 11,
            style: TextSpanStyle {
                underline: Some(true),
                strikethrough: Some(true),
                color: Some("#00ff00ff".into()),
                ..Default::default()
            },
        });
    }
    session
        .dispatch(
            Origin::Ui,
            vec![
                create(
                    "box",
                    None,
                    NodeInit {
                        width: 4.,
                        height: 4.,
                        fills: vec![solid("#ffffffff")],
                        ..Default::default()
                    },
                ),
                create("label", None, label),
            ],
            None,
        )
        .unwrap();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let gpu = export.gpu().unwrap();
    for (format, scale) in cases() {
        let pixels = read(gpu, &session, scale, format, 360, 90);
        let batches = &gpu.canvas.scene.as_ref().unwrap().batches;
        assert_eq!(batches.len(), 1);
        assert!(batches[0].mono_page.is_some() && batches[0].color_page.is_some());
        let px = pixels.as_chunks::<4>().0;
        assert!(px.iter().all(|p| p[..3].iter().all(|&c| c <= p[3])));
        assert!(
            px.iter()
                .filter(|p| p[0] > 100 && p[1] > 40 && p[2] < 100)
                .count()
                > 100
        );
        let rows: Vec<_> = px
            .chunks_exact((360. * scale) as usize)
            .enumerate()
            .filter(|(_, row)| {
                row.iter().filter(|p| p[0] == 0 && p[1] > 100).count() > (48. * scale) as usize
            })
            .map(|(y, _)| y)
            .collect();
        assert!(
            rows.len() >= 2 && rows.last().unwrap() - rows[0] > (5. * scale) as usize,
            "{format:?} {scale} {rows:?}"
        );
    }
    let mut emoji = text("🎨", 8., 8., 48.);
    let shadow = DropShadow {
        x: 64.,
        y: 0.,
        blur: 0.,
        spread: 0.,
        color: "#ff00ffff".into(),
    };
    emoji.effects = vec![
        drop_shadow(shadow.clone()),
        effect(
            "in",
            EffectKind::InnerShadow {
                shadow: DropShadow {
                    color: "#00ffffff".into(),
                    ..shadow
                },
            },
        ),
    ];
    session
        .dispatch(Origin::Ui, vec![Command::NewDocument], None)
        .unwrap();
    session
        .dispatch(Origin::Ui, vec![create("emoji", None, emoji)], None)
        .unwrap();
    for (format, scale) in cases() {
        let pixels = read(gpu, &session, scale, format, 128, 90);
        let mut matches = 0;
        for row in pixels
            .as_chunks::<4>()
            .0
            .chunks_exact((128. * scale) as usize)
        {
            for (p, q) in row.iter().zip(&row[(64. * scale) as usize..]) {
                if p[3] > 240 && p[0] < 10 && p[1] > 230 && q[0] > 230 && q[1] < 10 && q[2] > 230 {
                    matches += 1;
                }
            }
        }
        assert!(matches > 200, "{format:?} {scale} {matches}");
    }
}
