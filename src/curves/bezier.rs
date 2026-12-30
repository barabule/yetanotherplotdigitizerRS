use super::Vec2;

/// Evaluate a cubic Bézier segment at parameter `t` in `[0, 1]`.
#[inline]
pub fn cubic_bezier_point(t: f64, p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2) -> Vec2 {
    let a = 1.0 - t;
    let b = a * a;
    let c = b * a;
    let w0 = c;
    let w1 = 3.0 * b * t;
    let w2 = 3.0 * a * t * t;
    let w3 = t * t * t;
    p0 * w0 + p1 * w1 + p2 * w2 + p3 * w3
}

/// Evaluate the derivative of a cubic Bézier segment at parameter `t`.
#[inline]
#[allow(dead_code)]
pub fn cubic_bezier_segment_derivative(t: f64, p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2) -> Vec2 {
    let q0 = (p1 - p0) * 3.0;
    let q1 = (p2 - p1) * 3.0;
    let q2 = (p3 - p2) * 3.0;
    let t_ = 1.0 - t;
    q0 * (t_ * t_) + q1 * (2.0 * t_ * t) + q2 * (t * t)
}

#[inline]
pub fn is_control_point(id: usize) -> bool {
    id % 3 == 0
}

#[inline]
pub fn number_of_cubic_segments(pts: &[Vec2]) -> usize {
    (pts.len().saturating_sub(1)) / 3
}

#[derive(Debug, Clone)]
pub struct CubicBezierCurve {
    /// Control points and handles: `CP, H, H, CP, H, H, CP, ...` (`3*k + 1` points).
    pub points: Vec<Vec2>,
    /// Per-control-point smoothness flags (`k + 1` flags).
    pub is_smooth: Vec<bool>,
}

impl CubicBezierCurve {
    pub fn new(pts: Vec<Vec2>, is_smooth: Vec<bool>) -> Self {
        let npts = pts.len();
        assert!(
            npts >= 4,
            "A cubic Bezier curve needs at least 4 points, only {npts} were given!"
        );
        let num_segments = (npts - 1) / 3;
        let num_pts_to_keep = num_segments * 3 + 1;
        let num_cp = num_segments + 1;

        let mut smoothness_flags = vec![false; num_cp];
        if is_smooth.len() == num_cp {
            smoothness_flags.copy_from_slice(&is_smooth);
        } else {
            for (i, &flag) in is_smooth.iter().enumerate() {
                if i + 1 < num_cp {
                    smoothness_flags[i + 1] = flag;
                }
            }
        }

        let new_pts = if num_pts_to_keep == npts {
            pts
        } else {
            pts[..num_pts_to_keep].to_vec()
        };

        Self {
            points: new_pts,
            is_smooth: smoothness_flags,
        }
    }

    pub fn from_points(pts: Vec<Vec2>, all_sharp: bool) -> Option<Self> {
        let nsegs = (pts.len().saturating_sub(1)) / 3;
        if nsegs < 1 {
            return None;
        }
        let mut is_smooth = if all_sharp {
            vec![false; nsegs + 1]
        } else {
            vec![true; nsegs + 1]
        };
        if !all_sharp {
            is_smooth[0] = false;
            if let Some(last) = is_smooth.last_mut() {
                *last = false;
            }
        }
        Some(Self::new(pts, is_smooth))
    }

    pub fn number_of_segments(&self) -> usize {
        number_of_cubic_segments(&self.points)
    }

    /// Split `segment_id` (0-indexed) by inserting a smooth control point and two handles.
    pub fn add_segment(&mut self, segment_id: usize) {
        let nseg = self.number_of_segments();
        assert!(segment_id < nseg);
        let id_h1 = segment_id * 3 + 1;
        let h1 = self.points[id_h1];
        let h2 = self.points[id_h1 + 1];

        let cp = (h1 + h2) * 0.5;
        let h_before = h1 * 0.75 + h2 * 0.25;
        let h_after = h1 * 0.25 + h2 * 0.75;

        self.points.splice(id_h1 + 1..id_h1 + 1, [h_before, cp, h_after]);
        self.is_smooth.insert(segment_id + 1, true);
    }

