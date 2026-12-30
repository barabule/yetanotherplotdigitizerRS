use std::path::PathBuf;

use eframe::egui;

use crate::curves::{CurveData, CurveType, ScaleType, overlap_x_bounds};
use crate::export::{ExportFormat, export_curves, img_x_to_out_x, out_x_to_img_x};
use crate::image_io::open_image_dialog;
use crate::state::AppState;

pub struct PanelStyle {
    pub bg_rgba: [u8; 4],
    pub border_rgba: [u8; 4],
    pub text_rgb: [u8; 3],
    pub border_width: f32,
    pub corner_radius: f32,
    pub inner_margin: i8,
}

pub const PANEL_STYLE: PanelStyle = PanelStyle {
    bg_rgba: [72, 76, 86, 215],
    border_rgba: [120, 126, 138, 160],
    text_rgb: [240, 242, 246],
    border_width: 1.0,
    corner_radius: 8.0,
    inner_margin: 10,
};

pub fn apply_panel_text_style(ctx: &egui::Context) {
    let [tr, tg, tb] = PANEL_STYLE.text_rgb;
    let text_col = egui::Color32::from_rgb(tr, tg, tb);
    ctx.style_mut(|style| {
        style.visuals.widgets.noninteractive.fg_stroke.color = text_col;
        style.visuals.widgets.inactive.fg_stroke.color = text_col;
    });
}

pub fn floating_panel_frame(ctx: &egui::Context) -> egui::Frame {
    let [r, g, b, a] = PANEL_STYLE.bg_rgba;
    let [br, bg, bb, ba] = PANEL_STYLE.border_rgba;
    egui::Frame::window(&ctx.style())
        .fill(egui::Color32::from_rgba_unmultiplied(r, g, b, a))
        .stroke(egui::Stroke::new(
            PANEL_STYLE.border_width,
            egui::Color32::from_rgba_unmultiplied(br, bg, bb, ba),
        ))
        .corner_radius(PANEL_STYLE.corner_radius)
        .inner_margin(egui::Margin::same(PANEL_STYLE.inner_margin))
}

pub struct UiBuffers {
    pub scale_bufs: [String; 4],
    pub sync_bufs: [String; 2],
    pub curve_name_buf: String,
    pub last_curve_id: usize,
    pub bottom_row_widths: [f32; 2],
}

impl UiBuffers {
    pub fn from_state(state: &AppState) -> Self {
        let sx1 = img_x_to_out_x(
            state.sync_x_img[0],
            &state.scale_rect,
            &state.plot_range,
            state.scale_type[0],
        );
        let sx2 = img_x_to_out_x(
            state.sync_x_img[1],
            &state.scale_rect,
            &state.plot_range,
            state.scale_type[0],
        );
        let curve_name_buf = state
            .all_curves
            .get(state.edited_curve_id)
            .map(|c| c.name.clone())
            .unwrap_or_default();

        Self {
            scale_bufs: state.plot_range.map(|v| format_num(v)),
            sync_bufs: [format_num(sx1), format_num(sx2)],
            curve_name_buf,
            last_curve_id: state.edited_curve_id,
            bottom_row_widths: [400.0, 100.0],
        }
    }

    pub fn sync_curve(&mut self, state: &AppState) {
        if let Some(cd) = state.all_curves.get(state.edited_curve_id) {
            self.curve_name_buf = cd.name.clone();
        }
        self.last_curve_id = state.edited_curve_id;
    }

    pub fn sync_export(&mut self, state: &mut AppState) {
        state.clamp_sync_bounds();
        let v1 = img_x_to_out_x(
            state.sync_x_img[0],
            &state.scale_rect,
            &state.plot_range,
            state.scale_type[0],
        );
        let v2 = img_x_to_out_x(
            state.sync_x_img[1],
            &state.scale_rect,
            &state.plot_range,
            state.scale_type[0],
        );
        self.sync_bufs[0] = format_num(v1);
        self.sync_bufs[1] = format_num(v2);
    }

