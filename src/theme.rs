use crate::models::{CustomThemeColors, ThemeMode, ThemePreset};
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Rounding, Stroke};

pub struct Palette {
    pub bg: Color32,
    pub sidebar_bg: Color32,
    pub surface: Color32,
    pub surface_solid: Color32,
    pub surface_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub highlight: Color32,
    pub tag_text: Color32,
    pub input_bg: Color32,
}

impl Palette {
    pub fn build(
        preset: ThemePreset,
        mode: ThemeMode,
        custom: &CustomThemeColors,
        has_bg: bool,
    ) -> Self {
        let (bg, sidebar, surf, hover, border, text, muted, accent, highlight, input) =
            match (preset, mode) {
                (ThemePreset::ObsidianCharcoal, ThemeMode::Dark) => (
                    Color32::from_rgb(22, 23, 26),
                    Color32::from_rgb(28, 30, 34),
                    Color32::from_rgb(34, 36, 42),
                    Color32::from_rgb(44, 47, 54),
                    Color32::from_rgb(56, 60, 69),
                    Color32::from_rgb(236, 238, 241),
                    Color32::from_rgb(146, 152, 163),
                    Color32::from_rgb(0, 120, 212),
                    Color32::from_rgb(34, 211, 238),
                    Color32::from_rgb(24, 26, 30),
                ),
                (ThemePreset::ObsidianCharcoal, ThemeMode::Light) => (
                    Color32::from_rgb(245, 246, 248),
                    Color32::from_rgb(238, 240, 244),
                    Color32::from_rgb(255, 255, 255),
                    Color32::from_rgb(241, 243, 246),
                    Color32::from_rgb(210, 215, 223),
                    Color32::from_rgb(28, 31, 36),
                    Color32::from_rgb(100, 108, 120),
                    Color32::from_rgb(0, 120, 212),
                    Color32::from_rgb(6, 152, 178),
                    Color32::from_rgb(248, 249, 251),
                ),
                (ThemePreset::FluentSlate, ThemeMode::Dark) => (
                    Color32::from_rgb(25, 29, 36),
                    Color32::from_rgb(32, 37, 46),
                    Color32::from_rgb(39, 45, 56),
                    Color32::from_rgb(49, 56, 69),
                    Color32::from_rgb(64, 73, 89),
                    Color32::from_rgb(240, 244, 248),
                    Color32::from_rgb(154, 166, 184),
                    Color32::from_rgb(56, 148, 235),
                    Color32::from_rgb(96, 205, 255),
                    Color32::from_rgb(28, 33, 41),
                ),
                (ThemePreset::FluentSlate, ThemeMode::Light) => (
                    Color32::from_rgb(240, 244, 249),
                    Color32::from_rgb(231, 237, 245),
                    Color32::from_rgb(255, 255, 255),
                    Color32::from_rgb(236, 241, 248),
                    Color32::from_rgb(200, 210, 224),
                    Color32::from_rgb(24, 32, 44),
                    Color32::from_rgb(96, 110, 128),
                    Color32::from_rgb(0, 103, 192),
                    Color32::from_rgb(14, 140, 180),
                    Color32::from_rgb(245, 248, 252),
                ),
                (ThemePreset::NordMist, ThemeMode::Dark) => (
                    Color32::from_rgb(36, 41, 51),
                    Color32::from_rgb(43, 49, 61),
                    Color32::from_rgb(52, 59, 73),
                    Color32::from_rgb(62, 70, 86),
                    Color32::from_rgb(76, 86, 106),
                    Color32::from_rgb(236, 239, 244),
                    Color32::from_rgb(168, 178, 194),
                    Color32::from_rgb(94, 129, 172),
                    Color32::from_rgb(136, 192, 208),
                    Color32::from_rgb(41, 46, 57),
                ),
                (ThemePreset::NordMist, ThemeMode::Light) => (
                    Color32::from_rgb(236, 239, 244),
                    Color32::from_rgb(229, 233, 240),
                    Color32::from_rgb(250, 251, 253),
                    Color32::from_rgb(224, 230, 238),
                    Color32::from_rgb(200, 208, 220),
                    Color32::from_rgb(46, 52, 64),
                    Color32::from_rgb(94, 104, 122),
                    Color32::from_rgb(94, 129, 172),
                    Color32::from_rgb(76, 150, 172),
                    Color32::from_rgb(244, 246, 249),
                ),
                (ThemePreset::Custom, _) => {
                    let bg = Color32::from_rgb(custom.bg[0], custom.bg[1], custom.bg[2]);
                    let surf =
                        Color32::from_rgb(custom.surface[0], custom.surface[1], custom.surface[2]);
                    let acc =
                        Color32::from_rgb(custom.accent[0], custom.accent[1], custom.accent[2]);
                    let hi = Color32::from_rgb(
                        custom.highlight[0],
                        custom.highlight[1],
                        custom.highlight[2],
                    );
                    let txt = Color32::from_rgb(custom.text[0], custom.text[1], custom.text[2]);
                    let muted = Color32::from_rgba_unmultiplied(txt.r(), txt.g(), txt.b(), 165);
                    let border = Color32::from_rgba_unmultiplied(txt.r(), txt.g(), txt.b(), 55);
                    let hover = Color32::from_rgba_unmultiplied(
                        surf.r().saturating_add(12),
                        surf.g().saturating_add(12),
                        surf.b().saturating_add(12),
                        245,
                    );
                    (bg, surf, surf, hover, border, txt, muted, acc, hi, bg)
                }
            };

        let surface = if has_bg {
            Color32::from_rgba_unmultiplied(surf.r(), surf.g(), surf.b(), 224)
        } else {
            surf
        };
        let sidebar_bg = if has_bg {
            Color32::from_rgba_unmultiplied(sidebar.r(), sidebar.g(), sidebar.b(), 234)
        } else {
            sidebar
        };

        Self {
            bg,
            sidebar_bg,
            surface,
            surface_solid: surf,
            surface_hover: hover,
            border,
            text,
            text_muted: muted,
            accent,
            highlight,
            tag_text: highlight,
            input_bg: input,
        }
    }
}

