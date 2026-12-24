use crate::*;

pub(crate) fn axis(mode: Constraint, pos: f64, size: f64, old: f64, new: f64) -> (f64, f64) {
    let delta = new - old;
    match mode {
        Constraint::Start => (pos, size),
        Constraint::End => (pos + delta, size),
        Constraint::Both => (pos, (size + delta).max(0.01)),
        Constraint::Center => (pos + delta / 2., size),
        Constraint::Scale => (pos * (new / old), (size * (new / old)).max(0.01)),
    }
}

impl Document {
    // Use the same immutable geometry for every step of a gesture, even when
    // returning to the original size or toggling Command halfway through.
    pub(crate) fn constrain_children(
        &mut self,
        previous: &Node,
        start: Option<&Document>,
        bypass: bool,
        rev: u64,
    ) -> ResultOf<()> {
        let parent = self.nodes[&previous.id].clone();
        let (NodeKind::Frame {
            children, layout, ..
        }
        | NodeKind::Instance {
            children, layout, ..
        }) = &parent.kind
        else {
            return Ok(());
        };
        let base = start
            .and_then(|d| d.nodes.get(&previous.id))
            .map_or(previous, AsRef::as_ref);
        if start.is_none() && (base.width, base.height) == (parent.width, parent.height) {
            return Ok(());
        }
        for id in children {
            let current = self.nodes[id].clone();
            if layout.is_some() && current.layout_positioning != LayoutPositioning::Absolute {
                continue;
            }
            let old = start.and_then(|d| d.nodes.get(id)).unwrap_or(&current);
            if old.source.is_some()
                && old.constraints != Constraints::default()
                && (bypass || start.is_some())
            {
                self.constraint_bypass(old, &parent, start, bypass, rev);
            }
            if bypass && start.is_none() {
                continue;
            }
            let (x, w) = axis(
                old.constraints.horizontal,
                old.x,
                old.width,
                base.width,
                if bypass {
                    base.width
                } else {
                    layout::bound(&parent, 0, parent.width)
                },
            );
            let (y, h) = axis(
                old.constraints.vertical,
                old.y,
                old.height,
                base.height,
                if bypass {
                    base.height
                } else {
                    layout::bound(&parent, 1, parent.height)
                },
            );
            let w = layout::bound(old, 0, w);
            let h = layout::bound(old, 1, h);
            if (x, y, w, h) == (current.x, current.y, current.width, current.height) {
                continue;
            }
            let n = &mut self.edit(id, rev).props;
            if matches!(old.kind, NodeKind::Path { .. }) {
                n.kind = old.kind.clone();
                (n.width, n.height) = (old.width, old.height);
                layout::resize_props(n, [w, h]);
            }
            (n.x, n.y, n.width, n.height) = (x, y, w, h);
            n.validate()?;
            if (w, h) != (current.width, current.height) {
                self.constrain_children(&current, start, bypass, rev)?;
            }
        }
        Ok(())
    }
}
