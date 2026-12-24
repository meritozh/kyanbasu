use super::*;
use BlendMode::*;

type Rgb = [f64; 3];
fn lum([r, g, b]: Rgb) -> f64 {
    0.3 * r + 0.59 * g + 0.11 * b
}
fn range(c: Rgb) -> (f64, f64) {
    (
        c.into_iter().fold(1., f64::min),
        c.into_iter().fold(0., f64::max),
    )
}
fn saturation(c: Rgb) -> f64 {
    let (lo, hi) = range(c);
    hi - lo
}
fn nonseparable(mode: BlendMode, b: Rgb, s: Rgb) -> Rgb {
    let (mut c, target) = match mode {
        Hue => (s, lum(b)),
        Saturation => (b, lum(b)),
        Color => (s, lum(b)),
        _ => (b, lum(s)),
    };
    if matches!(mode, Hue | Saturation) {
        let mut ix = [0, 1, 2];
        ix.sort_by(|&i, &j| c[i].total_cmp(&c[j]));
        let sat = saturation(if mode == Hue { b } else { s });
        let [lo, mid, hi] = ix;
        c[mid] = if c[hi] > c[lo] {
            (c[mid] - c[lo]) * sat / (c[hi] - c[lo])
        } else {
            0.
        };
        c[hi] = if c[hi] > c[lo] { sat } else { 0. };
        c[lo] = 0.;
    }
    let delta = target - lum(c);
    c = c.map(|x| x + delta);
    let (lo, hi) = range(c);
    let scale = if lo < 0. {
        target / (target - lo)
    } else if hi > 1. {
        (1. - target) / (hi - target)
    } else {
        1.
    };
    c.map(|x| target + scale * (x - target))
}
fn reference(mode: BlendMode, ab: f64, a: f64) -> [u8; 4] {
    let b = [45., 153., 222.].map(|x| x / 255.);
    let s = [225., 81., 30.].map(|x| x / 255.);
    let hard = |x: f64, y: f64| {
        if y <= 0.5 {
            2. * x * y
        } else {
            1. - 2. * (1. - x) * (1. - y)
        }
    };
    std::array::from_fn(|i| {
        let value = if i == 3 {
            a + ab * (1. - a)
        } else {
            let (x, y) = (b[i], s[i]);
            let f = match mode {
                Normal => y,
                Multiply => x * y,
                Screen => 1. - (1. - x) * (1. - y),
                Overlay => hard(y, x),
                Darken => x.min(y),
                Lighten => x.max(y),
                ColorDodge => (x / (1. - y)).min(1.),
                ColorBurn => (1. - (1. - x) / y).max(0.),
                HardLight => hard(x, y),
                SoftLight => {
                    let d = if x > 0.25 {
                        x.sqrt()
                    } else {
                        16. * x.powi(3) - 12. * x * x + 4. * x
                    };
                    x + (2. * y - 1.) * if y > 0.5 { d - x } else { x * (1. - x) }
                }
                Difference => (x - y).abs(),
                Exclusion => x * (1. - y) + y * (1. - x),
                _ => nonseparable(mode, b, s)[i],
            };
            a * ((1. - ab) * y + ab * f) + (1. - a) * ab * x
        };
        (value * 255.).round() as u8
    })
}

#[test]
fn w3c_premultiplied_formats_and_scales() {
    let modes = [
        Normal, Multiply, Screen, Overlay, Darken, Lighten, ColorDodge, ColorBurn, HardLight,
        SoftLight, Difference, Exclusion, Hue, Saturation, Color, Luminosity,
    ];
    let mut commands = vec![];
    for col in 1..4 {
        commands.push(create(
            &format!("bg{col}"),
            None,
            NodeInit {
                fills: vec![solid(&format!("#2d99de{:02x}", 85 * col))],
                ..rect(40. * col as f64, 0., 40., 160.)
            },
        ));
    }
    for (row, blend_mode) in modes.into_iter().enumerate() {
        for opacity in 0..4 {
            commands.push(create(
                &format!("fg{row}_{opacity}"),
                None,
                NodeInit {
                    blend_mode,
                    fills: vec![solid(&format!("#e1511e{:02x}", 85 * opacity))],
                    ..rect(0., (10 * row + 2 * opacity) as f64, 160., 2.)
                },
            ));
        }
    }
    check(&scene(commands), |raw, k| {
        for (row, mode) in modes.into_iter().enumerate() {
            for col in 0..4 {
                for alpha in 0..4 {
                    let actual = pixel(
                        raw,
                        160 * k,
                        (40 * col + 10) * k,
                        (10 * row as u32 + 2 * alpha) * k,
                    );
                    let expected = reference(mode, col as f64 / 3., alpha as f64 / 3.);
                    if col == 0 {
                        assert_eq!(actual, expected, "{mode:?}");
                    }
                    assert!(
                        actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 1),
                        "{mode:?} {col} {alpha} {actual:?} {expected:?}"
                    );
                }
            }
        }
    });
}

