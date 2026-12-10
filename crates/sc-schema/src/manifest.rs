use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const SCHEMA_MODULE_V1: &str = "sc.module/1";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ModuleManifest {
    pub schema: String,
    pub catalog: String,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub kind: ModuleKind,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub up: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<[f32; 3]>,
    #[serde(default)]
    pub ports: Vec<PortDef>,
    #[serde(default)]
    pub routes: Vec<RouteDef>,
    #[serde(default)]
    pub ends: Vec<CableEndDef>,
    #[serde(default)]
    pub length: Option<f32>,
    #[serde(default)]
    pub radius: Option<f32>,
    #[serde(default)]
    pub surfaces: Vec<SurfaceDef>,
    #[serde(default)]
    pub buttons: Vec<ButtonDef>,
    #[serde(default)]
    pub parts: Vec<PartDef>,
    #[serde(default)]
    pub behavior: Option<BehaviorDef>,
    #[serde(default)]
    pub inspect: Option<InspectDef>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum ModuleKind {
    #[default]
    Module,
    Cable,
    Utility,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PortGender {
    Socket,
    Plug,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PortRole {
    Host,
    Device,
    Peer,
    Source,
    Sink,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PortDef {
    pub id: String,
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub position: Option<[f32; 3]>,
    #[serde(default)]
    pub normal: Option<[f32; 3]>,
    pub connector: String,
    pub gender: PortGender,
    pub role: PortRole,
    #[serde(default)]
    pub insert_depth: Option<f32>,
    #[serde(default)]
    pub snap_radius: Option<f32>,
    #[serde(default)]
    pub requires_state: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct RouteDef {
    pub from: String,
    pub to: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CableEndDef {
    #[serde(default)]
    pub id: Option<String>,
    pub connector: String,
    pub gender: PortGender,
    #[serde(default)]
    pub plug_model: Option<String>,
    #[serde(default)]
    pub insert_depth: Option<f32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SurfaceDef {
    pub id: String,
    pub node: String,
    #[serde(default)]
    pub layout: Option<String>,
    #[serde(default)]
    pub size: Option<[u32; 2]>,
    #[serde(default)]
    pub background: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ButtonDef {
    pub id: String,
    pub node: String,
    #[serde(default)]
    pub materials: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PartDef {
    Hinge {
        id: String,
        node: String,
        axis: [f32; 3],
        min_deg: f32,
        max_deg: f32,
        #[serde(default)]
        start: f32,
        #[serde(default)]
        grab: Vec<String>,
    },
    Press {
        id: String,
        node_prefix: String,
        axis: [f32; 3],
        travel_m: f32,
    },
}

impl PartDef {
    pub fn id(&self) -> &str {
        match self {
            Self::Hinge { id, .. } | Self::Press { id, .. } => id,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct BehaviorDef {
    #[serde(default)]
    pub vars: BTreeMap<String, serde_json::Value>,
    pub initial: String,
    pub states: BTreeMap<String, StateDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct StateDef {
    #[serde(default)]
    pub on_enter: Vec<ActionDef>,
    #[serde(default)]
    pub on: Vec<TransitionDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TransitionDef {
    pub event: String,
    #[serde(default)]
    pub when: Option<String>,
    #[serde(rename = "do", default)]
    pub actions: Vec<ActionDef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(untagged)]
pub enum ActionDef {
    Goto(GotoAction),
    Set(SetAction),
    Inc(IncAction),
    RandomWalk(RandomWalkAction),
    Timer(TimerAction),
    Emissive(EmissiveAction),
    MaterialDim(MaterialDimAction),
    PlayAnim(PlayAnimAction),
    ShowPanel(ShowPanelAction),
    Draw(DrawAction),
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct GotoAction {
    pub goto: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SetAction {
    pub set: String,
    pub to: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct IncAction {
    pub inc: String,
    #[serde(default)]
    pub by: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RandomWalkAction {
    pub random_walk: String,
    pub step: f64,
    pub min: f64,
    pub max: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TimerAction {
    pub timer: String,
    pub every: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EmissiveAction {
    pub emissive: String,
    pub value: f32,
    #[serde(default)]
    pub color: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MaterialDimAction {
    pub material_dim: String,
    pub value: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PlayAnimAction {
    pub play_anim: String,
    #[serde(default)]
    pub reverse: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ShowPanelAction {
    pub show_panel: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct DrawAction {
    pub draw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct InspectDef {
    pub title: String,
    #[serde(default)]
    pub specs: Vec<SpecItem>,
    #[serde(default)]
    pub parts: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SpecItem {
    pub label: String,
    pub value: Option<String>,
}
