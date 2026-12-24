use super::*;

fn scene(mut commands: Vec<Command>) -> Session {
    let session = Session::new();
    commands.insert(
        0,
        Command::SetViewportSize {
            width: 160.,
            height: 160.,
        },
    );
    session.dispatch(Origin::Ui, commands, None).unwrap();
    session
}
fn rect(x: f64, y: f64, width: f64, height: f64) -> NodeInit {
    NodeInit {
        x,
        y,
        width,
        height,
        fills: vec![solid("#ff5010ff")],
        ..Default::default()
    }
}
fn backdrop(radius: f32) -> Effect {
    effect(
        "backdrop",
        EffectKind::BackgroundBlur {
            blur: Blur {
                radius,
            },
        },
    )
}
fn check(session: &Session, mut verify: impl FnMut(&[u8], u32)) {
    let mut export = exporter(session).expect("Metal adapter");
    for format in [TextureFormat::Rgba8Unorm, TextureFormat::Bgra8Unorm] {
        for s in [1, 2] {
            let raw = pixels(
                export.gpu().unwrap(),
                session,
                format,
                s as f32,
                160 * s,
                160 * s,
            );
            assert!(
                raw.chunks_exact(4)
                    .all(|p| p[..3].iter().all(|c| *c <= p[3]))
            );
            verify(&raw, s);
        }
    }
}
#[test]
fn falloff_and_downsample() {
    for radius in [8., 40.] {
        let session = scene(vec![create(
            "r",
            None,
            NodeInit {
                effects: vec![layer(radius)],
                ..rect(48., 48., 64., 64.)
            },
        )]);
        check(&session, |raw, s| {
            let a = |x| pixel(raw, 160 * s, x * s, 80 * s)[3];
            assert!(
                a(80) > a(48) && a(48) > a(44) && a(44) > a(30) && a(44) > 10,
                "{} {} {} {}",
                a(80),
                a(48),
                a(44),
                a(30)
            );
        });
    }
}

#[test]
fn opacity_isolates_frame_and_group() {
    for group in [true, false] {
        let parent = (!group).then_some("container");
        let mut commands = vec![];
        if !group {
            commands.push(create(
                "container",
                None,
                NodeInit {
                    kind: NodeKind::Frame {
                        component_set: None,
                        component: None,
                        layout: None,
                        children: vec![],
                        clip_content: true,
                    },
                    opacity: 0.5,
                    fills: vec![],
                    ..rect(0., 0., 100., 100.)
                },
            ));
        }
        commands.push(create("a", parent, rect(10., 10., 60., 60.)));
        commands.push(create(
            "b",
            parent,
            NodeInit {
                fills: vec![solid("#00ff00ff")],
                ..rect(40., 10., 80., 60.)
            },
        ));
        if group {
            commands.push(Command::GroupNodes {
                ids: vec!["a".into(), "b".into()],
                id: Some("container".into()),
                name: None,
            });
            commands.push(Command::UpdateNode {
                ignore_constraints: false,
                id: "container".into(),
                patch: NodePatch {
                    opacity: Some(0.5),
                    ..Default::default()
                },
            });
        }
        let session = scene(commands);
        check(&session, |raw, s| {
            let p = |x| pixel(raw, 160 * s, x * s, 30 * s);
            assert_eq!(p(20)[3], 128);
            assert_eq!(p(50), [0, 128, 0, 128]);
            assert_eq!(p(50), p(85));
            assert_eq!(p(110)[3], if group { 128 } else { 0 });
        });
    }
}

