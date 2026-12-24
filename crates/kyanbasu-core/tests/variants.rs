use kyanbasu_core::*;
use serde_json::{Value, json};
use std::sync::Arc;

fn run(s: &Session, v: Value) -> DispatchOk {
    s.dispatch(Origin::Ui, serde_json::from_value(v).unwrap(), None)
        .unwrap()
}
fn reject(s: &Session, v: Value, path: &str) {
    let before = s.snapshot();
    let err = s
        .dispatch(Origin::Ui, serde_json::from_value(v).unwrap(), None)
        .unwrap_err();
    assert_eq!(
        err.kind,
        ErrorKind::Validation { path: path.into() },
        "{err:?}"
    );
    assert!(Arc::ptr_eq(&before.document, &s.snapshot().document));
}
fn child(s: &Session, id: &str, i: usize) -> NodeId {
    s.snapshot().document.nodes[id].kind.children()[i].clone()
}
fn roundtrip(s: &Session) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("variants.kyan");
    run(s, json!([{"type":"save","path":path}]));
    let before = s.snapshot();
    run(s, json!([{"type":"open","path":path}]));
    assert_eq!(before.document, s.snapshot().document);
}
fn stable(s: &Session) {
    struct NoText;
    impl Measure for NoText {
        fn text_size(&mut self, _: &Node) -> Option<(f64, f64)> {
            None
        }
    }
    let snap = s.snapshot();
    let mut doc = (*snap.document).clone();
    assert!(!doc.normalize(&Default::default(), &mut NoText));
    for (id, n) in &doc.nodes {
        assert!(Arc::ptr_eq(n, &snap.document.nodes[id]), "{id}");
    }
}

#[test]
fn transfer_warnings_single_writer_and_delete() {
    let s = Session::new();
    run(
        &s,
        json!([
           {"type":"create_node","id":"a","node":{"kind":"frame","name":"State=A"}},
           {"type":"create_node","id":"b","node":{"kind":"frame","name":"State=B"}},
           {"type":"create_component","ids":["a"]},{"type":"create_component","ids":["b"]},
           {"type":"create_component_set","ids":["a","b"],"id":"set"},
           {"type":"update_component_set","id":"set","default_variant":"b","description":"two"},
           {"type":"define_component_property","component":"set","id":"title","prop":{"type":"text","name":"Title","default":"Hello"}},
           {"type":"define_component_property","component":"set","id":"show","prop":{"type":"boolean","name":"Show","default":true}},
           {"type":"create_node","parent":"a","id":"p","node":{"kind":"text","content":"a","name":"Same","prop_bindings":{"text_content":"title","visible":"show"}}},
           {"type":"create_node","parent":"a","id":"q","node":{"kind":"rectangle","name":"before","slot_id":"slot"}},
           {"type":"create_node","parent":"a","id":"r","node":{"kind":"rectangle","name":"match"}},
           {"type":"create_node","parent":"a","id":"lost","node":{"kind":"rectangle","name":"ambiguous"}},
           {"type":"create_node","parent":"b","id":"t","node":{"kind":"text","content":"b","name":"Different","prop_bindings":{"text_content":"title","visible":"show"}}},
           {"type":"create_node","parent":"b","id":"u","node":{"kind":"rectangle","name":"after","slot_id":"slot"}},
           {"type":"create_node","parent":"b","id":"v","node":{"kind":"rectangle","name":"match"}},
           {"type":"create_node","parent":"b","node":{"kind":"rectangle","name":"ambiguous"}},
           {"type":"create_node","parent":"b","node":{"kind":"rectangle","name":"ambiguous"}},
           {"type":"create_instance","component":"a","id":"i","x":1,"y":2}
        ]),
    );
    let p = child(&s, "i", 0);
    for cmd in [
        json!({"type":"update_node","id":p,"patch":{"visible":false}}),
        json!({"type":"update_node","id":p,"patch":{"content":"no"}}),
        json!({"type":"edit_text","id":p,"start":0,"end":0,"text":"no"}),
    ] {
        reject(&s, json!([cmd]), "instance");
    }
    for (i, opacity) in [0.1, 0.2, 0.3, 0.4].into_iter().enumerate() {
        run(
            &s,
            json!([{"type":"update_node","id":child(&s,"i",i),"patch":{"opacity":opacity}}]),
        );
    }
    run(
        &s,
        json!([
           {"type":"set_instance_property","id":"i","prop_id":"title","value":{"text":"Test"}},
           {"type":"set_instance_property","id":"i","prop_id":"show","value":{"boolean":false}}
        ]),
    );
    reject(
        &s,
        json!([{"type":"set_instance_variant","id":"i","values":{"State":"B"},"on_unmapped":"reject"}]),
        "overrides",
    );
    let result = run(
        &s,
        json!([{"type":"set_instance_variant","id":"i","values":{"State":"B"}}]),
    );
    assert_eq!(result.warnings.len(), 1);
    assert!(result.warnings[0].contains("lost"));
    for (i, opacity) in [0.1, 0.2, 0.3].into_iter().enumerate() {
        assert_eq!(
            s.snapshot().document.nodes[&child(&s, "i", i)].opacity,
            opacity
        );
    }
    let snap = s.snapshot();
    assert!(!snap.document.nodes[&p].visible);
    assert!(matches!(&snap.document.nodes[&p].kind,NodeKind::Text{content,..} if content=="Test"));
    stable(&s);
    run(&s, json!([{"type":"undo"}]));
    assert_eq!(s.snapshot().document.nodes[&p].source.as_deref(), Some("p"));
    run(&s, json!([{"type":"redo"}]));
    assert_eq!(s.snapshot().document.nodes[&p].source.as_deref(), Some("t"));
    run(
        &s,
        json!([{"type":"reset_instance_properties","id":"i","prop_ids":["show"]}]),
    );
    assert!(s.snapshot().document.nodes[&p].visible);
    run(
        &s,
        json!([{"type":"remove_component_property","component":"set","prop_id":"title"}]),
    );
    assert!(
        matches!(&s.snapshot().document.nodes[&p].kind,NodeKind::Text{content,..} if content=="b")
    );
    roundtrip(&s);
    reject(
        &s,
        json!([{"type":"delete_nodes","ids":["set"]}]),
        "component",
    );
    reject(
        &s,
        json!([{"type":"delete_component_set","id":"set"}]),
        "component",
    );
    reject(
        &s,
        json!([{"type":"update_node","id":"b","patch":{"variant_values":{"State":"A"}}}]),
        "variant_values",
    );
    run(
        &s,
        json!([{"type":"delete_nodes","ids":["i"]},{"type":"delete_component_set","id":"set"}]),
    );
    assert!(s.node("b").is_none());
}