    pub fn sync_all(&mut self, state: &mut AppState) {
        self.scale_bufs = state.plot_range.map(|v| format_num(v));
        self.sync_curve(state);
        self.sync_export(state);
    }
}

fn format_num(v: f64) -> String {
    if !v.is_finite() {
        return "NaN".to_string();
    }
    let s = format!("{v:.8}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

fn rgb_to_color32(rgb: [f32; 3], alpha: f32) -> egui::Color32 {
    let r = (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8;
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

fn draw_curve_swatch(ui: &mut egui::Ui, bg: [f32; 3], color: [f32; 3], width: f32) {
    let swatch_w = 28.0;
    let swatch_h = ui.spacing().interact_size.y;
    let (rect, _) = ui.allocate_exact_size(egui::vec2(swatch_w, swatch_h), egui::Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 2.0, rgb_to_color32(bg, 1.0));
    let cy = rect.center().y;
    let thick = (width * 0.5).clamp(1.5, 8.0);
    painter.line_segment(
        [
            egui::Pos2::new(rect.min.x + 2.0, cy),
            egui::Pos2::new(rect.max.x - 2.0, cy),
        ],
        egui::Stroke::new(thick, rgb_to_color32(color, 0.85)),
    );
}

pub enum SidebarAction {
    None,
    OpenImage(PathBuf),
    PasteClipboard,
    ToggleInvertBg,
}

pub fn render_sidebar(
    ui: &mut egui::Ui,
    state: &mut AppState,
    bufs: &mut UiBuffers,
) -> SidebarAction {
    let mut action = SidebarAction::None;

    if bufs.last_curve_id != state.edited_curve_id {
        bufs.sync_curve(state);
    }

    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.heading("Scale");
        ui.separator();

        ui.checkbox(&mut state.freeze_scale, "Freeze scale markers");

        let scale_labels = ["X1", "X2", "Y1", "Y2"];
        egui::Grid::new("scale_grid")
            .num_columns(3)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("Scale");
                ui.label("");
                ui.label("Snap");
                ui.end_row();

                for i in 0..4 {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut bufs.scale_bufs[i]).desired_width(110.0),
                    );
                    ui.label(scale_labels[i]);
                    let committed =
                        resp.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter));
                    if committed || (resp.lost_focus() && !resp.has_focus()) {
                        if let Ok(parsed) = bufs.scale_bufs[i].trim().parse::<f64>() {
                            if parsed.is_finite() {
                                if (state.plot_range[i] - parsed).abs() > 0.0 {
                                    state.plot_range[i] = parsed;
                                    bufs.scale_bufs[i] = format_num(parsed);
                                    if state.sync_export {
                                        bufs.sync_export(state);
                                    }
                                    state.status_text = format!(
                                        "{} set to {}",
                                        scale_labels[i], state.plot_range[i]
                                    );
                                }
                            } else {
                                bufs.scale_bufs[i] = format_num(state.plot_range[i]);
                            }
                        } else if committed {
                            bufs.scale_bufs[i] = format_num(state.plot_range[i]);
                            state.status_text =
                                format!("Invalid number for {}", scale_labels[i]);
                        }
                    }

                    ui.checkbox(&mut state.scale_stick[i], "")
                        .on_hover_text(format!(
                            "Stick dragged points when crossing {}",
                            scale_labels[i]
                        ));
                    ui.end_row();
                }
            });

        ui.horizontal(|ui| {
            let mut log_x = state.scale_type[0] == ScaleType::Log;
            if ui.checkbox(&mut log_x, "Log X").changed() {
                state.scale_type[0] = if log_x {
                    ScaleType::Log
                } else {
                    ScaleType::Linear
                };
                if state.sync_export {
                    bufs.sync_export(state);
                }
            }
            let mut log_y = state.scale_type[1] == ScaleType::Log;
            if ui.checkbox(&mut log_y, "Log Y").changed() {
                state.scale_type[1] = if log_y {
                    ScaleType::Log
                } else {
                    ScaleType::Linear
                };
            }
        });

        let mut inv = state.invert_bg;
        if ui.checkbox(&mut inv, "Invert image (b)").changed() {
            action = SidebarAction::ToggleInvertBg;
        }

        ui.horizontal(|ui| {
            if ui.button("Open Image...").clicked() {
                if let Some(path) = open_image_dialog(state.export_folder.as_deref()) {
                    action = SidebarAction::OpenImage(path);
                }
            }
            if ui.button("Paste Image (Ctrl+V)").clicked() {
                action = SidebarAction::PasteClipboard;
            }
        });

        ui.add_space(10.0);
        ui.heading("Curves");
        ui.separator();

        let eff_bg = state.effective_bg_color();
        let active_name = state
            .all_curves
            .get(state.edited_curve_id)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let active_color = state
            .all_curves
            .get(state.edited_curve_id)
            .map(|c| c.color)
            .unwrap_or([1.0, 0.0, 0.0]);
        let active_width = state
            .all_curves
            .get(state.edited_curve_id)
            .map(|c| c.width)
            .unwrap_or(8.0);

        ui.horizontal(|ui| {
            draw_curve_swatch(ui, eff_bg, active_color, active_width);
            egui::ComboBox::from_id_salt("curve_select")
                .selected_text(&active_name)
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    let count = state.all_curves.len();
                    for i in 0..count {
                        let (name, color, width) = {
                            let c = &state.all_curves[i];
                            (c.name.clone(), c.color, c.width)
                        };
                        ui.horizontal(|ui| {
                            draw_curve_swatch(ui, eff_bg, color, width);
                            if ui
                                .selectable_label(i == state.edited_curve_id, &name)
                                .clicked()
                            {
                                state.edited_curve_id = i;
                                bufs.sync_curve(state);
                            }
                        });
                    }
                });
        });

        ui.horizontal(|ui| {
            if ui.button("Add Curve").clicked() {
                let sr = state.scale_rect;
                let bbox = (sr[0].x, sr[1].x, sr[2].y, sr[3].y);
                let n = state.all_curves.len() + 1;
                let col = state.cmap[(n - 1) % state.cmap.len()];
                state.all_curves.push(CurveData::from_bbox(
                    bbox,
                    format!("Curve {n}"),
                    col,
                    CurveType::Bezier,
                    8.0,
                ));
                state.edited_curve_id = state.all_curves.len() - 1;
                bufs.sync_curve(state);
                state.status_text = format!("Added Curve {n}");
            }
            if ui
                .add_enabled(state.all_curves.len() > 1, egui::Button::new("Remove"))
                .clicked()
            {
                let removed = state.all_curves.remove(state.edited_curve_id).name;
                if state.edited_curve_id >= state.all_curves.len() {
                    state.edited_curve_id = state.all_curves.len() - 1;
                }
                bufs.sync_curve(state);
                state.status_text = format!("Removed {removed}");
            }
        });

        ui.add_space(6.0);
        ui.heading("Current Curve");
        ui.separator();

        if let Some(cd) = state.all_curves.get_mut(state.edited_curve_id) {
            ui.label("Curve name");
            let name_resp = ui.add(
                egui::TextEdit::singleline(&mut bufs.curve_name_buf)
                    .desired_width(f32::INFINITY),
            );
            let committed =
                name_resp.lost_focus() && ui.input(|inp| inp.key_pressed(egui::Key::Enter));
            if (committed || name_resp.lost_focus()) && !bufs.curve_name_buf.trim().is_empty() {
                if cd.name != bufs.curve_name_buf {
                    cd.name = bufs.curve_name_buf.clone();
                    state.status_text = format!("Renamed curve to {}", cd.name);
                }
            }

            let pal_norm = state.palette_normal.clone();
            let pal_inv = state.palette_inverted.clone();
            for pal in [&pal_norm, &pal_inv] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                    for &c in pal {
                        let col32 = rgb_to_color32(c, 1.0);
                        let (rect, resp) = ui.allocate_exact_size(
                            egui::vec2(17.0, 17.0),
                            egui::Sense::click(),
                        );
                        ui.painter().rect_filled(rect, 2.0, col32);
                        if resp.clicked() {
                            cd.color = c;
                        }
                    }
                });
            }

            ui.horizontal(|ui| {
                ui.color_edit_button_rgb(&mut cd.color);
                ui.add(egui::Slider::new(&mut cd.width, 1.0..=20.0).suffix(" px"));
            });

            ui.add_space(4.0);
            ui.label("Curve type");
            let current_ct = cd.curve_type();
            egui::ComboBox::from_id_salt("curve_type")
                .selected_text(current_ct.display_name())
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for &ct in &CurveType::ALL {
                        if ui
                            .selectable_label(ct == current_ct, ct.display_name())
                            .clicked()
                            && ct != current_ct
                        {
                            cd.change_curve_type(ct);
                            state.status_text =
                                format!("Changed curve type to {}", ct.display_name());
                        }
                    }
                });
        }
    });

    action
}

