use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use crate::curves::{CurveData, ScaleType, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Tab,
    Space,
    Semicolon,
}

impl ExportFormat {
    pub const ALL: [Self; 4] = [Self::Csv, Self::Tab, Self::Space, Self::Semicolon];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Csv => "CSV (,)",
            Self::Tab => "Tab (\\t)",
            Self::Space => "Space ( )",
            Self::Semicolon => "Semicolon (;)",
        }
    }

    pub const fn extension(self) -> &'static str {
        match self {
            Self::Csv => ".csv",
            Self::Tab | Self::Space | Self::Semicolon => ".txt",
        }
    }

    pub const fn delimiter(self) -> char {
        match self {
            Self::Csv => ',',
            Self::Tab => '\t',
            Self::Space => ' ',
            Self::Semicolon => ';',
        }
    }

    pub const fn filter_ext(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Tab | Self::Space | Self::Semicolon => "txt",
        }
    }
}

pub fn normalize_header_name(name: &str, format: ExportFormat) -> String {
    match format {
        ExportFormat::Tab | ExportFormat::Space => {
            name.trim().split_whitespace().collect::<Vec<_>>().join("_")
        }
        ExportFormat::Csv | ExportFormat::Semicolon => name.to_string(),
    }
}

pub fn transform_axis(
    coords: &[f64],
    source: (f64, f64),
    target: (f64, f64),
    scale_type: ScaleType,
) -> Result<Vec<f64>, String> {
    let (src1, src2) = source;
    let (dst1, dst2) = target;
    let denom = src2 - src1;
    if denom == 0.0 {
        return Ok(vec![dst1; coords.len()]);
    }
    match scale_type {
        ScaleType::Linear => {
            let s = (dst2 - dst1) / denom;
            Ok(coords.iter().map(|&c| (c - src1) * s + dst1).collect())
        }
        ScaleType::Log => {
            if dst1 <= 0.0 || dst2 <= 0.0 {
                return Err(
                    "Both target coordinates must be positive for logarithmic scaling!".to_string(),
                );
            }
            let l1 = dst1.ln();
            let l2 = dst2.ln();
            let s = (l2 - l1) / denom;
            Ok(coords.iter().map(|&c| ((c - src1) * s + l1).exp()).collect())
        }
    }
}

pub fn transform_pts(
    pts: &[Vec2],
    source: (f64, f64, f64, f64),
    plot_range: [f64; 4],
    scale_type: [ScaleType; 2],
) -> Result<Vec<[f64; 2]>, String> {
    let xs_in: Vec<f64> = pts.iter().map(|p| p.x).collect();
    let ys_in: Vec<f64> = pts.iter().map(|p| p.y).collect();
    let xs_out = transform_axis(&xs_in, (source.0, source.1), (plot_range[0], plot_range[1]), scale_type[0])?;
    let ys_out = transform_axis(&ys_in, (source.2, source.3), (plot_range[2], plot_range[3]), scale_type[1])?;
    Ok(xs_out.into_iter().zip(ys_out).map(|(x, y)| [x, y]).collect())
}

pub fn img_x_to_out_x(
    x_img: f64,
    scale_rect: &[Vec2; 4],
    plot_range: &[f64; 4],
    scale_type_x: ScaleType,
) -> f64 {
    let x1_img = scale_rect[0].x;
    let x2_img = scale_rect[1].x;
    let x1_out = plot_range[0];
    let x2_out = plot_range[1];
    if x1_img == x2_img {
        return x1_out;
    }
    match scale_type_x {
        ScaleType::Log => {
            if x1_out <= 0.0 || x2_out <= 0.0 {
                return f64::NAN;
            }
            let lx1 = x1_out.ln();
            let lx2 = x2_out.ln();
            ((x_img - x1_img) * (lx2 - lx1) / (x2_img - x1_img) + lx1).exp()
        }
        ScaleType::Linear => (x_img - x1_img) * (x2_out - x1_out) / (x2_img - x1_img) + x1_out,
    }
}

