# Progress Lite Three.js

Catatan lanjutan untuk versi web Lite (`?mode=lite`). Tujuannya: paritas fungsi dengan
versi Bevy HD, tanpa membebani mesin kelas MacBook 2017.

## Cara menjalankan

```powershell
cargo run -p sc-server
# buka http://localhost:8080/?mode=lite
```

- Port default `0.0.0.0:8080`, bisa diganti lewat `SC_LISTEN_ADDR`.
- Folder Lite dicari di `SC_LITE_DIR`, lalu `crates/sc-app/lite`.
- `sc-server` melayani `/lite/*`, memetakan `.glb` ke `model/gltf-binary`, dan mengarahkan
  `?mode=lite` ke `lite/index.html`. Server statis biasa tidak cukup karena MIME GLB
  menentukan loader mana yang dipakai browser.

File yang dipakai:

| File | Isi |
|---|---|
| `crates/sc-app/lite/index.html` | seluruh aplikasi Lite (Three.js, UI, state) |
| `crates/sc-app/lite/vendor/GLTFLoader.js` | loader GLTF r170 |
| `crates/sc-app/dist/assets/models/phonebank_web.glb` | model phonebank 3,22 MB (jangan pakai `phonebank.glb` 20,29 MB) |
| `assets/ui/ui_bg_clean.png` + `ui_layout.json` | gambar + layout layar phonebank, dipakai bersama HD |
| `examples/phonebank_commandr.manifest.json` | acuan variabel, state, dan timer |
| `crates/sc-app/src/main.rs` | acuan perilaku HD |
| `crates/sc-app/src/screen_ui.rs` | acuan render layar (glyph 5x7, posisi teks, overlay) |

## Status

Empat slice sudah masuk `main`:

| Commit | Isi |
|---|---|
| `032b763` | model GLB asli menggantikan placeholder, lid, layar, Cabut Semua/Auto-Wire, Power, pintu rack, preset kamera |
| `a977d60` | plug LAN bisa ditarik, pose plug dari keyframe klip, snap dan animasi insert 0,25 s |
| `94b8e0e` | satu sumber kebenaran `cables`/`consoles`, overlay layar, suhu berjalan, fase status HD, Power butuh AC |
| `58e0eb4` | layar bisa difokuskan + 6 tombol sentuh, tombol power fisik per case, kabel AC/LAN PB#2 |
| `a5243ec` | kabel USB3 & USB-C PB#1/PB#2 bisa dicabut-pasang lewat koridor tengah tanpa menyilang LAN |
| `3e9b850` | layar rak memakai aset HD `ui_bg_rack.png` + `ui_layout_rack.json`, kabinet berongga, fokus & tombol sentuh |
| `c690f6f` | laptop ROG Strix G16 asli (`rog_strix_g16.glb`), 5 fase daya/LAN, tombol power/LED fisik, dan plug DC/LAN GLB |
| `c4ac8b4` | rak server 5 tray asli (`rack_server_single.glb`), animasi pintu depan/belakang & tarik tray (`0.34 m`), serta 5 unit console + LCD (`rack_d1`..`rack_d5`) |
| `2ccc6c8` | fisika kabel Verlet JS ringan (gravitasi, constraint jarak, tabrakan meja, tidur saat diam) |
| slice ini | kunci orbit kamera saat fokus layar, model `Battery_Box_Device.glb` + `mini_pc.glb`, dan ringkasan kabel ringkas |

Yang sudah jalan di Lite:

- Layar phonebank memakai `ui_bg_clean.png` + `ui_layout.json` yang sama dengan HD,
  dirender 383x512 (setengah resolusi, sama seperti `downscale_half` di HD).
- Klik layar pertama memfokuskan kamera (target tengah layar, jarak 0,22 m, offset
  `(0, 0.216, 0.041)`), klik berikutnya menekan tombol. `Esc` keluar dan mengembalikan kamera.
- Tombol sentuh: WAKE (timer 2 s), POWER ON (butuh woken), CONNECT (+1 hanya saat phones on),
  DISCONNECT (nol), POWER OFF (timer 2 s lalu reset), DISPLAY OFF (tap layar menyalakan lagi).
- Tombol power fisik per phonebank (LED kecil di panel depan). AC ada: display off jadi nyala,
  console nyala jadi reset penuh, console mati jadi nyala. AC lepas: muncul hint.
- Kabel AC/LAN PB#2 bisa dicabut dan dicolok. PB#2 mulai tanpa AC dan tanpa LAN, sama seperti HD.
- Kabel USB3 & USB-C di PB#1 dan PB#2 bisa dicabut dan dicolok (`usb1`, `usb2`, `usbc1`, `usbc2`), mulai terpasang dan mengalir di koridor dalam tanpa menyilang LAN. Mencabut USB tidak memutus AC atau layar.
- Rak server 5 tray memakai `rack_server_single.glb` (dimuat malas setelah laptop), animasi pintu depan/belakang & tarik tray (`0,34 m`, hanya saat pintu depan terbuka), tombol power + LED fisik per tray, serta 5 unit console independen (`rack_d1`..`rack_d5`) dengan layar LCD masing-masing (`D5` menyala awal).
- Laptop ROG Strix G16 memakai `rog_strix_g16.glb` (dimuat setelah `phonebank_web.glb`), tombol power + LED fisik (`OffBatteryLow` -> `LowBatteryFlash` 2,2 s -> `BootLoading` 4,0 s -> `NoConnection` / `OnlineReady` dengan `laptop_display.jpg`), serta kabel DC (`plug_dc_barrel.glb`) dan RJ45 (`plug_rj45.glb`) yang bisa dicabut-pasang.
- Suhu jalan tiap 1,5 s (random walk `temp_l` 26..31 langkah 0,4; `temp_r` 22..27 langkah 1,0).
- `signal.lost:ac_in` mereset console ke default. LAN tidak mematikan layar, hanya AC.
- Kabel plug memakai integrator Verlet JS minimal (sementara sebelum `sc-core` WASM): gravitasi, constraint jarak, pantulan/lantai meja `y >= 0.008`, dan otomatis berhenti saat konvergen agar GPU tetap 0% ketika diam.
- Saat fokus layar (`focusedScreen`), rotasi dan geser kamera (`enableRotate`/`enablePan`) dikunci agar layar tidak keluar bingkai (`Esc` atau klik luar membuka kembali).
- Battery Box dan Mini PC memakai model asli `Battery_Box_Device.glb` dan `mini_pc.glb` (dimuat malas setelah rak) menggantikan kotak placeholder, serta ringkasan kabel dock diringkas dalam satu baris (`AC`, `LAN`, `USB`, `LapDC`).

