use super::session;
use kyanbasu_core::{
    Command, Controller, CursorKind, ErrorKind, Handle, InputEvent, Modifiers, Origin, Phase,
    WheelMode,
};
use kyanbasu_render::CanvasRenderer;
use nsh_core::{TouchEvent, TouchPhase, keymap::Keystroke, prelude::*};
use nsh_gpu::GpuViewExt;

fn modifiers(m: nsh_core::keymap::Modifiers) -> Modifiers {
    Modifiers {
        shift: m.shift,
        ctrl: m.ctrl,
        meta: m.cmd,
        alt: m.alt,
    }
}

fn cursor(kind: CursorKind) -> Cursor {
    use Handle::*;
    match kind {
        CursorKind::Default => Cursor::Default,
        CursorKind::Move => Cursor::Move,
        CursorKind::Crosshair => Cursor::Crosshair,
        CursorKind::Text => Cursor::Text,
        CursorKind::Rotate => Cursor::Grab,
        CursorKind::Grab => Cursor::Grab,
        CursorKind::Grabbing => Cursor::Grabbing,
        // Core quantizes the transformed handle direction into world-space octants.
        CursorKind::Resize(Top | Bottom) => Cursor::NsResize,
        CursorKind::Resize(Left | Right) => Cursor::EwResize,
        CursorKind::Resize(TopLeft | BottomRight) => Cursor::NwseResize,
        CursorKind::Resize(TopRight | BottomLeft) => Cursor::NeswResize,
        CursorKind::Resize(Rotate) => Cursor::Grab,
    }
}

fn dispatch(command: Command) {
    if let Err(e) = session().dispatch(Origin::Input, vec![command], None)
        && !matches!(e.kind, ErrorKind::AgentWorking { .. })
    {
        eprintln!("canvas: {e}");
    }
}

fn input(source: &str, event: InputEvent) {
    if std::env::var_os("KYANBASU_DEBUG_INPUT").is_some() {
        eprintln!("canvas {source} {event:?}");
    }
    dispatch(Command::Input { event });
}

// AppKit reports the character produced by Option (e.g. å), even for
// shortcuts captured by the canvas. Leave text fields and named keys alone.
fn canvas_key<'a>(key: &'a str, code: &'a str, alt: bool) -> &'a str {
    if alt && !key.is_ascii()
        && let Some(letter @ ("A" | "H" | "D" | "W" | "V" | "S")) = code.strip_prefix("Key")
    {
        return letter;
    }
    key
}

fn key(e: &KeyEvent, down: bool) {
    input(
        "key",
        InputEvent::Key {
            key: canvas_key(&e.key, &e.code, e.modifiers.alt).to_string(),
            down,
            modifiers: modifiers(e.modifiers),
        },
    );
}

fn touch(e: &TouchEvent) {
    // AppKit reports Start before PressDown. Only PressDown has the click count.
    if e.phase == TouchPhase::Start {
        if std::env::var_os("KYANBASU_DEBUG_INPUT").is_some() {
            eprintln!("canvas touch Start");
        }
        return;
    }
    if e.phase == TouchPhase::Cancel {
        return input("touch", InputEvent::PointerCancel);
    }
    let Some(p) = e.points.iter().find(|p| p.changed) else {
        return;
    };
    let (x, y) = (p.location.x.0 as f64, p.location.y.0 as f64);
    let event = if e.phase == TouchPhase::End {
        InputEvent::PointerUp { x, y }
    } else {
        // The touch carries stale press-time flags. Key and mouse events have
        // the live ones, including Shift transitions during a captured drag.
        let state = &session().snapshot().state;
        InputEvent::PointerMove {
            x,
            y,
            modifiers: match state.control {
                Controller::User => state.input.modifiers,
                Controller::Agent(_) => Modifiers::default(),
            },
        }
    };
    input("touch", event);
}

