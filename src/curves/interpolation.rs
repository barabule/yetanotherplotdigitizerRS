use super::{CurveType, Vec2};

#[inline]
fn search_interval(t: &[f64], ti: f64) -> usize {
    // Equivalent to Julia's `clamp(searchsortedlast(t, ti), 1, length(t) - 1)` (0-indexed).
    let idx = t.partition_point(|&x| x <= ti);
    idx.saturating_sub(1).min(t.len().saturating_sub(2))
}

#[inline]
fn eval_hermite(t: &[f64], u: &[f64], d: &[f64], ti: f64) -> f64 {
    if ti <= t[0] {
        return u[0];
    }
    let last = t.len() - 1;
    if ti >= t[last] {
        return u[last];
    }
    let i = search_interval(t, ti);
    let h = t[i + 1] - t[i];
    if h == 0.0 {
        return u[i];
    }
    let s = (ti - t[i]) / h;
    let s2 = s * s;
    let s3 = s2 * s;
    let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
    let h10 = s3 - 2.0 * s2 + s;
    let h01 = -2.0 * s3 + 3.0 * s2;
    let h11 = s3 - s2;
    h00 * u[i] + h10 * h * d[i] + h01 * u[i + 1] + h11 * h * d[i + 1]
}

#[derive(Debug, Clone)]
enum Interpolator {
    Linear {
        u: Vec<f64>,
        t: Vec<f64>,
    },
    Constant {
        u: Vec<f64>,
        t: Vec<f64>,
    },
    SmoothedConstant {
        u: Vec<f64>,
        t: Vec<f64>,
    },
    NearestNeighbor {
        u: Vec<f64>,
        t: Vec<f64>,
    },
    QuadraticSpline {
        u: Vec<f64>,
        t: Vec<f64>,
        b: Vec<f64>,
        c: Vec<f64>,
    },
    CubicSpline {
        u: Vec<f64>,
        t: Vec<f64>,
        d: Vec<f64>,
    },
    Pchip {
        u: Vec<f64>,
        t: Vec<f64>,
        d: Vec<f64>,
    },
    Akima {
        u: Vec<f64>,
        t: Vec<f64>,
        d: Vec<f64>,
    },
}

impl Interpolator {
    fn new(pts: &[Vec2], kind: CurveType) -> Self {
        let t: Vec<f64> = pts.iter().map(|p| p.x).collect();
        let u: Vec<f64> = pts.iter().map(|p| p.y).collect();
        debug_assert!(t.windows(2).all(|w| w[0] <= w[1]), "t must be sorted!");

        match kind {
            CurveType::Linear => Self::Linear { u, t },
            CurveType::Constant => Self::Constant { u, t },
            CurveType::SmoothedConstant => Self::SmoothedConstant { u, t },
            CurveType::NearestNeighbor => Self::NearestNeighbor { u, t },
            CurveType::QuadraticSpline => Self::build_quadratic_spline(u, t),
            CurveType::CubicSpline => Self::build_cubic_spline(u, t),
            CurveType::Pchip => Self::build_pchip(u, t),
            CurveType::Akima => Self::build_akima(u, t),
            CurveType::Bezier => panic!("Bezier is not an InterpolationCurve"),
        }
    }

    fn t(&self) -> &[f64] {
        match self {
            Self::Linear { t, .. }
            | Self::Constant { t, .. }
            | Self::SmoothedConstant { t, .. }
            | Self::NearestNeighbor { t, .. }
            | Self::QuadraticSpline { t, .. }
            | Self::CubicSpline { t, .. }
            | Self::Pchip { t, .. }
            | Self::Akima { t, .. } => t,
        }
    }

    fn u(&self) -> &[f64] {
        match self {
            Self::Linear { u, .. }
            | Self::Constant { u, .. }
            | Self::SmoothedConstant { u, .. }
            | Self::NearestNeighbor { u, .. }
            | Self::QuadraticSpline { u, .. }
            | Self::CubicSpline { u, .. }
            | Self::Pchip { u, .. }
            | Self::Akima { u, .. } => u,
        }
    }

