use InputEvent::*;
use kyanbasu_core::*;

fn send(s: &Session, event: InputEvent) -> DispatchOk {
    s.dispatch(Origin::Input, vec![Command::Input { event }], None)
        .unwrap()
}
fn key(s: &Session, key: &str, down: bool, shift: bool) {
    send(
        s,
        Key {
            key: key.into(),
            down,
            modifiers: Modifiers {
                shift,
                ..Default::default()
            },
        },
    );
}
fn down(s: &Session, x: f64, y: f64, shift: bool) {
    send(
        s,
        PointerDown {
            x,
            y,
            clicks: 1,
            modifiers: Modifiers {
                shift,
                ..Default::default()
            },
        },
    );
}
fn drag(s: &Session, x: f64, y: f64) {
    send(
        s,
        PointerMove {
            x,
            y,
            modifiers: Modifiers::default(),
        },
    );
}
fn up(s: &Session, x: f64, y: f64) -> DispatchOk {
    send(s, PointerUp { x, y })
}
fn draw(s: &Session, k: &str, x: f64, y: f64, w: f64, h: f64) -> NodeId {
    key(s, k, true, false);
    down(s, x, y, false);
    drag(s, x + w, y + h);
    assert!(s.snapshot().overlay.creation_preview.is_some());
    let id = up(s, x + w, y + h).created_ids.remove(0);
    assert!(s.snapshot().overlay.creation_preview.is_none());
    assert_eq!(s.editor_state().selection, std::slice::from_ref(&id));
    assert_eq!(s.editor_state().tool, Tool::Select);
    id
}
fn undo(s: &Session) {
    s.dispatch(Origin::Ui, vec![Command::Undo], None).unwrap();
}

#[test]
fn draw_move_threshold_cancel_and_history() {
    let s = Session::new();
    let id = draw(&s, "R", 110., 70., -100., -50.);
    let r = Rect {
        x: 10.,
        y: 20.,
        width: 100.,
        height: 50.,
    };
    assert_eq!(s.node(&id).unwrap().bounds, r);
    send(&s, Hover { x: 50., y: 50. });
    assert_eq!(
        s.snapshot().overlay.hover.map(|b| b.size),
        Some((r.width, r.height))
    );
    assert_eq!(s.editor_state().cursor, CursorKind::Move);
    down(&s, 50., 50., false);
    drag(&s, 51., 51.);
    assert_eq!(s.node(&id).unwrap().bounds, r);
    drag(&s, 52., 50.);
    assert_eq!(s.node(&id).unwrap().bounds.x, 12.);
    key(&s, "Escape", true, false);
    assert_eq!(s.node(&id).unwrap().bounds, r);
    up(&s, 70., 60.);
    down(&s, 50., 50., false);
    drag(&s, 65., 60.);
    drag(&s, 75., 80.);
    up(&s, 85., 95.);
    assert_eq!(
        s.node(&id).unwrap().bounds,
        Rect {
            x: 45.,
            y: 65.,
            ..r
        }
    );
    undo(&s);
    assert_eq!(s.node(&id).unwrap().bounds, r);
    undo(&s);
    assert!(s.node(&id).is_none());
    assert!(!s.history().can_undo);
}

#[test]
fn all_handles_lock_live_and_keep_the_opposite_anchor() {
    let s = Session::new();
    let id = draw(&s, "r", 10., 20., 100., 50.);
    let handles = s.snapshot().overlay.handles.clone();
    assert_eq!(handles.len(), 8);
    for (handle, p) in handles {
        send(&s, Hover { x: p.x, y: p.y });
        assert_eq!(s.editor_state().cursor, CursorKind::Resize(handle));
        down(&s, p.x, p.y, false);
        let x = p.x + (p.x - 60.) * 0.4;
        let y = p.y + (p.y - 45.) * 0.8;
        drag(&s, x, y);
        key(&s, "Shift", true, true);
        let b = s.node(&id).unwrap().bounds;
        assert_eq!(b.width, 2. * b.height);
        assert!(b.width > 100.);
        assert_eq!(b.x + (110. - p.x) * b.width / 100., 120. - p.x);
        assert_eq!(b.y + (70. - p.y) * b.height / 50., 90. - p.y);
        up(&s, x, y);
        assert_eq!(s.node(&id).unwrap().bounds, b);
        undo(&s);
        assert_eq!(s.node(&id).unwrap().bounds.width, 100.);
    }
}

#[test]
fn rotate_zone_snaps_and_undoes_as_one_gesture() {
    let s = Session::new();
    let id = draw(&s, "r", 10., 20., 100., 50.);
    send(&s, Hover { x: 6., y: 16. });
    assert_eq!(s.snapshot().overlay.rotate_zones.len(), 4);
    assert_eq!(s.editor_state().cursor, CursorKind::Rotate);
    down(&s, 6., 16., false);
    drag(&s, 95., -5.);
    key(&s, "Shift", true, true);
    up(&s, 95., -5.);
    assert_eq!(s.node(&id).unwrap().node.rotation, 90.);
    assert_eq!(s.history().undo_label.as_deref(), Some("Rotate"));
    undo(&s);
    assert_eq!(s.node(&id).unwrap().node.rotation, 0.);
}

#[test]
fn rotated_resize_keeps_the_opposite_corner_fixed() {
    let s = Session::new();
    let id = draw(&s, "r", 10., 20., 100., 50.);
    s.dispatch(Origin::Ui, vec![Command::UpdateNode { ignore_constraints: false, id: id.clone(), patch: NodePatch { rotation: Some(30.), ..Default::default() } }], None).unwrap();
    let before = s.node(&id).unwrap().corners[2];
    let corner = s.snapshot().overlay.handles.iter().find(|(h, _)| *h == Handle::TopLeft).unwrap().1;
    down(&s, corner.x, corner.y, false);
    drag(&s, corner.x - 20., corner.y - 10.);
    up(&s, corner.x - 20., corner.y - 10.);
    let after = s.node(&id).unwrap().corners[2];
    assert!((before.x - after.x).abs() < 1e-6);
    assert!((before.y - after.y).abs() < 1e-6);
}

#[test]
fn clipped_child_hits_through_and_selection_shortcuts() {
    let s = Session::new();
    let behind = draw(&s, "r", 120., 0., 100., 100.);
    let frame = draw(&s, "f", 0., 0., 100., 100.);
    let child = draw(&s, "o", 50., 10., 140., 80.);
    assert_eq!(s.node(&child).unwrap().node.parent.as_ref(), Some(&frame));
    down(&s, 150., 50., false);
    up(&s, 150., 50.);
    assert_eq!(s.editor_state().selection, std::slice::from_ref(&behind));
    down(&s, 80., 50., true);
    up(&s, 80., 50.);
    assert_eq!(s.editor_state().selection, [behind.clone(), child.clone()]);
    key(&s, "ArrowRight", true, true);
    key(&s, "ArrowUp", true, false);
    assert_eq!(s.node(&child).unwrap().bounds.x, 60.);
    assert_eq!(s.node(&behind).unwrap().bounds.y, -1.);
    down(&s, 80., 50., true);
    up(&s, 80., 50.);
    key(&s, "Backspace", true, false);
    assert!(s.node(&behind).is_none());
    assert!(s.node(&child).is_some());
    key(&s, "t", true, false);
    down(&s, 20., 30., false);
    up(&s, 20., 30.);
    assert!(matches!(&s.inspector()[0].node.kind,NodeKind::Text {content,..} if content.is_empty()));
    down(&s, 500., 500., false);
    up(&s, 500., 500.);
    assert!(s.editor_state().selection.is_empty());
}

