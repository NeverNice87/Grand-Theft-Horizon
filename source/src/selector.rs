//! Manual selector and proportional brake/throttle mixing.
//! Speeds are unsigned metres per second. No gear number implies reverse:
//! zero is the first physical ratio on some motorbikes.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Position {
    #[default]
    Forward,
    Reverse,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub motorcycle: bool,
    pub engine_off: bool,
    pub lt: f32,
    pub rt: f32,
    pub handbrake: bool,
    pub speed: Option<f32>,
    pub delta: i32,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pedals {
    pub gas: f32,
    pub brake: f32,
}
#[derive(Default, Debug)]
pub struct Selector {
    pub position: Position,
    braking: bool,
    throttle: bool,
    overlap: bool,
    burnout: bool,
    driving: bool,
    slow: bool,
    handbrake_blip: bool,
    stationary_clutch: bool,
    open: bool,
}
#[derive(Default, PartialEq, Debug)]
pub struct Command {
    pub shift: i32,
    pub first: bool,
    // None leaves both pedals entirely to the game.
    pub pedals: Option<Pedals>,
    pub burnout: bool,
}

pub const TRIGGER_ON: f32 = 0.075;
pub fn reverse_speed(speed: Option<f32>) -> bool {
    speed.is_some_and(|v| (0.0..=7.0 / 3.6).contains(&v))
}
pub fn stopped(speed: Option<f32>) -> bool {
    speed.is_some_and(|v| (0.0..=0.12).contains(&v))
}
pub fn burnout_pressure(lt: f32, rt: f32, active: bool) -> bool {
    let min = if active { 0.65 } else { 0.80 };
    lt.is_finite() && rt.is_finite() && lt >= min && rt >= min
}
fn trigger(prev: bool, value: f32) -> bool {
    value.is_finite() && value >= if prev { 0.035 } else { TRIGGER_ON }
}
impl Selector {
    pub fn step(&mut self, gear: i32, can_reverse: bool, input: Input) -> Command {
        use Position::*;
        self.braking = trigger(self.braking, input.lt);
        self.throttle = trigger(self.throttle, input.rt);
        // Only the first-to-R transition gets the wider parking tolerance.
        let stopped = stopped(input.speed);
        let mut cmd = Command::default();
        let was_reverse = self.position == Reverse;
        match self.position {
            Reverse if !can_reverse || input.delta > 0 => {
                self.position = Forward;
                cmd.first = true;
            }
            Reverse => {}
            Forward
                if input.delta < 0
                    && (stopped
                        || (gear == 1 && !input.motorcycle && reverse_speed(input.speed))) =>
            {
                if gear > 1 {
                    cmd.first = true;
                } else if can_reverse {
                    self.position = Reverse;
                }
            }
            Forward => cmd.shift = input.delta,
        }
        let lt = if self.braking { input.lt.min(1.) } else { 0. };
        let rt = if self.throttle { input.rt.min(1.) } else { 0. };
        self.slow = input
            .speed
            .is_none_or(|v| v <= if self.slow { 4.0 } else { 3.0 });

        // Let the game see the physical pair and apply its own burnout
        // behaviour. Keep the chosen forward ratio and the clutch engaged.
        self.burnout = !was_reverse
            && self.position == Forward
            && input.delta == 0
            && !input.handbrake
            && input
                .speed
                .is_some_and(|s| (0.0..=if self.burnout { 4.0 } else { 1.5 }).contains(&s))
            && burnout_pressure(lt, rt, self.burnout);
        cmd.burnout = self.burnout;
        // Outside a burnout, partial braking requires a deliberate
        // throttle advantage. Separate engage/release thresholds avoid chatter.
        let (minimum, margin) = if self.overlap {
            (0.25, 0.07)
        } else {
            (0.35, 0.15)
        };
        self.overlap = self.braking && lt < 0.90 && rt >= minimum && rt >= lt + margin;
        self.driving = self.burnout || (self.throttle && (!self.braking || self.overlap));
        let reverse = self.position == Reverse;
        // First gear already free-revs on the native handbrake. Elsewhere
        // open the driveline without changing ratios or throttle.
        // Only latch from standstill, never during a moving handbrake turn.
        self.stationary_clutch = input.handbrake
            && (reverse || gear + cmd.shift > 1)
            && !cmd.first
            && (stopped || (self.stationary_clutch && input.speed.is_some_and(|v| v <= 0.45)));
        self.handbrake_blip =
            input.handbrake && gear == 1 && !reverse && !self.braking && cmd.shift == 0;
        if !self.burnout && (reverse || was_reverse || self.braking) {
            let gas = if !self.driving {
                0.
            } else if reverse {
                -rt
            } else {
                rt
            };
            cmd.pedals = Some(Pedals { gas, brake: lt });
        }
        cmd
    }

