use kyanbasu_core::*;
use serde_json::json;

fn create(content: &str) -> Command {
    serde_json::from_value(
        json!({"type":"create_node","id":"t","node":{"kind":"text","content":content}}),
    )
    .unwrap()
}
fn begin() -> Command {
    Command::BeginTextEdit {
        id: "t".into(),
        created_empty: false,
    }
}
fn edit(start: usize, end: usize, text: &str) -> Command {
    Command::EditText {
        id: "t".into(),
        start,
        end,
        text: text.into(),
    }
}
fn mark() -> Command {
    Command::SetComposition {
        composition: Some(Composition {
            text: "未確定".into(),
            cursor: 2,
        }),
    }
}
fn send(s: &Session, c: Command) {
    s.dispatch(Origin::Input, vec![c], None).unwrap();
}
fn content(s: &Session) -> String {
    let NodeKind::Text { content, .. } = &s.snapshot().document.nodes["t"].kind else {
        panic!()
    };
    content.clone()
}
fn owner() -> AgentRef {
    AgentRef {
        id: "a".into(),
        name: "Agent".into(),
        kind: AgentKind::External,
    }
}

#[test]
fn scalar_edits_are_live_and_undo_together() {
    for parts in [["x", "y"], ["日", "本"], ["中", "文"]] {
        let s = Session::new();
        send(&s, create("🙂a"));
        let before = s.snapshot();
        send(&s, begin());
        send(&s, edit(1, 2, parts[0]));
        assert_eq!(content(&s), format!("🙂{}", parts[0]));
        send(&s, edit(2, 2, parts[1]));
        assert_eq!(s.editor_state().text_edit.unwrap().caret, 3);
        assert_eq!(s.history(), before.history);
        send(&s, Command::EndTextEdit { commit: true });
        assert_eq!(s.history().undo_label.as_deref(), Some("Edit text"));
        send(&s, Command::Undo);
        assert!(std::sync::Arc::ptr_eq(
            &before.document.nodes["t"],
            &s.snapshot().document.nodes["t"]
        ));
        send(&s, Command::Redo);
        assert_eq!(content(&s), format!("🙂{}{}", parts[0], parts[1]));
    }
}