## Detail yang mudah salah

- **UV layar**: node `device_screen` memakai UV glTF, jadi texture canvas diset `flipY = false`.
  Layout memakai `px = u * 765`, `py = v * 1024` dengan origin kiri-atas.
- **Snap plug**: jarak yang dipakai `min(jarak 3D, jarak tegak lurus sinar ke socket)`, persis
  seperti `drag_plug_system` di HD. Tanpa jarak sinar, plug yang diseret di bidang menghadap
  kamera gagal snap saat kamera miring.
- **Pose plug**: klip `plug_in_*` hanya dipakai sebagai sumber pose (keyframe pertama = tercabut,
  terakhir = masuk penuh). Klipnya tidak pernah diputar. Animasi insert dibuat sendiri 0,25 s
  dengan ease-out kubik.
- **LED power**: di HD tombol ini berada di `(0.160, 0.064, 0.120)` phonebank-local, yaitu tepat
  di port AC, sehingga tertutup colokan. Di Lite digeser ke `x = 0.090` supaya tetap terlihat
  dan tidak kalah oleh drag colokan AC. Semantik kliknya tetap sama.
- **Pintu case**: layar hanya bisa diklik saat lid terbuka (`owner.open`). Klik case di luar
  layar menutup lid sekaligus keluar dari mode fokus.
- **Kabel AC**: model tidak punya node kabel AC, jadi colokan AC PB#1 dan PB#2 dibuat sebagai
  mesh kecil (kotak kuning) yang ikut sistem plug yang sama.
- **Port world**: `port_power` PB#1 di `(-0.18, 0.064, 0.037)`, PB#2 di `(0.50, 0.064, 0.037)`.
  `port_lan` PB#1 `(-0.19, 0.038, 0.033)`, PB#2 `(0.49, 0.038, 0.033)`.
- **Console default**: `connected` mulai 0 (bukan 20 dari manifest), mengikuti `ConsoleState::default()`.

## Cara memverifikasi di browser

Ada hook uji `window.__lite` (tidak dipakai UI): `uiPoint`, `buttonPoint`, `plugPoint`,
`portPoint`, `ledPoint`, `focus`, plus state `consoles`, `cables`, `plugs`, `cords`, `screens`.

```js
const [x, y] = __lite.uiPoint('pb1', 0.5, 0.5);       // tengah layar
__lite.buttonPoint('pb1', 'wake');                     // tengah tombol WAKE
__lite.plugPoint('pb2', 'port_power');                 // posisi colokan AC PB#2
```

Klik sintetis:

```js
const c = document.getElementById('c');
const ev = (t, x, y, b) => c.dispatchEvent(new PointerEvent(t, {
  clientX: x, clientY: y, button: 0, buttons: b, pointerId: 1,
  pointerType: 'mouse', isPrimary: true, bubbles: true, cancelable: true,
}));
ev('pointerdown', x, y, 1); ev('pointerup', x, y, 0);
```

Catatan: `setPointerCapture` melempar `NotFoundError` untuk pointer sintetis. Itu artefak tes,
sudah ditangkap `try/catch` dan bukan bug aplikasi.

Urutan uji yang sudah dijalankan:

1. Muat bersih: PB#1 AC+LAN masuk dan nyala, PB#2 AC+LAN tercabut dan mati, tanpa error konsol.
2. Klik layar PB#2: fokus. WAKE, tunggu 2,2 s (LED cyan berkedip lalu biru), POWER ON, CONNECT
   dua kali (count 2), DISPLAY OFF (layar redup), tap layar (nyala lagi), POWER OFF, tunggu 2,2 s
   (count 0, standby).
3. Tarik colokan AC PB#2 ke socket: snap, animasi masuk, LED hijau setelah tombol ditekan.
4. Tarik LAN PB#1: PB#1 tetap ON, layar tetap terang, panel menampilkan Terputus.
5. Cabut Semua: semua plug keluar, ketiga console reset, tombol Power nonaktif.
6. Auto-Wire: semua plug masuk, PB#1 + rack nyala, PB#2 tetap mati.
7. Escape keluar fokus; klik case menutup lid dan mengembalikan kamera.

## Sisa pekerjaan (urutan yang masuk akal)

1. **State layer**: sekarang JS kecil yang meniru `sc-core`. Rencana jangka panjang: kompilasi
   `sc-core` ke WASM supaya aturan state tidak ditulis dua kali.

## Aturan kerja repo

- Jangan menyentuh `target/`, `credentials.json`, dan file biner `.glb`/`.fbx`.
- Satu slice satu commit. Sebelum selesai: `cargo fmt --all` dan
  `cargo clippy --workspace --all-targets` (warning lama dibiarkan).
- Teks UI dan komentar ikut skill antislop. Komentar menjelaskan alasan, bukan mengulang kode.