fn stripes() -> Vec<Command> {
    (0..20)
        .map(|i| {
            create(
                &format!("stripe{i}"),
                None,
                NodeInit {
                    fills: vec![solid(if i % 2 == 0 { "#ffffffff" } else { "#000000ff" })],
                    ..rect(i as f64 * 8., 0., 8., 160.)
                },
            )
        })
        .collect()
}
#[test]
fn rotated_rounded_backdrop_has_zero_leaks() {
    let mut commands = stripes();
    commands.push(create(
        "glass",
        None,
        NodeInit {
            rotation: 29.,
            corner_radius: [18.; 4],
            fills: vec![],
            effects: vec![backdrop(12.)],
            ..rect(30., 48., 100., 64.)
        },
    ));
    let session = scene(commands);
    check(&session, |raw, s| {
        let (sin, cos) = 29f64.to_radians().sin_cos();
        let mut changed = 0;
        for y in 0..160 * s {
            for x in 0..160 * s {
                let u = (x as f64 + 0.5) / s as f64 - 80.;
                let v = (y as f64 + 0.5) / s as f64 - 80.;
                let dx = (cos * u + sin * v).abs() - 32.;
                let dy = (cos * v - sin * u).abs() - 14.;
                let d = dx.max(0.).hypot(dy.max(0.)) - 18.;
                let c = pixel(raw, 160 * s, x, y)[0];
                let sharp = if (x / (8 * s)) % 2 == 0 { 255 } else { 0 };
                if d > 0. {
                    assert_eq!(c, sharp, "leak at {x},{y} d={d}");
                } else if c.abs_diff(sharp) > 40 {
                    changed += 1;
                }
            }
        }
        assert!(changed > 5000 * s * s);
    });
}
#[test]
fn backdrop_preserves_evenodd_hole() {
    let mut commands = stripes();
    commands.push(create(
        "glass",
        None,
        NodeInit {
            kind: NodeKind::Path {
                path: "M0 0H100V100H0Z M25 25H75V75H25Z".into(),
                fill_rule: FillRule::EvenOdd,
            },
            fills: vec![],
            effects: vec![backdrop(12.)],
            ..rect(30., 30., 100., 100.)
        },
    ));
    check(&scene(commands), |raw, s| {
        let c = |x| pixel(raw, 160 * s, x * s, 80 * s)[0];
        assert_eq!(c(80), 255);
        assert!((80..175).contains(&c(40)));
    });
}
fn shadow() -> DropShadow {
    DropShadow {
        color: "#0000ffff".into(),
        x: 50.,
        y: 0.,
        blur: 4.,
        spread: 1.,
    }
}
#[test]
fn mirrored_glyphs_and_local_shadow_reflect_together() {
    let session = scene(vec![create(
        "ink",
        None,
        NodeInit {
            kind: NodeKind::Text {
                content: "F".into(),
                font_family: "Inter".into(),
                font_size: 40.,
                italic: false,
                underline: false,
                strikethrough: false,
                spans: vec![],
                font_weight: 600,
                line_height: None,
                letter_spacing: 0.,
                align: TextAlign::Left,
                sizing: TextSizing::Fixed,
            },
            effects: vec![drop_shadow(shadow())],
            ..rect(20., 40., 120., 80.)
        },
    )]);
    let mut export = exporter(&session).expect("Metal adapter");
    let mut render = || {
        pixels(
            export.gpu().unwrap(),
            &session,
            TextureFormat::Rgba8Unorm,
            1.,
            160,
            160,
        )
    };
    let original = render();
    session
        .dispatch(
            Origin::Ui,
            vec![Command::FlipNodes {
                ids: vec!["ink".into()],
                axis: Axis::Horizontal,
            }],
            None,
        )
        .unwrap();
    let mirrored = render();
    for channel in [0, 2] {
        let mut signal = 0u64;
        let mut error = 0u64;
        for y in 0..160 {
            for x in 0..160 {
                let a = pixel(&original, 160, x, y)[channel];
                let b = pixel(&mirrored, 160, 159 - x, y)[channel];
                signal += u64::from(a);
                error += u64::from(a.abs_diff(b));
            }
        }
        assert!(
            signal > 10000 && error * 10 < signal,
            "channel {channel}: {error}/{signal}"
        );
    }
}