fn frame() -> NodeKind {
    NodeKind::Frame {
        component_set: None,
        component: None,
        layout: None,
        children: vec![],
        clip_content: true,
    }
}
#[test]
fn isolation() {
    let mut commands = vec![create(
        "bg",
        None,
        NodeInit {
            fills: vec![solid("#ff0000ff")],
            ..rect(0., 0., 160., 160.)
        },
    )];
    for (i, blend_mode) in [PassThrough, Normal].into_iter().enumerate() {
        let id = format!("parent{i}");
        commands.push(create(
            &id,
            None,
            NodeInit {
                kind: frame(),
                blend_mode,
                fills: vec![],
                ..rect(80. * i as f64, 0., 80., 80.)
            },
        ));
        commands.push(create(
            &format!("ink{i}"),
            Some(&id),
            NodeInit {
                blend_mode: Multiply,
                fills: vec![solid("#00ff00ff")],
                ..rect(0., 0., 80., 80.)
            },
        ));
    }
    check(&scene(commands), |raw, k| {
        assert_eq!(pixel(raw, 160 * k, 20 * k, 20 * k), [0, 0, 0, 255]);
        assert_eq!(pixel(raw, 160 * k, 100 * k, 20 * k), [0, 255, 0, 255]);
    });
}

fn path() -> NodeKind {
    NodeKind::Path {
        path: "M0 0H48V48H0Z".into(),
        fill_rule: FillRule::NonZero,
    }
}
fn text() -> NodeKind {
    NodeKind::Text {
        content: "F".into(),
        font_family: "Inter".into(),
        font_size: 38.,
        italic: false,
        underline: false,
        strikethrough: false,
        spans: vec![],
        font_weight: 700,
        line_height: None,
        letter_spacing: 0.,
        align: TextAlign::Left,
        sizing: TextSizing::Fixed,
    }
}
fn inset() -> Effect {
    effect(
        "in",
        EffectKind::InnerShadow {
            shadow: DropShadow {
                x: 3.,
                y: -2.,
                spread: 2.,
                blur: 8.,
                color: "#000000ff".into(),
            },
        },
    )
}
#[test]
fn analytic_and_raster_inset_match() {
    let session = scene(vec![
        create(
            "analytic",
            None,
            NodeInit {
                effects: vec![inset()],
                ..rect(16., 40., 48., 48.)
            },
        ),
        create(
            "raster",
            None,
            NodeInit {
                kind: path(),
                effects: vec![inset()],
                ..rect(96., 40., 48., 48.)
            },
        ),
    ]);
    check(&session, |raw, k| {
        for y in 40 * k..88 * k {
            for x in 16 * k..64 * k {
                let a = pixel(raw, 160 * k, x, y);
                let b = pixel(raw, 160 * k, x + 80 * k, y);
                assert!(a[0].abs_diff(b[0]) <= 3, "{x},{y} {a:?} {b:?}");
            }
        }
        assert!(pixel(raw, 160 * k, 16 * k, 64 * k)[0] < 55);
        assert_eq!(pixel(raw, 160 * k, 40 * k, 64 * k)[0], 255);
    });
}

