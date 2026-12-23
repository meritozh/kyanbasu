use kyanbasu_core::*;
use serde_json::{Value, json};
use std::{fs, sync::Arc};

fn send(s: &Session, v: Value) {
    s.dispatch(Origin::Ui, vec![serde_json::from_value(v).unwrap()], None)
        .unwrap();
}
fn create(s: &Session, node: Value) {
    send(s, json!({"type":"create_node","id":"p","node":node}));
}
fn hit(s: &Session, x: f64, y: f64) -> bool {
    s.hit_test(Point { x, y }, Space::World).is_some()
}
fn roundtrip(s: &Session) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("saved.kyan");
    let before = s.snapshot();
    send(s, json!({"type":"save","path":path}));
    let file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(file["version"], 3);
    send(s, json!({"type":"open","path":path}));
    assert_eq!(before.document, s.snapshot().document);
}

#[test]
fn m1a_fixture_migrates_and_preserves_rotations_groups_and_tombstones() {
    let s = Session::new();
    let path = "tests/fixtures/m1a-v2.kyan";
    let file: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(file["version"], 2);
    send(&s, json!({"type":"open","path":path}));
    let doc = &s.snapshot().document;
    assert_eq!(doc.version, 3);
    assert_eq!(
        serde_json::to_value(doc).unwrap()["retired"],
        file["document"]["retired"]
    );
    assert_eq!(
        doc.nodes["pair"].kind.children(),
        ["gradient-box", "stroked-ellipse"]
    );
    for (id, r) in [
        ("clip-frame", 20.),
        ("gradient-box", 30.),
        ("stroked-ellipse", -15.),
        ("cjk-text", 60.),
        ("overflow-child", 5.),
    ] {
        assert!((doc.nodes[id].rotation - r).abs() < 1e-9);
    }
    let stroke = doc.nodes["stroked-ellipse"].stroke.as_ref().unwrap();
    assert!(stroke.dash.is_empty());
    assert_eq!(
        (
            stroke.dash_offset,
            stroke.cap,
            stroke.join,
            stroke.miter_limit
        ),
        (0., StrokeCap::Butt, StrokeJoin::Miter, 4.)
    );
    roundtrip(&s);
}

#[test]
fn stroke_patch_validates_atomically() {
    let s = Session::new();
    create(&s, json!({"kind":"rectangle","stroke":Stroke::default()}));
    let patch = |p: Value| json!({"type":"update_node","id":"p","patch":{"stroke_patch":p}});
    send(
        &s,
        patch(
            json!({"dash":[0,2,3],"dash_offset":-1,"cap":"square","join":"bevel","miter_limit":1.5}),
        ),
    );
    let before = s.snapshot();
    let stroke = before.document.nodes["p"].stroke.as_ref().unwrap();
    assert_eq!(stroke.dash, [0., 2., 3.]);
    assert_eq!(
        (stroke.cap, stroke.join, stroke.width),
        (StrokeCap::Square, StrokeJoin::Bevel, 1.)
    );
    for p in [
        json!({"dash":[0.01]}),
        json!({"dash":[1,-1]}),
        json!({"dash":vec![1;17]}),
        json!({"miter_limit":0}),
    ] {
        assert!(
            s.dispatch(
                Origin::Ui,
                vec![serde_json::from_value(patch(p)).unwrap()],
                None
            )
            .is_err()
        );
        assert!(Arc::ptr_eq(&before, &s.snapshot()));
    }
    for p in [json!({"cap":"bevel"}), json!({"join":"square"})] {
        assert!(serde_json::from_value::<Command>(patch(p)).is_err());
    }
    for stroke in [
        Stroke {
            dash: vec![f32::INFINITY],
            ..Default::default()
        },
        Stroke {
            dash_offset: f32::NAN,
            ..Default::default()
        },
        Stroke {
            miter_limit: f32::INFINITY,
            ..Default::default()
        },
    ] {
        assert!(
            NodeInit {
                stroke: Some(stroke),
                ..Default::default()
            }
            .validate()
            .is_err()
        );
    }
    roundtrip(&s);
}

#[test]
fn rejects_empty_nonfinite_and_degenerate_paths() {
    for data in ["", "L2 4", "M1 2", "M1 2 L1 2 Z", "M1 2 L1e999 2", "M1 2 Q"] {
        let node: NodeInit = serde_json::from_value(json!({"kind":"path","path":data})).unwrap();
        assert!(node.validate().is_err(), "{data}");
    }
}

#[test]
fn rotated_quadratic_refits_tightly_once_and_scales_with_undo() {
    let s = Session::new();
    create(
        &s,
        json!({"kind":"path","path":"m10 20 q20 -40 40 0","rotation":90}),
    );
    let first = s.snapshot();
    let n = &first.document.nodes["p"];
    assert_eq!((n.width, n.height), (40., 20.));
    assert_eq!(
        n.kind,
        NodeKind::Path {
            path: "M0,20 Q20,-20 40,20".into(),
            fill_rule: FillRule::NonZero
        }
    );
    // Rotation about the original (50,50) maps (10,20) to (80,10).
    let [a, b, c, d, e, f] = s.node("p").unwrap().world_transform;
    for (x, y, wx, wy) in [
        (0., 20., 80., 10.),
        (20., -20., 120., 30.),
        (40., 20., 80., 50.),
    ] {
        assert!((a * x + c * y + e - wx).abs() < 1e-9 && (b * x + d * y + f - wy).abs() < 1e-9);
    }
    struct NoText;
    impl Measure for NoText {
        fn text_size(&mut self, _: &Node) -> Option<(f64, f64)> {
            None
        }
    }
    let mut doc = (*first.document).clone();
    assert!(!doc.normalize(&Default::default(), &mut NoText));
    assert!(Arc::ptr_eq(n, &doc.nodes["p"]));
    send(
        &s,
        json!({"type":"update_node","id":"p","patch":{"width":80,"height":10}}),
    );
    assert!(
        matches!(&s.node("p").unwrap().node.kind,NodeKind::Path{path,..} if path=="M0,10 Q40,-10 80,10")
    );
    send(&s, json!({"type":"undo"}));
    assert!(Arc::ptr_eq(n, &s.snapshot().document.nodes["p"]));
    roundtrip(&s);
}

#[test]
fn winding_and_visible_stroke_use_local_coordinates_and_view_tolerance() {
    for rule in ["nonzero", "evenodd"] {
        let s = Session::new();
        create(
            &s,
            json!({"kind":"path","path":"M0 0h100v100h-100z M20 20h60v60h-60z","fill_rule":rule,"rotation":45}),
        );
        assert!(hit(&s, 50., -5.));
        assert!(!hit(&s, 1., 1.));
        assert_eq!(hit(&s, 50., 50.), rule == "nonzero");
    }
    let s = Session::new();
    create(
        &s,
        json!({"kind":"path","path":"M0 0h100","stroke":Stroke{width:2.,..Default::default()}}),
    );
    assert_eq!(s.node("p").unwrap().node.height, 0.01);
    assert!(hit(&s, 50., 4.));
    assert!(!hit(&s, 50., 4.01));
    send(&s, json!({"type":"set_camera","x":0,"y":0,"zoom":2}));
    assert!(hit(&s, 50., 2.5));
    assert!(!hit(&s, 50., 2.51));
    send(
        &s,
        json!({"type":"update_node","id":"p","patch":{"stroke_patch":{"paint":{"type":"solid","color":"#00000000"}}}}),
    );
    assert!(!hit(&s, 50., 0.));
    assert!(!hit(&s, 50., -1.));
}
