use bevy::prelude::*;
use bevy::render::render_asset::RenderAssetUsages;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use image::RgbaImage;

use crate::WorldRes;
use sc_core::{CoreWorld, PortAddr, PortState};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LaptopPhase {
    OffBatteryLow,
    LowBatteryFlash(f32),
    BootLoading(f32),
    NoConnection,
    OnlineReady,
}

#[derive(Resource)]
pub struct LaptopState {
    pub phase: LaptopPhase,
    pub loading_duration: f32,
}

impl Default for LaptopState {
    fn default() -> Self {
        Self {
            phase: LaptopPhase::OffBatteryLow,
            loading_duration: 4.0,
        }
    }
}

#[derive(Component)]
pub struct LaptopPowerBtn;

#[derive(Component)]
pub struct LaptopPowerLedMat(pub Handle<StandardMaterial>);

#[derive(Resource)]
pub struct LaptopScreenSurface {
    pub mat_handle: Option<Handle<StandardMaterial>>,
    pub image_handle: Handle<Image>,
    pub online_rgba: RgbaImage,
    pub last_key: (u8, i32), // (phase_tag, progress_bucket)
}

impl LaptopScreenSurface {
    pub fn from_embedded(images: &mut Assets<Image>) -> Self {
        let jpg_bytes = include_bytes!("../../../assets/ui/laptop_display.jpg");
        let online_rgba = image::load_from_memory(jpg_bytes)
            .expect("laptop_display.jpg valid")
            .to_rgba8();
        let (w, h) = online_rgba.dimensions();
        let blank = vec![0u8; (w * h * 4) as usize];
        let image_handle = images.add(Image::new(
            Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            TextureDimension::D2,
            blank,
            TextureFormat::Rgba8UnormSrgb,
            RenderAssetUsages::MAIN_WORLD | RenderAssetUsages::RENDER_WORLD,
        ));
        Self {
            mat_handle: None,
            image_handle,
            online_rgba,
            last_key: (255, -1),
        }
    }
}

pub fn laptop_has_dc_power(world: &CoreWorld) -> bool {
    let dc_state = world.port_state("laptop", "dc_in");
    if dc_state == Some(PortState::LinkUp) {
        return true;
    }
    // Juga izinkan jika dc_in terhubung ke adapter yang ujung satunya di sumber daya hidup
    let addr = PortAddr::new("laptop", "dc_in");
    world.connections.iter().any(|c| {
        if c.socket == addr {
            let other_end = if c.plug.port_id == "end_a" {
                PortAddr::new(&c.plug.instance_id, "end_b")
            } else {
                PortAddr::new(&c.plug.instance_id, "end_a")
            };
            world
                .connections
                .iter()
                .any(|oc| oc.plug == other_end && matches!(oc.socket.instance_id.as_str(), "wall" | "pb" | "pb2"))
        } else {
            false
        }
    })
}

pub fn laptop_has_lan_connection(world: &CoreWorld) -> bool {
    let lan_state = world.port_state("laptop", "lan");
    if lan_state == Some(PortState::LinkUp) {
        return true;
    }
    let addr = PortAddr::new("laptop", "lan");
    world.connections.iter().any(|c| {
        if c.socket == addr {
            let other_end = if c.plug.port_id == "end_a" {
                PortAddr::new(&c.plug.instance_id, "end_b")
            } else {
                PortAddr::new(&c.plug.instance_id, "end_a")
            };
            world
                .connections
                .iter()
                .any(|oc| oc.plug == other_end && matches!(oc.socket.instance_id.as_str(), "modem" | "wall"))
        } else {
            false
        }
    })
}