#[test]
fn hand_space_wheel_and_anchored_zoom() {
    let s = Session::new();
    key(&s, "h", true, false);
    down(&s, 0., 0., false);
    drag(&s, 20., 30.);
    send(&s, PointerCancel);
    assert_eq!(s.snapshot().camera, Camera::default());
    key(&s, "v", true, false);
    key(&s, " ", true, false);
    down(&s, 20., 30., false);
    assert_eq!(s.editor_state().cursor, CursorKind::Grabbing);
    up(&s, 50., 80.);
    key(&s, " ", false, false);
    assert_eq!(s.editor_state().cursor, CursorKind::Default);
    let p = Point { x: 120., y: 70. };
    let wheel = |ctrl, meta| Wheel {
        x: p.x,
        y: p.y,
        dx: 10.,
        dy: -20.,
        mode: WheelMode::Points,
        modifiers: Modifiers {
            ctrl,
            meta,
            ..Default::default()
        },
    };
    send(&s, wheel(false, false));
    assert_eq!(s.snapshot().camera, Camera::new(20., 70., 1.));
    let world = s.snapshot().camera.view_to_world(p);
    for event in [
        wheel(true, false),
        wheel(false, true),
        Pinch {
            x: p.x,
            y: p.y,
            delta: 0.5,
            phase: Phase::Update,
        },
    ] {
        let z = s.snapshot().camera.zoom;
        send(&s, event);
        let c = s.snapshot().camera;
        assert!(c.zoom > z);
        let q = c.view_to_world(p);
        assert!((q.x - world.x).hypot(q.y - world.y) < 1e-9);
    }
    assert!(!s.history().can_undo);
}

fn acquire(s: &Session) {
    s.acquire(AgentRef {
        id: "mcp-1".into(),
        name: "test".into(),
        kind: AgentKind::External,
    })
    .unwrap();
}

#[test]
fn held_keys_do_not_transfer_between_controllers() {
    let s = Session::new();
    key(&s, " ", true, true);
    assert!(s.editor_state().input.space);
    acquire(&s);
    assert_eq!(s.editor_state().input, InputState::default());
    s.dispatch(
        agent(),
        vec![Command::Input {
            event: Key {
                key: " ".into(),
                down: true,
                modifiers: Modifiers::default(),
            },
        }],
        None,
    )
    .unwrap();
    assert!(s.editor_state().input.space);
    s.revoke();
    assert_eq!(s.editor_state().cursor, CursorKind::Default);
    draw(&s, "r", 0., 0., 40., 40.);
}

#[test]
fn viewer_can_hover_and_move_the_camera_but_keys_are_ignored() {
    let s = Session::new();
    let id = draw(&s, "r", 0., 0., 100., 100.);
    acquire(&s);
    s.dispatch(
        agent(),
        vec![Command::BeginGesture {
            label: "Edit".into(),
        }],
        None,
    )
    .unwrap();
    let before = s.editor_state();
    key(&s, "r", true, false);
    key(&s, " ", true, true);
    key(&s, "delete", true, false);
    assert_eq!(s.editor_state(), before);
    assert!(s.node(&id).is_some());
    send(&s, Hover { x: 50., y: 50. });
    assert_eq!(s.editor_state().hover, Some(id));
    send(
        &s,
        Wheel {
            x: 0.,
            y: 0.,
            dx: 5.,
            dy: 0.,
            mode: WheelMode::Points,
            modifiers: Modifiers::default(),
        },
    );
    assert_eq!(s.snapshot().camera.x, -5.);
    send(
        &s,
        Pinch {
            x: 0.,
            y: 0.,
            delta: 0.5,
            phase: Phase::Update,
        },
    );
    assert!(s.snapshot().camera.zoom > 1.);
    assert_eq!(s.editor_state().input, before.input);
}

#[test]
fn viewer_press_selects_without_driving_or_cancelling_the_agent_drag() {
    let s = Session::new();
    let a = draw(&s, "r", 0., 0., 100., 100.);
    let b = draw(&s, "r", 200., 0., 100., 100.);
    acquire(&s);
    down(&s, 50., 50., false);
    assert_eq!(s.editor_state().selection, [a.clone()]);
    assert!(s.editor_state().gesture.is_none());
    s.dispatch(agent(), vec![press(50.), motion(70.)], None)
        .unwrap();
    let before = s.editor_state();
    assert_eq!(before.cursor, CursorKind::Default);
    down(&s, 250., 50., true);
    assert_eq!(s.editor_state().selection, [a.clone(), b.clone()]);
    down(&s, 50., 50., true);
    assert_eq!(s.editor_state().selection, [b.clone()]);
    drag(&s, 250., 50.);
    assert_eq!(s.editor_state().hover, Some(b.clone()));
    up(&s, 270., 80.);
    send(&s, PointerCancel);
    let after = s.editor_state();
    assert_eq!(after.hover, None);
    assert_eq!(after.input, before.input);
    assert_eq!(after.gesture, before.gesture);
    assert_eq!(s.node(&a).unwrap().bounds.x, 20.);
    s.dispatch(
        agent(),
        vec![Command::Input {
            event: PointerUp { x: 90., y: 50. },
        }],
        None,
    )
    .unwrap();
    assert_eq!(s.node(&a).unwrap().bounds.x, 40.);
    assert_eq!(s.node(&b).unwrap().bounds.x, 200.);
    assert!(s.editor_state().gesture.is_none());
}

#[test]
fn agent_without_control_cannot_drive_a_drag_preview() {
    let s = Session::new();
    key(&s, "r", true, false);
    down(&s, 10., 10., false);
    drag(&s, 50., 50.);
    let preview = s.snapshot().overlay.creation_preview;
    for cmd in [motion(300.), Command::SetHover { id: None }, Command::Undo] {
        let err = s.dispatch(agent(), vec![cmd], None).unwrap_err();
        assert_eq!(err.kind, ErrorKind::NotInControl);
    }
    assert_eq!(s.snapshot().overlay.creation_preview, preview);
    send(&s, PointerCancel);
}

#[test]
fn batched_agent_input_uses_the_draft_and_rolls_back_atomically() {
    let s = Session::new();
    acquire(&s);
    let before = s.editor_state();
    let agent = agent();
    let input = |event| Command::Input { event };
    let mut batch = vec![
        Command::CreateNode {
            page: None,
            id: Some("a".into()),
            parent: None,
            index: None,
            node: NodeInit::default(),
        },
        input(PointerDown {
            x: 50.,
            y: 50.,
            clicks: 1,
            modifiers: Modifiers::default(),
        }),
        input(PointerMove {
            x: 55.,
            y: 55.,
            modifiers: Modifiers::default(),
        }),
        Command::DeleteNodes {
            ids: vec!["a".into()],
        },
        input(PointerUp { x: 70., y: 75. }),
    ];
    let e = s.dispatch(agent.clone(), batch.clone(), None).unwrap_err();
    assert_eq!((e.index, e.kind), (4, ErrorKind::NotFound));
    assert_eq!(s.snapshot().seq, 1);
    assert_eq!(s.editor_state(), before);
    batch.remove(3);
    s.dispatch(agent.clone(), batch, None).unwrap();
    assert_eq!(s.node("a").unwrap().bounds.x, 20.);
    assert_eq!(s.history().undo_origin, Some(agent));
    s.release("mcp-1").unwrap();
    undo(&s);
    assert_eq!(s.node("a").unwrap().bounds.x, 0.);
}

