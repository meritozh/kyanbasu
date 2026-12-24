use super::*;

#[test]
fn rotated_grid_uses_own_rounded_clip_and_density_cutoff() {
    let session = Session::new();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    session
        .dispatch(
            Origin::Input,
            vec![create(
                "f",
                None,
                NodeInit {
                    kind: NodeKind::Frame {
                        children: vec![],
                        layout: None,
                        component_set: None,
                        component: None,
                        clip_content: false,
                    },
                    x: 60.,
                    y: 60.,
                    width: 100.,
                    height: 80.,
                    rotation: 30.,
                    corner_radius: [24.; 4],
                    fills: vec![],
                    layout_grids: vec![
                        LayoutGrid::Columns {
                            id: "cols".into(),
                            count: 2,
                            margin: 0.,
                            gutter: 20.,
                            align: GridAlign::Stretch,
                            size: None,
                            color: "#ff000080".into(),
                            visible: true,
                        },
                        LayoutGrid::Uniform {
                            id: "tiny".into(),
                            size: 2.,
                            offset: 0.,
                            color: "#0000ffff".into(),
                            visible: true,
                        },
                    ],
                    ..Default::default()
                },
            )],
            None,
        )
        .unwrap();
    let mut snap = (*session.snapshot()).clone();
    snap.overlay = Overlay::default();
    let t = snap.display_list[0].transform;
    let read = |overlays| DrawOptions {
        overlays,
        background: Some([0; 4]),
    };
    let gpu = export.gpu().unwrap();
    let raw = gpu
        .read(
            Arc::new(snap.clone()),
            (220, 200),
            1.,
            TextureFormat::Rgba8Unorm,
            read(true),
        )
        .unwrap();
    let at = |x, y| {
        let p = t.apply(Point { x, y });
        pixel(&raw, 220, p.x as u32, p.y as u32)
    };
    assert_eq!(at(20., 35.), [128, 0, 0, 128]);
    assert_eq!(at(2., 2.), [0; 4]);
    assert_eq!(at(50., 42.), [0; 4]);
    assert!(!raw.chunks_exact(4).any(|p| p[2] > 0));
    let clean = gpu
        .read(
            Arc::new(snap),
            (220, 200),
            1.,
            TextureFormat::Rgba8Unorm,
            read(false),
        )
        .unwrap();
    assert!(clean.iter().all(|v| *v == 0));
}

#[test]
fn rulers_page_guides_smart_lines_and_numeric_pills_only_in_ui_pass() {
    let session = Session::new();
    let Some(mut export) = exporter(&session) else {
        return;
    };
    let mut s = (*session.snapshot()).clone();
    s.camera = Camera::new(10., 10., 2.);
    s.state.view_options.show_rulers = true;
    s.overlay.page_guides.push(RulerGuide {
        id: "g".into(),
        axis: Axis::Vertical,
        position: 40.,
    });
    s.overlay
        .snap
        .guides
        .push((Point { x: 20., y: 30. }, Point { x: 80., y: 30. }));
    s.overlay.snap.spacing.push(DistancePill {
        at: Point { x: 65., y: 45. },
        distance: 24.,
    });
    let mut read = |overlays| {
        export
            .gpu()
            .unwrap()
            .read(
                Arc::new(s.clone()),
                (440, 280),
                2.,
                TextureFormat::Rgba8Unorm,
                DrawOptions {
                    overlays,
                    background: Some([0; 4]),
                },
            )
            .unwrap()
    };
    let raw = read(true);
    let at = |x, y| pixel(&raw, 440, x, y);
    for (x, y) in [(66, 39), (39, 66)] {
        assert_eq!(at(x, y)[3], 255);
    }
    for (x, y) in [(66, 40), (40, 66)] {
        assert_eq!(at(x, y), [0; 4]);
    }
    assert_eq!(at(180, 150), [0, 170, 221, 255]);
    let pink = [255, 51, 102, 255];
    assert_eq!(at(140, 140), pink);
    assert_eq!(at(100, 137), pink);
    assert_eq!(at(261, 200), pink);
    assert!((264..296).any(|x| (186..214).any(|y| at(x, y) == [255; 4])));
    assert!((224..252).any(|x| (2..26).any(|y| at(x, y)[0] < 130)));
    assert!(read(false).iter().all(|v| *v == 0));
}