pub fn press_laptop_power_button(st: &mut LaptopState, dc_connected: bool) {
    if !dc_connected {
        st.phase = LaptopPhase::LowBatteryFlash(2.2);
        return;
    }
    match st.phase {
        LaptopPhase::OffBatteryLow | LaptopPhase::LowBatteryFlash(_) => {
            st.phase = LaptopPhase::BootLoading(st.loading_duration);
        }
        LaptopPhase::BootLoading(_) | LaptopPhase::NoConnection | LaptopPhase::OnlineReady => {
            st.phase = LaptopPhase::OffBatteryLow;
        }
    }
}

pub fn tick_laptop_state(st: &mut LaptopState, dt: f32, dc_connected: bool, lan_connected: bool) {
    if !dc_connected {
        match st.phase {
            LaptopPhase::BootLoading(_) | LaptopPhase::NoConnection | LaptopPhase::OnlineReady => {
                st.phase = LaptopPhase::LowBatteryFlash(2.2);
            }
            LaptopPhase::LowBatteryFlash(ref mut rem) => {
                *rem -= dt;
                if *rem <= 0.0 {
                    st.phase = LaptopPhase::OffBatteryLow;
                }
            }
            LaptopPhase::OffBatteryLow => {}
        }
        return;
    }

    match st.phase {
        LaptopPhase::LowBatteryFlash(ref mut rem) => {
            *rem -= dt;
            if *rem <= 0.0 {
                st.phase = LaptopPhase::OffBatteryLow;
            }
        }
        LaptopPhase::BootLoading(ref mut rem) => {
            *rem -= dt;
            if *rem <= 0.0 {
                st.phase = if lan_connected {
                    LaptopPhase::OnlineReady
                } else {
                    LaptopPhase::NoConnection
                };
            }
        }
        LaptopPhase::NoConnection | LaptopPhase::OnlineReady => {
            st.phase = if lan_connected {
                LaptopPhase::OnlineReady
            } else {
                LaptopPhase::NoConnection
            };
        }
        LaptopPhase::OffBatteryLow => {}
    }
}

pub fn step_laptop_state_system(
    time: Res<Time>,
    world_res: Res<WorldRes>,
    mut laptop: ResMut<LaptopState>,
) {
    let dc_up = laptop_has_dc_power(&world_res.0);
    let lan_up = laptop_has_lan_connection(&world_res.0);
    tick_laptop_state(&mut laptop, time.delta_secs(), dc_up, lan_up);
}

pub fn bind_rog_strix_screen_system(
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut screen_surf: ResMut<LaptopScreenSurface>,
    q_named: Query<(Entity, &Name, Option<&Children>), Added<Name>>,
    mut q_mat: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    for (ent, name, children) in q_named.iter() {
        if name.as_str() == "Screen" {
            let img_h = screen_surf.image_handle.clone();
            let mat = screen_surf
                .mat_handle
                .get_or_insert_with(|| {
                    materials.add(StandardMaterial {
                        base_color: Color::srgb(0.03, 0.03, 0.04),
                        base_color_texture: Some(img_h.clone()),
                        emissive_texture: Some(img_h),
                        emissive: LinearRgba::BLACK,
                        perceptual_roughness: 0.25,
                        ..default()
                    })
                })
                .clone();
            if let Ok(mut mat_comp) = q_mat.get_mut(ent) {
                mat_comp.0 = mat.clone();
            }
            if let Some(ch) = children {
                for &c in ch.iter() {
                    if let Ok(mut mat_comp) = q_mat.get_mut(c) {
                        mat_comp.0 = mat.clone();
                    }
                }
            }
        }
    }
}

