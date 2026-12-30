use std::path::PathBuf;

use eframe::egui;

use crate::canvas::{CanvasInteraction, render_canvas_contents};
use crate::curves::{CurveData, CurveType, Vec2, overlap_x_bounds};
use crate::image_io::{
    DecodedImage, decode_image_bytes, load_image_from_path, paste_clipboard_image,
    upload_image_texture,
};
use crate::state::{AppState, default_scale_markers, detect_dominant_bg, make_bg_palettes};
use crate::ui::{SidebarAction, UiBuffers, render_bottombar, render_sidebar};

const DEFAULT_IMAGE_BYTES: &[u8] = include_bytes!("../assets/example_raster_plot.jpg");

pub struct PlotDigitizerApp {
    pub state: AppState,
    pub canvas: CanvasInteraction,
    pub ui_bufs: UiBuffers,
    pub texture: Option<egui::TextureHandle>,
    pub last_canvas_size: egui::Vec2,
    pub needs_fit: bool,
}

impl PlotDigitizerApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let decoded = decode_image_bytes(DEFAULT_IMAGE_BYTES).unwrap_or_else(|_| DecodedImage {
            rgba: vec![26u8; 640 * 480 * 4],
            width: 640,
            height: 480,
        });
        let state = AppState::new(decoded.rgba, decoded.width, decoded.height);
        let ui_bufs = UiBuffers::from_state(&state);
        let texture = Some(upload_image_texture(
            &cc.egui_ctx,
            &state.img_rgba,
            state.img_w,
            state.img_h,
            state.invert_bg,
        ));
        Self {
            state,
            canvas: CanvasInteraction::new(1000),
            ui_bufs,
            texture,
            last_canvas_size: egui::Vec2::ZERO,
            needs_fit: true,
        }
    }

    pub fn apply_loaded_image(
        &mut self,
        ctx: &egui::Context,
        img: DecodedImage,
        label: &str,
        export_folder: Option<PathBuf>,
    ) {
        self.state.bg_color = detect_dominant_bg(&img.rgba, img.width, img.height);
        self.state.invert_bg = false;
        let (p_norm, p_inv) = make_bg_palettes(self.state.bg_color, 10);
        let mut cmap = Vec::with_capacity(p_norm.len() + p_inv.len());
        cmap.extend_from_slice(&p_norm);
        cmap.extend_from_slice(&p_inv);
        self.state.palette_normal = p_norm;
        self.state.palette_inverted = p_inv;
        self.state.cmap = cmap;

        self.state.img_rgba = img.rgba;
        self.state.img_w = img.width;
        self.state.img_h = img.height;
        self.texture = Some(upload_image_texture(
            ctx,
            &self.state.img_rgba,
            self.state.img_w,
            self.state.img_h,
            false,
        ));
        self.needs_fit = true;

        let sr = default_scale_markers(self.state.img_w, self.state.img_h);
        self.state.scale_rect = sr;
        let bbox = (sr[0].x, sr[1].x, sr[2].y, sr[3].y);
        let cd = CurveData::from_bbox(
            bbox,
            "Curve 1",
            self.state.cmap[0],
            CurveType::Bezier,
            8.0,
        );
        self.state.all_curves = vec![cd];
        self.state.edited_curve_id = 0;
        self.state.sync_export = false;
        let (lo, hi) = overlap_x_bounds(&self.state.all_curves);
        self.state.sync_x_img = [lo, hi];
        self.state.export_folder = export_folder;
        self.state.status_text = format!("Loaded {label} ({}x{})", self.state.img_w, self.state.img_h);
        self.ui_bufs.sync_all(&mut self.state);
    }

    pub fn load_image_file(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        match load_image_from_path(path) {
            Ok(img) => {
                let label = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("image")
                    .to_string();
                let folder = path.parent().map(|p| p.to_path_buf());
                self.apply_loaded_image(ctx, img, &label, folder);
            }
            Err(err) => {
                self.state.status_text = err;
            }
        }
    }

    pub fn paste_clipboard(&mut self, ctx: &egui::Context) {
        match paste_clipboard_image() {
            Ok(img) => {
                let cwd = std::env::current_dir().ok();
                self.apply_loaded_image(ctx, img, "clipboard image", cwd);
            }
            Err(err) => {
                self.state.status_text = err;
            }
        }
    }

    pub fn toggle_invert_bg(&mut self, ctx: &egui::Context) {
        self.state.invert_bg = !self.state.invert_bg;
        self.texture = Some(upload_image_texture(
            ctx,
            &self.state.img_rgba,
            self.state.img_w,
            self.state.img_h,
            self.state.invert_bg,
        ));
        self.state.status_text = if self.state.invert_bg {
            "Background inverted".to_string()
        } else {
            "Background normal".to_string()
        };
    }

    pub fn fit_image_to_canvas(&mut self, canvas_size: egui::Vec2) {
        let cw = canvas_size.x as f64;
        let ch = canvas_size.y as f64;
        if cw <= 1.0 || ch <= 1.0 || self.state.img_w == 0 || self.state.img_h == 0 {
            return;
        }
        let pad = 0.95;
        let zx = (cw * pad) / self.state.img_w as f64;
        let zy = (ch * pad) / self.state.img_h as f64;
        let zoom = zx.min(zy);
        let ox = (cw - self.state.img_w as f64 * zoom) * 0.5;
        let oy = (ch - self.state.img_h as f64 * zoom) * 0.5;
        self.state.cam_zoom = zoom;
        self.state.cam_offset = Vec2::new(ox, oy);
        self.needs_fit = false;
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        if let Some(file) = dropped.into_iter().next() {
            if let Some(path) = file.path {
                self.load_image_file(ctx, &path);
            } else if let Some(bytes) = file.bytes {
                match decode_image_bytes(&bytes) {
                    Ok(img) => self.apply_loaded_image(ctx, img, &file.name, None),
                    Err(err) => self.state.status_text = err,
                }
            }
        }
    }

    fn render_canvas(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let avail = ui.available_size();
        let canvas_size = egui::vec2(avail.x.max(100.0), avail.y.max(100.0));

        if self.needs_fit
            || (canvas_size.x - self.last_canvas_size.x).abs() > 0.5
            || (canvas_size.y - self.last_canvas_size.y).abs() > 0.5
        {
            self.last_canvas_size = canvas_size;
            self.fit_image_to_canvas(canvas_size);
        }

        let (response, painter) = ui.allocate_painter(canvas_size, egui::Sense::click_and_drag());
        let res = render_canvas_contents(
            ctx,
            &response,
            &painter,
            &mut self.state,
            &mut self.canvas,
            self.texture.as_ref(),
        );
        if res.reset_fit {
            self.fit_image_to_canvas(canvas_size);
        }
        if res.toggle_invert {
            self.toggle_invert_bg(ctx);
        }
        if res.sync_ui_dirty {
            self.ui_bufs.sync_export(&mut self.state);
        }
    }
    fn floating_panel_frame(ctx: &egui::Context) -> egui::Frame {
        let base = ctx.style().visuals.panel_fill;
        let fill = egui::Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), 205);
        egui::Frame::window(&ctx.style())
            .fill(fill)
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(10))
    }
}