#[test]
fn text_and_path_shadows_rotate_offset() {
    for kind in [
        NodeKind::Text {
            content: "Hi".into(),
            font_family: "Inter".into(),
            font_size: 26.,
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
        NodeKind::Path {
            path: "M0 0H30L15 30Z".into(),
            fill_rule: FillRule::NonZero,
        },
    ] {
        let session = scene(vec![create(
            "ink",
            None,
            NodeInit {
                kind,
                rotation: 90.,
                effects: vec![drop_shadow(shadow())],
                ..rect(45., 30., 30., 30.)
            },
        )]);
        check(&session, |raw, s| {
            let mut ink = 0;
            let mut matched = 0;
            for y in 0..90 * s {
                for x in 0..160 * s {
                    if pixel(raw, 160 * s, x, y)[0] > 160 {
                        ink += 1;
                        if pixel(raw, 160 * s, x, y + 50 * s)[2] > 55 {
                            matched += 1;
                        }
                    }
                }
            }
            assert!(ink > 50 && matched * 10 > ink * 9, "{matched}/{ink}");
        });
    }
}
#[test]
fn export_contains_shadow_and_blur() {
    let session = scene(vec![create(
        "r",
        None,
        NodeInit {
            effects: vec![drop_shadow(shadow()), layer(8.)],
            ..rect(10., 10., 30., 30.)
        },
    )]);
    let snap = session.snapshot();
    let bounds = snap.visual_bounds("r").unwrap();
    let mut export = exporter(&session).unwrap();
    let png = export
        .render_png(
            &snap,
            Region::Node {
                id: "r".into(),
                padding: 0.,
            },
            2.,
            Some([0; 4]),
        )
        .unwrap();
    assert_eq!(
        (png.width, png.height),
        (
            (bounds.width * 2.).ceil() as u32,
            (bounds.height * 2.).ceil() as u32
        )
    );
    let mut reader = png::Decoder::new(Cursor::new(png.bytes))
        .read_info()
        .unwrap();
    let mut buf = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut buf).unwrap();
    let p = |x| pixel(&buf, png.width, png.width / 2 + x, png.height / 2);
    assert!(p(36)[3] > 20 && p(100)[2] > 200 && p(100)[3] > 200);
}

#[test]
fn oversized_glass_keeps_native_mask_across_tile_boundary() {
    let session = scene(vec![
        create("stripe", None, rect(0., 0., 2200., 32.)),
        create(
            "glass",
            None,
            NodeInit {
                effects: vec![backdrop(12.)],
                fills: vec![],
                ..rect(11., 9., 2150., 41.)
            },
        ),
    ]);
    let mut export = exporter(&session).unwrap();
    let raw = pixels(
        export.gpu().unwrap(),
        &session,
        TextureFormat::Bgra8Unorm,
        1.,
        2200,
        64,
    );
    let a = |x| pixel(&raw, 2200, x, 32)[3];
    assert_eq!(a(10), 0);
    assert_eq!(a(2161), 0);
    for x in [11, 2047, 2048, 2160] {
        assert!((80..145).contains(&a(x)), "{x} {}", a(x));
    }
}

#[test]
fn nested_layer_blur_respects_ancestor_clip() {
    let frame = NodeInit {
        kind: NodeKind::Frame {
            component_set: None,
            component: None,
            layout: None,
            children: vec![],
            clip_content: true,
        },
        fills: vec![],
        opacity: 0.5,
        ..rect(30., 30., 100., 100.)
    };
    let session = scene(vec![
        create("clip", None, frame),
        create(
            "ink",
            Some("clip"),
            NodeInit {
                effects: vec![layer(8.)],
                ..rect(-10., 20., 60., 60.)
            },
        ),
    ]);
    check(&session, |raw, s| {
        let a = |x| pixel(raw, 160 * s, x * s, 80 * s)[3];
        assert_eq!(a(29), 0);
        assert_eq!(a(31), 128);
        assert!((5..64).contains(&a(84)));
    });
}

#[test]
fn odd_backdrop_edges_preserve_opaque_color() {
    // At 1x the padded capture starts at (1, 1), leaving 159 x 159 texels.
    let session = scene(vec![
        create("base", None, rect(0., 0., 160., 160.)),
        create(
            "glass",
            None,
            NodeInit {
                fills: vec![],
                effects: vec![backdrop(40.)],
                ..rect(61., 61., 100., 100.)
            },
        ),
    ]);
    check(&session, |raw, s| {
        let last = 160 * s - 1;
        assert_eq!(pixel(raw, 160 * s, last, last)[3], 255);
    });
}

