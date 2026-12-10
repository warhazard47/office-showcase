# Laporan Konsep & Current Design Aplikasi Showcase (`sc-studio` & `sc-app`)

Dokumen ini merangkum konsep dasar, arsitektur crate, serta desain kerja aplikasi **Showcase Platform v1.1** saat ini berdasarkan implementasi aktual di `showcase/`.

---

## 1. Konsep Utama Aplikasi

**Showcase Platform** adalah platform **simulasi perangkat keras 3D & interkoneksi kabel berbasis data (*data-driven*)** yang dibangun dengan Rust. Konsep utamanya memisahkan dua peran:

1. **Showcase Studio (`sc-studio.exe` — IDE / Editor):**
   - Lingkungan authoring visual berbasis `eframe` / `egui` untuk mengimpor model 3D (`GLB`, `GLTF`, `OBJ`, `FBX`), mengatur skala & posisi dunia dengan **3D Translation Gizmo**, menempatkan **Port** konektor pada permukaan mesh (raycast snap), menguji koneksi di **Sandbox**, lalu mem-publish paket modul terverifikasi ke `data/modules/` dan menyimpan tata letak scene ke `data/scenes/default.json`.
2. **Showcase App (`sc-app.exe` — 3D Interactive Viewer):**
   - Aplikasi 3D real-time berbasis **Bevy** yang memuat modul bawaan (*builtin*) maupun modul hasil publish dari `sc-studio`, mensimulasikan fisika kabel (**Verlet**), interaksi colok/cabut kabel (*drag-and-drop*), propagasi sinyal listrik/data (**Power AC/DC, USB, Network**), serta layar/LED interaktif perangkat.

---

## 2. Arsitektur Workspace (`showcase/crates/`)

| Crate | Peran Utama |
| :--- | :--- |
| `sc-schema` | Definisi skema JSON (`ModuleManifest`, `Catalog`, `PortDef`, `SceneDef`), katalog konektor (`default_catalog_2026_11`), dan validasi (`validate_manifest_str`) dengan pesan error spesifik per objek & port. |
| `sc-core` | Engine simulasi graf (`CoreWorld`), aturan koneksi (`Plug` ↔ `Socket`, kecocokan `mates_with`), propagasi sinyal (`resolve_signals` untuk `power:ac`, `power:dc`, `usb`, `network`), state machine perilaku (`BehaviorRuntime`), dan fisika kabel (`VerletCable`). |
| `sc-assets` | Pipeline impor aset 3D (`import_asset_bytes`), normalisasi mesh ke GLB, kalkulasi AABB, serta `ModuleRegistry` untuk publish/load paket bertanda tangan **HMAC-SHA256**. |
| `sc-studio` | Aplikasi desktop IDE (`sc-studio.exe`) untuk editing visual, gizmo 3D, manajemen port & kabel uji, auto-detect/uji Blender untuk FBX, dan publish/layout persistence. |
| `sc-app` | Aplikasi viewer 3D Bevy (`sc-app.exe`) dengan kamera orbit/focus, UI spawn kabel tambahan, hot-reload otomatis dari `data/modules/` & `data/scenes/default.json`, serta simulasi colok-cabut kabel real-time. |
| `sc-server` / `sc-cli` | Backend HTTP & utilitas CLI untuk validasi skema, manajemen paket, dan hardening API. |

---

## 3. Desain & Alur Kerja Aplikasi Saat Ini

### A. Impor Model 3D Atomik & Konversi FBX
- Saat pengguna mengimpor file (`GLB`, `GLTF`, `OBJ`, atau `FBX` melalui worker **Blender** yang terdeteksi otomatis atau dikonfigurasi di `data/studio_config.json`), `perform_atomic_import` memvalidasi file, membangun `PreviewMesh`, dan memastikan AABB valid (tidak nol/NaN).
- **Anti-Fallback & Rollback Atomik:** Jika parse gagal, Blender worker tidak ditemukan, atau AABB tidak valid, seluruh operasi dibatalkan tanpa mengubah `Scene`, `Selection`, ataupun `StudioProject`, lalu menampilkan dialog error yang jelas.
- **Auto-Fit & Auto-Place:** Model yang lolos validasi otomatis diskalakan ke target ukuran (`target_cm`), ditempel ke lantai ($Y=0$), dan ditempatkan di slot bebas *overlap* (`compute_auto_place`).

### B. 3D Translation Gizmo & Transformasi Objek
- Setiap objek yang dipilih di Outliner atau Viewport (termasuk objek Draft baru) menampilkan **3D Translation Gizmo** di titik tengahnya:
  - **Sumbu X (Merah):** Geser kiri / kanan.
  - **Sumbu Y (Hijau):** Geser atas / bawah.
  - **Sumbu Z (Biru):** Geser depan / belakang.
  - **Center Handle:** Geser bebas mengikuti bidang pandang kamera.
- Ukuran gizmo adaptif (~80 px di layar) agar konsisten di semua level zoom, disertai *live coordinate badge* saat digeser dan dukungan **Undo / Redo (`Ctrl+Z` / `Ctrl+Y`)**.
- Perubahan posisi (`world_pos` & `manifest.offset`) serta skala langsung tersinkronisasi antara Viewport 3D, Outliner, dan Inspector.

### C. Katalog Konektor, Multi-Port Power Hub, & Penamaan Port
- **Konektor Power Lengkap:** Mendukung `ac_tactical`, `ac_iec` (IEC C13), `ac_iec_c8` (Figure-8), `ac_wall_eu` (Schuko), `dc_barrel` (DC Jack 5.5x2.1mm), `dc_xt60`, `dc_anderson`, dan `usb_c` (Data + PD Power), selain `usb_a`, `rj45`, `hdmi`, `displayport`, dan `audio_35mm`.
- **Multi-Port Power Source Hub (`wall_outlet`):** Menyediakan outlet `source` untuk semua tipe power AC/DC di atas sehingga perangkat dengan berbagai jenis port power dapat diuji di **Sandbox** (`sc-studio`) maupun dicolok langsung di `sc-app`.
- **Auto-Naming Port ID:** Saat menambahkan port baru di Inspector, ID port otomatis mengikuti tipe konektor (mis. `dc_jack_in`, `ac_fig8_in`, `usb_c`, `dp`) dan diberi sufiks unik (`_2`, `_3`, dst.) agar tidak terjadi duplikasi ID saat publish.

### D. Persistensi & Hot-Reload (`sc-studio` ↔ `sc-app`)
- **`Simpan Layout (Ctrl+S)`:** Menyimpan posisi gizmo, skala, dan visibilitas seluruh objek ke `data/scenes/default.json` sekaligus otomatis mem-publish objek Draft baru ke `data/modules/`.
- **`Publish Paket` / `Simpan Override`:** Menyimpan manifest, port, GLB, report AABB, dan signature HMAC-SHA256 ke `data/modules/<id>/<versi>/` serta menyinkronkan `default.json`.
- **Hot-Reload di `sc-app`:** Memantau timestamp folder `data/modules/` dan `data/scenes/default.json` setiap `0.75` detik sehingga perubahan posisi gizmo, skala, atau port dari `sc-studio` langsung diterapkan di `sc-app` tanpa perlu restart.