pub fn update_laptop_visuals_system(
    time: Res<Time>,
    world_res: Res<WorldRes>,
    laptop: Res<LaptopState>,
    mut screen_surf: ResMut<LaptopScreenSurface>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    q_led: Query<&LaptopPowerLedMat>,
    mut last_led_key: Local<Option<(u8, bool, bool)>>,
) {
    let dc_up = laptop_has_dc_power(&world_res.0);
    let (phase_tag, prog_bucket) = match laptop.phase {
        LaptopPhase::OffBatteryLow => (0u8, 0i32),
        LaptopPhase::LowBatteryFlash(_) => (1u8, 0i32),
        LaptopPhase::BootLoading(rem) => {
            let frac = (1.0 - (rem / laptop.loading_duration)).clamp(0.0, 1.0);
            (2u8, (frac * 48.0).round() as i32)
        }
        LaptopPhase::NoConnection => (3u8, 0i32),
        LaptopPhase::OnlineReady => (4u8, 0i32),
    };

    if screen_surf.last_key != (phase_tag, prog_bucket) {
        screen_surf.last_key = (phase_tag, prog_bucket);
        let (w, h) = screen_surf.online_rgba.dimensions();
        let raw = match phase_tag {
            0 => render_solid_rgba(w, h, [8, 9, 12, 255]),
            1 => render_low_battery_rgba(w, h),
            2 => render_loading_rgba(w, h, prog_bucket as f32 / 48.0),
            3 => render_no_connection_rgba(w, h),
            _ => screen_surf.online_rgba.as_raw().clone(),
        };
        if let Some(img) = images.get_mut(&screen_surf.image_handle) {
            img.data = raw;
        }
        if let Some(ref mat_h) = screen_surf.mat_handle {
            if let Some(mat) = materials.get_mut(mat_h) {
                match phase_tag {
                    0 => {
                        mat.base_color = Color::srgb(0.03, 0.03, 0.04);
                        mat.emissive = LinearRgba::BLACK;
                    }
                    1 | 2 | 3 => {
                        mat.base_color = Color::WHITE;
                        mat.emissive = LinearRgba::rgb(0.90, 0.92, 0.96);
                    }
                    _ => {
                        mat.base_color = Color::WHITE;
                        mat.emissive = LinearRgba::rgb(0.82, 0.84, 0.88);
                    }
                }
            }
        }
    }

    let blink = (time.elapsed_secs() * 7.0).sin() > 0.0;
    let led_key = (phase_tag, dc_up, blink);
    if *last_led_key == Some(led_key) {
        return;
    }
    *last_led_key = Some(led_key);
    for led in q_led.iter() {
        if let Some(mat) = materials.get_mut(&led.0) {
            match laptop.phase {
                LaptopPhase::OffBatteryLow => {
                    if dc_up {
                        mat.base_color = Color::srgb(1.0, 0.55, 0.10);
                        mat.emissive = LinearRgba::rgb(1.0, 0.50, 0.08) * 2.4;
                    } else {
                        mat.base_color = Color::srgb(0.18, 0.18, 0.20);
                        mat.emissive = LinearRgba::BLACK;
                    }
                }
                LaptopPhase::LowBatteryFlash(_) => {
                    if blink {
                        mat.base_color = Color::srgb(1.0, 0.12, 0.12);
                        mat.emissive = LinearRgba::rgb(1.0, 0.10, 0.10) * 5.0;
                    } else {
                        mat.base_color = Color::srgb(0.25, 0.05, 0.05);
                        mat.emissive = LinearRgba::BLACK;
                    }
                }
                LaptopPhase::BootLoading(_) => {
                    if blink {
                        mat.base_color = Color::srgb(0.35, 0.85, 1.0);
                        mat.emissive = LinearRgba::rgb(0.30, 0.80, 1.0) * 4.5;
                    } else {
                        mat.base_color = Color::srgb(0.15, 0.45, 0.65);
                        mat.emissive = LinearRgba::rgb(0.12, 0.40, 0.60) * 2.0;
                    }
                }
                LaptopPhase::NoConnection => {
                    mat.base_color = Color::srgb(1.0, 0.75, 0.20);
                    mat.emissive = LinearRgba::rgb(1.0, 0.72, 0.18) * 4.0;
                }
                LaptopPhase::OnlineReady => {
                    mat.base_color = Color::srgb(0.35, 0.95, 1.0);
                    mat.emissive = LinearRgba::rgb(0.30, 0.95, 1.0) * 4.5;
                }
            }
        }
    }
}