pub fn compute_cover_uv(img_aspect: f32, target_aspect: f32, align_x: f32, align_y: f32) -> Rect {
    if img_aspect <= 0.0 || target_aspect <= 0.0 {
        return Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
    }
    if img_aspect > target_aspect {
        let uv_w = (target_aspect / img_aspect).clamp(0.01, 1.0);
        let u_min = (align_x - uv_w * 0.5).clamp(0.0, 1.0 - uv_w);
        Rect::from_min_max(Pos2::new(u_min, 0.0), Pos2::new(u_min + uv_w, 1.0))
    } else {
        let uv_h = (img_aspect / target_aspect).clamp(0.01, 1.0);
        let v_min = (align_y - uv_h * 0.5).clamp(0.0, 1.0 - uv_h);
        Rect::from_min_max(Pos2::new(0.0, v_min), Pos2::new(1.0, v_min + uv_h))
    }
}

pub fn draw_brand_logo(painter: &Painter, rect: Rect, primary: Color32, accent: Color32) {
    let w = rect.width();
    let h = rect.height();
    let p = |nx: f32, ny: f32| Pos2::new(rect.left() + nx * w, rect.top() + ny * h);

    painter.rect_filled(Rect::from_min_max(p(0.0, 0.0), p(0.72, 0.12)), Rounding::ZERO, primary);
    painter.rect_filled(Rect::from_min_max(p(0.18, 0.12), p(0.30, 0.46)), Rounding::ZERO, primary);
    painter.rect_filled(Rect::from_min_max(p(0.48, 0.0), p(0.60, 0.90)), Rounding::ZERO, primary);

    let upper_b = [
        p(0.70, 0.06),
        p(0.86, 0.10),
        p(0.92, 0.26),
        p(0.86, 0.42),
        p(0.70, 0.48),
        p(0.48, 0.48),
    ];
    painter.add(egui::Shape::line(
        upper_b.to_vec(),
        Stroke::new((w * 0.12).max(1.5), primary),
    ));

    let lower_b = [
        p(0.58, 0.48),
        p(0.76, 0.48),
        p(0.93, 0.56),
        p(0.96, 0.72),
        p(0.91, 0.88),
        p(0.72, 0.94),
        p(0.66, 0.94),
    ];
    painter.add(egui::Shape::line(
        lower_b.to_vec(),
        Stroke::new((w * 0.12).max(1.5), primary),
    ));

    let lower_c = [
        p(0.48, 0.48),
        p(0.24, 0.48),
        p(0.09, 0.56),
        p(0.06, 0.72),
        p(0.10, 0.88),
        p(0.26, 0.94),
        p(0.68, 0.94),
    ];
    painter.add(egui::Shape::line(
        lower_c.to_vec(),
        Stroke::new((w * 0.12).max(1.5), accent),
    ));
}

pub fn generate_window_icon() -> egui::IconData {
    let sz = 32usize;
    let mut rgba = vec![0u8; sz * sz * 4];
    let set_px = |buf: &mut [u8], x: usize, y: usize, r: u8, g: u8, b: u8| {
        if x < sz && y < sz {
            let i = (y * sz + x) * 4;
            buf[i] = r;
            buf[i + 1] = g;
            buf[i + 2] = b;
            buf[i + 3] = 255;
        }
    };

    for y in 0..sz {
        for x in 0..sz {
            let nx = x as f32 / sz as f32;
            let ny = y as f32 / sz as f32;
            set_px(&mut rgba, x, y, 24, 26, 30);

            let mx = (nx - 0.14) / 0.72;
            let my = (ny - 0.14) / 0.72;
            if (0.0..=1.0).contains(&mx) && (0.0..=1.0).contains(&my) {
                let in_t_top = my < 0.14 && mx < 0.74;
                let in_t_stem = (0.18..=0.31).contains(&mx) && my < 0.48;
                let in_b_spine = (0.48..=0.61).contains(&mx) && my < 0.92;
                let in_mid_bar = (0.44..=0.56).contains(&my) && (0.22..=0.78).contains(&mx);
                let in_b_right_up = (0.76..=0.90).contains(&mx) && (0.08..=0.48).contains(&my);
                let in_b_right_dn = (0.82..=0.96).contains(&mx) && (0.50..=0.92).contains(&my);
                let in_c_left = (0.04..=0.18).contains(&mx) && (0.50..=0.92).contains(&my);
                let in_bot = my > 0.86 && (0.14..=0.86).contains(&mx);

                if in_c_left || (in_bot && mx < 0.66) {
                    set_px(&mut rgba, x, y, 34, 211, 238);
                } else if in_t_top
                    || in_t_stem
                    || in_b_spine
                    || in_mid_bar
                    || in_b_right_up
                    || in_b_right_dn
                    || in_bot
                {
                    set_px(&mut rgba, x, y, 238, 240, 244);
                }
            }
        }
    }
    egui::IconData {
        rgba,
        width: sz as u32,
        height: sz as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cover_uv_no_stretch() {
        let uv = compute_cover_uv(16.0 / 9.0, 9.0 / 16.0, 0.5, 0.5);
        assert!(uv.width() < 0.4);
        assert!((uv.height() - 1.0).abs() < 1e-5);
    }
}

