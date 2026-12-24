use super::*;

fn path(d: &str, fill_rule: FillRule) -> NodeKind {
    NodeKind::Path {
        path: d.into(),
        fill_rule,
    }
}

fn scene(commands: Vec<Command>) -> Session {
    let session = Session::new();
    session
        .dispatch(
            Origin::Ui,
            vec![Command::SetViewportSize {
                width: 200.,
                height: 120.,
            }],
            None,
        )
        .unwrap();
    session.dispatch(Origin::Ui, commands, None).unwrap();
    session
}

#[test]
fn holes_crescent_and_gradient_png() {
    let contours = "M0 0H60V60H0Z M15 15H45V45H15Z";
    let stops = vec![
        GradientStop {
            offset: 0.,
            color: "#ff0000ff".into(),
        },
        GradientStop {
            offset: 1.,
            color: "#0000ffff".into(),
        },
    ];
    let disk = |x| NodeInit {
        kind: NodeKind::Ellipse,
        x,
        y: 65.,
        width: 50.,
        height: 50.,
        fills: vec![solid("#00ff00ff")],
        ..Default::default()
    };
    let session = scene(vec![
        create(
            "ring",
            None,
            NodeInit {
                kind: path(contours, FillRule::EvenOdd),
                fills: vec![solid("#ffffffff")],
                ..Default::default()
            },
        ),
        create(
            "radial",
            None,
            NodeInit {
                kind: path(contours, FillRule::NonZero),
                x: 70.,
                opacity: 0.5,
                fills: vec![Paint::RadialGradient {
                    from: [0.5, 0.5],
                    to: [1., 0.5],
                    stops: stops.clone(),
                }],
                ..Default::default()
            },
        ),
        create(
            "linear",
            None,
            NodeInit {
                kind: path(contours, FillRule::NonZero),
                x: 140.,
                fills: vec![Paint::LinearGradient {
                    from: [0., 0.],
                    to: [1., 0.],
                    stops,
                }],
                ..Default::default()
            },
        ),
        create("base", None, disk(0.)),
        create("cut", None, disk(17.)),
        Command::BooleanNodes {
            ids: vec!["base".into(), "cut".into()],
            op: BooleanOp::Subtract,
            id: Some("crescent".into()),
            name: None,
        },
    ]);
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let image = export
        .render_png(&session.snapshot(), Region::Viewport, 1., Some([0; 4]))
        .unwrap();
    let mut reader = png::Decoder::new(Cursor::new(image.bytes))
        .read_info()
        .unwrap();
    let mut raw = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut raw).unwrap();
    let p = |x, y| pixel(&raw, 200, x, y);
    assert_eq!(p(30, 30), [0; 4]);
    assert_eq!(p(5, 30), [255; 4]);
    assert!(p(100, 30)[0] > 240 && p(100, 30)[3] == 128);
    assert!(p(100, 1)[2] > 230 && p(128, 30)[2] > 230);
    assert!(p(141, 30)[0] > 240 && p(198, 30)[2] > 240);
    assert_eq!(p(8, 90), [0, 255, 0, 255]);
    assert_eq!(p(30, 90), [0; 4]);
    assert!((65..115).any(|y| (0..50).any(|x| (1..255).contains(&p(x, y)[3]))));
}

