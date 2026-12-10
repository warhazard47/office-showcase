use image::RgbaImage;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
pub struct UiLayout {
    pub texture: UiTextureInfo,
    pub buttons: HashMap<String, UiButtonRect>,
    pub text: UiTextLayout,
}

#[derive(Debug, Deserialize)]
pub struct UiTextureInfo {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UiButtonRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub enabled: bool,
}

#[derive(Debug, Deserialize)]
pub struct UiTextLayout {
    pub count: UiTextPos,
    pub temp_left: UiTextPos,
    pub temp_right: UiTextPos,
}

#[derive(Debug, Deserialize)]
pub struct UiTextPos {
    #[serde(default)]
    pub cx: i32,
    #[serde(default)]
    pub x: i32,
    pub cy: i32,
    pub font_px: i32,
}

pub struct ScreenSurfaceRenderer {
    pub base_rgba: RgbaImage,
    pub layout: UiLayout,
}

impl ScreenSurfaceRenderer {
    pub fn from_embedded() -> Self {
        let png_bytes = include_bytes!("../../../assets/ui/ui_bg_clean.png");
        let layout_str = include_str!("../../../assets/ui/ui_layout.json");
        let base_rgba = image::load_from_memory(png_bytes)
            .expect("ui_bg_clean.png valid")
            .to_rgba8();
        let layout: UiLayout = serde_json::from_str(layout_str).expect("ui_layout.json valid");
        Self { base_rgba, layout }
    }

    pub fn from_rack_embedded() -> Self {
        let png_bytes = include_bytes!("../../../assets/ui/ui_bg_rack.png");
        let layout_str = include_str!("../../../assets/ui/ui_layout_rack.json");
        let base_rgba = image::load_from_memory(png_bytes)
            .expect("ui_bg_rack.png valid")
            .to_rgba8();
        let layout: UiLayout = serde_json::from_str(layout_str).expect("ui_layout_rack.json valid");
        Self { base_rgba, layout }
    }

    pub fn downscale_half(&mut self) {
        let nw = (self.layout.texture.width / 2).max(1);
        let nh = (self.layout.texture.height / 2).max(1);
        self.base_rgba = image::imageops::resize(
            &self.base_rgba,
            nw,
            nh,
            image::imageops::FilterType::Triangle,
        );
        self.layout.texture.width = nw;
        self.layout.texture.height = nh;
        for rect in self.layout.buttons.values_mut() {
            rect.x /= 2;
            rect.y /= 2;
            rect.w /= 2;
            rect.h /= 2;
        }
        self.layout.text.count.cx /= 2;
        self.layout.text.count.x /= 2;
        self.layout.text.count.cy /= 2;
        self.layout.text.count.font_px /= 2;
        self.layout.text.temp_left.cx /= 2;
        self.layout.text.temp_left.x /= 2;
        self.layout.text.temp_left.cy /= 2;
        self.layout.text.temp_left.font_px /= 2;
        self.layout.text.temp_right.cx /= 2;
        self.layout.text.temp_right.x /= 2;
        self.layout.text.temp_right.cy /= 2;
        self.layout.text.temp_right.font_px /= 2;
    }

    pub fn hit_test(&self, u: f32, v: f32) -> Option<String> {
        let px = (u * self.layout.texture.width as f32) as i32;
        let py = (v * self.layout.texture.height as f32) as i32;
        for (id, rect) in &self.layout.buttons {
            if rect.enabled
                && px >= rect.x
                && px <= rect.x + rect.w
                && py >= rect.y
                && py <= rect.y + rect.h
            {
                return Some(id.clone());
            }
        }
        None
    }

