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
    assert_eq!(file["version"], 8);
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
    assert_eq!(doc.version, 8);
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

fn combine_cmd(op: &str) -> Value {
    json!({"type":"boolean_nodes","ids":["b","p"],"op":op,"id":"result"})
}

fn rejected(s: &Session, v: Value, expected: ErrorKind) {
    let before = s.snapshot();
    let e = s
        .dispatch(Origin::Ui, vec![serde_json::from_value(v).unwrap()], None)
        .unwrap_err();
    assert_eq!(e.kind, expected);
    assert_eq!(s.snapshot().document, before.document);
}

#[test]
fn invalid_path_operations_are_atomic() {
    let s = Session::new();
    create(&s, json!({"kind":"path","path":"M0 0H10"}));
    for op in [
        json!({"op":"delete","subpath":0,"index":1}),
        json!({"op":"close","subpath":1}),
        json!({"op":"insert","subpath":0,"index":3,"point":{"x":0,"y":1}}),
        json!({"op":"move","subpath":0,"index":1,"point":{"x":1e100,"y":1}}),
    ] {
        rejected(
            &s,
            json!({"type":"edit_path","id":"p","ops":[op]}),
            ErrorKind::Validation { path: "ops".into() },
        );
    }
    send(
        &s,
        json!({"type":"create_node","id":"b","node":{"kind":"rectangle","x":120}}),
    );
    let bad = ErrorKind::Validation {
        path: "boolean".into(),
    };
    rejected(&s, combine_cmd("union"), bad.clone());
    rejected(
        &s,
        json!({"type":"boolean_nodes","ids":["p"],"op":"union"}),
        bad.clone(),
    );
    send(
        &s,
        json!({"type":"edit_path","id":"p","ops":[{"op":"insert","subpath":0,"index":2,"point":{"x":10,"y":10}}]}),
    );
    for op in ["subtract", "intersect"] {
        rejected(&s, combine_cmd(op), bad.clone());
    }
    send(
        &s,
        json!({"type":"update_node","id":"p","patch":{"locked":true}}),
    );
    rejected(&s, combine_cmd("union"), ErrorKind::Locked);
    rejected(
        &s,
        json!({"type":"edit_path","id":"p","ops":[]}),
        ErrorKind::Locked,
    );
}

#[test]
fn crescent_uses_bottom_style_and_front_parent() {
    let s = Session::new();
    create(&s, json!({"kind":"ellipse","opacity":0.5}));
    send(
        &s,
        json!({"type":"create_node","id":"f","node":{"kind":"frame","rotation":90,"x":40}}),
    );
    for id in ["left", "b", "right"] {
        send(
            &s,
            json!({"type":"create_node","parent":"f","id":id,"node":{"kind":"ellipse"}}),
        );
    }
    send(&s, combine_cmd("subtract"));
    let n = s.node("result").unwrap();
    assert_eq!(n.node.opacity, 0.5);
    assert_eq!(
        s.node("f").unwrap().node.kind.children(),
        ["left", "result", "right"]
    );
    assert!(
        n.bounds.x.abs() < 0.02 && (n.bounds.width - 70.).abs() < 0.1,
        "{:?}",
        n.bounds
    );
    send(&s, json!({"type":"undo"}));
    assert!(s.node("p").is_some() && s.node("b").is_some());
    send(
        &s,
        json!({"type":"update_node","id":"f","patch":{"locked":true}}),
    );
    rejected(&s, combine_cmd("union"), ErrorKind::Locked);
}

#[test]
fn edit_handles_and_multiple_subpaths() {
    let s = Session::new();
    create(
        &s,
        json!({"kind":"path","path":"M0 0Q4 5 10 0 M20 0L30 10L20 10"}),
    );
    send(
        &s,
        json!({"type":"edit_path","id":"p","ops":[
            {"op":"delete","subpath":1,"index":1},
            {"op":"insert","subpath":1,"index":1,"point":{"x":30,"y":0}},
            {"op":"set_handles","subpath":1,"index":1,"incoming":{"x":29,"y":0},"outgoing":{"x":30,"y":1}},
            {"op":"move","subpath":1,"index":1,"point":{"x":31,"y":0}},
            {"op":"close","subpath":1}
        ]}),
    );
    let n = s.node("p").unwrap();
    let NodeKind::Path { path, .. } = &n.node.kind else {
        panic!()
    };
    assert!(path.ends_with('Z') && path.contains("31,1"), "{path}");
}

