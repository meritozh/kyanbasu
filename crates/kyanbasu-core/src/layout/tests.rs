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
    for (i, name) in ["m0-v1", "m1a-v2", "m1b-v3", "m1c-v4"].iter().enumerate() {
        let path = std::path::PathBuf::from(format!("tests/fixtures/{name}.kyan"));
        let file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(file["version"], i + 1);
        let s = Session::new();
        apply(&s, Command::Open { path });
        assert_eq!(s.snapshot().document.version, 5);
        let before = s.snapshot();
        apply(
            &s,
            Command::Save {
                path: Some(out.clone()),
            },
        );
        let saved: Value = serde_json::from_slice(&fs::read(&out).unwrap()).unwrap();
        assert_eq!(saved["version"], 5);
        if i == 3 {
            assert_eq!(saved["images"], file["images"]);
            assert_eq!(saved["images"].as_object().unwrap().len(), 2);
        }
        apply(&s, Command::Open { path: out.clone() });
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
fn centered_constrained_path_roundtrips_in_v5() {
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
