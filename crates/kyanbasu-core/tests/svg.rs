use kyanbasu_core::{svg::*, *};
fn input(s: &str) -> ImportSvg {
    ImportSvg {
        data: Some(s.into()),
        ..Default::default()
    }
}
struct Semantic;
impl OutlineProvider for Semantic {
    fn glyph(&mut self, _: &TextRun, _: &Glyph) -> Option<String> {
        panic!("semantic export")
    }
}

#[test]
fn security_precedes_skip_and_never_publishes() {
    let s = Session::new();
    for xml in [
        "<!DOCTYPE svg [<!ENTITY x 'ok'>]><svg>&x;</svg>".into(),
        "<svg><defs><script/></defs></svg>".into(),
        "<svg><use id=' #a' href='# #a'/></svg>".into(),
        "<svg><use id='#a' href='##a'/></svg>".into(),
        "<svg onload='bad'/>".into(),
        "<svg><foreignObject/></svg>".into(),
        "<svg><use href='https://example.org/a'/></svg>".into(),
        "<svg><image href='file:///etc/passwd'/></svg>".into(),
        "<svg><use href='java&#x73;cript:bad'/></svg>".into(),
        "<svg><g style='fill:url(//host/file)'/></svg>".into(),
        "<svg><defs><g id='a'><use href='#a'/></g></defs></svg>".into(),
        format!("<svg>{}</svg>", " ".repeat(8 << 20)),
        format!("<svg>{}</svg>", "<g/>".repeat(50_000)),
        format!("<svg>{}{}</svg>", "<g>".repeat(48), "</g>".repeat(48)),
        format!(
            "<svg>{}<rect id='r17'/></svg>",
            (0..17)
                .map(|i| format!("<use id='r{i}' href='#r{}'/>", i + 1))
                .collect::<String>()
        ),
    ] {
        let err = s.import_svg(Origin::Ui, input(&xml)).unwrap_err();
        assert!(
            matches!(err.kind,ErrorKind::Validation{ref path} if path.starts_with("svg.")),
            "{err:?}"
        );
    }
    assert_eq!(s.snapshot().rev, 0);
}

#[test]
fn ticket_checks_control_before_io_and_after_parse() {
    let s = Session::new();
    let origin = Origin::Agent {
        client: "panel".into(),
    };
    let path = || ImportSvg {
        path: Some("does-not-exist".into()),
        ..Default::default()
    };
    assert_eq!(
        s.import_svg(origin.clone(), path()).unwrap_err().kind,
        ErrorKind::NotInControl
    );
    s.acquire(AgentRef {
        id: "panel".into(),
        name: "Panel".into(),
        kind: AgentKind::Acp,
    })
    .unwrap();
    assert!(matches!(
        s.import_svg(Origin::Ui, path()).unwrap_err().kind,
        ErrorKind::AgentWorking { .. }
    ));
    assert_eq!(
        s.import_svg(origin.clone(), path()).unwrap_err().kind,
        ErrorKind::UserOnly
    );
    assert_eq!(
        s.write_svg("panel", std::path::Path::new("missing-dir/no.svg"), "")
            .unwrap_err()
            .kind,
        ErrorKind::UserOnly
    );
    let mut ticket = s
        .svg_ticket(origin, input("<svg width='10' height='10'/>"))
        .unwrap();
    let tree = ticket.prepare().unwrap();
    s.revoke().unwrap();
    assert_eq!(
        s.commit_prepared_svg(ticket, tree).unwrap_err().kind,
        ErrorKind::StoppedByUser
    );
    assert!(s.snapshot().document.nodes.is_empty());
}

