# Step 3: Upload Asset yang benar (Auto-Fit, Auto-Place, Draft di Scene)

- **Langkah:** 3
- **File diubah:**
  - `crates/sc-studio/src/lib.rs`: Menambahkan `ModelUnit`, `compute_auto_fit()`, dan `compute_auto_place()` (deteksi NaN/AABB nol, warning scale ekstrem, pivot tengah-bawah, penempatan bebas overlap jarak 5cm).
  - `crates/sc-studio/src/main.rs`: `import_from_path` otomatis menambahkan objek `(Draft)` ke `Scene.objects` + `Selection`; Inspector tab `Info` dilengkapi pilihan Unit (`mm`/`cm`/`m`/`inch`), Target (`18`/`28`/`31`/`38` cm), dan input ukuran `W x D x H (cm)` yang langsung menghitung ulang scale.
- **Tes manual:**
  - Upload model `GLB`/`OBJ`/`FBX` -> langsung muncul di Outliner dengan label `(Draft)` dan tertata di kanan objek lain tanpa overlap.
  - Ubah `Target (cm)` atau ketik `W/D/H` -> ukuran objek di Viewport berubah seketika dan tetap menempel di `Y = 0`.
- **Hasil build & test:** Dijalankan via `cargo test && cargo build --release -p sc-studio`.
