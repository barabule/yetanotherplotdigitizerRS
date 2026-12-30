# YetAnotherPlotDigitizer: Rust + egui Rewrite Plan

This document outlines the staged plan to rewrite the Julia application in [`julia/`](../julia/) into a pure Rust + `egui`/`eframe` desktop application that cross-compiles cleanly to Windows.

---

## Existing Julia Architecture Summary

- `julia/src/typedefs.jl`: `ScaleType` (`linear`/`log`), `CubicBezierCurve` (`3k + 1` points with per-control-point `is_smooth` flags), segment add/delete, handle/CP movement, smoothness toggling, and closest-point/segment queries.
- `julia/src/bezier.jl`: Cubic Bézier evaluation, piecewise sampling, arc-length LUT sampling, and horizontal (`X`) LUT sampling.
- `julia/src/interpolation_curves.jl`: 8 non-Bézier curve types (`Linear`, `Akima`, `PCHIP`, `CubicSpline` via Thomas tridiagonal solver, `QuadraticSpline`, `Constant`, `SmoothedConstant`, `NearestNeighbor`), sorted-X enforcement, and arc-length/X sampling.
- `julia/src/curvedata.jl`: Unified `CurveData` wrapper (`name`, `color`, `width`, `curve`), allocation-free `eval_curve!`, `sample_curve`, `sample_curve_at_x`, and `overlap_x_bounds`.
- `julia/src/export.jl`: `AppState`, dominant background detection (`detect_dominant_bg`), 10-color normal/inverted perceptual palettes (`make_bg_palettes`), linear/log coordinate transforms, scale-line sticking (`apply_scale_stick`), and standard / `Sync X` delimited export.
- `julia/src/gui.jl`: `CImGui` + GLFW + OpenGL frontend: canvas pan/zoom/fit, drag-and-drop, clipboard paste, background inversion, custom `ImDrawList` rendering (haloed markers, dashed scale lines, `xmin`/`xmax` sync lines, export preview crosses), sidebar, and bottom export bar.

---

## Recommended Rust Crate Stack

- **GUI & 2D Drawing:** `eframe` + `egui` (using the default `glow` backend for lightweight cross-compilation to Windows). Use `egui::Painter` directly on a custom canvas widget so rendering maps 1:1 to `gui.jl`'s `ImDrawList` primitives (images, polylines, dashed lines, circles/diamonds/crosses with halos, and custom pan/zoom).
- **Images:** `image` (with `png` and `jpeg` features) for decoding PNG/JPEG into RGBA8 buffers uploaded to `egui::TextureHandle`.
- **Native File Dialogs:** `rfd` for Open Image, Save File (`Sync X`), and Pick Folder (standard export).
- **Clipboard Image Paste:** `arboard` (`Clipboard::get_image()`) for cross-platform Linux (X11/Wayland) and Windows clipboard image paste without shelling out to external tools.
- **Drag & Drop:** Built into `egui` via `ctx.input(|i| i.raw.dropped_files)`.
- **Perceptual Palettes:** A small pure-Rust OKLab/CIELAB greedy farthest-point sampler (replacing `Colors.distinguishable_colors`).

---

## Staged Rewrite Plan

### Stage 1: Project Setup & Windows Cross-Compilation Pipeline
- Update `Cargo.toml` with `eframe`, `image`, `rfd`, and `arboard`.
- Set up the Windows cross-compilation target (`x86_64-pc-windows-gnu` with `mingw-w64`, or `x86_64-pc-windows-msvc` via `cargo-xwin`).
- Create a minimal `eframe` window in `src/main.rs` (loading or embedding `julia/assets/example_raster_plot.jpg` as the default startup image).
- Verify both `cargo run` (Linux) and `cargo build --release --target <windows-target>` (Windows `.exe`) succeed.

### Stage 2: Core Math & Curve Engine (`src/curves/`)
- **`ScaleType` & `Curve` enum:** Replace Julia's `AbstractCurve` hierarchy with a Rust `enum Curve` (`Bezier(CubicBezierCurve)` | `Interpolation(InterpolationCurve)`), plus `CurveType` (all 9 variants) and `CurveData` (`name`, `color: [f32; 3]`, `width: f32`, `curve: Curve`).
- **`CubicBezierCurve`:** Port `add_segment`, `remove_control_point`, `delete_closest_segment`, `move_cp`, `move_handle` (preserving opposite handle length when smooth), `toggle_smoothness`, `eval_curve_into` (reusable buffer), and arc-length / horizontal LUT sampling.
- **`InterpolationCurve`:** Port all 8 interpolators (`Linear`, `Akima`, `PCHIP`, `CubicSpline`, `QuadraticSpline`, `Constant`, `SmoothedConstant`, `NearestNeighbor`), sorted-X validation/clamping (`make_valid`, `move_itp`), and `eval_pts` / `eval_pts_arclen` / `sample_at_x`.
- **Unit tests:** Port the curve and interpolation tests from `julia/test/runtests.jl` into Rust `#[cfg(test)]` modules.

