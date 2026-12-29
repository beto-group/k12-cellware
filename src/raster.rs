//! Pure-Rust in-memory SVG vector rasterizer (zero external crates, zero subprocesses).
//! Renders K12 studio SVGs (`rect`, `line`, `circle`, `polygon`, `path`, `text`, `radialGradient`)
//! directly into RGBA8888 framebuffers for stdin piping to `h264_videotoolbox` / `libx264`.

#[derive(Clone, Copy)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self { Self { r, g, b, a } }
}

pub fn parse_hex_color(s: &str) -> Option<Rgba> {
    let t = s.trim();
    if t.eq_ignore_ascii_case("none") || t.is_empty() { return None; }
    if t.eq_ignore_ascii_case("white") { return Some(Rgba::new(255, 255, 255, 255)); }
    if t.eq_ignore_ascii_case("black") { return Some(Rgba::new(0, 0, 0, 255)); }
    let h = t.strip_prefix('#')?;
    let bytes = h.as_bytes();
    let hex_v = |c: u8| -> Option<u8> {
        match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            b'A'..=b'F' => Some(c - b'A' + 10),
            _ => None,
        }
    };
    if bytes.len() == 3 {
        let r = hex_v(bytes[0])? * 17;
        let g = hex_v(bytes[1])? * 17;
        let b = hex_v(bytes[2])? * 17;
        Some(Rgba::new(r, g, b, 255))
    } else if bytes.len() == 6 || bytes.len() == 8 {
        let r = hex_v(bytes[0])? * 16 + hex_v(bytes[1])?;
        let g = hex_v(bytes[2])? * 16 + hex_v(bytes[3])?;
        let b = hex_v(bytes[4])? * 16 + hex_v(bytes[5])?;
        let a = if bytes.len() == 8 { hex_v(bytes[6])? * 16 + hex_v(bytes[7])? } else { 255 };
        Some(Rgba::new(r, g, b, a))
    } else {
        None
    }
}

pub struct Framebuffer {
    pub w: u32,
    pub h: u32,
    pub data: Vec<u8>,
}

impl Framebuffer {
    pub fn new(w: u32, h: u32) -> Self {
        let mut data = vec![0u8; (w as usize) * (h as usize) * 4];
        for px in data.chunks_exact_mut(4) { px[3] = 255; }
        Self { w, h, data }
    }

    #[inline(always)]
    pub fn blend_px(&mut self, x: i32, y: i32, c: Rgba, alpha: f32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || alpha <= 0.002 {
            return;
        }
        let a = (alpha * (c.a as f32 / 255.0)).clamp(0.0, 1.0);
        if a <= 0.002 { return; }
        let idx = ((y as usize) * (self.w as usize) + (x as usize)) * 4;
        let inv = 1.0 - a;
        self.data[idx] = (self.data[idx] as f32 * inv + c.r as f32 * a + 0.5) as u8;
        self.data[idx + 1] = (self.data[idx + 1] as f32 * inv + c.g as f32 * a + 0.5) as u8;
        self.data[idx + 2] = (self.data[idx + 2] as f32 * inv + c.b as f32 * a + 0.5) as u8;
        self.data[idx + 3] = 255;
    }

    pub fn fill_radial_bg(&mut self, cx_pct: f32, cy_pct: f32, r_pct: f32, c0: Rgba, c1: Rgba) {
        let cx = self.w as f32 * cx_pct;
        let cy = self.h as f32 * cy_pct;
        let rad = (self.w.max(self.h) as f32 * r_pct).max(1.0);
        let inv_r = 1.0 / rad;
        let w = self.w as usize;
        for y in 0..self.h as usize {
            let dy = y as f32 - cy;
            let dy2 = dy * dy;
            let row = y * w * 4;
            for x in 0..w {
                let dx = x as f32 - cx;
                let t = ((dx * dx + dy2).sqrt() * inv_r).clamp(0.0, 1.0);
                let it = 1.0 - t;
                let i = row + x * 4;
                self.data[i] = (c0.r as f32 * it + c1.r as f32 * t + 0.5) as u8;
                self.data[i + 1] = (c0.g as f32 * it + c1.g as f32 * t + 0.5) as u8;
                self.data[i + 2] = (c0.b as f32 * it + c1.b as f32 * t + 0.5) as u8;
                self.data[i + 3] = 255;
            }
        }
    }