#[test]
fn zoomed_drag_is_in_view_points_and_blocks_unrelated_edits() {
    let s = Session::new();
    let id = draw(&s, "r", 10., 20., 100., 50.);
    s.dispatch(
        Origin::Ui,
        vec![Command::SetCamera {
            x: 10.,
            y: 5.,
            zoom: 4.,
        }],
        None,
    )
    .unwrap();
    down(&s, 210., 205., false);
    drag(&s, 212., 205.);
    assert_eq!(s.node(&id).unwrap().bounds.x, 10.5);
    let err = s
        .dispatch(
            Origin::Ui,
            vec![Command::DeleteNodes {
                ids: vec![id.clone()],
            }],
            None,
        )
        .unwrap_err();
    assert!(matches!(err.kind, ErrorKind::Busy { .. }));
    send(&s, PointerCancel);
    assert_eq!(s.node(&id).unwrap().bounds.x, 10.);
    assert!(s.editor_state().gesture.is_none());
}

fn agent() -> Origin {
    Origin::Agent {
        client: "mcp-1".into(),
    }
}
fn press(x: f64) -> Command {
    Command::Input {
        event: PointerDown {
            x,
            y: 50.,
            clicks: 1,
            modifiers: Modifiers::default(),
        },
    }
}
fn motion(x: f64) -> Command {
    Command::Input {
        event: PointerMove {
            x,
            y: 50.,
            modifiers: Modifiers::default(),
        },
    }
}
fn escape() -> Command {
    Command::Input {
        event: Key {
            key: "Escape".into(),
            down: true,
            modifiers: Modifiers::default(),
        },
    }
}

#[test]
fn stop_cancels_agent_drag_and_rejects_late_input() {
    let s = Session::new();
    let id = draw(&s, "r", 0., 0., 100., 100.);
    acquire(&s);
    s.dispatch(agent(), vec![press(50.), motion(200.)], None)
        .unwrap();
    assert_eq!(s.node(&id).unwrap().bounds.x, 150.);
    let before = s.snapshot();
    s.dispatch(
        Origin::Input,
        vec![
            escape(),
            Command::Input {
                event: PointerCancel,
            },
            press(50.),
            motion(60.),
        ],
        None,
    )
    .unwrap();
    up(&s, 70., 50.);
    assert_eq!(s.editor_state().input, before.state.input);
    assert_eq!(s.node(&id).unwrap().bounds.x, 150.);
    for origin in [Origin::Input, Origin::Ui] {
        assert!(matches!(
            s.dispatch(origin, vec![Command::CancelGesture], None)
                .unwrap_err()
                .kind,
            ErrorKind::AgentWorking { .. }
        ));
    }
    let seq = s.snapshot().seq;
    assert_eq!(s.revoke().unwrap().id, "mcp-1");
    assert_eq!(s.editor_state().control, Controller::User);
    assert!(s.editor_state().gesture.is_none());
    assert_eq!(s.node(&id).unwrap().bounds.x, 0.);
    let changes = s.changes_since(seq);
    assert_eq!(changes.seq, seq + 1);
    assert_eq!(changes.changes[0].origin, Origin::Ui);
    assert_eq!(changes.changes[0].label, "Stopped by user");
    down(&s, 50., 50., false);
    for cmd in [
        motion(70.),
        Command::Input {
            event: PointerUp { x: 90., y: 50. },
        },
        Command::CommitGesture,
    ] {
        let err = s
            .dispatch(agent(), vec![cmd], Some(before.rev))
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::StoppedByUser);
    }
    up(&s, 70., 50.);
    assert_eq!(s.node(&id).unwrap().bounds.x, 20.);
    undo(&s);
    undo(&s);
    assert!(s.node(&id).is_none());
}

#[test]
fn stop_rolls_back_agent_gestures_and_escape_rolls_back_inspector_gestures() {
    for owner in [agent(), Origin::Ui] {
        let s = Session::new();
        if owner == agent() {
            acquire(&s);
        }
        let before = s.doc_meta();
        s.dispatch(
            owner.clone(),
            vec![
                Command::BeginGesture {
                    label: "Scrub".into(),
                },
                Command::SetDocumentName {
                    name: "Preview".into(),
                },
            ],
            None,
        )
        .unwrap();
        if owner == agent() {
            let other = Origin::Agent {
                client: "other".into(),
            };
            assert!(matches!(
                s.dispatch(other, vec![escape()], None).unwrap_err().kind,
                ErrorKind::AgentWorking { .. }
            ));
            s.revoke().unwrap();
        } else {
            s.dispatch(Origin::Input, vec![escape()], None).unwrap();
        }
        assert!(s.editor_state().gesture.is_none());
        assert_eq!(s.doc_meta(), before);
        assert!(!s.history().can_undo);
    }
}

#[test]
fn lost_pointer_up_restarts_on_the_restored_scene() {
    for origin in [Origin::Input, agent()] {
        let s = Session::new();
        let id = draw(&s, "r", 0., 0., 100., 100.);
        if origin == agent() {
            acquire(&s);
        }
        s.dispatch(origin.clone(), vec![press(50.), motion(200.)], None)
            .unwrap();
        s.dispatch(
            origin,
            vec![
                press(50.),
                Command::Input {
                    event: PointerUp { x: 60., y: 50. },
                },
            ],
            None,
        )
        .unwrap();
        assert_eq!(s.node(&id).unwrap().bounds.x, 10.);
        assert!(s.editor_state().gesture.is_none());
        s.release("mcp-1").unwrap();
        undo(&s);
        assert_eq!(s.node(&id).unwrap().bounds.x, 0.);
    }
}

#[test]
fn marquee_selects_without_undo_and_cancel_restores_press_selection() {
    let s = Session::with_initial_commands(vec![
        Command::CreateNode { page: None, id: Some("left".into()), parent: None, index: None, node: NodeInit { x: 10., y: 10., width: 20., height: 20., ..Default::default() } },
        Command::CreateNode { page: None, id: Some("right".into()), parent: None, index: None, node: NodeInit { x: 100., y: 100., width: 20., height: 20., ..Default::default() } },
    ]).unwrap();
    send(&s, PointerDown { x: 0., y: 0., clicks: 1, modifiers: Modifiers::default() });
    assert_eq!(s.editor_state().gesture.as_ref().unwrap().label, "Select");
    let busy = s.acquire(AgentRef { id: "marquee-agent".into(), name: "agent".into(), kind: AgentKind::External });
    assert!(matches!(busy.unwrap_err().kind, ErrorKind::Busy { .. }));
    send(&s, PointerMove { x: 50., y: 50., modifiers: Modifiers::default() });
    assert_eq!(s.editor_state().selection, vec!["left"]);
    assert!(s.snapshot().overlay.marquee.is_some());
    send(&s, PointerCancel);
    assert!(s.editor_state().selection.is_empty());
    assert!(!s.history().can_undo);
}

#[test]
fn cmd_a_selects_visible_unlocked_siblings_and_alt_aligns() {
    let s = Session::with_initial_commands(vec![
        Command::CreateNode { page: None, id: Some("a".into()), parent: None, index: None, node: NodeInit { x: 10., ..Default::default() } },
        Command::CreateNode { page: None, id: Some("b".into()), parent: None, index: None, node: NodeInit { x: 100., ..Default::default() } },
    ]).unwrap();
    send(&s, Key { key: "a".into(), down: true, modifiers: Modifiers { meta: true, ..Default::default() } });
    assert_eq!(s.editor_state().selection, vec!["a", "b"]);
    send(&s, Key { key: "a".into(), down: true, modifiers: Modifiers { alt: true, ..Default::default() } });
    assert_eq!(s.node("a").unwrap().bounds.x, s.node("b").unwrap().bounds.x);
}

