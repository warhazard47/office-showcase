# Step 5: Simpan Layout (`data/scenes/default.json`)

- **Langkah:** 5
- **File diubah:**
  - `crates/sc-studio/src/main.rs`: Menambahkan tombol **Simpan Layout** di Toolbar untuk menyimpan posisi & scale tiap `SceneObject` ke `data/scenes/default.json`.
  - `crates/sc-app/src/main.rs`: `load_published_modules` membaca `data/scenes/default.json` bila tersedia agar layout di `sc-app.exe` sinkron dengan yang ditata di Studio.
- **Hasil build & test:** Dijalankan via `cargo test && cargo build --release -p sc-studio -p sc-app`.
