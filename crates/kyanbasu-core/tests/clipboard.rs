use kyanbasu_core::*;
use serde_json::{Value, json};

fn send(s: &Session, commands: Value) -> DispatchOk {
    s.dispatch(Origin::Ui, serde_json::from_value(commands).unwrap(), None)
        .unwrap()
}
fn paste(fragment: &str) -> Command {
    serde_json::from_value(json!({"type":"paste_nodes","fragment":fragment})).unwrap()
}
fn fixture() -> Session {
    let s = Session::new();
    send(
        &s,
        json!([
            {"type":"create_node","id":"tile","node":{"kind":"rectangle","width":20,"height":30}},
            {"type":"create_component","ids":["tile"],"id":"main"},
            {"type":"create_instance","id":"copy","component":"main","x":20,"y":10}
        ]),
    );
    s
}
#[test]
fn clipboard_instances_and_history() {
    let s = fixture();
    let child = s.snapshot().document.nodes["copy"].kind.children()[0].clone();
    send(
        &s,
        json!([{"type":"update_node","id":child,"patch":{"width":17}}]),
    );
    let fragment = s.copy_nodes(&["copy".into()]).unwrap();
    for x in [36., 52.] {
        let result = s
            .dispatch(Origin::Ui, vec![paste(&fragment)], None)
            .unwrap();
        let id = &result.created_ids[0];
        let snap = s.snapshot();
        assert_eq!(snap.state.selection, vec![id.clone()]);
        assert_eq!(snap.document.nodes[id].x, x);
        assert!(
            matches!(&snap.document.nodes[id].kind,NodeKind::Instance{component,..} if component=="main")
        );
    }
    let other = Session::new();
    let result = other
        .dispatch(Origin::Ui, vec![paste(&fragment)], None)
        .unwrap();
    assert_eq!(result.detached_count, 1);
    let snap = other.snapshot();
    let root = &snap.document.nodes[&result.created_ids[0]];
    assert!(matches!(
        root.kind,
        NodeKind::Frame {
            component: None,
            ..
        }
    ));
    assert_eq!(snap.document.nodes[&root.kind.children()[0]].width, 17.);
    send(&other, json!([{"type":"undo"}]));
    assert!(other.snapshot().document.nodes.is_empty());
    send(&other, json!([{"type":"redo"}]));
    assert_eq!(other.snapshot().document.nodes, snap.document.nodes);
    let both = s
        .copy_nodes(&["copy".into(), "tile".into(), "main".into()])
        .unwrap();
    let result = send(
        &other,
        json!([{"type":"paste_nodes","fragment":both,"at":{"x":77,"y":42}}]),
    );
    assert_eq!(result.detached_count, 0);
    let snap = other.snapshot();
    let ids = &snap.state.selection;
    assert_eq!(ids.len(), 2);
    assert_eq!(snap.document.nodes[&ids[0]].x, 77.);
    let copy = &snap.document.nodes[&ids[1]];
    assert!(matches!(&copy.kind,NodeKind::Instance{component,..} if component==&ids[0]));
    assert_eq!(snap.document.nodes[&copy.kind.children()[0]].width, 17.);
}
#[test]
fn clipboard_validation_and_control() {
    let s = fixture();
    let f = s.copy_nodes(&["main".into()]).unwrap();
    let before = s.snapshot();
    for bad in [
        format!("KYAN/1 {}", " ".repeat(8 << 20)),
        f.replace("\"version\":1", "\"version\":2"),
        f.replace("\"origin\":", "\"extra\":1,\"origin\":"),
        f.replace("\"width\":", "\"extra\":1,\"width\":"),
    ] {
        assert!(s.dispatch(Origin::Ui, vec![paste(&bad)], None).is_err());
    }
    assert_eq!(s.snapshot().rev, before.rev);
    let agent = Origin::Agent { client: "a".into() };
    assert!(s.dispatch(agent.clone(), vec![paste(&f)], None).is_err());
    s.acquire(AgentRef {
        id: "a".into(),
        name: "agent".into(),
        kind: AgentKind::Acp,
    })
    .unwrap();
    assert_eq!(s.copy_nodes(&["main".into()]).unwrap(), f);
    for origin in [
        Origin::Ui,
        Origin::Input,
        Origin::Agent { client: "b".into() },
    ] {
        assert!(s.dispatch(origin, vec![paste(&f)], None).is_err());
    }
    s.dispatch(agent, vec![paste(&f)], None).unwrap();
}
#[test]
fn clipboard_images_are_atomic() {
    let s = Session::new();
    let image = s
        .import_image(
            Origin::Ui,
            ImportImage {
                path: Some("tests/fixtures/quadrants.png".into()),
                ..Default::default()
            },
        )
        .unwrap();
    let f = s.copy_nodes(&[image.node_id]).unwrap();
    let other = Session::new();
    assert!(
        other
            .dispatch(
                Origin::Ui,
                vec![paste(&f.replace(&image.image, "sha256:bad"))],
                None
            )
            .is_err()
    );
    assert!(
        other
            .dispatch(
                Origin::Ui,
                vec![
                    paste(&f),
                    Command::DeleteNodes {
                        ids: vec!["missing".into()]
                    }
                ],
                None
            )
            .is_err()
    );
    assert!(other.images().get(&image.image).is_none());
    other.dispatch(Origin::Ui, vec![paste(&f)], None).unwrap();
    assert!(other.images().get(&image.image).is_some());
}

