use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub const SCHEMA_SCENE_V1: &str = "sc.scene/1";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SceneDef {
    pub schema: String,
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub instances: Vec<SceneInstance>,
    #[serde(default)]
    pub connections: Vec<SceneConnection>,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct SceneInstance {
    pub instance_id: String,
    pub module_id: String,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation_euler: [f32; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SceneConnection {
    pub from_instance: String,
    pub from_port: String,
    pub to_instance: String,
    pub to_port: String,
}
