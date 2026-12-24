use kyanbasu_core::*;
use serde_json::{Value, json};
use std::{fs, sync::Arc};

fn run(s: &Session, cmd: Value) -> Result<DispatchOk, DispatchError> {
    s.dispatch(Origin::Ui, vec![serde_json::from_value(cmd).unwrap()], None)
}

fn png(width: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, 1);
    encoder.set_color(png::ColorType::Rgba);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&[255, 100, 42, 128].repeat(width as usize))
        .unwrap();
    bytes
}
const JPEG: &[u8] = include_bytes!("fixtures/red.jpg");

// Compare every legacy field while checking the new effect IDs and payloads.
fn assert_migrated_children(current: &Value, old: &Value) {
    let mut current = current.clone();
    let nodes = current.as_array_mut().unwrap();
    assert_eq!(nodes.len(), old.as_array().unwrap().len());
    for (i, node) in nodes.iter_mut().enumerate() {
        if node.get("children").is_some() {
            assert_migrated_children(&node["children"], &old[i]["children"]);
            node["children"] = old[i]["children"].clone();
        }
        let obj = node.as_object_mut().unwrap();
        assert_eq!(obj.remove("export_presets"), Some(json!([])));
        if obj["kind"] == "text" {
            assert_eq!(obj.remove("spans"), Some(json!([])));
            for flag in ["italic", "underline", "strikethrough"] {
                assert_eq!(obj.remove(flag), Some(json!(false)));
            }
        }
        for key in ["blend_mode", "constraints", "layout_grids"] {
            obj.remove(key);
        }
        obj.insert("shadow".into(), Value::Null);
        if let Some(effects) = obj.remove("effects") {
            for fx in effects.as_array().unwrap() {
                let (field, id, data) = match fx["kind"].as_str().unwrap() {
                    "layer_blur" => ("layer_blur", "legacy_layer_blur", "blur"),
                    "background_blur" => ("background_blur", "legacy_bg_blur", "blur"),
                    "drop_shadow" => ("shadow", "legacy_shadow", "shadow"),
                    _ => panic!("unexpected migrated effect {fx}"),
                };
                assert_eq!(fx["id"], id);
                let mut legacy = fx[data].clone();
                legacy["visible"] = fx["visible"].clone();
                obj.insert(field.into(), legacy);
            }
        }
        assert_eq!(*node, old[i]);
    }
}

#[test]
fn v3_ring_survives_migration_and_roundtrip() {
    let s = Session::new();
    let path = "tests/fixtures/m1b-v3.kyan";
    let old: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(old["version"], 3);
    run(&s, json!({"type":"open","path":path})).unwrap();
    let before = s.snapshot();
    assert_eq!(before.document.version, 8);
    let ring = &before.document.nodes["ring"];
    assert!(matches!(
        ring.kind,
        NodeKind::Path {
            fill_rule: FillRule::EvenOdd,
            ..
        }
    ));
    assert!(matches!(ring.fills[0], Paint::RadialGradient { .. }));
    assert_eq!(ring.stroke.as_ref().unwrap().dash, [5., 3.]);
    assert!(ring.effects.is_empty());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("v7.kyan");
    run(&s, json!({"type":"save","path":path})).unwrap();
    let new: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(new.get("images").is_none());
    assert_migrated_children(
        &new["document"]["pages"][0]["children"],
        &old["document"]["children"],
    );
    run(&s, json!({"type":"open","path":path})).unwrap();
    assert_eq!(before.document, s.snapshot().document);
}

#[test]
fn codecs_and_limits() {
    let store = ImageStore::default();
    let hash = store.insert(png(1)).unwrap();
    let data = store.get(&hash).unwrap();
    assert_eq!(data.rgba, [128, 50, 21, 128]);
    assert!(Arc::ptr_eq(
        &data,
        &store.get(&store.insert(png(1)).unwrap()).unwrap()
    ));
    let jpg = store.get(&store.insert(JPEG.to_vec()).unwrap()).unwrap();
    assert_eq!((jpg.width, jpg.height), (2, 1));
    assert!(
        jpg.rgba
            .chunks_exact(4)
            .all(|p| p[0] > 240 && p[1] < 10 && p[2] < 10 && p[3] == 255)
    );
    assert_eq!(
        store.insert(b"GIF89a".to_vec()).unwrap_err().kind,
        ErrorKind::Validation {
            path: "image.format".into()
        }
    );
    assert!(store.insert(vec![0; MAX_IMAGE_BYTES + 1]).is_err());
    assert!(store.insert(png(8192)).is_ok());
    assert!(store.insert(png(8193)).is_err());
    for bytes in [JPEG[..30].to_vec(), png(1)[..40].to_vec()] {
        assert!(store.insert(bytes).is_err());
    }
}

