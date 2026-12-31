use super::*;

#[derive(Default)]
pub struct Trip {
    pub meters: f64,
    last: Option<(u32, f32)>,
}
impl Trip {
    pub fn pause(&mut self) {
        self.last = None;
    }
    pub fn update(&mut self, time: u32, speed: Option<f32>) {
        let Some(v) = speed else {
            self.pause();
            return;
        };
        if let Some((t, old)) = self.last.replace((time, v)) {
            let ms = time.wrapping_sub(t);
            if ms <= 500 {
                self.meters += f64::from(old + v) * f64::from(ms) / 2000.;
            }
        }
    }
}

// Sprite order in assets/hud.pak, also read by tools/pack-hud.py.
pub(super) const ART_NAMES: &[&str] = &[
    "0",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "N",
    "R",
    "M",
    "A",
    "-",
    "km",
    "mi",
    "rpm",
    "steer",
    "brk",
    "gas",
    "trip",
    "metric",
    "imperial",
    "tach",
    "tach4",
    "tach12",
    "tach16",
    "tach40",
    "trip0",
    "trip1",
    "trip2",
    "trip3",
    "trip4",
    "trip5",
    "trip6",
    "trip7",
    "trip8",
    "trip9",
    "tripkm",
    "tripmi",
    "gear0",
    "gear1",
    "gear2",
    "gear3",
    "gear4",
    "gear5",
    "gear6",
    "gear7",
    "gear8",
    "gear9",
    "gearN",
    "gearR",
    "gear-",
    "cluster",
    "center-kmh",
    "center-mph",
    "tach5",
    "tach6",
    "tach7",
    "tach9",
    "tach10",
];
// The game's "redline" is where its limiter holds the engine. Start the red
// zone below it, so the needle runs into the red, and end the dial just above.
// Returns thousands on the dial, its face sprite and where the red begins.
fn tach_scale(limiter: u32) -> (u32, usize, u32) {
    let (max, face) = match (limiter + 500).div_ceil(1000) {
        _ if limiter == 0 => (8, 24),
        0..=4 => (4, 25),
        5 => (5, 57),
        6 => (6, 58),
        7 => (7, 59),
        8 => (8, 24),
        9 => (9, 60),
        10 => (10, 61),
        11..=12 => (12, 26),
        13..=16 => (16, 27),
        _ => (40, 28),
    };
    (max, face, limiter * 9 / 1000 * 100)
}
const TRIP_KM: usize = 39;
const TRIP_MI: usize = 40;

pub(super) fn distance_readout(meters: f64, mph: bool) -> (u32, usize) {
    let (unit_length, unit) = if mph {
        (1609.344, TRIP_MI)
    } else {
        (1000., TRIP_KM)
    };
    (
        ((meters / unit_length * 10. + 1e-9).floor() % 10_000_000.) as u32,
        unit,
    )
}

const SHADE: Color = [0., 0., 0., 0.56];
const TRACK: Color = [0.78, 0.8, 0.83, 0.62];
const RED: Color = [1., 0.15, 0.18, 1.];
const BLUE: Color = [0.17, 0.59, 1., 1.];
const DEAD_ZONE: f32 = 0.05;
fn indicated_steering(input: f32) -> f32 {
    if !input.is_finite() || input.abs() <= DEAD_ZONE {
        return 0.;
    }
    input.signum() * (input.abs().min(1.) - DEAD_ZONE) / (1. - DEAD_ZONE)
}
use pengvin_mod::overlay::MeshVertex;

