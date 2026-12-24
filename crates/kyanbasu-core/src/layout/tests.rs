use crate::*;
use serde_json::{Value, json};
use std::{fs, sync::Arc};

fn cmd(v: Value) -> Command {
    serde_json::from_value(v).unwrap()
}
fn create(id: &str, parent: Option<&str>, node: Value) -> Command {
    cmd(json!({"type":"create_node","id":id,"parent":parent,"node":node}))
}
fn patch(id: &str, p: Value) -> Command {
    cmd(json!({"type":"update_node","id":id,"patch":p}))
}
fn apply(s: &Session, c: Command) {
    s.dispatch(Origin::Ui, vec![c], None).unwrap();
}
fn node(s: &Session, id: &str) -> Arc<Node> {
    s.snapshot().document.nodes[id].clone()
}
fn stable(s: &Session) {
    let original = s.snapshot();
    let mut doc = (*original.document).clone();
    assert!(!doc.normalize(&Default::default(), &mut TextService::new()));
    for (id, n) in &doc.nodes {
        assert!(Arc::ptr_eq(n, &original.document.nodes[id]), "{id}");
    }
}
fn setup(frame: Value, children: Vec<(&str, Value)>) -> Session {
    let mut commands = vec![create("f", None, frame)];
    for (id, n) in children {
        commands.push(create(id, Some("f"), n));
    }
    let s = Session::with_initial_commands(commands).unwrap();
    stable(&s);
    s
}
#[test]
fn migrations() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("saved.kyan");
    for (i, name) in ["m0-v1", "m1a-v2", "m1b-v3", "m1c-v4", "m1d-v5", "m2a-v6", "m2b-v7", "m2c-v8"].iter().enumerate() {
        let path = std::path::PathBuf::from(format!("tests/fixtures/{name}.kyan"));
        let file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(file["version"], i + 1);
        let s = Session::new();
        apply(&s, Command::Open { path });
        assert_eq!(s.snapshot().document.version, 9);
        let before = s.snapshot();
        apply(
            &s,
            Command::Save {
                path: Some(out.clone()),
            },
        );
        let saved: Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
        assert_eq!(saved["version"], 9);
        if i == 5 {
            for (page, original) in before.document.pages.iter().zip(file["document"]["pages"].as_array().unwrap()) {
                assert_eq!(page.id, original["id"]);
                assert_eq!(json!(page.background), original["background"]);
                assert!(page.guides.is_empty());
            }
            let gradient = &before.document.nodes["gradient-box"];
            assert_eq!(gradient.effects.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(), ["legacy_shadow", "legacy_layer_blur"]);
            assert_eq!(gradient.shadow().unwrap().blur, 18.);
            assert_eq!(gradient.layer_blur().unwrap().radius, 4.);
            assert!(before.document.nodes.values().any(|n| n.effects.iter().any(|e| e.id == "legacy_bg_blur")));
            for n in before.document.nodes.values() {
                assert_eq!(n.blend_mode, if n.kind.accepts_child(&NodeKind::Rectangle) { BlendMode::PassThrough } else { BlendMode::Normal });
                assert!(!n.flip_x && !n.flip_y && n.constraints == Constraints::default());
                let wire = json!(n);
                for key in ["shadow", "layer_blur", "background_blur"] {
                    assert!(wire.get(key).is_none());
                }
            }
            assert_eq!(saved["document"]["retired"], file["document"]["retired"]);
        }
        assert_eq!(*before.document.variables, VariableStore::default());
        assert!(before.document.pages.iter().all(|p| p.mode_overrides.is_empty()));
        assert!(before.document.nodes.values().all(|n| n.mode_overrides.is_empty()
            && n.bindings.is_empty() && n.prop_bindings.is_empty() && n.slot_id.is_none()));
        if i == 7 {
            let rich = &before.document.nodes["rich"];
            let NodeKind::Text { content, spans, .. } = &rich.kind else { panic!() };
            assert!(content.contains("🎨🚀👨‍👩‍👧‍👦"));
            assert_eq!(spans.len(), 1);
            let original = file["document"]["pages"][0]["children"].as_array().unwrap()
                .iter().find(|n| n["id"] == "rich").unwrap();
            assert_eq!(json!(spans), original["spans"]);
            assert_eq!(json!(rich.export_presets), original["export_presets"]);
            assert_eq!(before.document.pages[1].background.as_deref(), Some("#123456ff"));
            assert!(matches!(&before.document.nodes["copy"].kind,
                NodeKind::Instance { overrides, prop_values, .. }
                    if !overrides.is_empty() && prop_values.is_empty()));
            assert_eq!(saved["document"]["retired"], file["document"]["retired"]);
        }
        if i >= 6 {
            let node = &before.document.nodes["gradient-box"];
            assert!(node.flip_x && node.flip_y);
            assert_eq!(node.blend_mode, BlendMode::Multiply);
            assert_eq!(node.effects.len(), 4);
            assert_eq!(before.document.pages[0].guides.len(), 1);
            assert_eq!(before.document.nodes["clip-frame"].layout_grids.len(), 1);
            assert_eq!(before.document.nodes["overflow-child"].constraints.horizontal, Constraint::Both);
        }
        if i == 3 || i >= 5 {
            assert_eq!(saved["images"], file["images"]);
            assert_eq!(saved["images"].as_object().unwrap().len(), 2);
        }
        apply(&s, Command::Open { path: out.clone() });
        for (id, original) in &before.document.nodes {
            assert_eq!(original, &s.snapshot().document.nodes[id], "{id}");
        }
        assert_eq!(s.snapshot().document, before.document);
        stable(&s);
    }
    fs::write(&out, r#"{"version":99}"#).unwrap();
    assert_eq!(
        Session::new()
            .dispatch(Origin::Ui, vec![Command::Open { path: out }], None)
            .unwrap_err()
            .kind,
        ErrorKind::Validation {
            path: "version".into()
        }
    );
}
#[test]
fn hug_rotated_hidden_absolute_and_history() {
    let s = setup(
        json!({"kind":"frame","layout":{"padding":[1,2,3,4],"gap":5},"layout_sizing":{"horizontal":"hug","vertical":"hug"}}),
        vec![
            (
                "a",
                json!({"kind":"rectangle","rotation":90,"width":30,"height":10}),
            ),
            (
                "b",
                json!({"kind":"rectangle","x":42,"layout_positioning":"absolute"}),
            ),
            ("c", json!({"kind":"rectangle","x":67,"visible":false})),
            ("d", json!({"kind":"rectangle","width":20,"height":15})),
        ],
    );
    let a = node(&s, "a");
    let f = node(&s, "f");
    assert!((a.x + 6.).abs() < 1e-8 && (a.y - 11.).abs() < 1e-8);
    assert!((f.width - 41.).abs() < 1e-8 && (f.height - 34.).abs() < 1e-8);
    assert_eq!((node(&s, "b").x, node(&s, "c").x), (42., 67.));
    assert!((node(&s, "d").x - 19.).abs() < 1e-8);
    for key in ["x", "y"] {
        let err = s
            .dispatch(Origin::Ui, vec![patch("a", json!({key:2}))], None)
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::Validation { path: key.into() });
        assert_eq!(err.message, "managed by auto layout");
    }
    apply(
        &s,
        patch(
            "f",
            json!({"width":100,"layout":{"primary_align":"space_between","counter_align":"end"}}),
        ),
    );
    assert_eq!(node(&s, "f").layout_sizing.horizontal, SizingMode::Fixed);
    assert_eq!((node(&s, "d").x, node(&s, "d").y), (80., 15.));
    apply(&s, Command::Undo);
    assert!(Arc::ptr_eq(&f, &node(&s, "f")));
    apply(&s, Command::Redo);
    assert_eq!(node(&s, "d").x, 80.);
    stable(&s);
}
#[test]
fn vertical_wrap() {
    let s = setup(
        json!({"kind":"frame","height":55,"layout":{"direction":"vertical","gap":5,"counter_gap":8,"wrap":true,"primary_align":"space_between"},"layout_sizing":{"horizontal":"hug"}}),
        ["a", "b", "c"]
            .map(|id| (id, json!({"kind":"ellipse","height":20,"width":10})))
            .to_vec(),
    );
    assert_eq!(
        (
            node(&s, "b").y,
            node(&s, "c").x,
            node(&s, "c").y,
            node(&s, "f").width
        ),
        (35., 18., 0., 28.)
    );
}
#[test]
fn bounded_fill_and_clear() {
    let s = setup(
        json!({"kind":"frame","width":200,"layout":{}}),
        vec![
            (
                "a",
                json!({"kind":"rectangle","max_width":20,"layout_sizing":{"horizontal":"fill"}}),
            ),
            (
                "b",
                json!({"kind":"rectangle","min_width":100,"layout_sizing":{"horizontal":"fill"}}),
            ),
            (
                "c",
                json!({"kind":"rectangle","layout_sizing":{"horizontal":"fill","vertical":"fill"},"max_height":45}),
            ),
        ],
    );
    assert_eq!(
        (
            node(&s, "a").width,
            node(&s, "b").width,
            node(&s, "c").width,
            node(&s, "c").height
        ),
        (20., 100., 80., 45.)
    );
    apply(&s, patch("a", json!({"max_width":null,"width":40})));
    assert_eq!(node(&s, "a").layout_sizing.horizontal, SizingMode::Fixed);
    assert_eq!(node(&s, "a").max_width, None);
    apply(&s, patch("f", json!({"layout":null})));
    assert!(node(&s, "f").layout().is_none());
    stable(&s);
}
#[test]
fn nested_text_reflows() {
    let s=Session::with_initial_commands(vec![
create("f",None,json!({"kind":"frame","width":90,"layout":{"direction":"vertical"},"layout_sizing":{"vertical":"hug"}})),
create("inner",Some("f"),json!({"kind":"frame","layout":{"padding":[5,5,5,5]},"layout_sizing":{"horizontal":"fill","vertical":"hug"}})),
create("t",Some("inner"),json!({"kind":"text","content":"one two three four five six seven eight nine ten","sizing":"auto_width","layout_sizing":{"horizontal":"fill","vertical":"hug"}}))]).unwrap();
    stable(&s);
    let t = node(&s, "t");
    assert_eq!(t.width, 80.);
    assert_eq!(s.node("t").unwrap().bounds.width, t.width);
    assert_eq!(node(&s, "f").height, t.height + 10.);
    apply(&s, patch("f", json!({"width":400})));
    assert!(node(&s, "t").height < t.height);
    stable(&s);
    apply(&s, patch("t", json!({"width":110,"height":30})));
    assert_eq!((node(&s, "t").width, node(&s, "t").height), (110., 30.));
    stable(&s);
}
#[test]
fn hug_uses_stored_fill_and_validates() {
    let s = setup(
        json!({"kind":"frame","layout":{},"layout_sizing":{"horizontal":"hug"}}),
        vec![(
            "a",
            json!({"kind":"rectangle","width":36,"layout_sizing":{"horizontal":"fill"}}),
        )],
    );
    assert_eq!(node(&s, "f").width, 36.);
    for (id, p, path) in [
        ("a", json!({"layout":{}}), "layout"),
        ("f", json!({"layout":{"gap":-2}}), "layout"),
        (
            "a",
            json!({"layout_sizing":{"vertical":"hug"}}),
            "layout_sizing",
        ),
        ("a", json!({"min_height":5,"max_height":4}), "max_height"),
        ("a", json!({"min_width":-1}), "min_width"),
    ] {
        assert_eq!(
            s.dispatch(Origin::Ui, vec![patch(id, p)], None)
                .unwrap_err()
                .kind,
            ErrorKind::Validation { path: path.into() }
        );
    }
}
#[test]
fn layout_exclusive_control() {
    let s = setup(json!({"kind":"frame"}), vec![]);
    s.acquire(AgentRef {
        id: "owner".into(),
        name: "owner".into(),
        kind: AgentKind::External,
    })
    .unwrap();
    let edit = || patch("f", json!({"layout":{"gap":8}}));
    for who in [
        Origin::Ui,
        Origin::Agent {
            client: "other".into(),
        },
    ] {
        assert!(matches!(
            s.dispatch(who, vec![edit()], None).unwrap_err().kind,
            ErrorKind::AgentWorking { .. }
        ));
    }
    s.dispatch(
        Origin::Agent {
            client: "owner".into(),
        },
        vec![edit()],
        None,
    )
    .unwrap();
    assert_eq!(node(&s, "f").layout().unwrap().gap, 8.);
}