/// The interactive GPU surface, in view-local logical points.
#[component]
pub fn Canvas() -> impl IntoElement {
    let s = session();
    let mut changes = s.subscribe();
    let current = signal(cursor(s.snapshot().state.cursor));
    let user_edit = |snapshot: &kyanbasu_core::RenderSnapshot| {
        snapshot.state.control == Controller::User && snapshot.state.text_edit.is_some()
    };
    let editing = signal(user_edit(&s.snapshot()));
    spawn(async move {
        while changes.recv().await.is_some() {
            let snapshot = s.snapshot();
            let inline = user_edit(&snapshot);
            if inline != editing.get_untracked() {
                editing.set(inline);
            }
            let next = cursor(snapshot.state.cursor);
            if next != current.get_untracked() {
                current.set(next);
            }
        }
    });
    let keys = [
        "v",
        "f",
        "r",
        "o",
        "p",
        "enter",
        "t",
        "h",
        "space",
        "backspace",
        "delete",
        "escape",
        "left",
        "right",
        "up",
        "down",
        "shift+h",
        "shift+v",
        "shift+left",
        "shift+right",
        "shift+up",
        "shift+down",
        "cmd+a",
        "alt+a",
        "alt+d",
        "alt+w",
        "alt+s",
        "alt+h",
        "alt+v",
        "alt+shift+h",
        "alt+shift+v",
    ];
    gpu_view()
        .renderer(move || CanvasRenderer::new(s.clone(), s.fonts()))
        // AppKit resigns the inline field before press_down on a focusable view.
        // Keep the field active so the core can hit-test and select text.
        .focusable(move || !editing.get())
        .capture_keys(KeyCapture::keys(
            keys.map(|k| Keystroke::parse_with(k, true).unwrap()),
        ))
        .cursor(current)
        .on_layout(|b: &Bounds<Points>| {
            let width = b.size.width.0 as f64;
            let height = b.size.height.0 as f64;
            if std::env::var_os("KYANBASU_DEBUG_INPUT").is_some() {
                eprintln!("canvas layout {width}x{height}");
            }
            dispatch(Command::SetViewportSize { width, height });
        })
        .claim_touches(TouchClaim::on_start())
        .on_touch(touch)
        .on_press_down(|e: &PressEvent| {
            input(
                "press_down",
                InputEvent::PointerDown {
                    x: e.position.x.0 as f64,
                    y: e.position.y.0 as f64,
                    clicks: e.clicks,
                    modifiers: modifiers(e.modifiers),
                },
            )
        })
        .on_mouse_move(|e: &MouseEvent| {
            input(
                "mouse_move",
                InputEvent::PointerMove {
                    x: e.position.x.0 as f64,
                    y: e.position.y.0 as f64,
                    modifiers: modifiers(e.modifiers),
                },
            )
        })
        .on_wheel(|e: &WheelEvent| {
            let (dx, dy, mode) = match e.delta {
                WheelDelta::Points(p) => (p.x.0, p.y.0, WheelMode::Points),
                WheelDelta::Lines(p) => (p.x, p.y, WheelMode::Lines),
            };
            input(
                "wheel",
                InputEvent::Wheel {
                    x: e.position.x.0 as f64,
                    y: e.position.y.0 as f64,
                    dx: dx as f64,
                    dy: dy as f64,
                    mode,
                    modifiers: modifiers(e.modifiers),
                },
            );
        })
        .on_pinch(|e: &PinchEvent| {
            let phase = match e.phase {
                PinchPhase::Start => Phase::Start,
                PinchPhase::Move => Phase::Update,
                PinchPhase::End => Phase::End,
                _ => Phase::Cancel,
            };
            input(
                "pinch",
                InputEvent::Pinch {
                    x: e.position.x.0 as f64,
                    y: e.position.y.0 as f64,
                    delta: e.delta.0 as f64,
                    phase,
                },
            );
        })
        .on_key_down(|e: &KeyEvent| key(e, true))
        .on_key_up(|e: &KeyEvent| key(e, false))
        .on_blur(|| input("blur", InputEvent::PointerCancel))
}

#[test]
fn option_shortcuts_use_canvas_letters_only() {
    assert_eq!(canvas_key("å", "KeyA", true), "A");
    assert_eq!(canvas_key("◊", "KeyV", true), "V");
    assert_eq!(canvas_key("å", "KeyA", false), "å");
    assert_eq!(canvas_key("h", "", true), "h");
    assert_eq!(canvas_key("ArrowLeft", "ArrowLeft", true), "ArrowLeft");
}