#[test]
fn clipboard_placement_and_stale_cut() {
    let s = fixture();
    let f = s.copy_nodes(&["copy".into()]).unwrap();
    send(
        &s,
        json!([
            {"type":"create_page","id":"b"},
            {"type":"set_active_page","id":"b"},
            {"type":"set_viewport_size","width":400,"height":300},
            {"type":"create_node","id":"parent","node":{"kind":"frame","rotation":45}},
            {"type":"paste_nodes","fragment":f}
        ]),
    );
    let id = s.editor_state().selection[0].clone();
    let bounds = s.node(&id).unwrap().bounds;
    assert_eq!(bounds.x + 0.5 * bounds.width, 200.);
    assert_eq!(bounds.y + 0.5 * bounds.height, 150.);
    let rev = s.snapshot().rev;
    send(
        &s,
        json!([{"type":"update_node","id":"parent","patch":{"name":"Edited"}}]),
    );
    assert!(s.finish_cut(vec![id.clone()], rev).is_err());
    assert!(s.node(&id).is_some());
    let result = send(
        &s,
        json!([{"type":"paste_nodes","fragment":f,"parent":"parent","at":{"x":80,"y":90}}]),
    );
    let bounds = s.node(&result.created_ids[0]).unwrap().bounds;
    assert!((bounds.x - 80.).abs() < 1e-6 && (bounds.y - 90.).abs() < 1e-6);
}

#[test]
fn clipboard_copy_cap_counts_utf8_bytes() {
    let s = Session::new();
    send(
        &s,
        json!([{"type":"create_node","id":"large","node":{"kind":"rectangle","name":"é".repeat(4<<20)}}]),
    );
    assert!(s.copy_nodes(&["large".into()]).is_err());
}

fn nested_fixture() -> Session {
    let s = fixture();
    send(
        &s,
        json!([
            {"type":"create_component","ids":["copy"],"id":"outer"},
            {"type":"create_instance","component":"outer","id":"instance","x":0,"y":0}
        ]),
    );
    let child = |id: &str| s.node(id).unwrap().node.kind.children()[0].clone();
    let leaf = child(&child("instance"));
    send(
        &s,
        json!([{"type":"update_node","id":leaf,"patch":{"width":17}}]),
    );
    s
}

#[test]
fn paired_outer_keeps_nested_sources_when_inner_main_is_missing() {
    let s = nested_fixture();
    for (main_index, instance_index) in [(0, 1), (1, 0)] {
        let mut ids = ["outer".into(), "instance".into()];
        if instance_index == 0 {
            send(&s, json!([{"type":"send_to_back","ids":["instance"]}]));
            ids.reverse();
        }
        let fragment = s.copy_nodes(&ids).unwrap();
        let other = Session::new();
        let result = other
            .dispatch(Origin::Ui, vec![paste(&fragment)], None)
            .unwrap();
        assert_eq!(result.detached_count, 2);
        let snap = other.snapshot();
        let nodes = &snap.document.nodes;
        let outer = &snap.state.selection[main_index];
        let instance = &nodes[&snap.state.selection[instance_index]];
        assert!(
            matches!(&instance.kind, NodeKind::Instance { component, .. } if component == outer)
        );
        let frame = &nodes[&nodes[outer].kind.children()[0]];
        let nested = &nodes[&instance.kind.children()[0]];
        assert!(matches!(
            frame.kind,
            NodeKind::Frame {
                component: None,
                ..
            }
        ));
        assert!(matches!(
            nested.kind,
            NodeKind::Frame {
                component: None,
                ..
            }
        ));
        assert_eq!(nested.source.as_ref(), Some(&frame.id));
        let source = &frame.kind.children()[0];
        let leaf = &nested.kind.children()[0];
        assert_eq!(nodes[leaf].source.as_ref(), Some(source));
        send(
            &other,
            json!([{"type":"update_node","id":source,"patch":{"width":25,"height":40}}]),
        );
        let updated = other.snapshot();
        assert_eq!(updated.document.nodes[leaf].width, 17.);
        assert_eq!(updated.document.nodes[leaf].height, 40.);
    }
}

