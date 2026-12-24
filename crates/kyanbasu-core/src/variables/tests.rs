use crate::*;
use serde_json::{Value, json};
use std::sync::Arc;

fn run(s: &Session, cmds: Value) {
    s.dispatch(Origin::Ui, serde_json::from_value(cmds).unwrap(), None)
        .unwrap();
}
fn reject(s: &Session, cmd: Value, path: &str) {
    let before = s.snapshot();
    let err = s
        .dispatch(Origin::Ui, vec![serde_json::from_value(cmd).unwrap()], None)
        .unwrap_err();
    assert_eq!(err.kind, ErrorKind::Validation { path: path.into() });
    assert!(Arc::ptr_eq(&s.snapshot().document, &before.document));
}
fn variable(id: &str, kind: &str, light: Value, dark: Value) -> Value {
    json!({"type":"upsert_variable","variable":{"id":id,"name":id,"kind":kind,"collection":"theme","values":{"light":light,"dark":dark}}})
}
fn alias(id: &str, key: &str) -> Value {
    variable(id, "number", json!({"alias":key}), json!({"alias":key}))
}
fn setup() -> Session {
    let s = Session::new();
    run(
        &s,
        json!([
        {"type":"create_variable_collection","collection":{"id":"theme","name":"Theme","modes":[{"id":"light","name":"Light"},{"id":"dark","name":"Dark"}],"default_mode":"light"}},
        variable("size","number",json!({"number":10}),json!({"number":20})),
        alias("a","size"),alias("b","size"),
        variable("diamond","number",json!({"alias":"a"}),json!({"alias":"b"}))
        ]),
    );
    s
}
fn stable(s: &Session) {
    let before = s.snapshot();
    let mut doc = (*before.document).clone();
    assert!(!doc.normalize(&Default::default(), &mut TextService::new()));
    for (id, n) in &doc.nodes {
        assert!(Arc::ptr_eq(n, &before.document.nodes[id]), "{id}");
    }
}
#[test]
fn inherited_modes_and_instance_detach() {
    let s = setup();
    run(
        &s,
        json!([
        {"type":"create_node","id":"main","node":{"kind":"frame"}},
        {"type":"create_node","parent":"main","id":"r","node":{"kind":"rectangle"}},
        {"type":"bind_variable","ids":["r"],"target":"width","variable":"diamond"},
        {"type":"create_component","ids":["main"]},
        {"type":"create_page","id":"p2","name":"Other"},
        {"type":"create_node","page":"p2","id":"f","node":{"kind":"frame"}},
        {"type":"create_instance","id":"i","component":"main","parent":"f","x":0,"y":0},
        {"type":"set_mode_override","target":{"page":"p2"},"collection":"theme","mode":"dark"}
        ]),
    );
    let copy = s.snapshot().document.nodes["i"].kind.children()[0].clone();
    let width = || s.snapshot().document.nodes[&copy].width;
    assert_eq!(width(), 20.);
    assert_eq!(s.snapshot().document.nodes["r"].width, 10.);
    stable(&s);
    run(
        &s,
        json!([{"type":"set_mode_override","target":{"node":"f"},"collection":"theme","mode":"light"}]),
    );
    assert_eq!(width(), 10.);
    run(
        &s,
        json!([{"type":"set_mode_override","target":{"node":"i"},"collection":"theme","mode":"dark"}]),
    );
    assert_eq!(width(), 20.);
    stable(&s);
    let before = s.snapshot();
    assert!(
        matches!(&before.document.nodes["i"].kind,NodeKind::Instance{overrides,..} if !overrides.contains_key("r"))
    );
    run(&s, json!([{"type":"delete_variable","id":"size"}]));
    assert_eq!(width(), 20.);
    assert!(s.snapshot().document.nodes[&copy].bindings.is_empty());
    stable(&s);
    run(&s, json!([{"type":"undo"}]));
    assert!(Arc::ptr_eq(
        &before.document.variables,
        &s.snapshot().document.variables
    ));
    assert_eq!(before.document, s.snapshot().document);
    run(
        &s,
        json!([{"type":"delete_variable_collection","id":"theme"}]),
    );
    assert_eq!(width(), 20.);
    assert!(s.snapshot().document.pages[1].mode_overrides.is_empty());
    run(&s, json!([{"type":"undo"}]));
    assert_eq!(before.document, s.snapshot().document);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("vars.kyan");
    run(&s, json!([{"type":"save","path":path}]));
    run(&s, json!([{"type":"open","path":path}]));
    assert_eq!(before.document, s.snapshot().document);
}
#[test]
fn direct_edits_and_rich_text_guards() {
    let s = setup();
    run(
        &s,
        json!([
        variable("ink","color",json!({"color":"#123456ff"}),json!({"color":"#000000ff"})),
        variable("show","boolean",json!({"boolean":false}),json!({"boolean":true})),
        variable("label","string",json!({"string":"Hello"}),json!({"string":"Bye"})),
        {"type":"create_node","id":"r","node":{"kind":"rectangle","fills":[{"type":"solid","color":"#ffffffff"}]}},
        {"type":"create_node","id":"t","node":{"kind":"text","content":"Test"}},
        {"type":"bind_variable","ids":["r"],"target":"visible","variable":"show"},
        {"type":"bind_variable","ids":["r"],"target":"fill_color:0","variable":"ink"},
        {"type":"bind_variable","ids":["t"],"target":"text_content","variable":"label"}
        ]),
    );
    let d = &s.snapshot().document;
    assert!(!d.nodes["r"].visible);
    assert_eq!(json!(d.nodes["r"])["fills"][0]["color"], "#123456ff");
    assert_eq!(json!(d.nodes["t"])["content"], "Hello");
    let format = json!({"type":"format_text","id":"t","start":0,"end":1,"style":{"italic":true}});
    reject(&s, format.clone(), "binding");
    run(
        &s,
        json!([
        {"type":"update_node","id":"r","patch":{"visible":true}},
        {"type":"edit_paint","id":"r","edit":{"fill_color":{"index":0,"color":"#aaaaaaff","end":false}}},
        {"type":"edit_text","id":"t","start":0,"end":1,"text":"Y"},format
        ]),
    );
    assert!(
        s.snapshot()
            .document
            .nodes
            .values()
            .all(|n| n.bindings.is_empty())
    );
    reject(
        &s,
        json!({"type":"bind_variable","ids":["t"],"target":"text_content","variable":"label"}),
        "binding",
    );
}
#[test]
fn aliases_bounded_typed_and_atomic() {
    let s = setup();
    reject(&s, alias("size", "diamond"), "variable");
    reject(
        &s,
        variable(
            "size",
            "number",
            json!({"boolean":true}),
            json!({"number":2}),
        ),
        "variable",
    );
    let mut last = "size".to_owned();
    for i in 1..=MAX_ALIAS_DEPTH {
        let id = format!("x{i}");
        run(&s, json!([alias(&id, &last)]));
        last = id;
    }
    reject(&s, alias("too_deep", &last), "variable");
}

