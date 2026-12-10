use crate::importer::{import_glb, AssetBudget, ImportReport};
use crate::signing::{sign_package, verify_package, PackageSignature};
use sc_schema::{validate_manifest_str, Catalog, ModuleManifest};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackageSummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub catalog: String,
    pub signature: PackageSignature,
}

#[derive(Debug, Clone)]
pub struct LoadedPackage {
    pub manifest: ModuleManifest,
    pub model_glb: Vec<u8>,
    pub signature: PackageSignature,
    pub report: ImportReport,
}

#[derive(Debug, Clone)]
pub enum RegistryError {
    ManifestInvalid(String),
    ModelInvalid(String),
    MissingNode(String),
    Io(String),
    NotFound(String),
    InvalidSignature,
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ManifestInvalid(e) => write!(f, "Manifest tidak valid: {}", e),
            Self::ModelInvalid(e) => write!(f, "Model GLB tidak valid: {}", e),
            Self::MissingNode(n) => write!(f, "Node '{}' tidak ditemukan di model GLB", n),
            Self::Io(e) => write!(f, "I/O error: {}", e),
            Self::NotFound(id) => write!(f, "Paket '{}' tidak ditemukan", id),
            Self::InvalidSignature => write!(f, "Tanda tangan paket tidak valid!"),
        }
    }
}

pub struct ModuleRegistry {
    root_dir: PathBuf,
    signing_secret: Vec<u8>,
}

impl ModuleRegistry {
    pub fn new(root_dir: impl AsRef<Path>, signing_secret: Vec<u8>) -> Self {
        Self {
            root_dir: root_dir.as_ref().to_path_buf(),
            signing_secret,
        }
    }

    pub fn publish(
        &self,
        manifest_json: &str,
        model_glb_bytes: &[u8],
        catalog: &Catalog,
        budget: &AssetBudget,
    ) -> Result<PackageSummary, RegistryError> {
        // 1. Validasi ulang manifest di server
        let manifest = validate_manifest_str(manifest_json, catalog).map_err(|errs| {
            let joined = errs
                .iter()
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
                .join("; ");
            RegistryError::ManifestInvalid(joined)
        })?;

        // 2. Validasi ulang GLB
        let imported = import_glb(model_glb_bytes, "glb", budget)
            .map_err(|e| RegistryError::ModelInvalid(e.to_string()))?;

        // 3. Pastikan semua node yang dirujuk manifest ada di GLB
        let node_set: HashSet<&str> = imported
            .report
            .node_names
            .iter()
            .map(String::as_str)
            .collect();

        for port in &manifest.ports {
            if let Some(ref node_name) = port.node {
                if !node_set.contains(node_name.as_str()) {
                    return Err(RegistryError::MissingNode(node_name.clone()));
                }
            }
        }
        for surf in &manifest.surfaces {
            if !node_set.contains(surf.node.as_str()) {
                return Err(RegistryError::MissingNode(surf.node.clone()));
            }
        }
        for btn in &manifest.buttons {
            if !node_set.contains(btn.node.as_str()) {
                return Err(RegistryError::MissingNode(btn.node.clone()));
            }
        }
        for part in &manifest.parts {
            match part {
                sc_schema::PartDef::Hinge { node, grab, .. } => {
                    if !node_set.contains(node.as_str()) {
                        return Err(RegistryError::MissingNode(node.clone()));
                    }
                    for g in grab {
                        if !node_set.contains(g.as_str()) {
                            return Err(RegistryError::MissingNode(g.clone()));
                        }
                    }
                }
                sc_schema::PartDef::Press { node_prefix, .. } => {
                    if !imported.report.node_names.iter().any(|n| n.starts_with(node_prefix.as_str())) {
                        return Err(RegistryError::MissingNode(node_prefix.clone()));
                    }
                }
            }
        }

        // 4. Tanda tangan paket
        let canonical_manifest = serde_json::to_vec_pretty(&manifest)
            .map_err(|e| RegistryError::Io(e.to_string()))?;
        let signature = sign_package(
            &self.signing_secret,
            &manifest.catalog,
            &canonical_manifest,
            &imported.glb_bytes,
        );

        // 5. Simpan ke direktori registry
        let pkg_dir = self
            .root_dir
            .join("modules")
            .join(&manifest.id)
            .join(&manifest.version);
        fs::create_dir_all(&pkg_dir).map_err(|e| RegistryError::Io(e.to_string()))?;

        fs::write(pkg_dir.join("manifest.json"), &canonical_manifest)
            .map_err(|e| RegistryError::Io(e.to_string()))?;
        fs::write(pkg_dir.join("model.glb"), &imported.glb_bytes)
            .map_err(|e| RegistryError::Io(e.to_string()))?;
        fs::write(
            pkg_dir.join("signature.json"),
            serde_json::to_vec_pretty(&signature).unwrap(),
        )
        .map_err(|e| RegistryError::Io(e.to_string()))?;
        fs::write(
            pkg_dir.join("report.json"),
            serde_json::to_vec_pretty(&imported.report).unwrap(),
        )
        .map_err(|e| RegistryError::Io(e.to_string()))?;

        Ok(PackageSummary {
            id: manifest.id,
            name: manifest.name,
            version: manifest.version,
            catalog: manifest.catalog,
            signature,
        })
    }

