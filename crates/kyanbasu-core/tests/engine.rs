use kyanbasu_core::*;
use proptest::prelude::*;
use serde_json::{json, Value};
use std::{fs, sync::Arc};

fn cmd(v: Value) -> Command {
    serde_json::from_value(v).unwrap()
}
fn apply(s: &Session, c: Command) -> DispatchOk {
    s.dispatch(Origin::Ui, vec![c], None).unwrap()
}
fn batch(s: &Session, v: Value) -> DispatchOk {
    s.dispatch(Origin::Ui, serde_json::from_value(v).unwrap(), None)
        .unwrap()
}
fn rect(id: Option<&str>) -> Command {
    Command::CreateNode {
        page: None,
        id: id.map(str::to_owned),
        parent: None,
        index: None,
        node: NodeInit::default(),
    }
}
fn edit(id: &str, x: f64) -> Command {
    Command::UpdateNode {
        ignore_constraints: false,
        id: id.into(),
        patch: NodePatch {
            x: Some(x),
            ..Default::default()
        },
    }
}
fn begin() -> Command {
    Command::BeginGesture {
        label: "Drag".into(),
    }
}
fn select(id: &str) -> Command {
    Command::SetSelection {
        ids: vec![id.into()],
        mode: SelectionMode::Replace,
    }
}

#[test]
fn group_ungroup_fit_and_arrange_preserve_world_geometry() {
    let s = Session::new();
    for (id, x) in [("a", 10.), ("b", 60.), ("c", 110.)] {
        apply(
            &s,
            Command::CreateNode {
                page: None,
                id: Some(id.into()),
                parent: None,
                index: None,
                node: NodeInit {
                    x,
                    y: 20.,
                    width: 20.,
                    height: 10.,
                    rotation: 15.,
                    ..Default::default()
                },
            },
        );
    }
    let a = s.node("a").unwrap().corners;
    apply(&s, Command::GroupNodes { ids: vec!["a".into(), "b".into()], id: Some("g".into()), name: None });
    assert_eq!(s.node("g").unwrap().node.kind.tag(), Kind::Group);
    assert!(a.iter().zip(s.node("a").unwrap().corners).all(|(x,y)| (x.x-y.x).abs()<1e-9 && (x.y-y.y).abs()<1e-9));
    apply(&s, Command::AlignNodes { ids: vec!["g".into(), "c".into()], align: Align::Top, to: None });
    apply(&s, Command::UngroupNodes { ids: vec!["g".into()] });
    assert!(s.node("g").is_none());
    assert!(a.iter().zip(s.node("a").unwrap().corners).all(|(x,y)| (x.x-y.x).abs()<1e-9 && (x.y-y.y).abs()<1e-9));
    apply(&s, Command::Undo);
    assert!(s.node("g").is_some());
    apply(&s, Command::Redo);
    assert!(s.node("g").is_none());
}

#[test]
fn document_commands_keep_the_default_exclusive_control_gate() {
    let collection = json!({"id":"theme","name":"Theme","default_mode":"light","modes":[{"id":"light","name":"Light"}]});
    for c in [
        cmd(json!({"type":"create_component_set","ids":["a","b"]})),
        cmd(json!({"type":"update_component_set","id":"a"})),
        cmd(json!({"type":"delete_component_set","id":"a"})),
        cmd(json!({"type":"define_component_property","component":"a","prop":{"type":"text","name":"Label","default":""}})),
        cmd(json!({"type":"remove_component_property","component":"a","prop_id":"p"})),
        cmd(json!({"type":"set_instance_property","id":"a","prop_id":"p","value":{"text":"x"}})),
        cmd(json!({"type":"reset_instance_properties","id":"a"})),
        cmd(json!({"type":"set_instance_variant","id":"a","values":{}})),
        cmd(json!({"type":"create_variable_collection","collection":collection})),
        cmd(json!({"type":"update_variable_collection","collection":collection})),
        cmd(json!({"type":"delete_variable_collection","id":"theme"})),
        cmd(json!({"type":"upsert_variable","variable":{"id":"alpha","name":"Opacity","collection":"theme",
            "kind":"number","values":{"light":{"number":0.5}}}})),
        cmd(json!({"type":"delete_variable","id":"alpha"})),
        cmd(json!({"type":"set_mode_override","target":{"page":"p1"},"collection":"theme","mode":"light"})),
        cmd(json!({"type":"bind_variable","ids":["a"],"target":"opacity","variable":"alpha"})),
        cmd(json!({"type":"unbind_variable","ids":["a"],"target":"opacity"})),
        cmd(json!({"type":"set_export_presets","id":"a","presets":[]})),
        cmd(json!({"type":"set_effects","id":"a","effects":[]})),
        cmd(json!({"type":"bring_to_front","ids":["a"]})),
        cmd(json!({"type":"bring_forward","ids":["a"]})),
        cmd(json!({"type":"send_backward","ids":["a"]})),
        cmd(json!({"type":"send_to_back","ids":["a"]})),
        cmd(json!({"type":"set_active_page","id":"p1"})),
        cmd(json!({"type":"create_page"})),
        cmd(json!({"type":"rename_page","id":"p1","name":"X"})),
        cmd(json!({"type":"reorder_page","id":"p1","index":0})),
        cmd(json!({"type":"duplicate_page","id":"p1"})),
        cmd(json!({"type":"delete_page","id":"p1"})),
        cmd(json!({"type":"set_page_background","id":"p1"})),
        cmd(json!({"type":"move_nodes","ids":["a"],"page":"p1"})),
        cmd(json!({"type":"create_component","ids":["a"]})),
        cmd(json!({"type":"create_instance","component":"a","x":0,"y":0})),
        cmd(json!({"type":"detach_instance","ids":["a"]})),
        cmd(json!({"type":"reset_overrides","ids":["a"]})),
        cmd(json!({"type":"create_node","node":{"kind":"path","path":"M0 0L1 1"}})),
        cmd(json!({"type":"format_text","id":"a","start":0,"end":1,"style":{"italic":true}})),
        cmd(json!({"type":"begin_text_edit","id":"a"})),
        cmd(json!({"type":"edit_text","id":"a","start":0,"end":0,"text":"文"})),
        cmd(json!({"type":"set_text_selection","anchor":0,"caret":0})),
        cmd(json!({"type":"set_composition","composition":null})),
        cmd(json!({"type":"end_text_edit","commit":true})),
        cmd(json!({"type":"edit_path","id":"a","ops":[{"op":"close","subpath":0}]})),
        cmd(json!({"type":"flatten_nodes","ids":["a"]})),
        cmd(json!({"type":"boolean_nodes","op":"union","ids":["a","b"]})),
        cmd(json!({"type":"group_nodes","ids":["a"]})),
        cmd(json!({"type":"ungroup_nodes","ids":["a"]})),
        cmd(json!({"type":"align_nodes","align":"top","ids":["a"]})),
        cmd(json!({"type":"distribute_nodes","axis":"vertical","ids":["a","b","c"]})),
        cmd(json!({"type":"rotate_nodes","by":90,"ids":["a"]})),
        cmd(json!({"type":"flip_nodes","ids":["a"],"axis":"horizontal"})),
        cmd(json!({"type":"set_constraints","ids":["a"],"horizontal":"end","vertical":"scale"})),
        cmd(json!({"type":"update_node","id":"a","patch":{"rotation":30}})),
    ] {
        let s = Session::new();
        let owner = external("agent");
        let denied = |origin| s.dispatch(origin, vec![c.clone()], None).unwrap_err().kind;
        let agent = Origin::Agent { client: owner.id.clone() };
        assert_eq!(denied(agent.clone()), ErrorKind::NotInControl);
        s.acquire(owner).unwrap();
        assert!(matches!(denied(Origin::Ui), ErrorKind::AgentWorking { .. }));
        assert!(matches!(denied(Origin::Agent { client: "other".into() }), ErrorKind::AgentWorking { .. }));
        s.revoke();
        assert_eq!(denied(agent), ErrorKind::StoppedByUser);
    }
}

