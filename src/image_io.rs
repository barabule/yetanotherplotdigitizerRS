use std::path::{Path, PathBuf};

use eframe::egui;

pub struct DecodedImage {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

pub fn decode_image_bytes(bytes: &[u8]) -> Result<DecodedImage, String> {
    let format = image::guess_format(bytes)
        .map_err(|e| format!("Unsupported image format (only PNG and JPEG are supported): {e}"))?;
    match format {
        image::ImageFormat::Png | image::ImageFormat::Jpeg => {}
        other => {
            return Err(format!(
                "Unsupported image format {other:?} (only PNG and JPEG are supported)"
            ));
        }
    }

    let dyn_img = image::load_from_memory_with_format(bytes, format)
        .map_err(|e| format!("Failed to decode image: {e}"))?;
    let rgba = dyn_img.to_rgba8();
    let width = rgba.width() as usize;
    let height = rgba.height() as usize;
    Ok(DecodedImage {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

pub fn load_image_from_path(path: &Path) -> Result<DecodedImage, String> {
    let bytes = std::fs::read(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    decode_image_bytes(&bytes)
}

pub fn open_image_dialog(default_dir: Option<&Path>) -> Option<PathBuf> {
    let mut dialog = rfd::FileDialog::new().add_filter("Images (PNG, JPEG)", &["png", "jpg", "jpeg"]);
    if let Some(dir) = default_dir.filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.pick_file()
}

pub fn paste_clipboard_image() -> Result<DecodedImage, String> {
    let mut clipboard = arboard::Clipboard::new()
        .map_err(|e| format!("Clipboard unavailable: {e}"))?;
    let img_data = clipboard
        .get_image()
        .map_err(|_| "No image found in clipboard".to_string())?;
    Ok(DecodedImage {
        rgba: img_data.bytes.into_owned(),
        width: img_data.width,
        height: img_data.height,
    })
}

pub fn upload_image_texture(
    ctx: &egui::Context,
    rgba: &[u8],
    width: usize,
    height: usize,
    invert: bool,
) -> egui::TextureHandle {
    let color_image = if invert {
        let mut inv = rgba.to_vec();
        for px in inv.chunks_exact_mut(4) {
            px[0] = 255 - px[0];
            px[1] = 255 - px[1];
            px[2] = 255 - px[2];
        }
        egui::ColorImage::from_rgba_unmultiplied([width, height], &inv)
    } else {
        egui::ColorImage::from_rgba_unmultiplied([width, height], rgba)
    };
    ctx.load_texture("plot_image", color_image, egui::TextureOptions::LINEAR)
}