fn centered_row(ui: &mut egui::Ui, cached_width: &mut f32, add_contents: impl FnOnce(&mut egui::Ui)) {
    let pad = ((ui.available_width() - *cached_width) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        let inner = ui.horizontal(add_contents);
        *cached_width = inner.response.rect.width();
    });
}

pub fn render_bottombar(
    ui: &mut egui::Ui,
    state: &mut AppState,
    bufs: &mut UiBuffers,
    preview_export: &mut bool,
) {
    ui.vertical_centered(|ui| {
        ui.add_space(4.0);
        let mut row1_w = bufs.bottom_row_widths[0];
        centered_row(ui, &mut row1_w, |ui| {
            ui.label("Points");
            let mut n = state.num_export as i32;
            if ui
                .add(egui::DragValue::new(&mut n).range(2..=100_000))
                .changed()
            {
                state.num_export = n.max(2) as usize;
            }

            ui.add_space(16.0);
            egui::ComboBox::from_id_salt("export_fmt")
                .selected_text(state.export_format.display_name())
                .width(120.0)
                .show_ui(ui, |ui| {
                    for &fmt in &ExportFormat::ALL {
                        if ui
                            .selectable_label(fmt == state.export_format, fmt.display_name())
                            .clicked()
                        {
                            state.export_format = fmt;
                        }
                    }
                });

            ui.add_space(16.0);
            if ui.checkbox(&mut state.sync_export, "Sync X").changed() {
                if state.sync_export {
                    let (lo, hi) = overlap_x_bounds(&state.all_curves);
                    state.sync_x_img = [lo, hi];
                    bufs.sync_export(state);
                }
            }

            ui.add_space(16.0);
            if state.sync_export {
                ui.checkbox(&mut state.sync_single_file, "Single File");
            } else {
                ui.checkbox(&mut state.export_horizontal, "Sample in X");
            }
        });
        bufs.bottom_row_widths[0] = row1_w;

        ui.add_space(4.0);
        let mut row2_w = bufs.bottom_row_widths[1];
        centered_row(ui, &mut row2_w, |ui| {
            ui.checkbox(preview_export, "Preview");

            if state.sync_export {
                let (lo, hi) = overlap_x_bounds(&state.all_curves);
                ui.add_space(24.0);
                ui.label("xmin");
                let r1 = ui.add(
                    egui::TextEdit::singleline(&mut bufs.sync_bufs[0]).desired_width(100.0),
                );
                if r1.lost_focus() {
                    if let Ok(parsed) = bufs.sync_bufs[0].trim().parse::<f64>() {
                        if parsed.is_finite() && lo <= hi {
                            let x_img = out_x_to_img_x(
                                parsed,
                                &state.scale_rect,
                                &state.plot_range,
                                state.scale_type[0],
                            );
                            state.sync_x_img[0] = x_img.clamp(lo, state.sync_x_img[1]);
                        }
                    }
                    bufs.sync_export(state);
                }

                ui.add_space(24.0);
                ui.label("xmax");
                let r2 = ui.add(
                    egui::TextEdit::singleline(&mut bufs.sync_bufs[1]).desired_width(100.0),
                );
                if r2.lost_focus() {
                    if let Ok(parsed) = bufs.sync_bufs[1].trim().parse::<f64>() {
                        if parsed.is_finite() && lo <= hi {
                            let x_img = out_x_to_img_x(
                                parsed,
                                &state.scale_rect,
                                &state.plot_range,
                                state.scale_type[0],
                            );
                            state.sync_x_img[1] = x_img.clamp(state.sync_x_img[0], hi);
                        }
                    }
                    bufs.sync_export(state);
                }
            }
        });
        bufs.bottom_row_widths[1] = row2_w;

        ui.add_space(6.0);
        if ui
            .add_sized([110.0, 26.0], egui::Button::new("Export"))
            .clicked()
        {
            handle_export_click(state);
        }

        ui.add_space(4.0);
        ui.weak(format!("Status: {}", state.status_text));
    });
}