use proptest::prelude::*;
proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]
    #[test]
    fn path_history_and_boolean_area(dx in 1..99i32, op in prop::sample::select(vec!["union","subtract","intersect","exclude"])) {
        use kurbo::Shape;
        let s=Session::new();
        create(&s,json!({"kind":"path","path":"m0 0h99v100h-99z"}));
        send(&s,json!({"type":"undo"}));
        assert!(s.node("p").is_none());
        send(&s,json!({"type":"redo"}));
        let p=s.node("p").unwrap().node;
        send(&s,json!({"type":"edit_path","id":"p","ops":[
            {"op":"move","subpath":0,"index":1,"point":{"x":100,"y":0}},
            {"op":"move","subpath":0,"index":2,"point":{"x":100,"y":100}}
        ]}));
        assert_eq!(s.node("p").unwrap().node.width,100.);
        send(&s,json!({"type":"undo"}));
        assert_eq!(s.node("p").unwrap().node.kind,p.kind);
        send(&s,json!({"type":"redo"}));
        send(&s,json!({"type":"create_node","id":"b","node":{"kind":"rectangle","x":dx}}));
        send(&s,json!({"type":"flatten_nodes","ids":["b"]}));
        send(&s,json!({"type":"undo"}));
        assert_eq!(s.node("b").unwrap().node.kind,NodeKind::Rectangle);
        send(&s,json!({"type":"redo"}));
        let b=s.node("b").unwrap().node;
        assert!(matches!(b.kind,NodeKind::Path{..}));
        send(&s,combine_cmd(op));
        let n=s.node("result").unwrap().node;
        let NodeKind::Path{path,..}=&n.kind else {panic!()};
        let expected=match op {"union"=>100+dx,"intersect"=>100-dx,"subtract"=>dx,_=>2*dx};
        let area=kurbo::BezPath::from_svg(path).unwrap().area().abs();
        prop_assert!((area-f64::from(expected*100)).abs()<0.01,"{} {}",op,area);
        assert!(s.node("b").is_none() && s.node("p").is_none());
        send(&s,json!({"type":"undo"}));
        assert!(s.node("result").is_none() && s.node("p").is_some());
        assert_eq!(s.node("b").unwrap().node.kind,b.kind);
        send(&s,json!({"type":"redo"}));
        assert_eq!(s.node("result").unwrap().node.kind,n.kind);
    }
}

#[test]
fn flatten_preserves_transform_style_and_order() {
    let s = Session::new();
    create(
        &s,
        json!({"kind":"rectangle","corner_radius":[10,15,20,25],"rotation":31,"stroke":Stroke::default()}),
    );
    send(
        &s,
        json!({"type":"create_node","id":"b","node":{"kind":"ellipse","width":47,"height":129,"rotation":-43}}),
    );
    let before = s.snapshot();
    send(&s, json!({"type":"flatten_nodes","ids":["b","p"]}));
    assert_eq!(s.snapshot().document.pages[0].roots, before.document.pages[0].roots);
    for id in ["p", "b"] {
        let n = s.node(id).unwrap();
        let old = before.node(id).unwrap();
        assert_eq!(n.world_transform, old.world_transform);
        assert_eq!(n.node.stroke, old.node.stroke);
        let NodeKind::Path { path, .. } = &n.node.kind else {
            panic!()
        };
        assert!(path.contains('C') && path.ends_with('Z'));
    }
    send(&s, json!({"type":"undo"}));
    assert_eq!(s.node("b").unwrap().node.kind, NodeKind::Ellipse);
    assert_eq!(
        s.node("p").unwrap().node.corner_radius,
        [10., 15., 20., 25.]
    );
}

#[test]
fn subtract_unions_cutters_and_retires_frame_subtrees() {
    let s = Session::new();
    create(&s, json!({"kind":"frame"}));
    send(
        &s,
        json!({"type":"create_node","parent":"p","id":"child","node":{"kind":"rectangle"}}),
    );
    for (id, x) in [("a", 40), ("b", 50)] {
        send(
            &s,
            json!({"type":"create_node","id":id,"node":{"kind":"rectangle","x":x}}),
        );
    }
    send(
        &s,
        json!({"type":"boolean_nodes","op":"subtract","id":"slice","ids":["b","child","a","p"]}),
    );
    assert_eq!(s.node("slice").unwrap().node.width, 40.);
    assert!(s.node("child").is_none());
    send(&s, json!({"type":"undo"}));
    assert!(s.node("child").is_some());
    rejected(
        &s,
        json!({"type":"create_node","id":"slice","node":{"kind":"rectangle"}}),
        ErrorKind::DuplicateId,
    );
}

#[test]
fn mixed_winding_and_empty_results() {
    let s = Session::new();
    create(
        &s,
        json!({"kind":"path","fill_rule":"evenodd","path":"M0 0H100V100H0Z M20 20H80V80H20Z"}),
    );
    send(
        &s,
        json!({"type":"create_node","id":"b","node":{"kind":"rectangle","x":30,"y":30,"width":20,"height":20}}),
    );
    let bad = ErrorKind::Validation {
        path: "boolean".into(),
    };
    rejected(&s, combine_cmd("intersect"), bad.clone());
    send(
        &s,
        json!({"type":"update_node","id":"b","patch":{"x":0,"y":0,"width":100,"height":100}}),
    );
    rejected(&s, combine_cmd("subtract"), bad);
    send(&s, combine_cmd("exclude"));
    let n = s.node("result").unwrap();
    assert_eq!(n.node.width, 60.);
    assert_eq!(n.node.x, 20.);
}
