pub mod bezier;
pub mod interpolation;

use std::ops::{Add, Mul, Sub};

pub use bezier::{CubicBezierCurve, is_control_point};
pub use interpolation::{InterpolationCurve, make_valid_sorted_x, reset_curve_points};

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    #[inline]
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    #[inline]
    pub fn norm(self) -> f64 {
        self.x.hypot(self.y)
    }

    #[inline]
    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }

    #[inline]
    pub fn normalize(self) -> Self {
        let n = self.norm();
        if n == 0.0 {
            Self::default()
        } else {
            Self::new(self.x / n, self.y / n)
        }
    }
}

impl Add for Vec2 {
    type Output = Self;
    #[inline]
    fn add(self, rhs: Self) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y)
    }
}

impl Sub for Vec2 {
    type Output = Self;
    #[inline]
    fn sub(self, rhs: Self) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y)
    }
}

impl Mul<f64> for Vec2 {
    type Output = Self;
    #[inline]
    fn mul(self, rhs: f64) -> Self {
        Self::new(self.x * rhs, self.y * rhs)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScaleType {
    Linear,
    Log,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CurveType {
    Bezier,
    Linear,
    Akima,
    Pchip,
    CubicSpline,
    QuadraticSpline,
    Constant,
    SmoothedConstant,
    NearestNeighbor,
}

impl CurveType {
    pub const ALL: [CurveType; 9] = [
        Self::Bezier,
        Self::Linear,
        Self::Akima,
        Self::Pchip,
        Self::CubicSpline,
        Self::QuadraticSpline,
        Self::Constant,
        Self::SmoothedConstant,
        Self::NearestNeighbor,
    ];

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Bezier => "Bezier",
            Self::Linear => "Linear",
            Self::Akima => "Akima",
            Self::Pchip => "PCHIP",
            Self::CubicSpline => "CubicSpline",
            Self::QuadraticSpline => "QuadraticSpline",
            Self::Constant => "Constant",
            Self::SmoothedConstant => "SmoothedConstant",
            Self::NearestNeighbor => "NearestNeighbor",
        }
    }

    pub const fn minimum_points(self) -> usize {
        match self {
            Self::Akima | Self::CubicSpline | Self::Pchip => 3,
            Self::Bezier => 4,
            Self::Linear
            | Self::QuadraticSpline
            | Self::Constant
            | Self::SmoothedConstant
            | Self::NearestNeighbor => 2,
        }
    }

    pub const fn has_valid_number_of_points(self, n: usize) -> bool {
        if n < self.minimum_points() {
            return false;
        }
        match self {
            Self::Bezier => (n - 1) % 3 == 0,
            _ => true,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Curve {
    Bezier(CubicBezierCurve),
    Interpolation(InterpolationCurve),
}

impl Curve {
    pub fn from_points(pts: Vec<Vec2>, ct: CurveType, is_smooth: Option<&[bool]>) -> Self {
        if ct == CurveType::Bezier {
            let num_cp = (pts.len().saturating_sub(1)) / 3 + 1;
            let bez = match is_smooth {
                Some(flags) if flags.len() == num_cp => {
                    CubicBezierCurve::new(pts, flags.to_vec())
                }
                _ => CubicBezierCurve::from_points(pts, false)
                    .expect("Bezier curve requires at least 4 points"),
            };
            Self::Bezier(bez)
        } else {
            Self::Interpolation(InterpolationCurve::new(pts, ct))
        }
    }

    pub fn points(&self) -> &[Vec2] {
        match self {
            Self::Bezier(c) => &c.points,
            Self::Interpolation(c) => &c.points,
        }
    }

    pub fn curve_type(&self) -> CurveType {
        match self {
            Self::Bezier(_) => CurveType::Bezier,
            Self::Interpolation(c) => c.kind,
        }
    }

    pub fn smoothness_flags(&self) -> &[bool] {
        match self {
            Self::Bezier(c) => &c.is_smooth,
            Self::Interpolation(_) => &[],
        }
    }

    pub fn add_point(&mut self, pos: Vec2) {
        match self {
            Self::Bezier(c) => {
                let seg_id = c.find_closest_projected_segment(pos);
                c.add_segment(seg_id);
            }
            Self::Interpolation(c) => c.add_point(pos),
        }
    }

    pub fn remove_point(&mut self, pos: Vec2) {
        match self {
            Self::Bezier(c) => c.delete_closest_segment(pos),
            Self::Interpolation(c) => c.remove_point(pos),
        }
    }

    pub fn move_point(&mut self, idx: usize, pos: Vec2) {
        match self {
            Self::Bezier(c) => c.move_point(idx, pos),
            Self::Interpolation(c) => c.move_point(idx, pos),
        }
    }

    pub fn toggle_sharp(&mut self, pos: Vec2) {
        if let Self::Bezier(c) = self {
            let cp_id = c.find_closest_control_point(pos);
            c.toggle_smoothness(cp_id);
        }
    }

    pub fn eval_into(&self, buffer: &mut [Vec2]) {
        match self {
            Self::Bezier(c) => c.eval_into(buffer),
            Self::Interpolation(c) => c.eval_into(buffer),
        }
    }

    #[cfg(test)]
    pub fn eval(&self, samples: usize) -> Vec<Vec2> {
        match self {
            Self::Bezier(c) => c.eval(samples),
            Self::Interpolation(c) => c.eval(samples),
        }
    }

    pub fn sample(&self, samples: usize, arclen: bool, lut_samples: usize) -> Vec<Vec2> {
        match self {
            Self::Bezier(c) => {
                if arclen {
                    c.sample_arclen(samples, lut_samples)
                } else {
                    c.sample_horizontally(samples, lut_samples)
                }
            }
            Self::Interpolation(c) => {
                if arclen {
                    c.eval_arclen(samples, lut_samples)
                } else {
                    c.eval(samples)
                }
            }
        }
    }

    pub fn sample_at_x(&self, xs: &[f64], lut_samples: usize) -> Vec<Vec2> {
        match self {
            Self::Bezier(c) => c.sample_at_x(xs, lut_samples),
            Self::Interpolation(c) => c.sample_at_x(xs),
        }
    }

    pub fn x_bounds(&self) -> (f64, f64) {
        let pts = self.points();
        let x1 = pts.first().map(|p| p.x).unwrap_or(0.0);
        let x2 = pts.last().map(|p| p.x).unwrap_or(0.0);
        if x1 <= x2 { (x1, x2) } else { (x2, x1) }
    }

    pub fn change_type(&self, ct: CurveType) -> Self {
        if ct == self.curve_type() {
            return self.clone();
        }
        let mut pts = self.points().to_vec();
        if !ct.has_valid_number_of_points(pts.len()) {
            reset_curve_points(&mut pts, ct);
        }
        if ct == CurveType::Bezier {
            let num_cp = (pts.len() - 1) / 3 + 1;
            Self::Bezier(CubicBezierCurve::new(pts, vec![false; num_cp]))
        } else {
            make_valid_sorted_x(&mut pts, ct);
            Self::Interpolation(InterpolationCurve::new(pts, ct))
        }
    }
}

#[derive(Debug, Clone)]
pub struct CurveData {
    pub name: String,
    pub color: [f32; 3],
    pub width: f32,
    pub curve: Curve,
}

impl CurveData {
    pub fn new(name: impl Into<String>, color: [f32; 3], width: f32, curve: Curve) -> Self {
        Self {
            name: name.into(),
            color,
            width,
            curve,
        }
    }

    /// Construct a default curve from a bounding box `(xmin, xmax, ymin, ymax)`.
    pub fn from_bbox(
        bbox: (f64, f64, f64, f64),
        name: impl Into<String>,
        color: [f32; 3],
        ct: CurveType,
        width: f32,
    ) -> Self {
        let n = ct.minimum_points();
        let (x1, x2, y1, y2) = bbox;
        let p1 = Vec2::new(0.8 * x1 + 0.2 * x2, 0.8 * y1 + 0.2 * y2);
        let pn = Vec2::new(0.2 * x1 + 0.8 * x2, 0.2 * y1 + 0.8 * y2);

        let mut pts = Vec::with_capacity(n);
        pts.push(p1);
        for i in 1..(n - 1) {
            let t = i as f64 / (n - 1) as f64;
            pts.push(p1 * (1.0 - t) + pn * t);
        }
        pts.push(pn);

        let curve = Curve::from_points(pts, ct, None);
        Self::new(name, color, width, curve)
    }

    pub fn points(&self) -> &[Vec2] {
        self.curve.points()
    }

    pub fn curve_type(&self) -> CurveType {
        self.curve.curve_type()
    }

    pub fn smoothness_flags(&self) -> &[bool] {
        self.curve.smoothness_flags()
    }

    pub fn add_point(&mut self, pos: Vec2) {
        self.curve.add_point(pos);
    }

    pub fn remove_point(&mut self, pos: Vec2) {
        self.curve.remove_point(pos);
    }

    pub fn move_point(&mut self, idx: usize, pos: Vec2) {
        self.curve.move_point(idx, pos);
    }

    pub fn toggle_sharp(&mut self, pos: Vec2) {
        self.curve.toggle_sharp(pos);
    }

    pub fn change_curve_type(&mut self, ct: CurveType) {
        self.curve = self.curve.change_type(ct);
    }

    pub fn eval_into(&self, buffer: &mut [Vec2]) {
        self.curve.eval_into(buffer);
    }

    #[cfg(test)]
    pub fn eval(&self, samples: usize) -> Vec<Vec2> {
        self.curve.eval(samples)
    }

    pub fn sample(&self, samples: usize, arclen: bool, lut_samples: usize) -> Vec<Vec2> {
        self.curve.sample(samples, arclen, lut_samples)
    }

    pub fn sample_at_x(&self, xs: &[f64], lut_samples: usize) -> Vec<Vec2> {
        self.curve.sample_at_x(xs, lut_samples)
    }

    pub fn x_bounds(&self) -> (f64, f64) {
        self.curve.x_bounds()
    }
}

pub fn overlap_x_bounds(curves: &[CurveData]) -> (f64, f64) {
    if curves.is_empty() {
        return (0.0, 0.0);
    }
    let mut lo = f64::NEG_INFINITY;
    let mut hi = f64::INFINITY;
    for cd in curves {
        let (cmin, cmax) = cd.x_bounds();
        lo = lo.max(cmin);
        hi = hi.min(cmax);
    }
    (lo, hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_curve_data_and_conversions() {
        let bbox = (0.0, 10.0, 0.0, 10.0);
        let mut cd = CurveData::from_bbox(bbox, "TestCurve", [1.0, 0.0, 0.0], CurveType::Bezier, 8.0);

        assert_eq!(cd.curve_type(), CurveType::Bezier);
        assert_eq!(cd.points().len(), 4);
        assert_eq!(cd.width, 8.0);

        cd.width = 12.5;
        cd.add_point(Vec2::new(5.0, 5.0));
        assert_eq!(cd.width, 12.5);
        assert_eq!(cd.points().len(), 7);

        cd.move_point(3, Vec2::new(5.0, 6.0));
        assert_eq!(cd.points()[3], Vec2::new(5.0, 6.0));

        let was_smooth = cd.smoothness_flags()[1];
        cd.toggle_sharp(Vec2::new(5.0, 6.0));
        assert_ne!(cd.smoothness_flags()[1], was_smooth);

        cd.remove_point(Vec2::new(5.0, 6.0));
        assert_eq!(cd.points().len(), 4);

        assert!(!cd.eval(50).is_empty());
        assert_eq!(cd.sample(25, true, 100).len(), 25);
        assert_eq!(cd.sample(25, false, 100).len(), 25);

        for &ct in &CurveType::ALL {
            if ct == CurveType::Bezier {
                continue;
            }
            let mut cd_itp = cd.clone();
            cd_itp.change_curve_type(ct);
            assert_eq!(cd_itp.curve_type(), ct);

            let prev_len = cd_itp.points().len();
            cd_itp.add_point(Vec2::new(5.0, 5.5));
            assert_eq!(cd_itp.points().len(), prev_len + 1);

            assert_eq!(cd_itp.eval(30).len(), 30);
            assert_eq!(cd_itp.sample(20, false, 100).len(), 20);
            assert_eq!(cd_itp.sample(20, true, 100).len(), 20);

            let pts_before = cd_itp.points().to_vec();
            cd_itp.toggle_sharp(Vec2::new(5.0, 5.5));
            assert_eq!(cd_itp.points(), pts_before.as_slice());

            cd_itp.change_curve_type(CurveType::Bezier);
            assert_eq!(cd_itp.curve_type(), CurveType::Bezier);
            assert_eq!((cd_itp.points().len() - 1) % 3, 0);
        }
    }

    #[test]
    fn eval_into_matches_endpoints() {
        let bbox = (0.0, 10.0, 0.0, 10.0);
        let mut buf = vec![Vec2::default(); 200];

        let mut cd_bez = CurveData::from_bbox(bbox, "Bez", [1.0, 0.0, 0.0], CurveType::Bezier, 8.0);
        cd_bez.eval_into(&mut buf);
        assert!((buf[0].x - cd_bez.points()[0].x).abs() < 1e-9);
        assert!((buf[0].y - cd_bez.points()[0].y).abs() < 1e-9);
        let last_pt = *cd_bez.points().last().unwrap();
        assert!((buf.last().unwrap().x - last_pt.x).abs() < 1e-9);
        assert!((buf.last().unwrap().y - last_pt.y).abs() < 1e-9);

        cd_bez.move_point(1, Vec2::new(3.5, 4.5));
        assert_eq!(cd_bez.points()[1], Vec2::new(3.5, 4.5));

        for &ct in &CurveType::ALL {
            if ct == CurveType::Bezier {
                continue;
            }
            let mut cd_itp = cd_bez.clone();
            cd_itp.change_curve_type(ct);
            cd_itp.eval_into(&mut buf);
            assert!((buf[0].x - cd_itp.points()[0].x).abs() < 1e-9);
            assert!((buf.last().unwrap().x - cd_itp.points().last().unwrap().x).abs() < 1e-9);

            let x1 = cd_itp.points()[1].x;
            cd_itp.move_point(1, Vec2::new(x1, 5.0));
            assert_eq!(cd_itp.points()[1].y, 5.0);
        }
    }
}
