use kyanbasu_core::*;
use serde_json::{Value, json};

fn send(s: &Session, commands: Value) -> DispatchOk {
    s.dispatch(Origin::Ui, serde_json::from_value(commands).unwrap(), None)
        .unwrap()
}
fn same(a: Point, b: Point) {
    assert!(
        (a.x - b.x).abs() < 1e-9 && (a.y - b.y).abs() < 1e-9,
        "{a:?} vs {b:?}"
    );
}

#[test]
fn reflected_coordinates_survive_reparent_group_ungroup_and_paste() {
    let s = Session::new();
    send(
        &s,
        json!([
            {"type":"create_node","id":"f","node":{"kind":"frame","x":12,"y":24,"width":500,"height":500,"rotation":33,"flip_y":true}},
            {"type":"create_node","id":"a","parent":"f","node":{"kind":"rectangle","x":35,"y":70,"width":92,"height":58,"rotation":-49,"flip_x":true}},
            {"type":"create_node","id":"b","node":{"kind":"rectangle","x":250,"y":185,"flip_y":true}}
        ]),
    );
    let corners = || s.node("a").unwrap().corners;
    let check = |expected: [Point; 4]| {
        for (a, b) in corners().into_iter().zip(expected) {
            same(a, b);
        }
    };
    let original = corners();
    for parent in [Value::Null, json!("f")] {
        send(
            &s,
            json!([{"type":"move_nodes","ids":["a"],"parent":parent,"preserve_world":true}]),
        );
        check(original);
    }
    send(&s, json!([{"type":"group_nodes","ids":["a","b"],"id":"g"}]));
    check(original);
    send(
        &s,
        json!([{"type":"update_node","id":"g","patch":{"flip_y":true,"rotation":21}}]),
    );
    let reflected = corners();
    send(&s, json!([{"type":"ungroup_nodes","ids":["g"]}]));
    check(reflected);
    let fragment = s.copy_nodes(&["a".into()]).unwrap();
    let paste = send(
        &s,
        json!([{"type":"paste_nodes","fragment":fragment,"parent":"f"}]),
    );
    let copy = s.node(&paste.created_ids[0]).unwrap();
    for (a, b) in copy.corners.into_iter().zip(reflected) {
        same(
            a,
            Point {
                x: b.x + 16.,
                y: b.y + 16.,
            },
        );
    }
}

#[test]
fn flip_local_axis_and_mirror_selection_centers_with_undo_and_gate() {
    let s = Session::new();
    send(
        &s,
        json!([
            {"type":"create_node","id":"a","node":{"kind":"rectangle","x":10,"y":30,"width":40,"height":20}},
            {"type":"create_node","id":"b","node":{"kind":"rectangle","x":90,"y":70,"width":40,"height":20}}
        ]),
    );
    let flip = || Command::FlipNodes {
        ids: vec!["a".into()],
        axis: Axis::Horizontal,
    };
    s.dispatch(Origin::Ui, vec![flip()], None).unwrap();
    assert!(s.node("a").unwrap().node.flip_x);
    same(s.node("a").unwrap().corners[0], Point { x: 50., y: 30. });
    send(
        &s,
        json!([{"type":"flip_nodes","axis":"vertical","ids":["a","b"]}]),
    );
    same(s.node("a").unwrap().corners[0], Point { x: 50., y: 90. });
    same(s.node("b").unwrap().corners[0], Point { x: 90., y: 50. });
    send(&s, json!([{"type":"undo"}]));
    same(s.node("a").unwrap().corners[0], Point { x: 50., y: 30. });
    let owner = AgentRef {
        id: "owner".into(),
        name: "test".into(),
        kind: AgentKind::External,
    };
    s.acquire(owner.clone()).unwrap();
    for origin in [
        Origin::Ui,
        Origin::Agent {
            client: "other".into(),
        },
    ] {
        assert!(matches!(
            s.dispatch(origin, vec![flip()], None).unwrap_err().kind,
            ErrorKind::AgentWorking { .. }
        ));
    }
    s.dispatch(Origin::Agent { client: owner.id }, vec![flip()], None)
        .unwrap();
    assert!(!s.node("a").unwrap().node.flip_x);
}

#[test]
fn mirrored_resize_preserves_anchor_and_quantizes_cursor() {
    use InputEvent::*;
    let s = Session::new();
    send(
        &s,
        json!([
            {"type":"create_node","id":"a","node":{"kind":"rectangle","x":150,"y":120,"width":100,"height":55,"rotation":16,"flip_x":true}},
            {"type":"set_selection","mode":"replace","ids":["a"]}
        ]),
    );
    let input = |event| {
        s.dispatch(Origin::Input, vec![Command::Input { event }], None)
            .unwrap();
    };
    let [p, _, anchor, _] = s.node("a").unwrap().corners;
    input(Hover { x: p.x, y: p.y });
    assert_eq!(
        s.editor_state().cursor,
        CursorKind::Resize(Handle::TopRight)
    );
    input(PointerDown {
        x: p.x,
        y: p.y,
        modifiers: Modifiers::default(),
        clicks: 1,
    });
    input(PointerUp {
        x: p.x + 20.,
        y: p.y - 10.,
    });
    assert!(s.node("a").unwrap().node.width > 100.);
    same(s.node("a").unwrap().corners[2], anchor);
    send(&s, json!([{"type":"undo"}]));
    same(s.node("a").unwrap().corners[0], p);
}
