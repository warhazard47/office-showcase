# Laporan Perbaikan Bug: Atomic Import Rollback & Blender Configuration

## 1. Ringkasan Masalah (Root Cause)
Sebelumnya, ketika pengguna mencoba mengimpor model 3D yang gagal (file korup, format FBX tanpa Blender worker, atau AABB nol/NaN):
1. **State Terkontaminasi Sebelum Validasi Selesai**: Tombol "Load" / "Upload Asset" mengeksekusi `self.editing_builtin_id = None; self.active_has_override = false;` sebelum fungsi impor selesai. Akibatnya, `self.project` (yang masih memegang Pelican Phonebank) dirender ulang di slot impor (`[-0.55, 0, 0.15]`) dan port-port Pelican (`ac_in`, `usb_c3`, `wan`) muncul sebagai objek duplikat/hantu di viewport.
2. **Fallback Berbahaya ke Mesh Objek Lain**: Pembuatan `SceneObject` sebelumnya membaca `self.project.imported_glb` yang belum diperbarui, sehingga mengaitkan mesh dari objek yang sebelumnya dipilih (Pelican Phonebank).
3. **Ketiadaan Konfigurasi Blender & Error Hanya di Console**: Ekstensi `.fbx` memanggil `upload_asset` dengan parameter worker `None`. Ketika gagal, pesan error hanya dicetak ke baris konsol bawah tanpa banner/modal dialog, sehingga pengguna bingung melihat objek dummy muncul.

---

## 2. Perubahan & Solusi yang Diterapkan

### A. Atomic Import Pipeline (`perform_atomic_import`)
Diterapkan di [crates/sc-studio/src/lib.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/lib.rs):
- Seluruh tahapan validasi dan konversi (cek FBX worker, parse format GLB/OBJ/FBX, validasi primitif `PreviewMesh`, kalkulasi `compute_auto_fit`, pengecekan AABB nol/NaN) dilakukan secara **murni tanpa mengubah** argumen `scene`, `selection`, atau `project`.
- Jika terjadi kegagalan pada tahap mana pun, fungsi langsung mengembalikan `Err(String)`. `scene`, `selection`, dan `project` dijamin **100% identik dan tidak berubah**.
- Tidak ada fallback ke mesh atau manifest objek lain: `mesh` dan `manifest` baru hanya dibuat dari data hasil parse file impor tersebut.

### B. UI Dialog Error & Banner Merah yang Jelas
Diterapkan di [crates/sc-studio/src/main.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/main.rs):
- Menambahkan state `error_dialog: Option<String>`.
- Jika impor gagal (atau uji Blender gagal), muncul dialog modal egui di tengah layar:
  - Header: `⚠️ Gagal Mengimpor Model 3D`
  - Sub-judul merah: **`OPERASI DIBATALKAN`**
  - Keterangan: *"Scene, Seleksi, dan Proyek aktif tetap utuh tanpa perubahan."*
  - Rincian pesan error persis apa yang terjadi dan solusinya.
  - Tombol **`OK`** untuk menutup dialog.
- Ditambah banner merah di bagian atas Central Viewport jika ada error yang aktif.

