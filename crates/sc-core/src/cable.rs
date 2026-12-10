/// Kotak pembatas objek di atas meja agar kabel melingkari luar mesh (tidak menembus objek).
#[derive(Debug, Clone, Copy)]
pub struct CableObstacle {
    pub min: [f32; 3],
    pub max: [f32; 3],
}

/// Hitung estimasi panjang lintasan terpendek dari `a` ke `b` yang memutari kotak rintangan (deterministik).
pub fn obstacle_detour_length(a: [f32; 3], b: [f32; 3], obstacles: &[CableObstacle], pad: f32) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let dz = b[2] - a[2];
    let direct = (dx * dx + dy * dy + dz * dz).sqrt();
    let mut extra = 0.0_f32;
    for obs in obstacles {
        let min_x = obs.min[0] - pad;
        let max_x = obs.max[0] + pad;
        let min_z = obs.min[2] - pad;
        let max_z = obs.max[2] + pad;
        let cx = (min_x + max_x) * 0.5;
        let cz = (min_z + max_z) * 0.5;
        // Cek cepat 5 titik sampel sepanjang segmen A->B terhadap kotak XZ
        let mut hits = false;
        for step in 1..=5 {
            let t = step as f32 / 6.0;
            let px = a[0] + dx * t;
            let pz = a[2] + dz * t;
            if px > min_x && px < max_x && pz > min_z && pz < max_z {
                hits = true;
                break;
            }
        }
        if hits {
            let d_l = (a[0] - min_x).hypot(a[2] - cz) + (b[0] - min_x).hypot(b[2] - cz);
            let d_r = (a[0] - max_x).hypot(a[2] - cz) + (b[0] - max_x).hypot(b[2] - cz);
            let d_b = (a[0] - cx).hypot(a[2] - min_z) + (b[0] - cx).hypot(b[2] - min_z);
            let d_f = (a[0] - cx).hypot(a[2] - max_z) + (b[0] - cx).hypot(b[2] - max_z);
            let best_detour = d_l.min(d_r).min(d_b).min(d_f);
            extra = extra.max((best_detour - direct).max(0.0));
        }
    }
    direct + extra
}

/// Deterministik Verlet rope physics di sc-core (tanpa I/O, fixed 1/60s).
#[derive(Debug, Clone)]
pub struct VerletCable {
    pub points: Vec<[f32; 3]>,
    pub prev_points: Vec<[f32; 3]>,
    pub segment_len: f32,
    pub init_len: f32,
    pub radius: f32,
    pub end_a_pin: Option<([f32; 3], [f32; 3])>, // (anchor_pos, outward_normal)
    pub end_b_pin: Option<([f32; 3], [f32; 3])>,
    pub sleeping: bool,
    pub settle_frames: u8,
}

impl VerletCable {
    pub fn new(start: [f32; 3], end: [f32; 3], num_points: usize, total_length: f32, radius: f32) -> Self {
        Self::new_via(&[start, end], num_points, total_length, radius)
    }

