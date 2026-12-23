use super::*;
use ImageScaleMode::*;

const PNG: &[u8] = include_bytes!("../../../../kyanbasu-core/tests/fixtures/quadrants.png");
const JPEG: &[u8] = include_bytes!("../../../../kyanbasu-core/tests/fixtures/quadrants.jpeg");

fn image(hash: &str, scale_mode: ImageScaleMode) -> Paint {
    Paint::Image {
        image: hash.into(),
        scale_mode,
        transform: (scale_mode == Crop).then_some([1., 0., 0., 1., 0.5, 0.]),
        opacity: 1.,
    }
}

#[test]
fn modes_formats_and_density() {
    let s = Session::new();
    let Some(mut export) = exporter(&s) else {
        return;
    };
    let mut commands = vec![];
    for (row, bytes) in [PNG, JPEG].into_iter().enumerate() {
        let hash = s.images().insert(bytes.to_vec()).unwrap();
        for (i, mode) in [Fill, Fit, Crop, Tile].into_iter().enumerate() {
            commands.push(create(
                &format!("photo{row}_{i}"),
                None,
                NodeInit {
                    x: i as f64 * 64.,
                    y: row as f64 * 64.,
                    width: if mode == Tile { 128. } else { 64. },
                    height: 64.,
                    fills: vec![image(&hash, mode)],
                    ..Default::default()
                },
            ));
        }
    }
    s.dispatch(Origin::Ui, commands, None).unwrap();
    for k in [1, 2] {
        let mut reference = None;
        for format in [TextureFormat::Rgba8Unorm, TextureFormat::Bgra8Unorm] {
            let raw = pixels(
                export.gpu().unwrap(),
                &s,
                format,
                k as f32,
                320 * k,
                128 * k,
            );
            for y in [0, 64] {
                let check = |x: u32, dy: u32, c: [u8; 4]| {
                    let p = pixel(&raw, 320 * k, x * k, (y + dy) * k);
                    assert!(
                        p.iter().zip(c).all(|(&a, b)| a.abs_diff(b) < 8),
                        "{format:?} @{k} {x},{y}+{dy} {p:?}"
                    );
                };
                let r = [255, 0, 0, 255];
                let g = [0, 255, 0, 255];
                let b = [0, 0, 255, 255];
                let yellow = [255, 255, 0, 255];
                check(2, 4, r);
                check(38, 24, g);
                check(22, 38, b);
                check(60, 58, yellow);
                check(80, 8, [0; 4]);
                check(80, 22, r);
                check(112, 42, yellow);
                check(112, 54, [0; 4]);
                check(140, 8, g);
                check(172, 40, [0; 4]);
                for x in [200, 264] {
                    check(x, 8, r);
                    check(x + 32, 24, yellow);
                    check(x, 40, r);
                }
            }
            assert_eq!(reference.get_or_insert_with(|| raw.clone()), &raw);
        }
    }
}

