use kyanbasu_core::*;
use serde_json::{Value, json};

fn send(s: &Session, v: Value) {
    s.dispatch(Origin::Ui, vec![serde_json::from_value(v).unwrap()], None)
        .unwrap();
}
fn setup() -> Session {
    let s = Session::new();
    send(
        &s,
        json!({"type":"create_node","id":"f","node":{"kind":"frame"}}),
    );
    send(
        &s,
        json!({"type":"create_node","id":"c","parent":"f","node":{"kind":"frame","x":10,"y":10,"width":20,"height":20}}),
    );
    s
}
fn resize(s: &Session, size: f64, bypass: bool) {
    send(
        s,
        json!({"type":"update_node","id":"f","patch":{"width":size,"height":size},"ignore_constraints":bypass}),
    );
}
fn bounds(s: &Session, id: &str) -> [f64; 4] {
    let node = s.node(id).unwrap().node;
    [node.x, node.width, node.y, node.height]
}
#[test]
fn all_axis_pairs_and_scripted_baselines() {
    let modes = [
        ("start", 10., 20.),
        ("end", 60., 20.),
        ("both", 10., 70.),
        ("center", 35., 20.),
        ("scale", 15., 30.),
    ];
    for (horizontal, x, w) in modes {
        for (vertical, y, h) in modes {
            let s = setup();
            send(
                &s,
                json!({"type":"set_constraints","ids":["c"],"horizontal":horizontal,"vertical":vertical}),
            );
            resize(&s, 150., false);
            assert_eq!(bounds(&s, "c"), [x, w, y, h]);
            resize(&s, 100., false);
            assert_eq!(bounds(&s, "c"), [10., 20., 10., 20.]);
            resize(&s, 150., true);
            assert_eq!(bounds(&s, "c"), [10., 20., 10., 20.]);
            send(&s, json!({"type":"undo"}));
            send(&s, json!({"type":"undo"}));
            assert_eq!(bounds(&s, "c"), [x, w, y, h]);
        }
    }
}
#[test]
fn handle_drag_recovers_after_clamp_and_cmd_restores_baseline() {
    use InputEvent::*;
    let s = setup();
    send(
        &s,
        json!({"type":"set_constraints","ids":["c"],"horizontal":"both","vertical":"both"}),
    );
    send(
        &s,
        json!({"type":"create_node","parent":"c","id":"leaf","node":{"kind":"rectangle","constraints":{"horizontal":"end","vertical":"end"}}}),
    );
    send(&s, json!({"type":"set_selection","ids":["f"]}));
    let input = |event| {
        s.dispatch(Origin::Input, vec![Command::Input { event }], None)
            .unwrap();
    };
    input(PointerDown {
        x: 100.,
        y: 100.,
        modifiers: Modifiers::default(),
        clicks: 1,
    });
    let drag = |x, meta| {
        input(PointerMove {
            x,
            y: x,
            modifiers: Modifiers {
                meta,
                ..Default::default()
            },
        })
    };
    drag(20., false);
    assert_eq!(bounds(&s, "c")[1], 0.01);
    drag(145., false);
    assert_eq!(bounds(&s, "c"), [10., 65., 10., 65.]);
    assert_eq!(bounds(&s, "leaf")[0], 45.);
    drag(150., true);
    assert_eq!(bounds(&s, "c")[1], 20.);
    assert_eq!(bounds(&s, "leaf")[0], 0.);
    drag(150., false);
    input(PointerUp { x: 150., y: 150. });
    assert_eq!(bounds(&s, "leaf")[0], 50.);
    send(&s, json!({"type":"undo"}));
    assert_eq!(bounds(&s, "c")[1], 20.);
    assert_eq!(bounds(&s, "leaf")[0], 0.);
}
#[test]
fn auto_flow_skipped_and_derived_main_moves_do_not_pin_copies() {
    let s = setup();
    send(
        &s,
        json!({"type":"update_node","id":"f","patch":{"layout":{}}}),
    );
    send(
        &s,
        json!({"type":"create_node","parent":"f","id":"a","node":{"kind":"rectangle","layout_positioning":"absolute"}}),
    );
    send(
        &s,
        json!({"type":"set_constraints","ids":["a","c"],"horizontal":"both","vertical":"end"}),
    );
    send(&s, json!({"type":"create_component","ids":["f"]}));
    send(
        &s,
        json!({"type":"create_instance","component":"f","id":"copy","x":200,"y":0}),
    );
    resize(&s, 150., false);
    assert_eq!(bounds(&s, "c")[1], 20.);
    assert_eq!(bounds(&s, "a"), [0., 150., 50., 100.]);
    let copy = s.node("copy").unwrap().node;
    let NodeKind::Instance {
        children,
        overrides,
        ..
    } = &copy.kind
    else {
        panic!()
    };
    assert!(overrides.is_empty());
    assert_eq!(bounds(&s, &children[1]), bounds(&s, "a"));
}
#[test]
fn effects_validate_ids_limits_and_group_kinds() {
    let s = setup();
    let shadow = |i| json!({"id":format!("s{i}"),"kind":"inner_shadow","shadow":{"color":"#112233ff","x":1,"y":2,"blur":2,"spread":0}});
    let stack: Vec<_> = (0..16).map(shadow).collect();
    send(
        &s,
        json!({"type":"update_node","id":"c","patch":{"effects":stack}}),
    );
    let reject = |id: &str, effects: Value| {
        let command = serde_json::from_value(
            json!({"type":"update_node","id":id,"patch":{"effects":effects}}),
        )
        .unwrap();
        assert!(s.dispatch(Origin::Ui, vec![command], None).is_err());
    };
    reject("c", json!((0..17).map(shadow).collect::<Vec<_>>()));
    reject("c", json!([shadow(0), shadow(0)]));
    for kind in ["layer_blur", "background_blur"] {
        reject(
            "c",
            json!([{"id":"a","kind":kind,"blur":{"radius":2}},{"id":"b","kind":kind,"blur":{"radius":4}}]),
        );
    }
    send(&s, json!({"type":"group_nodes","id":"group","ids":["c"]}));
    reject("group", json!([shadow(0)]));
    reject(
        "group",
        json!([{"id":"b","kind":"background_blur","blur":{"radius":4}}]),
    );
}