    /// Called on every gearbox update. All three speeds are in radians/s.
    /// Use the model's own idle speed, with a fallback for invalid telemetry.
    pub fn disconnect(&mut self, revs: f32, idle: f32, redline: f32) -> bool {
        let idle = if idle.is_finite() && idle > 0. && idle < redline * 0.6 {
            idle
        } else {
            90.
        };
        let low_rpm = revs.is_finite() && revs <= idle * if self.open { 1.20 } else { 1.07 };
        // In first with A held, allow the game's own RPM decay on an RT lift.
        // Skip only the speed-based cut. Never reconnect an open clutch here.
        let stop_cut = self.slow && (!self.handbrake_blip || self.open || !revs.is_finite());
        self.open = self.stationary_clutch
            || (!self.driving && (stop_cut || low_rpm || (self.open && self.braking)));
        self.open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drive(lt: f32, rt: f32, speed: f32, delta: i32) -> Input {
        Input {
            lt,
            rt,
            handbrake: false,
            speed: Some(speed),
            delta,
            ..Default::default()
        }
    }
    fn pedal(gas: f32, brake: f32) -> Option<Pedals> {
        Some(Pedals { gas, brake })
    }
    #[test]
    fn first_gear_handbrake_lift_leaves_revs_to_the_game_until_idle() {
        let mut s = Selector::default();
        let held = |rt| Input {
            handbrake: true,
            ..drive(0., rt, 0., 0)
        };
        for (rt, rpm) in [
            (0.8, 5000.),
            (0., 5000.),
            (0.01, 4800.),
            (0.8, 4550.),
            (0., 4700.),
            (0., 1250.),
        ] {
            assert_eq!(s.step(1, true, held(rt)).pedals, None);
            assert!(!s.disconnect(rpm / 9.549297, 100., 700.));
        }
        assert!(s.disconnect(100., 100., 700.));
        // No re-engagement from a spike after the clutch has opened.
        assert!(s.disconnect(500., 100., 700.));
        s.step(1, true, held(0.5));
        assert!(!s.disconnect(100., 100., 700.));
    }
    #[test]
    fn handbrake_exception_ends_with_a_release_lt_or_a_different_gear() {
        let held = Input {
            handbrake: true,
            ..drive(0., 0., 0., 0)
        };
        for (gear, input, pos) in [
            (1, drive(0., 0., 0., 0), Position::Forward),
            (
                1,
                Input {
                    lt: 1.,
                    rt: 1.,
                    ..held
                },
                Position::Forward,
            ),
            (2, held, Position::Forward),
            (1, held, Position::Reverse),
        ] {
            let mut s = Selector {
                position: pos,
                ..Default::default()
            };
            s.step(gear, true, input);
            assert!(s.disconnect(524., 100., 700.));
        }
    }
    #[test]
    fn held_brake_never_reverses_or_creeps() {
        for gear in 1..=16 {
            let mut s = Selector::default();
            for speed in [22., 6., 3.1, 2.9, 3.2, 0.2, 0., 0.04, 0., 0.] {
                let cmd = s.step(gear, true, drive(1., 0., speed, 0));
                assert_eq!(s.position, Position::Forward);
                assert!(!cmd.first && cmd.shift == 0);
                assert_eq!(cmd.pedals, pedal(0., 1.));
                if speed <= 2.9 || speed == 3.2 {
                    assert!(s.disconnect(300., 90., 720.));
                    assert!(s.disconnect(80., 90., 720.));
                }
            }
            assert_eq!(s.step(gear, true, drive(0., 0., 0., 0)).pedals, None);
            assert!(s.disconnect(120., 90., 720.));
            s.step(gear, true, drive(0., 0.4, 0., 0));
            assert!(!s.disconnect(80., 90., 720.));
        }
    }
    #[test]
    fn first_and_reverse_are_individual_downshifts() {
        for gear in 2..=16 {
            let mut s = Selector::default();
            let cmd = s.step(gear, true, drive(1., 0., 0., -1));
            assert!(cmd.first);
            assert_eq!(cmd.shift, 0);
            assert_eq!(s.position, Position::Forward);
            assert_eq!(s.step(1, true, drive(1., 0., 0., -1)).pedals, pedal(0., 1.));
            assert_eq!(s.position, Position::Reverse);
            assert!(s.disconnect(100., 90., 720.));
            assert_eq!(
                s.step(1, true, drive(0., 0.6, 0., 0)).pedals,
                pedal(-0.6, 0.)
            );
            assert!(!s.disconnect(100., 90., 720.));
            for speed in [8., 0.5, 0., 0.] {
                assert_eq!(
                    s.step(1, true, drive(0.7, 0., speed, 0)).pedals,
                    pedal(0., 0.7)
                );
                assert_eq!(s.position, Position::Reverse);
            }
            assert!(s.step(1, true, drive(0., 0., 0., 1)).first);
            assert_eq!(s.position, Position::Forward);
        }
    }
    #[test]
    fn rolling_reverse_only_in_first_at_parking_speed() {
        for (gear, kmh, bike, expected) in [
            (1, 7., false, true),
            (1, 7.1, false, false),
            (2, 5., false, false),
            (1, 5., true, false),
        ] {
            let mut s = Selector::default();
            let cmd = s.step(
                gear,
                true,
                Input {
                    motorcycle: bike,
                    ..drive(1., 0., kmh / 3.6, -1)
                },
            );
            assert_eq!(s.position == Position::Reverse, expected);
            assert!(!cmd.first);
        }
    }
    #[test]
    fn rolling_downshifts_and_motorbikes() {
        for (can, speed) in [(false, Some(0.)), (true, Some(2.0)), (true, None)] {
            let mut s = Selector::default();
            s.step(
                1,
                can,
                Input {
                    speed,
                    lt: 1.,
                    delta: -1,
                    ..Default::default()
                },
            );
            s.step(1, can, drive(1., 0., 0., 0));
            assert_eq!(s.position, Position::Forward);
        }
        let cmd = Selector::default().step(5, true, drive(1., 0., 1., -1));
        assert_eq!(cmd.shift, -1);
        assert!(!cmd.first);
    }
    #[test]
    fn partial_pressure_and_full_braking_at_speed() {
        for (dir, sign) in [(Position::Forward, 1.), (Position::Reverse, -1.)] {
            let mut s = Selector {
                position: dir,
                ..Default::default()
            };
            for (lt, rt, engaged) in [
                (0.4, 0.4, false),
                (0.4, 0.8, true),
                (0.4, 0.51, true),
                (0.4, 0.44, false),
                (0.3, 1., true),
                (0.9, 1., false),
                (1., 1., false),
                (1., 0., false),
            ] {
                let cmd = s.step(2, true, drive(lt, rt, 2.5, 0));
                assert_eq!(cmd.pedals, pedal(if engaged { sign * rt } else { 0. }, lt));
                assert_eq!(s.disconnect(100., 100., 670.), !engaged);
            }
        }
    }
    #[test]
    fn native_burnout_in_forward_only_then_immediate_brake() {
        for gear in 1..=8 {
            let mut s = Selector::default();
            for (lt, rt, speed) in [(1., 1., 0.), (0.8, 1., 0.1), (1., 0.7, 2.0)] {
                let cmd = s.step(gear, true, drive(lt, rt, speed, 0));
                assert!(cmd.burnout && !cmd.first && cmd.shift == 0);
                assert_eq!(cmd.pedals, None);
                assert!(!s.disconnect(80., 100., 700.));
            }
            assert_eq!(
                s.step(gear, true, drive(1., 0., 0., 0)).pedals,
                pedal(0., 1.)
            );
            assert!(s.disconnect(550., 100., 700.));
            assert_eq!(s.position, Position::Forward);
        }
    }
    #[test]
    fn no_burnout_in_reverse_with_handbrake_or_without_speed() {
        for (position, handbrake, speed) in [
            (Position::Reverse, false, Some(0.)),
            (Position::Forward, true, Some(0.)),
            (Position::Forward, false, None),
            (Position::Forward, false, Some(12.)),
        ] {
            let mut s = Selector {
                position,
                ..Default::default()
            };
            let cmd = s.step(
                1,
                true,
                Input {
                    handbrake,
                    speed,
                    ..drive(1., 1., 0., 0)
                },
            );
            assert!(!cmd.burnout);
            assert_eq!(cmd.pedals, pedal(0., 1.));
        }
    }
    #[test]
    fn low_rpm_hysteresis_and_reengagement() {
        let mut s = Selector::default();
        s.step(2, true, drive(0., 0., 7., 0));
        assert!(!s.disconnect(140., 100., 700.));
        assert!(s.disconnect(105., 100., 700.));
        assert!(s.disconnect(113., 100., 700.));
        assert!(!s.disconnect(126., 100., 700.));
        assert!(s.disconnect(100., 100., 700.));
        s.step(2, true, drive(0., 0.5, 7., 0));
        assert!(!s.disconnect(90., 100., 700.));
    }
}

#[cfg(test)]
#[test]
fn stationary_handbrake_does_not_cut_throttle_or_affect_a_moving_turn() {
    for gear in 2..=16 {
        let mut s = Selector::default();
        for (v, held, open) in [
            (12., true, false),
            (0.5, true, false),
            (0., true, true),
            (0.22, true, true),
            (0., false, false),
        ] {
            let cmd = s.step(
                gear,
                true,
                Input {
                    speed: Some(v),
                    handbrake: held,
                    rt: 0.9,
                    ..Default::default()
                },
            );
            assert_eq!(cmd, Command::default());
            assert_eq!(s.disconnect(500., 100., 700.), open);
        }
    }
    let mut s = Selector::default();
    let cmd = s.step(
        1,
        true,
        Input {
            speed: Some(0.),
            handbrake: true,
            rt: 0.8,
            delta: -1,
            ..Default::default()
        },
    );
    assert_eq!(cmd.pedals.unwrap().gas, -0.8);
    assert!(s.disconnect(400., 100., 700.));
}
