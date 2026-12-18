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
    assert_eq!(s.snapshot().overlay.hover, Some(r));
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
    assert!(matches!(&s.inspector()[0].node.kind,NodeKind::Text {content,..} if content=="Text"));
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

#[test]
fn foreign_gesture_allows_editor_input_but_rejects_lowered_edits() {
    let s = Session::new();
    let id = draw(&s, "r", 0., 0., 100., 100.);
    s.dispatch(
        Origin::Agent {
            client: "test".into(),
        },
        vec![Command::BeginGesture {
            label: "Edit".into(),
        }],
        None,
    )
    .unwrap();
    drag(&s, 50., 50.); // Native mouse move without a drag is hover.
    assert_eq!(s.editor_state().hover, Some(id.clone()));
    key(&s, "r", true, false);
    assert_eq!(s.editor_state().tool, Tool::Rectangle);
    key(&s, " ", true, false);
    assert_eq!(s.editor_state().cursor, CursorKind::Grab);
    key(&s, " ", false, false);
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

    let before = s.editor_state();
    let err = s
        .dispatch(
            Origin::Input,
            vec![
                Command::Input {
                    event: Hover { x: 200., y: 200. },
                },
                Command::Input {
                    event: Key {
                        key: "delete".into(),
                        down: true,
                        modifiers: Modifiers::default(),
                    },
                },
            ],
            None,
        )
        .unwrap_err();
    assert_eq!(err.index, 1);
    assert!(matches!(err.kind, ErrorKind::Busy { .. }));
    assert_eq!(s.editor_state(), before);
    assert!(s.node(&id).is_some());
}

#[test]
fn foreign_input_cannot_drive_a_drag_preview() {
    let s = Session::new();
    key(&s, "r", true, false);
    down(&s, 10., 10., false);
    drag(&s, 50., 50.);
    let preview = s.snapshot().overlay.creation_preview;
    let send_foreign = |event| s.dispatch(Origin::Cli, vec![Command::Input { event }], None);
    send_foreign(Hover { x: 0., y: 0. }).unwrap();
    send_foreign(Pinch {
        x: 0.,
        y: 0.,
        delta: 0.5,
        phase: Phase::Update,
    })
    .unwrap();
    assert!(s.snapshot().camera.zoom > 1.);
    let err = send_foreign(PointerMove {
        x: 300.,
        y: 300.,
        modifiers: Modifiers::default(),
    })
    .unwrap_err();
    assert!(matches!(err.kind, ErrorKind::Busy { .. }));
    assert_eq!(s.snapshot().overlay.creation_preview, preview);
    send(&s, PointerCancel);
}

#[test]
fn batched_agent_input_uses_the_draft_and_rolls_back_atomically() {
    let s = Session::new();
    let agent = Origin::Agent {
        client: "test".into(),
    };
    let input = |event| Command::Input { event };
    let mut batch = vec![
        Command::CreateNode {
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
    assert_eq!(s.snapshot().seq, 0);
    assert_eq!(s.editor_state(), EditorState::default());
    batch.remove(3);
    s.dispatch(agent.clone(), batch, None).unwrap();
    assert_eq!(s.node("a").unwrap().bounds.x, 20.);
    assert_eq!(s.history().undo_origin, Some(agent));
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
            Origin::Cli,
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
fn user_can_preempt_agent_drag_and_late_input_is_harmless() {
    for (origin, command) in [
        (Origin::Input, escape()),
        (
            Origin::Input,
            Command::Input {
                event: PointerCancel,
            },
        ),
        (Origin::Ui, Command::CancelGesture),
        (Origin::Input, Command::CancelGesture),
        (Origin::Input, press(300.)),
        (Origin::Input, press(50.)),
    ] {
        let s = Session::new();
        let id = draw(&s, "r", 0., 0., 100., 100.);
        s.dispatch(agent(), vec![press(50.), motion(200.)], None)
            .unwrap();
        assert_eq!(s.node(&id).unwrap().bounds.x, 150.);
        let replacement = command == press(50.);
        s.dispatch(origin, vec![command], None).unwrap();
        assert_eq!(s.node(&id).unwrap().bounds.x, 0.);
        assert_eq!(
            s.editor_state().gesture.map(|g| g.origin),
            replacement.then_some(Origin::Input)
        );

        s.dispatch(
            agent(),
            vec![
                motion(70.),
                Command::Input {
                    event: PointerUp { x: 90., y: 50. },
                },
            ],
            None,
        )
        .unwrap();
        let err = s
            .dispatch(agent(), vec![Command::CommitGesture], None)
            .unwrap_err();
        assert_eq!(err.kind, ErrorKind::NoActiveGesture);
        assert_eq!(serde_json::to_value(err.kind).unwrap(), "no_active_gesture");
        assert_eq!(s.node(&id).unwrap().bounds.x, 0.);
        if replacement {
            up(&s, 70., 50.);
            assert_eq!(s.node(&id).unwrap().bounds.x, 20.);
            undo(&s);
        }
        undo(&s);
        assert!(s.node(&id).is_none());
    }
}

#[test]
fn escape_rolls_back_explicit_agent_and_inspector_gestures() {
    for owner in [agent(), Origin::Ui] {
        let s = Session::new();
        let before = s.doc_meta();
        s.dispatch(
            owner,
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
        assert!(matches!(
            s.dispatch(
                Origin::Agent {
                    client: "other".into()
                },
                vec![escape()],
                None
            )
            .unwrap_err()
            .kind,
            ErrorKind::Busy { .. }
        ));
        s.dispatch(Origin::Input, vec![escape()], None).unwrap();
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
        undo(&s);
        assert_eq!(s.node(&id).unwrap().bounds.x, 0.);
    }
}

#[test]
fn idle_agent_gesture_expires_on_foreign_dispatch() {
    let s = Session::new();
    let id = draw(&s, "r", 0., 0., 100., 100.);
    s.dispatch(agent(), vec![press(50.), motion(200.)], None)
        .unwrap();
    let rename = Command::SetDocumentName {
        name: "Recovered".into(),
    };
    assert!(matches!(
        s.dispatch(Origin::Ui, vec![rename.clone()], None)
            .unwrap_err()
            .kind,
        ErrorKind::Busy { .. }
    ));
    std::thread::sleep(std::time::Duration::from_secs(10));
    assert!(s.editor_state().gesture.is_some());
    s.dispatch(Origin::Ui, vec![rename], None).unwrap();
    assert!(s.editor_state().gesture.is_none());
    assert_eq!(s.node(&id).unwrap().bounds.x, 0.);
    assert_eq!(s.doc_meta().name, "Recovered");
    undo(&s);
    assert_eq!(s.node(&id).unwrap().bounds.x, 0.);
}

#[test]
fn preempting_a_pan_restores_the_camera() {
    let s = Session::new();
    key(&s, "h", true, false);
    s.dispatch(agent(), vec![press(50.), motion(200.)], None)
        .unwrap();
    assert_eq!(s.snapshot().camera.x, 150.);
    s.dispatch(Origin::Ui, vec![Command::CancelGesture], None)
        .unwrap();
    assert_eq!(s.snapshot().camera, Camera::default());
}