fn render_solid_rgba(w: u32, h: u32, col: [u8; 4]) -> Vec<u8> {
    let mut img = RgbaImage::from_pixel(w, h, image::Rgba(col));
    let _ = &mut img;
    img.into_raw()
}

fn fill_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, col: [u8; 4]) {
    let iw = img.width() as i32;
    let ih = img.height() as i32;
    for py in y.max(0)..(y + h).min(ih) {
        for px in x.max(0)..(x + w).min(iw) {
            img.put_pixel(px as u32, py as u32, image::Rgba(col));
        }
    }
}

fn draw_thick_line(img: &mut RgbaImage, x0: f32, y0: f32, x1: f32, y1: f32, half_t: f32, col: [u8; 4]) {
    let min_x = (x0.min(x1) - half_t - 1.0).floor() as i32;
    let max_x = (x0.max(x1) + half_t + 1.0).ceil() as i32;
    let min_y = (y0.min(y1) - half_t - 1.0).floor() as i32;
    let max_y = (y0.max(y1) + half_t + 1.0).ceil() as i32;
    let iw = img.width() as i32;
    let ih = img.height() as i32;
    let vx = x1 - x0;
    let vy = y1 - y0;
    let len2 = (vx * vx + vy * vy).max(1e-5);
    for py in min_y.max(0)..=max_y.min(ih - 1) {
        for px in min_x.max(0)..=max_x.min(iw - 1) {
            let wx = px as f32 + 0.5 - x0;
            let wy = py as f32 + 0.5 - y0;
            let t = ((wx * vx + wy * vy) / len2).clamp(0.0, 1.0);
            let dx = wx - vx * t;
            let dy = wy - vy * t;
            if dx * dx + dy * dy <= half_t * half_t {
                img.put_pixel(px as u32, py as u32, image::Rgba(col));
            }
        }
    }
}

fn draw_ring(img: &mut RgbaImage, cx: f32, cy: f32, r_in: f32, r_out: f32, col: [u8; 4]) {
    let min_x = (cx - r_out - 1.0).floor() as i32;
    let max_x = (cx + r_out + 1.0).ceil() as i32;
    let min_y = (cy - r_out - 1.0).floor() as i32;
    let max_y = (cy + r_out + 1.0).ceil() as i32;
    let iw = img.width() as i32;
    let ih = img.height() as i32;
    let r2_in = r_in * r_in;
    let r2_out = r_out * r_out;
    for py in min_y.max(0)..=max_y.min(ih - 1) {
        for px in min_x.max(0)..=max_x.min(iw - 1) {
            let dx = px as f32 + 0.5 - cx;
            let dy = py as f32 + 0.5 - cy;
            let d2 = dx * dx + dy * dy;
            if d2 >= r2_in && d2 <= r2_out {
                img.put_pixel(px as u32, py as u32, image::Rgba(col));
            }
        }
    }
}

