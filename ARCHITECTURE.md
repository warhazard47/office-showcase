# Showcase Platform v1.1 — Architecture

## Struct Utama (Single Source of Truth)
- `Scene { objects: Vec<SceneObject> }`: Daftar seluruh objek di scene (bawaan: Pelican, Mini PC, Wall Outlet + modul Published + Draft).
- `SceneObject { id, label, manifest, glb_bytes, mesh, world_pos, scale, is_builtin, has_override, visible }`: Representasi seragam untuk setiap objek di Outliner, Viewport, dan Inspector.
- `Selection { object_id: Option<String>, port_id: Option<String> }`: Objek dan port yang sedang dipilih.
- `ModuleManifest` (`sc-schema`): Skema JSON tunggal untuk metadata, `scale`, `offset`, `ports[]`, `behavior`, `inspect`.

## Alur Data
`data/modules/builtin/*.json` + `data/modules/<id>/<ver>/` → `Scene.objects` → **Outliner** (select & visibility) + **Viewport 3D** (render semua objek visible) + **Inspector** (edit objek terpilih) → `Publish / Simpan Override` → `sc-app.exe` (hot-reload).

## Peta File
- `crates/sc-studio/src/main.rs`: IDE authoring (`StudioApp`, `Scene`, `Selection`, Outliner, Viewport 3D, Inspector).
- `crates/sc-studio/src/lib.rs`: `StudioProject`, `lint_project`, `build_sandbox_world`, `publish_project`.
- `crates/sc-app/src/main.rs`: Runtime 3D Bevy, fisika kabel Verlet, kamera pivot bebas, `hot_reload_modules_system`.
- `crates/sc-assets/src/`: Importer (`GLB`/`OBJ`/`FBX`) & `ModuleRegistry` (HMAC-SHA256).
- `crates/sc-schema/src/`: `ModuleManifest` & `Catalog` konektor.
- `crates/sc-core/src/`: Graf koneksi & state machine perangkat.