#[test]
fn editable_svg_roundtrip() {
    let s = Session::new();
    let xml = r##"<svg width="320" height="200"><defs>
    <linearGradient id="a"><stop stop-color="red"/><stop offset="1" stop-color="blue"/></linearGradient>
    <radialGradient id="b"><stop stop-color="#abc"/><stop offset="100%" stop-color="blue"/></radialGradient>
    <clipPath id="c"><rect width="200" height="180" rx="4"/></clipPath>
    <circle id="dot" cx="30" cy="20" r="10"/></defs>
    <g clip-path="url(#c)"><rect width="60" height="40" rx="6" fill="url(#a)" transform="translate(100 20) rotate(20) scale(-1 1)" style="mix-blend-mode:multiply"/>
    <ellipse rx="15" ry="20" cx="90" cy="55" fill="url(#b)"/>
    <path d="M0 0L60 20L20 40Z" fill-rule="evenodd" stroke="red" stroke-dasharray="2 3" stroke-dashoffset="1"/>
    <text x="20" y="100">Ab<tspan font-weight="bold" font-style="italic" text-decoration="underline line-through" fill="red">Cd</tspan>😀</text>
    <use href="#dot" fill="green"/></g></svg>"##;
    let import = s.import_svg(Origin::Ui, input(xml)).unwrap();
    let check = |s: &Session| {
        let snap = s.snapshot();
        let nodes = || snap.document.nodes.values();
        let rect = nodes()
            .find(|n| matches!(n.kind, NodeKind::Rectangle))
            .unwrap();
        assert_eq!(rect.corner_radius, [6.; 4]);
        assert!(rect.flip_x && (rect.rotation - 20.).abs() < 0.001);
        assert_eq!(rect.blend_mode, BlendMode::Multiply);
        assert!(matches!(rect.fills[0], Paint::LinearGradient { .. }));
        assert!(nodes().any(|n| matches!(n.kind, NodeKind::Ellipse)
            && matches!(n.fills[0], Paint::RadialGradient { .. })));
        assert!(nodes().any(|n| matches!(
            n.kind,
            NodeKind::Path {
                fill_rule: FillRule::EvenOdd,
                ..
            }
        ) && n.stroke.as_ref().unwrap().dash == [2., 3.]));
        assert!(nodes().any(|n|matches!(&n.kind,NodeKind::Text{content,spans,..} if content=="AbCd😀" && spans[0].style.font_weight==Some(700) && spans[0].style.strikethrough==Some(true))));
        assert!(nodes().any(|n| matches!(
            n.kind,
            NodeKind::Frame {
                clip_content: true,
                ..
            }
        ) && n.corner_radius == [4.; 4]));
    };
    check(&s);
    s.dispatch(Origin::Ui, vec![Command::Undo], None).unwrap();
    assert!(s.snapshot().document.nodes.is_empty());
    s.dispatch(Origin::Ui, vec![Command::Redo], None).unwrap();
    assert!(s.node(&import.node_id).is_some());
    let export = || {
        export_svg(&s.snapshot(), None, None, false, &mut Semantic)
            .unwrap()
            .svg
    };
    let svg = export();
    assert_eq!(svg, export());
    for key in [
        "matrix(",
        "<clipPath",
        "<linearGradient",
        "<radialGradient",
        "<tspan",
        "stroke-dasharray",
        "mix-blend-mode",
    ] {
        assert!(svg.contains(key), "{key}");
    }
    let dest = Session::new();
    dest.import_svg(Origin::Ui, input(&svg)).unwrap();
    check(&dest);
}

#[test]
fn asymmetric_stacked_shapes_keep_effects_and_stroke_alignment() {
    let s = Session::new();
    let shadow = DropShadow {
        color: "#11223380".into(),
        x: 4.,
        y: 3.,
        spread: 2.,
        blur: 6.,
    };
    let effects: Vec<_> = [
        EffectKind::DropShadow {
            shadow: shadow.clone(),
        },
        EffectKind::InnerShadow { shadow },
        EffectKind::LayerBlur {
            blur: Blur { radius: 3. },
        },
        EffectKind::BackgroundBlur {
            blur: Blur { radius: 6. },
        },
    ]
    .into_iter()
    .enumerate()
    .map(|(i, kind)| Effect {
        id: format!("e{i}"),
        kind,
        visible: true,
    })
    .collect();
    for align in [StrokeAlign::Inside, StrokeAlign::Outside] {
        let node = NodeInit {
            corner_radius: [4., 8., 12., 16.],
            flip_y: true,
            rotation: 27.,
            effects: effects.clone(),
            fills: vec![
                Paint::Solid {
                    color: "#ff0011ff".into(),
                },
                Paint::Solid {
                    color: "#11223380".into(),
                },
            ],
            stroke: Some(Stroke {
                width: 3.,
                align,
                cap: StrokeCap::Round,
                join: StrokeJoin::Bevel,
                dash: vec![3., 5.],
                ..Default::default()
            }),
            ..Default::default()
        };
        let cmd = Command::CreateNode {
            id: None,
            page: None,
            parent: None,
            index: None,
            node: node.clone(),
        };
        let id = s
            .dispatch(Origin::Ui, vec![cmd], None)
            .unwrap()
            .created_ids
            .remove(0);
        let out = export_svg(&s.snapshot(), None, Some(&id), false, &mut Semantic).unwrap();
        for needle in [
            "<use ",
            "stroke-width=\"6\"",
            "<feMorphology",
            "<feGaussianBlur",
            "<feOffset",
            "<feComposite",
            "backdrop-filter",
            if align == StrokeAlign::Inside {
                "<clipPath"
            } else {
                "<mask"
            },
        ] {
            assert!(out.svg.contains(needle), "{needle}");
        }
        let dest = Session::new();
        dest.import_svg(Origin::Ui, input(&out.svg)).unwrap();
        let snap = dest.snapshot();
        let restored = snap
            .document
            .nodes
            .values()
            .find(|n| matches!(n.kind, NodeKind::Rectangle))
            .unwrap();
        assert_eq!(restored.effects, effects);
        assert_eq!(restored.stroke, node.stroke);
        assert_eq!(restored.fills, node.fills);
        assert_eq!(restored.corner_radius, node.corner_radius);
        assert!(restored.flip_y);
    }
}

#[test]
fn policy_warns_and_rejects_without_partial_edits() {
    let s = Session::new();
    let xml = "<svg><rect width='40' height='15' class='custom' filter='url(#glow)'/><unsupported/></svg>";
    let mut strict = input(xml);
    strict.policy = SvgPolicy::Strict;
    assert!(s.import_svg(Origin::Ui, strict).is_err());
    assert!(s.snapshot().document.nodes.is_empty());
    let result = s.import_svg(Origin::Ui, input(xml)).unwrap();
    for key in ["class", "filter", "unsupported"] {
        assert!(result.warnings.iter().any(|w| w.message.contains(key)));
    }
    assert_eq!(s.snapshot().document.nodes.len(), 2);
}
