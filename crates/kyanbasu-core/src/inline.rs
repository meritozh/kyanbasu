use crate::*;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Composition {
    pub text: String,
    pub cursor: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct TextEdit {
    pub node: NodeId,
    #[serde(skip)]
    pub(crate) base: history::Version,
    pub origin: Origin,
    pub anchor: usize,
    pub caret: usize,
    pub composition: Option<Composition>,
    pub created_empty: bool,
    pub pending: Option<crate::TextSpanStyle>,
    #[serde(skip)]
    pub(crate) selecting: bool,
}

#[derive(Clone, Debug)]
pub struct TextGeometry {
    pub transform: Affine,
    pub underline: Vec<Rect>,
    pub caret: Rect,
    pub selection: Vec<Rect>,
    pub preedit: Option<std::sync::Arc<TextLayout>>,
}

pub(crate) fn scalar_byte(text: &str, index: usize) -> usize {
    text.char_indices()
        .nth(index)
        .map_or(text.len(), |(i, _)| i)
}

impl Document {
    pub(crate) fn content(&self, id: &str) -> ResultOf<&str> {
        match &self.get(id)?.kind {
            NodeKind::Text { content, .. } => Ok(content),
            _ => Err(DispatchError::invalid("id", "expected text")),
        }
    }
}

pub(crate) fn text_busy() -> DispatchError {
    DispatchError::new(
        ErrorKind::Busy {
            gesture_label: "Edit text".into(),
        },
        "inline edit in progress",
    )
}

// AppKit and Parley can report scalar positions inside one extended cluster.
// Round in the direction of travel, and expand nonempty ranges outwards.
fn snap(text: &str, index: usize, forward: bool) -> usize {
    let mut start = 0;
    for end in crate::rich::stops(text) {
        if index <= end {
            return if forward || index == end { end } else { start };
        }
        start = end;
    }
    start
}

impl TextEdit {
    pub(crate) fn update(&mut self, doc: &Document, cmd: &Command) -> ResultOf<()> {
        match cmd {
            Command::SetTextSelection { anchor, caret } => {
                let text = doc.content(&self.node)?;
                require(*anchor.max(caret) <= text.chars().count(), "selection")?;
                let (anchor, caret) = if anchor == caret {
                    let pos = snap(text, *caret, *caret >= self.caret);
                    (pos, pos)
                } else {
                    (
                        snap(text, *anchor, anchor > caret),
                        snap(text, *caret, caret > anchor),
                    )
                };
                if (anchor, caret) != (self.anchor, self.caret) {
                    self.pending = None;
                }
                self.anchor = anchor;
                self.caret = caret;
            }
            Command::SetComposition { composition } => {
                if let Some(mark) = composition {
                    require(mark.cursor <= mark.text.chars().count(), "cursor")?;
                }
                self.composition.clone_from(composition);
            }
            Command::EditText { start, text, .. } => {
                self.caret = start
                    .checked_add(text.chars().count())
                    .ok_or_else(|| DispatchError::invalid("range", "caret overflow"))?;
                self.caret = snap(doc.content(&self.node)?, self.caret, true);
                self.anchor = self.caret;
                self.composition = None;
            }
            _ => unreachable!(),
        }
        Ok(())
    }

    pub(crate) fn empty(&self, doc: &Document) -> bool {
        self.created_empty && doc.content(&self.node).is_ok_and(str::is_empty)
    }
}