#[test]
fn wire_commands() {
    let cases = json!([
    {"type":"create_node","id":"a","node":{"kind":"frame"}},
    {"type":"create_component","ids":["a"]},{"type":"create_instance","component":"a","x":0,"y":0},
    {"type":"reset_overrides","ids":["i"],"fields":["content"]},{"type":"detach_instance","ids":["i"]},
    {"type":"update_node","id":"a","patch":{"effects":[],"line_height":null}},
    {"type":"delete_nodes","ids":["a"]},{"type":"duplicate_nodes","ids":["a"]},
    {"type":"move_nodes","ids":["a"],"preserve_world":true},{"type":"set_document_name","name":"N"},
    {"type":"set_selection","ids":[],"mode":"add"},{"type":"set_hover"},{"type":"set_tool","tool":"hand"},
    {"type":"set_camera","x":1,"y":0,"zoom":1},{"type":"zoom_to_fit"},{"type":"set_viewport_size","width":20,"height":40},
    {"type":"set_layer_expanded","ids":[],"expanded":false},
    {"type":"begin_gesture","label":"Move"},{"type":"commit_gesture"},{"type":"cancel_gesture"},
    {"type":"input","event":{"type":"pointer_down","x":1,"y":2,"clicks":1}},
    {"type":"input","event":{"type":"pointer_move","x":1,"y":2}},
    {"type":"input","event":{"type":"pointer_up","x":1,"y":2}},
    {"type":"input","event":{"type":"pointer_cancel"}},
    {"type":"input","event":{"type":"hover","x":1,"y":2}},
    {"type":"input","event":{"type":"wheel","x":1,"y":2,"dx":3,"dy":4,"mode":"points"}},
    {"type":"input","event":{"type":"pinch","x":1,"y":2,"delta":0.5,"phase":"start"}},
    {"type":"input","event":{"type":"key","key":"R","down":true}},
    {"type":"undo"},{"type":"redo"},{"type":"new_document"},{"type":"open","path":"a.kyan"},{"type":"save"}
    ]);
    for v in cases.as_array().unwrap() {
        let c = cmd(v.clone());
        assert_eq!(
            c,
            serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap()
        );
    }
    let schema = serde_json::to_value(schemars::schema_for!(Command)).unwrap();
    assert_eq!(
        schema["$defs"]["NodeInit"]["oneOf"]
            .as_array()
            .unwrap()
            .len(),
        7
    );
    assert!(schema.to_string().contains("create_node"));
}
#[test]
fn rollback_and_ids() {
    let s = Session::new();
    let before = s.snapshot();
    let err = s
        .dispatch(
            Origin::Ui,
            vec![rect(None), select("n1"), begin(), edit("n1", f64::NAN)],
            Some(0),
        )
        .unwrap_err();
    assert_eq!(err.index, 3);
    assert!(Arc::ptr_eq(&s.snapshot(), &before));
    assert!(s.changes_since(0).changes.is_empty());
    assert!(!s.history().can_undo);
    for id in ["", "$", "a.b", "a b", "あ", &"a".repeat(65)] {
        assert!(s.dispatch(Origin::Ui, vec![rect(Some(id))], None).is_err());
    }
    let ok = s
        .dispatch(
            Origin::Ui,
            vec![rect(Some("n1")), rect(None), edit("n2", 12.)],
            Some(0),
        )
        .unwrap();
    assert_eq!(ok.created_ids, ["n1", "n2"]);
    assert_eq!(s.node("n2").unwrap().node.x, 12.);
    assert_eq!(
        s.dispatch(Origin::Ui, vec![Command::Undo], Some(0))
            .unwrap_err()
            .kind,
        ErrorKind::StaleRevision
    );
    apply(&s, Command::Undo);
    assert_eq!(
        s.dispatch(Origin::Ui, vec![rect(Some("n1"))], None)
            .unwrap_err()
            .kind,
        ErrorKind::DuplicateId
    );
    assert_eq!(apply(&s, rect(None)).created_ids, ["n3"]);
    assert!(!s.history().can_redo);
    assert!(s
        .dispatch(Origin::Ui, vec![rect(None), Command::Undo], None)
        .is_err());
}
#[test]
fn gesture_and_busy() {
    let s = Session::new();
    apply(&s, rect(Some("n")));
    let initial = s.node("n").unwrap();
    apply(&s, begin());
    for i in 1..=10 {
        apply(&s, edit("n", i as f64));
    }
    assert_eq!(s.node("n").unwrap().node.x, 10.);
    let rev = s.snapshot().rev;
    let e = s
        .dispatch(Origin::Input, vec![select("n"), edit("n", 4.)], None)
        .unwrap_err();
    assert_eq!(
        e.kind,
        ErrorKind::Busy {
            gesture_label: "Drag".into()
        }
    );
    assert_eq!(e.index, 1);
    assert!(s.editor_state().selection.is_empty());
    s.dispatch(Origin::Input, vec![select("n")], None).unwrap();
    assert_eq!(s.snapshot().rev, rev);
    assert!(s
        .dispatch(
            Origin::Ui,
            vec![Command::CommitGesture, edit("missing", 1.)],
            None
        )
        .is_err());
    assert!(s.editor_state().gesture.is_some());
    apply(&s, Command::CommitGesture);
    assert_eq!(s.history().undo_label.as_deref(), Some("Drag"));
    apply(&s, Command::Undo);
    assert!(Arc::ptr_eq(&initial.node, &s.node("n").unwrap().node));
    apply(&s, begin());
    apply(&s, edit("n", 22.));
    apply(&s, Command::CancelGesture);
    assert!(Arc::ptr_eq(&initial.node, &s.node("n").unwrap().node));
    apply(&s, Command::Redo);
    assert_eq!(s.node("n").unwrap().node.x, 10.);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    #[test]
    fn undo_redo(steps in prop::collection::vec((0u8..4, -5000i32..5000), 1..32)) {
        let s = Session::new();
        apply(&s, rect(Some("a")));
        let mut versions = vec![s.snapshot()];
        for (op, x) in steps {
            let snap = s.snapshot();
            let command = match op {
                0 => rect(None),
                1 => Command::SetDocumentName { name: format!("{x}-{}", versions.len()) },
                2 if snap.document.pages[0].roots.len() > 1 => Command::DeleteNodes {
                    ids: vec![snap.document.pages[0].roots.last().unwrap().clone()]
                },
                _ => edit("a", x as f64 / 7.),
            };
            apply(&s, command);
            versions.push(s.snapshot());
        }
        let undo = versions.iter().rev().skip(1).map(|v| (Command::Undo, v));
        let redo = versions.iter().skip(1).map(|v| (Command::Redo, v));
        for (command, expected) in undo.chain(redo) {
            apply(&s, command);
            let now = s.snapshot();
            // Allocated ids stay reserved even when undo removes their nodes.
            prop_assert_eq!(&now.document.nodes, &expected.document.nodes);
            prop_assert_eq!(&now.document.pages[0].roots, &expected.document.pages[0].roots);
            prop_assert_eq!(&now.document.name, &expected.document.name);
        }
    }

    #[test]
    fn undo_redo_structural(steps in prop::collection::vec((0u8..6, -5000i32..5000), 1..32)) {
        let s = Session::new();
        batch(
            &s,
            json!([
                {"type":"create_node","id":"left","node":{"kind":"frame"}},
                {"type":"create_node","id":"right","node":{"kind":"frame"}},
                {"type":"create_node","id":"moving","parent":"left","node":{"kind":"rectangle","x":12}}
            ]),
        );
        let mut versions = vec![s.snapshot()];
        for (op, x) in steps {
            let before = s.snapshot();
            match op {
                0 => {
                    let parent = if s.node("moving").unwrap().node.parent.as_deref() == Some("left") {
                        Some("right")
                    } else {
                        Some("left")
                    };
                    apply(&s, Command::MoveNodes {
                        page: None,
                        ids: vec!["moving".into()],
                        parent: parent.map(str::to_owned),
                        index: None,
                        preserve_world: true,
                    });
                }
                1 => {
                    apply(&s, Command::DuplicateNodes { ids: vec!["moving".into()] });
                }
                2 => {
                    apply(&s, cmd(json!({"type":"rotate_nodes","ids":["moving"],"by":x})));
                }
                3 => {
                    apply(&s, cmd(json!({"type":"align_nodes","ids":["moving"],"align":"left"})));
                }
                4 => {
                    if let Some(group) = before.document.nodes["moving"].parent.as_ref()
                        .filter(|p| matches!(before.document.nodes[*p].kind, NodeKind::Group { .. }))
                    {
                        apply(&s, Command::UngroupNodes { ids: vec![group.clone()] });
                    } else {
                        apply(&s, cmd(json!({"type":"group_nodes","ids":["moving"]})));
                    }
                }
                _ => {
                    s.dispatch(
                        Origin::Ui,
                        vec![begin(), edit("moving", x as f64 / 7.), Command::CancelGesture],
                        None,
                    ).unwrap();
                }
            }
            let after = s.snapshot();
            if !Arc::ptr_eq(&before.document, &after.document) {
                versions.push(after);
            }
        }
        for expected in versions.iter().rev().skip(1) {
            apply(&s, Command::Undo);
            let now = s.snapshot();
            prop_assert_eq!(&now.document.nodes, &expected.document.nodes);
            prop_assert_eq!(&now.document.pages[0].roots, &expected.document.pages[0].roots);
        }
        for expected in versions.iter().skip(1) {
            apply(&s, Command::Redo);
            let now = s.snapshot();
            prop_assert_eq!(&now.document.nodes, &expected.document.nodes);
            prop_assert_eq!(&now.document.pages[0].roots, &expected.document.pages[0].roots);
        }
    }
}

#[test]
fn tree_move_duplicate_delete() {
    let s = Session::new();
    batch(
        &s,
        json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","x":100}},
        {"type":"create_node","id":"g","parent":"f","node":{"kind":"frame","x":20}},
        {"type":"create_node","id":"a","parent":"g","node":{"kind":"rectangle","x":4}},
        {"type":"set_layer_expanded","ids":["f","g"],"expanded":true}
        ]),
    );
    assert_eq!(s.layer_rows()[2].depth, 2);
    assert_eq!(s.node("a").unwrap().bounds.x, 124.);
    assert_eq!(
        s.document_tree(Some(1))["children"][0]["children"],
        json!([])
    );
    assert!(s
        .dispatch(
            Origin::Ui,
            vec![cmd(
                json!({"type":"move_nodes","ids":["f"],"parent":"g","preserve_world":true})
            )],
            None
        )
        .is_err());
    let result = apply(
        &s,
        Command::DuplicateNodes {
            ids: vec!["g".into(), "a".into()],
        },
    );
    assert_eq!(result.created_ids, ["n1", "n2"]);
    assert_eq!(s.node("n2").unwrap().node.parent.as_deref(), Some("n1"));
    apply(
        &s,
        cmd(json!({"type":"move_nodes","ids":["a"],"index":0,"preserve_world":true})),
    );
    assert_eq!(s.node("a").unwrap().node.x, 124.);
    assert_eq!(s.snapshot().document.pages[0].roots, ["a", "f"]);
    apply(
        &s,
        Command::DeleteNodes {
            ids: vec!["f".into()],
        },
    );
    assert_eq!(s.snapshot().document.nodes.len(), 1);
    apply(&s, Command::Undo);
    s.snapshot().document.validate().unwrap();
    assert_eq!(
        s.query_nodes(NodeFilter {
            parent: Some("f".into()),
            ..Default::default()
        })
        .len(),
        2
    );
}

#[test]
fn hit_camera_and_projections() {
    let s = Session::new();
    batch(
        &s,
        json!([
        {"type":"create_node","id":"bottom","node":{"kind":"rectangle","width":300}},
        {"type":"create_node","id":"f","node":{"kind":"frame","x":20}},
        {"type":"create_node","parent":"f","id":"e","node":{"kind":"ellipse","x":50}},
        {"type":"create_node","id":"hidden","node":{"kind":"rectangle","visible":false}},
        {"type":"create_node","id":"lock","node":{"kind":"rectangle","locked":true}}
        ]),
    );
    let hit = |x, y| s.hit_test(Point { x, y }, Space::World).unwrap().id;
    assert_eq!(hit(90., 50.), "e");
    assert_eq!(hit(71., 1.), "f");
    assert_eq!(hit(130., 50.), "bottom");
    apply(
        &s,
        cmd(json!({"type":"update_node","id":"f","patch":{"locked":true}})),
    );
    assert_eq!(hit(90., 50.), "bottom");
    apply(&s, Command::Undo);
    apply(&s, select("f"));
    assert_eq!(s.inspector()[0].node.id, "f");
    let camera = Camera::new(33., -17., 1.5);
    let p = Point { x: 80., y: 111. };
    for delta in [-1., 0.33, 1e5] {
        let z = camera.anchored_zoom(p, delta);
        assert!((0.02..=256.).contains(&z.zoom));
        let q = z.world_to_view(camera.view_to_world(p));
        assert!((q.x - p.x).abs() + (q.y - p.y).abs() < 1e-9);
    }
    batch(
        &s,
        json!([{"type":"set_viewport_size","width":400,"height":200},{"type":"zoom_to_fit","ids":["f"]}]),
    );
    assert_eq!(s.tool_camera().camera, Camera::new(60., 0., 2.));
    assert_eq!(
        s.hit_test(Point { x: 103., y: 0. }, Space::View)
            .unwrap()
            .handle,
        Some(Handle::TopLeft)
    );
    assert!(s
        .hit_test(Point { x: 106., y: 0. }, Space::View)
        .unwrap()
        .handle
        .is_none());
}

#[test]
fn file_roundtrip_and_staging() {
    let s = Session::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("card.kyan");
    batch(
        &s,
        json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","clip_content":false}},
        {"type":"create_node","parent":"f","id":"box","node":{"kind":"rectangle","x":0.1234567890123456,
        "corner_radius":[1,2,3,4],"fills":[{"type":"linear_gradient","from":[0,0],"to":[1,1],"stops":[{"offset":0,"color":"#000000ff"},{"offset":1,"color":"#ffffffff"}]}],
        "stroke":{"paint":{"type":"solid","color":"#ffff00ff"},"width":2,"align":"outside"},
        "effects":[{"kind":"drop_shadow","id":"s","visible":true,"shadow":{"color":"#ffaa0077","x":0,"y":2,"blur":4,"spread":1}}]}},
        {"type":"create_node","node":{"kind":"text","content":"日本語"}},
        {"type":"set_selection","ids":["box"]}
        ]),
    );
    let original = s.snapshot();
    apply(
        &s,
        Command::Save {
            path: Some(path.clone()),
        },
    );
    assert!(!s.doc_meta().dirty);
    let bytes = fs::read(&path).unwrap();
    let mut json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(
        json["document"]["pages"][0]["children"][0]["children"][0]["id"],
        "box"
    );
    apply(
        &s,
        cmd(json!({"type":"update_node","id":"box","patch":{"effects":[]}})),
    );
    assert!(s.node("box").unwrap().node.shadow().is_none());
    assert!(s.doc_meta().dirty);
    apply(&s, Command::Undo);
    assert!(!s.doc_meta().dirty);
    apply(&s, Command::Redo);
    assert!(s.doc_meta().dirty);
    let open = Command::Open { path: path.clone() };
    for bad in [
        json!({"format":"kyanbasu","version":99,"document":json["document"]}),
        {
            json["document"]["pages"][0]["children"][0]["children"][0]["width"] = json!(0);
            json
        },
    ] {
        fs::write(&path, bad.to_string()).unwrap();
        let before = s.snapshot();
        let err = s.dispatch(Origin::Ui, vec![open.clone()], None).unwrap_err();
        if bad["version"] == 99 {
            assert_eq!(err.kind, ErrorKind::Validation { path: "version".into() });
        }
        assert!(Arc::ptr_eq(&before, &s.snapshot()));
    }
    fs::write(&path, &bytes).unwrap();
    apply(&s, open);
    assert_eq!(s.snapshot().document, original.document);
    assert!(s.editor_state().selection.is_empty());
    assert!(!s.history().can_undo);
    assert_eq!(s.doc_meta().generation, 1);
    apply(&s, Command::Save { path: None });
    assert_eq!(bytes, fs::read(path).unwrap());
}

