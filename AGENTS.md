<!-- antislop:start -->
## antislop
For UI, copy, people, mobile layout, code comments, or a pixel clone from a reference, read these installed skill files directly (use these paths even if a same-named global skill exists):
- Core filter, UI, copy, or code comments: `.opencode/skills/antislop/SKILL.md`
- UI / visual: `.opencode/skills/antislop-ui/SKILL.md`
- Copy & text: `.opencode/skills/antislop-copywriting/SKILL.md`
- People: `.opencode/skills/antislop-human/SKILL.md`
- Mobile / responsive: `.opencode/skills/antislop-layoutmobile/SKILL.md`
- Code comments: `.opencode/skills/antislop-code/SKILL.md`
- Pixel clone or measured design spec: `.opencode/skills/antislop-pixel/SKILL.md`
Before starting UI, web, copy, or code comment work, follow the core's "Two Usage Modes" section in strict order: explicit session instruction first, then global preference, then ask. A session instruction always wins. For a resolved mode, say `antislop active: <mode> (session override).` or `antislop active: <mode> (global preference).` once before presenting findings or making edits, using the actual mode and source. Acknowledging the user's request without naming the source does not replace this notice. For a task with no UI, copy, interface, or comment surface, do not load or apply antislop and do not ask the mode question.
Only an explicit choice of antislop during or after selects a session mode. A request to review, audit, or avoid file edits does not select a mode; read the global preference in that case. Another skill's mode does not select antislop's mode.
If the mode is unresolved, ask during/after and end the response; wait for the answer before any UI review, planning, or concept. For read-only tasks, put the active-mode notice only at the start of the final answer, never in progress messages. For editing tasks, announce before the first edit and omit it from the final answer.
To update antislop later: `npx antislop-ai --update`, or run `npx antislop-ai` and pick Overwrite them.
<!-- antislop:end -->

# Office-Showcase-Rust

Showcase platform 3D (Bevy + Rust). Rust workspace, 7 crate.

## Peta crate

| Crate | Isi |
|---|---|
| `sc-schema` | `ModuleManifest`, `Catalog` konektor |
| `sc-core` | Graf koneksi & state machine perangkat |
| `sc-assets` | Importer GLB/OBJ/FBX, `ModuleRegistry` (HMAC-SHA256) |
| `sc-app` | Runtime 3D Bevy, fisika kabel Verlet, `hot_reload_modules_system` |
| `sc-studio` | IDE authoring: Outliner, Viewport, Inspector, publish |
| `sc-server` | Server-side |
| `sc-cli` | CLI |

Detail alur data ada di `ARCHITECTURE.md`. Prosedur modular ada di `PROSEDUR_MODULAR_RUST_SHOWCASE.md`.

## Aturan kerja

1. **Jangan pernah** menjalankan `glob`/`grep` tanpa `path` yang spesifik. Selalu batasi ke `crates/<nama>/src`.
2. **Jangan pernah** membaca, mencari, atau mengindeks `target/` (50 GB, 60 ribu file build artifact).
3. **Jangan pernah** membaca atau menulis `credentials.json`.
4. Sebelum menyatakan selesai: `cargo fmt --all` dan `cargo clippy --workspace --all-targets`.
5. Perubahan sekecil mungkin. Satu perubahan = satu crate kalau bisa.
6. Jangan mengubah `Cargo.toml` workspace atau menambah dependency tanpa konfirmasi.
7. File `.glb`, `.fbx`, dan `data/` itu binary besar. Jangan di-edit manual, jangan di-copy berulang.
8. Kalau butuh konteks desain, baca `ARCHITECTURE.md` dulu sebelum membuka file `main.rs` yang panjang.

## Gaya kode

- Ikuti gaya yang sudah ada di crate yang diubah. Jangan refactor gaya crate lain.
- Komentar hanya kalau menjelaskan *kenapa*, bukan *apa*. Ikuti skill `antislop-code`.
- Teks yang dilihat user (UI, laporan, toast) ikut skill `antislop` + `antislop-copywriting`.