fn handle_export_click(state: &mut AppState) {
    let default_dir = state
        .export_folder
        .as_deref()
        .filter(|d| d.is_dir())
        .map(|p| p.to_path_buf());

    if state.sync_export {
        let (lo, hi) = overlap_x_bounds(&state.all_curves);
        if lo >= hi {
            state.status_text = "Export error: Curves have no overlapping X interval".to_string();
            return;
        }
    }

    if state.sync_export && state.sync_single_file {
        let mut dialog = rfd::FileDialog::new()
            .add_filter("Export", &[state.export_format.filter_ext()])
            .set_file_name(&format!(
                "exported_curves{}",
                state.export_format.extension()
            ));
        if let Some(dir) = &default_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(chosen) = dialog.save_file() {
            state.export_folder = chosen.parent().map(|p| p.to_path_buf());
            match export_curves(
                &state.all_curves,
                &state.scale_rect,
                state.plot_range,
                state.scale_type,
                state.num_export,
                state.export_format,
                state.export_folder.as_deref(),
                false,
                Some((state.sync_x_img[0], state.sync_x_img[1])),
                Some(&chosen),
                true,
            ) {
                Ok(()) => {
                    let name = chosen
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("file");
                    state.status_text = format!("Exported {name}");
                }
                Err(err) => {
                    state.status_text = format!("Export error: {err}");
                }
            }
        } else {
            state.status_text = "Export cancelled".to_string();
        }
    } else {
        let mut dialog = rfd::FileDialog::new();
        if let Some(dir) = &default_dir {
            dialog = dialog.set_directory(dir);
        }
        if let Some(chosen) = dialog.pick_folder() {
            state.export_folder = Some(chosen.clone());
            let sync_x = if state.sync_export {
                Some((state.sync_x_img[0], state.sync_x_img[1]))
            } else {
                None
            };
            match export_curves(
                &state.all_curves,
                &state.scale_rect,
                state.plot_range,
                state.scale_type,
                state.num_export,
                state.export_format,
                Some(&chosen),
                state.export_horizontal,
                sync_x,
                None,
                false,
            ) {
                Ok(()) => {
                    state.status_text = format!(
                        "Exported {} curve(s) to {}",
                        state.all_curves.len(),
                        chosen.display()
                    );
                }
                Err(err) => {
                    state.status_text = format!("Export error: {err}");
                }
            }
        } else {
            state.status_text = "Export cancelled".to_string();
        }
    }
}