#[test]
fn m0_v1_fixture_opens_node_by_node() {
    let path =
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/m0-v1.kyan");
    let s = Session::new();
    s.dispatch(Origin::Ui, vec![Command::Open { path: path.clone() }], None)
        .unwrap();
    let snapshot = s.snapshot();
    assert_eq!(snapshot.document.version, 9);
    let dir = tempfile::tempdir().unwrap();
    let migrated = dir.path().join("v7.kyan");
    apply(&s, Command::Save { path: Some(migrated.clone()) });
    let bytes = fs::read(&migrated).unwrap();
    assert_eq!(serde_json::from_slice::<Value>(&bytes).unwrap()["version"], 9);
    apply(&s, Command::Open { path: migrated.clone() });
    assert_eq!(snapshot.document, s.snapshot().document);
    apply(&s, Command::Save { path: None });
    assert_eq!(bytes, fs::read(migrated).unwrap());
    assert_eq!(
        snapshot.document.pages[0].roots,
        [
            "clip-frame",
            "gradient-box",
            "stroked-ellipse",
            "latin-text",
            "cjk-text",
            "locked-node",
            "hidden-node",
            "nested-frame",
        ]
    );

    let assert_node = |id: &str, parent: Option<&str>, expected: NodeInit| {
        let node = &snapshot.document.nodes[id];
        assert_eq!(node.id, id);
        assert_eq!(node.parent.as_deref(), parent);
        assert_eq!(node.rev, 1);
        if id == "latin-text" {
            let mut expected = expected;
            expected.width = node.width;
            expected.height = node.height;
            assert_eq!(node.props, expected);
            let metrics = snapshot.node(id).unwrap().text_metrics.unwrap();
            assert!((node.width - metrics.width as f64).abs() < 0.01);
            assert!((node.height - metrics.height as f64).abs() < 0.01);
        } else {
            assert_eq!(node.props, expected);
        }
    };
    assert_node(
        "clip-frame",
        None,
        NodeInit {
            blend_mode: BlendMode::PassThrough,
            kind: NodeKind::Frame {
                component_set: None,
                component: None,
                layout: None,
                children: vec!["overflow-child".into()],
                clip_content: true,
            },
            name: "Clip frame".into(),
            x: 12.,
            y: 18.,
            width: 240.,
            height: 160.,
            corner_radius: [18., 12., 8., 4.],
            fills: vec![Paint::Solid {
                color: "#18243fff".into(),
            }],
            ..Default::default()
        },
    );
    assert_node(
        "overflow-child",
        Some("clip-frame"),
        NodeInit {
            kind: NodeKind::Rectangle,
            name: "Overflow child".into(),
            x: 210.,
            y: 130.,
            width: 80.,
            height: 70.,
            fills: vec![Paint::Solid {
                color: "#ff6b6bff".into(),
            }],
            ..Default::default()
        },
    );
    assert_node(
        "gradient-box",
        None,
        NodeInit {
            kind: NodeKind::Rectangle,
            name: "Gradient box".into(),
            x: 280.,
            y: 24.,
            width: 180.,
            height: 110.,
            corner_radius: [14.; 4],
            fills: vec![Paint::LinearGradient {
                from: [0., 0.],
                to: [1., 1.],
                stops: vec![
                    GradientStop {
                        offset: 0.,
                        color: "#2f80edff".into(),
                    },
                    GradientStop {
                        offset: 1.,
                        color: "#9b51e0ff".into(),
                    },
                ],
            }],
            effects: vec![Effect { id: "legacy_shadow".into(), visible: true, kind: EffectKind::DropShadow { shadow: DropShadow {
                color: "#10182866".into(),
                x: 0.,
                y: 8.,
                blur: 18.,
                spread: 2.,
            } } }],
            ..Default::default()
        },
    );
    assert_node(
        "stroked-ellipse",
        None,
        NodeInit {
            kind: NodeKind::Ellipse,
            name: "Stroked ellipse".into(),
            x: 488.,
            y: 30.,
            width: 96.,
            height: 74.,
            fills: vec![Paint::Solid {
                color: "#ffffff00".into(),
            }],
            stroke: Some(Stroke {
                paint: Paint::Solid {
                    color: "#f2c94cff".into(),
                },
                width: 3.5,
                align: StrokeAlign::Center,
                ..Stroke::default()
            }),
            ..Default::default()
        },
    );
    assert_node(
        "latin-text",
        None,
        NodeInit {
            kind: NodeKind::Text {
                content: "Hello Kyanbasu".into(),
                font_family: "Inter".into(),
                font_size: 20.,
                font_weight: 500,
                italic: false, underline: false, strikethrough: false, spans: vec![],
                line_height: None,
                letter_spacing: 0.,
                align: TextAlign::Left,
                sizing: TextSizing::AutoWidth,
            },
            name: "Latin text".into(),
            x: 24.,
            y: 220.,
            width: 180.,
            height: 30.,
            fills: vec![Paint::Solid {
                color: "#172033ff".into(),
            }],
            ..Default::default()
        },
    );
    assert_node(
        "cjk-text",
        None,
        NodeInit {
            kind: NodeKind::Text {
                content: "こんにちは世界".into(),
                font_family: "PingFang SC".into(),
                font_size: 18.,
                font_weight: 400,
                italic: false, underline: false, strikethrough: false, spans: vec![],
                line_height: Some(24.),
                letter_spacing: 0.5,
                align: TextAlign::Center,
                sizing: TextSizing::Fixed,
            },
            name: "CJK text".into(),
            x: 240.,
            y: 210.,
            width: 190.,
            height: 64.,
            fills: vec![Paint::Solid {
                color: "#253b53ff".into(),
            }],
            ..Default::default()
        },
    );
    assert_node(
        "locked-node",
        None,
        NodeInit {
            kind: NodeKind::Rectangle,
            name: "Locked node".into(),
            x: 462.,
            y: 160.,
            width: 70.,
            height: 48.,
            locked: true,
            fills: vec![Paint::Solid {
                color: "#95a3b8ff".into(),
            }],
            ..Default::default()
        },
    );
    assert_node(
        "hidden-node",
        None,
        NodeInit {
            kind: NodeKind::Rectangle,
            name: "Hidden node".into(),
            x: 548.,
            y: 160.,
            width: 70.,
            height: 48.,
            visible: false,
            fills: vec![Paint::Solid {
                color: "#c084fcff".into(),
            }],
            ..Default::default()
        },
    );
    assert_node(
        "nested-frame",
        None,
        NodeInit {
            blend_mode: BlendMode::PassThrough,
            kind: NodeKind::Frame {
                component_set: None,
                component: None,
                layout: None,
                children: vec!["nested-child".into()],
                clip_content: false,
            },
            name: "Nested frame".into(),
            x: 24.,
            y: 320.,
            width: 220.,
            height: 120.,
            corner_radius: [6.; 4],
            fills: vec![Paint::Solid {
                color: "#e6edf5ff".into(),
            }],
            ..Default::default()
        },
    );
    assert_node(
        "nested-child",
        Some("nested-frame"),
        NodeInit {
            kind: NodeKind::Rectangle,
            name: "Nested child".into(),
            x: 20.,
            y: 18.,
            width: 80.,
            height: 50.,
            fills: vec![Paint::Solid {
                color: "#4f8cffcc".into(),
            }],
            ..Default::default()
        },
    );
    let fixture: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(fixture["document"]["retired"], json!(["retired"]));
    assert_eq!(snapshot.document.pages[0].roots.len(), 8);
    assert_eq!(snapshot.document.nodes.len(), 10);
}

#[test]
fn text_bounds_and_runs() {
    let s = Session::new();
    batch(
        &s,
        json!([
        {"type":"create_node","id":"a","node":{"kind":"text","font_family":"Inter","content":"hello hello hello","font_size":20,"width":70,"line_height":28,"opacity":0.5,"fills":[{"type":"solid","color":"#112233ff"}]}},
        {"type":"create_node","id":"j","node":{"kind":"text","content":"キャンバス 画布","sizing":"auto_width","width":10}},
        {"type":"set_selection","ids":["a"]}
        ]),
    );
    let a = s.node("a").unwrap();
    let metrics = a.text_metrics.as_ref().unwrap();
    assert_eq!(metrics.lines.len(), 3);
    assert_eq!(a.bounds.width, 70.);
    assert!((a.bounds.height - 84.).abs() < 1.);
    assert_eq!(a, s.inspector()[0]);
    let j = s.node("j").unwrap();
    assert!(j.bounds.width > 10. && j.bounds.height > 0.);
    assert_eq!(j.text_metrics.unwrap().lines.len(), 1);
    let snap = s.snapshot();
    let runs = &snap.display_list[0].text.as_ref().unwrap().runs;
    assert!(runs.len() >= 3);
    let inter = s.fonts().get(runs[0].font).unwrap();
    assert!(inter.as_ref().as_ref() == include_bytes!("../../../assets/fonts/Inter-Regular.ttf"));
    #[cfg(target_os = "macos")]
    assert!(
        snap.display_list[1]
            .text
            .as_ref()
            .unwrap()
            .runs
            .iter()
            .flat_map(|r| r.glyphs.iter())
            .filter(|g| g.id != 0)
            .count()
            >= 7
    );
    for r in runs {
        assert_eq!(r.font_size, 20.);
        assert_eq!(r.color, [17, 34, 51, 255]);
        assert_eq!(r.opacity, 0.5);
        assert!(s.fonts().get(r.font).unwrap().as_ref().as_ref().len() > 1000);
        assert!(r.glyphs.iter().any(|g| g.id != 0 && g.y > 0. && g.x >= 0.));
    }
    apply(
        &s,
        Command::SetCamera {
            x: 13.,
            y: 6.,
            zoom: 200.,
        },
    );
    assert_eq!(a, s.node("a").unwrap());
    assert!(Arc::ptr_eq(&snap.display_list, &s.snapshot().display_list));
    apply(
        &s,
        cmd(json!({"type":"update_node","id":"a","patch":{"sizing":"auto_width"}})),
    );
    let auto = s.node("a").unwrap();
    assert!(auto.bounds.width > 100.);
    assert_eq!(auto.text_metrics.unwrap().lines.len(), 1);
    apply(
        &s,
        cmd(json!({"type":"update_node","id":"a","patch":{"sizing":"fixed","width":70,"height":10}})),
    );
    let fixed = s.node("a").unwrap();
    assert_eq!(fixed.bounds.height, 10.);
    assert_eq!(fixed.text_metrics.unwrap().lines.len(), 3);
}

#[test]
fn publish_and_ring() {
    let s = Arc::new(Session::new());
    let mut rx = s.subscribe();
    let weak = Arc::downgrade(&s);
    s.register_waker(
        3,
        Box::new(move || {
            let s = weak.upgrade().unwrap();
            assert_eq!(s.snapshot().seq, 1);
            assert_eq!(s.changes_since(0).seq, 1);
            s.unregister(3);
        }),
    );
    apply(&s, rect(None));
    assert_eq!(rx.try_recv().unwrap().seq, 1);
    drop(rx);
    for i in 0..4096 {
        let tool = if i % 2 == 0 { Tool::Hand } else { Tool::Select };
        apply(&s, Command::SetTool { tool });
    }
    assert!(s.changes_since(0).resync_required);
    assert_eq!(s.changes_since(1).changes.len(), 4096);
    assert_eq!(s.changes_since(4096).changes[0].seq, 4097);
    let threads: Vec<_> = (0..4)
        .map(|_| {
            let s = s.clone();
            std::thread::spawn(move || s.dispatch(Origin::Input, vec![rect(None)], Some(1)))
        })
        .collect();
    assert_eq!(
        threads
            .into_iter()
            .map(|t| t.join().unwrap())
            .filter(Result::is_ok)
            .count(),
        1
    );
}

#[test]
fn validation_and_ownership() {
    let s = Session::new();
    for node in [
        json!({"kind":"rectangle","height":0.009}),
        json!({"kind":"ellipse","corner_radius":[1,2,3,4]}),
        json!({"kind":"text","font_size":0}),
        json!({"kind":"frame","children":["missing"]}),
        json!({"kind":"text","effects":[{"kind":"drop_shadow","id":"s","visible":true,"shadow":{"x":0,"y":0,"blur":-1,"spread":0,"color":"#000000ff"}}]}),
        json!({"kind":"rectangle","fills":[{"type":"solid","color":"#fff"}]}),
        json!({"kind":"rectangle","fills":[{"type":"linear_gradient","from":[0,0],"to":[1,1],"stops":[{"offset":1,"color":"#000000ff"},{"offset":0,"color":"#ffffffff"}]}]}),
    ] {
        let c = cmd(json!({"type":"create_node","node":node}));
        assert!(matches!(
            s.dispatch(Origin::Ui, vec![c], None).unwrap_err().kind,
            ErrorKind::Validation { .. }
        ));
    }
    batch(
        &s,
        json!([
            {"type":"create_node","id":"f","node":{"kind":"frame"}},
            {"type":"create_node","parent":"f","id":"a","node":{"kind":"rectangle"}},
            {"type":"update_node","id":"f","patch":{"locked":true}}
        ]),
    );
    assert_eq!(
        s.dispatch(Origin::Input, vec![edit("a", 1.)], None)
            .unwrap_err()
            .kind,
        ErrorKind::Locked
    );
    apply(
        &s,
        cmd(json!({"type":"update_node","id":"f","patch":{"locked":false}})),
    );
    apply(&s, edit("a", 1.));
    let mut d = (*s.snapshot().document).clone();
    std::sync::Arc::make_mut(&mut d.pages[0])
        .roots
        .push("a".into());
    assert!(d.validate().is_err());
    std::sync::Arc::make_mut(&mut d.pages[0]).roots.clear();
    assert!(d.validate().is_err());
    assert!(
        serde_json::from_value::<NodeInit>(json!({"kind":"rectangle","children":["orphan"]}))
            .is_err()
    );
}