fn render_loading_rgba(w: u32, h: u32, prog: f32) -> Vec<u8> {
    let bg = [32, 34, 41, 255];
    let white = [245, 247, 252, 255];
    let blue = [37, 99, 235, 255];
    let mut img = RgbaImage::from_pixel(w, h, image::Rgba(bg));

    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.40;
    let r = (h as f32 * 0.13).max(40.0);
    let thick = (r * 0.085).max(3.0);

    // Logo lingkaran + puncak A putih (sesuai gambar Loading)
    draw_ring(&mut img, cx, cy, r - thick, r, white);
    let top_y = cy - r * 0.68;
    let bot_y = cy + r * 0.78;
    let spread_x = r * 0.55;
    // Potong celah tipis gelap di lingkaran tempat kaki A menembus
    draw_thick_line(&mut img, cx, top_y, cx - spread_x, bot_y, thick * 1.15, bg);
    draw_thick_line(&mut img, cx, top_y, cx + spread_x, bot_y, thick * 1.15, bg);
    // Kaki A putih di tengah
    draw_thick_line(&mut img, cx, top_y, cx - spread_x * 0.92, bot_y * 0.985, thick * 0.52, white);
    draw_thick_line(&mut img, cx, top_y, cx + spread_x * 0.92, bot_y * 0.985, thick * 0.52, white);

    // Teks "Loading"
    let text_cy = (h as f32 * 0.61) as i32;
    let font_px = ((h as f32 * 0.065) as i32).max(24);
    draw_text_centered(&mut img, "Loading", w as i32 / 2, text_cy, font_px, white);

    // Progress bar putih + slider biru aktif
    let bar_w = (w as f32 * 0.24) as i32;
    let bar_h = ((h as f32 * 0.012) as i32).max(6);
    let bar_x = w as i32 / 2 - bar_w / 2;
    let bar_y = (h as f32 * 0.70) as i32;
    fill_rect(&mut img, bar_x, bar_y, bar_w, bar_h, white);

    // Fill biru bergerak halus (kombinasi slider + progress)
    let fill_w = (bar_w as f32 * prog.clamp(0.08, 1.0)) as i32;
    fill_rect(&mut img, bar_x, bar_y, fill_w, bar_h, blue);

    img.into_raw()
}

fn render_no_connection_rgba(w: u32, h: u32) -> Vec<u8> {
    let bg = [24, 27, 34, 255];
    let amber = [245, 158, 11, 255];
    let white = [245, 247, 252, 255];
    let sub = [160, 172, 190, 255];
    let mut img = RgbaImage::from_pixel(w, h, image::Rgba(bg));

    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.36;
    let r = (h as f32 * 0.11).max(32.0);
    draw_ring(&mut img, cx, cy, r - 6.0, r, amber);
    draw_thick_line(&mut img, cx - r * 0.45, cy - r * 0.45, cx + r * 0.45, cy + r * 0.45, 4.0, amber);
    draw_thick_line(&mut img, cx - r * 0.45, cy + r * 0.45, cx + r * 0.45, cy - r * 0.45, 4.0, amber);

    let title_px = ((h as f32 * 0.075) as i32).max(28);
    draw_text_centered(&mut img, "NO CONNECTION", w as i32 / 2, (h as f32 * 0.58) as i32, title_px, white);
    let sub_px = ((h as f32 * 0.032) as i32).max(14);
    draw_text_centered(
        &mut img,
        "CONNECT LAN CABLE TO RJ45 PORT",
        w as i32 / 2,
        (h as f32 * 0.69) as i32,
        sub_px,
        sub,
    );

    img.into_raw()
}

fn render_low_battery_rgba(w: u32, h: u32) -> Vec<u8> {
    let bg = [18, 18, 22, 255];
    let red = [239, 68, 68, 255];
    let white = [245, 247, 252, 255];
    let sub = [200, 180, 180, 255];
    let mut img = RgbaImage::from_pixel(w, h, image::Rgba(bg));

    let bw = (w as f32 * 0.16) as i32;
    let bh = (h as f32 * 0.14) as i32;
    let bx = w as i32 / 2 - bw / 2;
    let by = (h as f32 * 0.28) as i32;
    let t = 6;
    fill_rect(&mut img, bx, by, bw, t, white);
    fill_rect(&mut img, bx, by + bh - t, bw, t, white);
    fill_rect(&mut img, bx, by, t, bh, white);
    fill_rect(&mut img, bx + bw - t, by, t, bh, white);
    fill_rect(&mut img, bx + bw, by + bh / 3, 10, bh / 3, white);
    fill_rect(&mut img, bx + t + 6, by + t + 6, (bw / 6).max(10), bh - 2 * t - 12, red);

    let title_px = ((h as f32 * 0.072) as i32).max(26);
    draw_text_centered(&mut img, "BATTERY LOW", w as i32 / 2, (h as f32 * 0.56) as i32, title_px, red);
    let sub_px = ((h as f32 * 0.032) as i32).max(14);
    draw_text_centered(
        &mut img,
        "PLUG POWER ADAPTER TO POWER ON",
        w as i32 / 2,
        (h as f32 * 0.67) as i32,
        sub_px,
        sub,
    );

    img.into_raw()
}