#[test]
fn nested_swap_modes_cycle_and_reset() {
    let s = Session::new();
    run(
        &s,
        json!([
           {"type":"create_variable_collection","collection":{"id":"theme","name":"Theme","default_mode":"light","modes":[{"id":"light","name":"Light"},{"id":"dark","name":"Dark"}]}},
           {"type":"upsert_variable","variable":{"id":"alpha","name":"Opacity","kind":"number","collection":"theme","values":{"light":{"number":1.0},"dark":{"number":0.25}}}},
           {"type":"create_node","id":"a","node":{"kind":"frame"}},
           {"type":"create_node","id":"b","node":{"kind":"frame"}},
           {"type":"create_node","id":"box","parent":"b","node":{"kind":"rectangle"}},
           {"type":"bind_variable","ids":["box"],"target":"opacity","variable":"alpha"},
           {"type":"create_component","ids":["a"]},{"type":"create_component","ids":["b"]},
           {"type":"create_node","id":"outer","node":{"kind":"frame"}},
           {"type":"create_component","ids":["outer"]},
           {"type":"create_instance","id":"slot","parent":"outer","component":"a","x":0,"y":0},
           {"type":"define_component_property","component":"outer","id":"icon","prop":{"type":"instance_swap","name":"Icon","default":"a","preferred":["b"]}},
           {"type":"update_node","id":"slot","patch":{"prop_bindings":{"instance_component":"icon"}}},
           {"type":"create_instance","id":"i","component":"outer","x":0,"y":0},
           {"type":"set_instance_property","id":"i","prop_id":"icon","value":{"instance_swap":"b"}}
        ]),
    );
    let slot = child(&s, "i", 0);
    let key = child(&s, &slot, 0);
    for (mode, value) in [("dark", 0.25), ("light", 1.)] {
        run(
            &s,
            json!([{"type":"set_mode_override","target":{"node":"i"},"collection":"theme","mode":mode}]),
        );
        assert_eq!(s.snapshot().document.nodes[&key].opacity, value);
        stable(&s);
    }
    reject(
        &s,
        json!([{"type":"set_instance_property","id":"i","prop_id":"icon","value":{"instance_swap":"outer"}}]),
        "component",
    );
    reject(
        &s,
        json!([{"type":"create_instance","id":"recursive","component":"outer","parent":"b","x":0,"y":0}]),
        "component",
    );
    run(
        &s,
        json!([{"type":"update_node","id":key,"patch":{"name":"local"}}]),
    );
    assert_eq!(s.snapshot().document.nodes[&key].name, "local");
    stable(&s);
    roundtrip(&s);
    run(
        &s,
        json!([
            {"type":"update_node","id":"slot","patch":{"rotation":15}},
            {"type":"bind_variable","ids":["slot"],"target":"opacity","variable":"alpha"},
            {"type":"set_mode_override","target":{"node":slot},"collection":"theme","mode":"dark"}
        ]),
    );
    assert_eq!(s.snapshot().document.nodes[&slot].opacity, 0.25);
    assert_eq!(s.snapshot().document.nodes[&slot].rotation, 15.);
    stable(&s);
    run(
        &s,
        json!([{"type":"update_node","id":slot,"patch":{"opacity":0.4}}]),
    );
    let fragment = s.copy_nodes(std::slice::from_ref(&slot)).unwrap();
    let pasted = run(&s, json!([{"type":"paste_nodes","fragment":fragment}]));
    let other = Session::new();
    let outer = s.copy_nodes(&["outer".into()]).unwrap();
    run(&other, json!([{"type":"paste_nodes","fragment":outer}]));
    run(&s, json!([{"type":"detach_instance","ids":["i"]}]));
    for id in [&slot, &pasted.created_ids[0]] {
        let snap = s.snapshot();
        assert_eq!(snap.document.nodes[id].opacity, 0.4);
        assert_eq!(snap.document.nodes[&child(&s, id, 0)].opacity, 0.25);
    }
    stable(&s);
    run(&s, json!([{"type":"undo"}]));
    run(&s, json!([{"type":"reset_instance_properties","id":"i"}]));
    assert!(
        s.snapshot().document.nodes[&slot]
            .kind
            .children()
            .is_empty()
    );
    stable(&s);
}