    /// Buat kabel Verlet mengikuti polyline titik-lintas agar tidak langsung memotong rintangan saat spawn.
    pub fn new_via(waypoints: &[[f32; 3]], num_points: usize, total_length: f32, radius: f32) -> Self {
        let count = num_points.max(4);
        let pts_in = if waypoints.len() >= 2 {
            waypoints
        } else if let Some(&p) = waypoints.first() {
            &[p, p][..]
        } else {
            &[[0.0, radius, 0.0], [0.0, radius, 0.0]][..]
        };

        let mut cum = Vec::with_capacity(pts_in.len());
        cum.push(0.0_f32);
        for w in pts_in.windows(2) {
            let dx = w[1][0] - w[0][0];
            let dy = w[1][1] - w[0][1];
            let dz = w[1][2] - w[0][2];
            cum.push(cum.last().unwrap() + (dx * dx + dy * dy + dz * dz).sqrt().max(1e-5));
        }
        let total_wp = (*cum.last().unwrap()).max(1e-5);

        let mut points = Vec::with_capacity(count);
        for i in 0..count {
            let target = (i as f32 / (count - 1) as f32) * total_wp;
            let mut seg = 0;
            while seg + 1 < cum.len() - 1 && cum[seg + 1] < target {
                seg += 1;
            }
            let seg_len = (cum[seg + 1] - cum[seg]).max(1e-6);
            let local_t = ((target - cum[seg]) / seg_len).clamp(0.0, 1.0);
            let a = pts_in[seg];
            let b = pts_in[seg + 1];
            let x = a[0] + (b[0] - a[0]) * local_t;
            let z = a[2] + (b[2] - a[2]) * local_t;
            let on_desk = ((-1.02..=1.02).contains(&x) && (-0.59..=0.65).contains(&z))
                || ((-2.55..=-1.35).contains(&x) && (-0.47..=0.53).contains(&z));
            let min_y = if on_desk {
                radius
            } else {
                -0.75 + radius
            };
            points.push([x, (a[1] + (b[1] - a[1]) * local_t).max(min_y), z]);
        }
        let prev_points = points.clone();
        Self {
            points,
            prev_points,
            segment_len: total_length / (count - 1) as f32,
            init_len: total_length,
            radius,
            end_a_pin: None,
            end_b_pin: None,
            sleeping: false,
            settle_frames: 0,
        }
    }

    pub fn wake(&mut self) {
        self.sleeping = false;
        self.settle_frames = 0;
    }

    pub fn arc_length(&self) -> f32 {
        let mut total = 0.0_f32;
        for i in 0..self.points.len().saturating_sub(1) {
            let a = self.points[i];
            let b = self.points[i + 1];
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let dz = b[2] - a[2];
            total += (dx * dx + dy * dy + dz * dz).sqrt();
        }
        total
    }

    pub fn set_end_a_pin(&mut self, pos: [f32; 3], norm: [f32; 3]) {
        if let Some((op, _)) = self.end_a_pin {
            let d2 = (op[0] - pos[0]).powi(2) + (op[1] - pos[1]).powi(2) + (op[2] - pos[2]).powi(2);
            if d2 > 1e-6 {
                self.wake();
            }
        } else {
            self.wake();
        }
        self.end_a_pin = Some((pos, norm));
    }

    pub fn set_end_b_pin(&mut self, pos: [f32; 3], norm: [f32; 3]) {
        if let Some((op, _)) = self.end_b_pin {
            let d2 = (op[0] - pos[0]).powi(2) + (op[1] - pos[1]).powi(2) + (op[2] - pos[2]).powi(2);
            if d2 > 1e-6 {
                self.wake();
            }
        } else {
            self.wake();
        }
        self.end_b_pin = Some((pos, norm));
    }

    pub fn set_end_a_free(&mut self, pos: [f32; 3]) {
        self.end_a_pin = None;
        self.points[0] = pos;
        self.prev_points[0] = pos;
        self.wake();
    }

    pub fn set_end_b_free(&mut self, pos: [f32; 3]) {
        self.end_b_pin = None;
        let last = self.points.len() - 1;
        self.points[last] = pos;
        self.prev_points[last] = pos;
        self.wake();
    }