    fn eval(&self, ti: f64) -> f64 {
        match self {
            Self::Linear { u, t } => {
                if ti <= t[0] {
                    return u[0];
                }
                if ti >= t[t.len() - 1] {
                    return u[u.len() - 1];
                }
                let i = search_interval(t, ti);
                let h = t[i + 1] - t[i];
                if h == 0.0 {
                    return u[i];
                }
                let s = (ti - t[i]) / h;
                u[i] * (1.0 - s) + u[i + 1] * s
            }
            Self::Constant { u, t } => {
                if ti <= t[0] {
                    return u[0];
                }
                if ti >= t[t.len() - 1] {
                    return u[u.len() - 1];
                }
                u[search_interval(t, ti)]
            }
            Self::SmoothedConstant { u, t } => {
                let n = t.len();
                if ti <= t[0] {
                    return u[0];
                }
                if ti >= t[n - 1] {
                    return u[n - 1];
                }
                let i = search_interval(t, ti);
                if i + 2 < n {
                    let d = 0.2 * (t[i + 1] - t[i]).min(t[i + 2] - t[i + 1]);
                    if ti > t[i + 1] - d && d > 0.0 {
                        let s = (ti - (t[i + 1] - d)) / (2.0 * d);
                        let w = s * s * (3.0 - 2.0 * s);
                        return u[i] * (1.0 - w) + u[i + 1] * w;
                    }
                }
                if i > 0 {
                    let d = 0.2 * (t[i] - t[i - 1]).min(t[i + 1] - t[i]);
                    if ti < t[i] + d && d > 0.0 {
                        let s = (ti - (t[i] - d)) / (2.0 * d);
                        let w = s * s * (3.0 - 2.0 * s);
                        return u[i - 1] * (1.0 - w) + u[i] * w;
                    }
                }
                u[i]
            }
            Self::NearestNeighbor { u, t } => {
                if ti <= t[0] {
                    return u[0];
                }
                if ti >= t[t.len() - 1] {
                    return u[u.len() - 1];
                }
                let i = search_interval(t, ti);
                if (ti - t[i]).abs() <= (t[i + 1] - ti).abs() {
                    u[i]
                } else {
                    u[i + 1]
                }
            }
            Self::QuadraticSpline { u, t, b, c } => {
                if ti <= t[0] {
                    return u[0];
                }
                if ti >= t[t.len() - 1] {
                    return u[u.len() - 1];
                }
                let i = search_interval(t, ti);
                let dx = ti - t[i];
                u[i] + b[i] * dx + c[i] * dx * dx
            }
            Self::CubicSpline { u, t, d }
            | Self::Pchip { u, t, d }
            | Self::Akima { u, t, d } => eval_hermite(t, u, d, ti),
        }
    }

    fn build_quadratic_spline(u: Vec<f64>, t: Vec<f64>) -> Self {
        let n = t.len();
        let mut b = vec![0.0; n - 1];
        let mut c = vec![0.0; n - 1];
        b[0] = (u[1] - u[0]) / (t[1] - t[0]);
        for i in 0..(n - 1) {
            let h = t[i + 1] - t[i];
            let slope = (u[i + 1] - u[i]) / h;
            c[i] = (slope - b[i]) / h;
            if i + 1 < n - 1 {
                b[i + 1] = b[i] + 2.0 * c[i] * h;
            }
        }
        Self::QuadraticSpline { u, t, b, c }
    }

    fn build_cubic_spline(u: Vec<f64>, t: Vec<f64>) -> Self {
        let n = t.len();
        let h: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
        if n == 2 {
            let s = (u[1] - u[0]) / h[0];
            return Self::CubicSpline {
                u,
                t,
                d: vec![s, s],
            };
        }

        let m_int = n - 2;
        let dl: Vec<f64> = (1..m_int).map(|i| h[i]).collect();
        let du: Vec<f64> = (1..m_int).map(|i| h[i]).collect();
        let mut diag: Vec<f64> = (0..m_int).map(|i| 2.0 * (h[i] + h[i + 1])).collect();
        let mut rhs: Vec<f64> = (0..m_int)
            .map(|i| 6.0 * ((u[i + 2] - u[i + 1]) / h[i + 1] - (u[i + 1] - u[i]) / h[i]))
            .collect();

        let mut m = vec![0.0; n];
        for i in 1..m_int {
            let w = dl[i - 1] / diag[i - 1];
            diag[i] -= w * du[i - 1];
            rhs[i] -= w * rhs[i - 1];
        }
        m[n - 2] = rhs[m_int - 1] / diag[m_int - 1];
        for i in (0..(m_int - 1)).rev() {
            m[i + 1] = (rhs[i] - du[i] * m[i + 2]) / diag[i];
        }

        let mut d = vec![0.0; n];
        for i in 0..(n - 1) {
            d[i] = (u[i + 1] - u[i]) / h[i] - h[i] * (2.0 * m[i] + m[i + 1]) / 6.0;
        }
        d[n - 1] = (u[n - 1] - u[n - 2]) / h[n - 2] + h[n - 2] * m[n - 2] / 6.0;

        Self::CubicSpline { u, t, d }
    }