#[test]
fn swap_depth_counts_completed_subgraphs() {
    let s = Session::new();
    let mut cmds = vec![];
    for i in 0..=49 {
        let id = format!("m{i}");
        cmds.push(json!({"type":"create_node","id":id,"node":{"kind":"frame"}}));
        cmds.push(json!({"type":"create_component","ids":[id]}));
        if i == 0 {
            continue;
        }
        let slot = format!("slot{i:02}");
        cmds.push(
            json!({"type":"create_instance","component":"m0","id":slot,"parent":id,"x":0,"y":0}),
        );
        cmds.push(json!({"type":"define_component_property","component":id,"id":"swap","prop":{"type":"instance_swap","name":"Swap","default":format!("m{}",i-1)}}));
        cmds.push(json!({"type":"update_node","id":slot,"patch":{"prop_bindings":{"instance_component":"swap"}}}));
    }
    reject(&s, Value::Array(cmds), "component");
}

#[test]
fn repeated_swap_slots_survive_variant_transfer_and_detach() {
    let s = Session::new();
    run(
        &s,
        json!([
            {"type":"create_node","id":"base","node":{"kind":"frame"}},
            {"type":"create_node","id":"alt","node":{"kind":"frame"}},
            {"type":"create_node","id":"leaf","parent":"alt","node":{"kind":"ellipse"}},
            {"type":"create_component","ids":["base"]},
            {"type":"create_component","ids":["alt"]},
            {"type":"create_node","id":"one","node":{"kind":"frame"}},
            {"type":"create_node","id":"two","node":{"kind":"frame"}},
            {"type":"create_component","ids":["one"]},{"type":"create_component","ids":["two"]},
            {"type":"create_component_set","id":"set","ids":["one","two"],"axes":[{"name":"size","values":["S","L"]}]},
            {"type":"define_component_property","component":"set","id":"icon","prop":{"type":"instance_swap","name":"Icon","default":"base"}},
            {"type":"create_instance","id":"first","parent":"one","component":"base","x":0,"y":0},
            {"type":"create_instance","id":"left","parent":"two","component":"base","x":0,"y":0},
            {"type":"create_instance","id":"right","parent":"two","component":"base","x":100,"y":0},
            {"type":"update_node","id":"first","patch":{"prop_bindings":{"instance_component":"icon"}}},
            {"type":"update_node","id":"left","patch":{"prop_bindings":{"instance_component":"icon"}}},
            {"type":"update_node","id":"right","patch":{"prop_bindings":{"instance_component":"icon"}}},
            {"type":"create_instance","id":"copy","component":"one","x":0,"y":0},
            {"type":"set_instance_property","id":"copy","prop_id":"icon","value":{"instance_swap":"alt"}}
        ]),
    );
    run(
        &s,
        json!([{"type":"set_instance_variant","id":"copy","values":{"size":"L"},"on_unmapped":"reject"}]),
    );
    let left = child(&s, &child(&s, "copy", 0), 0);
    let right = child(&s, &child(&s, "copy", 1), 0);
    assert_ne!(left, right);
    run(
        &s,
        json!([{"type":"update_node","id":right,"patch":{"name":"local"}}]),
    );
    assert_ne!(s.snapshot().document.nodes[&left].name, "local");
    stable(&s);
    run(&s, json!([{"type":"detach_instance","ids":["copy"]}]));
    assert_eq!(s.snapshot().document.nodes[&right].name, "local");
    stable(&s);
}