#[test]
fn embedded_images_are_file_local_and_history_reachable() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("embedded.kyan");
    let s = Session::new();
    let h = s.images().insert(png(1)).unwrap();
    let unused = s.images().insert(JPEG.to_vec()).unwrap();
    let paint = json!({"type":"image","image":h});
    let create =
        json!({"type":"create_node","id":"r","node":{"kind":"rectangle","fills":[paint,paint]}});
    assert!(run(&Session::new(), create.clone()).is_err());
    run(&s, create).unwrap();
    let save = |present: bool| {
        run(&s, json!({"type":"save","path":path})).unwrap();
        let file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert!(s.images().get(&unused).is_none());
        assert!(s.images().get(&h).is_some());
        assert_eq!(
            file["images"].as_object().map_or(0, |table| table.len()),
            usize::from(present)
        );
        assert!(file["images"].get(&unused).is_none());
        assert_eq!(file["images"][&h].is_string(), present);
        file
    };
    run(&s, json!({"type":"undo"})).unwrap();
    save(false);
    run(&s, json!({"type":"redo"})).unwrap();
    let file = save(true);
    let reopened = Session::new();
    let open = json!({"type":"open","path":path});
    run(&reopened, open.clone()).unwrap();
    assert_eq!(reopened.snapshot().document, s.snapshot().document);
    assert_eq!(reopened.images().get(&h).unwrap().encoded, png(1));
    run(&s, json!({"type":"delete_nodes","ids":["r"]})).unwrap();
    save(false);
    run(&s, json!({"type":"undo"})).unwrap();
    assert_eq!(s.snapshot().document, reopened.snapshot().document);
    let before = reopened.snapshot();
    for table in [
        json!({}),
        json!({h.clone():"!"}),
        json!({h.clone():"YWJj"}),
        json!({unused:file["images"][&h]}),
    ] {
        let mut bad = file.clone();
        bad["images"] = table;
        fs::write(&path, serde_json::to_vec(&bad).unwrap()).unwrap();
        assert!(run(&reopened, open.clone()).is_err());
        assert_eq!(before.document, reopened.snapshot().document);
    }
}

#[test]
fn effects_patch_and_rotated_visual_bounds() {
    let s = Session::new();
    let shadow = json!({"color":"#000000ff","x":4,"y":2,"blur":6,"spread":1});
    run(&s,json!({"type":"create_node","id":"t","node":{"kind":"text","content":"abc","effects":[{"kind":"drop_shadow","id":"s","visible":true,"shadow":shadow}]}})).unwrap();
    run(&s,json!({"type":"create_node","id":"r","node":{"kind":"rectangle","rotation":90,"stroke":Stroke::default(),"effects":[{"kind":"drop_shadow","id":"s","visible":true,"shadow":shadow},{"id":"l","kind":"layer_blur","visible":true,"blur":{"radius":4}},{"id":"b","kind":"background_blur","visible":true,"blur":{"radius":256}}]}})).unwrap();
    let snap = s.snapshot();
    let r = snap.node("r").unwrap().bounds;
    let v = snap.visual_bounds("r").unwrap();
    assert_eq!((v.width - r.width, v.height - r.height), (37., 41.));
    let patch = |p: Value| run(&s, json!({"type":"update_node","id":"r","patch":p}));
    for key in ["background_blur", "layer_blur"] {
        for radius in [-1, 257] {
            assert_eq!(
                patch(json!({"effects":[{"id":"b","kind":key,"visible":true,"blur":{"radius":radius}}]})).unwrap_err().kind,
                ErrorKind::Validation { path: "effects.blur".into() }
            );
        }
    }
    patch(json!({"effects":[],"stroke":null})).unwrap();
    assert_eq!(s.snapshot().visual_bounds("r"), Some(r));
}