    pub fn fill_rect(&mut self, x: f32, y: f32, rw: f32, rh: f32, c: Rgba, alpha: f32) {
        if alpha <= 0.002 || rw <= 0.0 || rh <= 0.0 { return; }
        let x0 = (x.floor() as i32).max(0);
        let y0 = (y.floor() as i32).max(0);
        let x1 = ((x + rw).ceil() as i32).min(self.w as i32 - 1);
        let y1 = ((y + rh).ceil() as i32).min(self.h as i32 - 1);
        for py in y0..=y1 {
            for px in x0..=x1 {
                self.blend_px(px, py, c, alpha);
            }
        }
    }

    pub fn draw_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: Rgba, alpha: f32, sw: f32) {
        if alpha <= 0.002 || sw <= 0.0 { return; }
        let half = (sw * 0.5).max(0.45);
        let pad = half + 1.2;
        let min_x = (x0.min(x1) - pad).floor() as i32;
        let max_x = (x0.max(x1) + pad).ceil() as i32;
        let min_y = (y0.min(y1) - pad).floor() as i32;
        let max_y = (y0.max(y1) + pad).ceil() as i32;
        let ix0 = min_x.max(0);
        let ix1 = max_x.min(self.w as i32 - 1);
        let iy0 = min_y.max(0);
        let iy1 = max_y.min(self.h as i32 - 1);
        if ix0 > ix1 || iy0 > iy1 { return; }
        let vx = x1 - x0;
        let vy = y1 - y0;
        let len2 = vx * vx + vy * vy;
        let thin_boost = if sw < 1.0 { sw } else { 1.0 };
        for py in iy0..=iy1 {
            let fy = py as f32 + 0.5 - y0;
            for px in ix0..=ix1 {
                let fx = px as f32 + 0.5 - x0;
                let t = if len2 > 1e-6 { ((fx * vx + fy * vy) / len2).clamp(0.0, 1.0) } else { 0.0 };
                let dx = fx - vx * t;
                let dy = fy - vy * t;
                let d = (dx * dx + dy * dy).sqrt();
                let cov = (half + 0.6 - d).clamp(0.0, 1.0) * thin_boost;
                if cov > 0.005 {
                    self.blend_px(px, py, c, alpha * cov);
                }
            }
        }
    }

    pub fn draw_circle(&mut self, cx: f32, cy: f32, r: f32, fill: Option<(Rgba, f32)>, stroke: Option<(Rgba, f32, f32)>) {
        let sw = stroke.map(|s| s.2).unwrap_or(0.0);
        let outer = r + sw * 0.5 + 1.5;
        let ix0 = ((cx - outer).floor() as i32).max(0);
        let ix1 = ((cx + outer).ceil() as i32).min(self.w as i32 - 1);
        let iy0 = ((cy - outer).floor() as i32).max(0);
        let iy1 = ((cy + outer).ceil() as i32).min(self.h as i32 - 1);
        if ix0 > ix1 || iy0 > iy1 { return; }
        let half_sw = (sw * 0.5).max(0.45);
        for py in iy0..=iy1 {
            let dy = py as f32 + 0.5 - cy;
            let dy2 = dy * dy;
            for px in ix0..=ix1 {
                let dx = px as f32 + 0.5 - cx;
                let d = (dx * dx + dy2).sqrt();
                if let Some((fc, fa)) = fill {
                    let cov = (r + 0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.005 { self.blend_px(px, py, fc, fa * cov); }
                }
                if let Some((sc, sa, _)) = stroke {
                    if sw > 0.0 {
                        let sd = (d - r).abs();
                        let cov = (half_sw + 0.55 - sd).clamp(0.0, 1.0);
                        if cov > 0.005 { self.blend_px(px, py, sc, sa * cov); }
                    }
                }
            }
        }
    }

    pub fn draw_text(&mut self, x: f32, y: f32, size: f32, c: Rgba, alpha: f32, anchor: &str, ls: f32, text: &str) {
        if alpha <= 0.002 || text.is_empty() { return; }
        let chars: Vec<char> = text.chars().collect();
        let mut h = (size * 0.72).max(7.0);
        let mut cw = h * 0.54;
        let mut gap = cw * 0.36 + ls * 0.48;
        let mut total_w = if chars.len() > 1 { (chars.len() as f32 - 1.0) * (cw + gap) + cw } else { cw };
        let max_w = self.w as f32 * 0.88;
        if total_w > max_w && total_w > 1.0 {
            let fit = max_w / total_w;
            h *= fit; cw *= fit; gap *= fit; total_w = max_w;
        }
        let start_x = match anchor {
            "middle" => x - total_w * 0.5,
            "end" => x - total_w,
            _ => x,
        };
        let top_y = y - h;
        let sw = (h * 0.085).clamp(1.0, 4.2);
        for (ci, &ch) in chars.iter().enumerate() {
            let gx = start_x + ci as f32 * (cw + gap);
            for &(x0, y0, x1, y1) in vec_glyph(ch) {
                self.draw_line(gx + x0 * cw, top_y + y0 * h, gx + x1 * cw, top_y + y1 * h, c, alpha, sw);
            }
        }
    }
}