#[test]
fn revoking_an_agent_pan_restores_the_camera() {
    let s = Session::new();
    key(&s, "h", true, false);
    acquire(&s);
    s.dispatch(agent(), vec![press(50.), motion(200.)], None)
        .unwrap();
    assert_eq!(s.snapshot().camera.x, 150.);
    s.revoke().unwrap();
    assert_eq!(s.snapshot().camera, Camera::default());
}

#[test]
fn mixed_locked_selection_allows_click_and_moves_only_unlocked_targets() {
    let s = Session::new();
    let setup = serde_json::from_value(serde_json::json!([
        {"type":"create_node","id":"a","node":{"kind":"rectangle","width":100,"height":100}},
        {"type":"create_node","id":"b","node":{"kind":"rectangle","x":120}},
        {"type":"create_node","id":"frame","node":{"kind":"frame","x":240}},
        {"type":"create_node","id":"child","parent":"frame","node":{"kind":"rectangle"}},
        {"type":"update_node","id":"frame","patch":{"locked":true}},
        {"type":"create_node","id":"locked","node":{"kind":"rectangle","x":360,"locked":true}}
    ]))
    .unwrap();
    s.dispatch(Origin::Ui, setup, None).unwrap();
    let select = || {
        s.dispatch(
            Origin::Ui,
            vec![Command::SetSelection {
                ids: ["locked", "child", "a", "b"].map(String::from).into(),
                mode: SelectionMode::Replace,
            }],
            None,
        )
        .unwrap();
    };
    select();
    down(&s, 50., 50., false);
    up(&s, 50., 50.);
    assert_eq!(s.editor_state().selection, ["a"]);
    select();
    down(&s, 50., 50., false);
    drag(&s, 60., 50.);
    up(&s, 60., 50.);
    assert_eq!(s.node("a").unwrap().bounds.x, 10.);
    assert_eq!(s.node("b").unwrap().bounds.x, 130.);
    assert_eq!(s.node("locked").unwrap().bounds.x, 360.);
    assert_eq!(s.node("child").unwrap().bounds.x, 240.);
    undo(&s);
    assert_eq!(s.node("a").unwrap().bounds.x, 0.);
    assert_eq!(s.node("b").unwrap().bounds.x, 120.);
}

#[test]
fn pinch_and_modified_wheel_mark_zoom_activity_until_pinch_end() {
    let s = Session::new();
    send(
        &s,
        Pinch {
            x: 0.,
            y: 0.,
            delta: 0.2,
            phase: Phase::Start,
        },
    );
    assert!(s.snapshot().state.zoom_activity.is_some());
    send(
        &s,
        Pinch {
            x: 0.,
            y: 0.,
            delta: 0.1,
            phase: Phase::Update,
        },
    );
    assert!(s.snapshot().state.zoom_activity.is_some());
    send(
        &s,
        Pinch {
            x: 0.,
            y: 0.,
            delta: 0.,
            phase: Phase::End,
        },
    );
    assert!(s.snapshot().state.zoom_activity.is_none());
    send(
        &s,
        Wheel {
            x: 0.,
            y: 0.,
            dx: 0.,
            dy: -1.,
            mode: WheelMode::Points,
            modifiers: Modifiers {
                meta: true,
                ..Default::default()
            },
        },
    );
    assert!(s.snapshot().state.zoom_activity.is_some());
}

fn scene_with(commands: serde_json::Value) -> Session {
    Session::with_initial_commands(serde_json::from_value(commands).unwrap()).unwrap()
}

fn grouped_pair() -> Session {
    scene_with(serde_json::json!([
        {"type":"create_node","id":"a","node":{"kind":"rectangle","width":40,"height":40}},
        {"type":"create_node","id":"b","node":{"kind":"rectangle","x":60,"width":40,"height":40}},
        {"type":"group_nodes","id":"g","ids":["a","b"]}
    ]))
}

#[test]
fn group_promotion_entered_siblings_handles_and_single_undo() {
    let s = grouped_pair();
    down(&s, 20., 20., false);
    assert_eq!(s.editor_state().selection, ["g"]);
    assert_eq!(s.editor_state().gesture.unwrap().label, "Move");
    up(&s, 20., 20.);
    send(&s, PointerDown { x: 20., y: 20., clicks: 2, modifiers: Modifiers::default() });
    up(&s, 20., 20.);
    assert_eq!(s.editor_state().selection, ["a"]);
    let sibling = s.node("a").unwrap().corners;
    down(&s, 80., 20., false);
    assert_eq!(s.editor_state().selection, ["b"]);
    drag(&s, 120., 20.);
    up(&s, 120., 20.);
    assert_eq!(s.node("g").unwrap().bounds.width, 140.);
    assert_eq!(s.node("a").unwrap().corners, sibling);
    down(&s, 140., 40., false);
    assert_eq!(s.editor_state().selection, ["b"]);
    assert_eq!(s.editor_state().gesture.unwrap().label, "Resize");
    send(&s, PointerCancel);
    undo(&s);
    assert_eq!(s.node("g").unwrap().bounds.width, 100.);
    assert_eq!(s.node("b").unwrap().bounds.x, 60.);
    assert!(!s.history().can_undo);

    let s = grouped_pair();
    send(
        &s,
        PointerDown {
            x: 20.,
            y: 20.,
            clicks: 1,
            modifiers: Modifiers { meta: true, ..Default::default() },
        },
    );
    up(&s, 20., 20.);
    assert_eq!(s.editor_state().selection, ["a"]);
}

#[test]
fn group_resize_uses_frozen_leaf_geometry() {
    let s = grouped_pair();
    down(&s, 20., 20., false);
    up(&s, 20., 20.);
    down(&s, 0., 0., false);
    drag(&s, -50., -20.);
    drag(&s, -100., -40.);
    assert_eq!(s.node("a").unwrap().bounds.x, -100.);
    assert_eq!(s.node("b").unwrap().bounds.x, 20.);
    up(&s, -100., -40.);
    assert_eq!(s.node("a").unwrap().bounds.width, 80.);
    assert_eq!(s.node("g").unwrap().bounds.width, 200.);
}

#[test]
fn frame_handles_preserve_child_local_geometry_and_world_input() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","width":100,"height":100}},
        {"type":"create_node","id":"c","parent":"f","node":{"kind":"rectangle","x":10,"y":10,"width":20,"height":20}},
        {"type":"set_selection","ids":["f"],"mode":"replace"}
    ]));
    down(&s, 0., 0., false);
    up(&s, -50., -50.);
    assert_eq!(s.node("c").unwrap().node.width, 20.);
    assert_eq!(s.node("c").unwrap().node.x, 10.);
    undo(&s);
    down(&s, -6., -6., false);
    up(&s, 106., -6.);
    assert_eq!(s.node("c").unwrap().node.rotation, 0.);
    assert_eq!(s.node("c").unwrap().world_rotation, 90.);
    down(&s, 80., 20., false);
    up(&s, 90., 20.);
    key(&s, "ArrowRight", true, false);
    let c = s.node("c").unwrap();
    assert!((c.bounds.x - 81.).abs() < 1e-6);
    assert!((c.bounds.y - 10.).abs() < 1e-6);
    let id = draw(&s, "r", 30., 40., 20., 10.);
    let drawn = s.node(&id).unwrap();
    assert_eq!(drawn.node.parent.as_deref(), Some("f"));
    assert!((drawn.corners[0].x - 30.).abs() < 1e-6);
    assert!((drawn.corners[0].y - 40.).abs() < 1e-6);
}