    pub fn render_rgba(
        &self,
        count: i64,
        temp_l: f64,
        temp_r: f64,
        powered: bool,
        ac_connected: bool,
        active_button: Option<&str>,
    ) -> Vec<u8> {
        let mut img = self.base_rgba.clone();

        // 1. Gambar angka count (center cx=385, cy=346, font_px=60)
        let count_str = format!("{}", count);
        draw_text_glow(
            &mut img,
            &count_str,
            self.layout.text.count.cx,
            self.layout.text.count.cy,
            self.layout.text.count.font_px,
            true,
        );

        // 2. Gambar temp_left (left x=240, cy=978, font_px=41)
        let tl_str = format!("{:.1}", temp_l);
        draw_text_glow(
            &mut img,
            &tl_str,
            self.layout.text.temp_left.x,
            self.layout.text.temp_left.cy,
            self.layout.text.temp_left.font_px,
            false,
        );

        // 3. Gambar temp_right (left x=417, cy=978, font_px=41)
        let tr_str = format!("{:.0}°C", temp_r);
        draw_text_glow(
            &mut img,
            &tr_str,
            self.layout.text.temp_right.x,
            self.layout.text.temp_right.cy,
            self.layout.text.temp_right.font_px,
            false,
        );

        // 4. Highlight tombol ditekan (putih alpha 0.25)
        if let Some(btn_id) = active_button {
            if let Some(r) = self.layout.buttons.get(btn_id) {
                blend_rect(&mut img, r.x, r.y, r.w, r.h, [255, 255, 255, 70]);
            }
        }

        // 5. Overlay gelap bila OFF atau AC dicabut (mati total)
        let w = img.width() as i32;
        let h = img.height() as i32;
        if !ac_connected {
            blend_rect(&mut img, 0, 0, w, h, [0, 0, 0, 248]);
        } else if !powered {
            blend_rect(&mut img, 0, 0, w, h, [0, 0, 0, 224]);
        }

        img.into_raw()
    }
}

fn blend_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, color: [u8; 4]) {
    let iw = img.width() as i32;
    let ih = img.height() as i32;
    let a = color[3] as f32 / 255.0;
    let inv = 1.0 - a;
    for py in y.max(0)..(y + h).min(ih) {
        for px in x.max(0)..(x + w).min(iw) {
            let p = img.get_pixel_mut(px as u32, py as u32);
            p[0] = (p[0] as f32 * inv + color[0] as f32 * a) as u8;
            p[1] = (p[1] as f32 * inv + color[1] as f32 * a) as u8;
            p[2] = (p[2] as f32 * inv + color[2] as f32 * a) as u8;
        }
    }
}

/// Bitmap 5x7 crisp font untuk angka, titik, °, C + cyan glow #5CC8FF
fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch {
        '0' => [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
        '1' => [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
        '2' => [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
        '3' => [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
        '4' => [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
        '5' => [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
        '6' => [0b01110, 0b10000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
        '7' => [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
        '8' => [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
        '9' => [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00001, 0b01110],
        '.' => [0b00000, 0b00000, 0b00000, 0b00000, 0b00000, 0b01100, 0b01100],
        '°' => [0b01100, 0b10010, 0b01100, 0b00000, 0b00000, 0b00000, 0b00000],
        'C' => [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
        _ => [0; 7],
    }
}

fn draw_text_glow(
    img: &mut RgbaImage,
    text: &str,
    x_or_cx: i32,
    cy: i32,
    font_px: i32,
    centered: bool,
) {
    let scale = (font_px / 7).max(2);
    let char_w = 5 * scale;
    let gap = scale;
    let total_w = (text.chars().count() as i32) * (char_w + gap) - gap;
    let start_x = if centered {
        x_or_cx - total_w / 2
    } else {
        x_or_cx
    };
    let start_y = cy - (7 * scale) / 2;

    // Pass 1: Cyan glow (#5CC8FF)
    for (ci, ch) in text.chars().enumerate() {
        let rows = glyph_5x7(ch);
        let gx = start_x + ci as i32 * (char_w + gap);
        for (r, &bits) in rows.iter().enumerate() {
            for c in 0..5 {
                if (bits >> (4 - c)) & 1 == 1 {
                    blend_rect(
                        img,
                        gx + c * scale - 2,
                        start_y + r as i32 * scale - 2,
                        scale + 4,
                        scale + 4,
                        [92, 200, 255, 90],
                    );
                }
            }
        }
    }

    // Pass 2: Crisp White (#FFFFFF)
    for (ci, ch) in text.chars().enumerate() {
        let rows = glyph_5x7(ch);
        let gx = start_x + ci as i32 * (char_w + gap);
        for (r, &bits) in rows.iter().enumerate() {
            for c in 0..5 {
                if (bits >> (4 - c)) & 1 == 1 {
                    blend_rect(
                        img,
                        gx + c * scale,
                        start_y + r as i32 * scale,
                        scale,
                        scale,
                        [255, 255, 255, 255],
                    );
                }
            }
        }
    }
}