#[test]
fn frosted_glass_excludes_its_own_shadow() {
    for path in [false, true] {
        let mut glass = NodeInit {
            fills: vec![],
            effects: vec![
                drop_shadow(DropShadow {
                    x: 20.,
                    color: "#000000ff".into(),
                    ..shadow()
                }),
                backdrop(12.),
            ],
            ..rect(30., 30., 80., 80.)
        };
        if path {
            glass.kind = NodeKind::Path {
                path: "M0 0H80V80H0Z".into(),
                fill_rule: FillRule::EvenOdd,
            };
            glass.fills = vec![solid("#ffffff80")];
            glass.effects.push(layer(2.));
        }
        let session = scene(vec![
            create(
                "base",
                None,
                NodeInit {
                    fills: vec![solid("#ffffffff")],
                    ..rect(0., 0., 160., 160.)
                },
            ),
            create("glass", None, glass),
        ]);
        check(&session, |raw, s| {
            let red = |x| pixel(raw, 160 * s, x * s, 70 * s)[0];
            assert!(red(70) >= 250, "interior {}", red(70));
            assert!(red(120) < 180, "exterior {}", red(120));
        });
    }
}

#[test]
fn cropped_layers_match_full_resolution_reference() {
    // Only the far edges differ. A world-sized allocation would downsample
    // the narrow stripe, the glass mask and the path's offset shadow.
    let build = |width| {
        scene(vec![
            create(
                "layer",
                None,
                NodeInit {
                    kind: NodeKind::Frame {
                        component_set: None,
                        component: None,
                        layout: None,
                        children: vec![],
                        clip_content: false,
                    },
                    opacity: 0.8,
                    fills: vec![],
                    ..rect(0., 0., width, 200.)
                },
            ),
            create("line", Some("layer"), rect(31., 0., 1., 100.)),
            create(
                "glass",
                Some("layer"),
                NodeInit {
                    effects: vec![backdrop(6.)],
                    fills: vec![],
                    ..rect(10., 40., width, 35.)
                },
            ),
            create(
                "path",
                Some("layer"),
                NodeInit {
                    kind: NodeKind::Path {
                        path: format!("M0 0H{width}V8H0Z"),
                        fill_rule: FillRule::NonZero,
                    },
                    effects: vec![drop_shadow(DropShadow {
                        x: -32.,
                        y: 18.,
                        ..shadow()
                    })],
                    ..rect(172., 112., width, 8.)
                },
            ),
            create(
                "soft",
                Some("layer"),
                NodeInit {
                    effects: vec![layer(8.)],
                    ..rect(161., 80., width, 20.)
                },
            ),
        ])
    };
    let full = build(240.);
    let cropped = build(16000.);
    let mut export = exporter(&full).unwrap();
    let gpu = export.gpu().unwrap();
    for s in [1, 2] {
        let format = TextureFormat::Rgba8Unorm;
        let reference = pixels(gpu, &full, format, s as f32, 480 * s, 240 * s);
        let raw = pixels(gpu, &cropped, format, s as f32, 160 * s, 160 * s);
        let at = |x, y| pixel(&raw, 160 * s, x * s, y * s);
        assert!(at(31, 20)[3] > 190);
        assert!((10..60).contains(&at(31, 50)[3]));
        assert!(at(150, 134)[2] > 150);
        assert!(at(159, 90)[3] > 40);
        for y in 0..160 * s {
            for x in 0..160 * s {
                let a = pixel(&raw, 160 * s, x, y);
                let b = pixel(&reference, 480 * s, x, y);
                assert!(
                    a.iter().zip(b).all(|(v, w)| v.abs_diff(w) <= 2),
                    "{s}x ({x},{y}) {a:?} != {b:?}"
                );
            }
        }
    }
}

mod stack;
