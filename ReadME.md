# YetAnotherPlotDigitizer

## Overview
* A Rust port of the original [Julia YetAnotherPlotDigitizer](julia/ReadME.md) application.
* Yet another plot digitizer, built around cubic Bézier curves and smooth spline interpolations instead of just raw point lists.
* Transforms digitized curves from image pixel space into calibrated plot coordinates (linear or logarithmic).
* Powered by **Rust + `egui` / `eframe`** (`glow` OpenGL backend) for a single-binary native desktop app with fast startup, low memory footprint, and responsive 60+ fps interaction.

## Building & Running

Requires a Rust toolchain (edition 2024, `rustc` 1.85+ recommended, installed via [rustup](https://rustup.rs/)).

### Linux
1. Build and run in release mode:
```bash
cargo run --release
```
2. Or build the standalone binary (`target/release/yetanotherplotdigitizer`):
```bash
cargo build --release
```
3. Run the unit test suite:
```bash
cargo test
```
*(Note: On Debian/Ubuntu, building `eframe`/`rfd` from source may require standard windowing/dialog dev libraries such as `libgtk-3-dev`, `libxkbcommon-dev`, `libwayland-dev`, `libxcb-render0-dev`, `libxcb-shape0-dev`, `libxcb-xfixes0-dev`, and `pkg-config`.)*

### Windows

#### Native build on Windows
With the MSVC Rust toolchain installed:
```powershell
cargo build --release
```
The executable is generated at `target\release\yetanotherplotdigitizer.exe`.

#### Cross-compiling from Linux
Using the GNU target (`mingw-w64`):
```bash
rustup target add x86_64-pc-windows-gnu
# Ensure mingw-w64 (x86_64-w64-mingw32-gcc) is installed, then:
cargo build --release --target x86_64-pc-windows-gnu
```
The Windows executable is generated at `target/x86_64-pc-windows-gnu/release/yetanotherplotdigitizer.exe`.

*(Alternatively, using [`cargo-xwin`](https://github.com/rust-cross/cargo-xwin) with the MSVC target: `cargo xwin build --release --target x86_64-pc-windows-msvc`.)*

## First Steps
* Load any **PNG** or **JPEG** image via **Open Image...**, by dragging and dropping the file onto the window, or by pasting a screenshot from the clipboard using **`Ctrl+V`** or the **Paste Image (Ctrl+V)** button in the sidebar (via `arboard`).
* The dominant background color is automatically detected on load, and two 10-color CIELAB perceptual palettes (for the normal and inverted backgrounds) are generated.
* Press **`b`** (or toggle **Invert image (b)** in the sidebar) to invert only the background image for better contrast without changing the app UI.
* **Navigation:** Scroll wheel zooms toward the cursor, **RMB** drag pans, **Ctrl + LMB** resets zoom to fit, and resizing the window automatically re-centers and fits the image.

## Scale Markers & Calibration
* Four draggable scale markers are shown on the image: **`X1`, `X2`** (red, with vertical dashed guide lines) and **`Y1`, `Y2`** (green, with horizontal dashed guide lines).
* Scale markers are constrained within the image bounds.
* Set the output values for `X1`, `X2`, `Y1`, `Y2` in their sidebar inputs (press **Enter** or defocus to apply) and toggle **Log X** / **Log Y** for logarithmic axes (requires strictly positive values).
* Check **Freeze scale markers** to lock the markers against accidental movement.
* **Scale-line sticking:** Each of `X1`, `X2`, `Y1`, `Y2` has a **Snap** checkbox next to its input box. When enabled, dragging a curve control point across that scale line stops it cleanly on the line (allowing it to slide along the line) until dragged far enough away to unstick.

## Curve Editing
* A 1-segment cubic Bézier curve is created by default; drag control points and handles with **LMB**.
* **Hotkeys** (when hovering the canvas):
  * **`a`** — add a control point / segment
  * **`d`** — delete the closest control point / segment (minimum points preserved)
  * **`s`** — toggle smooth vs. sharp control point (Bézier only)
  * **`b`** — invert the background image
* **Curve types:** Switch any curve between **Bezier**, **Linear**, **Akima**, **PCHIP**, **CubicSpline**, **QuadraticSpline**, **Constant**, **SmoothedConstant**, and **NearestNeighbor**.

## Curve Management & Styling
* Select, add, or remove curves in the **Curves** panel. Each entry in the curve selector displays a legend-style swatch showing its color, thickness, and the current plot background.
* Rename the active curve (press **Enter** or defocus), pick a color from the 2-row background-aware perceptual palette or the custom color picker, and adjust its **linewidth** (`1.0–20.0 px`).

## Export
* Choose the number of exported **Points**, output delimiter (**CSV**, **Tab**, **Space**, **Semicolon**), and click **Export**.
* Clicking **Export** opens a native file/folder dialog (via `rfd`), defaulting to the loaded image's folder.
* **Standard export:** Prompts for an output folder and exports one file per curve, sampled uniformly in arclength by default, or uniformly in X when **Sample in X** is checked.
* **Synchronized X export (`Sync X`):**
  * Prompts for a single output filename and exports all curves into that combined file with `X` in column 1 and each curve's `Y` values in columns `2..N+1`, complete with a header row.
  * Two draggable vertical **`xmin` / `xmax`** lines appear on the canvas, linked bidirectionally with the **`xmin` / `xmax`** output-unit textboxes and clamped to the maximum overlapping X interval of all curves.
  * For **Tab** and **Space** delimited exports, whitespace in curve names is normalized to `_` in the header row.