#[test]
fn marquee_uses_obb_document_order_direct_children_and_groups_as_units() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"diamond","node":{"kind":"rectangle","x":50,"y":50,"width":100,"height":100,"rotation":45}},
        {"type":"create_node","id":"frame","node":{"kind":"frame","x":200,"width":200,"height":200}},
        {"type":"create_node","id":"nested","parent":"frame","node":{"kind":"frame","width":100,"height":100}},
        {"type":"create_node","id":"child","parent":"nested","node":{"kind":"rectangle","width":20,"height":20}}
    ]));
    down(&s, 0., 0., false);
    up(&s, 40., 40.);
    assert!(s.editor_state().selection.is_empty());
    down(&s, 0., 0., false);
    up(&s, 150., 150.);
    assert_eq!(s.editor_state().selection, ["diamond"]);
    down(&s, 190., -10., true);
    drag(&s, 230., 30.);
    assert_eq!(s.editor_state().selection, ["diamond", "nested"]);
    key(&s, "Escape", true, false);
    assert_eq!(s.editor_state().selection, ["diamond"]);
    down(&s, 190., -10., false);
    drag(&s, 230., 30.);
    down(&s, -10., -10., false);
    up(&s, 410., 210.);
    assert_eq!(s.editor_state().selection, ["diamond", "frame"]);
    assert!(!s.history().can_undo);
    let s = grouped_pair();
    down(&s, -10., -10., false);
    up(&s, 10., 10.);
    assert_eq!(s.editor_state().selection, ["g"]);
}

#[test]
fn rotated_rounded_clip_rejects_child_corner() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","width":100,"height":100,"rotation":45,"clip_content":true,"corner_radius":[100,100,100,100]}},
        {"type":"create_node","id":"c","parent":"f","node":{"kind":"rectangle","width":100,"height":100}}
    ]));
    let hit = |y| s.snapshot().hit_test(Point { x: 50., y }, Space::World).map(|h| h.id);
    assert_ne!(hit(-15.).as_deref(), Some("c"));
    assert_eq!(hit(50.).as_deref(), Some("c"));
}

#[test]
fn modified_shortcuts_ignore_unlisted_keys_and_insufficient_selection() {
    let s = grouped_pair();
    let cmd = Modifiers { meta: true, ..Default::default() };
    let alt = Modifiers { alt: true, ..Default::default() };
    let press = |key: &str, modifiers| send(&s, Key { key: key.into(), down: true, modifiers });
    press("a", alt);
    press("a", cmd);
    press("h", Modifiers { shift: true, ..alt });
    press("Backspace", cmd);
    press("r", cmd);
    press("f", alt);
    assert_eq!(s.editor_state().tool, Tool::Select);
    assert_eq!(s.editor_state().selection, ["g"]);
    assert!(!s.history().can_undo);
}

#[test]
fn dragging_a_selected_group_moves_the_whole_selection() {
    for multi in [false, true] {
        let s = grouped_pair();
        down(&s, 20., 20., false);
        up(&s, 20., 20.);
        if multi {
            s.dispatch(Origin::Ui, serde_json::from_value(serde_json::json!([
                {"type":"create_node","id":"x","node":{"kind":"rectangle","x":200}},
                {"type":"set_selection","ids":["g","x"]}
            ])).unwrap(), None).unwrap();
        }
        let selected = s.editor_state().selection;
        down(&s, 20., 20., false);
        drag(&s, 60., 20.);
        up(&s, 60., 20.);
        assert_eq!(s.editor_state().selection, selected);
        assert_eq!(s.node("a").unwrap().bounds.x, 40.);
        assert_eq!(s.node("b").unwrap().bounds.x, 100.);
        if multi {
            assert_eq!(s.node("x").unwrap().bounds.x, 240.);
        }
    }
}

#[test]
fn double_click_enters_only_one_nested_group() {
    let s = grouped_pair();
    s.dispatch(Origin::Ui, vec![Command::GroupNodes {
        ids: vec!["g".into()], id: Some("outer".into()), name: None,
    }], None).unwrap();
    down(&s, 20., 20., false);
    up(&s, 20., 20.);
    assert_eq!(s.editor_state().selection, ["outer"]);
    send(&s, PointerDown { x: 20., y: 20., clicks: 2, modifiers: Modifiers::default() });
    up(&s, 20., 20.);
    assert_eq!(s.editor_state().selection, ["g"]);
}

#[test]
fn multi_resize_scales_each_path_in_local_space() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"a","node":{"kind":"path","path":"M0 0h40v40z"}},
        {"type":"create_node","id":"b","node":{"kind":"path","x":60,"path":"M0 0h40v40z"}},
        {"type":"set_selection","ids":["a","b"],"mode":"replace"}
    ]));
    down(&s, 0., 0., false);
    drag(&s, -50., -20.);
    up(&s, -100., -40.);
    for id in ["a", "b"] {
        let n = s.node(id).unwrap().node;
        assert_eq!((n.width, n.height), (80., 80.));
        assert!(matches!(&n.kind, NodeKind::Path { path, .. } if path == "M0,0 L80,0 L80,80 Z"));
    }
    undo(&s);
    assert_eq!(s.node("a").unwrap().node.width, 40.);
}

fn place(s: &Session, x: f64, y: f64) {
    down(s, x, y, false);
    up(s, x, y);
}

fn svg(s: &Session, id: &str) -> String {
    let n = s.node(id).unwrap();
    let NodeKind::Path { path, .. } = &n.node.kind else { panic!() };
    path.clone()
}

#[test]
fn canvas_refocus_between_pen_clicks_keeps_placed_anchors() {
    let s = Session::new();
    key(&s, "p", true, false);
    place(&s, 20., 20.);
    send(&s, PointerCancel);
    place(&s, 80., 20.);
    assert_eq!(s.snapshot().overlay.anchors.len(), 2);
}

#[test]
fn pen_anchor_history_preview_close_and_finish() {
    let s = Session::new();
    key(&s, "P", true, false);
    place(&s, 20., 20.);
    assert_eq!(s.history().undo_label.as_deref(), Some("Add point"));
    assert_eq!(s.snapshot().overlay.anchors.len(), 1);
    undo(&s);
    assert!(s.snapshot().overlay.anchors.is_empty());
    assert!(!s.history().can_undo);
    s.dispatch(Origin::Ui, vec![Command::Redo], None).unwrap();
    drag(&s, 80., 20.);
    assert!(!s.snapshot().overlay.stems.is_empty());
    place(&s, 80., 20.);
    let id = s.editor_state().selection[0].clone();
    assert!(svg(&s, &id).contains('L'));
    undo(&s);
    assert!(s.node(&id).is_none());
    place(&s, 80., 20.);
    let id = s.editor_state().selection[0].clone();
    place(&s, 80., 90.);
    assert_eq!(s.snapshot().overlay.anchors.len(), 3);
    undo(&s);
    assert_eq!(s.snapshot().overlay.anchors.len(), 2);
    place(&s, 90., 90.);
    place(&s, 21., 20.);
    assert!(svg(&s, &id).ends_with('Z'));
    assert_eq!(s.editor_state().tool, Tool::Select);
    undo(&s);
    assert!(!svg(&s, &id).ends_with('Z'));
    for k in ["Enter", "Escape"] {
        key(&s, "p", true, false);
        place(&s, 120., 20.);
        place(&s, 200., 20.);
        key(&s, k, true, false);
        assert_eq!(s.editor_state().tool, Tool::Select);
        assert!(s.snapshot().overlay.anchors.is_empty());
        assert!(!svg(&s, &s.editor_state().selection[0]).ends_with('Z'));
    }
}

