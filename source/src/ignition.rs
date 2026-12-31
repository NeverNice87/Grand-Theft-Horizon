//! The game plays an engine start, but its RPM jumps straight to idle. Show
//! the short rev flare on the gauges. Display only: nothing is written back.
use crate::gear::Reading;

// The start waits this long for the first engine telemetry.
const WAIT: u64 = 4000;
const RISE: u64 = 300;
const HOLD: u64 = 120;
const FALL: u64 = 750;

#[derive(Default)]
pub struct Ignition {
    running: Option<bool>,
    armed: Option<u64>,
    start: Option<u64>,
}
impl Ignition {
    pub fn apply(&mut self, now: u64, running: Option<bool>, electric: bool, read: &mut Reading) {
        if let Some(on) = running {
            if !on {
                self.armed = None;
                self.start = None;
            } else if self.running == Some(false) {
                self.armed = Some(now);
            }
            self.running = running;
        }
        if electric || self.armed.is_some_and(|t| now.saturating_sub(t) > WAIT) {
            self.armed = None;
            self.start = None;
        }
        if !read.fresh(now) || read.redline == 0 {
            return;
        }
        if read.rpm > 0 && self.armed.take().is_some() {
            self.start = Some(now);
        }
        let Some(start) = self.start else { return };
        let t = now.saturating_sub(start);
        if t >= RISE + HOLD + FALL {
            self.start = None;
            return;
        }
        let idle = read.rpm as f32;
        let peak = (read.redline as f32 * 0.32).max(idle);
        let shown = if t < RISE {
            let left = 1. - t as f32 / RISE as f32;
            peak * (1. - left * left * left)
        } else {
            let p = t.saturating_sub(RISE + HOLD) as f32 / FALL as f32;
            peak + (idle - peak) * p * p * (3. - 2. * p)
        };
        // Real throttle above the flare always wins.
        let shown = if idle >= peak { idle } else { shown };
        read.rpm = shown.round() as u32;
        read.rev = shown / read.redline as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn show(i: &mut Ignition, now: u64, on: bool, electric: bool, rpm: u32) -> u32 {
        let mut read = Reading {
            seen: Some(now),
            rpm,
            redline: 8000,
            ..Default::default()
        };
        i.apply(now, Some(on), electric, &mut read);
        read.rpm
    }
    #[test]
    fn start_flares_once_and_settles_at_idle() {
        let mut i = Ignition::default();
        assert_eq!(show(&mut i, 0, false, false, 0), 0);
        // Cranking: running, but no revs yet.
        assert_eq!(show(&mut i, 100, true, false, 0), 0);
        assert_eq!(show(&mut i, 900, true, false, 1000), 0);
        assert!(show(&mut i, 1050, true, false, 1000) > 2000);
        assert_eq!(show(&mut i, 1250, true, false, 1000), 2560);
        let falling = show(&mut i, 1700, true, false, 1000);
        assert!((1000..2560).contains(&falling));
        assert_eq!(show(&mut i, 2100, true, false, 1000), 1000);
        assert_eq!(show(&mut i, 2200, true, false, 1000), 1000);
    }
    #[test]
    fn no_flare_for_electric_or_already_running_cars() {
        let mut i = Ignition::default();
        assert_eq!(show(&mut i, 0, true, false, 1000), 1000);
        let mut i = Ignition::default();
        show(&mut i, 0, false, true, 0);
        assert_eq!(show(&mut i, 10, true, true, 1000), 1000);
    }
    #[test]
    fn switching_off_cancels_and_throttle_wins() {
        let mut i = Ignition::default();
        show(&mut i, 0, false, false, 0);
        assert_eq!(show(&mut i, 10, true, false, 5000), 5000);
        show(&mut i, 20, false, false, 0);
        assert_eq!(show(&mut i, 30, false, false, 0), 0);
    }
}