fn glyph_ascii_5x7(ch: char) -> [u8; 7] {
    match ch {
        'A' | 'a' => [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
        'B' | 'b' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
        'C' | 'c' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        'D' | 'd' => [0b11100, 0b10010, 0b10001, 0b10001, 0b10001, 0b10010, 0b11100],
        'E' | 'e' => [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
        'G' | 'g' => [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
        'I' | 'i' => [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        'J' | 'j' => [0b00111, 0b00010, 0b00010, 0b00010, 0b10010, 0b10010, 0b01100],
        'L' | 'l' => [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
        'N' | 'n' => [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
        'O' | 'o' => [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'P' | 'p' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
        'R' | 'r' => [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
        'T' | 't' => [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
        'U' | 'u' => [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
        'W' | 'w' => [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
        'Y' | 'y' => [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        ' ' => [0; 7],
        _ => [0b01110, 0b10001, 0b00001, 0b00110, 0b00100, 0b00000, 0b00100],
    }
}

fn draw_text_centered(img: &mut RgbaImage, text: &str, cx: i32, cy: i32, font_px: i32, col: [u8; 4]) {
    let scale = (font_px / 7).max(2);
    let char_w = 5 * scale;
    let gap = scale;
    let total_w = (text.chars().count() as i32) * (char_w + gap) - gap;
    let start_x = cx - total_w / 2;
    let start_y = cy - (7 * scale) / 2;
    for (ci, ch) in text.chars().enumerate() {
        let rows = glyph_ascii_5x7(ch);
        let gx = start_x + ci as i32 * (char_w + gap);
        for (r, &bits) in rows.iter().enumerate() {
            for c in 0..5 {
                if (bits >> (4 - c)) & 1 == 1 {
                    fill_rect(img, gx + c * scale, start_y + r as i32 * scale, scale, scale, col);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn laptop_workflow_requires_adapter_then_4s_load_then_lan_check() {
        let mut st = LaptopState::default();
        assert_eq!(st.phase, LaptopPhase::OffBatteryLow);

        // 1. Tekan power tanpa adapter -> gimmick Battery Low
        press_laptop_power_button(&mut st, false);
        assert!(matches!(st.phase, LaptopPhase::LowBatteryFlash(_)));
        tick_laptop_state(&mut st, 3.0, false, false);
        assert_eq!(st.phase, LaptopPhase::OffBatteryLow);

        // 2. Colok adapter & tekan power -> fase 1 Loading 4 detik
        press_laptop_power_button(&mut st, true);
        assert!(matches!(st.phase, LaptopPhase::BootLoading(_)));
        tick_laptop_state(&mut st, 2.0, true, false);
        assert!(matches!(st.phase, LaptopPhase::BootLoading(_)));

        // 3. Setelah 4 detik tanpa LAN -> NO CONNECTION
        tick_laptop_state(&mut st, 2.5, true, false);
        assert_eq!(st.phase, LaptopPhase::NoConnection);

        // 4. Colok LAN -> layar berubah menjadi OnlineReady
        tick_laptop_state(&mut st, 0.1, true, true);
        assert_eq!(st.phase, LaptopPhase::OnlineReady);

        // 5. Cabut adapter -> kembali LowBatteryFlash lalu OffBatteryLow
        tick_laptop_state(&mut st, 0.1, false, true);
        assert!(matches!(st.phase, LaptopPhase::LowBatteryFlash(_)));
    }
}
