use crate::catalog::Catalog;
use crate::manifest::{ActionDef, ModuleKind, ModuleManifest, SCHEMA_MODULE_V1};
use std::collections::HashSet;
use std::fmt;

pub const MAX_PORTS: usize = 64;
pub const MAX_STATES: usize = 64;
pub const MAX_TRANSITIONS_PER_STATE: usize = 64;
pub const MAX_EXPR_LEN: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidationError {
    pub path: String,
    pub message: String,
}

impl ValidationError {
    pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.path, self.message)
    }
}

pub fn validate_manifest_str(
    json_str: &str,
    catalog: &Catalog,
) -> Result<ModuleManifest, Vec<ValidationError>> {
    let manifest: ModuleManifest = serde_json::from_str(json_str).map_err(|e| {
        vec![ValidationError::new(
            "parse",
            format!("JSON tidak valid / melanggar skema: {}", e),
        )]
    })?;
    validate_manifest(&manifest, catalog)?;
    Ok(manifest)
}

pub fn validate_manifest(
    manifest: &ModuleManifest,
    catalog: &Catalog,
) -> Result<(), Vec<ValidationError>> {
    let mut errors = Vec::new();

    if manifest.schema != SCHEMA_MODULE_V1 {
        errors.push(ValidationError::new(
            "schema",
            format!(
                "Versi skema '{}' tidak didukung (harus '{}')",
                manifest.schema, SCHEMA_MODULE_V1
            ),
        ));
    }

    if manifest.catalog != catalog.version {
        errors.push(ValidationError::new(
            "catalog",
            format!(
                "Versi katalog '{}' tidak cocok dengan katalog platform '{}'",
                manifest.catalog, catalog.version
            ),
        ));
    }

    if manifest.id.trim().is_empty() {
        errors.push(ValidationError::new("id", "Field 'id' tidak boleh kosong"));
    } else if manifest.id.contains('/') || manifest.id.contains('\\') || manifest.id.contains("..") {
        errors.push(ValidationError::new(
            "id",
            "Field 'id' mengandung karakter path traversal tidak diizinkan",
        ));
    }
    if manifest.name.trim().is_empty() {
        errors.push(ValidationError::new("name", "Field 'name' tidak boleh kosong"));
    }
    if manifest.version.trim().is_empty() {
        errors.push(ValidationError::new(
            "version",
            "Field 'version' tidak boleh kosong",
        ));
    } else if manifest.version.contains('/')
        || manifest.version.contains('\\')
        || manifest.version.contains("..")
    {
        errors.push(ValidationError::new(
            "version",
            "Field 'version' mengandung karakter path traversal tidak diizinkan",
        ));
    }

    if manifest.ports.len() > MAX_PORTS {
        errors.push(ValidationError::new(
            "ports",
            format!("Jumlah port {} melebihi batas {}", manifest.ports.len(), MAX_PORTS),
        ));
    }

    if let Some(ref unit) = manifest.unit {
        if unit != "m" {
            errors.push(ValidationError::new(
                "unit",
                format!("Unit '{}' tidak didukung (harus 'm')", unit),
            ));
        }
    }

    if let Some(ref up) = manifest.up {
        if up != "Y" {
            errors.push(ValidationError::new(
                "up",
                format!("Arah atas '{}' tidak didukung (harus 'Y')", up),
            ));
        }
    }

    // Validasi ports
    let mut port_ids = HashSet::new();
    for (idx, port) in manifest.ports.iter().enumerate() {
        let p_path = format!("ports[{}]", idx);
        if port.id.trim().is_empty() {
            errors.push(ValidationError::new(
                format!("{}.id", p_path),
                "Port 'id' tidak boleh kosong",
            ));
        } else if !port_ids.insert(port.id.clone()) {
            errors.push(ValidationError::new(
                format!("{}.id", p_path),
                format!(
                    "Objek '{}' ({}): Port id '{}' [konektor: '{}'] duplikat — setiap port di JSON harus punya id unik",
                    manifest.id, manifest.name, port.id, port.connector
                ),
            ));
        }

        if catalog.find_connector(&port.connector).is_none() {
            errors.push(ValidationError::new(
                format!("{}.connector", p_path),
                format!(
                    "Tipe konektor '{}' tidak ada di katalog '{}'",
                    port.connector, catalog.version
                ),
            ));
        }

        let has_node = port.node.as_deref().is_some_and(|n| !n.trim().is_empty());
        let has_pos_norm = port.position.is_some() && port.normal.is_some();
        if !has_node && !has_pos_norm {
            errors.push(ValidationError::new(
                p_path.clone(),
                format!(
                    "Port '{}' harus memiliki 'node' atau pasangan 'position' + 'normal'",
                    port.id
                ),
            ));
        }

        if let Some(depth) = port.insert_depth {
            if depth < 0.0 {
                errors.push(ValidationError::new(
                    format!("{}.insert_depth", p_path),
                    "insert_depth tidak boleh negatif",
                ));
            }
        }
    }

    let mut part_ids = HashSet::new();
    for (idx, part) in manifest.parts.iter().enumerate() {
        let p_path = format!("parts[{}]", idx);
        let pid = part.id();
        if pid.trim().is_empty() {
            errors.push(ValidationError::new(
                format!("{}.id", p_path),
                "Part 'id' tidak boleh kosong",
            ));
        } else if !part_ids.insert(pid.to_string()) {
            errors.push(ValidationError::new(
                format!("{}.id", p_path),
                format!("Objek '{}': Part id '{}' duplikat", manifest.id, pid),
            ));
        }

        let axis = match part {
            crate::PartDef::Hinge { axis, .. } | crate::PartDef::Press { axis, .. } => *axis,
        };
        let axis_len = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        if !axis_len.is_finite() || axis_len < 1e-6 {
            errors.push(ValidationError::new(
                format!("{}.axis", p_path),
                "axis part tidak boleh nol",
            ));
        }

        match part {
            crate::PartDef::Hinge {
                node,
                min_deg,
                max_deg,
                ..
            } => {
                if node.trim().is_empty() {
                    errors.push(ValidationError::new(
                        format!("{}.node", p_path),
                        "node hinge tidak boleh kosong",
                    ));
                }
                if !min_deg.is_finite() || !max_deg.is_finite() || (max_deg - min_deg).abs() <= 1e-4 {
                    errors.push(ValidationError::new(
                        format!("{}.max_deg", p_path),
                        "min_deg dan max_deg harus berbeda",
                    ));
                }
            }
            crate::PartDef::Press {
                node_prefix,
                travel_m,
                ..
            } => {
                if node_prefix.trim().is_empty() {
                    errors.push(ValidationError::new(
                        format!("{}.node_prefix", p_path),
                        "node_prefix tidak boleh kosong",
                    ));
                }
                if !travel_m.is_finite() || *travel_m <= 0.0 || *travel_m > 0.05 {
                    errors.push(ValidationError::new(
                        format!("{}.travel_m", p_path),
                        "travel_m harus > 0 dan maksimal 0.05 meter",
                    ));
                }
            }
        }
    }

    // Validasi cable ends
    if manifest.kind == ModuleKind::Cable {
        if manifest.ends.len() != 2 {
            errors.push(ValidationError::new(
                "ends",
                format!(
                    "Module bertipe 'cable' harus memiliki tepat 2 ujung (ends), ditemukan {}",
                    manifest.ends.len()
                ),
            ));
        }
        for (idx, end) in manifest.ends.iter().enumerate() {
            if catalog.find_connector(&end.connector).is_none() {
                errors.push(ValidationError::new(
                    format!("ends[{}].connector", idx),
                    format!(
                        "Tipe konektor '{}' tidak ada di katalog '{}'",
                        end.connector, catalog.version
                    ),
                ));
            }
        }
    }

    // Validasi routes
    for (idx, route) in manifest.routes.iter().enumerate() {
        if !port_ids.contains(&route.from) {
            errors.push(ValidationError::new(
                format!("routes[{}].from", idx),
                format!("Port asal '{}' tidak ditemukan di ports", route.from),
            ));
        }
    }

    // Validasi behavior state machine
    if let Some(ref behavior) = manifest.behavior {
        if behavior.states.len() > MAX_STATES {
            errors.push(ValidationError::new(
                "behavior.states",
                format!(
                    "Jumlah state {} melebihi batas {}",
                    behavior.states.len(),
                    MAX_STATES
                ),
            ));
        }
        if !behavior.states.contains_key(&behavior.initial) {
            errors.push(ValidationError::new(
                "behavior.initial",
                format!(
                    "State awal '{}' tidak ditemukan di behavior.states",
                    behavior.initial
                ),
            ));
        }

        for (state_name, state_def) in &behavior.states {
            let s_path = format!("behavior.states.{}", state_name);

            for (a_idx, action) in state_def.on_enter.iter().enumerate() {
                validate_action(
                    action,
                    &format!("{}.on_enter[{}]", s_path, a_idx),
                    behavior,
                    &mut errors,
                );
            }

            if state_def.on.len() > MAX_TRANSITIONS_PER_STATE {
                errors.push(ValidationError::new(
                    format!("{}.on", s_path),
                    format!(
                        "Jumlah transisi {} melebihi batas {}",
                        state_def.on.len(),
                        MAX_TRANSITIONS_PER_STATE
                    ),
                ));
            }
            for (t_idx, tr) in state_def.on.iter().enumerate() {
                let t_path = format!("{}.on[{}]", s_path, t_idx);
                if tr.event.trim().is_empty() {
                    errors.push(ValidationError::new(
                        format!("{}.event", t_path),
                        "Nama event transisi tidak boleh kosong",
                    ));
                }
                if let Some(ref when_expr) = tr.when {
                    if when_expr.trim().is_empty() {
                        errors.push(ValidationError::new(
                            format!("{}.when", t_path),
                            "Ekspresi 'when' tidak boleh string kosong",
                        ));
                    } else if when_expr.len() > MAX_EXPR_LEN {
                        errors.push(ValidationError::new(
                            format!("{}.when", t_path),
                            format!(
                                "Panjang ekspresi 'when' ({}) melebihi batas {}",
                                when_expr.len(),
                                MAX_EXPR_LEN
                            ),
                        ));
                    }
                }
                for (a_idx, action) in tr.actions.iter().enumerate() {
                    validate_action(
                        action,
                        &format!("{}.do[{}]", t_path, a_idx),
                        behavior,
                        &mut errors,
                    );
                }
            }
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

fn validate_action(
    action: &ActionDef,
    path: &str,
    behavior: &crate::manifest::BehaviorDef,
    errors: &mut Vec<ValidationError>,
) {
    match action {
        ActionDef::Goto(g) => {
            if !behavior.states.contains_key(&g.goto) {
                errors.push(ValidationError::new(
                    path,
                    format!("Target state goto '{}' tidak ada di behavior.states", g.goto),
                ));
            }
        }
        ActionDef::Timer(t) => {
            if t.every <= 0.0 {
                errors.push(ValidationError::new(
                    path,
                    "Interval timer 'every' harus lebih besar dari 0",
                ));
            }
        }
        ActionDef::RandomWalk(rw) => {
            if rw.step <= 0.0 || rw.min > rw.max {
                errors.push(ValidationError::new(
                    path,
                    "random_walk harus memiliki step > 0 dan min <= max",
                ));
            }
        }
        _ => {}
    }
}