#[test]
fn resized_materialized_frame_keeps_derived_children_without_overrides() {
    let s = setup();
    send(
        &s,
        json!({"type":"create_node","parent":"c","id":"p","node":{"kind":"rectangle","x":3,"constraints":{"horizontal":"end"}}}),
    );
    send(&s, json!({"type":"create_component","ids":["f"]}));
    send(
        &s,
        json!({"type":"create_instance","component":"f","id":"copy","x":200,"y":0}),
    );
    let frame = s.node("copy").unwrap().node.kind.children()[0].clone();
    let leaf = s.node(&frame).unwrap().node.kind.children()[0].clone();
    send(
        &s,
        json!({"type":"update_node","id":frame,"patch":{"width":50}}),
    );
    assert_eq!(bounds(&s, &leaf)[0], 33.);
    send(
        &s,
        json!({"type":"update_node","id":"p","patch":{"opacity":0.45}}),
    );
    assert_eq!(bounds(&s, &leaf)[0], 33.);
    let copy = s.node("copy").unwrap().node;
    let NodeKind::Instance { overrides, .. } = &copy.kind else {
        panic!()
    };
    assert_eq!(json!(overrides), json!({"c":["width"]}));
    send(
        &s,
        json!({"type":"update_node","id":"p","patch":{"x":7,"width":12}}),
    );
    assert_eq!(bounds(&s, &leaf), [37., 12., 0., 100.]);
    send(
        &s,
        json!({"type":"set_constraints","ids":["p"],"horizontal":"start","vertical":"start"}),
    );
    assert_eq!(bounds(&s, &leaf)[0], 7.);
    assert_stable(&s);
}

#[test]
fn stretched_instance_does_not_acquire_size_overrides() {
    let s = setup();
    send(
        &s,
        json!({"type":"create_node","id":"main","node":{"kind":"frame","constraints":{"horizontal":"scale","vertical":"both"}}}),
    );
    send(
        &s,
        json!({"type":"create_node","id":"p","parent":"main","node":{"kind":"rectangle","x":3,"constraints":{"horizontal":"end","vertical":"scale"}}}),
    );
    send(&s, json!({"type":"create_component","ids":["main"]}));
    send(
        &s,
        json!({"type":"create_instance","component":"main","id":"i","parent":"f","x":10,"y":0}),
    );
    resize(&s, 150., false);
    assert_eq!(bounds(&s, "i"), [15., 150., 0., 150.]);
    let copy = s.node("i").unwrap().node;
    assert!(matches!(&copy.kind,NodeKind::Instance{overrides,..} if overrides.is_empty()));
    let leaf = &copy.kind.children()[0];
    assert_eq!(bounds(&s, leaf), [53., 100., 0., 150.]);
    send(&s, json!({"type":"update_node","id":"p","patch":{"x":8}}));
    assert_eq!(bounds(&s, leaf)[0], 58.);
    assert_stable(&s);
}