#[test]
fn paint_and_group_validation() {
    let hash = format!("sha256:{}", "a".repeat(64));
    let mut n = NodeInit::default();
    for (image, opacity, transform) in [
        (hash.to_uppercase(), 1., None),
        (hash[..70].to_string(), 1., None),
        (hash.clone(), 1.1, None),
        (hash.clone(), 1., Some([f64::NAN; 6])),
    ] {
        n.fills = vec![Paint::Image {
            image,
            opacity,
            transform,
            scale_mode: ImageScaleMode::Crop,
        }];
        assert!(n.validate().is_err());
    }
    n.fills.clear();
    n.kind = NodeKind::Group { children: vec![] };
    let blur = Blur { radius: 1. };
    n.effects.push(Effect { id: "blur".into(), visible: true, kind: EffectKind::LayerBlur { blur } });
    assert!(n.validate().is_ok());
    n.effects[0].kind = EffectKind::BackgroundBlur { blur };
    assert!(n.validate().is_err());
    let shadow: DropShadow = serde_json::from_value(json!({"x":0,"y":0,"blur":1,"spread":0,"color":"#000000ff"})).unwrap();
    n.effects[0].kind = EffectKind::DropShadow { shadow: shadow.clone() };
    assert!(n.validate().is_err());
    n.effects[0].kind = EffectKind::InnerShadow { shadow };
    assert!(n.validate().is_err());
}

#[test]
fn visual_bounds_include_path_miter_and_group_blur() {
    let s = Session::new();
    run(
        &s,
        json!({"type":"open","path":"tests/fixtures/m1b-v3.kyan"}),
    )
    .unwrap();
    let snap = s.snapshot();
    let ring = snap.visual_bounds("ring").unwrap();
    assert_eq!(ring.width, snap.node("ring").unwrap().bounds.width + 3.);
    run(&s, json!({"type":"group_nodes","ids":["ring"],"id":"g"})).unwrap();
    run(
        &s,
        json!({"type":"update_node","id":"g","patch":{"effects":[{"id":"l","kind":"layer_blur","visible":true,"blur":{"radius":10}}]}}),
    )
    .unwrap();
    assert_eq!(
        s.snapshot().visual_bounds("g").unwrap().width,
        ring.width + 30.
    );
    run(
        &s,
        json!({"type":"update_node","id":"g","patch":{"effects":[{"id":"l","kind":"layer_blur","visible":false,"blur":{"radius":10}}]}}),
    )
    .unwrap();
    assert_eq!(s.snapshot().visual_bounds("g").unwrap(), ring);
}

#[test]
fn centered_mesh_strokes_include_miters_even_with_inside_alignment() {
    for mut node in [
        json!({"kind":"path","path":"M0 0H50V50Z"}),
        json!({"kind":"rectangle"}),
    ] {
        let mut stroke = Stroke {
            width: 8.,
            join: StrokeJoin::Miter,
            miter_limit: 3.,
            ..Default::default()
        };
        if node["kind"] == "rectangle" {
            stroke.dash = vec![8., 4.];
        }
        for align in [StrokeAlign::Center, StrokeAlign::Inside] {
            let session = Session::new();
            stroke.align = align;
            node["stroke"] = json!(stroke);
            run(&session, json!({"type":"create_node","id":"r","node":node})).unwrap();
            let snap = session.snapshot();
            let bounds = snap.node("r").unwrap().bounds;
            let visual = snap.visual_bounds("r").unwrap();
            assert_eq!(visual.x, bounds.x - 12.);
            assert_eq!(visual.width, bounds.width + 24.);
        }
    }
}

#[test]
fn jpeg_header_limits_report_dimensions() {
    let store = ImageStore::default();
    let sof = JPEG.windows(2).position(|m| m == [0xff, 0xc0]).unwrap();
    for offset in [sof + 5, sof + 7] {
        let mut bytes = JPEG.to_vec();
        bytes[offset..offset + 2].copy_from_slice(&8193u16.to_be_bytes());
        assert_eq!(
            store.insert(bytes).unwrap_err().kind,
            ErrorKind::Validation {
                path: "image.dimensions".into()
            }
        );
    }
    assert_eq!(
        store.insert(JPEG[..30].to_vec()).unwrap_err().kind,
        ErrorKind::Validation {
            path: "image.data".into()
        }
    );
}