// A strip follows two concentric circles. The outermost pixel on each
// side fades to transparent, independent of the screen-space tangent.
#[derive(Default)]
struct Rings {
    vertices: Vec<MeshVertex>,
    indices: Vec<u32>,
}
impl Rings {
    fn arc(
        &mut self,
        center: (f32, f32),
        radius: f32,
        angles: (f32, f32),
        width: f32,
        color: Color,
    ) {
        let (start, end) = (angles.0.min(angles.1), angles.0.max(angles.1));
        let span = (end - start).to_radians();
        if span * radius < 0.01 {
            return;
        }
        let n = ((span / 0.035).ceil() as usize).max(1);
        let half = width.max(1.) / 2.;
        let feather = 0.5;
        let edge = 0.5 / radius;
        self.vertices.reserve(4 * (n + 3));
        self.indices.reserve(18 * (n + 2));
        let base = self.vertices.len() as u32;
        for i in 0..=n + 2 {
            let t = match i {
                0 => -edge,
                j if j == n + 2 => span + edge,
                _ => edge.min(span / 2.) + (span - 2. * edge).max(0.) * ((i - 1) as f32 / n as f32),
            };
            let (sin, cos) = (start.to_radians() + t).sin_cos();
            let alpha = if i == 0 || i == n + 2 {
                0.
            } else {
                color[3] * (span * radius).min(1.)
            };
            for (offset, a) in [
                (-half - feather, 0.),
                (-half + feather, alpha),
                (half - feather, alpha),
                (half + feather, 0.),
            ] {
                self.vertices.push(MeshVertex {
                    x: center.0 + (radius + offset) * sin,
                    y: center.1 - (radius + offset) * cos,
                    r: color[0],
                    g: color[1],
                    b: color[2],
                    a,
                    ..Default::default()
                });
            }
            if i > 0 {
                for j in 0..3 {
                    let p = base + 4 * (i as u32 - 1) + j;
                    self.indices
                        .extend_from_slice(&[p, p + 1, p + 4, p + 1, p + 5, p + 4]);
                }
            }
        }
    }
}
fn point(x: f32, y: f32, r: f32, degrees: f32) -> (f32, f32) {
    let (a, b) = degrees.to_radians().sin_cos();
    (x + r * a, y - r * b)
}
impl Dial<'_> {
    fn sprite(&self, id: usize, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let draw = |dy: f32, c| {
            sprites::draw(
                self.s,
                GLYPH_NAMES.len() + id,
                [
                    self.x + (x - w / 2.) * self.u,
                    self.y + (y - h / 2. + dy) * self.u,
                    w * self.u,
                    h * self.u,
                ],
                c,
            )
        };
        draw(1., [0., 0., 0., SHADE[3] * color[3]]);
        draw(0., color);
    }
    fn label(&self, id: usize, x: f32, y: f32, z: f32) {
        self.sprite(id, x, y, 6.25 * z, 1.5 * z, WHITE);
    }
    fn digit(&self, id: usize, x: f32, y: f32, h: f32, c: Color) {
        if id < 10 && h <= 18. {
            self.sprite(29 + id, x, y, 14.4, 19.2, c);
        } else if id == 12 || id == 13 {
            self.sprite(id, x, y, 24., 24., c);
        } else {
            self.sprite(id, x, y, h * 1.2, h * 1.8, c);
        }
    }
    fn num(&self, mut v: u32, x: f32, y: f32, h: f32, c: Color) {
        let n = v.checked_ilog10().unwrap_or(0);
        let mut end = x + n as f32 * h * 0.39;
        loop {
            self.digit((v % 10) as usize, end, y, h, c);
            v /= 10;
            if v == 0 {
                break;
            }
            end -= h * 0.78;
        }
    }
    fn distance(&self, meters: f64, mph: bool, x: f32, y: f32) {
        let (mut value, unit) = distance_readout(meters, mph);
        self.s.rect(
            self.x + (x - 47.) * self.u,
            self.y + (y - 11.) * self.u,
            94. * self.u,
            22. * self.u,
            [0.04, 0.05, 0.07, 0.58],
            3. * self.u,
        );
        for i in (0..7).rev() {
            self.sprite(
                29 + (value % 10) as usize,
                x - 37. + i as f32 * 8.7 + if i == 6 { 4. } else { 0. },
                y,
                11.25,
                15.,
                WHITE,
            );
            value /= 10;
        }
        self.disk(x + 12.7, y + 4., 0.9, WHITE);
        self.label(unit, x + 33., y + 1., 10.);
    }
    pub(super) fn conditions(&self, values: [Option<f32>; 2], x: f32, y: f32, r: f32) {
        for (i, value) in values.into_iter().enumerate() {
            let cx = x + i as f32 * r * 2.9;
            let col = match value {
                None => DIM,
                Some(v) if v < 0.10 => RED,
                Some(v) if v < 0.25 => [1., 0.75, 0.18, 1.],
                _ => [0.27, 0.70, 0.34, 1.],
            };
            self.curve(cx, y, r, (0., 360.), r * 0.18, [0.10, 0.11, 0.15, 0.85]);
            if let Some(v) = value {
                self.curve(cx, y, r, (0., 360. * v), r * 0.16, col);
            }
            self.icon(37 + i, cx - r * 0.56, y - r * 0.53, r * 1.12, r * 1.06, col);
        }
    }
    fn curve(&self, x: f32, y: f32, r: f32, angles: (f32, f32), w: f32, c: Color) {
        let mut mesh = Rings::default();
        mesh.arc(
            (self.x + x * self.u, self.y + y * self.u),
            r * self.u,
            angles,
            w * self.u,
            c,
        );
        if !mesh.indices.is_empty() {
            self.s.draw_mesh(0, &mesh.vertices, &mesh.indices);
        }
    }
    fn ring(&self, x: f32, fill: f32) {
        self.curve(x, 175., 113., (-135., 135.), 5.5, SHADE);
        self.curve(x, 175., 113., (-135., 135.), 2., TRACK);
        self.curve(
            x,
            175.,
            113.,
            (-135., -135. + 270. * fill.clamp(0., 1.)),
            5.,
            WHITE,
        );
    }
    fn pedal(&self, x: f32, v: f32) {
        self.bar(x - 5., 150., 10., 85., SHADE);
        self.bar(x - 4., 151., 8., 83., TRACK);
        let h = v.clamp(0., 1.) * 83.;
        if h > 0. {
            self.bar(x - 4., 234. - h, 8., h, WHITE);
        }
    }
}
impl Hud {
    pub(super) fn draw_racing(self, s: &Overlay, now: u64) {
        // Keep the outside of the left dial clear of the minimap.
        let u = (0.8 * self.scale * s.height / 1080.).min((s.width - 0.66 * s.height) / 864.);
        if u <= 0. {
            return;
        }
        let d = Dial {
            s,
            u,
            x: s.width * 0.5 - 550. * u,
            y: s.height * 0.975 - 270. * u,
        };
        let g = self.read;
        let fresh = g.fresh(now);
        let live = fresh && g.redline > 0;
        let unit = if self.mph { 16 } else { 15 };
        let speed = speed_readout(self.speed_mps, self.mph).0;
        d.sprite(
            if self.mph { 23 } else { 22 },
            247.,
            175.,
            240.,
            240.,
            WHITE,
        );
        d.ring(
            247.,
            speed.unwrap_or(0) as f32 / if self.mph { 200. } else { 320. },
        );
        d.label(unit, 247., 133., 16.);
        if let Some(meters) = self.odo_m {
            d.distance(meters, self.mph, 247., 188.);
        }
        d.sprite(54, 550., 147., 234., 76., WHITE);
        d.label(if self.mph { 56 } else { 55 }, 515., 169., 13.);
        d.bar(549., 121., 1., 54., TRACK);
        if let Some(v) = speed {
            d.num(v, 491., 139., if v >= 1000 { 29. } else { 37. }, WHITE);
        } else {
            d.digit(14, 491., 139., 37., WHITE)
        }

        let ink = if fresh && now < g.refused_until {
            RED
        } else {
            WHITE
        };
        let (gear, alpha) = self.gear_frame(now);
        let glyph = |id, x, w| {
            // Index 11 is R. A refused shift still turns it red.
            let ink = if id == 11 && ink == WHITE {
                REVERSE_INK
            } else {
                ink
            };
            d.sprite(
                41 + id,
                x,
                146.,
                w,
                w * 1.5,
                [ink[0], ink[1], ink[2], alpha],
            )
        };
        let gear = gear.unwrap_or(-2);
        match gear {
            10..=16 => {
                glyph(1, 566., 37.);
                glyph((gear - 10) as usize, 590., 37.);
            }
            1..=9 => glyph(gear as usize, 580., 54.),
            -1 => glyph(10, 580., 54.),
            0 => glyph(11, 580., 54.),
            _ => glyph(12, 580., 54.),
        }
        d.digit(if self.manual { 12 } else { 13 }, 642., 144., 13., WHITE);
        d.conditions(self.condition, 525., 244., 17.);
        let [gas, brake, steer] = self.axes;
        d.pedal(402., brake);
        d.pedal(698., gas);
        let (max, face, red_from) = tach_scale(g.redline);
        d.sprite(face, 853., 175., 240., 240., WHITE);
        d.label(17, 853., 131., 14.);
        let frac = g.rpm as f32 / (max * 1000) as f32;
        d.ring(853., if live { frac } else { 0. });
        if live {
            let start = -135. + 270. * red_from as f32 / (max * 1000) as f32;
            d.curve(853., 175., 113., (start.min(131.), 135.), 5., RED);
            let a = -135. + 270. * frac.min(1.);
            d.curve(853., 175., 113., (a - 0.64, a + 0.64), 11., WHITE);
        }
        let angle = indicated_steering(steer) * 90.;
        d.curve(853., 205., 40., (-90., 90.), 5., SHADE);
        d.curve(853., 205., 40., (-90., 90.), 3., TRACK);
        d.curve(853., 205., 40., (0., angle), 4., WHITE);
        d.bar(852., 158., 2., 13., WHITE);
        let (x, y) = point(853., 205., 40., angle);
        d.disk(x, y, 4., WHITE);
        // Keep the outlined Classic sprites only for active lamps.
        let idle = [0.86, 0.86, 0.86, 0.27];
        for (i, center) in [478., 622.].into_iter().enumerate() {
            d.icon(
                if self.arrows[i] { 19 + i } else { 34 + i },
                center - 16.,
                192.,
                32.,
                25.,
                if self.arrows[i] { GREEN } else { idle },
            );
        }
        let (lamp, color) = match self.light {
            Some(Light::High) => (22, BLUE),
            Some(Light::Low) => (21, GREEN),
            _ => (36, idle),
        };
        d.icon(lamp, 533., 191., 34., 27., color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn limiter_sits_inside_the_red_zone() {
        for limiter in (3000..=15000).step_by(50) {
            let (max, face, red) = tach_scale(limiter);
            assert!(red < limiter && limiter + 500 <= max * 1000);
            assert!(limiter - red >= limiter / 11);
            assert!(ART_NAMES[face].starts_with("tach"));
        }
        assert_eq!(tach_scale(8200), (9, 60, 7300));
    }
    #[test]
    fn distance_switches_units_without_resetting() {
        assert_eq!(distance_readout(999999900., false).0, 9999999);
        assert_eq!(distance_readout(1e9, false).0, 0);
        assert_eq!(distance_readout(1609344000., true).0, 0);
        for (m, km, mi) in [
            (0., 0, 0),
            (99.99, 0, 0),
            (100., 1, 0),
            (160.9344, 1, 1),
            (1000., 10, 6),
            (1609.344, 16, 10),
            (12345., 123, 76),
        ] {
            assert_eq!(distance_readout(m, false), (km, TRIP_KM));
            assert_eq!(distance_readout(m, true), (mi, TRIP_MI));
        }
    }
    #[test]
    fn steering_is_quiet_then_continuous() {
        for value in [-0.05, -0.01, 0., 0.04, 0.05, f32::NAN] {
            assert_eq!(indicated_steering(value), 0.);
        }
        assert!(indicated_steering(0.0501) < 0.001);
        assert!(indicated_steering(0.051) > 0.);
        assert_eq!(indicated_steering(1.), 1.);
        assert_eq!(indicated_steering(-1.), -1.);
        assert_eq!(indicated_steering(-0.3), -indicated_steering(0.3));
    }
    #[test]
    fn rings_have_uniform_width_in_output_pixels() {
        for scale in [0.6, 1., 2., 3.6] {
            let mut m = Rings::default();
            m.arc((10., 30.), 113. * scale, (-135., 135.), 5. * scale, RED);
            assert!(m.indices.iter().all(|i| (*i as usize) < m.vertices.len()));
            for v in m.vertices.chunks_exact(4) {
                let r = |p: MeshVertex| (p.x - 10.).hypot(p.y - 30.);
                assert!((r(v[2]) - r(v[1]) + 1. - 5. * scale).abs() < 0.001);
                assert_eq!((v[0].a, v[3].a), (0., 0.));
            }
        }
    }
    #[test]
    fn trip_ignores_pauses_and_missing_samples() {
        let mut trip = Trip::default();
        trip.update(0, Some(10.));
        trip.update(100, Some(20.));
        trip.update(200, None);
        trip.update(300, Some(25.));
        trip.pause();
        trip.update(400, Some(10.));
        trip.update(1400, Some(50.));
        assert_eq!(trip.meters, 1.5);
    }
}