pub fn out_x_to_img_x(
    x_out: f64,
    scale_rect: &[Vec2; 4],
    plot_range: &[f64; 4],
    scale_type_x: ScaleType,
) -> f64 {
    let x1_img = scale_rect[0].x;
    let x2_img = scale_rect[1].x;
    let x1_out = plot_range[0];
    let x2_out = plot_range[1];
    match scale_type_x {
        ScaleType::Log => {
            if x1_out <= 0.0 || x2_out <= 0.0 || x_out <= 0.0 {
                return x1_img;
            }
            let lx1 = x1_out.ln();
            let lx2 = x2_out.ln();
            if lx1 == lx2 {
                return x1_img;
            }
            (x_out.ln() - lx1) * (x2_img - x1_img) / (lx2 - lx1) + x1_img
        }
        ScaleType::Linear => {
            if x1_out == x2_out {
                return x1_img;
            }
            (x_out - x1_out) * (x2_img - x1_img) / (x2_out - x1_out) + x1_img
        }
    }
}

pub fn export_curves(
    all_curves: &[CurveData],
    scale_rect: &[Vec2; 4],
    plot_range: [f64; 4],
    scale_type: [ScaleType; 2],
    n: usize,
    format: ExportFormat,
    export_folder: Option<&Path>,
    sample_horizontal: bool,
    sync_x: Option<(f64, f64)>,
    sync_filename: Option<&Path>,
    sync_single_file: bool,
) -> Result<(), String> {
    let ext = format.extension();
    let delim = format.delimiter();
    let source = (
        scale_rect[0].x,
        scale_rect[1].x,
        scale_rect[2].y,
        scale_rect[3].y,
    );

    let xs_img: Option<Vec<f64>> = sync_x.map(|(x_min, x_max)| {
        let n = n.max(2);
        (0..n)
            .map(|i| x_min + (x_max - x_min) * (i as f64) / ((n - 1) as f64))
            .collect()
    });

    if let Some(xs_img) = &xs_img {
        if sync_single_file {
            let n = xs_img.len();
            let ncurves = all_curves.len();
            let mut columns: Vec<Vec<f64>> = vec![Vec::with_capacity(n); 1 + ncurves];
            let mut header = Vec::with_capacity(1 + ncurves);
            header.push("X".to_string());

            for (k, cd) in all_curves.iter().enumerate() {
                let mut data = cd.sample_at_x(xs_img, 20);
                for (pt, &x) in data.iter_mut().zip(xs_img.iter()) {
                    pt.x = x;
                }
                let tdata = transform_pts(&data, source, plot_range, scale_type)?;
                if k == 0 {
                    columns[0].extend(tdata.iter().map(|r| r[0]));
                }
                columns[1 + k].extend(tdata.iter().map(|r| r[1]));
                header.push(normalize_header_name(&cd.name, format));
            }

            let out_path: PathBuf = match sync_filename {
                Some(p) => {
                    if p.extension().is_none() {
                        let mut s = p.as_os_str().to_os_string();
                        s.push(ext);
                        PathBuf::from(s)
                    } else {
                        p.to_path_buf()
                    }
                }
                None => match export_folder {
                    Some(dir) => dir.join(format!("exported_curves{ext}")),
                    None => PathBuf::from(format!("exported_curves{ext}")),
                },
            };

            let file = File::create(&out_path)
                .map_err(|e| format!("Failed to create {}: {e}", out_path.display()))?;
            let mut w = BufWriter::new(file);

            for (i, h) in header.iter().enumerate() {
                if i > 0 {
                    write!(w, "{delim}").map_err(|e| e.to_string())?;
                }
                write!(w, "{h}").map_err(|e| e.to_string())?;
            }
            writeln!(w).map_err(|e| e.to_string())?;

            for row in 0..n {
                for col in 0..(1 + ncurves) {
                    if col > 0 {
                        write!(w, "{delim}").map_err(|e| e.to_string())?;
                    }
                    write!(w, "{}", columns[col][row]).map_err(|e| e.to_string())?;
                }
                writeln!(w).map_err(|e| e.to_string())?;
            }
            return Ok(());
        }
    }

    for cd in all_curves {
        let filename = format!("{}{}", cd.name, ext);
        let out_path = match export_folder {
            Some(dir) => dir.join(filename),
            None => PathBuf::from(filename),
        };
        let data = match &xs_img {
            Some(xs) => {
                let mut pts = cd.sample_at_x(xs, 20);
                for (pt, &x) in pts.iter_mut().zip(xs.iter()) {
                    pt.x = x;
                }
                pts
            }
            None => cd.sample(n, !sample_horizontal, 100),
        };
        let tdata = transform_pts(&data, source, plot_range, scale_type)?;

        let file = File::create(&out_path)
            .map_err(|e| format!("Failed to create {}: {e}", out_path.display()))?;
        let mut w = BufWriter::new(file);
        for row in tdata {
            writeln!(w, "{}{delim}{}", row[0], row[1]).map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curves::{CurveType, overlap_x_bounds};
    use crate::state::default_scale_markers;
    use std::fs;

    #[test]
    fn linear_and_log_transforms() {
        let pts = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(5.0, 5.0),
            Vec2::new(10.0, 10.0),
        ];
        let lin = transform_pts(
            &pts,
            (0.0, 10.0, 0.0, 10.0),
            [100.0, 200.0, -1.0, 1.0],
            [ScaleType::Linear, ScaleType::Linear],
        )
        .unwrap();
        assert!((lin[0][0] - 100.0).abs() < 1e-9 && (lin[0][1] - -1.0).abs() < 1e-9);
        assert!((lin[1][0] - 150.0).abs() < 1e-9 && (lin[1][1] - 0.0).abs() < 1e-9);
        assert!((lin[2][0] - 200.0).abs() < 1e-9 && (lin[2][1] - 1.0).abs() < 1e-9);

        let log_t = transform_pts(
            &pts,
            (0.0, 10.0, 0.0, 10.0),
            [1.0, 100.0, 10.0, 1000.0],
            [ScaleType::Log, ScaleType::Log],
        )
        .unwrap();
        assert!((log_t[0][0] - 1.0).abs() < 1e-9 && (log_t[0][1] - 10.0).abs() < 1e-9);
        assert!((log_t[1][0] - 10.0).abs() < 1e-9 && (log_t[1][1] - 100.0).abs() < 1e-9);
        assert!((log_t[2][0] - 100.0).abs() < 1e-9 && (log_t[2][1] - 1000.0).abs() < 1e-9);
    }

    #[test]
    fn round_trip_img_out_x() {
        let sr = [
            Vec2::new(10.0, 0.0),
            Vec2::new(110.0, 0.0),
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 100.0),
        ];
        assert!((img_x_to_out_x(60.0, &sr, &[0.0, 50.0, 0.0, 1.0], ScaleType::Linear) - 25.0).abs() < 1e-9);
        assert!((out_x_to_img_x(25.0, &sr, &[0.0, 50.0, 0.0, 1.0], ScaleType::Linear) - 60.0).abs() < 1e-9);
        assert!((img_x_to_out_x(60.0, &sr, &[1.0, 100.0, 1.0, 10.0], ScaleType::Log) - 10.0).abs() < 1e-9);
        assert!((out_x_to_img_x(10.0, &sr, &[1.0, 100.0, 1.0, 10.0], ScaleType::Log) - 60.0).abs() < 1e-9);
    }

    #[test]
    fn default_scale_markers_top_is_larger_y() {
        let def_sr = default_scale_markers(100, 100);
        let src = (def_sr[0].x, def_sr[1].x, def_sr[2].y, def_sr[3].y);
        let res = transform_pts(
            &[Vec2::new(50.0, 20.0), Vec2::new(50.0, 80.0)],
            src,
            [0.0, 1.0, 0.0, 1.0],
            [ScaleType::Linear, ScaleType::Linear],
        )
        .unwrap();
        assert!(res[0][1] > res[1][1]);
    }

    #[test]
    fn standard_and_sync_export_files() {
        let dir = std::env::temp_dir().join(format!("yapd_test_{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();

        let cd = CurveData::from_bbox((0.0, 10.0, 0.0, 10.0), "out_curve", [0.0, 1.0, 0.0], CurveType::Bezier, 8.0);
        let sr = default_scale_markers(100, 100);
        export_curves(
            &[cd],
            &sr,
            [0.0, 1.0, 0.0, 1.0],
            [ScaleType::Linear, ScaleType::Linear],
            10,
            ExportFormat::Csv,
            Some(&dir),
            false,
            None,
            None,
            false,
        )
        .unwrap();
        assert!(dir.join("out_curve.csv").is_file());

        let cd1 = CurveData::from_bbox((0.0, 10.0, 0.0, 10.0), "Curve 1", [1.0, 0.0, 0.0], CurveType::Bezier, 8.0);
        let cd2 = CurveData::from_bbox((2.0, 8.0, 0.0, 10.0), "Curve  2", [0.0, 0.0, 1.0], CurveType::Linear, 8.0);
        let (lo, hi) = overlap_x_bounds(&[cd1.clone(), cd2.clone()]);
        assert!(lo < hi);

        let sr_sync = [
            Vec2::new(0.0, 0.0),
            Vec2::new(10.0, 0.0),
            Vec2::new(5.0, 0.0),
            Vec2::new(5.0, 10.0),
        ];
        export_curves(
            &[cd1.clone(), cd2.clone()],
            &sr_sync,
            [0.0, 100.0, 0.0, 10.0],
            [ScaleType::Linear, ScaleType::Linear],
            15,
            ExportFormat::Csv,
            Some(&dir),
            false,
            Some((lo + 0.5, hi - 0.5)),
            None,
            true,
        )
        .unwrap();
        let csv_content = fs::read_to_string(dir.join("exported_curves.csv")).unwrap();
        let lines: Vec<&str> = csv_content.lines().collect();
        assert_eq!(lines.len(), 16);
        assert_eq!(lines[0], "X,Curve 1,Curve  2");
        assert_eq!(lines[1].split(',').count(), 3);

        export_curves(
            &[cd1.clone(), cd2.clone()],
            &sr_sync,
            [0.0, 100.0, 0.0, 10.0],
            [ScaleType::Linear, ScaleType::Linear],
            10,
            ExportFormat::Space,
            Some(&dir),
            false,
            Some((lo + 0.5, hi - 0.5)),
            None,
            true,
        )
        .unwrap();
        let txt_content = fs::read_to_string(dir.join("exported_curves.txt")).unwrap();
        let tlines: Vec<&str> = txt_content.lines().collect();
        assert_eq!(tlines.len(), 11);
        assert_eq!(tlines[0], "X Curve_1 Curve_2");

        let custom_fn = dir.join("my_sync_out");
        export_curves(
            &[cd1.clone(), cd2.clone()],
            &sr_sync,
            [0.0, 100.0, 0.0, 10.0],
            [ScaleType::Linear, ScaleType::Linear],
            5,
            ExportFormat::Csv,
            None,
            false,
            Some((lo + 0.5, hi - 0.5)),
            Some(&custom_fn),
            true,
        )
        .unwrap();
        assert!(dir.join("my_sync_out.csv").is_file());

        let multi_dir = dir.join("sync_multi");
        fs::create_dir_all(&multi_dir).unwrap();
        export_curves(
            &[cd1, cd2],
            &sr_sync,
            [0.0, 100.0, 0.0, 10.0],
            [ScaleType::Linear, ScaleType::Linear],
            6,
            ExportFormat::Csv,
            Some(&multi_dir),
            false,
            Some((lo + 0.5, hi - 0.5)),
            None,
            false,
        )
        .unwrap();
        let f1 = fs::read_to_string(multi_dir.join("Curve 1.csv")).unwrap();
        let f2 = fs::read_to_string(multi_dir.join("Curve  2.csv")).unwrap();
        let rows1: Vec<&str> = f1.lines().collect();
        let rows2: Vec<&str> = f2.lines().collect();
        assert_eq!(rows1.len(), 6);
        assert_eq!(rows2.len(), 6);
        for (r1, r2) in rows1.iter().zip(rows2.iter()) {
            let x1 = r1.split(',').next().unwrap();
            let x2 = r2.split(',').next().unwrap();
            assert_eq!(x1, x2);
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