#[test]
fn dashed_primitives_caps_and_joins() {
    let mut commands = vec![];
    for (i, kind) in [
        NodeKind::Rectangle,
        NodeKind::Frame {
            component_set: None,
            component: None,
            layout: None,
            children: vec![],
            clip_content: true,
        },
        NodeKind::Ellipse,
        path("M0 0H40", FillRule::NonZero),
    ]
    .into_iter()
    .enumerate()
    {
        commands.push(create(
            &format!("dash{i}"),
            None,
            NodeInit {
                kind,
                x: 5. + i as f64 * 50.,
                y: 10.,
                width: 40.,
                height: 40.,
                fills: vec![],
                stroke: Some(Stroke {
                    width: 4.,
                    dash: vec![10., 10.],
                    paint: solid("#ff0000ff"),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ));
    }
    for (i, (cap, join)) in [
        (StrokeCap::Butt, StrokeJoin::Miter),
        (StrokeCap::Round, StrokeJoin::Round),
        (StrokeCap::Square, StrokeJoin::Bevel),
    ]
    .into_iter()
    .enumerate()
    {
        commands.push(create(
            &format!("angle{i}"),
            None,
            NodeInit {
                kind: path("M0 0H35V35", FillRule::NonZero),
                x: 10. + i as f64 * 65.,
                y: 75.,
                fills: vec![],
                stroke: Some(Stroke {
                    width: 12.,
                    cap,
                    join,
                    dash: vec![60., 20.],
                    dash_offset: 5.,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ));
    }
    let session = scene(commands);
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let raw = pixels(
        export.gpu().unwrap(),
        &session,
        offscreen_format(),
        1.,
        200,
        120,
    );
    let a = |x, y| pixel(&raw, 200, x, y)[3];
    for x in [5, 55, 155] {
        assert_eq!([a(x + 5, 10), a(x + 15, 10), a(x + 25, 10)], [255, 0, 255]);
    }
    // Ellipse starts at its right extremum and runs clockwise.
    assert_eq!([a(144, 35), a(139, 44), a(131, 49)], [255, 0, 255]);
    assert_eq!([a(6, 75), a(71, 75), a(136, 75)], [0, 255, 255]);
    assert_eq!([a(70, 70), a(135, 70)], [0, 255]);
    assert_eq!([a(50, 69), a(115, 69), a(180, 69)], [255, 0, 0]);
    assert!(a(113, 71) > 240 && a(178, 71) < 10);
    assert_eq!([a(45, 93), a(45, 98)], [255, 0]);
}

#[test]
fn rotated_clip_and_painter_order() {
    let session = scene(vec![
        create(
            "back",
            None,
            NodeInit {
                width: 100.,
                height: 100.,
                fills: vec![solid("#ff0000ff")],
                ..Default::default()
            },
        ),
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
                kind: path("M0 0H60V60H0Z", FillRule::NonZero),
                x: -10.,
                y: -10.,
                fills: vec![solid("#00ff00ff")],
                ..Default::default()
            },
        ),
        create(
            "top",
            None,
            NodeInit {
                x: 40.,
                y: 40.,
                width: 10.,
                height: 10.,
                fills: vec![solid("#0000ffff")],
                ..Default::default()
            },
        ),
    ]);
    let Some(mut export) = exporter(&session) else {
        return;
    };
    for format in [
        TextureFormat::Rgba8Unorm,
        TextureFormat::Bgra8Unorm,
        TextureFormat::Rgba8UnormSrgb,
        TextureFormat::Bgra8UnormSrgb,
    ] {
        for s in [1, 2] {
            let raw = pixels(
                export.gpu().unwrap(),
                &session,
                format,
                s as f32,
                200 * s,
                120 * s,
            );
            let p = |x: u32, y: u32| pixel(&raw, 200 * s, x * s, y * s);
            assert_eq!(p(35, 21), [255, 0, 0, 255]);
            assert_eq!(p(45, 45), [0, 0, 255, 255]);
            assert_eq!(p(55, 45), [0, 255, 0, 255]);
            assert_eq!(p(39, 25), [0, 255, 0, 255]);
            assert_eq!(p(28, 28), [255, 0, 0, 255]);
        }
    }
}

#[test]
fn switching_documents_replaces_meshes_and_preserves_glyphs() {
    let shape = |kind| {
        create(
            "same",
            None,
            NodeInit {
                kind,
                width: 40.,
                height: 40.,
                fills: vec![solid("#ffffffff")],
                ..Default::default()
            },
        )
    };
    let first = scene(vec![
        shape(path("M0 0H40V40H0Z", FillRule::NonZero)),
        create("label", None, text::text("Ink", 60., 10., 24.)),
    ]);
    let Some(mut export) = exporter(&first) else {
        return;
    };
    let gpu = export.gpu().unwrap();
    let raw = pixels(gpu, &first, offscreen_format(), 1., 200, 120);
    assert!((60..110).any(|x| (10..45).any(|y| pixel(&raw, 200, x, y)[3] > 200)));
    assert_eq!(pixel(&raw, 200, 30, 30)[3], 255);
    for (kind, alpha) in [
        (path("M0 0H40L0 40Z", FillRule::NonZero), 0),
        (NodeKind::Rectangle, 255),
    ] {
        let other = scene(vec![shape(kind)]);
        let raw = pixels(gpu, &other, offscreen_format(), 1., 200, 120);
        assert_eq!(pixel(&raw, 200, 30, 30)[3], alpha);
    }
}