### C. Pengaturan "Path Blender" & Tombol "Uji Blender"
Diterapkan di [crates/sc-studio/src/lib.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/lib.rs) & [crates/sc-studio/src/main.rs](file:///d:/Project/John_Michael/3D-Maker/showcase/crates/sc-studio/src/main.rs):
- **Struktur Config**: `StudioConfig { blender_path: Option<String> }` disimpan dan dimuat secara otomatis dari `data/studio_config.json`.
- **Auto-Detection (`detect_blender_path`)**:
  1. Config file pengguna (`studio_config.json`).
  2. Environment variable `BLENDER_PATH`.
  3. Direktori `PATH` sistem (`blender.exe` / `blender`).
  4. Standard Windows install path: `C:\Program Files\Blender Foundation\Blender *\blender.exe` (mendeteksi versi terbaru secara otomatis).
- **Tombol "Uji Blender" (`test_blender_path`)**: Menjalankan `blender --version` dan melaporkan versi Blender yang terdeteksi secara visual (indikator hijau/merah di Toolbar).
- **Pesan Panduan FBX**: Jika file FBX diimpor tanpa ketersediaan Blender, pesan error mengarahkan:
  > *"Blender tidak ditemukan untuk konversi FBX. Silakan pasang Blender atau atur 'Path Blender' di Toolbar, atau ekspor model langsung ke format GLB."*

### D. Unit Tests Komprehensif
Ditambahkan 5 unit tests baru di `crates/sc-studio/src/lib.rs`:
1. `import_corrupt_file_leaves_scene_selection_and_project_identical`: Menguji GLB korup dan OBJ sintaks error -> `assert_eq!(scene, scene_snapshot)` membuktikan scene tidak berubah sama sekali.
2. `import_fbx_without_worker_returns_error_and_leaves_scene_untouched`: Menguji FBX tanpa worker -> mengembalikan pesan error saran GLB dan scene identik sebelum/sesudah.
3. `import_zero_or_nan_aabb_is_rejected_and_leaves_scene_untouched`: Menguji model dengan AABB nol -> ditolak dan scene tidak berubah.
4. `successful_import_creates_object_with_own_mesh_without_fallback`: Menguji impor sukses -> menambahkan objek baru dengan mesh sendiri tanpa fallback ke Pelican.
5. `blender_config_save_load_and_test`: Menguji serialisasi config `studio_config.json` dan eksekusi uji path Blender.

---

## 3. Output Asli `cargo test`

```text
warning: unused variable: `layout_overrides`
   --> crates\sc-app\src\main.rs:630:9
    |
630 |     let layout_overrides: HashMap<String, ([f32; 3], f32)> = resolve_data_dirs()
    |         ^^^^^^^^^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_layout_overrides`
    |
    = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default

warning: field `manifest_id` is never read
  --> crates\sc-app\src\main.rs:81:5
   |
79 | struct ModuleVisualRoot {
   |        ---------------- field in this struct
80 |     instance_id: String,
81 |     manifest_id: String,
   |     ^^^^^^^^^^^
   |
   = note: `#[warn(dead_code)]` (part of `#[warn(unused)]`) on by default

   Compiling sc-studio v0.1.0 (D:\Project\John_Michael\3D-Maker\showcase\crates\sc-studio)
warning: `sc-app` (bin "sc-app" test) generated 2 warnings
warning: `sc-app` (bin "sc-app") generated 2 warnings (2 duplicates)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.16s
     Running unittests src\main.rs (target\debug\deps\sc_app-ac1de1e0880841cd.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\m2_gate_test.rs (target\debug\deps\m2_gate_test-4270d31a3908d6ea.exe)

running 1 test
test m2_gate_same_cable_plugs_into_phonebank_and_mini_pc ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\m3_gate_test.rs (target\debug\deps\m3_gate_test-2575842eebe6c711.exe)

running 2 tests
test m3_gate_phonebank_behavior_and_surface_match_legacy ... ok
test m3_verlet_cable_physics_respects_table_and_strain_relief ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\lib.rs (target\debug\deps\sc_assets-54d91a1602325f76.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\main.rs (target\debug\deps\sc_cli-4f3510178c1b64aa.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\lib.rs (target\debug\deps\sc_core-3a9a3238da5ec435.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\m1_core_tests.rs (target\debug\deps\m1_core_tests-1dba778b3e797d10.exe)

running 4 tests
test test_colok_cabut_and_mismatch_rules ... ok
test test_power_rantai ... ok
test test_usb_host_device_and_network_peer ... ok
test prop_graph_invariants_and_idempotent_resolve ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.27s

     Running unittests src\lib.rs (target\debug\deps\sc_schema-8ac9a1289fd919ff.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\m0_validation_tests.rs (target\debug\deps\m0_validation_tests-e5753094a142c192.exe)

running 6 tests
test duplicate_port_id_is_rejected ... ok
test invalid_goto_state_is_rejected ... ok
test unknown_field_is_rejected ... ok
test phonebank_manifest_passes_validation ... ok
test unknown_connector_is_rejected ... ok
test json_schemas_generate_cleanly ... ok

test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\lib.rs (target\debug\deps\sc_server-1b9d88b757e3a5ca.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\main.rs (target\debug\deps\sc_server-3a358c3097691d42.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\m4_gate_test.rs (target\debug\deps\m4_gate_test-efbaa033ae357b38.exe)

running 2 tests
test m4_import_real_glb_preserves_hierarchy ... ok
test m4_gate_upload_obj_publish_signed_package_and_verify ... ok

test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

     Running tests\m6_hardening_test.rs (target\debug\deps\m6_hardening_test-b0da03cbd702812e.exe)

running 4 tests
test m6_abuse_schema_resource_limits_enforced ... ok
test m6_abuse_csp_and_security_headers_present ... ok
test m6_abuse_path_traversal_and_oversized_upload_blocked ... ok
test m6_abuse_rbac_viewer_and_creator_escalation_blocked ... ok

test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\lib.rs (target\debug\deps\sc_studio-b52c8e7cc5b87ff9.exe)

running 9 tests
test tests::auto_fit_cube_and_mm_model ... ok
test tests::auto_place_five_objects_no_overlap ... ok
test tests::auto_fit_rejects_zero_and_nan_aabb ... ok
test tests::auto_fit_origin_offset_and_flat_model ... ok
test tests::import_fbx_without_worker_returns_error_and_leaves_scene_untouched ... ok
test tests::import_corrupt_file_leaves_scene_selection_and_project_identical ... ok
test tests::import_zero_or_nan_aabb_is_rejected_and_leaves_scene_untouched ... ok
test tests::successful_import_creates_object_with_own_mesh_without_fallback ... ok
test tests::blender_config_save_load_and_test ... ok

test result: ok. 9 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running unittests src\main.rs (target\debug\deps\sc_studio-7015156afc89223b.exe)

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

     Running tests\m5_gate_test.rs (target\debug\deps\m5_gate_test-230d8d215b6ea01f.exe)

running 1 test
test m5_gate_upload_new_object_add_usb_port_plug_existing_cable_and_publish ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s

   Doc-tests sc_assets

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests sc_core

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests sc_schema

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests sc_server

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Doc-tests sc_studio

running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```
