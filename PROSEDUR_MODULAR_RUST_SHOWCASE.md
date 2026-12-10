# Prosedur & Script Lengkap — Modular 3D Showcase Platform (Full Rust -> `.exe`)

Dokumen ini berisi prosedur langkah demi langkah beserta seluruh script dan source code Rust untuk membangun platform showcase 3D modular (target `.exe`).

---

## 1. Penyebab Masalah pada Tampilan Sebelumnya (Screenshot)

1. **`phonebank.glb` tidak muncul (hanya layar & soket mengambang):**
   - File `phonebank.glb` asli menggunakan ekstensi `EXT_meshopt_compression`, `KHR_mesh_quantization`, dan `EXT_texture_webp`.
   - `bevy_gltf` (Bevy 0.15) secara bawaan hanya mendukung glTF 2.0 standar (uncompressed buffer + PNG/JPEG). Jika salah satu ekstensi di atas gagal di-decode atau material/node ter-skip, mesh Pelican Case tidak tampil.
   - Solusi: jalankan `scripts/prepare_glb_for_bevy.py` (atau export ulang dari Blender dengan format **glTF Binary `.glb`**, tanpa Meshopt compression, dan tekstur **PNG**).
2. **Soket melayang / tidak menempel di port fisik `mini_pc.glb`:**
   - Koordinat soket (`ac_in`, `usb1`, `lan`) sebelumnya diisi perkiraan manual (`hardcoded`), bukan dibaca langsung dari posisi node/Empty di dalam GLB.
   - Solusi: gunakan `scripts/inspect_glb_ports.py` untuk membaca koordinat lokal node port yang sebenarnya, lalu masukkan ke `manifest.json` (`node` atau `position` + `normal`).

---

## 2. Struktur Paket di Dalam Arsip

```text
showcase/
├─ PROSEDUR_MODULAR_RUST_SHOWCASE.md   <- Dokumen prosedur ini
├─ Cargo.toml                          <- Workspace Rust (7 crates)
├─ scripts/
│  └─ prepare_glb_for_bevy.py          <- Script normalisasi GLB (dekompresi + WebP->PNG + cek node/bounds)
├─ examples/
│  ├─ phonebank_commandr.manifest.json <- Manifest Phonebank (ports + behavior state machine)
│  ├─ mini_pc.manifest.json            <- Manifest Mini PC
│  ├─ wall_outlet.manifest.json        <- Manifest Sumber AC
│  └─ cable_ac_tactical.manifest.json  <- Manifest Kabel Tactical AC
├─ schemas/                            <- JSON Schema (manifest, catalog, scene)
└─ crates/
   ├─ sc-schema/   <- Skema Manifest, Catalog, Scene + Validator ketat
   ├─ sc-core/     <- Graf koneksi, propagasi sinyal, parser ekspresi, fisika Verlet, behavior engine (tanpa I/O)
   ├─ sc-assets/   <- Impor GLB/OBJ/FBX, report, registry, tanda tangan HMAC-SHA256
   ├─ sc-server/   <- Server Axum + RBAC + CSP + BodyLimit
   ├─ sc-studio/   <- Desktop IDE Studio (egui -> sc-studio.exe)
   ├─ sc-app/      <- Desktop 3D Runtime (Bevy -> sc-app.exe)
   └─ sc-cli/      <- Validator CLI (sc-cli.exe)
```

---

## 3. Prosedur Penggunaan & Build `.exe`

### Langkah 1 — Siapkan Model GLB Standar untuk Bevy
Pastikan model `.glb` tidak memakai `EXT_meshopt_compression` atau `EXT_texture_webp`, dan cek bounding box + posisi node port:

```powershell
# Jalankan dari root repo (membutuhkan node/npx dan python + pygltflib + pillow + trimesh)
python showcase/scripts/prepare_glb_for_bevy.py "Experiments Here/pelican_case_phonebank/phonebank.glb" "showcase/assets/models/phonebank.glb"
python showcase/scripts/prepare_glb_for_bevy.py "Experiments Here/pelican_case_phonebank/mini_pc.glb" "showcase/assets/models/mini_pc.glb"
```

### Langkah 2 — Validasi Manifest & Generate Schema (`sc-cli`)
```powershell
cd showcase
cargo run -p sc-cli -- validate examples/phonebank_commandr.manifest.json
cargo run -p sc-cli -- validate examples/mini_pc.manifest.json
```

### Langkah 3 — Jalankan Seluruh Test (M0 – M6)
```powershell
cd showcase
cargo test
```

### Langkah 4 — Build Binary Release `.exe`
```powershell
cd showcase
cargo build --release
```
Hasil `.exe` berada di `showcase/target/release/`:
- `sc-app.exe` (3D Showcase Runtime)
- `sc-studio.exe` (Studio IDE untuk upload model baru & pasang port)
- `sc-server.exe` (Backend Registry & Asset Pipeline)
- `sc-cli.exe` (Validator CLI)
