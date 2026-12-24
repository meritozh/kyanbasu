use crate::{NodeId, NodeInit, NodePatch, PageId, PaintEdit, Point};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Origin {
    Ui,
    Input,
    Agent { client: String },
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case")]
#[schemars(extend("type" = "object"))]
pub enum Controller {
    #[default]
    User,
    Agent(AgentRef),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentRef {
    pub id: String,
    pub name: String,
    pub kind: AgentKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AgentKind {
    Acp,
    External,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    #[default]
    Select,
    Frame,
    Rectangle,
    Ellipse,
    Text,
    Pen,
    Hand,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SelectionMode {
    #[default]
    Replace,
    Add,
    Toggle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Align {
    Left, Center, Right, Top, Middle, Bottom,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AlignTarget { Selection, Parent }
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DistributionAxis { Horizontal, Vertical }

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub meta: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WheelMode {
    Points,
    Lines,
    Pages,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Start,
    Update,
    End,
    Cancel,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum InputEvent {
    PointerDown {
        x: f64,
        y: f64,
        clicks: u32,
        #[serde(default)]
        modifiers: Modifiers,
    },
    PointerMove {
        x: f64,
        y: f64,
        #[serde(default)]
        modifiers: Modifiers,
    },
    PointerUp {
        x: f64,
        y: f64,
    },
    #[serde(deserialize_with = "crate::model::no_fields")]
    PointerCancel,
    Hover {
        x: f64,
        y: f64,
    },
    Wheel {
        x: f64,
        y: f64,
        dx: f64,
        dy: f64,
        mode: WheelMode,
        #[serde(default)]
        modifiers: Modifiers,
    },
    Pinch {
        x: f64,
        y: f64,
        delta: f64,
        phase: Phase,
    },
    Key {
        key: String,
        down: bool,
        #[serde(default)]
        modifiers: Modifiers,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PathOp {
    Insert { subpath: usize, index: usize, point: Point },
    Move { subpath: usize, index: usize, point: Point },
    SetHandles { subpath: usize, index: usize, incoming: Option<Point>, outgoing: Option<Point> },
    Delete { subpath: usize, index: usize },
    Close { subpath: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BooleanOp { Union, Subtract, Intersect, Exclude }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    CreateVariableCollection { collection: crate::VariableCollection },
    UpdateVariableCollection { collection: crate::VariableCollection },
    DeleteVariableCollection { id: crate::CollectionId },
    UpsertVariable { variable: crate::Variable },
    DeleteVariable { id: crate::VariableId },
    SetModeOverride { target: crate::ModeTarget, collection: crate::CollectionId, mode: Option<crate::ModeId> },
    BindVariable { ids: Vec<NodeId>, target: crate::BindTarget, variable: crate::VariableId },
    UnbindVariable { ids: Vec<NodeId>, target: crate::BindTarget },
    SetActivePage {
        id: PageId,
    },
    CreatePage {
        id: Option<PageId>,
        name: Option<String>,
        index: Option<usize>,
        background: Option<String>,
    },
    RenamePage {
        id: PageId,
        name: String,
    },
    ReorderPage {
        id: PageId,
        index: usize,
    },
    DuplicatePage {
        id: PageId,
        new_id: Option<PageId>,
        name: Option<String>,
    },
    DeletePage {
        id: PageId,
    },
    SetLayoutGrids { id: NodeId, grids: Vec<crate::LayoutGrid> },
    SetPageGuides { id: PageId, guides: Vec<crate::RulerGuide> },
    SetViewOptions {
        snapping: Option<bool>,
        smart_guides: Option<bool>,
        snap_grids: Option<bool>,
        show_rulers: Option<bool>,
        show_layout_grids: Option<bool>,
    },
    SetPageBackground {
        id: PageId,
        color: Option<String>,
    },
    CreateComponentSet {
        ids: Vec<NodeId>, id: Option<NodeId>, name: Option<String>, description: Option<String>,
        axes: Option<Vec<crate::VariantAxis>>,
    },
    UpdateComponentSet {
        id: NodeId, description: Option<String>, variant_axes: Option<Vec<crate::VariantAxis>>,
        default_variant: Option<NodeId>,
    },
    DeleteComponentSet { id: NodeId },
    DefineComponentProperty { component: NodeId, id: Option<crate::PropId>, prop: crate::ComponentPropDef },
    RemoveComponentProperty { component: NodeId, prop_id: crate::PropId },
    SetInstanceVariant {
        id: NodeId, values: std::collections::BTreeMap<String, String>,
        #[serde(default)] on_unmapped: crate::OnUnmapped,
    },
    SetInstanceProperty { id: NodeId, prop_id: crate::PropId, value: crate::ComponentPropValue },
    ResetInstanceProperties { id: NodeId, prop_ids: Option<Vec<crate::PropId>> },
    CreateComponent {
        ids: Vec<NodeId>,
        id: Option<NodeId>,
        name: Option<String>,
        description: Option<String>,
    },
    CreateInstance {
        page: Option<PageId>,
        component: NodeId,
        parent: Option<NodeId>,
        index: Option<usize>,
        x: f64,
        y: f64,
        id: Option<NodeId>,
        name: Option<String>,
    },
    DetachInstance {
        ids: Vec<NodeId>,
    },
    ResetOverrides {
        ids: Vec<NodeId>,
        fields: Option<Vec<crate::OverrideField>>,
    },
    #[doc(hidden)]
    #[serde(skip)]
    #[schemars(skip)]
    SetControl(Controller),
    CreateNode {
        page: Option<PageId>,
        id: Option<NodeId>,
        parent: Option<NodeId>,
        index: Option<usize>,
        #[serde(deserialize_with = "create_props")]
        node: NodeInit,
    },
    BeginTextEdit { id: NodeId, #[serde(default)] created_empty: bool },
    EndTextEdit { commit: bool },
    FormatText { id: NodeId, start: usize, end: usize, style: crate::TextSpanStyle },
    EditText { id: NodeId, start: usize, end: usize, text: String },
    SetTextSelection { anchor: usize, caret: usize },
    SetComposition { composition: Option<crate::Composition> },
    EditPath { id: NodeId, ops: Vec<PathOp> },
    FlattenNodes { ids: Vec<NodeId> },
    BooleanNodes { ids: Vec<NodeId>, op: BooleanOp, id: Option<NodeId>, name: Option<String> },
    DeleteNodes {
        ids: Vec<NodeId>,
    },
    UpdateNode {
        id: NodeId,
        patch: NodePatch,
        #[serde(default)]
        ignore_constraints: bool,
    },
    SetExportPresets { id: NodeId, presets: Vec<crate::ExportPreset> },
    SetEffects { id: NodeId, effects: Vec<crate::Effect> },
    EditPaint {
        id: NodeId,
        edit: PaintEdit,
    },
    MoveNodes {
        page: Option<PageId>,
        ids: Vec<NodeId>,
        parent: Option<NodeId>,
        index: Option<usize>,
        #[serde(default = "preserve_world_default")]
        preserve_world: bool,
    },
    FlipNodes { ids: Vec<NodeId>, axis: crate::Axis },
    SetConstraints { ids: Vec<NodeId>, horizontal: crate::Constraint, vertical: crate::Constraint },
    RotateNodes {
        ids: Vec<NodeId>,
        by: f64,
        pivot: Option<Point>,
    },
    GroupNodes { ids: Vec<NodeId>, id: Option<NodeId>, name: Option<String> },
    UngroupNodes { ids: Vec<NodeId> },
    AlignNodes { ids: Vec<NodeId>, align: Align, to: Option<AlignTarget> },
    DistributeNodes { ids: Vec<NodeId>, axis: DistributionAxis, spacing: Option<f64> },
    PasteNodes {
        fragment: String,
        page: Option<PageId>,
        parent: Option<NodeId>,
        at: Option<Point>,
        offset: Option<Point>,
    },
    BringToFront { ids: Vec<NodeId> },
    BringForward { ids: Vec<NodeId> },
    SendBackward { ids: Vec<NodeId> },
    SendToBack { ids: Vec<NodeId> },
    DuplicateNodes {
        ids: Vec<NodeId>,
    },
    SetDocumentName {
        name: String,
    },
    SetSelection {
        ids: Vec<NodeId>,
        #[serde(default)]
        mode: SelectionMode,
    },
    SetHover {
        id: Option<NodeId>,
    },
    SetTool {
        tool: Tool,
    },
    SetCamera {
        x: f64,
        y: f64,
        zoom: f64,
    },
    ZoomToFit {
        ids: Option<Vec<NodeId>>,
    },
    SetViewportSize {
        width: f64,
        height: f64,
    },
    SetLayerExpanded {
        ids: Vec<NodeId>,
        expanded: bool,
    },
    BeginGesture {
        label: String,
    },
    #[serde(deserialize_with = "crate::model::no_fields")]
    CommitGesture,
    #[serde(deserialize_with = "crate::model::no_fields")]
    CancelGesture,
    Input {
        event: InputEvent,
    },
    #[serde(deserialize_with = "crate::model::no_fields")]
    Undo,
    #[serde(deserialize_with = "crate::model::no_fields")]
    Redo,
    #[serde(deserialize_with = "crate::model::no_fields")]
    NewDocument,
    Open {
        path: PathBuf,
    },
    Save {
        path: Option<PathBuf>,
    },
}
fn preserve_world_default() -> bool {
    true
}

impl Command {
    pub(crate) fn standalone(&self) -> bool {
        matches!(
            self,
            Self::Undo | Self::Redo | Self::NewDocument | Self::Open { .. } | Self::Save { .. }
        )
    }
    pub(crate) fn editor_only(&self) -> bool {
        self.changes_view()
            || matches!(
                self,
                Self::SetActivePage { .. }
                    | Self::SetTool { .. }
                    | Self::SetTextSelection { .. }
                    | Self::SetComposition { .. }
            )
    }
    pub(crate) fn view_only(&self) -> bool {
        self.changes_view() || matches!(self, Self::Save { .. })
    }
    fn changes_view(&self) -> bool {
        matches!(
            self,
            Self::SetSelection { .. }
                | Self::SetHover { .. }
                | Self::SetViewOptions { .. }
                | Self::SetCamera { .. }
                | Self::ZoomToFit { .. }
                | Self::SetViewportSize { .. }
                | Self::SetLayerExpanded { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DispatchOk {
    pub rev: u64,
    pub seq: u64,
    #[serde(default)]
    pub detached_count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    pub created_ids: Vec<NodeId>,
    pub changed_ids: Vec<NodeId>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    NotFound,
    Locked,
    InvalidParent,
    DuplicateId,
    Validation { path: String },
    StaleRevision,
    Busy { gesture_label: String },
    AgentWorking { agent: AgentRef },
    NotInControl,
    StoppedByUser,
    UserOnly,
    NoActiveGesture,
    Io,
    NotImplemented,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DispatchError {
    pub index: usize,
    pub kind: ErrorKind,
    pub message: String,
}
impl DispatchError {
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Self {
            index: 0,
            kind,
            message: message.into(),
        }
    }
    pub(crate) fn invalid(path: &str, message: impl Into<String>) -> Self {
        Self::new(ErrorKind::Validation { path: path.into() }, message)
    }
    pub(crate) fn at(mut self, index: usize) -> Self {
        self.index = index;
        self
    }
}
impl std::fmt::Display for DispatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "command {} ({:?}): {}",
            self.index, self.kind, self.message
        )
    }
}
impl std::error::Error for DispatchError {}
pub(crate) type ResultOf<T> = Result<T, DispatchError>;
pub(crate) fn require(ok: bool, path: &str) -> ResultOf<()> {
    if ok {
        Ok(())
    } else {
        Err(DispatchError::invalid(path, format!("invalid {path}")))
    }
}

#[test]
fn inline_editor_commands_are_controller_only() {
    for command in [
        Command::SetComposition { composition: None },
        Command::SetTextSelection { anchor: 0, caret: 0 },
    ] {
        assert!(command.editor_only());
        assert!(!command.view_only());
    }
    for command in [
        Command::BeginTextEdit { id: "t".into(), created_empty: false },
        Command::FormatText { id: "t".into(), start: 0, end: 1, style: Default::default() },
        Command::EditText { id: "t".into(), start: 0, end: 0, text: String::new() },
        Command::EndTextEdit { commit: true },
    ] {
        assert!(!command.editor_only());
        assert!(!command.view_only());
    }
}

// A container with explicit Normal opts into isolation. Only default an omitted mode.
fn create_props<'de, D: serde::Deserializer<'de>>(d: D) -> Result<NodeInit, D::Error> {
    let mut node = serde_json::Value::deserialize(d)?;
    if matches!(node["kind"].as_str(), Some("frame" | "group" | "instance"))
        && node.get("blend_mode").is_none()
    {
        node["blend_mode"] = "pass_through".into();
    }
    serde_json::from_value(node).map_err(serde::de::Error::custom)
}
