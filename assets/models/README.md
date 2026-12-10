# Model 3D polish — Office 3D Showcase (Phonebank COMMANDR)

Semua file `.glb`: **satuan meter, Y atas, depan laptop = +Z**, material PBR (langsung jalan sebagai StandardMaterial di Bevy).

## Isi
| File | Isi |
|---|---|
| `rog_strix_g16.glb` | Laptop ROG Strix G16 (±17k segitiga). Port berlubang dengan rongga dan isi: **kiri** DC-in, RJ45 2.5G (+LED), HDMI, USB-C x2; **kanan** USB-A x2 (lidah biru + kontak emas), jack audio 3.5mm. Keyboard 100+ tombol dengan RGB underglow, touchpad, ventilasi, engsel, kaki karet, lid terbuka 105 derajat |
| `plug_rj45 / usb_a / usb_c / dc_barrel / ac_type_cf / iec_c13.glb` | Konektor kabel + stub kabel ±9 cm. RJ45 bening dengan 8 kontak emas, latch, boot biru; USB-A/C berkontak emas di dalam shell; DC barrel; colokan 2 pin bulat (tipe C/F); IEC C13 |
| `socket_rj45 / usb_a / usb_c / dc_barrel / hdmi / audio / ac_type_cf / iec_c14.glb` | Modul port berlubang untuk dipasang di modem, hub, phonebank, power strip agar detailnya sama dengan laptop |
| `preview/*.png` | Render pengecekan dari file GLB yang sama |
| `generator/` | Script Python pembuat semua model (ubah dimensi/warna, lalu `python build_all.py`) |

## Konvensi colok (untuk drag and drop / Auto-Wire)
- **Socket**: origin = tengah mulut port, **+Z = keluar dari device**.
- **Plug**: origin = bidang mulut socket saat **tercolok penuh**; ujung colok di -Z, kabel ke +Z.
- Menancapkan kabel cukup: `plug.transform = anchor.global_transform` (tanpa offset).
- Anchor laptop: `port_DC_In_1`, `port_RJ45_LAN_1`, `port_HDMI_1`, `port_USB_C_1`, `port_USB_C_2`, `port_USB_A_1`, `port_USB_A_2`, `port_Audio35_1`.
- Plug punya node `plug_tip` dan `cable_end` (titik awal kabel dinamis Bezier/tube, arah +Z).
- Layar: node `Screen` (quad 16:10, UV (0,0) = kiri-atas) — ganti materialnya dengan texture UI Android yang sudah ada. Lid = node `Lid` (pivot engsel, putar sumbu X).
- Warna kabel LAN = material `cable_lan`, kabel lain `cable_black`; bisa di-override dari kode.

## Bevy 0.15 (belum dikompilasi, sesuaikan path)
```rust
commands.spawn(SceneRoot(asset_server.load(
    GltfAssetLabel::Scene(0).from_asset("models/rog_strix_g16.glb"))));
// cari entity ber-Name "port_RJ45_LAN_1" setelah scene ter-spawn,
// lalu spawn plug dengan GlobalTransform yang sama.
```

## Update: inlet AC phonebank (`socket_iec_c14.glb`)
Inlet IEC C14 berflens seperti foto referensi: flens 47x28 mm (sudut membulat), 2 lubang baut jarak 40 mm, shroud menonjol 6 mm, 3 pin logam di dalam rongga 14 mm. Origin = bibir shroud (+Z = keluar dari case), jadi `plug_iec_c13.glb` tercolok persis dengan transform yang sama. Pasang di sisi phonebank menggantikan plane datar yang sekarang; muka flens ada 6 mm di belakang origin (z = -6).

## Update: konektor tactical / industri
| File | Isi |
|---|---|
| `socket_cee_blue_16a.glb` | Inlet panel CEE/IEC 60309 biru 3 pin, flens kotak abu-abu 80x80 mm dengan 4 lubang baut, pin emas, tab penanda di bawah |
| `plug_cee_blue_16a.glb` | Konektor kabel betina CEE: insert hitam 3 lubang berbibir emas, cincin kopling beralur biru, boot karet, kabel hitam tebal |
| `socket_mil_circular_4p.glb` | Receptacle panel militer bulat olive, flens 70x70 mm, 3 lug bayonet, insert hijau dengan 4 pin emas + pusat perak |
| `plug_mil_circular_4p_rightangle.glb` | Colokan militer siku: cincin kopling beralur, insert hijau 4 soket emas + hex pusat, backshell siku, kabel hitam dengan band label putih ("DC POWER") |
Konvensi sama: origin socket = bibir shroud/shell (+Z keluar), plug tercolok dengan transform yang sama. Plug siku: kabel keluar ke bawah (-Y); node `cable_end` sudah diputar sehingga +Z node = arah kabel.
Rebuild: `python generator/build_tactical.py <folder_output>`.

## Update: plug tanpa "sumpit" kaku
Semua `plug_*.glb` sekarang berakhir di boot karet + sambungan sangat pendek (8 mm). Kabel panjangnya harus dibuat dinamis (Bezier/tube) mulai dari node `cable_end` (arah +Z node = arah kabel). Radius kabel ada di `extras.cable_radius_m` node tersebut, supaya tube-nya pas dengan lubang boot. Band label putih "DC POWER" tidak ikut (bagian dari kabel dinamis, bukan plug).
