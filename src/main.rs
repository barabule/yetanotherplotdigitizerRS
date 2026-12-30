mod app;
mod canvas;
mod curves;
mod export;
mod image_io;
mod state;
mod ui;

use eframe::egui;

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
        Box::new(|cc| Ok(Box::new(app::PlotDigitizerApp::new(cc)))),
    )
}