#[test]
fn image_color_edits_and_transform_validation() {
    let s = Session::new();
    let hash = s.images().insert(png(1)).unwrap();
    let mut paint = json!({"type":"image","image":hash});
    run(&s,json!({"type":"create_node","id":"r","node":{"kind":"rectangle","fills":[paint],"stroke":{"paint":paint,"width":1,"align":"center"}}})).unwrap();
    for edit in [
        json!({"stroke_color":"#ffffffff"}),
        json!({"fill_color":{"index":0,"end":false,"color":"#ffffffff"}}),
    ] {
        let error = run(&s, json!({"type":"edit_paint","id":"r","edit":edit})).unwrap_err();
        assert_eq!(
            error.kind,
            ErrorKind::Validation {
                path: "paint".into()
            }
        );
        assert_eq!(error.message, "image paint has no editable color stops");
    }
    paint["transform"] = json!([1, 0, 0, 1, 1e100, 0]);
    let error = run(
        &s,
        json!({"type":"update_node","id":"r","patch":{"fills":[paint]}}),
    )
    .unwrap_err();
    assert_eq!(
        error.kind,
        ErrorKind::Validation {
            path: "image.transform".into()
        }
    );
    run(
        &s,
        json!({"type":"edit_paint","id":"r","edit":{"fill_mode":{"index":0,"mode":"solid"}}}),
    )
    .unwrap();
    assert_eq!(
        json!(s.node("r").unwrap().node.fills[0]),
        json!({"type":"solid","color":"#222233ff"})
    );
}

#[test]
fn m1d_v5_opens_and_roundtrips_node_by_node() {
    let s = Session::new();
    let path = "tests/fixtures/m1d-v5.kyan";
    let frozen: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(frozen["version"], 5);
    run(&s, json!({"type":"open","path":path})).unwrap();
    let before = s.snapshot();
    let dir = tempfile::tempdir().unwrap();
    let saved = dir.path().join("roundtrip.kyan");
    run(&s, json!({"type":"save","path":saved})).unwrap();
    let written: Value = serde_json::from_slice(&fs::read(&saved).unwrap()).unwrap();
    assert_eq!(written["images"], frozen["images"]);
    assert_migrated_children(
        &written["document"]["pages"][0]["children"],
        &frozen["document"]["children"],
    );
    let reopened = Session::new();
    run(&reopened, json!({"type":"open","path":saved})).unwrap();
    let after = reopened.snapshot();
    assert_eq!(before.document.nodes.len(), after.document.nodes.len());
    for (id, node) in &before.document.nodes {
        assert_eq!(node, &after.document.nodes[id], "{id}");
    }
}

fn image_agent() -> AgentRef {
    AgentRef {
        id: "worker".into(),
        name: "Image worker".into(),
        kind: AgentKind::External,
    }
}

#[test]
fn stop_and_save_between_decode_and_commit_cannot_publish_or_prune_a_pending_blob() {
    use std::sync::Barrier;
    let s = Session::new();
    s.acquire(image_agent()).unwrap();
    let mut ticket = s
        .image_ticket(
            Origin::Agent {
                client: image_agent().id,
            },
            ImportImage {
                path: Some("tests/fixtures/red.jpg".into()),
                ..Default::default()
            },
            None,
        )
        .unwrap();
    let barrier = Barrier::new(2);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("stopped.kyan");
    std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let prepared = ticket.prepare().unwrap();
            let hash = prepared.hash.clone();
            barrier.wait();
            barrier.wait();
            assert!(s.commit_prepared_image(ticket, prepared).is_err());
            assert!(s.images().get(&hash).is_none());
        });
        barrier.wait();
        let hash = ImageStore::prepare(JPEG.to_vec()).unwrap().hash;
        let pending = s.images().get(&hash);
        s.revoke().unwrap();
        run(&s, json!({"type":"save","path":path})).unwrap();
        barrier.wait();
        worker.join().unwrap();
        assert!(pending.is_none());
    });
    assert!(s.snapshot().document.nodes.is_empty());
}

