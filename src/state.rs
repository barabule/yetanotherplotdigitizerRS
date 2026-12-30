use std::path::PathBuf;

use crate::curves::{CurveData, CurveType, ScaleType, Vec2, overlap_x_bounds};
use crate::export::ExportFormat;

pub fn default_scale_markers(w: usize, h: usize) -> [Vec2; 4] {
    let wf = w as f64;
    let hf = h as f64;
    [
        Vec2::new(0.1 * wf, 0.9 * hf), // X1 (left)
        Vec2::new(0.9 * wf, 0.9 * hf), // X2 (right)
        Vec2::new(0.5 * wf, 0.9 * hf), // Y1 (bottom, y_min)
        Vec2::new(0.5 * wf, 0.1 * hf), // Y2 (top, y_max)
    ]
}

/// Estimate the dominant background color of an RGBA8 image using a strided 5-bit/channel RGB histogram.
pub fn detect_dominant_bg(rgba: &[u8], w: usize, h: usize) -> [f32; 3] {
    if w == 0 || h == 0 || rgba.len() < w * h * 4 {
        return [0.12, 0.12, 0.14];
    }
    let sy = (h / 128).max(1);
    let sx = (w / 128).max(1);
    let mut counts = vec![0u32; 32768];
    let mut best_bin = 0usize;
    let mut best_count = 0u32;

    let mut y = 0usize;
    while y < h {
        let mut x = 0usize;
        while x < w {
            let idx = (y * w + x) * 4;
            let r5 = (rgba[idx] >> 3) as usize;
            let g5 = (rgba[idx + 1] >> 3) as usize;
            let b5 = (rgba[idx + 2] >> 3) as usize;
            let bin = (r5 << 10) | (g5 << 5) | b5;
            let cnt = counts[bin] + 1;
            counts[bin] = cnt;
            if cnt > best_count {
                best_count = cnt;
                best_bin = bin;
            }
            x += sx;
        }
        y += sy;
    }

    let r = ((best_bin >> 10) & 0x1f) as f32 / 31.0;
    let g = ((best_bin >> 5) & 0x1f) as f32 / 31.0;
    let b = (best_bin & 0x1f) as f32 / 31.0;
    [r, g, b]
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn rgb_to_lab(rgb: [f32; 3]) -> [f32; 3] {
    let r = srgb_to_linear(rgb[0]);
    let g = srgb_to_linear(rgb[1]);
    let b = srgb_to_linear(rgb[2]);

    let x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047;
    let y = (0.2126729 * r + 0.7151522 * g + 0.0721750 * b) / 1.00000;
    let z = (0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883;

    let f = |t: f32| -> f32 {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    };
    let fx = f(x);
    let fy = f(y);
    let fz = f(z);

    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

pub fn lab_distance(a: [f32; 3], b: [f32; 3]) -> f32 {
    let dl = a[0] - b[0];
    let da = a[1] - b[1];
    let db = a[2] - b[2];
    (dl * dl + da * da + db * db).sqrt()
}

fn distinguishable_colors(n: usize, seed_bg: [f32; 3]) -> Vec<[f32; 3]> {
    let mut candidates = Vec::with_capacity(11 * 11 * 11);
    let steps = 10;
    for r in 0..=steps {
        for g in 0..=steps {
            for b in 0..=steps {
                let rgb = [
                    r as f32 / steps as f32,
                    g as f32 / steps as f32,
                    b as f32 / steps as f32,
                ];
                candidates.push((rgb, rgb_to_lab(rgb)));
            }
        }
    }

    let mut chosen_labs = vec![rgb_to_lab(seed_bg)];
    let mut out = Vec::with_capacity(n);

    for _ in 0..n {
        let mut best_rgb = [1.0, 0.0, 0.0];
        let mut best_lab = chosen_labs[0];
        let mut best_min_d = -1.0f32;

        for &(rgb, lab) in &candidates {
            let mut min_d = f32::INFINITY;
            for &c_lab in &chosen_labs {
                let d = lab_distance(lab, c_lab);
                if d < min_d {
                    min_d = d;
                }
            }
            if min_d > best_min_d {
                best_min_d = min_d;
                best_rgb = rgb;
                best_lab = lab;
            }
        }

        chosen_labs.push(best_lab);
        out.push(best_rgb);
    }

    out
}

/// Generate two `n`-color palettes perceptually distinguishable against `bg` and `1 - bg`.
pub fn make_bg_palettes(bg: [f32; 3], n: usize) -> (Vec<[f32; 3]>, Vec<[f32; 3]>) {
    let inv_bg = [1.0 - bg[0], 1.0 - bg[1], 1.0 - bg[2]];
    (
        distinguishable_colors(n, bg),
        distinguishable_colors(n, inv_bg),
    )
}

fn stick_axis(
    prev_v: f64,
    cur_v: f64,
    lines: &[f64; 4],
    stick_flags: &[bool; 4],
    idx_range: std::ops::Range<usize>,
    stuck_id: Option<usize>,
    unstick_thresh: f64,
) -> (f64, Option<usize>) {
    if let Some(id) = stuck_id {
        if !stick_flags[id] {
            return (cur_v, None);
        }
        let line_v = lines[id];
        if (cur_v - line_v).abs() > unstick_thresh {
            return (cur_v, None);
        }
        return (line_v, Some(id));
    }

    for i in idx_range {
        if !stick_flags[i] {
            continue;
        }
        let line_v = lines[i];
        if (prev_v - line_v) * (cur_v - line_v) <= 0.0 && (cur_v - line_v).abs() <= unstick_thresh {
            return (line_v, Some(i));
        }
    }
    (cur_v, None)
}

pub fn apply_scale_stick(
    prev_pos: Vec2,
    cur_pos: Vec2,
    scale_rect: &[Vec2; 4],
    scale_stick: &[bool; 4],
    stuck_x: Option<usize>,
    stuck_y: Option<usize>,
    unstick_thresh: f64,
) -> (Vec2, Option<usize>, Option<usize>) {
    let x_lines = [scale_rect[0].x, scale_rect[1].x, 0.0, 0.0];
    let y_lines = [0.0, 0.0, scale_rect[2].y, scale_rect[3].y];
    let (nx, new_sx) = stick_axis(
        prev_pos.x,
        cur_pos.x,
        &x_lines,
        scale_stick,
        0..2,
        stuck_x,
        unstick_thresh,
    );
    let (ny, new_sy) = stick_axis(
        prev_pos.y,
        cur_pos.y,
        &y_lines,
        scale_stick,
        2..4,
        stuck_y,
        unstick_thresh,
    );
    (Vec2::new(nx, ny), new_sx, new_sy)
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub cmap: Vec<[f32; 3]>,
    pub palette_normal: Vec<[f32; 3]>,
    pub palette_inverted: Vec<[f32; 3]>,
    pub img_rgba: Vec<u8>,
    pub img_w: usize,
    pub img_h: usize,
    pub bg_color: [f32; 3],
    pub invert_bg: bool,
    pub scale_rect: [Vec2; 4],
    pub scale_type: [ScaleType; 2],
    pub scale_stick: [bool; 4],
    pub plot_range: [f64; 4],
    pub freeze_scale: bool,
    pub all_curves: Vec<CurveData>,
    pub edited_curve_id: usize,
    pub num_export: usize,
    pub export_format: ExportFormat,
    pub export_horizontal: bool,
    pub sync_export: bool,
    pub sync_single_file: bool,
    pub sync_x_img: [f64; 2],
    pub export_folder: Option<PathBuf>,
    pub status_text: String,
    pub cam_offset: Vec2,
    pub cam_zoom: f64,
}

impl AppState {
    pub fn new(rgba: Vec<u8>, img_w: usize, img_h: usize) -> Self {
        let bg_color = detect_dominant_bg(&rgba, img_w, img_h);
        let (palette_normal, palette_inverted) = make_bg_palettes(bg_color, 10);
        let mut cmap = Vec::with_capacity(20);
        cmap.extend_from_slice(&palette_normal);
        cmap.extend_from_slice(&palette_inverted);

        let scale_rect = default_scale_markers(img_w, img_h);
        let bbox = (
            scale_rect[0].x,
            scale_rect[1].x,
            scale_rect[2].y,
            scale_rect[3].y,
        );
        let cd_init = CurveData::from_bbox(bbox, "Curve 1", cmap[0], CurveType::Bezier, 8.0);
        let (lo, hi) = cd_init.x_bounds();

        Self {
            cmap,
            palette_normal,
            palette_inverted,
            img_rgba: rgba,
            img_w,
            img_h,
            bg_color,
            invert_bg: false,
            scale_rect,
            scale_type: [ScaleType::Linear, ScaleType::Linear],
            scale_stick: [false; 4],
            plot_range: [0.0, 1.0, 0.0, 1.0],
            freeze_scale: false,
            all_curves: vec![cd_init],
            edited_curve_id: 0,
            num_export: 100,
            export_format: ExportFormat::Csv,
            export_horizontal: false,
            sync_export: false,
            sync_single_file: true,
            sync_x_img: [lo, hi],
            export_folder: None,
            status_text: "Status".to_string(),
            cam_offset: Vec2::new(0.0, 0.0),
            cam_zoom: 1.0,
        }
    }

    pub fn effective_bg_color(&self) -> [f32; 3] {
        let c = self.bg_color;
        if self.invert_bg {
            [1.0 - c[0], 1.0 - c[1], 1.0 - c[2]]
        } else {
            c
        }
    }

    pub fn clamp_sync_bounds(&mut self) -> (f64, f64) {
        let (lo, hi) = overlap_x_bounds(&self.all_curves);
        if lo > hi {
            let mid = 0.5 * (lo + hi);
            self.sync_x_img[0] = mid;
            self.sync_x_img[1] = mid;
        } else {
            let x1 = self.sync_x_img[0].clamp(lo, hi);
            let x2 = self.sync_x_img[1].clamp(lo, hi);
            self.sync_x_img[0] = x1.min(x2);
            self.sync_x_img[1] = x1.max(x2);
        }
        (lo, hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_line_sticking() {
        let stick_flags = [true, false, true, false];
        let sr_stick = [
            Vec2::new(10.0, 0.0),
            Vec2::new(90.0, 0.0),
            Vec2::new(0.0, 80.0),
            Vec2::new(0.0, 20.0),
        ];

        let (p, sx, sy) = apply_scale_stick(
            Vec2::new(5.0, 40.0),
            Vec2::new(8.0, 42.0),
            &sr_stick,
            &stick_flags,
            None,
            None,
            10.0,
        );
        assert_eq!(p, Vec2::new(8.0, 42.0));
        assert_eq!(sx, None);
        assert_eq!(sy, None);

        let (p, sx, sy) = apply_scale_stick(
            Vec2::new(8.0, 42.0),
            Vec2::new(12.0, 50.0),
            &sr_stick,
            &stick_flags,
            sx,
            sy,
            10.0,
        );
        assert_eq!(p, Vec2::new(10.0, 50.0));
        assert_eq!(sx, Some(0));
        assert_eq!(sy, None);

        let (p, sx, sy) = apply_scale_stick(
            Vec2::new(12.0, 50.0),
            Vec2::new(18.0, 60.0),
            &sr_stick,
            &stick_flags,
            sx,
            sy,
            10.0,
        );
        assert_eq!(p, Vec2::new(10.0, 60.0));
        assert_eq!(sx, Some(0));
        assert_eq!(sy, None);

        let (p, sx, sy) = apply_scale_stick(
            Vec2::new(18.0, 60.0),
            Vec2::new(22.0, 65.0),
            &sr_stick,
            &stick_flags,
            sx,
            sy,
            10.0,
        );
        assert_eq!(p, Vec2::new(22.0, 65.0));
        assert_eq!(sx, None);
        assert_eq!(sy, None);

        let (p, sx, sy) = apply_scale_stick(
            Vec2::new(22.0, 75.0),
            Vec2::new(30.0, 84.0),
            &sr_stick,
            &stick_flags,
            None,
            None,
            10.0,
        );
        assert_eq!(p, Vec2::new(30.0, 80.0));
        assert_eq!(sx, None);
        assert_eq!(sy, Some(2));
    }

    #[test]
    fn app_state_bg_and_palettes() {
        let mut white_rgba = vec![255u8; 100 * 100 * 4];
        for y in 0..5 {
            for x in 0..5 {
                let idx = (y * 100 + x) * 4;
                white_rgba[idx] = 0;
                white_rgba[idx + 1] = 0;
                white_rgba[idx + 2] = 0;
            }
        }
        let mut st = AppState::new(white_rgba, 100, 100);
        assert_eq!(st.all_curves.len(), 1);
        assert_eq!(st.cam_zoom, 1.0);
        assert_eq!(st.edited_curve_id, 0);
        assert!((st.bg_color[0] - 1.0).abs() < 0.05);
        assert!(!st.invert_bg);

        st.invert_bg = true;
        let eff = st.effective_bg_color();
        assert!(eff[0].abs() < 0.05 && eff[1].abs() < 0.05 && eff[2].abs() < 0.05);

        assert_eq!(st.palette_normal.len(), 10);
        assert_eq!(st.palette_inverted.len(), 10);

        let white_lab = rgb_to_lab([1.0, 1.0, 1.0]);
        let black_lab = rgb_to_lab([0.0, 0.0, 0.0]);
        assert!(
            st.palette_normal
                .iter()
                .all(|&c| lab_distance(rgb_to_lab(c), white_lab) > 15.0)
        );
        assert!(
            st.palette_inverted
                .iter()
                .all(|&c| lab_distance(rgb_to_lab(c), black_lab) > 15.0)
        );
    }
}
