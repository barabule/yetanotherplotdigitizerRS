use eframe::egui;

use crate::curves::{CurveData, CurveType, Vec2, is_control_point, overlap_x_bounds};
use crate::state::{AppState, apply_scale_stick};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragTarget {
    None,
    Scale(usize),
    SyncLine(usize),
    Curve(usize),
}

pub struct CanvasInteraction {
    pub dragged: DragTarget,
    pub prev_drag_img: Vec2,
    pub stuck_x_line: Option<usize>,
    pub stuck_y_line: Option<usize>,
    pub eval_buf: Vec<Vec2>,
    pub screen_buf: Vec<egui::Pos2>,
    pub preview_export: bool,
}

impl CanvasInteraction {
    pub fn new(num_eval_points: usize) -> Self {
        Self {
            dragged: DragTarget::None,
            prev_drag_img: Vec2::default(),
            stuck_x_line: None,
            stuck_y_line: None,
            eval_buf: vec![Vec2::default(); num_eval_points],
            screen_buf: vec![egui::Pos2::ZERO; num_eval_points],
            preview_export: false,
        }
    }
}

#[inline]
pub fn image_to_screen(pt: Vec2, origin: egui::Pos2, cam_offset: Vec2, cam_zoom: f64) -> egui::Pos2 {
    egui::Pos2::new(
        origin.x + (cam_offset.x + pt.x * cam_zoom) as f32,
        origin.y + (cam_offset.y + pt.y * cam_zoom) as f32,
    )
}

#[inline]
pub fn screen_to_image(
    s_pt: egui::Pos2,
    origin: egui::Pos2,
    cam_offset: Vec2,
    cam_zoom: f64,
) -> Vec2 {
    Vec2::new(
        (s_pt.x as f64 - origin.x as f64 - cam_offset.x) / cam_zoom,
        (s_pt.y as f64 - origin.y as f64 - cam_offset.y) / cam_zoom,
    )
}