#[test]
fn image_tickets_reject_new_open_control_round_trip_and_invalid_parent_without_leaks() {
    let s = Session::new();
    for case in ["new", "open", "transfer", "page", "parent"] {
        let input = ImportImage {
            parent: (case == "parent").then(|| "missing".into()),
            ..Default::default()
        };
        let ticket = s.image_ticket(Origin::Ui, input, None).unwrap();
        let prepared = ImageStore::prepare(png(7)).unwrap();
        let hash = prepared.hash.clone();
        match case {
            "new" => {
                run(&s, json!({"type":"new_document"})).unwrap();
            }
            "open" => {
                run(
                    &s,
                    json!({"type":"open","path":"tests/fixtures/m1b-v3.kyan"}),
                )
                .unwrap();
            }
            "page" => {
                run(&s, json!({"type":"create_page","id":"target"})).unwrap();
                run(&s, json!({"type":"set_active_page","id":"target"})).unwrap();
            }
            "transfer" => {
                s.acquire(image_agent()).unwrap();
                s.release("worker").unwrap();
            }
            _ => {}
        }
        let before = s.snapshot();
        let err = s.commit_prepared_image(ticket, prepared).unwrap_err();
        if case != "parent" {
            assert_eq!(err.kind, ErrorKind::StaleRevision);
        }
        assert_eq!(before.seq, s.snapshot().seq);
        assert!(s.images().get(&hash).is_none());
    }
}

#[test]
fn replacement_rechecks_the_selection_and_fill_revision() {
    let s = Session::new();
    let id = s
        .import_image(
            Origin::Ui,
            ImportImage {
                path: Some("tests/fixtures/red.jpg".into()),
                ..Default::default()
            },
        )
        .unwrap()
        .node_id;
    for command in [
        json!({"type":"update_node","id":id,"patch":{"fills":[]}}),
        json!({"type":"set_selection","ids":[]}),
    ] {
        let ticket = s
            .image_ticket(
                Origin::Ui,
                ImportImage::default(),
                Some((vec![id.clone()], 0)),
            )
            .unwrap();
        let prepared = ImageStore::prepare(png(2)).unwrap();
        let hash = prepared.hash.clone();
        run(&s, command).unwrap();
        assert_eq!(
            s.commit_prepared_image(ticket, prepared).unwrap_err().kind,
            ErrorKind::StaleRevision
        );
        assert!(s.images().get(&hash).is_none());
    }
}

#[test]
fn import_on_inactive_page_keeps_selection_and_projects_the_image() {
    let s = Session::new();
    run(&s, json!({"type":"create_page","id":"images"})).unwrap();
    let input = ImportImage {
        page: Some("images".into()),
        ..Default::default()
    };
    let ticket = s.image_ticket(Origin::Ui, input, None).unwrap();
    let prepared = ImageStore::prepare(png(7)).unwrap();
    let imported = s.commit_prepared_image(ticket, prepared).unwrap();
    assert!(s.editor_state().selection.is_empty());
    assert!(s.snapshot().display_list.is_empty());
    let page = s.page_snapshot(Some("images")).unwrap();
    assert_eq!(page.display_list[0].node.id, imported.node_id);
    assert_eq!(page.images[&imported.image].width, 7);
}

#[cfg(unix)]
#[test]
fn drop_skips_links_directories_and_corrupt_files_and_rechecks_control() {
    let s = Session::new();
    let dir = tempfile::tempdir().unwrap();
    let image = dir.path().join("real.jpg");
    let link = dir.path().join("link.jpg");
    let bad = dir.path().join("bad.png");
    fs::write(&image, JPEG).unwrap();
    fs::write(&bad, b"bad").unwrap();
    std::os::unix::fs::symlink(&image, &link).unwrap();
    let ticket = || s.image_ticket(Origin::Ui, ImportImage::default(), None).unwrap();
    let at = Point { x: 14., y: 32. };
    let stale = ticket();
    s.acquire(image_agent()).unwrap();
    s.revoke();
    assert_eq!(s.drop_images(stale, vec![image.clone()], at).unwrap_err().kind, ErrorKind::StaleRevision);
    assert!(s.snapshot().document.nodes.is_empty());
    s.drop_images(ticket(), vec![link, bad, dir.path().into(), image], at).unwrap();
    let snapshot = s.snapshot();
    assert_eq!(snapshot.document.nodes.len(), 1);
    let node = &snapshot.document.nodes[&snapshot.state.selection[0]];
    assert_eq!((node.x, node.y), (at.x, at.y));
}