#[test]
fn no_op_batches_do_not_publish_or_wake() {
    use std::sync::atomic::{AtomicUsize, Ordering};

    let s = Session::new();
    apply(&s, rect(Some("a")));
    let original = s.snapshot();
    let mut rx = s.subscribe();
    let wakes = Arc::new(AtomicUsize::new(0));
    let counter = wakes.clone();
    s.register_waker(
        1,
        Box::new(move || {
            counter.fetch_add(1, Ordering::Relaxed);
        }),
    );
    for i in 0..5000 {
        let event = InputEvent::Hover {
            x: 150. + (i % 2) as f64,
            y: 5.,
        };
        let ok = s
            .dispatch(Origin::Input, vec![Command::Input { event }], None)
            .unwrap();
        assert_eq!((ok.rev, ok.seq), (1, 1));
    }
    apply(&s, Command::SetTool { tool: Tool::Select });
    s.dispatch(
        Origin::Ui,
        vec![begin(), edit("a", 3.), Command::CancelGesture],
        None,
    )
    .unwrap();
    assert!(Arc::ptr_eq(&original, &s.snapshot()));
    assert!(!s.changes_since(1).resync_required);
    assert!(s.changes_since(1).changes.is_empty());
    assert!(rx.try_recv().is_err());
    assert_eq!(wakes.load(Ordering::Relaxed), 0);

    let ok = apply(&s, Command::SetTool { tool: Tool::Hand });
    assert_eq!((ok.rev, ok.seq), (1, 2));
    assert_eq!(
        rx.try_recv().unwrap(),
        Changed {
            seq: 2,
            kinds: vec![ChangeKind::Editor]
        }
    );
    assert!(rx.try_recv().is_err());
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    assert_eq!(s.changes_since(1).changes.len(), 1);
}

#[test]
fn changing_hover_publishes_without_evicting_edits() {
    let s = Session::new();
    apply(&s, rect(Some("a")));
    for i in 0..5000 {
        let event = InputEvent::PointerMove {
            x: if i % 2 == 0 { 50. } else { 150. },
            y: 50.,
            modifiers: Modifiers::default(),
        };
        s.dispatch(Origin::Input, vec![Command::Input { event }], None)
            .unwrap();
    }
    let c = s.changes_since(0);
    assert_eq!(c.seq, 5001);
    assert!(!c.resync_required);
    assert_eq!(c.changes.len(), 1);
    assert_eq!(c.changes[0].changed_ids, ["a"]);
    assert!(!s.changes_since(c.seq).resync_required);
    assert!(s.changes_since(c.seq + 1).resync_required);
    apply(&s, edit("a", 5.));
    assert_eq!(s.changes_since(1).changes[0].seq, 5002);
}

#[test]
fn stale_inspector_edits_preserve_agent_paint_and_history() {
    let s = Session::new();
    batch(
        &s,
        json!([
            {"type":"create_node","id":"a","node":{"kind":"rectangle"}},
            {"type":"set_selection","ids":["a"]},
            {"type":"edit_paint","id":"a","edit":{"stroke_enabled":true}},
            {"type":"edit_paint","id":"a","edit":{"shadow_visible":true}},
            {"type":"edit_paint","id":"a","edit":{"fill_mode":{"index":0,"mode":"linear"}}}
        ]),
    );
    let stale = s.inspector().remove(0).node;
    s.acquire(external("test")).unwrap();
    let agent = Origin::Agent {
        client: "test".into(),
    };
    let patch = json!({
        "fills":[
            {"type":"linear_gradient","from":[0,1],"to":[1,0],"stops":[
                {"offset":0,"color":"#112233ff"},
                {"offset":0.5,"color":"#abcdef80"},
                {"offset":1,"color":"#ffffffff"}
            ]},
            {"type":"solid","color":"#aabbccff"}
        ],
        "stroke":{"paint":{"type":"solid","color":"#00ff00ff"},"align":"outside","width":1},
        "effects":[{"kind":"drop_shadow","id":"s","visible":false,"shadow":{"color":"#00000040","x":9,"y":2,"blur":10,"spread":1}}]
    });
    s.dispatch(
        agent.clone(),
        vec![cmd(json!({"type":"update_node","id":"a","patch":patch}))],
        None,
    )
    .unwrap();
    s.release("test").unwrap();
    assert_eq!(s.snapshot().seq, 4);
    let latest = s.node("a").unwrap().node;
    assert_ne!(latest.fills, stale.fills);
    let width = stale.stroke.as_ref().unwrap().width + 3.;
    let paint = |edit: Value| cmd(json!({"type":"edit_paint","id":stale.id,"edit":edit}));
    apply(&s, paint(json!({"stroke_width":width})));
    let mut expected = latest.props.clone();
    expected.stroke.as_mut().unwrap().width = width;
    assert_eq!(s.node("a").unwrap().node.props, expected);

    s.dispatch(
        Origin::Ui,
        vec![
            paint(json!({"fill_color":{"index":0,"end":true,"color":"#ff00ffff"}})),
            paint(json!({"shadow_blur":24})),
        ],
        None,
    )
    .unwrap();
    let Paint::LinearGradient { stops, .. } = &mut expected.fills[0] else {
        unreachable!()
    };
    stops[2].color = "#ff00ffff".into();
    let EffectKind::DropShadow { shadow } = &mut expected.effects[0].kind else { unreachable!() };
    shadow.blur = 24.;
    assert_eq!(s.node("a").unwrap().node.props, expected);
    apply(&s, Command::Undo);
    assert_eq!(
        s.node("a").unwrap().node.stroke.as_ref().unwrap().width,
        width
    );
    apply(&s, Command::Undo);
    assert_eq!(s.node("a").unwrap().node, latest);
    assert_eq!(s.history().undo_origin, Some(agent));
}

#[test]
fn missing_or_locked_paint_target_rolls_back_the_selection() {
    let s = Session::new();
    batch(
        &s,
        json!([
            {"type":"create_node","id":"a","node":{"kind":"rectangle"}},
            {"type":"create_node","id":"b","node":{"kind":"rectangle","locked":true}},
            {"type":"edit_paint","id":"a","edit":{"stroke_enabled":true}}
        ]),
    );
    let before = s.snapshot();
    for (id, edit, kind) in [
        (
            "a",
            json!({"fill_color":{"index":1,"end":false,"color":"#123456ff"}}),
            ErrorKind::Validation {
                path: "fills.index".into(),
            },
        ),
        (
            "a",
            json!({"shadow_x":7}),
            ErrorKind::Validation {
                path: "shadow".into(),
            },
        ),
        (
            "a",
            json!({"stroke_width":-1}),
            ErrorKind::Validation {
                path: "stroke.width".into(),
            },
        ),
        ("b", json!({"stroke_enabled":true}), ErrorKind::Locked),
    ] {
        let err = s
            .dispatch(
                Origin::Ui,
                vec![
                    cmd(json!({"type":"edit_paint","id":"a","edit":{"stroke_width":3}})),
                    cmd(json!({"type":"edit_paint","id":id,"edit":edit})),
                ],
                None,
            )
            .unwrap_err();
        assert_eq!((err.index, err.kind), (1, kind));
        assert!(Arc::ptr_eq(&before, &s.snapshot()));
    }
}

fn external(id: &str) -> AgentRef {
    AgentRef {
        id: id.into(),
        name: "Test".into(),
        kind: AgentKind::External,
    }
}

#[test]
fn exclusive_control_transitions_and_private_command() {
    let s = Session::new();
    let agent = external("a");
    let owner = Controller::Agent(agent.clone());
    let origin = Origin::Agent {
        client: agent.id.clone(),
    };
    assert!(serde_json::from_value::<Command>(json!({"type":"set_control"})).is_err());
    assert!(s
        .dispatch(Origin::Ui, vec![Command::SetControl(owner.clone())], None)
        .is_err());
    apply(&s, begin());
    assert_eq!(
        s.acquire(agent.clone()).unwrap_err().kind,
        ErrorKind::Busy {
            gesture_label: "Drag".into()
        }
    );
    apply(&s, Command::CancelGesture);
    let mut rx = s.subscribe();
    assert_eq!(s.acquire(agent.clone()).unwrap(), owner);
    assert_eq!(rx.try_recv().unwrap().seq, 3);
    assert_eq!(s.acquire(agent.clone()).unwrap(), owner);
    assert_eq!(
        s.acquire(external("b")).unwrap_err().kind,
        ErrorKind::AgentWorking { agent }
    );
    assert_eq!(s.release("b").unwrap(), owner);
    assert!(rx.try_recv().is_err());
    s.dispatch(origin.clone(), vec![rect(Some("n"))], None)
        .unwrap();
    s.dispatch(origin, vec![begin(), edit("n", 10.)], None)
        .unwrap();
    assert_eq!(s.release("a").unwrap(), Controller::User);
    assert_eq!(s.snapshot().seq, 6);
    assert_eq!(s.node("n").unwrap().node.x, 0.);
    assert!(s.editor_state().gesture.is_none());
    apply(&s, Command::Undo);
    assert!(s.node("n").is_none());
}

#[test]
fn viewer_commands_save_and_document_replacement() {
    let s = Session::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.kyan");
    apply(
        &s,
        cmd(json!({"type":"create_node","id":"n","node":{"kind":"frame"}})),
    );
    let owner = s.acquire(external("a")).unwrap();
    let origin = Origin::Agent { client: "a".into() };
    let save = Command::Save {
        path: Some(path.clone()),
    };
    let open = Command::Open { path };
    s.dispatch(origin.clone(), vec![begin()], None).unwrap();
    batch(
        &s,
        json!([
            {"type":"set_hover","id":"n"},
            {"type":"set_selection","ids":["n"]},
            {"type":"set_layer_expanded","ids":["n"],"expanded":true},
            {"type":"set_viewport_size","width":400,"height":300},
            {"type":"zoom_to_fit"},
            {"type":"set_camera","x":10,"y":20,"zoom":2}
        ]),
    );
    let state = s.editor_state();
    assert_eq!(state.hover.as_deref(), Some("n"));
    assert_eq!(state.selection, ["n"]);
    assert!(state.expanded.contains("n"));
    assert_eq!(state.camera.zoom, 2.);
    assert!(matches!(
        s.dispatch(Origin::Ui, vec![save.clone()], None)
            .unwrap_err()
            .kind,
        ErrorKind::Busy { .. }
    ));
    s.dispatch(origin.clone(), vec![Command::CommitGesture], None)
        .unwrap();
    apply(&s, save);
    for command in [
        Command::SetTool { tool: Tool::Hand },
        Command::Undo,
        Command::Redo,
        edit("n", 5.),
        begin(),
        Command::NewDocument,
        open.clone(),
    ] {
        let e = s.dispatch(Origin::Ui, vec![command], None).unwrap_err();
        assert_eq!(
            e.kind,
            ErrorKind::AgentWorking {
                agent: external("a")
            }
        );
    }
    let e = s
        .dispatch(
            Origin::Ui,
            vec![Command::SetHover { id: None }, edit("n", 1.)],
            None,
        )
        .unwrap_err();
    assert_eq!(e.index, 1);
    assert_eq!(s.editor_state().hover, state.hover);
    for command in [Command::NewDocument, open] {
        s.dispatch(origin.clone(), vec![command], None).unwrap();
        assert_eq!(s.editor_state().control, owner);
    }
    assert!(s.node("n").is_some());
}

#[test]
fn stopped_agent_cannot_write_during_another_turn_and_forget_clears_the_marker() {
    let s = Session::new();
    let acp = AgentRef {
        kind: AgentKind::Acp,
        ..external("panel")
    };
    let origin = Origin::Agent {
        client: acp.id.clone(),
    };
    s.acquire(acp.clone()).unwrap();
    s.dispatch(origin.clone(), vec![rect(Some("n"))], None)
        .unwrap();
    s.revoke().unwrap();
    apply(&s, Command::Undo);
    assert!(s.node("n").is_none());
    s.acquire(acp).unwrap();
    s.revoke().unwrap();
    s.acquire(external("other")).unwrap();
    assert_eq!(
        s.dispatch(origin.clone(), vec![Command::Undo], None)
            .unwrap_err()
            .kind,
        ErrorKind::StoppedByUser
    );
    s.forget("panel");
    assert_eq!(
        s.dispatch(origin, vec![Command::Undo], None)
            .unwrap_err()
            .kind,
        ErrorKind::AgentWorking {
            agent: external("other")
        }
    );
}