    fn build_pchip(u: Vec<f64>, t: Vec<f64>) -> Self {
        let n = t.len();
        let h: Vec<f64> = t.windows(2).map(|w| w[1] - w[0]).collect();
        let delta: Vec<f64> = (0..(n - 1)).map(|i| (u[i + 1] - u[i]) / h[i]).collect();
        let mut d = vec![0.0; n];
        if n == 2 {
            d[0] = delta[0];
            d[1] = delta[0];
            return Self::Pchip { u, t, d };
        }
        for k in 1..(n - 1) {
            if delta[k - 1] * delta[k] > 0.0 {
                let w1 = 2.0 * h[k] + h[k - 1];
                let w2 = h[k] + 2.0 * h[k - 1];
                d[k] = (w1 + w2) / (w1 / delta[k - 1] + w2 / delta[k]);
            }
        }
        d[0] = pchip_endpoint(h[0], h[1], delta[0], delta[1]);
        d[n - 1] = pchip_endpoint(h[n - 2], h[n - 3], delta[n - 2], delta[n - 3]);
        Self::Pchip { u, t, d }
    }

    fn build_akima(u: Vec<f64>, t: Vec<f64>) -> Self {
        let n = t.len();
        if n == 2 {
            let s = (u[1] - u[0]) / (t[1] - t[0]);
            return Self::Akima {
                u,
                t,
                d: vec![s, s],
            };
        }
        let mut m = vec![0.0; n + 3];
        for i in 0..(n - 1) {
            m[i + 2] = (u[i + 1] - u[i]) / (t[i + 1] - t[i]);
        }
        m[1] = 2.0 * m[2] - m[3];
        m[0] = 2.0 * m[1] - m[2];
        m[n + 1] = 2.0 * m[n] - m[n - 1];
        m[n + 2] = 2.0 * m[n + 1] - m[n];

        let mut d = vec![0.0; n];
        for i in 0..n {
            let k = i + 2;
            let w1 = (m[k + 1] - m[k]).abs();
            let w2 = (m[k - 1] - m[k - 2]).abs();
            if w1 + w2 == 0.0 {
                d[i] = 0.5 * (m[k - 1] + m[k]);
            } else {
                d[i] = (w1 * m[k - 1] + w2 * m[k]) / (w1 + w2);
            }
        }
        Self::Akima { u, t, d }
    }
}

fn pchip_endpoint(h1: f64, h2: f64, del1: f64, del2: f64) -> f64 {
    let d = ((2.0 * h1 + h2) * del1 - h1 * del2) / (h1 + h2);
    if d.signum() != del1.signum() {
        0.0
    } else if del1.signum() != del2.signum() && d.abs() > (3.0 * del1).abs() {
        3.0 * del1
    } else {
        d
    }
}

#[derive(Debug, Clone)]
pub struct InterpolationCurve {
    pub points: Vec<Vec2>,
    pub kind: CurveType,
    itp: Interpolator,
}

impl InterpolationCurve {
    pub fn new(points: Vec<Vec2>, kind: CurveType) -> Self {
        let itp = Interpolator::new(&points, kind);
        Self { points, kind, itp }
    }

    pub fn add_point(&mut self, pos: Vec2) {
        if let Some(idx) = self.points.iter().position(|p| p.x > pos.x) {
            self.points.insert(idx, pos);
        } else {
            self.points.push(pos);
        }
        self.itp = Interpolator::new(&self.points, self.kind);
    }

    pub fn remove_point(&mut self, pos: Vec2) {
        let min_pts = self.kind.minimum_points();
        if self.points.len() <= min_pts {
            return;
        }
        let idx = find_closest(&self.points, pos);
        self.points.remove(idx);
        self.itp = Interpolator::new(&self.points, self.kind);
    }

    pub fn move_point(&mut self, idx: usize, position: Vec2) {
        let t = position.x;
        let invalid = (idx != 0 && self.points[idx - 1].x >= t)
            || (idx + 1 != self.points.len() && self.points[idx + 1].x <= t);
        if !invalid {
            self.points[idx] = position;
            self.itp = Interpolator::new(&self.points, self.kind);
        }
    }