#[test]
fn pen_symmetric_alt_and_unblocked_acquire() {
    for alt in [false, true] {
        let s = Session::new();
        key(&s, "p", true, false);
        place(&s, 20., 20.);
        down(&s, 80., 40., false);
        send(&s, PointerMove { x: 90., y: 60., modifiers: Modifiers { alt, ..Default::default() } });
        assert_eq!(s.snapshot().overlay.knobs.len(), if alt { 1 } else { 2 });
        up(&s, 90., 60.);
        let id = s.editor_state().selection[0].clone();
        assert_eq!(svg(&s, &id).contains('C'), !alt);
        place(&s, 150., 40.);
        assert!(svg(&s, &id).contains('C'));
        let before = svg(&s, &id);
        down(&s, 170., 20., false);
        acquire(&s);
        up(&s, 200., 60.);
        key(&s, "p", true, false);
        place(&s, 220., 50.);
        place(&s, 240., 50.);
        assert_eq!(svg(&s, &id), before);
        assert_eq!(s.snapshot().document.pages[0].roots.len(), 1);
        assert!(s.snapshot().overlay.anchors.is_empty());
    }
}

#[test]
fn point_drag_cancel_handle_delete_and_exit() {
    let s = Session::new();
    key(&s, "p", true, false);
    place(&s, 20., 20.);
    place(&s, 120., 20.);
    down(&s, 120., 100., false);
    drag(&s, 140., 100.);
    up(&s, 140., 100.);
    place(&s, 220., 100.);
    key(&s, "Enter", true, false);
    let id = s.editor_state().selection[0].clone();
    let before = svg(&s, &id);
    let enter = || {
        send(&s, PointerDown { x: 70., y: 20., clicks: 2, modifiers: Modifiers::default() });
        up(&s, 70., 20.);
        assert_eq!(s.snapshot().overlay.anchors.len(), 4);
    };
    enter();
    send(&s, PointerCancel);
    assert_eq!(s.snapshot().overlay.anchors.len(), 4);
    down(&s, 100., 100., false);
    drag(&s, 80., 90.);
    assert_ne!(svg(&s, &id), before);
    key(&s, "Escape", true, false);
    assert_eq!(svg(&s, &id), before);
    down(&s, 120., 20., false);
    drag(&s, 130., 40.);
    drag(&s, 150., 60.);
    up(&s, 150., 60.);
    assert_eq!(s.history().undo_label.as_deref(), Some("Edit path"));
    assert_ne!(svg(&s, &id), before);
    undo(&s);
    assert_eq!(svg(&s, &id), before);
    enter();
    place(&s, 120., 20.);
    key(&s, "Backspace", true, false);
    assert_eq!(s.snapshot().overlay.anchors.len(), 3);
    key(&s, "Escape", true, false);
    assert!(s.snapshot().overlay.anchors.is_empty());
    undo(&s);
    enter();
    place(&s, 500., 500.);
    assert!(s.snapshot().overlay.anchors.is_empty());
}

#[test]
fn inline_text_pointer_history_cancel_and_viewer() {
    let s = Session::new();
    let create = || {
        key(&s, "t", true, false);
        down(&s, 30., 30., false);
        up(&s, 30., 30.);
        s.editor_state().text_edit.unwrap().node
    };
    let empty = create();
    key(&s, "Escape", true, false);
    assert!(s.node(&empty).is_none());
    assert!(!s.history().can_undo);
    let id = create();
    let insert = |text: &str| {
        s.dispatch(Origin::Input, vec![Command::EditText {
            id: id.clone(), start: 0, end: 0, text: text.into(),
        }], None).unwrap();
    };
    let outside = || {
        down(&s, 300., 300., false);
        up(&s, 300., 300.);
        assert!(s.editor_state().text_edit.is_none());
    };
    insert("Hello");
    outside();
    let before = s.snapshot();
    let double = || {
        send(&s, PointerDown { x: 45., y: 39., clicks: 2, modifiers: Modifiers::default() });
        up(&s, 45., 39.);
    };
    double();
    assert_eq!(s.editor_state().text_edit.unwrap().node, id);
    insert("日");
    insert("本");
    outside();
    assert_eq!(s.history().undo_label.as_deref(), Some("Edit text"));
    undo(&s);
    assert_eq!(s.snapshot().document.nodes[&id], before.document.nodes[&id]);
    double();
    insert("cancel");
    key(&s, "Escape", true, false);
    assert_eq!(s.snapshot().document.nodes[&id], before.document.nodes[&id]);
    acquire(&s);
    double();
    assert_eq!(s.editor_state().selection, [id]);
    assert!(s.editor_state().text_edit.is_none());
}

fn flow_scene(direction: &str, rotation: f64) -> Session {
    scene_with(serde_json::json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","width":200,"height":200,"rotation":rotation,"layout":{"direction":direction,"gap":10}}},
        {"type":"create_node","parent":"f","id":"a","node":{"kind":"rectangle","width":40,"height":40}},
        {"type":"create_node","parent":"f","id":"b","node":{"kind":"rectangle","width":40,"height":40}},
        {"type":"set_selection","ids":["a"]}
    ]))
}

#[test]
fn flow_drag_previews_without_mutation_then_reorders_once() {
    for (direction, rotation, x, y, u, v) in [
        ("horizontal", 0., 20., 20., 110., 20.),
        ("vertical", 0., 20., 20., 20., 110.),
        ("horizontal", 90., 180., 20., 180., 110.),
    ] {
        let s = flow_scene(direction, rotation);
        let order = || s.snapshot().document.nodes["f"].kind.children().to_vec();
        for cancel in [true, false] {
            down(&s, x, y, false);
            drag(&s, u, v);
            let (p, q) = s.snapshot().overlay.insertion_bar.unwrap();
            assert!(s.snapshot().overlay.snap.guides.is_empty());
            assert_eq!((p.x - q.x).abs() < 0.001, u == 110.);
            assert_eq!(order(), ["a", "b"]);
            if cancel {
                key(&s, "Escape", true, false);
            } else {
                up(&s, u, v);
                assert_eq!(order(), ["b", "a"]);
                assert!(s.snapshot().overlay.insertion_bar.is_none());
                undo(&s);
            }
            assert!(s.snapshot().overlay.insertion_bar.is_none());
            assert_eq!(order(), ["a", "b"]);
            assert!((s.node("a").unwrap().bounds.x - (x - 20.)).abs() < 0.001);
        }
    }
}

#[test]
fn flow_drag_out_preserves_world_orientation_and_grab_offset() {
    let s = flow_scene("horizontal", 90.);
    down(&s, 175., 20., false);
    drag(&s, 175., 100.);
    drag(&s, 230., 100.);
    assert!(s.snapshot().overlay.insertion_bar.is_none());
    up(&s, 230., 100.);
    let snapshot = s.snapshot();
    let a = &snapshot.document.nodes["a"];
    assert!(a.parent.is_none());
    assert!((a.x - 215.).abs() < 0.001 && (a.y - 80.).abs() < 0.001);
    assert_eq!(a.rotation, 90.);
    undo(&s);
    assert_eq!(
        s.snapshot().document.nodes["a"].parent.as_deref(),
        Some("f")
    );
}