#[test]
fn group_fit_preserves_allocated_width_and_path_intrinsics() {
    let s = setup(
        json!({"kind":"frame","layout":{"gap":5}}),
        vec![
            ("a", json!({"kind":"rectangle","width":10,"height":12})),
            ("p", json!({"kind":"path","path":"M0 0H20V12Z"})),
        ],
    );
    assert_eq!(node(&s, "p").width, 20.);
    apply(&s, cmd(json!({"type":"group_nodes","ids":["a"],"id":"g"})));
    apply(
        &s,
        patch("g", json!({"layout_sizing":{"horizontal":"fill"}})),
    );
    assert_eq!(node(&s, "g").width, 75.);
    assert_eq!(node(&s, "p").x, 80.);
    stable(&s);
}

#[test]
fn centered_constrained_path_roundtrips_in_v7() {
    let s = setup(
        json!({"kind":"frame","layout":{"primary_align":"center","counter_align":"center"}}),
        vec![(
            "p",
            json!({"kind":"path","path":"M0 0H40V10Z","max_width":30,"min_height":20}),
        )],
    );
    let p = node(&s, "p");
    assert_eq!((p.x, p.y, p.width, p.height), (35., 40., 30., 20.));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("layout.kyan");
    apply(
        &s,
        Command::Save {
            path: Some(path.clone()),
        },
    );
    let before = s.snapshot();
    apply(&s, Command::Open { path });
    assert_eq!(s.snapshot().document, before.document);
    stable(&s);
}

