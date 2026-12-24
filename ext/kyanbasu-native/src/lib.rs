//! Native exports for the TSX shell.
mod bridge;
mod canvas;

pub use bridge::Kyanbasu;
use canvas::Canvas;
use kyanbasu_core::{
    BlendMode, Effect, EffectKind, Command, DropShadow, GradientStop, NodeInit, NodeKind, Paint, Session,
};
use nsh_core::prelude::*;
use std::sync::{Arc, OnceLock};

#[native_module("kyanbasu-native")]
fn native(registry: &mut Registry) {
    if let Some(code) = kyanbasu_agent::run_from_env() {
        std::process::exit(code);
    }
    registry.register::<Canvas>();
    registry.module::<Kyanbasu>();
    // nsh 0.10 also invokes this entry in its declaration and headless test helpers.
    if test_host()
        || std::env::current_exe()
            .is_ok_and(|exe| exe.ends_with("nsh-app-kyanbasu-native-describe"))
    {
        return;
    }
    if let Err(error) = kyanbasu_agent::start(session().clone()) {
        eprintln!("Kyanbasu agent unavailable: {error}");
    }
}

fn test_host() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.ends_with("nsh-app-kyanbasu-native-test"))
}

static SESSION: OnceLock<Arc<Session>> = OnceLock::new();

fn session() -> &'static Arc<Session> {
    SESSION.get_or_init(|| {
        Arc::new(Session::with_initial_commands(demo()).expect("valid demo frame"))
    })
}

fn demo() -> Vec<Command> {
    let create = |id: &str, parent: Option<&str>, node| Command::CreateNode {
        page: None,
        id: Some(id.into()),
        parent: parent.map(String::from),
        index: None,
        node,
    };
    let frame = NodeInit {
        kind: NodeKind::Frame {
            component_set: None,
            component: None,
            layout: None,
            children: vec![],
            clip_content: true,
        },
        name: "Dusk".into(),
        x: 96.,
        y: 80.,
        width: 560.,
        height: 360.,
        fills: vec![Paint::LinearGradient {
            from: [0.5, 0.],
            to: [0.5, 1.],
            stops: [(0., "#383274ff"), (0.53, "#ef8984ff"), (1., "#ffce89ff")]
                .into_iter()
                .map(|(offset, color)| GradientStop {
                    offset,
                    color: color.into(),
                })
                .collect(),
        }],
        blend_mode: BlendMode::PassThrough,
        effects: vec![Effect {
            id: "dusk_shadow".into(),
            visible: true,
            kind: EffectKind::DropShadow {
                shadow: DropShadow {
                    color: "#21194344".into(),
                    x: 0.,
                    y: 12.,
                    blur: 32.,
                    spread: 0.,
                },
            },
        }],
        ..Default::default()
    };
    let ellipse = |name: &str, x, y, width, height, color: &str| {
        create(
            name,
            Some("dusk"),
            NodeInit {
                kind: NodeKind::Ellipse,
                name: name.into(),
                x,
                y,
                width,
                height,
                fills: vec![Paint::Solid {
                    color: color.into(),
                }],
                ..Default::default()
            },
        )
    };
    vec![
        create("dusk", None, frame),
        ellipse("Sun", 330., 100., 144., 144., "#fff1bcff"),
        ellipse("Ridge", -220., 206., 680., 360., "#814b85ff"),
        ellipse("Hill", 126., 234., 720., 370., "#392c65ff"),
    ]
}

#[test]
fn demo_is_shared_across_mounts() {
    assert!(Arc::ptr_eq(session(), session()));
    assert_eq!(session().snapshot().display_list.len(), 4);
    assert_eq!(session().doc_meta().name, "Untitled");
    assert!(!session().doc_meta().dirty);
    assert!(!session().history().can_undo);
}