#[test]
fn flow_resize_only_fixes_changed_axis() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","width":200,"height":200,"layout":{}}},
        {"type":"create_node","parent":"f","id":"a","node":{"kind":"frame","layout":{},"layout_sizing":{"horizontal":"fill","vertical":"hug"}}},
        {"type":"create_node","parent":"a","id":"b","node":{"kind":"rectangle","width":40,"height":40}},
        {"type":"set_selection","ids":["a"]}
    ]));
    down(&s, 200., 20., false);
    drag(&s, 170., 20.);
    up(&s, 170., 20.);
    let sizing = || s.snapshot().document.nodes["a"].layout_sizing;
    assert_eq!(sizing().horizontal, SizingMode::Fixed);
    assert_eq!(sizing().vertical, SizingMode::Hug);
    down(&s, 85., 40., false);
    up(&s, 85., 65.);
    assert_eq!(sizing().vertical, SizingMode::Fixed);
    assert_eq!(s.node("a").unwrap().bounds.height, 65.);
}

#[test]
fn viewer_cannot_start_flow_reorder_or_resize() {
    let s = flow_scene("horizontal", 0.);
    let rev = s.snapshot().rev;
    acquire(&s);
    for x in [20., 40.] {
        down(&s, x, 20., false);
        drag(&s, 120., 20.);
        assert!(s.editor_state().gesture.is_none());
        assert!(s.snapshot().overlay.insertion_bar.is_none());
        up(&s, 120., 20.);
        assert_eq!(s.snapshot().rev, rev);
    }
}

#[test]
fn wrapped_flow_indexes_include_absolute_siblings_but_skip_their_geometry() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","width":100,"height":120,"layout":{"gap":10,"counter_gap":10,"wrap":true}}},
        {"type":"create_node","parent":"f","id":"a","node":{"kind":"rectangle","width":40,"height":40}},
        {"type":"create_node","parent":"f","id":"b","node":{"kind":"rectangle","width":40,"height":40}},
        {"type":"create_node","parent":"f","id":"abs","node":{"kind":"rectangle","layout_positioning":"absolute","x":50,"y":50,"width":40,"height":40}},
        {"type":"create_node","parent":"f","id":"c","node":{"kind":"rectangle","width":40,"height":40}},
        {"type":"set_selection","ids":["a"]}
    ]));
    down(&s, 20., 20., false);
    drag(&s, 60., 70.);
    let (a, b) = s.snapshot().overlay.insertion_bar.unwrap();
    assert_eq!((a.x, a.y, b.y), (40., 50., 90.));
    up(&s, 60., 70.);
    assert_eq!(
        s.snapshot().document.nodes["f"].kind.children(),
        ["b", "abs", "c", "a"]
    );
}

#[test]
fn flow_mutations_obey_control_and_stop_clears_preview() {
    let s = flow_scene("horizontal", 0.);
    let mutations: Vec<Command> = serde_json::from_value(serde_json::json!([
        {"type":"update_node","id":"f","patch":{"layout":{"gap":20}}},
        {"type":"update_node","id":"a","patch":{"layout_sizing":{"horizontal":"fill"},"min_width":5}},
        {"type":"move_nodes","ids":["a"],"parent":"f","index":1,"preserve_world":true}
    ])).unwrap();
    for cmd in &mutations {
        assert_eq!(s.dispatch(agent(), vec![cmd.clone()], None).unwrap_err().kind,
            ErrorKind::NotInControl);
    }
    acquire(&s);
    for cmd in &mutations {
        assert!(matches!(s.dispatch(Origin::Ui, vec![cmd.clone()], None).unwrap_err().kind,
            ErrorKind::AgentWorking { .. }));
    }
    let events = vec![
        PointerDown { x: 20., y: 20., clicks: 1, modifiers: Modifiers::default() },
        PointerMove { x: 120., y: 20., modifiers: Modifiers::default() },
    ];
    s.dispatch(agent(), events.into_iter().map(|event| Command::Input { event }).collect(), None).unwrap();
    assert!(s.snapshot().overlay.insertion_bar.is_some());
    s.revoke().unwrap();
    assert!(s.snapshot().overlay.insertion_bar.is_none());
    for cmd in mutations {
        assert_eq!(s.dispatch(agent(), vec![cmd], None).unwrap_err().kind,
            ErrorKind::StoppedByUser);
    }
    assert_eq!(s.snapshot().document.nodes["f"].kind.children(), ["a", "b"]);
}

#[test]
fn instance_flow_child_selects_without_reorder() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","width":200,"height":100,"layout":{}}},
        {"type":"create_node","parent":"f","id":"a","node":{"kind":"rectangle","width":40,"height":40}},
        {"type":"create_component","ids":["f"]},
        {"type":"create_instance","component":"f","id":"i","x":250,"y":0},
        {"type":"set_selection","ids":[]}
    ]));
    let child = s.node("i").unwrap().node.kind.children()[0].clone();
    down(&s, 270., 20., false);
    drag(&s, 350., 20.);
    assert!(s.snapshot().overlay.insertion_bar.is_none());
    up(&s, 350., 20.);
    assert_eq!(s.editor_state().selection, [child]);
    assert!(s.editor_state().gesture.is_none());
    acquire(&s);
}

#[test]
fn instance_child_frame_is_skipped_for_creation() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"m","node":{"kind":"frame","width":200,"height":100}},
        {"type":"create_node","id":"inner","parent":"m","node":{"kind":"frame","width":200,"height":100}},
        {"type":"create_component","ids":["m"]},
        {"type":"create_instance","component":"m","id":"i","x":250,"y":0}
    ]));
    let rect = draw(&s, "r", 270., 20., 30., 30.);
    assert!(s.node(&rect).unwrap().node.parent.is_none());
    assert!(s.editor_state().gesture.is_none());
    acquire(&s);
    s.release("mcp-1").unwrap();

    key(&s, "t", true, false);
    down(&s, 350., 20., false);
    up(&s, 350., 20.);
    let text = s.editor_state().text_edit.unwrap().node;
    assert!(s.node(&text).unwrap().node.parent.is_none());
    key(&s, "Escape", true, false);
    acquire(&s);
}

#[test]
fn alt_resize_preserves_rotated_fractional_center() {
    let s = Session::new();
    let id = draw(&s, "r", 220.817, 522.479, 193.306, 143.142);
    s.dispatch(
        Origin::Ui,
        vec![Command::UpdateNode { ignore_constraints: false,
            id: id.clone(),
            patch: NodePatch { rotation: Some(75.), ..Default::default() },
        }],
        None,
    ).unwrap();
    let center = || {
        let n = s.node(&id).unwrap().node;
        (n.x + n.width / 2., n.y + n.height / 2.)
    };
    let before = center();
    let corner = s.snapshot().overlay.handles.iter()
        .find(|(h, _)| *h == Handle::TopRight).unwrap().1;
    down(&s, corner.x, corner.y, false);
    let (x, y) = (corner.x + 20., corner.y + 20.);
    send(&s, PointerMove { x, y, modifiers: Modifiers { alt: true, ..Default::default() } });
    up(&s, x, y);
    assert!(s.node(&id).unwrap().node.width > 194.);
    let after = center();
    assert!((before.0 - after.0).hypot(before.1 - after.1) < 1e-6);
}

#[test]
fn group_resize_releases_changed_fill_axis_and_undo_restores_it() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","width":200,"height":100,"layout":{}}},
        {"type":"create_node","parent":"f","id":"a","node":{"kind":"rectangle","width":200,"height":100}},
        {"type":"group_nodes","id":"g","ids":["a"]},
        {"type":"update_node","id":"g","patch":{"layout_sizing":{"horizontal":"fill","vertical":"fill"}}},
        {"type":"set_selection","ids":["g"]}
    ]));
    down(&s, 200., 50., false);
    drag(&s, 170., 50.);
    up(&s, 170., 50.);
    let g = s.node("g").unwrap().node;
    assert_eq!(g.layout_sizing.horizontal, SizingMode::Fixed);
    assert_eq!(g.layout_sizing.vertical, SizingMode::Fill);
    assert_eq!(g.width, 170.);
    assert_eq!(s.node("a").unwrap().node.width, 170.);
    undo(&s);
    assert_eq!(s.node("g").unwrap().node.layout_sizing.horizontal, SizingMode::Fill);
    assert_eq!(s.node("a").unwrap().node.width, 200.);
}

