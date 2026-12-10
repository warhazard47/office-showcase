# Step 1: Scene sebagai Sumber Kebenaran

- **Langkah:** 1
- **File diubah:**
  - `crates/sc-studio/src/main.rs`: Menyatukan daftar objek ke `Scene { objects: Vec<SceneObject> }` dan `Selection { object_id, port_id }`; Outliner, Inspector, dan node list membaca dari `Scene` & `Selection`.
  - `ARCHITECTURE.md`: Dokumentasi ringkas struct utama, alur data, dan peta file.
- **Tes manual:**
  - Buka `sc-studio.exe` -> Outliner menampilkan seluruh objek `Scene` (`Pelican Phonebank`, `Mini PC`, `Wall Outlet`, `new_device@1.0.0`).
  - Klik tiap objek di Outliner -> `Selection` berpindah, Inspector (`Info`/`Ports`) & node list berganti sesuai objek terpilih.
- **Hasil build & test:** Dijalankan via `cargo test && cargo build --release -p sc-studio`.