#[test]
fn constrained_text_scene_matches_layout() {
    for props in [
        json!({"layout_sizing":{"horizontal":"fill","vertical":"fill"}}),
        json!({"min_width":150,"min_height":80}),
        json!({"max_width":45,"max_height":12}),
    ] {
        let mut t =
            json!({"kind":"text","align":"center","sizing":"auto_width","content":"Hi there"});
        t.as_object_mut()
            .unwrap()
            .extend(props.as_object().unwrap().clone());
        let s = setup(
            json!({"kind":"frame","layout":{},"width":200,"height":100}),
            vec![("t", t)],
        );
        let t = s.node("t").unwrap();
        assert_eq!(
            (t.bounds.width, t.bounds.height),
            (t.node.width, t.node.height)
        );
    }
}

#[test]
fn constrained_lines_keep_their_box_and_origin() {
    for (path, axis, min) in [
        ("M0 0 L40 0", "vertical", "min_height"),
        ("M0 0 L0 40", "horizontal", "min_width"),
    ] {
        for fill in [false, true] {
            let mut line = json!({"kind":"path","path":path,"x":7,"y":9});
            if fill {
                line["layout_sizing"] = json!({(axis):"fill"});
            } else {
                line[min] = json!(20);
            }
            let s = Session::with_initial_commands(vec![
                create(
                    "f",
                    None,
                    json!({"kind":"frame","layout":{},"width":50,"height":50}),
                ),
                create("p", fill.then_some("f"), line),
            ])
            .unwrap();
            let p = node(&s, "p");
            assert_eq!(
                if axis == "vertical" {
                    p.height
                } else {
                    p.width
                },
                if fill { 50. } else { 20. }
            );
            stable(&s);
            apply(&s, patch("f", json!({"opacity":0.5})));
            let after = node(&s, "p");
            assert_eq!((p.x, p.y), (after.x, after.y));
            stable(&s);
        }
    }
}