fn vec_glyph(ch: char) -> &'static [(f32, f32, f32, f32)] {
    match ch {
        'A' | 'a' => &[(0.0,1.0, 0.5,0.0), (0.5,0.0, 1.0,1.0), (0.18,0.65, 0.82,0.65)],
        'B' | 'b' => &[(0.0,0.0, 0.0,1.0), (0.0,0.0, 0.72,0.0), (0.72,0.0, 0.92,0.16), (0.92,0.16, 0.92,0.34), (0.92,0.34, 0.72,0.48), (0.0,0.48, 0.75,0.48), (0.75,0.48, 0.96,0.64), (0.96,0.64, 0.96,0.84), (0.96,0.84, 0.75,1.0), (0.75,1.0, 0.0,1.0)],
        'C' | 'c' => &[(0.95,0.18, 0.72,0.0), (0.72,0.0, 0.25,0.0), (0.25,0.0, 0.0,0.22), (0.0,0.22, 0.0,0.78), (0.0,0.78, 0.25,1.0), (0.25,1.0, 0.72,1.0), (0.72,1.0, 0.95,0.82)],
        'D' | 'd' => &[(0.0,0.0, 0.0,1.0), (0.0,0.0, 0.65,0.0), (0.65,0.0, 0.96,0.24), (0.96,0.24, 0.96,0.76), (0.96,0.76, 0.65,1.0), (0.65,1.0, 0.0,1.0)],
        'E' | 'e' => &[(0.92,0.0, 0.0,0.0), (0.0,0.0, 0.0,1.0), (0.0,1.0, 0.94,1.0), (0.0,0.48, 0.76,0.48)],
        'F' | 'f' => &[(0.92,0.0, 0.0,0.0), (0.0,0.0, 0.0,1.0), (0.0,0.48, 0.74,0.48)],
        'G' | 'g' => &[(0.94,0.18, 0.72,0.0), (0.72,0.0, 0.24,0.0), (0.24,0.0, 0.0,0.22), (0.0,0.22, 0.0,0.78), (0.0,0.78, 0.24,1.0), (0.24,1.0, 0.76,1.0), (0.76,1.0, 0.96,0.80), (0.96,0.80, 0.96,0.54), (0.96,0.54, 0.52,0.54)],
        'H' | 'h' => &[(0.0,0.0, 0.0,1.0), (1.0,0.0, 1.0,1.0), (0.0,0.48, 1.0,0.48)],
        'I' | 'i' => &[(0.2,0.0, 0.8,0.0), (0.5,0.0, 0.5,1.0), (0.2,1.0, 0.8,1.0)],
        'J' | 'j' => &[(0.88,0.0, 0.88,0.76), (0.88,0.76, 0.64,1.0), (0.64,1.0, 0.25,1.0), (0.25,1.0, 0.04,0.78)],
        'K' | 'k' => &[(0.0,0.0, 0.0,1.0), (0.95,0.0, 0.0,0.55), (0.22,0.42, 0.98,1.0)],
        'L' | 'l' => &[(0.0,0.0, 0.0,1.0), (0.0,1.0, 0.92,1.0)],
        'M' | 'm' => &[(0.0,1.0, 0.0,0.0), (0.0,0.0, 0.5,0.58), (0.5,0.58, 1.0,0.0), (1.0,0.0, 1.0,1.0)],
        'N' | 'n' => &[(0.0,1.0, 0.0,0.0), (0.0,0.0, 1.0,1.0), (1.0,1.0, 1.0,0.0)],
        'O' | 'o' => &[(0.26,0.0, 0.74,0.0), (0.74,0.0, 0.98,0.24), (0.98,0.24, 0.98,0.76), (0.98,0.76, 0.74,1.0), (0.74,1.0, 0.26,1.0), (0.26,1.0, 0.02,0.76), (0.02,0.76, 0.02,0.24), (0.02,0.24, 0.26,0.0)],
        'P' | 'p' => &[(0.0,0.0, 0.0,1.0), (0.0,0.0, 0.72,0.0), (0.72,0.0, 0.94,0.16), (0.94,0.16, 0.94,0.38), (0.94,0.38, 0.72,0.54), (0.72,0.54, 0.0,0.54)],
        'Q' | 'q' => &[(0.26,0.0, 0.74,0.0), (0.74,0.0, 0.98,0.24), (0.98,0.24, 0.98,0.76), (0.98,0.76, 0.74,1.0), (0.74,1.0, 0.26,1.0), (0.26,1.0, 0.02,0.76), (0.02,0.76, 0.02,0.24), (0.02,0.24, 0.26,0.0), (0.62,0.68, 1.0,1.02)],
        'R' | 'r' => &[(0.0,0.0, 0.0,1.0), (0.0,0.0, 0.72,0.0), (0.72,0.0, 0.94,0.16), (0.94,0.16, 0.94,0.36), (0.94,0.36, 0.72,0.52), (0.72,0.52, 0.0,0.52), (0.56,0.52, 0.96,1.0)],
        'S' | 's' => &[(0.92,0.16, 0.72,0.0), (0.72,0.0, 0.24,0.0), (0.24,0.0, 0.04,0.18), (0.04,0.18, 0.04,0.34), (0.04,0.34, 0.94,0.62), (0.94,0.62, 0.94,0.82), (0.94,0.82, 0.72,1.0), (0.72,1.0, 0.24,1.0), (0.24,1.0, 0.04,0.84)],
        'T' | 't' => &[(0.0,0.0, 1.0,0.0), (0.5,0.0, 0.5,1.0)],
        'U' | 'u' => &[(0.04,0.0, 0.04,0.78), (0.04,0.78, 0.26,1.0), (0.26,1.0, 0.74,1.0), (0.74,1.0, 0.96,0.78), (0.96,0.78, 0.96,0.0)],
        'V' | 'v' => &[(0.0,0.0, 0.5,1.0), (0.5,1.0, 1.0,0.0)],
        'W' | 'w' => &[(0.0,0.0, 0.22,1.0), (0.22,1.0, 0.5,0.42), (0.5,0.42, 0.78,1.0), (0.78,1.0, 1.0,0.0)],
        'X' | 'x' => &[(0.0,0.0, 1.0,1.0), (1.0,0.0, 0.0,1.0)],
        'Y' | 'y' => &[(0.0,0.0, 0.5,0.52), (1.0,0.0, 0.5,0.52), (0.5,0.52, 0.5,1.0)],
        'Z' | 'z' => &[(0.0,0.0, 1.0,0.0), (1.0,0.0, 0.0,1.0), (0.0,1.0, 1.0,1.0)],
        '0' => &[(0.26,0.0, 0.74,0.0), (0.74,0.0, 0.96,0.24), (0.96,0.24, 0.96,0.76), (0.96,0.76, 0.74,1.0), (0.74,1.0, 0.26,1.0), (0.26,1.0, 0.04,0.76), (0.04,0.76, 0.04,0.24), (0.04,0.24, 0.26,0.0), (0.14,0.82, 0.86,0.18)],
        '1' => &[(0.24,0.18, 0.54,0.0), (0.54,0.0, 0.54,1.0), (0.22,1.0, 0.86,1.0)],
        '2' => &[(0.06,0.20, 0.28,0.0), (0.28,0.0, 0.74,0.0), (0.74,0.0, 0.94,0.18), (0.94,0.18, 0.94,0.38), (0.94,0.38, 0.04,1.0), (0.04,1.0, 0.96,1.0)],
        '3' => &[(0.06,0.14, 0.28,0.0), (0.28,0.0, 0.74,0.0), (0.74,0.0, 0.94,0.18), (0.94,0.18, 0.94,0.36), (0.94,0.36, 0.70,0.48), (0.40,0.48, 0.70,0.48), (0.70,0.48, 0.96,0.64), (0.96,0.64, 0.96,0.84), (0.96,0.84, 0.74,1.0), (0.74,1.0, 0.26,1.0), (0.26,1.0, 0.04,0.84)],
        '4' => &[(0.74,1.0, 0.74,0.0), (0.74,0.0, 0.04,0.68), (0.04,0.68, 0.96,0.68)],
        '5' => &[(0.92,0.0, 0.10,0.0), (0.10,0.0, 0.06,0.44), (0.06,0.44, 0.74,0.44), (0.74,0.44, 0.96,0.60), (0.96,0.60, 0.96,0.84), (0.96,0.84, 0.74,1.0), (0.74,1.0, 0.24,1.0), (0.24,1.0, 0.04,0.84)],
        '6' => &[(0.88,0.12, 0.68,0.0), (0.68,0.0, 0.28,0.0), (0.28,0.0, 0.04,0.24), (0.04,0.24, 0.04,0.78), (0.04,0.78, 0.26,1.0), (0.26,1.0, 0.74,1.0), (0.74,1.0, 0.96,0.80), (0.96,0.80, 0.96,0.60), (0.96,0.60, 0.74,0.46), (0.74,0.46, 0.04,0.46)],
        '7' => &[(0.04,0.0, 0.96,0.0), (0.96,0.0, 0.34,1.0)],
        '8' => &[(0.26,0.0, 0.74,0.0), (0.74,0.0, 0.92,0.18), (0.92,0.18, 0.74,0.46), (0.74,0.46, 0.26,0.46), (0.26,0.46, 0.08,0.18), (0.08,0.18, 0.26,0.0), (0.26,0.46, 0.04,0.66), (0.04,0.66, 0.04,0.84), (0.04,0.84, 0.26,1.0), (0.26,1.0, 0.74,1.0), (0.74,1.0, 0.96,0.84), (0.96,0.84, 0.96,0.66), (0.96,0.66, 0.74,0.46)],
        '9' => &[(0.96,0.52, 0.26,0.52), (0.26,0.52, 0.04,0.36), (0.04,0.36, 0.04,0.18), (0.04,0.18, 0.26,0.0), (0.26,0.0, 0.74,0.0), (0.74,0.0, 0.96,0.22), (0.96,0.22, 0.96,0.78), (0.96,0.78, 0.72,1.0), (0.72,1.0, 0.24,1.0), (0.24,1.0, 0.08,0.86)],
        '.' => &[(0.45,0.88, 0.55,0.98)],
        ',' => &[(0.52,0.86, 0.34,1.08)],
        ':' => &[(0.45,0.30, 0.55,0.40), (0.45,0.78, 0.55,0.88)],
        '-' => &[(0.15,0.50, 0.85,0.50)],
        '+' => &[(0.15,0.50, 0.85,0.50), (0.50,0.22, 0.50,0.78)],
        '·' => &[(0.44,0.46, 0.56,0.54)],
        '×' => &[(0.16,0.26, 0.84,0.74), (0.84,0.26, 0.16,0.74)],
        '≤' => &[(0.84,0.16, 0.16,0.42), (0.16,0.42, 0.84,0.68), (0.16,0.88, 0.84,0.88)],
        '/' => &[(0.12,1.0, 0.88,0.0)],
        '(' => &[(0.72,0.0, 0.34,0.30), (0.34,0.30, 0.34,0.70), (0.34,0.70, 0.72,1.0)],
        ')' => &[(0.28,0.0, 0.66,0.30), (0.66,0.30, 0.66,0.70), (0.66,0.70, 0.28,1.0)],
        '<' => &[(0.84,0.20, 0.16,0.50), (0.16,0.50, 0.84,0.80)],
        '>' => &[(0.16,0.20, 0.84,0.50), (0.84,0.50, 0.16,0.80)],
        '&' => &[(0.88,0.88, 0.16,0.28), (0.16,0.28, 0.36,0.06), (0.36,0.06, 0.68,0.22), (0.68,0.22, 0.12,0.72), (0.12,0.72, 0.36,0.96), (0.36,0.96, 0.92,0.48)],
        '"' => &[(0.30,0.05, 0.30,0.32), (0.70,0.05, 0.70,0.32)],
        '\'' => &[(0.50,0.05, 0.50,0.32)],
        _ => &[],
    }
}