    pub fn delete_closest_segment(&mut self, pos: Vec2) {
        let num_segments = self.number_of_segments();
        if num_segments <= 1 {
            return;
        }

        let mut d_closest = f64::INFINITY;
        let mut i_closest = 0usize;

        for i in 0..=num_segments {
            let cp = self.points[i * 3];
            let d = (pos - cp).norm();
            if d < d_closest {
                d_closest = d;
                i_closest = i;
            }
        }

        if i_closest == 0 {
            self.points.drain(0..3);
            self.is_smooth.remove(0);
            self.is_smooth[0] = false;
        } else if i_closest == num_segments {
            let new_len = self.points.len() - 3;
            self.points.truncate(new_len);
            self.is_smooth.pop();
            if let Some(last) = self.is_smooth.last_mut() {
                *last = false;
            }
        } else {
            let idx1 = i_closest * 3;
            self.points.drain(idx1 - 1..=idx1 + 1);
            self.is_smooth.remove(i_closest);
        }
    }

    fn get_attached_cp_and_handle(&self, id: usize) -> (usize, Option<usize>) {
        if id > 0 && is_control_point(id - 1) {
            let id_cp = id - 1;
            let id_handle = if id_cp == 0 { None } else { Some(id - 2) };
            (id_cp, id_handle)
        } else {
            let id_cp = id + 1;
            let id_handle = if id_cp + 1 >= self.points.len() {
                None
            } else {
                Some(id + 2)
            };
            (id_cp, id_handle)
        }
    }

    pub fn move_point(&mut self, id: usize, position: Vec2) {
        assert!(
            id < self.points.len(),
            "Id ({id}) must be within 0..{}",
            self.points.len()
        );
        if is_control_point(id) {
            self.move_cp(id, position);
        } else {
            let (i_cp, i_handle) = self.get_attached_cp_and_handle(id);
            self.move_handle(id, i_cp, i_handle, position);
        }
    }

    fn move_cp(&mut self, id: usize, position: Vec2) {
        let movedir = position - self.points[id];
        self.points[id] = position;
        if id > 0 {
            self.points[id - 1] = self.points[id - 1] + movedir;
        }
        if id + 1 < self.points.len() {
            self.points[id + 1] = self.points[id + 1] + movedir;
        }
    }

    fn move_handle(
        &mut self,
        id_this_handle: usize,
        id_cp: usize,
        id_other_handle: Option<usize>,
        position: Vec2,
    ) {
        self.points[id_this_handle] = position;
        let cp_id = id_cp / 3;
        if !self.is_smooth[cp_id] {
            return;
        }
        let Some(other_id) = id_other_handle else {
            return;
        };

        let handle_length_other = (self.points[id_cp] - self.points[other_id]).norm();
        let handle_dir = (self.points[id_this_handle] - self.points[id_cp]).normalize();
        self.points[other_id] = self.points[id_cp] - handle_dir * handle_length_other;
    }

    pub fn find_closest_control_point(&self, position: Vec2) -> usize {
        let mut d_closest = f64::INFINITY;
        let mut i_closest = 0usize;
        let num_cp = self.number_of_segments() + 1;
        for i in 0..num_cp {
            let d = (self.points[i * 3] - position).norm();
            if d < d_closest {
                d_closest = d;
                i_closest = i;
            }
        }
        i_closest
    }

    pub fn toggle_smoothness(&mut self, cp_id: usize) {
        assert!(cp_id < self.is_smooth.len());
        if cp_id == 0 || cp_id + 1 == self.is_smooth.len() {
            return;
        }
        self.is_smooth[cp_id] = !self.is_smooth[cp_id];
        if self.is_smooth[cp_id] {
            let cp_pt_id = 3 * cp_id;
            let cp = self.points[cp_pt_id];
            let h1_id = cp_pt_id - 1;
            let h2_id = cp_pt_id + 1;
            let h11 = self.points[h1_id - 1];
            let h1 = self.points[h1_id];
            let h2 = self.points[h2_id];
            let h22 = self.points[h2_id + 1];
            let new_dir = (h22 - h11).normalize();
            let l1 = (cp - h1).norm();
            let l2 = (cp - h2).norm();
            self.points[h1_id] = cp - new_dir * l1;
            self.points[h2_id] = cp + new_dir * l2;
        }
    }

