//! Same curve and expiry as Progressive Steering 0.1.0.
use super::game::Car;
use pengvin_mod::input::{PAD_MENU, Pad};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
const STOCK: u8 = 10;
const VALID_MS: u64 = 250;

// Interpolate between x*|x| and x. No threshold, timer or input history.
fn curve(x: f32, level: u8) -> f32 {
    if level >= STOCK || !(0.0..1.0).contains(&x.abs()) {
        return x;
    }
    let linear = f32::from(level - 1) / 9.;
    x * (linear + (1. - linear) * x.abs())
}

#[derive(Default)]
pub struct Steering(AtomicU64);
impl Steering {
    pub fn reset(&self) {
        self.0.store(0, Relaxed);
    }
    pub fn update(&self, car: Car, level: i64, bikes: bool, now: u64) {
        if !(1..10).contains(&level) || (car.motorcycle && !bikes) || !car.steering_available() {
            self.reset();
        } else {
            self.0
                .store(((now + VALID_MS) << 8) | level as u64, Relaxed);
        }
    }
    pub fn apply(&self, pad: &mut Pad, now: u64) {
        let snapshot = self.0.load(Relaxed);
        if now < snapshot >> 8 && pad.buttons & PAD_MENU == 0 {
            pad.left_x = curve(pad.left_x, snapshot as u8);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_levels_and_stick_positions() {
        for n in 1..=10 {
            let mut last = -1.;
            for i in 0..=32767 {
                let x = i as f32 / 32767.;
                let y = curve(x, n);
                assert!(y > last && y <= x);
                assert_eq!(curve(-x, n), -y);
                if n == 10 {
                    assert_eq!(y, x)
                } else if i != 0 && i != 32767 {
                    assert!(y > 0. && y < curve(x, n + 1))
                }
                last = y;
            }
            assert_eq!(curve(0., n), 0.);
            assert_eq!(curve(1., n), 1.);
        }
    }
    #[test]
    fn example() {
        assert_eq!(curve(0.1, 10), 0.1);
        assert!((curve(0.1, 5) - 0.05).abs() < 1e-6);
        assert!((curve(-0.1, 1) + 0.01).abs() < 1e-6);
    }
}