#[test]
fn marked_text_is_overlay_only_and_blocks_takeover() {
    let s = Session::new();
    send(&s, create("abc"));
    let before = s.snapshot();
    send(&s, begin());
    send(
        &s,
        Command::SetTextSelection {
            anchor: 2,
            caret: 0,
        },
    );
    assert!(
        !s.snapshot()
            .overlay
            .text_edit
            .as_ref()
            .unwrap()
            .selection
            .is_empty()
    );
    send(&s, mark());
    assert!(
        s.snapshot()
            .overlay
            .text_edit
            .as_ref()
            .unwrap()
            .preedit
            .is_some()
    );
    assert_eq!(s.history(), before.history);
    assert_eq!(s.snapshot().rev, before.rev);
    assert_eq!(
        s.acquire(owner()).unwrap_err().kind,
        ErrorKind::Busy {
            gesture_label: "Edit text".into()
        }
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("text.kyan");
    send(
        &s,
        Command::Save {
            path: Some(path.clone()),
        },
    );
    assert!(!std::fs::read_to_string(path).unwrap().contains("未確定"));
    assert_eq!(content(&s), "abc");
    send(&s, edit(0, 2, "汉"));
    assert!(s.editor_state().text_edit.unwrap().composition.is_none());
    let patch = NodePatch {
        content: Some("wrong".into()),
        ..Default::default()
    };
    assert!(matches!(
        s.dispatch(
            Origin::Ui,
            vec![Command::UpdateNode { ignore_constraints: false,
                id: "t".into(),
                patch
            }],
            None
        )
        .unwrap_err()
        .kind,
        ErrorKind::Busy { .. }
    ));
    send(&s, Command::EndTextEdit { commit: false });
    assert_eq!(content(&s), "abc");
    assert_eq!(s.history(), before.history);
    assert!(!s.doc_meta().dirty);
}

#[test]
fn acquire_publishes_once_and_stop_discards_only_agent_session() {
    let s = Session::new();
    send(&s, create("a"));
    send(&s, begin());
    send(&s, edit(1, 1, "b"));
    let seq = s.snapshot().seq;
    s.acquire(owner()).unwrap();
    assert_eq!(s.snapshot().seq, seq + 1);
    assert_eq!(s.history().undo_origin, Some(Origin::Input));
    assert!(s.editor_state().text_edit.is_none());
    s.dispatch(
        Origin::Agent { client: "a".into() },
        vec![begin(), edit(2, 2, "c"), mark()],
        None,
    )
    .unwrap();
    s.revoke();
    assert_eq!(s.editor_state().control, Controller::User);
    assert!(s.editor_state().text_edit.is_none());
    assert_eq!(content(&s), "ab");
    send(&s, Command::Undo);
    assert_eq!(content(&s), "a");
}

#[test]
fn fresh_empty_is_cancelled_without_history() {
    for commit in [false, true] {
        let s = Session::new();
        let b = Command::BeginTextEdit {
            id: "t".into(),
            created_empty: true,
        };
        if commit {
            s.dispatch(Origin::Input, vec![create(""), b], None)
                .unwrap();
        } else {
            send(&s, create(""));
            send(&s, b);
            send(&s, edit(0, 0, "abc"));
        }
        send(&s, Command::EndTextEdit { commit });
        assert!(s.node("t").is_none());
        assert!(!s.history().can_undo);
        assert!(!s.doc_meta().dirty);
        assert!(s.dispatch(Origin::Input, vec![create("")], None).is_err());
    }
}

#[test]
fn idle_boundaries_and_failed_batches_preserve_history() {
    let s = Session::new();
    send(&s, create("a"));
    send(&s, edit(0, 1, "b"));
    send(&s, begin());
    send(&s, edit(1, 1, "c"));
    let seq = s.snapshot().seq;
    assert!(
        s.dispatch(
            Origin::Input,
            vec![
                Command::SetDocumentName { name: "new".into() },
                edit(0, 99, "")
            ],
            None
        )
        .is_err()
    );
    assert_eq!(seq, s.snapshot().seq);
    send(&s, Command::Undo);
    assert_eq!(content(&s), "b");
    send(&s, Command::Redo);
    assert_eq!(content(&s), "bc");
    send(&s, begin());
    send(&s, edit(2, 2, "d"));
    send(&s, Command::SetDocumentName { name: "new".into() });
    send(&s, Command::Undo);
    assert_eq!(content(&s), "bcd");
    assert_eq!(s.history().undo_label.as_deref(), Some("Edit text"));
    send(&s, begin());
    send(&s, edit(3, 3, "e"));
    let dir = tempfile::tempdir().unwrap();
    send(
        &s,
        Command::Save {
            path: Some(dir.path().join("saved.kyan")),
        },
    );
    assert!(s.editor_state().text_edit.is_none());
    assert!(!s.doc_meta().dirty);
    send(&s, Command::Undo);
    assert_eq!(content(&s), "bcd");
}

#[test]
fn instance_inline_override() {
    let s = Session::new();
    send(&s, create("a"));
    for v in [
        json!({"type":"create_component","ids":["t"],"id":"m"}),
        json!({"type":"create_instance","component":"m","id":"i","x":3,"y":2}),
    ] {
        send(&s, serde_json::from_value(v).unwrap());
    }
    let id = s.node("i").unwrap().node.kind.children()[0].clone();
    send(
        &s,
        Command::BeginTextEdit {
            id: id.clone(),
            created_empty: false,
        },
    );
    send(
        &s,
        Command::EditText {
            id: id.clone(),
            start: 0,
            end: 1,
            text: "local".into(),
        },
    );
    send(&s, Command::EndTextEdit { commit: true });
    send(&s, edit(0, 1, "main"));
    assert!(
        matches!(&s.node(&id).unwrap().node.kind, NodeKind::Text{content,..} if content=="local")
    );
    send(
        &s,
        Command::ResetOverrides {
            ids: vec![id.clone()],
            fields: None,
        },
    );
    assert!(
        matches!(&s.node(&id).unwrap().node.kind, NodeKind::Text{content,..} if content=="main")
    );
}

#[test]
fn switch_commits_idle_text_and_refuses_composition() {
    let s = Session::new();
    send(&s, create("abc"));
    send(
        &s,
        serde_json::from_value(json!({"type":"create_page","id":"b"})).unwrap(),
    );
    send(&s, begin());
    send(&s, mark());
    let switch = Command::SetActivePage { id: "b".into() };
    assert!(matches!(
        s.dispatch(Origin::Ui, vec![switch.clone()], None)
            .unwrap_err()
            .kind,
        ErrorKind::Busy { .. }
    ));
    send(&s, edit(0, 1, "A"));
    send(&s, switch);
    assert!(s.editor_state().text_edit.is_none());
    assert_eq!(content(&s), "Abc");
    send(&s, Command::Undo);
    assert_eq!(s.editor_state().active_page, "p1");
    assert_eq!(content(&s), "abc");
}