    pub fn find_closest_projected_segment(&self, position: Vec2) -> usize {
        let nseg = self.number_of_segments();
        let mut dmin = f64::INFINITY;
        let mut iseg: Option<usize> = None;
        let mut dmaybe = f64::INFINITY;
        let mut imaybe = 0usize;

        for i in 0..nseg {
            let seg_start = 3 * i;
            let seg_end = seg_start + 3;
            let c_start = self.points[seg_start];
            let c_end = self.points[seg_end];

            let (dproj, tproj) = closest_point_to_line_segment(c_start, c_end, position);
            if dproj > dmin {
                continue;
            }
            if (0.0..=1.0).contains(&tproj) {
                dmin = dproj;
                iseg = Some(i);
                continue;
            }
            if dproj < dmaybe {
                dmaybe = dproj;
                imaybe = i;
            }
        }
        iseg.unwrap_or(imaybe)
    }

    /// Evaluate the curve uniformly in parameter space into `buffer` without reallocating.
    pub fn eval_into(&self, buffer: &mut [Vec2]) {
        let m = buffer.len();
        if m == 0 {
            return;
        }
        if m == 1 {
            buffer[0] = self.points[0];
            return;
        }
        let nseg = self.number_of_segments();
        let inv_denom = nseg as f64 / (m - 1) as f64;
        for (i, slot) in buffer.iter_mut().enumerate() {
            let u = i as f64 * inv_denom;
            let seg = (u.floor() as usize).min(nseg - 1);
            let t = u - seg as f64;
            let idx = 3 * seg;
            *slot = cubic_bezier_point(
                t,
                self.points[idx],
                self.points[idx + 1],
                self.points[idx + 2],
                self.points[idx + 3],
            );
        }
    }

    #[cfg(test)]
    pub fn eval(&self, samples: usize) -> Vec<Vec2> {
        let n = samples.max(2);
        let mut buf = vec![Vec2::default(); n];
        self.eval_into(&mut buf);
        buf
    }

    pub fn sample_arclen(&self, samples: usize, lut_samples: usize) -> Vec<Vec2> {
        let (lut_seg, lut_t, lut_len, total_len) = create_arc_length_lut(&self.points, lut_samples);
        if samples <= 1 {
            return vec![self.points[0]];
        }
        let mut pts = Vec::with_capacity(samples);
        pts.push(self.points[0]);

        for i in 1..(samples - 1) {
            let target = total_len * (i as f64) / ((samples - 1) as f64);
            let idx = lut_len
                .iter()
                .position(|&l| l >= target)
                .unwrap_or(lut_len.len() - 1)
                .max(1);
            let l1 = lut_len[idx - 1];
            let l2 = lut_len[idx];
            let u = if (l2 - l1).abs() < f64::EPSILON {
                0.0
            } else {
                (target - l1) / (l2 - l1)
            };
            let seg = lut_seg[idx];
            let i0 = seg * 3;
            let t1 = lut_t[idx - 1];
            let t2 = lut_t[idx];
            let p1 = cubic_bezier_point(
                t1,
                self.points[i0],
                self.points[i0 + 1],
                self.points[i0 + 2],
                self.points[i0 + 3],
            );
            let p2 = cubic_bezier_point(
                t2,
                self.points[i0],
                self.points[i0 + 1],
                self.points[i0 + 2],
                self.points[i0 + 3],
            );
            pts.push(p1 * (1.0 - u) + p2 * u);
        }
        pts.push(*self.points.last().unwrap());
        pts
    }

    pub fn sample_at_x(&self, xs: &[f64], lut_samples: usize) -> Vec<Vec2> {
        let (lut_seg, lut_t, lut_x) = create_horizontal_lut(&self.points, lut_samples);
        let n_lut = lut_x.len();
        let first_pt = self.points[0];
        let last_pt = *self.points.last().unwrap();

        xs.iter()
            .map(|&xi| {
                if xi <= lut_x[0] {
                    return first_pt;
                }
                if xi >= lut_x[n_lut - 1] {
                    return last_pt;
                }
                let id_hi = lut_x
                    .iter()
                    .position(|&x| x >= xi)
                    .unwrap_or(n_lut - 1)
                    .max(1);
                let id_lo = id_hi - 1;
                let xhi = lut_x[id_hi];
                let xlo = lut_x[id_lo];
                let u = if xhi == xlo {
                    0.0
                } else {
                    (xi - xlo) / (xhi - xlo)
                };
                let t = lut_t[id_lo] * (1.0 - u) + lut_t[id_hi] * u;
                let seg = lut_seg[id_hi];
                let id_pt = 3 * seg;
                cubic_bezier_point(
                    t,
                    self.points[id_pt],
                    self.points[id_pt + 1],
                    self.points[id_pt + 2],
                    self.points[id_pt + 3],
                )
            })
            .collect()
    }