#[test]
fn detached_outer_freezes_nested_overrides_even_with_copied_inner_main() {
    let s = nested_fixture();
    let fragment = s.copy_nodes(&["main".into(), "instance".into()]).unwrap();
    let other = Session::new();
    let result = other
        .dispatch(Origin::Ui, vec![paste(&fragment)], None)
        .unwrap();
    assert_eq!(result.detached_count, 2);
    let snap = other.snapshot();
    let nodes = &snap.document.nodes;
    let outer = &nodes[&snap.state.selection[1]];
    let nested = &nodes[&outer.kind.children()[0]];
    let tile = &nodes[&nested.kind.children()[0]];
    assert!(matches!(nested.kind, NodeKind::Frame { .. }));
    assert!(nested.source.is_none() && tile.source.is_none());
    assert_eq!(tile.width, 17.);
}

#[test]
fn paired_instance_before_main_keeps_world_rotation() {
    let s = fixture();
    send(
        &s,
        json!([
            {"type":"create_node","id":"frame","node":{"kind":"frame","rotation":30}},
            {"type":"create_instance","id":"first","parent":"frame","component":"main","x":0,"y":0},
            {"type":"send_to_back","ids":["frame"]}
        ]),
    );
    let fragment = s.copy_nodes(&["first".into(), "main".into()]).unwrap();
    let other = Session::new();
    other
        .dispatch(Origin::Ui, vec![paste(&fragment)], None)
        .unwrap();
    let snap = other.snapshot();
    let first = &snap.document.nodes[&snap.state.selection[0]];
    assert!(matches!(first.kind, NodeKind::Instance { .. }));
    assert!((first.rotation - 30.).abs() < 1e-8);
}

#[test]
fn copying_materialized_nested_instance_preserves_overrides_and_live_sync() {
    let s = Session::new();
    send(
        &s,
        json!([
            {"type":"create_node","id":"main","node":{"kind":"frame","width":40,"height":40}},
            {"type":"create_node","id":"tile","parent":"main","node":{"kind":"rectangle","width":20,"height":30,"opacity":1.0}},
            {"type":"create_component","ids":["main"]},
            {"type":"create_node","id":"wrapper","node":{"kind":"frame","width":80,"height":80}},
            {"type":"create_instance","component":"main","parent":"wrapper","id":"copy","x":5,"y":5}
        ]),
    );
    let child = |id: &str| s.node(id).unwrap().node.kind.children()[0].clone();
    let copy_tile = child("copy");
    send(
        &s,
        json!([
            {"type":"update_node","id":copy_tile,"patch":{"height":50}},
            {"type":"create_component","ids":["wrapper"]},
            {"type":"create_instance","component":"wrapper","id":"instance","x":0,"y":0}
        ]),
    );
    let nested_copy = child("instance");
    let leaf = child(&nested_copy);
    send(
        &s,
        json!([{"type":"update_node","id":leaf,"patch":{"width":17}}]),
    );

    // 1. Copy nested_copy directly and paste into the same document.
    let fragment = s.copy_nodes(&[nested_copy.clone()]).unwrap();
    let result = s
        .dispatch(Origin::Ui, vec![paste(&fragment)], None)
        .unwrap();
    assert_eq!(result.detached_count, 0);
    let pasted = s.snapshot().state.selection[0].clone();
    let pasted_leaf = child(&pasted);
    {
        let snap = s.snapshot();
        let n = &snap.document.nodes[&pasted_leaf];
        assert_eq!(n.source.as_deref(), Some("tile"));
        assert_eq!(n.width, 17.);
        assert_eq!(n.height, 50.);
    }
    // Unoverridden field on `main/tile` still propagates live.
    send(
        &s,
        json!([{"type":"update_node","id":"tile","patch":{"opacity":0.4,"width":25,"height":35}}]),
    );
    {
        let snap = s.snapshot();
        let n = &snap.document.nodes[&pasted_leaf];
        assert_eq!(n.width, 17.);
        assert_eq!(n.height, 50.);
        assert!((n.opacity - 0.4).abs() < 1e-6);
    }

    // 2. Copy ["main", nested_copy] and paste into a different document.
    let cross = s.copy_nodes(&["main".into(), nested_copy]).unwrap();
    let other = Session::new();
    let res = other
        .dispatch(Origin::Ui, vec![paste(&cross)], None)
        .unwrap();
    assert_eq!(res.detached_count, 0);
    let other_snap = other.snapshot();
    let other_main = other_snap.state.selection[0].clone();
    let other_tile = other_snap.document.nodes[&other_main].kind.children()[0].clone();
    let other_copy = other_snap.state.selection[1].clone();
    let other_leaf = other_snap.document.nodes[&other_copy].kind.children()[0].clone();
    assert_eq!(other_snap.document.nodes[&other_leaf].width, 17.);
    assert_eq!(other_snap.document.nodes[&other_leaf].height, 50.);
    assert_eq!(
        other_snap.document.nodes[&other_leaf].source.as_deref(),
        Some(other_tile.as_str())
    );
    send(
        &other,
        json!([{"type":"update_node","id":other_tile,"patch":{"opacity":0.25}}]),
    );
    assert!((other.snapshot().document.nodes[&other_leaf].opacity - 0.25).abs() < 1e-6);
}