#[test]
fn ruler_drag_preview_commit_move_delete_and_viewer_gate() {
    let s = Session::new();
    let options = |show| Command::SetViewOptions {
        show_rulers: Some(show), show_layout_grids: Some(show),
        snapping: None, smart_guides: None, snap_grids: None,
    };
    s.dispatch(Origin::Ui, vec![options(true)], None).unwrap();
    assert!(!s.history().can_undo);
    down(&s, 60., 10., false);
    drag(&s, 65., 90.);
    assert!(s.snapshot().active_page().guides.is_empty());
    assert_eq!(s.snapshot().overlay.page_guides[0].position, 90.);
    up(&s, 65., 90.);
    let guide = s.snapshot().active_page().guides[0].clone();
    assert_eq!(guide.axis, Axis::Horizontal);
    down(&s, 80., 90., false);
    up(&s, 80., 110.);
    assert_eq!(s.snapshot().active_page().guides[0].id, guide.id);
    assert_eq!(s.snapshot().active_page().guides[0].position, 110.);
    down(&s, 80., 110., false);
    up(&s, 80., 10.);
    assert!(s.snapshot().active_page().guides.is_empty());
    undo(&s);
    assert_eq!(s.snapshot().active_page().guides[0].position, 110.);
    undo(&s);
    assert_eq!(s.snapshot().active_page().guides, [guide]);
    undo(&s);
    assert!(s.snapshot().active_page().guides.is_empty());
    assert!(!s.history().can_undo);
    acquire(&s);
    let before = s.snapshot();
    s.dispatch(Origin::Ui, vec![options(false)], None).unwrap();
    assert!(!s.editor_state().view_options.show_rulers);
    assert_eq!(s.snapshot().rev, before.rev);
    for cmd in [
        Command::SetPageGuides { id:"p1".into(), guides:vec![] },
        Command::SetLayoutGrids { id:"f".into(), grids:vec![] },
    ] {
        assert!(matches!(s.dispatch(Origin::Ui, vec![cmd], None).unwrap_err().kind, ErrorKind::AgentWorking { .. }));
    }
}

#[test]
fn ruler_fit_and_cmd_bypass_after_press() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"a","node":{"kind":"rectangle","width":100,"height":100}},
        {"type":"set_page_guides","id":"p1","guides":[{"id":"g","axis":"vertical","position":150}]},
        {"type":"set_view_options","show_rulers":true}
    ]));
    down(&s, 50., 50., false);
    drag(&s, 97., 50.);
    assert_eq!(s.node("a").unwrap().bounds.x, 50.);
    assert!(!s.snapshot().overlay.snap.guides.is_empty());
    send(&s, PointerMove { x:97., y:50., modifiers:Modifiers { meta:true, ..Default::default() } });
    assert!(s.snapshot().overlay.snap.guides.is_empty());
    up(&s, 97., 50.);
    assert_eq!(s.node("a").unwrap().bounds.x, 47.);
    s.dispatch(Origin::Ui, vec![Command::SetViewportSize { width:220., height:220. }, Command::ZoomToFit { ids:None }], None).unwrap();
    assert_eq!(s.snapshot().camera, Camera::new(-74., 20., 2.));
}

#[test]
fn grid_snap_projects_into_rotated_frame_and_validates_replacements() {
    let s = scene_with(serde_json::json!([
        {"type":"create_node","id":"f","node":{"kind":"frame","width":300,"height":300,"rotation":30}},
        {"type":"create_node","parent":"f","id":"a","node":{"kind":"rectangle","x":35,"y":60,"width":20,"height":20}},
        {"type":"set_layout_grids","id":"f","grids":[{"kind":"uniform","id":"g","offset":0,"size":100,"visible":true,"color":"#ff00001a"}]},
        {"type":"set_view_options","snapping":false}
    ]));
    let delta = |x| Affine::rotate_deg(30.).apply(Point { x, y:0. });
    let query = || s.snapshot().query_snap(&["a".into()], delta(42.), None, None).unwrap();
    let result = query();
    assert!((result.delta.x - delta(45.).x).abs() < 1e-8);
    assert!((result.delta.y - delta(45.).y).abs() < 1e-8);
    assert_eq!(result.guides.len(), 1);
    let before = s.snapshot();
    let mut grids = before.document.nodes["f"].layout_grids.clone();
    grids.push(grids[0].clone());
    assert!(s.dispatch(Origin::Ui, vec![Command::SetLayoutGrids { id:"f".into(), grids }], None).is_err());
    assert_eq!(before.rev, s.snapshot().rev);
    s.dispatch(Origin::Ui, vec![serde_json::from_value(serde_json::json!({"type":"set_view_options","show_layout_grids":false})).unwrap()], None).unwrap();
    assert_eq!(query().delta, delta(42.));
}

#[test]
fn inline_click_drag_word_line_and_grapheme_stops() {
    let s = Session::new();
    key(&s, "t", true, false);
    down(&s, 30., 30., false);
    up(&s, 30., 30.);
    let id = s.editor_state().text_edit.unwrap().node;
    s.dispatch(Origin::Input, vec![Command::EditText {
        id: id.clone(), start: 0, end: 0, text: "Hello world\n👨‍👩‍👧‍👦".into(),
    }], None).unwrap();
    let selection = || {
        let edit = s.editor_state().text_edit.unwrap();
        (edit.anchor, edit.caret)
    };
    down(&s, 31., 39., false);
    assert_eq!(selection(), (0, 0));
    drag(&s, 250., 39.);
    assert_eq!(selection(), (0, 11));
    assert!(!s.snapshot().overlay.text_edit.as_ref().unwrap().selection.is_empty());
    up(&s, 250., 39.);
    let click = |clicks| {
        send(&s, PointerDown { x: 45., y: 39., clicks, modifiers: Modifiers::default() });
        up(&s, 45., 39.);
    };
    click(2);
    assert_eq!(selection(), (0, 5));
    click(3);
    assert_eq!(selection(), (0, 11));
    let move_to = |i| {
        s.dispatch(Origin::Input, vec![Command::SetTextSelection { anchor: i, caret: i }], None).unwrap();
    };
    move_to(13);
    assert_eq!(selection(), (19, 19));
    move_to(18);
    assert_eq!(selection(), (12, 12));
    s.dispatch(Origin::Input, vec![Command::SetTextSelection { anchor: 18, caret: 13 }], None).unwrap();
    assert_eq!(selection(), (19, 12));

    // Inserting a ZWJ can join both neighbours into a single cluster.
    s.dispatch(Origin::Input, vec![
        Command::EditText { id: id.clone(), start: 12, end: 19, text: "👩👧".into() },
        Command::EditText { id, start: 13, end: 13, text: "\u{200d}".into() },
    ], None).unwrap();
    assert_eq!(selection(), (15, 15));
}

#[test]
fn ruler_shortcut_preserves_the_canvas_tool() {
    let s = Session::new();
    key(&s, "R", true, true);
    assert_eq!(s.editor_state().tool, Tool::Select);
    key(&s, "r", true, false);
    assert_eq!(s.editor_state().tool, Tool::Rectangle);
}