#[test]
fn agent_selection_cannot_interrupt_or_retarget_an_opacity_scrub() {
    let s = Session::new();
    batch(
        &s,
        json!([
            {"type":"create_node","id":"a","node":{"kind":"rectangle"}},
            {"type":"create_node","id":"b","node":{"kind":"rectangle"}},
            {"type":"set_selection","ids":["a"]},
            {"type":"begin_gesture","label":"Opacity"},
            {"type":"update_node","id":"a","patch":{"opacity":0.7}}
        ]),
    );
    let before = s.snapshot();
    assert_eq!(
        s.acquire(external("a")).unwrap_err().kind,
        ErrorKind::Busy {
            gesture_label: "Opacity".into()
        }
    );
    let agent = Origin::Agent { client: "a".into() };
    assert_eq!(
        s.dispatch(agent, vec![select("b")], None).unwrap_err().kind,
        ErrorKind::NotInControl
    );
    assert!(Arc::ptr_eq(&before, &s.snapshot()));
    let target = &s.inspector()[0].node.id;
    batch(
        &s,
        json!([
            {"type":"update_node","id":target,"patch":{"opacity":0.3}},
            {"type":"commit_gesture"}
        ]),
    );
    assert_eq!(s.node("a").unwrap().node.opacity, 0.3);
    assert_eq!(s.node("b").unwrap().node.opacity, 1.);
    assert_eq!(s.history().undo_label.as_deref(), Some("Opacity"));
    apply(&s, Command::Undo);
    assert_eq!(s.node("a").unwrap().node.opacity, 1.);
}

#[test]
fn rotation_normalizes_and_exposes_world_geometry() {
    let s = Session::new();
    apply(
        &s,
        cmd(
            json!({"type":"create_node","id":"box","node":{"kind":"rectangle","x":10,"y":20,"width":100,"height":40,"rotation":450}}),
        ),
    );
    assert_eq!(s.node("box").unwrap().node.rotation, 90.);
    let transform = s.node("box").unwrap().world_transform;
    assert!(transform[0].abs() < 1e-9 && transform[3].abs() < 1e-9);
    assert_eq!(
        [transform[1], transform[2], transform[4], transform[5]],
        [1., -1., 80., -10.]
    );
    let corners = s.node("box").unwrap().corners;
    assert!(corners
        .iter()
        .zip([
            Point { x: 80., y: -10. },
            Point { x: 80., y: 90. },
            Point { x: 40., y: 90. },
            Point { x: 40., y: -10. },
        ])
        .all(|(a, b)| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9));
    assert_eq!(
        s.node("box").unwrap().bounds,
        Rect {
            x: 40.,
            y: -10.,
            width: 40.,
            height: 100.
        }
    );
    assert!(s.hit_test(Point { x: 60., y: 40. }, Space::World).is_some());
    apply(
        &s,
        cmd(json!({"type":"update_node","id":"box","patch":{"rotation":45}})),
    );
    assert!(s.hit_test(Point { x: 60., y: 40. }, Space::World).is_some());
    assert!(s.hit_test(Point { x: 11., y: -9. }, Space::World).is_none());
    apply(
        &s,
        cmd(json!({"type":"update_node","id":"box","patch":{"rotation":-180}})),
    );
    assert_eq!(s.node("box").unwrap().node.rotation, 180.);
    for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let err = s
            .dispatch(
                Origin::Ui,
                vec![Command::UpdateNode {
                    ignore_constraints: false,
                    id: "box".into(),
                    patch: NodePatch {
                        rotation: Some(value),
                        ..Default::default()
                    },
                }],
                None,
            )
            .unwrap_err();
        assert_eq!(
            err.kind,
            ErrorKind::Validation {
                path: "rotation".into()
            }
        );
    }
}

#[test]
fn rotation_update_obeys_exclusive_control_gate() {
    let s = Session::new();
    apply(&s, rect(Some("box")));
    let owner = AgentRef {
        id: "rotation-owner".into(),
        name: "Rotation owner".into(),
        kind: AgentKind::External,
    };
    s.acquire(owner.clone()).unwrap();
    let update = || Command::UpdateNode {
        ignore_constraints: false,
        id: "box".into(),
        patch: NodePatch {
            rotation: Some(45.),
            ..Default::default()
        },
    };
    assert!(matches!(s.dispatch(Origin::Ui, vec![update()], None).unwrap_err().kind, ErrorKind::AgentWorking { .. }));
    assert!(matches!(s.dispatch(Origin::Agent { client: "other".into() }, vec![update()], None).unwrap_err().kind, ErrorKind::AgentWorking { .. }));
    s.dispatch(Origin::Agent { client: owner.id }, vec![update()], None).unwrap();
    assert_eq!(s.node("box").unwrap().node.rotation, 45.);
}

