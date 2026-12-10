pub mod catalog;
pub mod manifest;
pub mod scene;
pub mod validate;

pub use catalog::{default_catalog_2026_11, Catalog, ConnectorTypeDef, CATALOG_VERSION_2026_11};
pub use manifest::{
    ActionDef, BehaviorDef, ButtonDef, CableEndDef, InspectDef, ModuleKind, ModuleManifest,
    PartDef, PortDef, PortGender, PortRole, RouteDef, SpecItem, StateDef, SurfaceDef,
    TransitionDef, SCHEMA_MODULE_V1,
};
pub use scene::{SceneConnection, SceneDef, SceneInstance, SCHEMA_SCENE_V1};
pub use validate::{
    validate_manifest, validate_manifest_str, ValidationError, MAX_EXPR_LEN, MAX_PORTS,
    MAX_STATES, MAX_TRANSITIONS_PER_STATE,
};

use schemars::schema_for;

/// Generate JSON Schema strings for Manifest, Catalog, and Scene.
pub fn generate_json_schemas() -> Result<(String, String, String), serde_json::Error> {
    let manifest_schema = serde_json::to_string_pretty(&schema_for!(ModuleManifest))?;
    let catalog_schema = serde_json::to_string_pretty(&schema_for!(Catalog))?;
    let scene_schema = serde_json::to_string_pretty(&schema_for!(SceneDef))?;
    Ok((manifest_schema, catalog_schema, scene_schema))
}