    fn desk_floor_y(&self, x: f32, z: f32) -> f32 {
        // Collider meja kantor utama, meja Battery Box kiri, dan lantai (-0.75m)
        let on_desk = ((-1.02..=1.02).contains(&x) && (-0.59..=0.65).contains(&z))
            || ((-2.55..=-1.35).contains(&x) && (-0.47..=0.53).contains(&z));
        if on_desk {
            self.radius.max(0.008)
        } else {
            -0.75 + self.radius.max(0.008)
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.step_with_obstacles(dt, &[]);
    }

    pub fn push_out_of_obstacles(&mut self, obstacles: &[CableObstacle]) {
        let n = self.points.len();
        if n < 4 || obstacles.is_empty() {
            return;
        }
        let start_i = if self.end_a_pin.is_some() { 2 } else { 0 };
        let end_i = if self.end_b_pin.is_some() { n.saturating_sub(2) } else { n };
        if start_i >= end_i {
            return;
        }
        let pad = self.radius.max(0.004) + 0.008;
        let a = self.points[0];
        let b = self.points[n - 1];

        for obs in obstacles {
            let min_x = obs.min[0] - pad;
            let max_x = obs.max[0] + pad;
            let min_y = obs.min[1] - pad;
            let max_y = obs.max[1] + pad;
            let min_z = obs.min[2] - pad;
            let max_z = obs.max[2] + pad;
            let cx = (min_x + max_x) * 0.5;
            let cy = (min_y + max_y) * 0.5;
            let cz = (min_z + max_z) * 0.5;
            let inside = |p: [f32; 3]| -> bool {
                p[0] > min_x && p[0] < max_x && p[1] > min_y && p[1] < max_y && p[2] > min_z && p[2] < max_z
            };

            let mut any_hit = false;
            let mut sum_x = 0.0_f32;
            let mut sum_y = 0.0_f32;
            let mut sum_z = 0.0_f32;
            let mut hits = 0_usize;

            for i in start_i..end_i {
                let p = self.points[i];
                if inside(p) {
                    any_hit = true;
                    sum_x += p[0];
                    sum_y += p[1];
                    sum_z += p[2];
                    hits += 1;
                }
            }
            if !any_hit {
                // Cek chord/segmen (termasuk sub-sampel 1/3, 1/2, 2/3) untuk mencegah tunneling dinding tipis
                for i in 0..(n - 1) {
                    let p0 = self.points[i];
                    let p1 = self.points[i + 1];
                    for frac in [0.33_f32, 0.5, 0.67] {
                        let m = [
                            p0[0] + (p1[0] - p0[0]) * frac,
                            p0[1] + (p1[1] - p0[1]) * frac,
                            p0[2] + (p1[2] - p0[2]) * frac,
                        ];
                        if inside(m) {
                            any_hit = true;
                            sum_x += m[0];
                            sum_y += m[1];
                            sum_z += m[2];
                            hits += 1;
                        }
                    }
                }
            }
            if !any_hit {
                continue;
            }

            let avg_x = sum_x / hits.max(1) as f32;
            let avg_y = sum_y / hits.max(1) as f32;
            let avg_z = sum_z / hits.max(1) as f32;
            let spans_z = (a[2] <= min_z && b[2] >= max_z) || (b[2] <= min_z && a[2] >= max_z);
            let spans_x = (a[0] <= min_x && b[0] >= max_x) || (b[0] <= min_x && a[0] >= max_x);
            let spans_y = (a[1] <= min_y && b[1] >= max_y) || (b[1] <= min_y && a[1] >= max_y);

            // 0=-X, 1=+X, 2=-Z, 3=+Z, 4=+Y, 5=-Y
            let side = if a[0] >= max_x - 0.03 && b[0] >= max_x - 0.03 && !spans_y {
                1
            } else if a[0] <= min_x + 0.03 && b[0] <= min_x + 0.03 && !spans_y {
                0
            } else if (obs.max[1] - obs.min[1]) < 0.14 && !spans_y {
                // Pelat horizontal tipis (mis. daun meja, plinth bawah rack): dorong ke atas atau ke luar tepi terdekat
                let d_up = (max_y - avg_y).abs();
                let d_dn = (avg_y - min_y).abs();
                let d_edge = (avg_x - min_x)
                    .abs()
                    .min((max_x - avg_x).abs())
                    .min((avg_z - min_z).abs())
                    .min((max_z - avg_z).abs());
                if avg_y >= cy && d_up <= d_edge {
                    4
                } else if avg_y < cy && d_dn <= d_edge {
                    5
                } else {
                    let d0 = (avg_x - min_x).abs();
                    let d1 = (max_x - avg_x).abs();
                    let d2 = (avg_z - min_z).abs();
                    let d3 = (max_z - avg_z).abs();
                    let m = d0.min(d1).min(d2).min(d3);
                    if m == d0 { 0 } else if m == d1 { 1 } else if m == d2 { 2 } else { 3 }
                }
            } else if spans_z && !spans_x {
                let cost_left = (a[0] - min_x).hypot(a[2] - cz) + (b[0] - min_x).hypot(b[2] - cz);
                let cost_right = (a[0] - max_x).hypot(a[2] - cz) + (b[0] - max_x).hypot(b[2] - cz);
                if cost_left <= cost_right { 0 } else { 1 }
            } else if spans_x && !spans_z {
                let cost_back = (a[0] - cx).hypot(a[2] - min_z) + (b[0] - cx).hypot(b[2] - min_z);
                let cost_front = (a[0] - cx).hypot(a[2] - max_z) + (b[0] - cx).hypot(b[2] - max_z);
                if cost_back <= cost_front { 2 } else { 3 }
            } else {
                let d0 = (avg_x - min_x).abs();
                let d1 = (max_x - avg_x).abs();
                let d2 = (avg_z - min_z).abs();
                let d3 = (max_z - avg_z).abs();
                let m = d0.min(d1).min(d2).min(d3);
                if m == d0 { 0 } else if m == d1 { 1 } else if m == d2 { 2 } else { 3 }
            };

            let push_pt = |p: &mut [f32; 3], prev: &mut [f32; 3]| {
                match side {
                    0 => { p[0] = min_x; prev[0] = min_x; }
                    1 => { p[0] = max_x; prev[0] = max_x; }
                    2 => { p[2] = min_z; prev[2] = min_z; }
                    3 => { p[2] = max_z; prev[2] = max_z; }
                    4 => { p[1] = max_y; prev[1] = max_y; }
                    _ => { p[1] = min_y; prev[1] = min_y; }
                }
            };

            for i in start_i..end_i {
                if inside(self.points[i]) {
                    push_pt(&mut self.points[i], &mut self.prev_points[i]);
                }
            }
            // Juga dorong ujung segmen yang memotong dinding tipis
            for i in start_i..end_i.saturating_sub(1) {
                let mid = [
                    (self.points[i][0] + self.points[i + 1][0]) * 0.5,
                    (self.points[i][1] + self.points[i + 1][1]) * 0.5,
                    (self.points[i][2] + self.points[i + 1][2]) * 0.5,
                ];
                if inside(mid) {
                    push_pt(&mut self.points[i], &mut self.prev_points[i]);
                    push_pt(&mut self.points[i + 1], &mut self.prev_points[i + 1]);
                }
            }
        }
    }

    pub fn step_with_obstacles(&mut self, dt: f32, obstacles: &[CableObstacle]) {
        let n = self.points.len();
        if n < 4 || self.sleeping {
            return;
        }
        let gravity = -9.81_f32;
        let damping = 0.80_f32;
        let dt_sq = dt * dt;

        // 1. Integrasi Verlet + gesekan meja agar kabel tenang tanpa wringkle
        for i in 0..n {
            let floor_y = self.desk_floor_y(self.points[i][0], self.points[i][2]);
            let on_surface = self.points[i][1] <= floor_y + 0.002;
            let horiz_damping = if on_surface { damping * 0.55 } else { damping };
            let vx = (self.points[i][0] - self.prev_points[i][0]) * horiz_damping;
            let vy = if on_surface {
                0.0
            } else {
                (self.points[i][1] - self.prev_points[i][1]) * damping
            };
            let vz = (self.points[i][2] - self.prev_points[i][2]) * horiz_damping;

            self.prev_points[i] = self.points[i];
            self.points[i][0] += vx;
            self.points[i][1] += vy + if on_surface { 0.0 } else { gravity * dt_sq };
            self.points[i][2] += vz;
        }

        // 2. Constraint solver (10 iterasi + 2-hop min-distance agar tidak melipat/wringkle)
        let relief = self.segment_len;
        let min_two_hop = self.segment_len * 1.90;
        for _ in 0..10 {
            if let Some((pos, norm)) = self.end_a_pin {
                self.points[0] = pos;
                self.points[1] = [
                    pos[0] + norm[0] * relief,
                    pos[1] + norm[1] * relief,
                    pos[2] + norm[2] * relief,
                ];
            }
            if let Some((pos, norm)) = self.end_b_pin {
                let last = n - 1;
                self.points[last] = pos;
                self.points[last - 1] = [
                    pos[0] + norm[0] * relief,
                    pos[1] + norm[1] * relief,
                    pos[2] + norm[2] * relief,
                ];
            }

            // Distance constraints antar segmen
            for i in 0..(n - 1) {
                let dx = self.points[i + 1][0] - self.points[i][0];
                let dy = self.points[i + 1][1] - self.points[i][1];
                let dz = self.points[i + 1][2] - self.points[i][2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                let diff = (dist - self.segment_len) / dist;

                let pin_i = (i == 0 && self.end_a_pin.is_some())
                    || (i == 1 && self.end_a_pin.is_some())
                    || (i == n - 2 && self.end_b_pin.is_some());
                let pin_next = (i + 1 == n - 1 && self.end_b_pin.is_some())
                    || (i + 1 == n - 2 && self.end_b_pin.is_some())
                    || (i + 1 == 1 && self.end_a_pin.is_some());

                match (pin_i, pin_next) {
                    (true, true) => {}
                    (true, false) => {
                        self.points[i + 1][0] -= dx * diff;
                        self.points[i + 1][1] -= dy * diff;
                        self.points[i + 1][2] -= dz * diff;
                    }
                    (false, true) => {
                        self.points[i][0] += dx * diff;
                        self.points[i][1] += dy * diff;
                        self.points[i][2] += dz * diff;
                    }
                    (false, false) => {
                        self.points[i][0] += dx * 0.5 * diff;
                        self.points[i][1] += dy * 0.5 * diff;
                        self.points[i][2] += dz * 0.5 * diff;
                        self.points[i + 1][0] -= dx * 0.5 * diff;
                        self.points[i + 1][1] -= dy * 0.5 * diff;
                        self.points[i + 1][2] -= dz * 0.5 * diff;
                    }
                }
            }

            // 2-hop minimum distance constraint (mencegah lipatan tajam tanpa memicu standing-wave)
            for i in 0..(n.saturating_sub(2)) {
                let j = i + 2;
                let pin_i = (i <= 1 && self.end_a_pin.is_some()) || (i >= n - 2 && self.end_b_pin.is_some());
                let pin_j = (j <= 1 && self.end_a_pin.is_some()) || (j >= n - 2 && self.end_b_pin.is_some());
                if pin_i && pin_j {
                    continue;
                }
                let dx = self.points[j][0] - self.points[i][0];
                let dy = self.points[j][1] - self.points[i][1];
                let dz = self.points[j][2] - self.points[i][2];
                let dist = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                if dist < min_two_hop {
                    let push = (dist - min_two_hop) / dist * 0.25;
                    if !pin_i && !pin_j {
                        self.points[i][0] += dx * 0.5 * push;
                        self.points[i][1] += dy * 0.5 * push;
                        self.points[i][2] += dz * 0.5 * push;
                        self.points[j][0] -= dx * 0.5 * push;
                        self.points[j][1] -= dy * 0.5 * push;
                        self.points[j][2] -= dz * 0.5 * push;
                    } else if !pin_i {
                        self.points[i][0] += dx * push;
                        self.points[i][1] += dy * push;
                        self.points[i][2] += dz * push;
                    } else if !pin_j {
                        self.points[j][0] -= dx * push;
                        self.points[j][1] -= dy * push;
                        self.points[j][2] -= dz * push;
                    }
                }
            }

            // Collider meja & lantai + rintangan objek agar kabel melingkari luar mesh
            for i in 0..n {
                let floor_y = self.desk_floor_y(self.points[i][0], self.points[i][2]);
                if self.points[i][1] < floor_y {
                    self.points[i][1] = floor_y;
                }
            }
            if !obstacles.is_empty() {
                self.push_out_of_obstacles(obstacles);
            }
        }

        // 3. Auto-sleep saat kabel sudah tenang agar 100% bebas getaran
        let mut max_disp_sq = 0.0_f32;
        for i in 0..n {
            let dx = self.points[i][0] - self.prev_points[i][0];
            let dy = self.points[i][1] - self.prev_points[i][1];
            let dz = self.points[i][2] - self.prev_points[i][2];
            max_disp_sq = max_disp_sq.max(dx * dx + dy * dy + dz * dz);
        }
        if max_disp_sq < 0.0003 * 0.0003 {
            self.settle_frames = self.settle_frames.saturating_add(1);
            if self.settle_frames >= 8 {
                for i in 0..n {
                    self.prev_points[i] = self.points[i];
                }
                self.sleeping = true;
            }
        } else {
            self.settle_frames = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obstacle_pushout_routes_cable_around_box() {
        let mut vc = VerletCable::new([-0.5, 0.04, 0.0], [0.5, 0.04, 0.0], 24, 1.3, 0.005);
        vc.set_end_a_pin([-0.5, 0.04, 0.0], [-1.0, 0.0, 0.0]);
        vc.set_end_b_pin([0.5, 0.04, 0.0], [1.0, 0.0, 0.0]);
        let obs = [CableObstacle {
            min: [-0.15, 0.0, -0.15],
            max: [0.15, 0.25, 0.15],
        }];
        for _ in 0..40 {
            vc.step_with_obstacles(1.0 / 60.0, &obs);
        }
        for i in 2..(vc.points.len() - 2) {
            let p = vc.points[i];
            let inside = p[0] > -0.15 && p[0] < 0.15 && p[2] > -0.15 && p[2] < 0.15 && p[1] < 0.25;
            assert!(!inside, "Point {} penetrated obstacle at {:?}", i, p);
        }
    }

    #[test]
    fn new_via_and_thin_wall_3d_pushout_prevent_mesh_penetration() {
        let wall = CableObstacle {
            min: [1.195, -0.75, -0.50],
            max: [1.260, 0.50, 0.40],
        };
        let desk = CableObstacle {
            min: [-1.03, -0.055, -0.60],
            max: [1.03, -0.008, 0.66],
        };
        let obs = [desk, wall];
        let mut vc = VerletCable::new_via(
            &[
                [0.105, 0.063, -0.426],
                [0.105, 0.04, -0.66],
                [1.26, -0.73, -0.68],
                [1.288, 0.32, -0.415],
            ],
            36,
            2.35,
            0.0042,
        );
        vc.set_end_a_pin([0.105, 0.063, -0.426], [0.0, 0.0, -1.0]);
        vc.set_end_b_pin([1.288, 0.32, -0.415], [0.0, 0.0, -1.0]);
        for _ in 0..60 {
            vc.step_with_obstacles(1.0 / 60.0, &obs);
        }
        for i in 2..(vc.points.len() - 2) {
            let p = vc.points[i];
            let hit_wall = p[0] > wall.min[0] && p[0] < wall.max[0] && p[2] > wall.min[2] && p[2] < wall.max[2];
            assert!(!hit_wall, "Point {} pierced rack side wall at {:?}", i, p);
        }
    }
}