fn attr<'a>(tag: &'a str, key: &str) -> Option<&'a str> {
    let pat = format!("{key}=\"");
    let mut pos = 0usize;
    while let Some(i) = tag[pos..].find(&pat) {
        let abs = pos + i;
        if abs == 0 || tag.as_bytes()[abs - 1].is_ascii_whitespace() {
            let vstart = abs + pat.len();
            if let Some(ve) = tag[vstart..].find('"') {
                return Some(&tag[vstart..vstart + ve]);
            }
        }
        pos = abs + pat.len();
    }
    None
}

fn attr_f32(tag: &str, key: &str, def: f32) -> f32 {
    attr(tag, key).and_then(|s| s.trim_end_matches('%').parse::<f32>().ok()).unwrap_or(def)
}

fn decode_xml_text(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#160;", " ")
        .replace("&amp;", "&")
}

fn draw_poly(fb: &mut Framebuffer, pts_str: &str, close: bool, c: Rgba, op: f32, sw: f32) {
    let mut pts: Vec<(f32, f32)> = Vec::new();
    for tok in pts_str.split_whitespace() {
        let mut it = tok.split(',');
        if let (Some(xs), Some(ys)) = (it.next(), it.next()) {
            if let (Ok(x), Ok(y)) = (xs.parse::<f32>(), ys.parse::<f32>()) {
                pts.push((x, y));
            }
        }
    }
    if pts.len() < 2 { return; }
    for i in 0..pts.len() - 1 {
        fb.draw_line(pts[i].0, pts[i].1, pts[i + 1].0, pts[i + 1].1, c, op, sw);
    }
    if close && pts.len() > 2 {
        let last = pts[pts.len() - 1];
        fb.draw_line(last.0, last.1, pts[0].0, pts[0].1, c, op, sw);
    }
}