fn assert_stable(s: &Session) {
    struct NoText;
    impl Measure for NoText {
        fn text_size(&mut self, _: &Node) -> Option<(f64, f64)> {
            None
        }
    }
    let before = s.snapshot();
    let mut doc = (*before.document).clone();
    assert!(!doc.normalize(&Default::default(), &mut NoText));
    for (id, node) in &before.document.nodes {
        assert!(std::sync::Arc::ptr_eq(node, &doc.nodes[id]), "{id}");
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("constraints.kyan");
    send(s, json!({"type":"save","path":path}));
    send(s, json!({"type":"open","path":path}));
    assert_eq!(before.document, s.snapshot().document);
}

#[test]
fn stretched_path_survives_main_edits_and_bypass() {
    let s = setup();
    send(
        &s,
        json!({"type":"create_node","id":"p","parent":"c","node":{"kind":"path","path":"M0 0H10V10Z","constraints":{"horizontal":"both"}}}),
    );
    send(&s, json!({"type":"create_component","ids":["f"]}));
    send(
        &s,
        json!({"type":"create_instance","component":"f","id":"copy","x":200,"y":0}),
    );
    let frame = s.node("copy").unwrap().node.kind.children()[0].clone();
    let leaf = s.node(&frame).unwrap().node.kind.children()[0].clone();
    send(
        &s,
        json!({"type":"update_node","id":frame,"patch":{"width":50}}),
    );
    assert_eq!(bounds(&s, &leaf)[1], 40.);
    send(
        &s,
        json!({"type":"update_node","id":"p","patch":{"opacity":0.5}}),
    );
    assert_eq!(bounds(&s, &leaf)[1], 40.);
    assert_stable(&s);
    send(
        &s,
        json!({"type":"update_node","id":frame,"patch":{"width":60},"ignore_constraints":true}),
    );
    assert_eq!(bounds(&s, &leaf)[1], 40.);
    assert_stable(&s);
}

#[test]
fn instance_drag_toggles_cmd_at_stationary_pointer() {
    use InputEvent::*;
    let s = setup();
    send(
        &s,
        json!({"type":"set_constraints","ids":["c"],"horizontal":"end","vertical":"both"}),
    );
    send(&s, json!({"type":"create_component","ids":["f"]}));
    send(
        &s,
        json!({"type":"create_instance","component":"f","id":"copy","x":200,"y":0}),
    );
    let leaf = s.node("copy").unwrap().node.kind.children()[0].clone();
    send(&s, json!({"type":"set_selection","ids":["copy"]}));
    let input = |event| {
        s.dispatch(Origin::Input, vec![Command::Input { event }], None)
            .unwrap();
    };
    input(PointerDown {
        x: 300.,
        y: 100.,
        modifiers: Modifiers::default(),
        clicks: 1,
    });
    for meta in [false, true, false] {
        input(PointerMove {
            x: 350.,
            y: 150.,
            modifiers: Modifiers {
                meta,
                ..Default::default()
            },
        });
        assert_eq!(
            bounds(&s, &leaf),
            if meta {
                [10., 20., 10., 20.]
            } else {
                [60., 20., 10., 70.]
            }
        );
    }
    input(PointerUp { x: 350., y: 150. });
    let copy = s.node("copy").unwrap().node;
    let NodeKind::Instance { overrides, .. } = &copy.kind else {
        panic!()
    };
    assert!(!overrides.contains_key("c"));
    assert_stable(&s);
}

#[test]
fn resizing_instance_created_inside_open_gesture_does_not_panic() {
    for ignore_constraints in [false, true] {
        let s = Session::new();
        send(
            &s,
            json!({"type":"create_node","id":"f","node":{"kind":"frame","x":0,"y":0,"width":100,"height":100}}),
        );
        send(
            &s,
            json!({"type":"create_node","id":"c","parent":"f","node":{"kind":"rectangle","x":10,"y":20,"width":10,"height":20}}),
        );
        send(
            &s,
            json!({"type":"set_constraints","ids":["c"],"horizontal":"end","vertical":"both"}),
        );
        send(&s, json!({"type":"create_component","ids":["f"]}));
        send(
            &s,
            json!({"type":"create_instance","component":"f","id":"copy","x":200,"y":0}),
        );
        send(
            &s,
            json!({"type":"begin_gesture","label":"Duplicate and resize"}),
        );
        let dup = s
            .dispatch(
                Origin::Ui,
                vec![serde_json::from_value(json!({"type":"duplicate_nodes","ids":["copy"]})).unwrap()],
                None,
            )
            .unwrap();
        let inserted = dup.created_ids[0].clone();
        send(
            &s,
            json!({"type":"update_node","id":inserted,"patch":{"width":150,"height":140},"ignore_constraints":ignore_constraints}),
        );
        send(&s, json!({"type":"commit_gesture"}));
        let leaf = s.node(&inserted).unwrap().node.kind.children()[0].clone();
        assert_eq!(
            bounds(&s, &leaf),
            if ignore_constraints {
                [10., 10., 20., 20.]
            } else {
                [60., 10., 20., 60.]
            }
        );
        assert_stable(&s);
    }
}