impl eframe::App for PlotDigitizerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_dropped_files(ctx);

        if !ctx.wants_keyboard_input()
            && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V))
        {
            self.paste_clipboard(ctx);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                self.render_canvas(ctx, ui);
            });

        let screen_rect = ctx.screen_rect();
        let panel_frame = Self::floating_panel_frame(ctx);
        let bottom_bar_w = 500.0_f32.min((screen_rect.width() - 20.0).max(200.0));
        let sidebar_max_h = (screen_rect.height() - 175.0).max(140.0);

        egui::Area::new(egui::Id::new("bottom_bar"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -10.0))
            .show(ctx, |ui| {
                panel_frame.show(ui, |ui| {
                    ui.set_width(bottom_bar_w);
                    render_bottombar(
                        ui,
                        &mut self.state,
                        &mut self.ui_bufs,
                        &mut self.canvas.preview_export,
                    );
                });
            });

        egui::Area::new(egui::Id::new("sidebar"))
            .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-10.0, 10.0))
            .show(ctx, |ui| {
                panel_frame.show(ui, |ui| {
                    ui.set_width(244.0);
                    ui.set_max_height(sidebar_max_h);
                    match render_sidebar(ui, &mut self.state, &mut self.ui_bufs) {
                        SidebarAction::None => {}
                        SidebarAction::OpenImage(path) => self.load_image_file(ctx, &path),
                        SidebarAction::PasteClipboard => self.paste_clipboard(ctx),
                        SidebarAction::ToggleInvertBg => self.toggle_invert_bg(ctx),
                    }
                });
            });
    }
}
