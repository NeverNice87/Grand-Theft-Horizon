mod racing;
mod sprites;
use crate::{controls::MAX_AGE, game::Light, gear::Reading};
use pengvin_mod::overlay::Overlay;
pub use racing::Trip;

#[derive(Clone, Copy, Default)]
pub struct Hud {
    pub vehicle: crate::game::Handle,
    pub racing: bool,
    pub condition: [Option<f32>; 2],
    pub shift: Option<(u64, i32)>,
    pub axes: [f32; 3],
    pub odo_m: Option<f64>,
    pub stamp: u64,
    pub speed_mps: Option<f32>,
    pub mph: bool,
    pub read: Reading,
    pub manual: bool,
    pub arrows: [bool; 2],
    pub light: Option<Light>,
    pub scale: f32,
}

// Runs on the overlay clock, including frames between script updates.
// Only the render copy is filtered. Never feed this back into the gearbox.
#[derive(Default)]
pub struct Tach {
    last: Option<(crate::game::Handle, u64)>,
    rpm: f32,
    rev: f32,
}

impl Tach {
    pub fn animate(&mut self, hud: &mut Hud, now: u64) {
        let g = &mut hud.read;
        if hud.scale <= 0.
            || now.saturating_sub(hud.stamp) >= MAX_AGE
            || !g.fresh(now)
            || g.redline == 0
        {
            self.last = None;
            return;
        }
        let target = g.rpm as f32;
        let previous = self.last.replace((hud.vehicle, now));
        if let Some((id, at)) = previous
            && id == hud.vehicle
            && now >= at
            && now - at < 150
        {
            let shifting = hud.shift.is_some_and(|(t, _)| now.saturating_sub(t) < 120);
            let gap = (self.rev - g.rev).abs();
            let tau = if shifting || g.rev >= 0.97 {
                14.
            } else {
                48. - 32. * ((gap - 0.035) / 0.12).clamp(0., 1.)
            };
            let weight = (-((now - at) as f32) / tau).exp();
            self.rpm = target + (self.rpm - target) * weight;
            self.rev = g.rev + (self.rev - g.rev) * weight;
            if (self.rpm - target).abs() < 0.5 {
                self.rpm = target;
                self.rev = g.rev;
            }
        } else {
            self.rpm = target;
            self.rev = g.rev;
        }
        g.rpm = self.rpm.round() as u32;
        g.rev = self.rev;
    }
}

type Color = [f32; 4];
const WHITE: Color = [0.992, 0.986, 1., 1.];
const BLACK: Color = [0.065, 0.058, 0.09, 1.];
const SLATE: Color = [0.182, 0.18, 0.213, 0.96];
const GREY: Color = [0.82, 0.815, 0.86, 1.];
const GREEN: Color = [0.32, 1., 0.61, 1.];
const MINT: Color = [0.44, 0.89, 0.82, 1.];
const PINK: Color = [1., 0.657, 0.779, 1.];
const LILAC: Color = [0.65, 0.55, 0.995, 1.];
const DANGER: Color = [1., 0.32, 0.37, 1.];
const DIM: Color = [0.48, 0.48, 0.53, 0.78];
// R stands apart from the forward gears.
const REVERSE_INK: Color = [0.66, 0.665, 0.70, 1.];

// Sprite order in assets/hud.pak, also read by tools/pack-hud.py.
const GLYPH_NAMES: &[&str] = &[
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
    "kmh",
    "rpm",
    "gears",
    "guard",
    "dash",
    "left",
    "right",
    "low",
    "high",
    "small0",
    "small1",
    "small2",
    "small3",
    "small4",
    "small5",
    "small6",
    "small7",
    "small8",
    "small9",
    "mph",
    "race/idle-left",
    "race/idle-right",
    "race/idle-light",
    "race/motor",
    "race/pump",
    "odo-km",
    "odo-mi",
];
const KMH_ICON: usize = 14;
const MPH_ICON: usize = 33;

// Use the physical speed, not a rounded metric reading. Transmission and
// camera thresholds always use the original meters per second.
fn speed_readout(mps: Option<f32>, mph: bool) -> (Option<u32>, usize) {
    let (factor, icon) = if mph {
        (3600.0 / 1609.344, MPH_ICON)
    } else {
        (3.6, KMH_ICON)
    };
    (mps.map(|speed| (speed * factor).round() as u32), icon)
}

