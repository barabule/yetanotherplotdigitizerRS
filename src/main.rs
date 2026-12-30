mod curves;
mod export;
mod state;

use eframe::egui;

const DEFAULT_IMAGE_BYTES: &[u8] = include_bytes!("../julia/assets/example_raster_plot.jpg");

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("YetAnotherPlotDigitizer")
            .with_inner_size([1150.0, 780.0]),
        ..Default::default()
    };

    eframe::run_native(
        "YetAnotherPlotDigitizer",
        options,
        Box::new(|cc| Ok(Box::new(PlotDigitizerApp::new(cc)))),
    )
}

struct PlotDigitizerApp {
    texture: Option<egui::TextureHandle>,
    img_size: [usize; 2],
    status: String,
}

impl PlotDigitizerApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut app = Self {
            texture: None,
            img_size: [640, 480],
            status: "Initialized".to_string(),
        };
        app.load_default_image(&cc.egui_ctx);
        app
    }

    fn load_default_image(&mut self, ctx: &egui::Context) {
        match image::load_from_memory(DEFAULT_IMAGE_BYTES) {
            Ok(dyn_img) => {
                let rgba = dyn_img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                self.texture = Some(ctx.load_texture(
                    "plot_image",
                    color_image,
                    egui::TextureOptions::LINEAR,
                ));
                self.img_size = size;
                self.status = format!("Loaded example_raster_plot.jpg ({}x{})", size[0], size[1]);
            }
            Err(err) => {
                self.status = format!("Failed to decode default image: {err}");
            }
        }
    }
}

impl eframe::App for PlotDigitizerApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::bottom("bottom_bar")
            .exact_height(40.0)
            .show(ctx, |ui| {
                ui.centered_and_justified(|ui| {
                    ui.label(format!("Status: {}", self.status));
                });
            });

        egui::SidePanel::right("sidebar")
            .exact_width(260.0)
            .resizable(false)
            .show(ctx, |ui| {
                ui.heading("YetAnotherPlotDigitizer");
                ui.separator();
                ui.label(format!("Image: {}x{}", self.img_size[0], self.img_size[1]));
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            if let Some(tex) = &self.texture {
                let avail = ui.available_size();
                let img_w = self.img_size[0] as f32;
                let img_h = self.img_size[1] as f32;
                let scale = ((avail.x * 0.95) / img_w).min((avail.y * 0.95) / img_h);
                let display_size = egui::vec2(img_w * scale, img_h * scale);
                ui.centered_and_justified(|ui| {
                    ui.image(egui::load::SizedTexture::new(tex.id(), display_size));
                });
            }
        });
    }
}