fn photo(s: &Session) -> Paint {
    let bytes = include_bytes!("../../../../../kyanbasu-core/tests/fixtures/quadrants.png");
    Paint::Image {
        image: s.images().insert(bytes.to_vec()).unwrap(),
        scale_mode: ImageScaleMode::Fill,
        opacity: 1.,
        transform: None,
    }
}
#[test]
fn stacked_masks_and_direct_path() {
    for (i, kind) in [NodeKind::Rectangle, path(), text(), NodeKind::Rectangle]
        .into_iter()
        .enumerate()
    {
        let session = scene(vec![]);
        let paint = if i == 3 {
            photo(&session)
        } else {
            solid("#ffffffff")
        };
        session
            .dispatch(
                Origin::Ui,
                vec![create(
                    "n",
                    None,
                    NodeInit {
                        kind,
                        fills: vec![paint],
                        ..rect(56., 56., 48., 48.)
                    },
                )],
                None,
            )
            .unwrap();
        let mut export = exporter(&session).expect("Metal");
        let gpu = export.gpu().unwrap();
        let mut read = |masks: usize| {
            let raw = pixels(gpu, &session, TextureFormat::Rgba8Unorm, 1., 160, 160);
            let ops = &gpu.canvas.scene.as_ref().unwrap().ops;
            if masks == 0 {
                assert!(ops.is_empty());
            }
            assert_eq!(
                ops.iter()
                    .filter(|op| matches!(op, crate::stream::Op::Mask { .. }))
                    .count(),
                masks
            );
            raw
        };
        let original = read(0);
        let mut effects = vec![inset()];
        for (id, x, color) in [("left", -52., "#ff0000ff"), ("right", 52., "#0000ffff")] {
            effects.push(effect(
                id,
                EffectKind::DropShadow {
                    shadow: DropShadow {
                        x,
                        y: 0.,
                        spread: 0.,
                        blur: 0.,
                        color: color.into(),
                    },
                },
            ));
        }
        session
            .dispatch(
                Origin::Ui,
                vec![Command::SetEffects {
                    id: "n".into(),
                    effects,
                }],
                None,
            )
            .unwrap();
        let raw = read(usize::from(i != 0));
        let mut hit = 0;
        for y in 57..103 {
            for x in 57..103 {
                let a = pixel(&original, 160, x, y);
                let b = pixel(&raw, 160, x, y);
                if a[3] > 240 && a[0] > 180 && b[0] < 120 {
                    assert!(
                        pixel(&raw, 160, x - 52, y)[0] > 230,
                        "{i} {x} {y} {a:?} {b:?} {:?}",
                        pixel(&raw, 160, x - 52, y)
                    );
                    assert!(pixel(&raw, 160, x + 52, y)[2] > 230);
                    hit += 1;
                }
            }
        }
        assert!(hit > 10, "node {i} hit={hit}");
    }
}

#[test]
fn reflected_clip_sdf_mesh_image_and_text() {
    let session = scene(vec![]);
    let mut commands = vec![create(
        "frame",
        None,
        NodeInit {
            kind: frame(),
            blend_mode: PassThrough,
            fills: vec![],
            corner_radius: [28., 0., 0., 0.],
            ..rect(0., 0., 160., 160.)
        },
    )];
    for (i, kind) in [
        NodeKind::Rectangle,
        NodeKind::Ellipse,
        path(),
        text(),
        NodeKind::Rectangle,
    ]
    .into_iter()
    .enumerate()
    {
        let paint = if i == 4 {
            photo(&session)
        } else {
            solid("#ff8040ff")
        };
        commands.push(create(
            &format!("child{i}"),
            Some("frame"),
            NodeInit {
                kind,
                fills: vec![paint],
                ..rect((i % 3) as f64 * 54., (i / 3) as f64 * 68., 48., 48.)
            },
        ));
    }
    session.dispatch(Origin::Ui, commands, None).unwrap();
    let mut export = exporter(&session).expect("Metal");
    let mut read = || {
        pixels(
            export.gpu().unwrap(),
            &session,
            TextureFormat::Rgba8Unorm,
            1.,
            160,
            160,
        )
    };
    let original = read();
    assert_eq!(pixel(&original, 160, 1, 1)[3], 0);
    for (fx, fy, rotation) in [(true, false, 0.), (false, true, 0.), (true, true, 90.)] {
        session
            .dispatch(
                Origin::Ui,
                vec![Command::UpdateNode {
                    id: "frame".into(),
                    ignore_constraints: false,
                    patch: NodePatch {
                        flip_x: Some(fx),
                        flip_y: Some(fy),
                        rotation: Some(rotation),
                        ..Default::default()
                    },
                }],
                None,
            )
            .unwrap();
        let actual = read();
        for i in 0..5 {
            let mut signal = 0u64;
            let mut error = 0u64;
            for y in 0..48 {
                for x in 0..48 {
                    let (x, y) = (x + i % 3 * 54, y + i / 3 * 68);
                    let (u, v) = (if fx { 159 - x } else { x }, if fy { 159 - y } else { y });
                    let (u, v) = if rotation == 90. {
                        (159 - v, u)
                    } else {
                        (u, v)
                    };
                    let a = pixel(&original, 160, x, y);
                    let b = pixel(&actual, 160, u, v);
                    for j in 0..4 {
                        signal += a[j] as u64;
                        error += a[j].abs_diff(b[j]) as u64;
                    }
                }
            }
            assert!(
                signal > 10000 && error * 10 < signal,
                "{i} {fx} {fy} {error}/{signal}"
            );
        }
    }
}

