//! Native exports for the TSX shell.
use kyanbasu_core::{
    Command, DropShadow, GradientStop, NodeInit, NodeKind, Origin, Paint, Session,
};
use kyanbasu_render::CanvasRenderer;
use nsh_core::prelude::*;
use nsh_gpu::GpuRegistry;
use std::sync::{Arc, OnceLock};

#[native_module("kyanbasu-native")]
fn native(registry: &mut Registry) {
    registry.gpu_renderer("kyanbasu/canvas", || {
        let session = session();
        CanvasRenderer::new(session.clone(), session.fonts())
    });
    registry.module::<Kyanbasu>();
}

static SESSION: OnceLock<Arc<Session>> = OnceLock::new();

fn session() -> &'static Arc<Session> {
    SESSION.get_or_init(|| {
        let session = Arc::new(Session::new());
        session
            .dispatch(Origin::Ui, demo(), None)
            .expect("valid demo frame");
        session
    })
}

/// The editor's native interface.
#[module]
pub struct Kyanbasu;

#[module]
impl Kyanbasu {
    /// Name of the document on the canvas.
    pub fn document_name() -> String {
        session().snapshot().meta.name.clone()
    }
}

fn demo() -> Vec<Command> {
    let create = |id: &str, parent: Option<&str>, node| Command::CreateNode {
        id: Some(id.into()),
        parent: parent.map(String::from),
        index: None,
        node,
    };
    let frame = NodeInit {
        kind: NodeKind::Frame {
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
        shadow: Some(DropShadow {
            color: "#21194344".into(),
            x: 0.,
            y: 12.,
            blur: 32.,
            spread: 0.,
            visible: true,
        }),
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
    assert_eq!(Kyanbasu::document_name(), "Untitled");
}