#[test]
fn rotated_stroke_shadow_and_clipped_even_odd_path() {
    let s = Session::new();
    let hash = s.images().insert(PNG.to_vec()).unwrap();
    let Some(mut export) = exporter(&s) else {
        return;
    };
    s.dispatch(
        Origin::Ui,
        vec![
            create(
                "photo",
                None,
                NodeInit {
                    x: 10.,
                    y: 10.,
                    width: 64.,
                    height: 64.,
                    rotation: 90.,
                    corner_radius: [16.; 4],
                    fills: vec![image(&hash, Fill)],
                    stroke: Some(Stroke {
                        paint: solid("#ffffffff"),
                        width: 4.,
                        align: StrokeAlign::Inside,
                        ..Default::default()
                    }),
                    shadow: Some(DropShadow {
                        x: 70.,
                        y: 0.,
                        blur: 4.,
                        spread: 0.,
                        visible: true,
                        color: "#ff00ffff".into(),
                    }),
                    ..Default::default()
                },
            ),
            create(
                "frame",
                None,
                NodeInit {
                    kind: NodeKind::Frame {
                        component: None,
                        layout: None,
                        children: vec![],
                        clip_content: true,
                    },
                    x: 100.,
                    y: 20.,
                    width: 64.,
                    height: 64.,
                    rotation: 45.,
                    corner_radius: [20.; 4],
                    fills: vec![],
                    ..Default::default()
                },
            ),
            create(
                "ring",
                Some("frame"),
                NodeInit {
                    kind: NodeKind::Path {
                        path: "M0 0H96V96H0Z M40 40H56V56H40Z".into(),
                        fill_rule: FillRule::EvenOdd,
                    },
                    x: -16.,
                    y: -16.,
                    fills: vec![image(&hash, Fill)],
                    ..Default::default()
                },
            ),
        ],
        None,
    )
    .unwrap();
    let raw = pixels(export.gpu().unwrap(), &s, offscreen_format(), 1., 200, 160);
    let p = |x, y| pixel(&raw, 200, x, y);
    assert_eq!(p(60, 23), [255, 0, 0, 255]);
    assert_eq!(p(11, 42), [255; 4]);
    assert_eq!(p(11, 11), [0; 4]);
    assert_eq!(p(42, 112), [255, 0, 255, 255]);
    assert_eq!(p(132, 52), [0; 4]);
    assert_eq!(p(132, 28), [255, 0, 0, 255]);
    assert_eq!(p(132, 11), [0; 4]);
    assert_eq!(p(98, 18), [0; 4]);
}

#[test]
fn mip_filter_and_stacked_paint_opacity() {
    let s = Session::new();
    let Some(mut export) = exporter(&s) else {
        return;
    };
    let mut bytes = vec![];
    let mut encoder = png::Encoder::new(&mut bytes, 64, 64);
    encoder.set_color(png::ColorType::Rgba);
    // The center two texels of every 8-wide footprint are black. Without
    // the mip chain a bilinear lookup there loses all the white stripes.
    let stripes: Vec<_> = (0..4096)
        .flat_map(|i| {
            if matches!(i % 8, 3 | 4) {
                [0, 0, 0, 255]
            } else {
                [255; 4]
            }
        })
        .collect();
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&stripes)
        .unwrap();
    let stripe = s.images().insert(bytes).unwrap();
    let hash = s.images().insert(PNG.to_vec()).unwrap();
    let mut photo = image(&hash, Fill);
    if let Paint::Image { opacity, .. } = &mut photo {
        *opacity = 0.5;
    }
    s.dispatch(
        Origin::Ui,
        vec![
            create(
                "tiny",
                None,
                NodeInit {
                    width: 8.,
                    height: 8.,
                    fills: vec![image(&stripe, Fill)],
                    ..Default::default()
                },
            ),
            create(
                "stack",
                None,
                NodeInit {
                    kind: NodeKind::Ellipse,
                    x: 10.,
                    width: 64.,
                    height: 64.,
                    opacity: 0.5,
                    fills: vec![image(&stripe, Fill), photo, solid("#0000ff80")],
                    layer_blur: Some(Blur {
                        radius: 2.,
                        visible: true,
                    }),
                    ..Default::default()
                },
            ),
        ],
        None,
    )
    .unwrap();
    let raw = pixels(export.gpu().unwrap(), &s, offscreen_format(), 1., 80, 64);
    assert!(pixel(&raw, 80, 4, 4)[0].abs_diff(191) <= 2);
    // White/black stripes under half-red then half-blue, isolated at 50%.
    let p = pixel(&raw, 80, 26, 16);
    assert!(
        p[3].abs_diff(128) <= 2 && p[0].abs_diff(p[1] + 32) <= 3 && p[2].abs_diff(p[1] + 64) <= 3,
        "{p:?}"
    );
    assert_eq!(pixel(&raw, 80, 11, 1), [0; 4]);
}