    pub fn sample_horizontally(&self, samples: usize, lut_samples: usize) -> Vec<Vec2> {
        assert!(samples >= 2, "At least 2 samples are needed!");
        let xfirst = self.points[0].x;
        let xlast = self.points.last().unwrap().x;
        let xs: Vec<f64> = (0..samples)
            .map(|i| xfirst + (xlast - xfirst) * (i as f64) / ((samples - 1) as f64))
            .collect();
        self.sample_at_x(&xs, lut_samples)
    }
}

fn sample_arc_length(seg: &[Vec2], samples_per_segment: usize) -> (Vec<f64>, Vec<f64>) {
    assert_eq!(seg.len(), 4, "Cubic segment must have 4 control points");
    let mut ti = Vec::with_capacity(samples_per_segment);
    let mut lengths = Vec::with_capacity(samples_per_segment);
    let mut p_prev = seg[0];
    let mut acc = 0.0;
    for i in 0..samples_per_segment {
        let t = if samples_per_segment <= 1 {
            0.0
        } else {
            i as f64 / (samples_per_segment - 1) as f64
        };
        let p_curr = cubic_bezier_point(t, seg[0], seg[1], seg[2], seg[3]);
        acc += (p_curr - p_prev).norm();
        ti.push(t);
        lengths.push(acc);
        p_prev = p_curr;
    }
    (ti, lengths)
}

fn create_arc_length_lut(
    control_points: &[Vec2],
    samples_per_segment: usize,
) -> (Vec<usize>, Vec<f64>, Vec<f64>, f64) {
    let mut lut_seg = vec![0usize];
    let mut lut_t = vec![0.0f64];
    let mut lut_len = vec![0.0f64];
    let mut cumulative_length = 0.0;

    let num_segments = number_of_cubic_segments(control_points);
    for seg_idx in 0..num_segments {
        let i1 = seg_idx * 3;
        let seg = &control_points[i1..=i1 + 3];
        let (t, l) = sample_arc_length(seg, samples_per_segment);
        for j in 0..samples_per_segment {
            lut_seg.push(seg_idx);
            lut_t.push(t[j]);
            lut_len.push(cumulative_length + l[j]);
        }
        if let Some(&last_l) = l.last() {
            cumulative_length += last_l;
        }
    }
    (lut_seg, lut_t, lut_len, cumulative_length)
}

fn create_horizontal_lut(
    control_points: &[Vec2],
    samples_per_segment: usize,
) -> (Vec<usize>, Vec<f64>, Vec<f64>) {
    let nseg = number_of_cubic_segments(control_points);
    let cap = nseg * samples_per_segment;
    let mut lut_seg = Vec::with_capacity(cap);
    let mut lut_t = Vec::with_capacity(cap);
    let mut lut_x = Vec::with_capacity(cap);

    for seg in 0..nseg {
        let idx = 3 * seg;
        let p0 = control_points[idx];
        let p1 = control_points[idx + 1];
        let p2 = control_points[idx + 2];
        let p3 = control_points[idx + 3];
        for j in 0..samples_per_segment {
            let t = if samples_per_segment <= 1 {
                0.0
            } else {
                j as f64 / (samples_per_segment - 1) as f64
            };
            lut_seg.push(seg);
            lut_t.push(t);
            lut_x.push(cubic_bezier_point(t, p0, p1, p2, p3).x);
        }
    }
    (lut_seg, lut_t, lut_x)
}

fn closest_point_to_line_segment(l1: Vec2, l2: Vec2, p: Vec2) -> (f64, f64) {
    let pl1 = p - l1;
    let l21 = l2 - l1;
    let sn_l21 = l21.dot(l21);
    if sn_l21 <= f64::EPSILON {
        return ((p - l1).norm(), 0.0);
    }
    let q = l1 + l21 * (pl1.dot(l21) / sn_l21);
    let t = if (l1.x - l2.x).abs() > f64::EPSILON {
        (l2.x - q.x) / l21.x
    } else {
        (l2.y - q.y) / l21.y
    };
    ((p - q).norm(), t)
}