### Stage 3: Application State, Palettes & Export (`src/state.rs`, `src/export.rs`)
- **`AppState`:** Port `scale_rect` (`[X1, X2, Y1, Y2]`), `scale_type`, `scale_stick`, `plot_range`, `freeze_scale`, `all_curves`, `edited_curve_id`, `num_export`, `export_format` (`Csv`, `Tab`, `Space`, `Semicolon`), `export_horizontal`, `sync_export`, `sync_x_img`, `export_folder`, `status_text`, and camera state (`cam_offset`, `cam_zoom`).
- **Color & BG analysis:** Port `detect_dominant_bg` (strided 5-bit/channel RGB histogram) and `make_bg_palettes` (10-color normal + inverted palettes).
- **Transforms & Export:** Port `transform_pts`, `img_x_to_out_x`, `out_x_to_img_x`, `apply_scale_stick`, `clamp_sync_bounds`, and `export_curves` (both per-curve files and `Sync X` combined file with `normalize_header_name`).
- **Unit tests:** Port the `Transforms & Export` and `AppState` tests from `julia/test/runtests.jl`.

### Stage 4: `eframe` Shell, Image I/O & Canvas Navigation (`src/app.rs`, `src/image_io.rs`)
- Set up the 3-pane layout: central canvas, right sidebar (`~260 px`), and bottom export bar (`~148 px`).
- Implement PNG/JPEG loading from:
  1. Native Open File dialog (`rfd::FileDialog`)
  2. OS Drag & Drop (`raw.dropped_files`)
  3. Clipboard paste (`Ctrl+V` / button via `arboard`)
- Manage GPU texture upload (`ctx.load_texture`) and `invert_bg` toggling (`b` key or checkbox).
- Implement canvas camera controls: auto-fit on image load/resize, scroll-wheel zoom toward cursor (`0.05..=50.0`), RMB drag pan, and `Ctrl + LMB` reset to fit.

### Stage 5: Interactive Canvas Overlays & Curve Editing (`src/canvas.rs`)
- Draw background image, inactive curves, and active curve (reusing an `eval_buf: Vec<Pos2>`).
- Draw Bézier handle lines and smooth (circle) / sharp (diamond) control points with adaptive-contrast halos and hover/drag highlighting.
- Draw scale markers (`X1`/`X2` red vertical dashed lines, `Y1`/`Y2` green horizontal dashed lines), `Sync X` cyan `xmin`/`xmax` lines, `Preview` export crosses, and the top hotkey help banner.
- Implement hit-testing and dragging in priority order: `scale_rect` (unless frozen) → `sync_x` lines → active curve points/handles (with `apply_scale_stick`).
- Wire canvas hotkeys (when no text input has focus): `a` (add), `d` (delete), `s` (toggle sharp/smooth), `b` (invert bg).

### Stage 6: Sidebar, Bottom Export Bar & Native Export Dialogs (`src/ui.rs`)
- **Sidebar:** `Freeze scale markers`, `X1/X2/Y1/Y2` text inputs + `Snap` checkboxes + tooltips, `Log X` / `Log Y`, `Invert image (b)`, `Open Image` / `Paste Image (Ctrl+V)`, curve selector combo with legend-style swatches, `Add Curve` / `Remove`, curve name input, 2-row palette buttons, RGB color picker, linewidth slider (`1.0..=20.0 px`), and `Curve type` dropdown.
- **Bottom bar:** `Points` input, delimiter dropdown, `Sync X` / `Sample in X`, `Preview` toggle, bidirectional `xmin`/`xmax` inputs, `Export` button (`rfd::FileDialog::save_file` for `Sync X`, `rfd::FileDialog::pick_folder` for standard), and centered status line.

### Stage 7: Verification & Cross-Compilation Polish
- Run `cargo test` to verify all curve math, coordinate transform, scale-sticking, and export tests pass.
- Build the Windows release binary and test on Windows (or Wine) to verify native file dialogs, drag-and-drop, clipboard paste, DPI scaling, and exported file formatting.