fn crisp(inner: bool, x: f32) -> Effect {
    let shadow = DropShadow {
        x,
        y: 0.,
        spread: 0.,
        blur: 0.,
        color: "#000000ff".into(),
    };
    if inner {
        effect(
            if x == 0. { "zero" } else { "in" },
            EffectKind::InnerShadow { shadow },
        )
    } else {
        effect("out", EffectKind::DropShadow { shadow })
    }
}

#[test]
fn raster_stroke_shadow_coverage() {
    for i in 0..3 {
        let session = scene(vec![]);
        let mut n = rect(20., 50., 48., 48.);
        n.kind = path();
        let mut align = StrokeAlign::Center;
        if i == 0 {
            n.kind = NodeKind::Path {
                path: "M0 0H48".into(),
                fill_rule: FillRule::NonZero,
            };
            n.height = 0.01;
            n.fills.clear();
        } else if i == 2 {
            n.kind = NodeKind::Rectangle;
            n.fills = vec![photo(&session)];
            align = StrokeAlign::Outside;
        }
        n.stroke = Some(Stroke {
            width: 12.,
            align,
            paint: solid("#ffffffff"),
            ..Default::default()
        });
        n.effects = vec![crisp(false, 80.), crisp(true, 14.)];
        session
            .dispatch(Origin::Ui, vec![create("n", None, n)], None)
            .unwrap();
        check(&session, |raw, k| {
            let at = |x, y| pixel(raw, 160 * k, x * k, y * k);
            assert_eq!(at(120, 46), [0, 0, 0, 255], "case {i}");
            if i == 0 {
                assert_eq!(at(24, 50), [0, 0, 0, 255]);
                assert_eq!(at(40, 50), [255; 4]);
            } else {
                assert_eq!(at(17, 70), [255; 4]);
                assert_eq!(at(29, 70), [0, 0, 0, 255]);
            }
        });
    }
}

#[test]
fn inner_shadow_leaf_opacity() {
    for kind in [NodeKind::Rectangle, path()] {
        let session = scene(vec![create(
            "n",
            None,
            NodeInit {
                kind,
                opacity: 0.5,
                fills: vec![solid("#ffffffff")],
                stroke: Some(Stroke {
                    width: 6.,
                    align: StrokeAlign::Inside,
                    paint: solid("#00ff00ff"),
                    ..Default::default()
                }),
                effects: vec![crisp(true, 0.), crisp(true, 14.)],
                ..rect(20., 50., 48., 48.)
            },
        )]);
        check(&session, |raw, k| {
            let at = |x| pixel(raw, 160 * k, x * k, 70 * k);
            assert_eq!(at(44), [128; 4]);
            assert_eq!(at(30), [0, 0, 0, 128]);
            assert_eq!(at(21), [0, 128, 0, 128]);
        });
    }
}
