# Step 0: Audit Arsitektur Showcase Studio & Runtime

**Tanggal:** 2026-11-26  
**Status:** Audit Selesai (Belum ada perubahan kode)

---

## Tabel File → Tanggung Jawab

| File | Tanggung Jawab |
| :--- | :--- |
| [sc-studio/src/main.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/main.rs) | UI `egui` (`StudioApp`): Toolbar, Outliner (`scene_objects` + node model aktif), Viewport 3D software renderer (`PreviewMesh`), Inspector (`Info`/`Ports`/`Graph`/`Specs`), Console/Lint, Undo/Redo. |
| [sc-studio/src/lib.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/lib.rs) | State `StudioProject` (`manifest`, `imported_glb`, `report`, `selected_node`), `upload_asset()`, `add_port()`, `lint_project()`, `build_sandbox_world()`, `test_plug_in_sandbox()`, `publish_project()`. |
| [sc-assets/src/importer.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-assets/src/importer.rs) | Parser aset (`import_asset_bytes`, `import_glb`, `import_obj`, `import_fbx_bytes`), validasi budget, dan pembuatan `ImportReport` (`bbox_min`, `bbox_max`, `node_names`). |
| [sc-assets/src/registry.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-assets/src/registry.rs) | `ModuleRegistry`: `publish()` dan `load()` paket modul bertanda tangan HMAC-SHA256 di `data/modules/<id>/<version>/`. |
| [sc-schema/src/manifest.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-schema/src/manifest.rs) | Definisi skema `ModuleManifest` (`id`, `ports`, `scale`, `offset`, `behavior`, `inspect`) & `PortDef`. |
| [sc-app/src/main.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-app/src/main.rs) | Runtime 3D Bevy 0.15: memuat builtin (`phonebank_commandr`, `mini_pc`, `wall_outlet`) + `load_published_modules()`, fisika kabel Verlet, kamera pivot bebas, `hot_reload_modules_system`, dan `occlusion_culling_system`. |

---

## Jawaban Pertanyaan Audit

### 1. Di mana "model aktif" disimpan, dan siapa yang membacanya?
- Disimpan tunggal di `StudioApp.project: StudioProject` dan `StudioApp.preview_mesh: Option<PreviewMesh>` ([sc-studio/src/main.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/main.rs)).
- Dibaca oleh: **Outliner** (daftar node `project.report.node_names`), **Inspector** (`project.manifest`), **Viewport 3D** (`preview_mesh` + `project.manifest.ports`), dan **Console/Lint** (`lint_project(&self.project, &self.catalog)`).

### 2. Bagaimana viewport memilih apa yang dirender? Kenapa hanya 1 objek (yang aktif)?
- Viewport merender **dua sumber terpisah**:
  1. `self.scene_objects` (hanya jika `self.show_placeholder == true` dan `obj.visible == true`, dengan skip duplikat `project.manifest.id`).
  2. `self.preview_mesh` (1 objek aktif yang sedang diedit).
- Jika `show_placeholder` dimatikan, atau jika user upload aset baru sebelum di-publish, aset baru hanya masuk ke `self.preview_mesh` (tidak otomatis menjadi `SceneObject` di `self.scene_objects`).

### 3. Alur Upload Asset sampai muncul di scene: tiap fungsi yang dilewati
1. Klik **Upload Asset** → `rfd::FileDialog::pick_file()` → `StudioApp::import_from_path(path)` ([sc-studio/src/main.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/main.rs)).
2. `std::fs::read(path)` → `self.project.upload_asset(path, &bytes, None)` ([sc-studio/src/lib.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/lib.rs)).
3. `sc_assets::import_asset_bytes(...)` → `import_glb` / `import_obj` / `import_fbx_bytes` ([sc-assets/src/importer.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-assets/src/importer.rs)).
4. `PreviewMesh::from_glb(&glb)` → mengisi `self.preview_mesh`, menyetel default `scale = Some(1.0)` dan `offset = Some([0.0, 0.0, 0.0])`.
5. **Gap:** Objek hasil upload **tidak** ditambahkan ke `self.scene_objects` (Outliner *Objek di Scene*) sampai user menekan **Publish Paket**.

### 4. Kode auto-fit / "Auto-Fit 28cm": rumus persisnya, asumsi unit, asumsi origin
Lokasi: [sc-studio/src/main.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/main.rs#L801-L811):
```rust
let max_d = (pm.bbox_max[0] - pm.bbox_min[0]).abs()
    .max((pm.bbox_max[1] - pm.bbox_min[1]).abs())
    .max((pm.bbox_max[2] - pm.bbox_min[2]).abs())
    .max(0.001);
let new_s = 0.28 / max_d;
*scale = new_s;
offset[0] = -((pm.bbox_min[0] + pm.bbox_max[0]) * 0.5) * new_s;
offset[1] = -pm.bbox_min[1] * new_s;
offset[2] = -((pm.bbox_min[2] + pm.bbox_max[2]) * 0.5) * new_s;
```
- **Asumsi unit:** Menganggap unit mentah selalu ekuivalen dengan meter setelah dikalikan `0.28 / max_d` (target hardcoded `28 cm`, tanpa pilihan unit `mm/cm/m/inch`).
- **Asumsi origin:** `offset` menormalkan pusat X/Z ke `0` dan `min_y` ke `0`, tetapi di Viewport masih ditambah `slot_origin = [-0.55, 0.0, 0.15]` secara statis (bisa overlap jika upload >1 objek).

### 5. Daftar bug lain yang terlihat saat membaca kode
1. **Hardcoded `0.28 / max_dim` & `slot_origin`:** Terduplikasi di `sc-studio` dan `sc-app` (`load_published_modules` & `hot_reload_modules_system`).
2. **AABB di `importer.rs` tidak menerapkan transform node:** `import_glb` membaca `pos_acc.min()/max()` mentah tanpa matriks node, berbeda dengan `PreviewMesh::from_glb` yang menerapkan transform hierarki.
3. **Upload berturut-turut menimpa `self.project`:** Belum ada konsep multi-objek `Draft` di `Scene`; upload baru langsung menimpa objek aktif sebelumnya dan berpotensi overlap di `(-0.55, 0.0, 0.15)`.
4. **Label port bertumpuk:** Semua label port di Viewport digambar tanpa offset anti-tumpuk atau filter hover/seleksi.
