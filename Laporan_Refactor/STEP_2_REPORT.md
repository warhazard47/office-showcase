# Step 2: Viewport menampilkan semua objek

- **Langkah:** 2
- **File diubah:**
  - `crates/sc-studio/src/main.rs`: Semua `SceneObject` yang `visible` selalu dirender di Viewport terlepas dari checkbox `Grid Meja`; klik objek di Viewport memilihnya di Outliner; label port hanya tampil saat port terpilih atau di-hover agar tidak bertumpuk.
- **Tes manual:**
  - 4 objek di Outliner tampil bersamaan di Viewport.
  - Uncheck satu objek -> hanya objek itu yang hilang dari Viewport.
  - Klik objek lain di Viewport -> seleksi di Outliner & Inspector ikut berpindah.
- **Hasil build & test:** Dijalankan via `cargo test && cargo build --release -p sc-studio`.