fn rgb_to_color32(rgb: [f32; 3], alpha: f32) -> egui::Color32 {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn marker_radius_px(img_w: usize, img_h: usize) -> f32 {
    ((img_w as f32).hypot(img_h as f32) / 100.0).clamp(6.0, 9.0)
}

fn adaptive_halo_rgb(state: &AppState) -> [f32; 3] {
    let bg = state.effective_bg_color();
    let lum = 0.2126 * bg[0] + 0.7152 * bg[1] + 0.0722 * bg[2];
    if lum < 0.5 {
        [0.95, 0.95, 0.95]
    } else {
        [0.05, 0.05, 0.05]
    }
}

fn draw_halo_line(
    painter: &egui::Painter,
    p1: egui::Pos2,
    p2: egui::Pos2,
    halo_col: egui::Color32,
    fg_col: egui::Color32,
    thickness: f32,
) {
    painter.line_segment([p1, p2], egui::Stroke::new(thickness + 2.0, halo_col));
    painter.line_segment([p1, p2], egui::Stroke::new(thickness, fg_col));
}

#[derive(Clone, Copy)]
enum MarkerShape {
    Circle,
    Diamond,
}

fn draw_halo_marker(
    painter: &egui::Painter,
    center: egui::Pos2,
    r: f32,
    shape: MarkerShape,
    halo_col: egui::Color32,
    fg_col: egui::Color32,
    thickness: f32,
) {
    let halo_t = thickness + 2.4;
    match shape {
        MarkerShape::Diamond => {
            let pts = vec![
                egui::Pos2::new(center.x, center.y - r),
                egui::Pos2::new(center.x + r, center.y),
                egui::Pos2::new(center.x, center.y + r),
                egui::Pos2::new(center.x - r, center.y),
            ];
            painter.add(egui::Shape::closed_line(
                pts.clone(),
                egui::Stroke::new(halo_t, halo_col),
            ));
            painter.add(egui::Shape::closed_line(
                pts,
                egui::Stroke::new(thickness, fg_col),
            ));
        }
        MarkerShape::Circle => {
            painter.circle_stroke(center, r, egui::Stroke::new(halo_t, halo_col));
            painter.circle_stroke(center, r, egui::Stroke::new(thickness, fg_col));
        }
    }
}

fn draw_dashed_line(
    painter: &egui::Painter,
    p1: egui::Pos2,
    p2: egui::Pos2,
    col: egui::Color32,
    thickness: f32,
    dash_px: f32,
    gap_px: f32,
) {
    let dx = p2.x - p1.x;
    let dy = p2.y - p1.y;
    let len = dx.hypot(dy);
    if len <= 0.5 {
        return;
    }
    let ux = dx / len;
    let uy = dy / len;
    let step = dash_px + gap_px;
    let mut d = 0.0f32;
    while d < len {
        let d_end = (d + dash_px).min(len);
        let q1 = egui::Pos2::new(p1.x + ux * d, p1.y + uy * d);
        let q2 = egui::Pos2::new(p1.x + ux * d_end, p1.y + uy * d_end);
        painter.line_segment([q1, q2], egui::Stroke::new(thickness, col));
        d += step;
    }
}

fn draw_curve(
    painter: &egui::Painter,
    cd: &CurveData,
    ci: &mut CanvasInteraction,
    img_w: usize,
    img_h: usize,
    origin: egui::Pos2,
    cam_offset: Vec2,
    cam_zoom: f64,
    is_active: bool,
    highlighted_idx: Option<usize>,
    halo_rgb: [f32; 3],
) {
    cd.eval_into(&mut ci.eval_buf);
    for (dst, &src) in ci.screen_buf.iter_mut().zip(ci.eval_buf.iter()) {
        *dst = image_to_screen(src, origin, cam_offset, cam_zoom);
    }

    let line_col = rgb_to_color32(cd.color, if is_active { 0.8 } else { 0.55 });
    let thickness = if is_active { cd.width } else { 0.75 * cd.width };
    painter.add(egui::Shape::line(
        ci.screen_buf.clone(),
        egui::Stroke::new(thickness, line_col),
    ));

    if !is_active {
        return;
    }

    let r_cp = marker_radius_px(img_w, img_h);
    let r_handle = 0.7 * r_cp;
    let halo_col = rgb_to_color32(halo_rgb, 0.9);
    let halo_line_col = rgb_to_color32(halo_rgb, 0.7);
    let cp_col = rgb_to_color32([1.0, 0.25, 0.25], 1.0);
    let hi_col = rgb_to_color32([1.0, 0.9, 0.2], 1.0);
    let pts = cd.points();

    if cd.curve_type() == CurveType::Bezier {
        let handle_line_col = rgb_to_color32([0.65, 0.65, 0.65], 0.9);
        let handle_col = rgb_to_color32([0.3, 0.7, 1.0], 1.0);
        let smoothness = cd.smoothness_flags();

        for (i, &pt) in pts.iter().enumerate() {
            let p_scr = image_to_screen(pt, origin, cam_offset, cam_zoom);
            let is_hi = highlighted_idx == Some(i);
            if is_control_point(i) {
                if i > 0 {
                    let h_scr = image_to_screen(pts[i - 1], origin, cam_offset, cam_zoom);
                    draw_halo_line(painter, p_scr, h_scr, halo_line_col, handle_line_col, 1.5);
                }
                if i + 1 < pts.len() {
                    let h_scr = image_to_screen(pts[i + 1], origin, cam_offset, cam_zoom);
                    draw_halo_line(painter, p_scr, h_scr, halo_line_col, handle_line_col, 1.5);
                }
                let cp_id = i / 3;
                let shape = if smoothness.get(cp_id).copied().unwrap_or(false) {
                    MarkerShape::Circle
                } else {
                    MarkerShape::Diamond
                };
                let r = if is_hi { r_cp * 1.3 } else { r_cp };
                let t = if is_hi { 3.0 } else { 2.2 };
                draw_halo_marker(
                    painter,
                    p_scr,
                    r,
                    shape,
                    halo_col,
                    if is_hi { hi_col } else { cp_col },
                    t,
                );
            } else {
                let r = if is_hi { r_handle * 1.3 } else { r_handle };
                let t = if is_hi { 2.6 } else { 1.8 };
                draw_halo_marker(
                    painter,
                    p_scr,
                    r,
                    MarkerShape::Circle,
                    halo_col,
                    if is_hi { hi_col } else { handle_col },
                    t,
                );
            }
        }
    } else {
        for (i, &pt) in pts.iter().enumerate() {
            let p_scr = image_to_screen(pt, origin, cam_offset, cam_zoom);
            let is_hi = highlighted_idx == Some(i);
            let r = if is_hi { r_cp * 1.3 } else { r_cp };
            let t = if is_hi { 3.0 } else { 2.2 };
            draw_halo_marker(
                painter,
                p_scr,
                r,
                MarkerShape::Circle,
                halo_col,
                if is_hi { hi_col } else { cp_col },
                t,
            );
        }
    }
}

fn draw_scale_markers(
    painter: &egui::Painter,
    state: &AppState,
    origin: egui::Pos2,
    highlighted_idx: Option<usize>,
) {
    let col_x = rgb_to_color32([0.95, 0.2, 0.2], 0.95);
    let col_y = rgb_to_color32([0.2, 0.9, 0.25], 0.95);
    let col_x_line = rgb_to_color32([0.95, 0.2, 0.2], 0.7);
    let col_y_line = rgb_to_color32([0.2, 0.9, 0.25], 0.7);
    let halo_col = rgb_to_color32(adaptive_halo_rgb(state), 0.9);
    let hi_col = rgb_to_color32([1.0, 0.9, 0.2], 1.0);
    let r = marker_radius_px(state.img_w, state.img_h);
    let w = state.img_w as f64;
    let h = state.img_h as f64;
    let labels = ["X1", "X2", "Y1", "Y2"];
    let font = egui::FontId::proportional(14.0);

    for (i, &pt) in state.scale_rect.iter().enumerate() {
        let s = image_to_screen(pt, origin, state.cam_offset, state.cam_zoom);
        let is_hi = highlighted_idx == Some(i);
        let r_m = if is_hi { r * 1.3 } else { r };
        let t = if is_hi { 3.0 } else { 2.2 };
        let is_x = i < 2;
        let fg_col = if is_hi {
            hi_col
        } else if is_x {
            col_x
        } else {
            col_y
        };

        if is_x {
            let p_top = image_to_screen(Vec2::new(pt.x, 0.0), origin, state.cam_offset, state.cam_zoom);
            let p_bot = image_to_screen(Vec2::new(pt.x, h), origin, state.cam_offset, state.cam_zoom);
            draw_dashed_line(painter, p_top, p_bot, col_x_line, 2.0, 8.0, 6.0);
        } else {
            let p_left = image_to_screen(Vec2::new(0.0, pt.y), origin, state.cam_offset, state.cam_zoom);
            let p_right = image_to_screen(Vec2::new(w, pt.y), origin, state.cam_offset, state.cam_zoom);
            draw_dashed_line(painter, p_left, p_right, col_y_line, 2.0, 8.0, 6.0);
        }

        draw_halo_marker(painter, s, r_m, MarkerShape::Circle, halo_col, fg_col, t);
        let lbl_pos = egui::Pos2::new(s.x + r_m + 4.0, s.y - r_m - 2.0);
        painter.text(
            egui::Pos2::new(lbl_pos.x + 1.0, lbl_pos.y + 1.0),
            egui::Align2::LEFT_TOP,
            labels[i],
            font.clone(),
            halo_col,
        );
        painter.text(lbl_pos, egui::Align2::LEFT_TOP, labels[i], font.clone(), fg_col);
    }
}

fn draw_sync_lines(painter: &egui::Painter, state: &AppState, origin: egui::Pos2) {
    if !state.sync_export {
        return;
    }
    let col_sync = rgb_to_color32([0.15, 0.85, 0.95], 0.95);
    let h = state.img_h as f64;
    let labels = ["xmin", "xmax"];
    let font = egui::FontId::proportional(14.0);
    for (i, &x) in state.sync_x_img.iter().enumerate() {
        let p_top = image_to_screen(Vec2::new(x, 0.0), origin, state.cam_offset, state.cam_zoom);
        let p_bot = image_to_screen(Vec2::new(x, h), origin, state.cam_offset, state.cam_zoom);
        painter.line_segment([p_top, p_bot], egui::Stroke::new(2.5, col_sync));
        painter.text(
            egui::Pos2::new(p_top.x + 4.0, p_top.y + 4.0),
            egui::Align2::LEFT_TOP,
            labels[i],
            font.clone(),
            col_sync,
        );
    }
}

fn draw_export_preview(
    painter: &egui::Painter,
    state: &AppState,
    ci: &CanvasInteraction,
    origin: egui::Pos2,
) {
    if !ci.preview_export {
        return;
    }
    let n = state.num_export.max(2);
    let cross_r = 4.0f32;
    let thickness = 1.5f32;

    let xs_img: Option<Vec<f64>> = if state.sync_export {
        let (lo, hi) = overlap_x_bounds(&state.all_curves);
        if lo >= hi || state.sync_x_img[0] > state.sync_x_img[1] {
            return;
        }
        let x0 = state.sync_x_img[0];
        let x1 = state.sync_x_img[1];
        Some(
            (0..n)
                .map(|i| x0 + (x1 - x0) * (i as f64) / ((n - 1) as f64))
                .collect(),
        )
    } else {
        None
    };

    for cd in &state.all_curves {
        let pts = match &xs_img {
            Some(xs) => cd.sample_at_x(xs, 20),
            None => cd.sample(n, !state.export_horizontal, 100),
        };
        let col = rgb_to_color32(cd.color, 1.0);
        let stroke = egui::Stroke::new(thickness, col);
        for pt in pts {
            let sp = image_to_screen(pt, origin, state.cam_offset, state.cam_zoom);
            painter.line_segment(
                [
                    egui::Pos2::new(sp.x - cross_r, sp.y - cross_r),
                    egui::Pos2::new(sp.x + cross_r, sp.y + cross_r),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::Pos2::new(sp.x - cross_r, sp.y + cross_r),
                    egui::Pos2::new(sp.x + cross_r, sp.y - cross_r),
                ],
                stroke,
            );
        }
    }
}

fn draw_help_banner(painter: &egui::Painter, rect: egui::Rect) {
    let help_text = "Keys: 'a' add | 'd' delete | 's' sharp | 'b' invert | Ctrl+V paste  |  Scroll: zoom | RMB: pan | Ctrl+LMB: reset | Drop image";
    let font = egui::FontId::proportional(13.0);
    let galley = painter.layout_no_wrap(
        help_text.to_string(),
        font,
        rgb_to_color32([0.92, 0.92, 0.95], 0.95),
    );
    let pad_x = 12.0;
    let pad_y = 6.0;
    let banner_w = galley.size().x + 2.0 * pad_x;
    let banner_h = galley.size().y + 2.0 * pad_y;
    let avail_w = (rect.width() - 280.0).max(banner_w + 16.0).min(rect.width());
    let bx = rect.min.x + ((avail_w - banner_w) * 0.5).max(8.0);
    let by = rect.min.y + 10.0;
    let banner_rect = egui::Rect::from_min_size(egui::Pos2::new(bx, by), egui::vec2(banner_w, banner_h));
    painter.rect_filled(banner_rect, 6.0, rgb_to_color32([0.08, 0.08, 0.10], 0.72));
    painter.galley(
        egui::Pos2::new(bx + pad_x, by + pad_y),
        galley,
        egui::Color32::WHITE,
    );
}

pub fn find_closest_screen_point(
    pts: &[Vec2],
    mouse_pos: egui::Pos2,
    origin: egui::Pos2,
    cam_offset: Vec2,
    cam_zoom: f64,
    thresh_px: f64,
) -> Option<usize> {
    let mut best_idx = None;
    let mut best_d2 = thresh_px * thresh_px;
    for (i, &pt) in pts.iter().enumerate() {
        let sp = image_to_screen(pt, origin, cam_offset, cam_zoom);
        let dx = (sp.x - mouse_pos.x) as f64;
        let dy = (sp.y - mouse_pos.y) as f64;
        let d2 = dx * dx + dy * dy;
        if d2 < best_d2 {
            best_d2 = d2;
            best_idx = Some(i);
        }
    }
    best_idx
}

pub struct CanvasFrameResult {
    pub reset_fit: bool,
    pub toggle_invert: bool,
    pub sync_ui_dirty: bool,
}

pub fn render_canvas_contents(
    ctx: &egui::Context,
    response: &egui::Response,
    painter: &egui::Painter,
    state: &mut AppState,
    ci: &mut CanvasInteraction,
    texture: Option<&egui::TextureHandle>,
) -> CanvasFrameResult {
    let mut res = CanvasFrameResult {
        reset_fit: false,
        toggle_invert: false,
        sync_ui_dirty: false,
    };

    let rect = response.rect;
    let origin = rect.min;
    let painter = painter.with_clip_rect(rect);
    painter.rect_filled(rect, 0.0, rgb_to_color32(state.effective_bg_color(), 1.0));

    if let Some(tex) = texture {
        let p_min = image_to_screen(Vec2::new(0.0, 0.0), origin, state.cam_offset, state.cam_zoom);
        let p_max = image_to_screen(
            Vec2::new(state.img_w as f64, state.img_h as f64),
            origin,
            state.cam_offset,
            state.cam_zoom,
        );
        painter.image(
            tex.id(),
            egui::Rect::from_min_max(p_min, p_max),
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::Pos2::new(1.0, 1.0)),
            egui::Color32::WHITE,
        );
    }

    let effective_pick = 12.0_f64.max(marker_radius_px(state.img_w, state.img_h) as f64 * 1.25);
    let hover_pos = ctx.input(|i| i.pointer.hover_pos());
    let lmb_down = ctx.input(|i| i.pointer.primary_down());
    let lmb_pressed = ctx.input(|i| i.pointer.primary_pressed());

    if response.hovered() {
        let scroll_y = ctx.input(|i| i.raw_scroll_delta.y);
        if scroll_y.abs() > 0.0 {
            if let Some(mouse_pos) = hover_pos {
                let img_before = screen_to_image(mouse_pos, origin, state.cam_offset, state.cam_zoom);
                let steps = (scroll_y as f64) / 40.0;
                let factor = 1.12_f64.powf(steps);
                let new_zoom = (state.cam_zoom * factor).clamp(0.05, 50.0);
                state.cam_zoom = new_zoom;
                state.cam_offset = Vec2::new(
                    mouse_pos.x as f64 - origin.x as f64 - img_before.x * new_zoom,
                    mouse_pos.y as f64 - origin.y as f64 - img_before.y * new_zoom,
                );
            }
        }

        if response.dragged_by(egui::PointerButton::Secondary) {
            let delta = response.drag_delta();
            state.cam_offset = state.cam_offset + Vec2::new(delta.x as f64, delta.y as f64);
        }

        let ctrl_down = ctx.input(|i| i.modifiers.ctrl || i.modifiers.command);
        if ctrl_down && lmb_pressed {
            res.reset_fit = true;
        } else if lmb_pressed {
            if let Some(mouse_pos) = hover_pos {
                let scale_idx = if state.freeze_scale {
                    None
                } else {
                    find_closest_screen_point(
                        &state.scale_rect,
                        mouse_pos,
                        origin,
                        state.cam_offset,
                        state.cam_zoom,
                        effective_pick,
                    )
                };

                if let Some(idx) = scale_idx {
                    ci.dragged = DragTarget::Scale(idx);
                } else {
                    let mut sync_idx = None;
                    if state.sync_export {
                        let mut best_dx = effective_pick;
                        for i in 0..2 {
                            let sx = image_to_screen(
                                Vec2::new(state.sync_x_img[i], 0.0),
                                origin,
                                state.cam_offset,
                                state.cam_zoom,
                            )
                            .x;
                            let dx = (mouse_pos.x - sx).abs() as f64;
                            if dx < best_dx {
                                best_dx = dx;
                                sync_idx = Some(i);
                            }
                        }
                    }

                    if let Some(idx) = sync_idx {
                        ci.dragged = DragTarget::SyncLine(idx);
                    } else if let Some(cd) = state.all_curves.get(state.edited_curve_id) {
                        if let Some(idx) = find_closest_screen_point(
                            cd.points(),
                            mouse_pos,
                            origin,
                            state.cam_offset,
                            state.cam_zoom,
                            effective_pick,
                        ) {
                            ci.dragged = DragTarget::Curve(idx);
                            ci.prev_drag_img =
                                screen_to_image(mouse_pos, origin, state.cam_offset, state.cam_zoom);
                            ci.stuck_x_line = None;
                            ci.stuck_y_line = None;
                        }
                    }
                }
            }
        }

        if !ctx.wants_keyboard_input() {
            if let Some(mouse_pos) = hover_pos {
                let img_pos = screen_to_image(mouse_pos, origin, state.cam_offset, state.cam_zoom);
                if ctx.input(|i| i.key_pressed(egui::Key::A)) {
                    if let Some(cd) = state.all_curves.get_mut(state.edited_curve_id) {
                        cd.add_point(img_pos);
                    }
                } else if ctx.input(|i| i.key_pressed(egui::Key::D)) {
                    if let Some(cd) = state.all_curves.get_mut(state.edited_curve_id) {
                        cd.remove_point(img_pos);
                    }
                } else if ctx.input(|i| i.key_pressed(egui::Key::S)) {
                    if let Some(cd) = state.all_curves.get_mut(state.edited_curve_id) {
                        cd.toggle_sharp(img_pos);
                    }
                } else if ctx.input(|i| i.key_pressed(egui::Key::B)) {
                    res.toggle_invert = true;
                }
            }
        }
    }

    if ci.dragged != DragTarget::None && lmb_down {
        if let Some(mouse_pos) = hover_pos {
            let img_pos = screen_to_image(mouse_pos, origin, state.cam_offset, state.cam_zoom);
            match ci.dragged {
                DragTarget::Scale(idx) => {
                    let cx = img_pos.x.clamp(0.0, state.img_w as f64);
                    let cy = img_pos.y.clamp(0.0, state.img_h as f64);
                    state.scale_rect[idx] = Vec2::new(cx, cy);
                    if state.sync_export {
                        res.sync_ui_dirty = true;
                    }
                }
                DragTarget::SyncLine(idx) => {
                    let (lo, hi) = overlap_x_bounds(&state.all_curves);
                    if lo <= hi {
                        if idx == 0 {
                            state.sync_x_img[0] = img_pos.x.clamp(lo, state.sync_x_img[1]);
                        } else {
                            state.sync_x_img[1] = img_pos.x.clamp(state.sync_x_img[0], hi);
                        }
                        res.sync_ui_dirty = true;
                    }
                }
                DragTarget::Curve(idx) => {
                    let unstick_thresh = 18.0 / state.cam_zoom;
                    let (stick_pos, sx, sy) = apply_scale_stick(
                        ci.prev_drag_img,
                        img_pos,
                        &state.scale_rect,
                        &state.scale_stick,
                        ci.stuck_x_line,
                        ci.stuck_y_line,
                        unstick_thresh,
                    );
                    ci.stuck_x_line = sx;
                    ci.stuck_y_line = sy;
                    ci.prev_drag_img = img_pos;
                    if let Some(cd) = state.all_curves.get_mut(state.edited_curve_id) {
                        cd.move_point(idx, stick_pos);
                    }
                    if state.sync_export {
                        res.sync_ui_dirty = true;
                    }
                }
                DragTarget::None => {}
            }
        }
    } else if !lmb_down {
        ci.dragged = DragTarget::None;
        ci.stuck_x_line = None;
        ci.stuck_y_line = None;
    }

    let halo_rgb = adaptive_halo_rgb(state);
    let curves_snapshot = state.all_curves.clone();
    for (i, cd) in curves_snapshot.iter().enumerate() {
        if i == state.edited_curve_id {
            continue;
        }
        draw_curve(
            &painter,
            cd,
            ci,
            state.img_w,
            state.img_h,
            origin,
            state.cam_offset,
            state.cam_zoom,
            false,
            None,
            halo_rgb,
        );
    }

    if let Some(active_cd) = curves_snapshot.get(state.edited_curve_id) {
        let active_pt_idx = match ci.dragged {
            DragTarget::Curve(idx) => Some(idx),
            DragTarget::None if response.hovered() => hover_pos.and_then(|mp| {
                find_closest_screen_point(
                    active_cd.points(),
                    mp,
                    origin,
                    state.cam_offset,
                    state.cam_zoom,
                    effective_pick,
                )
            }),
            _ => None,
        };
        draw_curve(
            &painter,
            active_cd,
            ci,
            state.img_w,
            state.img_h,
            origin,
            state.cam_offset,
            state.cam_zoom,
            true,
            active_pt_idx,
            halo_rgb,
        );
    }

    let active_scale_idx = match ci.dragged {
        DragTarget::Scale(idx) => Some(idx),
        DragTarget::None if response.hovered() && !state.freeze_scale => hover_pos.and_then(|mp| {
            find_closest_screen_point(
                &state.scale_rect,
                mp,
                origin,
                state.cam_offset,
                state.cam_zoom,
                effective_pick,
            )
        }),
        _ => None,
    };

    draw_scale_markers(&painter, state, origin, active_scale_idx);
    draw_sync_lines(&painter, state, origin);
    draw_export_preview(&painter, state, ci, origin);
    draw_help_banner(&painter, rect);

    res
}