#[test]
fn bindings_follow_their_definition_scope() {
    let s = Session::new();
    run(
        &s,
        json!([
            {"type":"create_node","id":"a","node":{"kind":"frame","name":"State=A"}},
            {"type":"create_node","id":"b","node":{"kind":"frame","name":"State=B"}},
            {"type":"create_component","ids":["a"]},
            {"type":"create_component","ids":["b"]},
            {"type":"create_component_set","ids":["a","b"],"id":"set"},
            {"type":"define_component_property","component":"set","id":"show","prop":{"type":"boolean","name":"Show","default":false}},
            {"type":"create_node","parent":"a","id":"p","node":{"kind":"rectangle","prop_bindings":{"visible":"show"}}},
            {"type":"create_instance","component":"a","id":"inst","x":10,"y":20}
        ]),
    );
    let other = Session::new();
    for id in ["inst", "a", "p"] {
        let fragment = s.copy_nodes(&[id.into()]).unwrap();
        let result = run(&other, json!([{"type":"paste_nodes","fragment":fragment}]));
        let snap = other.snapshot();
        let node = &snap.document.nodes[result.created_ids.last().unwrap()];
        assert!(node.prop_bindings.is_empty());
        if id == "inst" {
            assert!(!node.visible);
            assert_eq!(result.detached_count, 1);
        }
    }
    run(
        &s,
        json!([{"type":"set_instance_property","id":"inst","prop_id":"show","value":{"boolean":true}}]),
    );
    let pair = s.copy_nodes(&["a".into(), "inst".into()]).unwrap();
    let result = run(&other, json!([{"type":"paste_nodes","fragment":pair}]));
    assert_eq!(result.detached_count, 0);
    run(&s, json!([{"type":"move_nodes","ids":["p"],"parent":null}]));
    assert!(s.snapshot().document.nodes["p"].prop_bindings.is_empty());
}

#[test]
fn paths_keep_only_compatible_bindings() {
    let s = Session::new();
    run(
        &s,
        json!([
            {"type":"create_variable_collection","collection":{"id":"theme","name":"Theme","default_mode":"light","modes":[{"id":"light","name":"Light"}]}},
            {"type":"upsert_variable","variable":{"id":"v","name":"Number","kind":"number","collection":"theme","values":{"light":{"number":0.5}}}},
            {"type":"create_node","id":"rect","node":{"kind":"rectangle","width":100,"height":100}},
            {"type":"create_node","id":"frame","node":{"kind":"frame","x":20,"width":100,"height":100}},
            {"type":"set_mode_override","target":{"node":"frame"},"collection":"theme","mode":"light"},
            {"type":"bind_variable","ids":["rect","frame"],"target":"corner_radius:0","variable":"v"},
            {"type":"bind_variable","ids":["rect","frame"],"target":"opacity","variable":"v"}
        ]),
    );
    run(&s, json!([{"type":"flatten_nodes","ids":["rect"]}]));
    assert_eq!(s.snapshot().document.nodes["rect"].bindings.len(), 1);
    run(
        &s,
        json!([{"type":"boolean_nodes","ids":["rect","frame"],"op":"union","id":"path"}]),
    );
    let snap = s.snapshot();
    let path = &snap.document.nodes["path"];
    assert!(path.mode_overrides.is_empty());
    assert_eq!(path.bindings.len(), 1);
    assert_eq!(path.opacity, 0.5);
}