// 1080p design units. The lower two rows stay anchored to the map bottom.
const WIDTH: f32 = 242.;
const READOUT_INSET: f32 = 19.;
const GEAR_RADIUS: f32 = 38.;
const BAR_Y: f32 = 2. * GEAR_RADIUS + 6.;
const HEIGHT: f32 = BAR_Y + 36.;
const SPEED_RIGHT: f32 = WIDTH - 49.;
const SPEED_BASE: f32 = 67.;

struct Dial<'a> {
    s: &'a Overlay,
    x: f32,
    y: f32,
    u: f32,
}
impl Dial<'_> {
    fn icon(&self, id: usize, x: f32, y: f32, w: f32, h: f32, c: Color) {
        sprites::draw(
            self.s,
            id,
            [
                self.x + x * self.u,
                self.y + y * self.u,
                w * self.u,
                h * self.u,
            ],
            c,
        );
    }
    fn disk(&self, x: f32, y: f32, r: f32, c: Color) {
        self.s
            .circle(self.x + x * self.u, self.y + y * self.u, r * self.u, c, 0.);
    }
    fn bar(&self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        if w > 0. {
            self.s.rect(
                self.x + x * self.u,
                self.y + y * self.u,
                (w * self.u).max(1.),
                (h * self.u).max(1.),
                c,
                0.,
            );
        }
    }
    // A numeric cell is independent of the host's adaptive text metrics.
    fn number(&self, mut n: u32, right: f32, base: f32, height: f32, c: Color) {
        let w = height * 27. / 38.;
        let mut x = right - w;
        loop {
            let digit = (n % 10) as usize;
            if height <= 18. {
                // Extra contour padding outside the original cell, same advance.
                let pad = height * 2. / 38.;
                self.icon(
                    23 + digit,
                    x - pad,
                    base - height - pad,
                    w + 2. * pad,
                    height + 2. * pad,
                    c,
                );
            } else {
                self.icon(digit, x, base - height, w, height, c);
            }
            n /= 10;
            if n == 0 {
                break;
            }
            x -= w;
        }
    }
    fn gear(&self, gear: Option<i32>, alpha: f32, manual: bool, accent: Color) {
        let r = GEAR_RADIUS;
        self.disk(r, r, r, BLACK);
        self.disk(r, r, r - 2., SLATE);
        let mut ink = if gear == Some(0) { REVERSE_INK } else { WHITE };
        ink[3] = alpha;
        match gear {
            Some(g @ 1..=16) => {
                let (height, digits) = if g < 10 { (50., 1.) } else { (36., 2.) };
                let width = digits * height * 27. / 38.;
                self.number(g as u32, r + width / 2., r + height / 2., height, ink);
            }
            _ => self.icon(
                match gear {
                    Some(-1) => 10,
                    Some(0) => 11,
                    _ => 18,
                },
                r - 18.,
                r - 25.,
                36.,
                50.,
                ink,
            ),
        }
        let (x, y) = (r + 33., r - 27.);
        self.disk(x, y, 11., BLACK);
        self.disk(x, y, 9.25, accent);
        let (id, w) = if manual { (12, 11.) } else { (13, 9.) };
        self.icon(id, x - w / 2., y - 5.5, w, 11., BLACK);
    }
    fn odometer(&self, meters: f64, mph: bool, base: f32) {
        let (mut value, _) = racing::distance_readout(meters, mph);
        // The small sprites include outline padding. Reserve a separate
        // decimal cell so even 33.9 stays clear of the dot at small scales.
        const FIRST: f32 = WIDTH - READOUT_INSET - 75.5;
        const ADVANCE: f32 = 7.75;
        const DIGIT_WIDTH: f32 = 8.75;
        const DECIMAL: f32 = FIRST + 5. * ADVANCE + DIGIT_WIDTH + 2.25;
        for i in (0..7).rev() {
            let x = if i == 6 {
                DECIMAL + 2.25
            } else {
                FIRST + i as f32 * ADVANCE
            };
            self.icon(
                23 + (value % 10) as usize,
                x,
                base - 13.,
                DIGIT_WIDTH,
                12.7,
                WHITE,
            );
            value /= 10;
        }
        self.disk(DECIMAL, base - 2.5, 2.1, BLACK);
        self.disk(DECIMAL, base - 2.5, 1.25, WHITE);
        let (unit, w) = if mph { (40, 11.) } else { (39, 13.) };
        self.icon(unit, FIRST + 62.5, base - 11.5, w, 11., MINT);
    }
    fn revs(&self, rev: f32, warn: bool) {
        let span = WIDTH - 3.;
        let inner_y = BAR_Y + 1.5;
        self.bar(0., BAR_Y, WIDTH, 11., BLACK);
        self.bar(1.5, inner_y, span, 8., SLATE);
        let edge = rev.clamp(0., 1.) * span;
        for (start, end, color) in [
            (0., span * 0.75, MINT),
            (span * 0.75, span * 0.875, LILAC),
            (span * 0.875, span, PINK),
        ] {
            self.bar(
                1.5 + start,
                inner_y,
                edge.min(end) - start,
                8.,
                if warn { DANGER } else { color },
            );
        }
        for n in 1..8 {
            self.bar(0.9 + span * n as f32 / 8., inner_y, 1.2, 8., BLACK);
        }
    }
}