#[test]
fn rotated_child_world_corners_are_composed_from_parent() {
    let s = Session::with_initial_commands(vec![
        cmd(json!({"type":"create_node","id":"frame","node":{"kind":"frame","x":100,"y":50,"width":200,"height":100,"rotation":90}})),
        cmd(json!({"type":"create_node","id":"child","parent":"frame","node":{"kind":"rectangle","x":10,"y":20,"width":40,"height":20}})),
    ]).unwrap();
    let info = s.node("child").unwrap();
    assert!(info
        .corners
        .iter()
        .zip([
            Point { x: 230., y: 10. },
            Point { x: 230., y: 50. },
            Point { x: 210., y: 50. },
            Point { x: 210., y: 10. },
        ])
        .all(|(a, b)| (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9));
}

#[test]
fn rotate_nodes_orbits_members_and_undoes() {
    let s = Session::with_initial_commands(vec![
        cmd(json!({"type":"create_node","id":"a","node":{"kind":"rectangle","x":0,"y":0,"width":20,"height":10}})),
        cmd(json!({"type":"create_node","id":"b","node":{"kind":"rectangle","x":40,"y":0,"width":20,"height":10}})),
    ]).unwrap();
    let before = s.node("a").unwrap().corners;
    apply(&s, cmd(json!({"type":"rotate_nodes","ids":["a","b"],"by":90})));
    assert_eq!(s.node("a").unwrap().node.rotation, 90.);
    assert!((s.node("a").unwrap().corners[0].x - 35.).abs() < 1e-9);
    apply(&s, Command::Undo);
    assert!(s.node("a").unwrap().corners.iter().zip(before).all(|(a,b)| (a.x-b.x).abs() < 1e-9 && (a.y-b.y).abs() < 1e-9));
}

#[test]
fn auto_sized_text_normalization_is_idempotent() {
    let s = Session::with_initial_commands(vec![cmd(json!({
        "type":"create_node","id":"text","node":{"kind":"text","content":"normalize me","sizing":"auto_width","width":1}
    }))]).unwrap();
    let first = s.snapshot();
    let first_node = first.document.nodes["text"].clone();
    let node = s.node("text").unwrap();
    assert!((node.node.width - node.text_metrics.as_ref().unwrap().width as f64).abs() < 0.01);
    apply(&s, Command::SetSelection { ids: vec![], mode: SelectionMode::Replace });
    assert!(Arc::ptr_eq(&first.document, &s.snapshot().document));
    assert!(Arc::ptr_eq(&first_node, &s.snapshot().document.nodes["text"]));
}

#[test]
fn move_nodes_preserve_world_round_trips_rotated_parents() {
    let s = Session::with_initial_commands(vec![
        cmd(json!({"type":"create_node","id":"left","node":{"kind":"frame","x":100,"y":50,"rotation":30}})),
        cmd(json!({"type":"create_node","id":"right","node":{"kind":"frame","x":400,"y":80,"rotation":-20}})),
        cmd(json!({"type":"create_node","id":"child","parent":"left","node":{"kind":"rectangle","x":12,"y":18,"width":40,"height":20,"rotation":15}})),
    ]).unwrap();
    let before = s.node("child").unwrap().corners;
    apply(&s, cmd(json!({"type":"move_nodes","ids":["child"],"parent":"right","preserve_world":true})));
    apply(&s, cmd(json!({"type":"move_nodes","ids":["child"],"parent":"left","preserve_world":true})));
    let after = s.node("child").unwrap().corners;
    assert!(before.iter().zip(after).all(|(a,b)| (a.x-b.x).abs() < 1e-9 && (a.y-b.y).abs() < 1e-9));
}

#[test]
fn rotate_nodes_obeys_exclusive_control_gate() {
    let s = Session::new();
    apply(&s, rect(Some("box")));
    let owner = external("rotation-owner");
    s.acquire(owner.clone()).unwrap();
    let rotate = || cmd(json!({"type":"rotate_nodes","ids":["box"],"by":45}));
    assert!(matches!(s.dispatch(Origin::Ui, vec![rotate()], None).unwrap_err().kind, ErrorKind::AgentWorking { .. }));
    assert!(matches!(s.dispatch(Origin::Agent { client: "other".into() }, vec![rotate()], None).unwrap_err().kind, ErrorKind::AgentWorking { .. }));
    s.dispatch(Origin::Agent { client: owner.id }, vec![rotate()], None).unwrap();
    assert_eq!(s.node("box").unwrap().node.rotation, 45.);
}

fn same_corners(a: [Point; 4], b: [Point; 4]) {
    for (p, q) in a.into_iter().zip(b) {
        assert!((p.x - q.x).abs() < 1e-9 && (p.y - q.y).abs() < 1e-9, "{p:?} vs {q:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]
    #[test]
    fn group_in_painter_order(parent in -180..180, angle in -180..180, x in -500..500) {
        let s = Session::new();
        batch(&s, json!([
            {"type":"create_node","id":"a","node":{"kind":"rectangle","rotation":angle,"x":x}},
            {"type":"create_node","id":"f","node":{"kind":"frame","rotation":parent,"x":150}},
            {"type":"create_node","id":"b","parent":"f","node":{"kind":"rectangle","rotation":angle}},
            {"type":"create_node","id":"mid","parent":"f","node":{"kind":"ellipse"}},
            {"type":"create_node","id":"c","parent":"f","node":{"kind":"rectangle","x":200}},
            {"type":"create_node","id":"last","parent":"f","node":{"kind":"ellipse"}}
        ]));
        let before = s.snapshot();
        apply(&s, cmd(json!({"type":"group_nodes","id":"g","ids":["c","b","a"]})));
        let grouped = s.snapshot();
        assert_eq!(grouped.document.nodes["f"].kind.children(), ["mid","g","last"]);
        assert_eq!(grouped.document.nodes["g"].kind.children(), ["a","b","c"]);
        apply(&s, Command::Undo);
        for (id, n) in &before.document.nodes {
            prop_assert!(Arc::ptr_eq(n, &s.snapshot().document.nodes[id]));
        }
        apply(&s, Command::Redo);
        for (id, n) in &grouped.document.nodes {
            prop_assert!(Arc::ptr_eq(n, &s.snapshot().document.nodes[id]));
        }
        apply(&s, cmd(json!({"type":"ungroup_nodes","ids":["g"]})));
        for id in ["a","b","c"] {
            let original = before.node(id).unwrap().corners;
            same_corners(original, grouped.node(id).unwrap().corners);
            same_corners(original, s.node(id).unwrap().corners);
        }
    }
}

#[test]
fn group_fit_is_atomic_and_idempotent() {
    for angle in [0, 30] {
        let s = Session::new();
        batch(
            &s,
            json!([
                {"type":"create_node","id":"a","node":{"kind":"rectangle"}},
                {"type":"create_node","id":"b","node":{"kind":"rectangle","x":200}},
                {"type":"group_nodes","id":"g","ids":["a","b"]}
            ]),
        );
        apply(&s, cmd(json!({"type":"rotate_nodes","ids":["g"],"by":angle})));
        let before = s.snapshot();
        apply(&s, begin());
        apply(&s, edit("a", 50.));
        apply(&s, Command::CommitGesture);
        let after = s.snapshot();
        same_corners(before.node("b").unwrap().corners, after.node("b").unwrap().corners);
        assert!(
            (before.document.nodes["g"].width - after.document.nodes["g"].width - 50.).abs() < 1e-9
        );
        apply(&s, Command::Undo);
        for (id, n) in &before.document.nodes {
            assert!(Arc::ptr_eq(n, &s.snapshot().document.nodes[id]));
        }
        apply(&s, Command::Redo);
        apply(&s, rect(Some("unrelated")));
        for (id, n) in &after.document.nodes {
            assert!(Arc::ptr_eq(n, &s.snapshot().document.nodes[id]));
        }
        apply(&s, cmd(json!({"type":"delete_nodes","ids":["a","b"]})));
        assert!(s.node("g").is_none());
        assert_eq!(
            s.dispatch(Origin::Ui, vec![rect(Some("g"))], None).unwrap_err().kind,
            ErrorKind::DuplicateId
        );
        apply(&s, Command::Undo);
        assert_eq!(s.node("g").unwrap().node.kind.children(), ["a", "b"]);
    }
}

#[test]
fn auto_width_gesture_restores_text_and_rotates_about_measured_center() {
    let s = Session::new();
    apply(
        &s,
        cmd(
            json!({"type":"create_node","id":"t","node":{"kind":"text","content":"i","sizing":"auto_width"}}),
        ),
    );
    let initial = s.node("t").unwrap().node;
    batch(
        &s,
        json!([
            {"type":"begin_gesture","label":"Type"},
            {"type":"update_node","id":"t","patch":{"content":"a much wider string"}},
            {"type":"commit_gesture"}
        ]),
    );
    let wide = s.node("t").unwrap().node;
    assert!(wide.width > initial.width);
    apply(&s, Command::Undo);
    assert!(Arc::ptr_eq(&initial, &s.node("t").unwrap().node));
    apply(&s, Command::Redo);
    assert!(Arc::ptr_eq(&wide, &s.node("t").unwrap().node));
    apply(&s, cmd(json!({"type":"rotate_nodes","ids":["t"],"by":90})));
    let [a, _, b, _] = s.node("t").unwrap().corners;
    assert!((a.x + b.x - 2. * wide.x - wide.width).abs() < 1e-9);
    assert!((a.y + b.y - 2. * wide.y - wide.height).abs() < 1e-9);
}

#[test]
fn arrange_uses_world_extents_and_batch_independent_group_bounds() {
    let run = |split| {
        let s = Session::new();
        batch(
            &s,
            json!([
                {"type":"create_node","id":"f","node":{"kind":"frame","rotation":30}},
                {"type":"create_node","id":"a","parent":"f","node":{"kind":"rectangle","width":30,"height":25}},
                {"type":"create_node","id":"b","node":{"kind":"rectangle","x":120,"width":42,"rotation":27}},
                {"type":"create_node","id":"c","node":{"kind":"rectangle","x":430,"y":-200}}
            ]),
        );
        let a = s.node("a").unwrap().node;
        apply(&s, cmd(json!({"type":"align_nodes","ids":["a","c"],"align":"top"})));
        let moved = s.node("a").unwrap();
        assert!((moved.bounds.y + 200.).abs() < 1e-9);
        assert!(moved.node.x != a.x && moved.node.y != a.y);
        let bounds = || ["a", "b", "c"].map(|id| s.node(id).unwrap().bounds);
        let old = bounds();
        apply(&s, cmd(json!({"type":"distribute_nodes","ids":["c","a","b"],"axis":"horizontal"})));
        let [a, b, c] = bounds();
        assert_eq!((a, c), (old[0], old[2]));
        assert!(((b.x - a.x - a.width) - (c.x - b.x - b.width)).abs() < 1e-9);
        let group = cmd(json!({"type":"group_nodes","ids":["a","b"],"id":"g"}));
        let align = cmd(json!({"type":"align_nodes","ids":["g","c"],"align":"right"}));
        if split {
            apply(&s, group);
            apply(&s, align);
        } else {
            s.dispatch(Origin::Ui, vec![group, align], None).unwrap();
        }
        s
    };
    let (one, two) = (run(false), run(true));
    for id in ["a", "b", "c", "g"] {
        same_corners(one.node(id).unwrap().corners, two.node(id).unwrap().corners);
    }
}

#[test]
fn outer_bounds_use_the_rotated_inner_groups_child_union() {
    for _ in 0..40 {
        let s = Session::new();
        batch(&s, json!([
            {"type":"create_node","id":"a","node":{"kind":"rectangle","width":10,"height":10}},
            {"type":"create_node","id":"b","node":{"kind":"rectangle","x":90,"y":90,"width":10,"height":10}},
            {"type":"create_node","id":"c","node":{"kind":"rectangle","x":400,"width":10,"height":10}},
            {"type":"group_nodes","ids":["a","b"],"id":"inner"},
            {"type":"rotate_nodes","ids":["inner"],"by":45},
            {"type":"group_nodes","ids":["inner","c"],"id":"outer"}
        ]));
        let bounds = |id| s.node(id).unwrap().bounds;
        assert_eq!(bounds("outer"), bounds("a").union(bounds("b")).union(bounds("c")));
    }
}

#[test]
fn arrange_reads_locked_children_but_rejects_locked_targets() {
    let s = Session::new();
    batch(&s, json!([
        {"type":"create_node","id":"a","node":{"kind":"rectangle"}},
        {"type":"group_nodes","ids":["a"],"id":"g"},
        {"type":"update_node","id":"a","patch":{"locked":true}},
        {"type":"create_node","id":"b","node":{"kind":"rectangle","x":200,"y":20}},
        {"type":"rotate_nodes","ids":["g"],"by":90},
        {"type":"align_nodes","ids":["g","b"],"align":"top"},
        {"type":"distribute_nodes","ids":["g","b"],"axis":"horizontal","spacing":10}
    ]));
    assert!(s.node("a").unwrap().node.locked);
    let rotate = cmd(json!({"type":"rotate_nodes","ids":["a"],"by":90}));
    assert_eq!(s.dispatch(Origin::Ui, vec![rotate], None).unwrap_err().kind, ErrorKind::Locked);
}

#[test]
fn import_image_checks_control_before_io_and_undo_reuses_the_node() {
    use base64::prelude::*;
    let s = Session::new();
    let origin = Origin::Agent {
        client: "panel".into(),
    };
    let path = || ImportImage {
        path: Some("nonexistent.jpg".into()),
        ..Default::default()
    };
    assert_eq!(
        s.import_image(origin.clone(), path()).unwrap_err().kind,
        ErrorKind::NotInControl
    );
    s.acquire(AgentRef {
        kind: AgentKind::Acp,
        ..external("panel")
    })
    .unwrap();
    assert!(matches!(
        s.import_image(Origin::Ui, path()).unwrap_err().kind,
        ErrorKind::AgentWorking { .. }
    ));
    assert_eq!(
        s.import_image(origin.clone(), path()).unwrap_err().kind,
        ErrorKind::UserOnly
    );
    let imported = s
        .import_image(
            origin.clone(),
            ImportImage {
                data: Some(BASE64_STANDARD.encode(include_bytes!("fixtures/red.jpg"))),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!((imported.width, imported.height), (2, 1));
    s.revoke().unwrap();
    assert_eq!(
        s.import_image(origin, path()).unwrap_err().kind,
        ErrorKind::StoppedByUser
    );
    let node = s.node(&imported.node_id).unwrap().node;
    apply(&s, Command::Undo);
    assert!(s.node(&imported.node_id).is_none());
    apply(&s, Command::Redo);
    assert!(Arc::ptr_eq(&node, &s.node(&imported.node_id).unwrap().node));
    for (input, field) in [
        (ImportImage::default(), "image"),
        (
            ImportImage {
                data: Some("".into()),
                ..path()
            },
            "image",
        ),
        (
            ImportImage {
                data: Some("!".into()),
                ..Default::default()
            },
            "image.data",
        ),
        (
            ImportImage {
                data: Some(BASE64_STANDARD.encode(b"GIF89a")),
                ..Default::default()
            },
            "image.format",
        ),
    ] {
        assert_eq!(
            s.import_image(Origin::Ui, input).unwrap_err().kind,
            ErrorKind::Validation { path: field.into() }
        );
    }
}

fn component_session() -> Session {
    let s = Session::new();
    batch(
        &s,
        json!([
            {"type":"create_node","id":"m","node":{"kind":"frame"}},
            {"type":"create_node","parent":"m","id":"a","node":{"kind":"rectangle"}},
            {"type":"create_component","ids":["m"],"description":"Card"},
            {"type":"create_instance","component":"m","id":"i","x":200,"y":10}
        ]),
    );
    s
}
fn child(s: &Session, id: &str) -> String {
    s.node(id).unwrap().node.kind.children()[0].clone()
}
fn rejected(s: &Session, c: Value, path: &str) {
    let before = s.snapshot();
    let error = s.dispatch(Origin::Ui, vec![cmd(c)], None).unwrap_err();
    assert_eq!(error.kind, ErrorKind::Validation { path: path.into() });
    assert_eq!(s.snapshot().document, before.document);
}

#[test]
fn component_propagation_and_overrides() {
    let s = component_session();
    let key = child(&s, "i");
    let image = s
        .images()
        .insert(include_bytes!("fixtures/red.jpg").to_vec())
        .unwrap();
    let fills = json!([{"type":"image","image":image}]);
    batch(
        &s,
        json!([
            {"type":"update_node","id":"a","patch":{"x":8,"fills":fills,
                "stroke":{"paint":{"type":"solid","color":"#ffff00ff"},"width":2,"align":"outside"},
                "effects":[{"kind":"drop_shadow","id":"s","visible":true,"shadow":{"color":"#ffaa0077","x":0,"y":2,"blur":4,"spread":1}}]}}
        ]),
    );
    let n = s.node(&key).unwrap().node;
    assert_eq!(n.x, 8.);
    assert!(n.stroke.is_some() && n.shadow().is_some());
    assert_eq!(n.fills, s.node("a").unwrap().node.fills);
    batch(
        &s,
        json!([
            {"type":"update_node","id":"a","patch":{"fills":[]}},
            {"type":"update_node","id":key,"patch":{"fills":[]}},
            {"type":"update_node","id":key,"patch":{"fills":fills,"width":22,"opacity":0.5}},
            {"type":"update_node","id":"a","patch":{"width":33,"height":17,"opacity":0.25}},
            {"type":"reset_overrides","ids":[key],"fields":["width"]}
        ]),
    );
    let n = s.node(&key).unwrap().node;
    assert_eq!((n.width, n.height, n.opacity), (33., 17., 0.5));
    assert!(!n.fills.is_empty());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("copy.kyan");
    apply(
        &s,
        Command::Save {
            path: Some(path.clone()),
        },
    );
    let before = s.snapshot();
    apply(&s, Command::Open { path });
    assert_eq!(before.document, s.snapshot().document);
    batch(
        &s,
        json!([
            {"type":"reset_overrides","ids":["i"]},
            {"type":"create_node","parent":"m","id":"b","node":{"kind":"ellipse","width":12}},
            {"type":"move_nodes","preserve_world":false,"ids":["b"],"parent":"m","index":0},
            {"type":"update_node","id":"m","patch":{"layout":{"gap":5},"clip_content":false}}
        ]),
    );
    let b = child(&s, "i");
    assert_eq!(s.node(&b).unwrap().node.source.as_deref(), Some("b"));
    let n = s.node(&key).unwrap().node;
    assert_eq!(n.opacity, 0.25);
    assert!(n.fills.is_empty());
    assert_eq!(n.x, s.node("a").unwrap().node.x);
    assert_eq!(s.node("i").unwrap().node.layout().unwrap().gap, 5.);
    let old = s.snapshot();
    let mut doc = (*old.document).clone();
    struct NoText;
    impl Measure for NoText {
        fn text_size(&mut self, _: &Node) -> Option<(f64, f64)> {
            None
        }
    }
    assert!(!doc.normalize(&Default::default(), &mut NoText));
    assert!(
        doc.nodes
            .iter()
            .all(|(id, n)| Arc::ptr_eq(n, &old.document.nodes[id]))
    );
    apply(&s, cmd(json!({"type":"delete_nodes","ids":["b"]})));
    assert!(s.node(&b).is_none());
    assert_eq!(child(&s, "i"), key);
}

#[test]
fn component_guards_and_nested_detach() {
    let s = component_session();
    let k = child(&s, "i");
    for c in [
        json!({"type":"create_node","parent":"i","node":{"kind":"rectangle"}}),
        json!({"type":"delete_nodes","ids":[k]}),
        json!({"type":"move_nodes","preserve_world":false,"ids":[k]}),
        json!({"type":"move_nodes","preserve_world":false,"ids":["m"],"parent":"i"}),
        json!({"type":"group_nodes","ids":[k]}),
        json!({"type":"ungroup_nodes","ids":[k]}),
        json!({"type":"boolean_nodes","op":"union","ids":[k,"a"]}),
        json!({"type":"flatten_nodes","ids":[k]}),
        json!({"type":"create_component","ids":[k]}),
    ] {
        rejected(&s, c, "instance");
    }
    rejected(&s, json!({"type":"delete_nodes","ids":["m"]}), "component");
    rejected(
        &s,
        json!({"type":"move_nodes","preserve_world":false,"ids":["i"],"parent":"m"}),
        "component",
    );
    rejected(
        &s,
        json!({"type":"create_instance","parent":"m","component":"m","x":0,"y":0}),
        "component",
    );
    batch(
        &s,
        json!([
            {"type":"create_component","ids":["i"],"id":"outer"},
            {"type":"create_instance","component":"outer","id":"o","x":500,"y":20}
        ]),
    );
    rejected(
        &s,
        json!({"type":"create_instance","parent":"m","component":"outer","x":0,"y":0}),
        "component",
    );
    let inner = child(&s, "o");
    let leaf = child(&s, &inner);
    apply(&s, edit("a", 26.));
    assert_eq!(s.node(&leaf).unwrap().node.x, 26.);
    apply(&s, edit(&leaf, 7.));
    apply(&s, cmd(json!({"type":"detach_instance","ids":["o"]})));
    assert_eq!(s.node(&inner).unwrap().node.kind.tag(), Kind::Instance);
    assert_eq!(s.node(&leaf).unwrap().node.source.as_deref(), Some("a"));
    apply(&s, edit("a", 33.));
    assert_eq!(s.node(&leaf).unwrap().node.x, 7.);
    apply(&s, cmd(json!({"type":"detach_instance","ids":[inner]})));
    assert!(s.node(&leaf).unwrap().node.source.is_none());
    apply(&s, cmd(json!({"type":"group_nodes","ids":["m"],"id":"g"})));
    rejected(&s, json!({"type":"delete_nodes","ids":["g"]}), "component");
    apply(&s, cmd(json!({"type":"delete_nodes","ids":["g","i"]})));
    assert!(s.node("m").is_none());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]
    #[test]
    fn component_undo_redo(x in 1..500, local in 501..800) {
        let s=component_session();
        let id=child(&s,"i");
        apply(&s,edit(&id,local as f64));
        apply(&s,edit("a",x as f64));
        apply(&s,cmd(json!({"type":"reset_overrides","ids":["i"]})));
        assert_eq!(s.node(&id).unwrap().node.x,x as f64);
        apply(&s,Command::Undo);
        assert_eq!(s.node(&id).unwrap().node.x,local as f64);
        apply(&s,Command::Redo);
        assert_eq!(s.node(&id).unwrap().node.x,x as f64);
        apply(&s,cmd(json!({"type":"detach_instance","ids":["i"]})));
        apply(&s,cmd(json!({"type":"delete_nodes","ids":["m"]})));
        assert!(s.node(&id).is_some());
    }
}

#[test]
fn component_paths_paint_clips_and_same_batch_detach() {
    let s = component_session();
    let leaf = child(&s, "i");
    let clipped = || {
        s.snapshot()
            .display_list
            .iter()
            .find(|item| item.node.id == leaf)
            .unwrap()
            .clip
            .is_some()
    };
    assert!(clipped());
    batch(
        &s,
        json!([
            {"type":"update_node","id":"m","patch":{"clip_content":false}},
            {"type":"flatten_nodes","ids":["a"]}
        ]),
    );
    assert!(!clipped());
    batch(
        &s,
        json!([
            {"type":"edit_paint","id":leaf,"edit":{"stroke_enabled":true}},
            {"type":"edit_path","id":leaf,"ops":[{"op":"move","subpath":0,"index":1,"point":{"x":60,"y":10}}]}
        ]),
    );
    let local = s.node(&leaf).unwrap().node;
    assert!(local.stroke.is_some());
    assert_ne!(local.kind, s.node("a").unwrap().node.kind);
    apply(&s, edit("a", 15.));
    assert_eq!(local.kind, s.node(&leaf).unwrap().node.kind);
    batch(
        &s,
        json!([
            {"type":"reset_overrides","ids":["i"]},
            {"type":"update_node","id":"a","patch":{"opacity":0.3}},
            {"type":"detach_instance","ids":["i"]},
            {"type":"delete_nodes","ids":["m"]}
        ]),
    );
    let detached = s.node(&leaf).unwrap().node;
    assert!(detached.stroke.is_none());
    assert_eq!(detached.opacity, 0.3);
}

#[test]
fn component_nested_overrides_are_per_copy() {
    let s = component_session();
    batch(
        &s,
        json!([
            {"type":"create_instance","component":"m","id":"j","x":40,"y":0},
            {"type":"create_component","ids":["i","j"],"id":"outer"},
            {"type":"create_instance","component":"outer","id":"o","x":500,"y":0}
        ]),
    );
    let twins = s.node("o").unwrap().node;
    let a = child(&s, &twins.kind.children()[0]);
    let b = child(&s, &twins.kind.children()[1]);
    apply(&s, edit(&a, 9.));
    apply(&s, edit("a", 55.));
    assert_eq!(s.node(&a).unwrap().node.x, 9.);
    assert_eq!(s.node(&b).unwrap().node.x, 55.);
    apply(
        &s,
        cmd(json!({"type":"detach_instance","ids":["o",twins.kind.children()[0]]})),
    );
    assert!(s.node(&a).unwrap().node.source.is_none());
    assert_eq!(s.node(&b).unwrap().node.source.as_deref(), Some("a"));
}

#[test]
fn instance_radius_does_not_block_flatten() {
    let s = component_session();
    let key = child(&s, "i");
    batch(
        &s,
        json!([{"type":"update_node","id":key,"patch":{"corner_radius":[16,16,16,16],"opacity":0.4}}]),
    );
    batch(&s, json!([{"type":"flatten_nodes","ids":["a"]}]));
    let copy = s.node(&key).unwrap().node;
    assert!(matches!(copy.kind, NodeKind::Path { .. }));
    assert_eq!(copy.corner_radius, [0.; 4]);
    assert_eq!(copy.opacity, 0.4);
}

#[test]
fn instance_hug_does_not_block_layout_removal() {
    let s = component_session();
    batch(
        &s,
        json!([{"type":"update_node","id":"m","patch":{"layout":{}}}]),
    );
    batch(
        &s,
        json!([{"type":"update_node","id":"i","patch":{"layout_sizing":{"horizontal":"hug","vertical":"fill"}}}]),
    );
    batch(
        &s,
        json!([{"type":"update_node","id":"m","patch":{"layout":null}}]),
    );
    let copy = s.node("i").unwrap().node;
    assert!(copy.layout().is_none());
    assert_eq!(copy.layout_sizing.horizontal, SizingMode::Fixed);
    assert_eq!(copy.layout_sizing.vertical, SizingMode::Fill);
}

#[test]
fn instance_bounds_follow_remaining_override() {
    let s = component_session();
    let key = child(&s, "i");
    batch(&s, json!([{"type":"update_node","id":key,"patch":{"max_width":50,"min_height":150}}]));
    batch(&s, json!([{"type":"update_node","id":"a","patch":{"min_width":100,"max_height":100}}]));
    let copy = s.node(&key).unwrap().node;
    assert_eq!((copy.min_width, copy.max_width), (Some(50.), Some(50.)));
    assert_eq!((copy.min_height, copy.max_height), (Some(150.), Some(150.)));

    batch(&s, json!([{"type":"update_node","id":key,"patch":{"min_width":20,"max_height":200}}]));
    batch(&s, json!([{"type":"reset_overrides","ids":[key],"fields":["min_width","max_height"]}]));
    let reset = s.node(&key).unwrap().node;
    assert_eq!(reset.props, copy.props);
    batch(&s, json!([{"type":"update_node","id":"a","patch":{"min_width":10,"max_height":180}}]));
    let copy = s.node(&key).unwrap().node;
    assert_eq!((copy.min_width, copy.max_height), (Some(10.), Some(180.)));
}

#[test]
fn boolean_path_releases_frame_hug_axes() {
    let s = Session::new();
    batch(&s, json!([
        {"type":"create_node","id":"r","node":{"kind":"rectangle","x":30}},
        {"type":"create_node","id":"f","node":{"kind":"frame","layout":{},"layout_sizing":{"horizontal":"hug","vertical":"hug"}}},
        {"type":"create_node","id":"c","parent":"f","node":{"kind":"rectangle"}}
    ]));
    apply(&s, cmd(json!({"type":"boolean_nodes","ids":["r","f"],"op":"union","id":"p"})));
    let p = s.node("p").unwrap().node;
    assert!(matches!(p.kind, NodeKind::Path { .. }));
    assert_eq!(p.layout_sizing, LayoutSizing::default());
}

#[test]
fn nested_detach_keeps_outer_layout_and_clip_overrides() {
    let s = component_session();
    batch(&s, json!([
        {"type":"create_component","ids":["i"],"id":"outer"},
        {"type":"create_instance","component":"outer","id":"o","x":500,"y":0}
    ]));
    let nested = child(&s, "o");
    apply(&s, cmd(json!({"type":"update_node","id":nested,"patch":{"layout":{"gap":7},"clip_content":false}})));
    apply(&s, cmd(json!({"type":"detach_instance","ids":["i"]})));
    let n = s.node(&nested).unwrap().node;
    assert!(matches!(n.kind, NodeKind::Frame { clip_content: false, .. }));
    assert_eq!(n.layout().unwrap().gap, 7.);
}

#[test]
fn flow_arrangement_records_rotation_only() {
    let s = component_session();
    batch(&s, json!([
        {"type":"update_node","id":"m","patch":{"layout":{},"width":400,"height":400}},
        {"type":"create_node","id":"b","parent":"m","node":{"kind":"rectangle"}}
    ]));
    let copy = s.node("i").unwrap().node;
    let ids = copy.kind.children();
    for command in [
        json!({"type":"align_nodes","ids":[ids[0]],"align":"bottom"}),
        json!({"type":"distribute_nodes","ids":ids,"axis":"horizontal","spacing":33}),
        json!({"type":"rotate_nodes","ids":ids,"by":45})
    ] {
        apply(&s, cmd(command));
        let copy = s.node("i").unwrap().node;
        let NodeKind::Instance { overrides, .. } = &copy.kind else { panic!() };
        for fields in overrides.values() {
            assert!(!fields.contains(&OverrideField::X));
            assert!(!fields.contains(&OverrideField::Y));
        }
    }
    assert_eq!(s.node(&ids[0]).unwrap().node.rotation, 45.);
}

#[test]
fn hug_text_measures_intrinsically_during_gesture_and_wraps_at_max() {
    let s = Session::new();
    batch(&s, json!([
        {"type":"create_node","id":"t","node":{"kind":"text","content":"i","sizing":"fixed","layout_sizing":{"horizontal":"hug","vertical":"hug"}}}
    ]));
    batch(&s, json!([
        {"type":"begin_gesture","label":"Type"},
        {"type":"update_node","id":"t","patch":{"content":"a much wider string with many words"}}
    ]));
    let preview = s.node("t").unwrap();
    assert_eq!(preview.text_metrics.unwrap().lines.len(), 1);
    apply(&s, Command::CommitGesture);
    assert_eq!(preview.bounds.width, s.node("t").unwrap().bounds.width);
    apply(&s, cmd(json!({"type":"update_node","id":"t","patch":{"max_width":60}})));
    let wrapped = s.node("t").unwrap();
    let metrics = wrapped.text_metrics.unwrap();
    assert!(metrics.lines.len() > 1);
    assert_eq!(wrapped.node.height, metrics.height as f64);
}

#[test]
fn pages_views_history_and_destinations() {
    let s = Session::new();
    let reject = |v, path: &str| {
        let before = s.snapshot();
        let e = s.dispatch(Origin::Ui, vec![cmd(v)], None).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Validation { path: path.into() });
        assert_eq!(before.seq, s.snapshot().seq);
    };
    reject(json!({"type":"delete_page","id":"p1"}), "page");
    batch(
        &s,
        json!([
            {"type":"create_node","id":"f","node":{"kind":"frame"}},
            {"type":"create_node","id":"leaf","parent":"f","node":{"kind":"rectangle"}},
            {"type":"set_selection","ids":["leaf"]},
            {"type":"set_layer_expanded","ids":["f"],"expanded":true},
            {"type":"set_camera","x":40,"y":30,"zoom":2},
            {"type":"create_page","id":"b","index":0}
        ]),
    );
    assert_eq!(s.editor_state().active_page, "p1");
    reject(json!({"type":"rename_page","id":"b","name":"   "}), "name");
    reject(
        json!({"type":"set_page_background","id":"b","color":"red"}),
        "color",
    );
    reject(
        json!({"type":"create_node","page":"b","parent":"f","node":{"kind":"rectangle"}}),
        "page",
    );
    reject(json!({"type":"reorder_page","id":"b","index":2}), "index");
    batch(
        &s,
        json!([
            {"type":"rename_page","id":"b","name":"  Other "},
            {"type":"reorder_page","id":"b","index":1},
            {"type":"set_page_background","id":"b","color":"#123456ff"}
        ]),
    );
    let before = s.snapshot();
    let switch = |id: &str| cmd(json!({"type":"set_active_page","id":id}));
    let ok = apply(&s, switch("b"));
    assert_eq!(before.rev, ok.rev);
    assert!(ok.seq > before.seq);
    assert_eq!(s.snapshot().active_page().name, "Other");
    assert_eq!(s.snapshot().background, [18, 52, 86, 255]);
    assert!(s.snapshot().display_list.is_empty());
    assert!(s.editor_state().selection.is_empty());
    assert_eq!(s.node("leaf").unwrap().page_id, "p1");
    apply(&s, begin());
    assert!(matches!(
        s.dispatch(Origin::Ui, vec![switch("p1")], None)
            .unwrap_err()
            .kind,
        ErrorKind::Busy { .. }
    ));
    apply(&s, Command::CancelGesture);
    apply(&s, rect(Some("other")));
    apply(&s, switch("p1"));
    assert_eq!(s.editor_state().selection, ["leaf"]);
    assert!(s.editor_state().expanded.contains("f"));
    assert_eq!(s.editor_state().camera.zoom, 2.);
    apply(&s, Command::Undo);
    assert_eq!(s.editor_state().active_page, "b");
    assert!(s.node("other").is_none());
    apply(&s, switch("p1"));
    apply(&s, Command::Redo);
    assert_eq!(s.editor_state().active_page, "b");
    batch(
        &s,
        json!([{"type":"move_nodes","ids":["other"],"page":"p1","parent":null}]),
    );
    assert_eq!(s.node("other").unwrap().page_id, "p1");
    let page = s.snapshot().document.pages[1].clone();
    batch(&s, json!([{"type":"delete_page","id":"b"}]));
    assert_eq!(s.editor_state().active_page, "p1");
    apply(&s, Command::Undo);
    assert_eq!(s.editor_state().active_page, "b");
    assert!(Arc::ptr_eq(&page, &s.snapshot().document.pages[1]));
    apply(&s, Command::Redo);
    assert_eq!(s.editor_state().active_page, "p1");
    assert_eq!(
        s.dispatch(Origin::Ui, vec![rect(Some("b"))], None)
            .unwrap_err()
            .kind,
        ErrorKind::DuplicateId
    );
}

#[test]
fn cross_page_main_guard_and_duplicate_links() {
    let s = Session::new();
    batch(
        &s,
        json!([
            {"type":"create_page","id":"b"},
            {"type":"create_node","id":"main","node":{"kind":"frame"}},
            {"type":"create_node","id":"tile","parent":"main","node":{"kind":"rectangle","width":11}},
            {"type":"create_component","ids":["main"]},
            {"type":"create_instance","id":"local","component":"main","x":0,"y":0},
            {"type":"create_instance","id":"remote","page":"b","component":"main","x":0,"y":0}
        ]),
    );
    batch(
        &s,
        json!([
            {"type":"duplicate_page","id":"p1","new_id":"internal"},
            {"type":"duplicate_page","id":"b","new_id":"external"}
        ]),
    );
    let snap = s.snapshot();
    let internal = &snap.document.page("internal").unwrap().roots;
    let external = &snap.document.page("external").unwrap().roots;
    let component = |id: &str| {
        let NodeKind::Instance { component, .. } = &snap.document.nodes[id].kind else {
            panic!()
        };
        component.clone()
    };
    assert_eq!(component(&internal[1]), internal[0]);
    assert_eq!(component(&external[0]), "main");
    batch(
        &s,
        json!([{"type":"update_node","id":"tile","patch":{"width":37}}]),
    );
    for (id, width) in [
        ("remote", 37.),
        (external[0].as_str(), 37.),
        (internal[1].as_str(), 11.),
    ] {
        let child = &s.snapshot().document.nodes[id].kind.children()[0].clone();
        assert_eq!(s.node(child).unwrap().node.width, width);
    }
    batch(&s, json!([{"type":"delete_page","id":"external"}]));
    let err = s
        .dispatch(
            Origin::Ui,
            vec![cmd(json!({"type":"delete_page","id":"p1"}))],
            None,
        )
        .unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::Validation {
            path: "component".into()
        }
    );
    assert!(err.message.contains("remote on page b"));
    batch(
        &s,
        json!([
            {"type":"delete_page","id":"b"},
            {"type":"delete_page","id":"p1"}
        ]),
    );
    assert_eq!(s.editor_state().active_page, "internal");
    s.snapshot().document.validate().unwrap();
}

#[test]
fn page_migration_skips_nested_and_retired_ids_and_validates_partition() {
    let s = Session::new();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.kyan");
    let mut legacy: Value = serde_json::from_slice(include_bytes!("fixtures/m0-v1.kyan")).unwrap();
    legacy["document"]["children"][0]["children"][0]["id"] = json!("p1");
    legacy["document"]["retired"] = json!(["p2"]);
    fs::write(&path, legacy.to_string()).unwrap();
    apply(&s, Command::Open { path });
    let mut doc = (*s.snapshot().document).clone();
    assert_eq!(doc.pages[0].id, "p3");
    assert_eq!(doc.next_id, 4);
    let mut page = (*doc.pages[0]).clone();
    page.id = "unique".into();
    doc.pages.push(Arc::new(page));
    assert!(doc.validate().is_err());
    Arc::make_mut(&mut doc.pages[1]).roots.clear();
    doc.validate().unwrap();
    for id in ["p1", "p2", "p3", "bad id"] {
        Arc::make_mut(&mut doc.pages[1]).id = id.into();
        assert!(doc.validate().is_err());
    }
    doc.pages.clear();
    assert!(doc.validate().is_err());
}

#[test]
fn stacking_is_stable_bounded_undoable_and_structural() {
    let s = Session::new();
    for id in ["a","b","c","d","e"] { apply(&s, rect(Some(id))); }
    let roots = || s.snapshot().document.pages[0].roots.clone();
    let order = |kind| cmd(json!({"type":kind,"ids":["c","b"]}));
    apply(&s, order("bring_forward"));
    assert_eq!(roots(), ["a","d","b","c","e"]);
    apply(&s, Command::Undo);
    assert_eq!(roots(), ["a","b","c","d","e"]);
    apply(&s, Command::Redo);
    assert_eq!(roots(), ["a","d","b","c","e"]);
    apply(&s, order("send_backward"));
    assert_eq!(roots(), ["a","b","c","d","e"]);
    apply(&s, order("send_to_back"));
    apply(&s, order("send_backward"));
    assert_eq!(roots(), ["b","c","a","d","e"]);
    apply(&s, order("bring_to_front"));
    assert_eq!(roots(), ["a","d","e","b","c"]);
    batch(&s, json!([
        {"type":"update_node","id":"a","patch":{"locked":true}},
        {"type":"create_component","id":"main","ids":["b","c"]},
        {"type":"create_instance","id":"copy","component":"main","x":0,"y":0}
    ]));
    let child = s.snapshot().document.nodes["copy"].kind.children()[0].clone();
    for kind in ["bring_to_front","bring_forward","send_backward","send_to_back"] {
        let denied = |id: &str| s.dispatch(Origin::Ui, vec![cmd(json!({"type":kind,"ids":[id]}))], None).unwrap_err().kind;
        assert_eq!(denied("a"), ErrorKind::Locked);
        assert_eq!(denied(&child), ErrorKind::Validation { path: "instance".into() });
    }
}

#[test]
fn effects_are_atomic_validated_and_bound_all_visible_shadows() {
    let s = Session::new();
    apply(&s, rect(Some("a")));
    let original = s.snapshot();
    let set = |effects: Value| cmd(json!({"type":"set_effects","id":"a","effects":effects}));
    let shadow = |id: &str, kind: &str, x: i32, y: i32| json!({
        "id":id,"kind":kind,"shadow":{"color":"#00000080","x":x,"y":y,"blur":4,"spread":1}
    });
    let x = shadow("x","drop_shadow",20,0);
    let y = shadow("y","drop_shadow",0,-30);
    let inner = shadow("in","inner_shadow",300,300);
    let mut hidden = shadow("off","drop_shadow",400,400);
    hidden["visible"] = false.into();
    apply(&s, set(json!([x,y,inner,hidden,{"kind":"layer_blur","id":"l","blur":{"radius":2}}])));
    let snapshot = s.snapshot();
    assert_eq!(snapshot.visual_bounds("a").unwrap(), Rect { x:-30., y:-40., width:160., height:180. });
    for invalid in [
        set(json!([x,x])),
        set(json!([shadow("","inner_shadow",0,0)])),
        set(json!((0..17).map(|i| shadow(&format!("s{i}"),"drop_shadow",0,0)).collect::<Vec<_>>())),
        cmd(json!({"type":"update_node","id":"a","patch":{"blend_mode":"pass_through"}})),
    ] {
        assert!(s.dispatch(Origin::Ui, vec![invalid], None).is_err());
        assert!(Arc::ptr_eq(&snapshot.document, &s.snapshot().document));
    }
    for kind in ["layer_blur","background_blur"] {
        let duplicate = set(json!([
            {"id":"one","kind":kind,"blur":{"radius":1}},
            {"id":"two","kind":kind,"visible":false,"blur":{"radius":2}}
        ]));
        assert!(s.dispatch(Origin::Ui, vec![duplicate], None).is_err());
    }
    apply(&s, Command::Undo);
    assert!(Arc::ptr_eq(&original.document.nodes["a"], &s.snapshot().document.nodes["a"]));
    apply(&s, Command::Redo);
    assert!(Arc::ptr_eq(&snapshot.document.nodes["a"], &s.snapshot().document.nodes["a"]));
    apply(&s, cmd(json!({"type":"group_nodes","id":"g","ids":["a"]})));
    let illegal = cmd(json!({"type":"set_effects","id":"g","effects":[inner]}));
    assert!(s.dispatch(Origin::Ui, vec![illegal], None).is_err());
}

#[test]
fn export_presets_validate_before_publication_and_undo() {
    let s = Session::new();
    apply(&s, rect(Some("a")));
    let original = s.snapshot();
    let set = |presets: Value| cmd(json!({"type":"set_export_presets","id":"a","presets":presets}));
    let preset = |id: &str, scale: f32, suffix: &str| json!({"id":id,"format":"svg","scale":scale,"suffix":suffix});
    let a = preset("a", 0.5, "");
    apply(&s, set(json!([a, preset("b", 8., "@8x")])));
    let saved = s.snapshot();
    assert!(!saved.document.nodes["a"].export_presets[0].outline_text);
    for invalid in [
        json!([a,a]), json!([preset("",1.,"")]), json!([preset("a",0.49,"")]),
        json!([preset("a",8.01,"")]),
        json!((0..17).map(|i| preset(&i.to_string(),1.,"")).collect::<Vec<_>>()),
    ].into_iter().chain(["/","\\","..","a\nb"].map(|suffix| json!([preset("a",1.,suffix)]))) {
        let err = s.dispatch(Origin::Ui, vec![set(invalid)], None).unwrap_err();
        assert_eq!(err.kind, ErrorKind::Validation { path: "export_presets".into() });
        assert!(Arc::ptr_eq(&saved.document, &s.snapshot().document));
    }
    apply(&s, Command::Undo);
    assert!(Arc::ptr_eq(&original.document.nodes["a"], &s.snapshot().document.nodes["a"]));
}

#[test]
fn instance_export_presets_override_and_reset_as_one_list() {
    let s = component_session();
    let key = child(&s, "i");
    let preset = json!({"id":"asset","format":"png","scale":1,"suffix":""});
    batch(&s, json!([
        {"type":"set_export_presets","id":key,"presets":[preset]},
        {"type":"set_export_presets","id":"a","presets":[{"id":"vector","format":"svg","scale":2,"suffix":""}]}
    ]));
    assert_eq!(s.node(&key).unwrap().node.export_presets[0].id, "asset");
    batch(&s, json!([{"type":"reset_overrides","ids":[key],"fields":["export_presets"]}]));
    assert_eq!(s.node(&key).unwrap().node.export_presets[0].id, "vector");
}