#[test]
fn detach_flushes_pending_batch_and_undo_restores_store_only_edits() {
    let s = setup();
    let before = s.snapshot();
    run(
        &s,
        json!([{"type":"update_variable_collection","collection":{"id":"theme","name":"Renamed","modes":[{"id":"light","name":"Light"},{"id":"dark","name":"Dark"},{"id":"extra","name":"Extra"}],"default_mode":"dark"}}]),
    );
    assert_eq!(
        s.snapshot().document.variables.variables["size"].values["extra"],
        VariableValue::Number(10.)
    );
    run(&s, json!([{"type":"undo"}]));
    assert!(Arc::ptr_eq(
        &s.snapshot().document.variables,
        &before.document.variables
    ));
    run(
        &s,
        json!([
        {"type":"create_node","id":"r","node":{"kind":"rectangle"}},
        {"type":"bind_variable","ids":["r"],"target":"width","variable":"size"},
        {"type":"set_mode_override","target":{"page":"p1"},"collection":"theme","mode":"dark"},
        {"type":"unbind_variable","ids":["r"],"target":"width"}
        ]),
    );
    assert_eq!(s.snapshot().document.nodes["r"].width, 20.);
    assert!(s.snapshot().document.nodes["r"].bindings.is_empty());
}

#[test]
fn effect_ids_survive_reordering_and_direct_color_edit_detaches_only_that_shadow() {
    let s = setup();
    let shadow = |id: &str, color: &str| json!({"kind":"inner_shadow","id":id,"shadow":{"x":0,"y":0,"blur":1,"spread":0,"color":color}});
    run(
        &s,
        json!([
        variable("ink","color",json!({"color":"#123456ff"}),json!({"color":"#000000ff"})),
        {"type":"create_node","id":"r","node":{"kind":"rectangle","effects":[shadow("a","#ffffffff"),shadow("b","#ffffffff")]}},
        {"type":"bind_variable","ids":["r"],"target":"effect_color:a","variable":"ink"},
        {"type":"bind_variable","ids":["r"],"target":"effect_color:b","variable":"ink"}
        ]),
    );
    run(
        &s,
        json!([{"type":"set_effects","id":"r","effects":[shadow("b","#123456ff"),shadow("a","#abcdef12")]}]),
    );
    let d = &s.snapshot().document;
    assert_eq!(
        json!(d.nodes["r"].bindings),
        json!({"effect_color:b":"ink"})
    );
    stable(&s);
}