impl Hud {
    // Both styles fade only the gear glyph. The badge and backing stay solid.
    fn gear_frame(&self, now: u64) -> (Option<i32>, f32) {
        if !self.read.fresh(now) {
            return (None, 1.);
        }
        let gear = Some(self.read.gear);
        if let Some((at, old)) = self.shift {
            match now.saturating_sub(at) {
                t @ 0..=49 => return (Some(old), 1. - t as f32 / 50.),
                t @ 50..=119 => return (gear, (t - 50) as f32 / 70.),
                _ => {}
            }
        }
        (gear, 1.)
    }

    pub fn draw(self, s: &Overlay, now: u64) {
        if self.scale <= 0. || now.saturating_sub(self.stamp) >= MAX_AGE {
            return;
        }
        sprites::sync(s, self.scale);
        if self.racing {
            self.draw_racing(s, now);
            return;
        }
        let u = (self.scale * s.height / 1080.).clamp(0.65, 4.);
        // Map ends at x=668 on the 3840x2160 reference. Leave a 32px gap.
        // Scale the dial away from the map, anchored on its bottom edge.
        let d = Dial {
            s,
            u,
            x: (s.height * 350. / 1080.).round(),
            y: (s.height - s.height * 27. / 1080. - (HEIGHT + 37.) * u).round(),
        };
        let g = self.read;
        let valid = g.fresh(now);
        let warn = valid && now < g.refused_until;
        let accent = if warn {
            DANGER
        } else if self.manual {
            PINK
        } else {
            MINT
        };
        let (gear, alpha) = self.gear_frame(now);
        d.gear(gear, alpha, self.manual, accent);
        let (speed, unit) = speed_readout(self.speed_mps, self.mph);
        if let Some(value) = speed {
            d.number(
                value.min(9999),
                SPEED_RIGHT,
                SPEED_BASE,
                if value < 1000 { 46. } else { 35. },
                WHITE,
            );
        } else {
            for x in [SPEED_RIGHT - 65., SPEED_RIGHT - 32.] {
                d.icon(18, x, SPEED_BASE - 46., 32., 46., WHITE);
            }
        }
        d.icon(unit, WIDTH - 45., SPEED_BASE - 21., 45., 21., WHITE);
        d.revs(if valid { g.rev } else { 0. }, warn);
        let base = HEIGHT - 2.;
        let status_y = HEIGHT + 19.;
        d.conditions(self.condition, 22., status_y, 14.);
        if warn {
            d.icon(17, 0., base - 18., 123., 19., DANGER);
        } else if valid {
            let rpm = g.rpm.min(99999);
            // The unit stays put across idle speed, even at 999 <-> 1000.
            d.number(
                rpm,
                READOUT_INSET + 51.5,
                base,
                if rpm >= 10000 { 14.4 } else { 18. },
                WHITE,
            );
            d.icon(15, READOUT_INSET + 54., base - 15., 36., 15., GREY);
        }
        if !warn && let Some(meters) = self.odo_m {
            d.odometer(meters, self.mph, base);
        }
        for (i, x) in [110., 192.].into_iter().enumerate() {
            d.icon(
                19 + i,
                x,
                status_y - 8.5,
                22.,
                17.,
                if self.arrows[i] { GREEN } else { DIM },
            );
        }
        let color = match self.light {
            Some(Light::Low) => GREEN,
            Some(Light::High) => [0.35, 0.68, 1., 1.],
            _ => DIM,
        };
        d.icon(
            if self.light == Some(Light::High) {
                22
            } else {
                21
            },
            151.,
            status_y - 9.,
            23.,
            18.,
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample(tach: &mut Tach, t: u64, rpm: u32, vehicle: u64, shift: bool) -> Reading {
        let mut hud = Hud {
            vehicle: [vehicle, 1],
            stamp: t,
            scale: 1.,
            shift: shift.then_some((0, 2)),
            read: Reading {
                seen: Some(t),
                rpm,
                rev: rpm as f32 / 8000.,
                redline: 8000,
                ..Default::default()
            },
            ..Default::default()
        };
        tach.animate(&mut hud, t);
        hud.read
    }
    #[test]
    fn tach_interpolates_both_directions_at_different_frame_rates() {
        for step in [4, 8, 16, 32] {
            let mut tach = Tach::default();
            let mut last = sample(&mut tach, 0, 1000, 1, false);
            for t in (step..=96).step_by(step as usize) {
                let next = sample(&mut tach, t, 1200, 1, false);
                assert!(last.rev < next.rev && next.rpm < 1200);
                last = next;
            }
            assert_eq!(last.rpm, 1173);
            let down = sample(&mut tach, 112, 1000, 1, false);
            assert!(down.rev < last.rev && down.rpm > 1000);
        }
    }
    #[test]
    fn tach_tracks_shifts_and_resets_after_pause_or_vehicle_change() {
        let mut tach = Tach::default();
        sample(&mut tach, 0, 6000, 1, false);
        assert!(sample(&mut tach, 64, 4000, 1, true).rpm < 4030);
        assert_eq!(sample(&mut tach, 80, 900, 2, false).rpm, 900);
        assert_eq!(sample(&mut tach, 380, 3000, 2, false).rpm, 3000);
        tach.animate(&mut Hud::default(), 390);
        assert_eq!(sample(&mut tach, 400, 0, 2, false).rpm, 0);
    }

    #[test]
    fn both_styles_fade_up_down_and_reverse_only_for_fresh_readings() {
        for (old, new) in [(1, 2), (10, 9), (1, 0), (0, 1), (-1, 1)] {
            let hud = Hud {
                read: Reading {
                    seen: Some(100),
                    gear: new,
                    ..Default::default()
                },
                shift: Some((100, old)),
                ..Default::default()
            };
            assert_eq!(hud.gear_frame(100), (Some(old), 1.));
            assert_eq!(hud.gear_frame(125), (Some(old), 0.5));
            assert_eq!(hud.gear_frame(150), (Some(new), 0.));
            assert_eq!(hud.gear_frame(185), (Some(new), 0.5));
            assert_eq!(hud.gear_frame(220), (Some(new), 1.));
            assert_eq!(hud.gear_frame(1000), (None, 1.));
        }
    }

    #[test]
    fn units_follow_speed_without_rounding_twice() {
        for (mps, kmh, mph) in [
            (0., 0, 0),
            (0.2, 1, 0),
            (25., 90, 56),
            (26.8224, 97, 60),
            (100. / 3.6, 100, 62),
            (50., 180, 112),
        ] {
            assert_eq!(speed_readout(Some(mps), false), (Some(kmh), KMH_ICON));
            assert_eq!(speed_readout(Some(mps), true), (Some(mph), MPH_ICON));
        }
        assert_eq!(speed_readout(None, true), (None, MPH_ICON));
        assert_eq!(speed_readout(None, false), (None, KMH_ICON));
        assert_eq!(GLYPH_NAMES[MPH_ICON], "mph");
        assert_eq!(GLYPH_NAMES[KMH_ICON], "kmh");
        assert_ne!(sprites::master(MPH_ICON), sprites::master(KMH_ICON));
    }
}