fn draw_path_d(fb: &mut Framebuffer, d: &str, c: Rgba, op: f32, sw: f32) {
    let norm = d.replace(',', " ");
    let toks: Vec<&str> = norm.split_whitespace().collect();
    let mut i = 0usize;
    let (mut cx, mut cy) = (0.0f32, 0.0f32);
    let (mut sx, mut sy) = (0.0f32, 0.0f32);
    let f_at = |idx: usize| -> f32 { toks.get(idx).and_then(|s| s.parse().ok()).unwrap_or(0.0) };
    while i < toks.len() {
        match toks[i] {
            "M" => { cx = f_at(i + 1); cy = f_at(i + 2); sx = cx; sy = cy; i += 3; }
            "L" => {
                let nx = f_at(i + 1); let ny = f_at(i + 2);
                fb.draw_line(cx, cy, nx, ny, c, op, sw);
                cx = nx; cy = ny; i += 3;
            }
            "Q" => {
                let qx = f_at(i + 1); let qy = f_at(i + 2);
                let nx = f_at(i + 3); let ny = f_at(i + 4);
                let (mut px, mut py) = (cx, cy);
                for st in 1..=12 {
                    let t = st as f32 / 12.0; let it = 1.0 - t;
                    let x = it * it * cx + 2.0 * it * t * qx + t * t * nx;
                    let y = it * it * cy + 2.0 * it * t * qy + t * t * ny;
                    fb.draw_line(px, py, x, y, c, op, sw);
                    px = x; py = y;
                }
                cx = nx; cy = ny; i += 5;
            }
            "C" => {
                let c1x = f_at(i + 1); let c1y = f_at(i + 2);
                let c2x = f_at(i + 3); let c2y = f_at(i + 4);
                let nx = f_at(i + 5); let ny = f_at(i + 6);
                let (mut px, mut py) = (cx, cy);
                for st in 1..=16 {
                    let t = st as f32 / 16.0; let it = 1.0 - t;
                    let x = it*it*it*cx + 3.0*it*it*t*c1x + 3.0*it*t*t*c2x + t*t*t*nx;
                    let y = it*it*it*cy + 3.0*it*it*t*c1y + 3.0*it*t*t*c2y + t*t*t*ny;
                    fb.draw_line(px, py, x, y, c, op, sw);
                    px = x; py = y;
                }
                cx = nx; cy = ny; i += 7;
            }
            "Z" | "z" => { fb.draw_line(cx, cy, sx, sy, c, op, sw); cx = sx; cy = sy; i += 1; }
            _ => { i += 1; }
        }
    }
}