#[test]
fn instance_reflow_preserves_surrounding_arcs() {
    let frame = |width: i32| json!({"kind":"frame","width":width,"layout":{"direction":"vertical"},"layout_sizing":{"vertical":"hug"}});
    let fill = json!({"horizontal":"fill","vertical":"hug"});
    let s = Session::with_initial_commands(vec![
        create("m", None, frame(100)),
        create("t", Some("m"), json!({"kind":"text","content":"one two three four five six","sizing":"auto_width","layout_sizing":fill})),
        cmd(json!({"type":"create_component","ids":["m"]})),
        create("outer", None, frame(400)),
        cmd(json!({"type":"create_instance","component":"m","parent":"outer","id":"i","x":0,"y":0})),
        patch("i", json!({"layout_sizing":fill})),
        create("sib", Some("outer"), json!({"kind":"rectangle"})),
        create("other", None, json!({"kind":"rectangle"})),
    ]).unwrap();
    assert!(node(&s, "i").height < node(&s, "m").height);
    stable(&s);
    let edit = s.dispatch(Origin::Ui, vec![patch("other", json!({"opacity":0.5}))], None).unwrap();
    assert_eq!(edit.changed_ids, ["other"]);
}

#[test]
fn taffy_wraps_rotated_bounds_and_reflows_bounded_fill() {
    let s = setup(
        json!({"kind":"frame","width":120,"layout_sizing":{"vertical":"hug"},
               "layout":{"wrap":true,"gap":5,"counter_gap":7,"primary_align":"space_between"}}),
        vec![
            ("r", json!({"kind":"rectangle","width":60,"height":20,"rotation":90})),
            ("t", json!({"kind":"text","sizing":"auto_width","content":"one two three four five six seven eight",
                        "layout_sizing":{"horizontal":"fill","vertical":"hug"},"min_width":50,"max_width":80})),
            ("next", json!({"kind":"ellipse","width":60,"height":10})),
        ],
    );
    let r = node(&s, "r");
    assert_eq!((r.x + r.width / 2., r.y + r.height / 2.), (10., 30.));
    let t = node(&s, "t");
    assert_eq!((t.x, t.width), (40., 80.));
    assert_eq!(node(&s, "next").y, t.height.max(60.) + 7.);
    apply(&s, patch("f", json!({"width":50})));
    let narrow = node(&s, "t");
    assert_eq!((narrow.y, narrow.width), (67., 50.));
    assert!(narrow.height > t.height);
    stable(&s);
}