#[test]
fn copying_wrapper_frame_and_three_level_nested_instance_preserves_all_overrides() {
    let s = Session::new();
    send(
        &s,
        json!([
            {"type":"create_node","id":"m1","node":{"kind":"frame","width":40,"height":40}},
            {"type":"create_node","id":"t1","parent":"m1","node":{"kind":"rectangle","width":10,"height":20,"opacity":1.0,"rotation":0}},
            {"type":"create_component","ids":["m1"]},
            {"type":"create_node","id":"m2","node":{"kind":"frame","width":60,"height":60}},
            {"type":"create_instance","component":"m1","parent":"m2","id":"c1","x":0,"y":0}
        ]),
    );
    let child = |id: &str| s.node(id).unwrap().node.kind.children()[0].clone();
    let c1_t = child("c1");
    send(
        &s,
        json!([
            {"type":"update_node","id":c1_t,"patch":{"height":33}},
            {"type":"create_component","ids":["m2"]},
            {"type":"create_node","id":"m3","node":{"kind":"frame","width":80,"height":80}},
            {"type":"create_node","id":"box","parent":"m3","node":{"kind":"frame","width":70,"height":70}},
            {"type":"create_instance","component":"m2","parent":"box","id":"c2","x":0,"y":0}
        ]),
    );
    let c2_c1 = child("c2");
    let c2_t = child(&c2_c1);
    send(
        &s,
        json!([
            {"type":"update_node","id":c2_t,"patch":{"opacity":0.6}},
            {"type":"create_component","ids":["m3"]},
            {"type":"create_instance","component":"m3","id":"top","x":0,"y":0}
        ]),
    );
    let top_box = child("top");
    let top_c2 = child(&top_box);
    let top_c1 = child(&top_c2);
    let top_t = child(&top_c1);
    send(
        &s,
        json!([{"type":"update_node","id":top_t,"patch":{"width":44}}]),
    );

    // Copy the inner 3-level nested instance `top_c1` directly.
    let frag_c1 = s.copy_nodes(&[top_c1]).unwrap();
    let res1 = s
        .dispatch(Origin::Ui, vec![paste(&frag_c1)], None)
        .unwrap();
    assert_eq!(res1.detached_count, 0);
    let p_c1 = s.snapshot().state.selection[0].clone();
    let p_t1 = child(&p_c1);
    {
        let snap = s.snapshot();
        let n = &snap.document.nodes[&p_t1];
        assert_eq!(n.source.as_deref(), Some("t1"));
        assert_eq!(n.width, 44.);
        assert_eq!(n.height, 33.);
        assert!((n.opacity - 0.6).abs() < 1e-6);
    }

    // Copy the wrapper frame `top_box` (containing `top_c2` -> `top_c1` -> `top_t`).
    let frag_box = s.copy_nodes(&[top_box]).unwrap();
    let res2 = s
        .dispatch(Origin::Ui, vec![paste(&frag_box)], None)
        .unwrap();
    assert_eq!(res2.detached_count, 0);
    let p_box = s.snapshot().state.selection[0].clone();
    let p_c2 = child(&p_box);
    let p_c2_c1 = child(&p_c2);
    let p_c2_t = child(&p_c2_c1);
    {
        let snap = s.snapshot();
        let n = &snap.document.nodes[&p_c2_t];
        assert_eq!(n.source.as_deref(), Some(c1_t.as_str()));
        assert_eq!(n.width, 44.);
        assert_eq!(n.height, 33.);
        assert!((n.opacity - 0.6).abs() < 1e-6);
    }
    // Unoverridden `rotation` on `m1/t1` propagates to both pasted copies.
    send(
        &s,
        json!([{"type":"update_node","id":"t1","patch":{"rotation":15}}]),
    );
    let snap = s.snapshot();
    assert!((snap.document.nodes[&p_t1].rotation - 15.).abs() < 1e-6);
    assert!((snap.document.nodes[&p_c2_t].rotation - 15.).abs() < 1e-6);
}