pub fn render_svg_to_rgba(svg: &str, w: u32, h: u32) -> Result<Vec<u8>, String> {
    let mut fb = Framebuffer::new(w, h);
    let mut op_stack: Vec<f32> = vec![1.0];
    let mut grad_c0 = Rgba::new(9, 9, 11, 255);
    let mut grad_c1 = Rgba::new(0, 0, 0, 255);
    let mut grad_cx = 0.5f32;
    let mut grad_cy = 0.42f32;
    let mut grad_r = 0.72f32;

    let mut pos = 0usize;
    let bytes = svg.as_bytes();
    while pos < bytes.len() {
        let Some(lt) = svg[pos..].find('<') else { break; };
        pos += lt;
        let Some(gt) = svg[pos..].find('>') else { break; };
        let tag = &svg[pos + 1..pos + gt];
        let tag_end = pos + gt + 1;
        pos = tag_end;

        let cur_op = *op_stack.last().unwrap_or(&1.0);
        if tag.starts_with("/g") {
            if op_stack.len() > 1 { op_stack.pop(); }
        } else if tag.starts_with("g ") || tag == "g" {
            let gop = attr_f32(tag, "opacity", 1.0);
            op_stack.push(cur_op * gop);
        } else if tag.starts_with("radialGradient") {
            grad_cx = attr_f32(tag, "cx", 50.0) * 0.01;
            grad_cy = attr_f32(tag, "cy", 42.0) * 0.01;
            grad_r = attr_f32(tag, "r", 72.0) * 0.01;
        } else if tag.starts_with("stop ") {
            if let Some(col) = attr(tag, "stop-color").and_then(parse_hex_color) {
                let off = attr_f32(tag, "offset", 0.0);
                if off < 50.0 { grad_c0 = col; } else { grad_c1 = col; }
            }
        } else if tag.starts_with("rect ") {
            let fl_s = attr(tag, "fill").unwrap_or("none");
            let rw = attr_f32(tag, "width", 0.0);
            let rh = attr_f32(tag, "height", 0.0);
            if fl_s == "url(#bg)" {
                fb.fill_radial_bg(grad_cx, grad_cy, grad_r, grad_c0, grad_c1);
            } else if let Some(fc) = parse_hex_color(fl_s) {
                let rx = attr_f32(tag, "x", 0.0);
                let ry = attr_f32(tag, "y", 0.0);
                let fo = attr_f32(tag, "fill-opacity", 1.0) * attr_f32(tag, "opacity", 1.0) * cur_op;
                fb.fill_rect(rx, ry, rw, rh, fc, fo);
            }
        } else if tag.starts_with("line ") {
            if let Some(sc) = attr(tag, "stroke").and_then(parse_hex_color) {
                let x1 = attr_f32(tag, "x1", 0.0);
                let y1 = attr_f32(tag, "y1", 0.0);
                let x2 = attr_f32(tag, "x2", 0.0);
                let y2 = attr_f32(tag, "y2", 0.0);
                let so = attr_f32(tag, "stroke-opacity", 1.0) * attr_f32(tag, "opacity", 1.0) * cur_op;
                let sw = attr_f32(tag, "stroke-width", 1.0);
                fb.draw_line(x1, y1, x2, y2, sc, so, sw);
            }
        } else if tag.starts_with("circle ") {
            let cx = attr_f32(tag, "cx", 0.0);
            let cy = attr_f32(tag, "cy", 0.0);
            let r = attr_f32(tag, "r", 0.0);
            let op = attr_f32(tag, "opacity", 1.0) * cur_op;
            let fill = attr(tag, "fill").and_then(parse_hex_color).map(|c| (c, attr_f32(tag, "fill-opacity", 1.0) * op));
            let sw = attr_f32(tag, "stroke-width", 1.0);
            let stroke = attr(tag, "stroke").and_then(parse_hex_color).map(|c| (c, attr_f32(tag, "stroke-opacity", 1.0) * op, sw));
            fb.draw_circle(cx, cy, r, fill, stroke);
        } else if tag.starts_with("polygon ") {
            if let Some(sc) = attr(tag, "stroke").and_then(parse_hex_color) {
                if let Some(pts) = attr(tag, "points") {
                    let so = attr_f32(tag, "stroke-opacity", 1.0) * attr_f32(tag, "opacity", 1.0) * cur_op;
                    let sw = attr_f32(tag, "stroke-width", 1.0);
                    draw_poly(&mut fb, pts, true, sc, so, sw);
                }
            }
        } else if tag.starts_with("path ") {
            if let Some(sc) = attr(tag, "stroke").and_then(parse_hex_color) {
                if let Some(d) = attr(tag, "d") {
                    let so = attr_f32(tag, "stroke-opacity", 1.0) * attr_f32(tag, "opacity", 1.0) * cur_op;
                    let sw = attr_f32(tag, "stroke-width", 1.0);
                    draw_path_d(&mut fb, d, sc, so, sw);
                }
            }
        } else if tag.starts_with("text ") && !tag.ends_with('/') {
            if let Some(end_t) = svg[pos..].find("</text>") {
                let inner = &svg[pos..pos + end_t];
                pos += end_t + 7;
                if let Some(fc) = attr(tag, "fill").and_then(parse_hex_color) {
                    let tx = attr_f32(tag, "x", 0.0);
                    let ty = attr_f32(tag, "y", 0.0);
                    let fs = attr_f32(tag, "font-size", 16.0);
                    let anc = attr(tag, "text-anchor").unwrap_or("start");
                    let ls = attr_f32(tag, "letter-spacing", 0.0);
                    let op = attr_f32(tag, "opacity", 1.0) * attr_f32(tag, "fill-opacity", 1.0) * cur_op;
                    let clean = strip_tags(inner);
                    let dec = decode_xml_text(&clean);
                    fb.draw_text(tx, ty, fs, fc, op, anc, ls, &dec);
                }
            }
        }
    }
    Ok(fb.data)
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        if ch == '<' { in_tag = true; }
        else if ch == '>' { in_tag = false; }
        else if !in_tag { out.push(ch); }
    }
    out
}