    pub fn load(&self, id: &str, version: &str) -> Result<LoadedPackage, RegistryError> {
        let pkg_dir = self.root_dir.join("modules").join(id).join(version);
        if !pkg_dir.exists() {
            return Err(RegistryError::NotFound(format!("{}@{}", id, version)));
        }

        let manifest_bytes =
            fs::read(pkg_dir.join("manifest.json")).map_err(|e| RegistryError::Io(e.to_string()))?;
        let model_bytes =
            fs::read(pkg_dir.join("model.glb")).map_err(|e| RegistryError::Io(e.to_string()))?;
        let sig_bytes =
            fs::read(pkg_dir.join("signature.json")).map_err(|e| RegistryError::Io(e.to_string()))?;
        let report_bytes =
            fs::read(pkg_dir.join("report.json")).map_err(|e| RegistryError::Io(e.to_string()))?;

        let signature: PackageSignature =
            serde_json::from_slice(&sig_bytes).map_err(|e| RegistryError::Io(e.to_string()))?;

        if !verify_package(&self.signing_secret, &signature, &manifest_bytes, &model_bytes) {
            return Err(RegistryError::InvalidSignature);
        }

        let manifest: ModuleManifest =
            serde_json::from_slice(&manifest_bytes).map_err(|e| RegistryError::Io(e.to_string()))?;
        let report: ImportReport =
            serde_json::from_slice(&report_bytes).map_err(|e| RegistryError::Io(e.to_string()))?;

        Ok(LoadedPackage {
            manifest,
            model_glb: model_bytes,
            signature,
            report,
        })
    }

    pub fn list(&self) -> Result<Vec<PackageSummary>, RegistryError> {
        let modules_dir = self.root_dir.join("modules");
        if !modules_dir.exists() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for mod_entry in fs::read_dir(&modules_dir).map_err(|e| RegistryError::Io(e.to_string()))? {
            let mod_entry = mod_entry.map_err(|e| RegistryError::Io(e.to_string()))?;
            if !mod_entry.path().is_dir() {
                continue;
            }
            for ver_entry in
                fs::read_dir(mod_entry.path()).map_err(|e| RegistryError::Io(e.to_string()))?
            {
                let ver_entry = ver_entry.map_err(|e| RegistryError::Io(e.to_string()))?;
                let p = ver_entry.path();
                if p.join("manifest.json").exists() && p.join("signature.json").exists() {
                    if let (Ok(mb), Ok(sb)) = (
                        fs::read(p.join("manifest.json")),
                        fs::read(p.join("signature.json")),
                    ) {
                        if let (Ok(m), Ok(sig)) = (
                            serde_json::from_slice::<ModuleManifest>(&mb),
                            serde_json::from_slice::<PackageSignature>(&sb),
                        ) {
                            out.push(PackageSummary {
                                id: m.id,
                                name: m.name,
                                version: m.version,
                                catalog: m.catalog,
                                signature: sig,
                            });
                        }
                    }
                }
            }
        }
        Ok(out)
    }
}