    pub fn eval_into(&self, buffer: &mut [Vec2]) {
        let m = buffer.len();
        if m == 0 {
            return;
        }
        let t_vec = self.itp.t();
        let t0 = t_vec[0];
        let t1 = *t_vec.last().unwrap();
        if m == 1 {
            buffer[0] = Vec2::new(t0, self.itp.eval(t0));
            return;
        }
        let dt = (t1 - t0) / (m - 1) as f64;
        for (i, slot) in buffer.iter_mut().enumerate() {
            let ti = if i + 1 == m { t1 } else { t0 + i as f64 * dt };
            *slot = Vec2::new(ti, self.itp.eval(ti));
        }
    }

    pub fn eval(&self, samples: usize) -> Vec<Vec2> {
        let mut buf = vec![Vec2::default(); samples.max(1)];
        self.eval_into(&mut buf);
        buf
    }

    pub fn eval_arclen(&self, samples: usize, lut_size: usize) -> Vec<Vec2> {
        let t = self.itp.t();
        let u = self.itp.u();
        let lut_n = lut_size.max(2);
        let t0 = t[0];
        let t_last = *t.last().unwrap();
        let tlut: Vec<f64> = (0..lut_n)
            .map(|i| t0 + (t_last - t0) * (i as f64) / ((lut_n - 1) as f64))
            .collect();
        let ulut: Vec<f64> = tlut.iter().map(|&x| self.itp.eval(x)).collect();

        let mut lut = Vec::with_capacity(lut_n);
        lut.push(0.0);
        let mut acc = 0.0;
        for i in 1..lut_n {
            acc += (tlut[i] - tlut[i - 1]).hypot(ulut[i] - ulut[i - 1]);
            lut.push(acc);
        }

        if samples <= 1 {
            return vec![Vec2::new(tlut[0], ulut[0])];
        }

        let l_total = *lut.last().unwrap();
        let mut out = Vec::with_capacity(samples);
        out.push(Vec2::new(tlut[0], ulut[0]));

        let mut prev_index = 0usize;
        for i in 1..(samples - 1) {
            let l_target = l_total * (i as f64) / ((samples - 1) as f64);
            for j in (prev_index + 1)..lut.len() {
                if lut[j] > l_target {
                    prev_index = j - 1;
                    break;
                }
            }
            let denom = lut[prev_index + 1] - lut[prev_index];
            let s = if denom.abs() < f64::EPSILON {
                0.0
            } else {
                (l_target - lut[prev_index]) / denom
            };
            let s1 = tlut[prev_index];
            let s2 = tlut[prev_index + 1];
            let tout = (s1 * (1.0 - s) + s2 * s).clamp(t0, t_last);
            out.push(Vec2::new(tout, self.itp.eval(tout)));
        }

        out.push(Vec2::new(t_last, *u.last().unwrap()));
        out
    }

    pub fn sample_at_x(&self, xs: &[f64]) -> Vec<Vec2> {
        xs.iter().map(|&x| Vec2::new(x, self.itp.eval(x))).collect()
    }
}

fn find_closest(pts: &[Vec2], pt: Vec2) -> usize {
    let mut dmin = f64::INFINITY;
    let mut idx = 0usize;
    for (i, &p) in pts.iter().enumerate() {
        let dist = (pt - p).norm();
        if dist < dmin {
            dmin = dist;
            idx = i;
        }
    }
    idx
}

pub fn reset_curve_points(pts: &mut Vec<Vec2>, ct: CurveType) {
    let n = pts.len();
    let nmin = ct.minimum_points();
    if n == nmin {
        return;
    }
    let p1 = pts[0];
    let pn = *pts.last().unwrap();

    if n > nmin && ct == CurveType::Bezier {
        let nsegs = (n - 1) / 3;
        let next_n = 3 * nsegs + 1;
        let m = n - next_n;
        if m > 0 {
            pts.drain(2..2 + m);
        }
    } else if n < nmin {
        pts.resize(nmin, Vec2::default());
        let dt = 1.0 / (nmin - 1) as f64;
        for (i, slot) in pts.iter_mut().enumerate() {
            let t = i as f64 * dt;
            *slot = p1 * (1.0 - t) + pn * t;
        }
    }
    debug_assert!(ct.has_valid_number_of_points(pts.len()));
}

pub fn make_valid_sorted_x(pts: &mut [Vec2], ct: CurveType) {
    if ct == CurveType::Bezier || pts.len() < 2 {
        return;
    }
    let ordering = (pts.last().unwrap().x - pts[0].x).signum();
    let step = if ordering == 0.0 { 1e-3 } else { ordering * 1e-3 };
    for i in 1..pts.len() {
        let ti = pts[i].x;
        let ti_before = pts[i - 1].x;
        if (ti - ti_before).signum() != ordering || ti == ti_before {
            pts[i].x = ti_before + step;
        }
    }
}
