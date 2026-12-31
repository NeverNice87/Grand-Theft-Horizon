//! Limit the orbit of the live follow camera.
//! Camera layout checked on 1.0.2.3.
//! GTA still computes the camera, zoom and suspension response.
use crate::{controls::MAX_AGE, gear::Target, lock, ms};
use pengvin_mod::{Host, hooks::Regs, title::plausible};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering::*},
};
use std::time::Instant;

pub const STOCK: i64 = 10;
pub const DEFAULT_RETURN: i64 = 5;

/// Return speed used while "Auto" is on: a small swing returns more calmly.
pub fn auto_return_speed(swing_level: i64) -> i64 {
    match swing_level {
        ..=3 => 1,
        4..=6 => 3,
        _ => DEFAULT_RETURN,
    }
}

fn return_scale(level: i64) -> f32 {
    1. + (level.clamp(1, 10) - DEFAULT_RETURN) as f32 * 0.1
}
const FORWARD_DEGREES: [f32; 10] = [0., 4., 8., 12., 21., 32., 46., 63., 81., 99.];
const REVERSE_DEGREES: [f32; 10] = [0., 2., 4., 6., 9., 12., 16., 20., 25., 32.];
const MOVING: f32 = 0.25;
const SITES: [usize; 2] = [0xfbceb5, 0x3223153];
const FINISH: usize = 0xfbcf70;
const DIRECTOR: usize = 0x99fece8;
const ACTIVE: usize = 0x238;

const TURN_TO_FRONT: f32 = 15. / 3.6;
const BACKING_MS: u64 = 3000;

// Classify vehicle motion separately from deciding when to change views.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Reverse { after_look: bool, assist: bool },
}

#[derive(Default, Debug, PartialEq, Eq)]
enum Tracking {
    #[default]
    Idle,
    Forward,
    Backing {
        after_look: bool,
        moving_since: Option<u64>,
    },
    Sliding {
        aligned_since: Option<u64>,
    },
    FreeLook {
        last_input_ms: u64,
    },
}

impl Tracking {
    fn release(&mut self) {
        if matches!(
            self,
            Self::Forward | Self::Backing { .. } | Self::Sliding { .. }
        ) {
            *self = Self::Idle;
        }
    }

    fn track_motion(
        &mut self,
        now: u64,
        forward: f32,
        speed: f32,
        reverse_gear: bool,
    ) -> Option<Direction> {
        const LOOK_GRACE_MS: u64 = 250;
        const REVERSE_CONFIRM_MS: u64 = 350;

        // A spinning car can point across its path and briefly travel tail first.
        // Check alignment first. Parking confirmation is handled by CameraView.
        if let Self::Sliding { aligned_since } = self {
            if speed < MOVING || forward >= MOVING {
                *self = Self::Forward;
                return Some(Direction::Forward);
            }
            if forward > -MOVING || -forward < 0.9 * speed {
                *aligned_since = None;
                return Some(Direction::Forward);
            }
            if now.saturating_sub(*aligned_since.get_or_insert(now)) < REVERSE_CONFIRM_MS {
                return Some(Direction::Forward);
            }
            // Sustained, predominantly backward motion. Enter reverse below.
        }
        if matches!(self, Self::Forward) {
            if forward > -MOVING {
                return Some(Direction::Forward);
            }
            if -forward < 0.7 * speed {
                *self = Self::Sliding {
                    aligned_since: None,
                };
                return Some(Direction::Forward);
            }
        }
        if forward <= -MOVING && !matches!(self, Self::Backing { .. }) {
            *self = Self::Backing {
                after_look: matches!(self, Self::FreeLook { .. }),
                moving_since: None,
            };
        }
        if let Self::Backing {
            after_look,
            moving_since,
        } = self
        {
            if forward < MOVING || reverse_gear {
                // Fallback for an orbit still controlled by GTA after free look
                // or when forward swing is set to stock.
                const ASSIST_SPEED: f32 = MOVING;
                const ASSIST_MS: u64 = 800;
                let assist = if forward <= -ASSIST_SPEED {
                    let age = now.saturating_sub(*moving_since.get_or_insert(now));
                    age >= BACKING_MS || (-forward > TURN_TO_FRONT && age >= ASSIST_MS)
                } else {
                    *moving_since = None;
                    false
                };
                return Some(Direction::Reverse {
                    after_look: *after_look,
                    assist,
                });
            }
            *self = Self::Idle;
        }
        if reverse_gear || forward < MOVING {
            return None;
        }
        // A slow circle can keep the native orbit on one side indefinitely.
        // Wait for input to stop, never for the orbit to cross the center.
        if let Self::FreeLook { last_input_ms } = *self
            && now.saturating_sub(last_input_ms) < LOOK_GRACE_MS
        {
            return None;
        }
        *self = Self::Forward;
        Some(Direction::Forward)
    }
}

// Between two controlled views, ignore short parking corrections. Keep the
// current view while deciding, then finish the orbit even if the car stops.
#[derive(Default)]
pub struct CameraView {
    motion: Tracking,
    current: Option<Direction>,
    travel: Option<Travel>,
}

struct Travel {
    start: u64,
    last: u64,
    speed: f32,
    meters: f32,
}

impl CameraView {
    pub fn in_free_look(&self) -> bool {
        matches!(self.motion, Tracking::FreeLook { .. })
    }

    pub fn release(&mut self) {
        self.motion.release();
        self.current = None;
        self.travel = None;
    }

    pub fn free_look(&mut self, now: u64) {
        self.release();
        self.motion = Tracking::FreeLook { last_input_ms: now };
    }

    pub fn track_motion(
        &mut self,
        now: u64,
        forward: f32,
        speed: f32,
        reverse_gear: bool,
        both_controlled: bool,
    ) -> Option<Direction> {
        let requested = self.motion.track_motion(now, forward, speed, reverse_gear);
        if !both_controlled || requested.is_none() {
            self.current = None;
            self.travel = None;
            return requested;
        }
        // Manual look cancels the last view and has its own reacquisition.
        if matches!(
            requested,
            Some(Direction::Reverse {
                after_look: true,
                ..
            })
        ) {
            self.travel = None;
            self.current = requested;
            return requested;
        }
        let backing = matches!(requested, Some(Direction::Reverse { .. }));
        let current = *self.current.get_or_insert(Direction::Forward);
        let toward = if backing { -forward } else { forward };
        if backing == matches!(current, Direction::Reverse { .. }) || toward < MOVING {
            self.travel = None;
            return self.current;
        }

        if self
            .travel
            .as_ref()
            .is_some_and(|t| now.saturating_sub(t.last) >= MAX_AGE)
        {
            self.travel = None;
        }
        let trip = self.travel.get_or_insert(Travel {
            start: now,
            last: now,
            speed: toward,
            meters: 0.,
        });
        let dt = now.saturating_sub(trip.last) as f32 / 1000.;
        if !backing {
            trip.meters += 0.5 * (toward + trip.speed) * dt;
        }
        trip.last = now;
        trip.speed = toward;
        let age = now.saturating_sub(trip.start);
        let confirmed = if backing {
            toward > TURN_TO_FRONT || age >= BACKING_MS
        } else {
            trip.meters >= 0.75 && age >= 180
        };
        if confirmed {
            self.travel = None;
            self.current = Some(if backing {
                Direction::Reverse {
                    after_look: false,
                    assist: true,
                }
            } else {
                Direction::Forward
            });
        }
        self.current
    }
}

#[derive(Clone, Copy)]
struct Limit {
    direction: Direction,
    radians: f32,
    return_scale: f32,
}

#[derive(Clone, Copy)]
struct Request {
    time: u64,
    body: usize,
    entity: u32,
    manual: bool,
    limit: Option<Limit>,
}

// Only the relative orbit angle carries over between rendered frames. GTA
// supplies the actual camera pose, distance, height and pitch afresh each time.
#[derive(Default)]
struct History {
    source: Option<(usize, usize, u32)>,
    written: Option<Pose>,
    swing: Swing,
    blend: Handoff,
}

#[derive(Clone, Copy)]
enum Orbit {
    Native,
    Forward(f32),
    Reverse(f32),
    SeekFront(f32),
}

// Follow the moving target during a forward return. When yielding to GTA,
// fade only the correction so new stick or mouse motion goes through at once.
enum Fade {
    Orbit {
        start: f32,
        tangent: f32,
        front: bool,
    },
    Correction(f32),
}

#[derive(Default)]
struct Handoff {
    raw: Option<f32>,
    manual: bool,
    anchored: bool,
    last: Option<(Instant, f32)>,
    previous: Option<(Instant, f32)>,
    released: bool,
    fade: Option<(Instant, Fade, f32)>,
}
fn front_offset(angle: f32) -> f32 {
    angle - std::f32::consts::PI.copysign(angle)
}

impl Handoff {
    // GTA keeps a separate orbit even when the displayed pose has recentered.
    // Carry only the change in its angle into the visible coordinate frame.
    fn manual_orbit(&mut self, now: Instant, native: f32, limit: Option<Limit>) -> Option<f32> {
        let prior = self.raw.replace(native);
        let waiting = self.anchored
            && matches!(
                limit.map(|cap| cap.direction),
                Some(Direction::Reverse {
                    after_look: true,
                    assist: false
                })
            );
        if !self.manual && !waiting {
            if self.anchored && limit.is_none() {
                self.released = false; // smooth handoff to an explicitly stock view
            }
            self.anchored = false;
            return None;
        }
        let visible = match (self.last, prior) {
            (Some((at, angle)), Some(raw))
                if now.saturating_duration_since(at).as_millis() < u128::from(MAX_AGE) =>
            {
                let step = native - raw;
                let delta = step.sin().atan2(step.cos());
                // A large discontinuity on the takeover frame is a camera cut.
                let next = if !self.anchored && delta.abs() > 30_f32.to_radians() {
                    angle
                } else {
                    angle + delta
                };
                next.sin().atan2(next.cos())
            }
            _ => native,
        };
        if waiting && front_offset(visible).abs() <= 1.5_f32.to_radians() {
            self.anchored = false;
            return None;
        }
        self.previous = self.last;
        self.last = Some((now, visible));
        self.fade = None;
        self.released = true;
        self.anchored = true;
        Some(visible)
    }

    // Measure the visible orbit before takeover. The new raw pose may
    // already be on the other side of the car or come from a camera cut.
    fn incoming_spin(&self, now: Instant) -> Option<(Instant, f32)> {
        let (before, previous) = self.previous?;
        let (at, last) = self.last?;
        let dt = at.saturating_duration_since(before).as_secs_f32();
        if !(0.001..=0.12).contains(&dt) || now.saturating_duration_since(at).as_secs_f32() > 0.12 {
            return None;
        }
        let delta = last - previous;
        let speed = delta.sin().atan2(delta.cos()) / dt;
        (speed.abs() <= 360_f32.to_radians()).then_some((at, speed))
    }

    #[cfg(test)]
    fn step(&mut self, now: Instant, native: f32, orbit: Orbit) -> f32 {
        self.apply(now, native, orbit, false)
    }

    fn apply(&mut self, now: Instant, native: f32, orbit: Orbit, switching: bool) -> f32 {
        let desired = match orbit {
            Orbit::Native => native,
            Orbit::Forward(a) | Orbit::Reverse(a) | Orbit::SeekFront(a) => a,
        };
        let release = matches!(orbit, Orbit::Native);
        let was_native = self.done();
        if self.released != release || switching {
            let from = self
                .last
                .filter(|(at, _)| {
                    now.saturating_duration_since(*at).as_millis() < u128::from(MAX_AGE)
                })
                .map_or(native, |(_, angle)| angle);
            // Work in the destination view's coordinates so a crossing of
            // +/-180 degrees never changes the chosen side of the car.
            let front = matches!(orbit, Orbit::Reverse(_) | Orbit::SeekFront(_));
            let start = if front {
                front_offset(from)
            } else {
                from.sin().atan2(from.cos())
            };
            let travel = if front {
                front_offset(desired)
            } else {
                desired
            } - start;
            let spin = self.incoming_spin(now).filter(|&(_, v)| {
                if switching {
                    // A second gear change can interrupt an unfinished orbit.
                    // Preserve its velocity while braking into the new path.
                    matches!(self.fade, Some((_, Fade::Orbit { .. }, _)))
                } else {
                    front && v * travel > 0.
                }
            });
            self.fade =
                if matches!(orbit, Orbit::Forward(_) | Orbit::SeekFront(_)) || spin.is_some() {
                    let mut duration = 0.30 + start.abs().to_degrees() * 0.008;
                    let (at, speed) = spin.unwrap_or((now, 0.));
                    let tangent = if speed * travel > 0. {
                        // Match the incoming slope without overshooting a close target.
                        duration = duration.min(2. * travel.abs() / speed.abs()).max(0.10);
                        (speed.abs() * duration)
                            .min(2. * travel.abs())
                            .copysign(speed)
                    } else {
                        // The initial slope contributes at most 4/27 of its value
                        // to the cubic. Keep that excursion on this side of the car.
                        let room = (std::f32::consts::PI - start.abs()).max(0.);
                        (speed.abs() * duration).min(6. * room).copysign(speed)
                    };
                    Some((
                        at,
                        Fade::Orbit {
                            start,
                            tangent,
                            front,
                        },
                        duration,
                    ))
                } else {
                    let d = from - desired;
                    let delta = d.sin().atan2(d.cos());
                    let duration = (0.16 + delta.abs().to_degrees() * 0.006).min(0.60);
                    (delta.abs() > 1e-6).then_some((now, Fade::Correction(delta), duration))
                };
            self.released = release;
        }
        let mut angle = desired;
        if let Some((at, ref fade, duration)) = self.fade {
            let u = now.saturating_duration_since(at).as_secs_f32() / duration;
            if u >= 1. {
                self.fade = None;
            } else {
                let weight = (1. - u) * (1. - u) * (1. + 2. * u);
                angle += match *fade {
                    Fade::Orbit {
                        start,
                        tangent,
                        front,
                    } => {
                        let end = if front {
                            front_offset(desired)
                        } else {
                            desired
                        };
                        (start - end) * weight + tangent * u * (1. - u) * (1. - u)
                    }
                    Fade::Correction(delta) => delta * weight,
                };
            }
        }
        if release && !was_native {
            self.previous = None;
        } else if self
            .last
            .is_some_and(|(at, _)| now.saturating_duration_since(at).as_millis() >= 1)
        {
            self.previous = self.last;
        }
        self.last = Some((now, angle));
        angle
    }
    fn done(&self) -> bool {
        self.released && self.fade.is_none()
    }

    fn returning_from_side(&self) -> bool {
        matches!(self.fade, Some((_, Fade::Orbit { start, front: false, .. }, _))
            if start.abs() > FORWARD_DEGREES[3].to_radians())
    }
}

// A wide preset controls how far the camera may trail, not how far
// it may move in a single frame. Preserve the tight presets and reverse.
const TRAIL_SHARE: f32 = 0.8;
fn wide_forward(front: bool, limit: f32) -> bool {
    !front && limit > FORWARD_DEGREES[3].to_radians()
}

fn world_time(limit: f32) -> f32 {
    0.165 * ((limit.to_degrees() - 32.) / 67.).clamp(0., 1.)
}

// GTA pulls in during a steady bend even if the car keeps rotating just as
// fast. Use the magnitude of its live orbit, never its sign: the native view
// can still be on the wrong side after countersteering. Start at the tight
// level-3 response. A full donut (~110 degrees in the stock recording)
// leaves room for the original yaw target at every wider setting.
fn forward_target(rate: f32, native: f32, limit: f32, yaw_target: f32) -> f32 {
    let tight = FORWARD_DEGREES[3].to_radians();
    let base = tight * (rate.abs() / (42_f32.to_radians() + 1.5 * tight)).tanh();
    let share = (limit - tight) / (110_f32.to_radians() - tight);
    let envelope = base + share * (native.abs() - base).max(0.);
    yaw_target.clamp(-envelope, envelope)
}

// Camera heading = car yaw + relative orbit. When growing the lag,
// spend at most part of the actual yaw change, even on a reversal.
// As steering settles, let the view return to center without requiring
// another turn. Never use that allowance to pass through the center.
// `carried` is the orbit speed the view already has, so that it can coast
// toward the center instead of being braked to the normal return speed.
fn follow_delta(offset: f32, requested: f32, delta: f32, dt: f32, scale: f32, carried: f32) -> f32 {
    let step = requested - offset;
    if step * delta > 0. {
        return requested;
    }
    // A small correction at corner exit is not a new turn. Let the spring
    // coast through zero yaw. Fade that allowance only for real countersteer,
    // keeping the original outward guard once we cross the center.
    let back = if step * offset < 0. {
        let yaw_speed = delta.abs() / dt;
        let x = ((yaw_speed.to_degrees() - 5.) / 45.).clamp(0., 1.);
        let coast = (1. - x).powi(2) * (1. + 2. * x);
        let speed = ((9. * offset.abs()).min(90_f32.to_radians()) * scale).max(carried);
        offset.abs().min(dt * speed * coast)
    } else {
        0.
    };
    let allowed = TRAIL_SHARE * delta.abs() + back;
    offset + step.clamp(-allowed, allowed)
}

// A sustained donut in the recordings turns at ~150 deg/s with a native
// orbit of ~110 degrees. Require a whole fast revolution before touching
// the response, even if a single bend or a flick reaches that same rate.
#[derive(Default)]
struct SteadySpin {
    limit: f32,
    sweep: f32,
    seconds: f32,
    rate: f32,
}

impl SteadySpin {
    fn reset_lap(&mut self) {
        self.sweep = 0.;
        self.seconds = 0.;
    }

    fn weight(&mut self, limit: f32, delta: f32, dt: f32) -> f32 {
        use std::f32::consts::{FRAC_PI_3, TAU};
        const FULL_HOLD: f32 = 0.06;
        const RELEASE: f32 = 0.17;
        if self.limit != limit || self.sweep * delta < 0. {
            *self = Self {
                limit,
                ..Self::default()
            };
        }
        // A fast donut can accelerate and slow down several times in one
        // revolution. Count continuous yaw, not agreement with a running mean.
        // Keep the 120 deg/s entry and lap requirement. A brief dip during the
        // lap is harmless. Countersteer, a cut or a lost wide orbit still resets.
        const FAST: f32 = 120_f32.to_radians();
        const MIN_RATE: f32 = 100_f32.to_radians();
        self.rate += (delta / dt - self.rate) * -(-dt / 0.10).exp_m1();
        let speed = self.rate.abs();
        if speed < MIN_RATE || (self.seconds == 0. && speed < FAST) {
            self.reset_lap();
            return 0.;
        }
        let qualifying = self.sweep.abs() <= TAU;
        if self.sweep.abs() < TAU + FRAC_PI_3 {
            self.sweep += delta;
            self.seconds += dt;
        }
        if self.sweep.abs() <= TAU {
            if self.seconds >= TAU / FAST {
                self.reset_lap();
            }
            return 0.;
        }

        // Ease in over another 60 degrees. Only slowing down releases the
        // hold. Cap the reference at a sustained 150 deg/s so a fast entry
        // cannot turn the next ordinary fluctuation into an apparent exit.
        let mean = self.sweep.abs() / self.seconds;
        let slowdown = 1. - speed / mean.min(150_f32.to_radians());
        if (qualifying && mean < FAST) || slowdown >= RELEASE {
            self.reset_lap();
            return 0.;
        }
        let entry = (self.sweep.abs() - TAU) / FRAC_PI_3;
        let steady = (RELEASE - slowdown) / (RELEASE - FULL_HOLD);
        let u = entry.min(steady).clamp(0., 1.);
        u * u * (3. - 2. * u)
    }
}

#[derive(Default)]
struct Swing {
    trace_hold: f32,
    spin: SteadySpin,
    lag_time: f32,
    world: Option<f32>, // unfiltered orbit
    front: bool,
    previous: Option<(Instant, f32)>,
    rate: f32,
    offset: f32,
    velocity: f32,
}

impl Swing {
    fn display(
        &mut self,
        now: Instant,
        yaw: f32,
        native: f32,
        limit: Option<Limit>,
        blend: &mut Handoff,
    ) -> f32 {
        self.trace_hold = 0.;
        let was_anchored = blend.anchored;
        if let Some(visible) = blend.manual_orbit(now, native, limit) {
            *self = Self::default();
            return visible;
        }
        // Start reacquisition on the visible side, including across +/-180°.
        let native = if was_anchored && limit.is_some() {
            blend.last.map_or(native, |(_, angle)| angle)
        } else {
            native
        };
        // For a confirmed view change, blend directly from the last displayed
        // angle. GTA may already have turned halfway around while we waited.
        let switching = !blend.released
            && limit.is_some_and(|cap| match cap.direction {
                Direction::Forward => self.front,
                Direction::Reverse { assist, .. } => assist && !self.front,
            });
        if switching {
            *self = Self::default();
        }
        let tracking = self.world.take();
        let in_motion = self.velocity.abs() > 0.001;
        let previous = self.previous.zip(blend.last);
        // Free-look handoffs have their own timing.
        let limit = limit.map(|mut cap| {
            if switching || blend.released || blend.fade.is_some() {
                cap.return_scale = 1.;
            }
            cap
        });
        self.lag_time = limit.map_or(0., |cap| world_time(cap.radians));
        let desired = self.target(now, yaw, native, limit, blend.released || switching);
        // Include the last frame of the handoff. Reapplying the guard on
        // that frame would start a second, tiny return near the center.
        let returning_from_side = blend.returning_from_side();
        let displayed = blend.apply(now, native, desired, switching);
        // A cut, handoff or change of view discards any qualifying turn.
        let spin = std::mem::take(&mut self.spin);
        // Apply the guard after blending. Fading a growing orbit in from
        // zero can itself turn the camera against the car. Leave manual
        // views, reverse, camera cuts and returns from side views alone.
        let (Some(((at, prev), (_, offset))), Some(cap), Orbit::Forward(_)) =
            (previous, limit, desired)
        else {
            return displayed;
        };
        if !wide_forward(self.front, cap.radians)
            || offset.abs() > cap.radians
            || returning_from_side
            || blend.returning_from_side()
        {
            return displayed;
        }
        let dt = now.saturating_duration_since(at).as_secs_f32();
        let turn = yaw - prev;
        let delta = turn.sin().atan2(turn.cos());
        if dt > 0.22 || delta.abs() >= std::f32::consts::FRAC_PI_2 {
            return displayed;
        }
        if dt < 0.001 {
            self.spin = spin;
            self.world = tracking;
            blend.last = Some((now, offset));
            return offset;
        }
        let prior = tracking.unwrap_or(offset);
        let result = follow_delta(
            prior,
            displayed,
            delta,
            dt,
            cap.return_scale,
            self.velocity.abs(),
        );

        if blend.fade.is_none() {
            // Do not store up a burst of speed behind the countersteer guard.
            if (result - prior).abs() < (displayed - prior).abs() {
                let allowed = (result - prior).abs() / dt;
                self.velocity = self.velocity.clamp(-allowed, allowed);
            }
            self.offset = result;
        }
        let mut visible = result;
        if cap.radians > 32_f32.to_radians()
            && blend.fade.is_none()
            && (tracking.is_some()
                || delta.abs() > dt * 5_f32.to_radians()
                || (!in_motion && delta != 0.))
        {
            // Integrate a first-order world-heading filter over a linear frame.
            let tau = world_time(cap.radians);
            let rate = (delta + result - prior) / dt;
            let speed = (prior - offset) / tau;
            let alpha = -(-dt / tau).exp_m1();
            let next = speed + (rate - speed) * alpha;
            let candidate = result - tau * next;
            let advance = delta + candidate - offset;
            // Blend out opposing momentum on decisive countersteer.
            let turn = ((delta.abs() / dt).to_degrees() - 18.) / 32.;
            if advance * delta < 0. && turn > 0. {
                let x = turn.min(1.);
                let weight = x * x * (3. - 2. * x);
                let guard = offset - TRAIL_SHARE * delta;
                visible =
                    (candidate + weight * (guard - candidate)).clamp(-cap.radians, cap.radians);
                self.offset = result + weight * (visible - result);
                self.world = Some(self.offset);
            } else {
                visible = candidate.clamp(-cap.radians, cap.radians);
                self.world = Some(result);
            }
        }
        if blend.fade.is_none() && native.abs() >= 80_f32.to_radians() && delta * offset < 0. {
            self.spin = spin;
            let hold = self.spin.weight(cap.radians, delta, dt);
            self.trace_hold = hold;
            if hold > 0. {
                // Settle at the actual visible angle, never snap to the cap.
                // Keep both sides of the world filter in sync so no hidden
                // spring movement is released on exit. Yaw stays live.
                visible += hold * (offset - visible);
                let lag = (self.lag_time * self.spin.rate.abs()).min(0.65 * offset.abs());
                let steady = offset - lag.copysign(offset);
                self.offset += hold * (steady - self.offset);
                self.velocity *= 1. - hold;
                if self.world.is_some() {
                    self.world = Some(self.offset);
                }
            }
        }
        blend.last = Some((now, visible));
        visible
    }

    fn target(
        &mut self,
        now: Instant,
        yaw: f32,
        native: f32,
        limit: Option<Limit>,
        released: bool,
    ) -> Orbit {
        let Some(Limit {
            direction,
            radians,
            return_scale,
        }) = limit
        else {
            *self = Self::default();
            return Orbit::Native;
        };
        match direction {
            Direction::Forward => {
                if self.front {
                    *self = Self::default();
                    return Orbit::Native;
                }
                // The handoff already carries the visible starting angle.
                // Seeding the spring with it too would delay recentering.
                let initial = if released && wide_forward(false, radians) {
                    0.
                } else {
                    native
                };
                Orbit::Forward(self.step(now, yaw, initial, radians, return_scale))
            }
            Direction::Reverse { after_look, assist } => {
                // Express the offset around the nose. +179° and -179° are
                // only two degrees apart. Keep Handoff in the original frame.
                let center = std::f32::consts::PI.copysign(native);
                let local = native - center;
                if !self.front {
                    *self = Self::default();
                    // Always hand off from the last displayed position. In a
                    // circle the stock orbit may never reach the front window.
                    let window: f32 = if after_look { 1.5 } else { 45. };
                    let outside = local.abs() > window.to_radians();
                    if !released || (outside && !assist) {
                        return Orbit::Native;
                    }
                    self.front = true;
                    if outside || assist {
                        return Orbit::SeekFront(center + self.step(now, yaw, local, radians, 1.));
                    }
                }
                Orbit::Reverse(center + self.step(now, yaw, local, radians, 1.))
            }
        }
    }
    fn step(&mut self, now: Instant, yaw: f32, native: f32, limit: f32, return_scale: f32) -> f32 {
        if limit == 0. {
            *self = Self::default();
            return 0.;
        }
        if let Some((at, prev)) = self.previous {
            let dt = now.saturating_duration_since(at).as_secs_f32();
            if dt < 0.001 {
                // Multiple finalizations of the same view are not extra time steps.
                return self.offset.clamp(-limit, limit);
            }
            let turn = yaw - prev;
            let delta = turn.sin().atan2(turn.cos());
            if dt <= 0.22 && delta.abs() < std::f32::consts::FRAC_PI_2 {
                // Filter the car's signed turn rate in radians/s. Average it
                // across this frame so that a slow frame does not overweight
                // its endpoint. The GTA orbit can still be on the previous
                // side of the car long after the driver has countersteered.
                let x = dt / 0.044;
                let weight = -(-x).exp_m1();
                let difference = delta / dt - self.rate;
                let average = self.rate + difference * (1. - weight / x);
                let before = self.rate;
                self.rate += difference * weight;
                // Turn rate the car has just lost while still turning the
                // same way (not a countersteer).
                let lost = if before * self.rate >= 0. && self.rate.abs() < before.abs() {
                    before - self.rate
                } else {
                    0.
                };
                // Yaw sets the direction and the largest useful orbit.
                let tuning = limit.min(32_f32.to_radians());
                let scale = 42_f32.to_radians() + 1.5 * tuning;
                let mut target = -limit * (average / scale).tanh();
                let mut response = 0.082 + 0.004 * tuning.to_degrees();
                if wide_forward(self.front, limit) {
                    target = forward_target(average, native, limit, target);
                    // Subtract the heading filter's steady turn lag. Keep part
                    // of the spring's orbit for the adjustable return.
                    let lag = (self.lag_time * average.abs()).min(0.65 * target.abs());
                    target = (target.abs() - lag).copysign(target);
                    // Bound the approach by the remaining angle. Dividing by
                    // yaw rate made the return lurch as the car straightened.
                    // The world-space guard in display still limits outward lag.
                    response += (target - self.offset).abs() / 90_f32.to_radians();
                }
                let error = target - self.offset;
                let returning = !self.front && error * self.offset < 0.;
                if returning {
                    // When the target crosses the center, scale only the
                    // part of the travel that brings us back to the car.
                    let share = (self.offset / error).abs().min(1.);
                    response /= 1. + (return_scale - 1.) * share;
                }
                if wide_forward(self.front, limit) {
                    // Velocity is relative to the car. Hand the lost car
                    // rotation over to it, so the camera keeps its speed in
                    // the world while the car straightens.
                    // Wide cameras settle more slowly near straight ahead.
                    // Fade out on a new turn or a large orbit, without a dead zone.
                    let wide = ((limit.to_degrees() - 32.) / 67.).clamp(0., 1.);
                    let near = 1. / (1. + (self.offset.to_degrees() / 11.).powi(4));
                    let straight = 1. / (1. + (self.rate.to_degrees() / 9.).powi(2));
                    let speed_weight = (1. - (return_scale - 1.).max(0.) * 2.).max(0.);
                    let tail = wide * near * straight * speed_weight;
                    if lost * self.offset < 0. {
                        self.velocity += lost * (1. - tail);
                    }
                    let (old, speed) = (self.offset, self.velocity);
                    self.ease_swing(target, response, dt, returning, return_scale);
                    if returning && tail > 0. {
                        // Two real decay rates: absorb excess speed quickly, then
                        // decay at roughly 2/s like the measured GTA corner exits.
                        let slow = 2.2 * return_scale.sqrt();
                        let fast = 11. * return_scale.sqrt();
                        let distance = old - target;
                        let b = -(speed + slow * distance) / (fast - slow);
                        let a = (distance - b) * (-slow * dt).exp();
                        let b = b * (-fast * dt).exp();
                        self.offset += tail * (target + a + b - self.offset);
                        self.velocity += tail * (-slow * a - fast * b - self.velocity);
                    }
                } else {
                    // Preserve outward swing, reverse, and the original tight
                    // camera response on levels 1-3 at the default speed.
                    self.velocity = 0.;
                    self.offset += error * -(-dt / response).exp_m1();
                }
                self.offset = self.offset.clamp(-limit, limit);
                self.previous = Some((now, yaw));
                return self.offset;
            }
        }
        // First frame, a camera cut or a long gap. Do not infer motion across it.
        self.rate = 0.;
        self.velocity = 0.;
        self.previous = Some((now, yaw));
        self.offset = bounded(native, limit);
        self.offset
    }

    // Critically damp the whole orbit, including the instant it changes
    // direction. A shrinking return time alone would start with a large
    // acceleration (omega² * distance), particularly at speed 10.
    fn ease_swing(
        &mut self,
        target: f32,
        response: f32,
        dt: f32,
        returning: bool,
        return_scale: f32,
    ) {
        let error = self.offset - target;
        let omega = if returning {
            let accel = 155_f32.to_radians() * return_scale;
            let fastest = (accel / error.abs()).sqrt();
            // Brake hard enough that carried speed cannot overshoot.
            let coasting = (-self.velocity / error).min(12.);
            (1.7 / response).min(fastest).max(coasting)
        } else {
            2. / response
        };
        let c = self.velocity + omega * error;
        let decay = (-omega * dt).exp();
        self.offset = target + (error + c * dt) * decay;
        self.velocity = (self.velocity - omega * c * dt) * decay;
    }
}

pub struct Follow {
    host: Host,
    installed: AtomicBool,
    gate: AtomicU64,
    request: Mutex<Option<Request>>,
    history: Mutex<History>,
    pub applied: AtomicBool,
    pub trace: crate::telemetry::Recorder,
    observing: AtomicBool,
}

impl Follow {
    pub fn new(host: Host) -> Self {
        Self {
            host,
            installed: false.into(),
            gate: 0.into(),
            request: Mutex::default(),
            history: Mutex::default(),
            applied: false.into(),
            trace: crate::telemetry::Recorder::new(host.data_dir()),
            observing: false.into(),
        }
    }

    pub fn register(&self) -> bool {
        let base = self.host.title_base();
        let mem = self.host.memory();
        let matches = |at, expected: &[u8]| {
            let mut buf = [0; 16];
            let out = &mut buf[..expected.len()];
            mem.read(base + at, out) && out == expected
        };
        // Require both follow cameras, their common callee and the director
        // getter. The first-person call site is deliberately not registered.
        if !matches(0x5073c10, &[0x48, 0x8b, 5, 0xd1, 0xb0, 0x98, 4, 0xc3])
            || !matches(
                FINISH,
                &[0x48, 0x83, 0xec, 0x28, 0xc4, 0xe2, 0x79, 0x18, 0x0d],
            )
            || !SITES
                .iter()
                .all(|site| matches(site - 8, &[0xc5, 0xfa, 0x10, 0x86, 0x70, 0x49, 0, 0]))
        {
            return false;
        }
        // SAFETY: SDK verifies each direct call's destination and owns the
        // stubs. The mod, gate and callbacks are pinned for the process.
        let ok = SITES.into_iter().all(|site| unsafe {
            self.host.hooks().stage_call(
                base + site,
                base + FINISH,
                Some(before),
                None,
                std::ptr::from_ref(self) as usize,
                Some(&self.gate),
                false,
            )
        });
        self.installed.store(ok, Release);
        ok
    }

    pub fn suspend(&self) {
        self.gate.store(0, Release);
        *lock(&self.request) = None;
    }

    pub fn available(&self) -> bool {
        self.installed.load(Acquire)
    }

    // Only at a test boundary. Drain any in-flight camera update before
    // opening the new trace. A stock pass never enters the orbit solver.
    pub fn boundary(&self, observe_only: bool) {
        self.suspend();
        let mut history = lock(&self.history);
        self.observing.store(observe_only, Release);
        *history = History::default();
    }

    pub fn observe(&self, t: Target, now: u64) {
        if self.available() && self.observing.load(Acquire) {
            *lock(&self.request) = Some(Request {
                time: now,
                body: t.body,
                entity: t.entity,
                manual: false,
                limit: None,
            });
            self.gate.store(1, Release);
        }
    }

    pub fn yield_to_game(&self, t: Target, now: u64, manual: bool) {
        if self.gate.load(Acquire) == 0 {
            return;
        }
        let current = *lock(&self.request);
        let Some(mut req) = current else {
            return self.suspend();
        };
        if (req.body, req.entity) != (t.body, t.entity) || now.saturating_sub(req.time) >= MAX_AGE {
            return self.suspend();
        }
        if !manual && !req.manual && req.limit.is_none() && lock(&self.history).blend.done() {
            self.gate.store(0, Release);
            return;
        }
        req.time = now;
        req.manual = manual;
        req.limit = None;
        *lock(&self.request) = Some(req);
    }

    pub fn update(&self, t: Target, direction: Direction, level: i64, speed_level: i64, now: u64) {
        let caps = match direction {
            Direction::Forward => &FORWARD_DEGREES,
            Direction::Reverse { .. } => &REVERSE_DEGREES,
        };
        let Some(&degrees) = caps.get(level as usize) else {
            return self.suspend();
        };
        if !self.installed.load(Acquire) {
            return;
        }
        if self.gate.load(Acquire) == 0 {
            *lock(&self.history) = History::default();
        }
        *lock(&self.request) = Some(Request {
            time: now,
            body: t.body,
            entity: t.entity,
            manual: false,
            limit: Some(Limit {
                direction,
                radians: degrees.to_radians(),
                return_scale: return_scale(speed_level),
            }),
        });
        self.gate.store(1, Release);
    }

    fn frame(&self, camera: usize) {
        let Some(req) = *lock(&self.request) else {
            return;
        };
        if ms().saturating_sub(req.time) >= MAX_AGE || self.gate.load(Acquire) == 0 {
            return;
        }
        let mem = self.host.memory();
        let mut bytes = [0; 8];
        if !mem.read(self.host.title_base() + DIRECTOR, &mut bytes) {
            return;
        }
        let Some(director) = plausible(u64::from_le_bytes(bytes)) else {
            return;
        };
        let mut id = [0; 4];
        if !mem.read(director + ACTIVE, &mut bytes)
            || u64::from_le_bytes(bytes) != camera as u64
            || !mem.read(req.body + 0x9c, &mut id)
            || u32::from_le_bytes(id) != req.entity
        {
            return;
        }
        let game;
        let car;
        // SAFETY: the two poses contain only f32 and i16, no padding, and
        // every bit pattern is valid. These are guarded copies, never borrows.
        unsafe {
            let Some(view) = mem.read_val::<Pose>(camera + 0x20) else {
                return;
            };
            let Some(vehicle) = mem.read_val::<Pose>(req.body + 0x40) else {
                return;
            };
            game = view;
            car = vehicle;
        }
        let Ok(mut history) = self.history.try_lock() else {
            return;
        };
        if self.gate.load(Acquire) == 0 {
            return;
        }
        if self.observing.load(Acquire) {
            if let Some(frame) = game.trace_frame(&car, None, &history, true) {
                self.trace.frame(frame);
            }
            return;
        }
        let source = Some((camera, req.body, req.entity));
        if history.source != source {
            // The first pose after parking, a view change or a long manual
            // orbit is already visible. Never snap it straight to the limit.
            *history = History {
                source,
                blend: Handoff {
                    released: true,
                    ..Default::default()
                },
                ..History::default()
            };
        }
        let now = Instant::now();
        if history.written == Some(game)
            && (req.manual
                || history.blend.anchored
                || history
                    .blend
                    .last
                    .is_none_or(|(t, _)| now.saturating_duration_since(t).as_millis() < 1))
        {
            return;
        }
        history.written = None;
        history.blend.manual = req.manual;
        let History { swing, blend, .. } = &mut *history;
        let result = game.transition(&car, req.limit, swing, blend, now);
        let Some(out) = result else {
            if self.trace.enabled()
                && let Some(frame) = game.trace_frame(&car, req.limit, &history, false)
            {
                self.trace.frame(frame);
            }
            return;
        };
        if self.gate.load(Acquire) == 0 {
            return;
        }
        // SAFETY: only the current follow camera's validated 64-byte pose is
        // changed, synchronously before GTA finalizes it. No FOV or car writes.
        unsafe {
            let data = std::slice::from_raw_parts(
                std::ptr::from_ref(&out).cast::<u8>(),
                size_of::<Pose>(),
            );
            if mem.write(camera + 0x20, data) {
                history.written = Some(out);
                if !self.applied.load(Relaxed) {
                    self.applied.store(true, Relaxed);
                }
            } else {
                self.suspend();
                self.installed.store(false, Release);
            }
        }
        if self.trace.enabled()
            && let Some(frame) = game.trace_frame(&car, req.limit, &history, false)
        {
            self.trace.frame(frame);
        }
    }
}

unsafe extern "C" fn before(user: usize, regs: *mut Regs) {
    if user == 0 || regs.is_null() {
        return;
    }
    // SAFETY: pinned Follow and register snapshot supplied by stage_call.
    let (follow, camera) = unsafe { (&*(user as *const Follow), (*regs).rsi) };
    if let Some(camera) = plausible(camera)
        && std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| follow.frame(camera))).is_err()
    {
        follow.suspend();
        follow.installed.store(false, Release);
    }
}

#[repr(C)]
#[derive(Default, Debug, PartialEq, Clone, Copy)]
struct Pose {
    axes: [[f32; 4]; 3],
    pos: [f32; 3],
    cell: [i16; 2],
}
const _: () = assert!(size_of::<Pose>() == 64);

impl Pose {
    fn trace_frame(
        &self,
        car: &Self,
        limit: Option<Limit>,
        history: &History,
        vanilla: bool,
    ) -> Option<crate::telemetry::Frame> {
        if !self.valid() || !car.valid() {
            return None;
        }
        let relative = |p: &Self, i: usize| {
            p.pos[i] - car.pos[i] + 32. * (f32::from(p.cell[i]) - f32::from(car.cell[i]))
        };
        let [fx, fy, ..] = car.axes[1];
        let angle = |p: &Self| {
            let (x, y) = (relative(p, 0), relative(p, 1));
            (fy * x - fx * y).atan2(-fx * x - fy * y).to_degrees()
        };
        let (x, y) = (relative(self, 0), relative(self, 1));
        let z = self.pos[2] - car.pos[2];
        let radius = x.hypot(y);
        if !(1.0..=35.).contains(&radius) || z.abs() > 20. || fx.hypot(fy) < 0.2 {
            return None;
        }
        let [right, forward, up] = self.axes;
        let dot = |v: [f32; 4]| -x * v[0] - y * v[1] - z * v[2];
        let swing = &history.swing;
        Some(crate::telemetry::Frame {
            us: crate::START.elapsed().as_micros() as u64,
            yaw: fy.atan2(fx).to_degrees(),
            native: angle(self),
            output: angle(history.written.as_ref().unwrap_or(self)),
            radius,
            height: z,
            // A rotation around the vehicle can leave the car off-centre.
            // These three channels expose that independent source of motion.
            aim: dot(right).atan2(dot(forward)).to_degrees(),
            pitch: forward[2].atan2(forward[0].hypot(forward[1])).to_degrees(),
            roll: right[2].atan2(up[2]).to_degrees(),
            cap: limit
                .filter(|c| matches!(c.direction, Direction::Forward))
                .map_or(f32::NAN, |c| c.radians.to_degrees()),
            sweep: swing.spin.sweep.to_degrees(),
            rate: swing.spin.rate.to_degrees(),
            hold: swing.trace_hold,
            fading: history.blend.fade.is_some() || history.blend.manual,
            written: history.written.is_some(),
            vanilla,
        })
    }

    fn valid(&self) -> bool {
        let dot = |a: [f32; 4], b: [f32; 4]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let [right, forward, up] = self.axes;
        self.pos.iter().all(|v| v.is_finite())
            && self.pos[0].abs() <= 32.
            && self.pos[1].abs() <= 32.
            && self.axes.iter().all(|&a| (0.8..1.2).contains(&dot(a, a)))
            && dot(right, forward).abs() < 0.05
            && dot(up, forward).abs() < 0.05
            && dot(up, right).abs() < 0.05
    }

    #[cfg(test)]
    fn limited(self, car: &Self, limit: f32) -> Option<Self> {
        self.followed(car, limit, &mut Swing::default(), Instant::now())
    }

    #[cfg(test)]
    fn followed(self, car: &Self, limit: f32, swing: &mut Swing, now: Instant) -> Option<Self> {
        self.transition(
            car,
            Some(Limit {
                direction: Direction::Forward,
                radians: limit,
                return_scale: 1.,
            }),
            swing,
            &mut Handoff::default(),
            now,
        )
    }
    fn transition(
        mut self,
        car: &Self,
        limit: Option<Limit>,
        swing: &mut Swing,
        blend: &mut Handoff,
        now: Instant,
    ) -> Option<Self> {
        if !self.valid() || !car.valid() {
            return None;
        }
        // Work in the car's 32 m cell, retaining precision far from the origin.
        let relative = |i: usize| {
            self.pos[i] - car.pos[i] + 32. * (f32::from(self.cell[i]) - f32::from(car.cell[i]))
        };
        let (x, y) = (relative(0), relative(1));
        let [fx, fy, ..] = car.axes[1];
        if !(1.0..=35.).contains(&x.hypot(y))
            || (self.pos[2] - car.pos[2]).abs() > 20.
            || fx.hypot(fy) < 0.2
        {
            return None;
        }
        let angle = (fy * x - fx * y).atan2(-fx * x - fy * y);
        let yaw = fy.atan2(fx);
        let turn = swing.display(now, yaw, angle, limit, blend) - angle;
        if turn.abs() < 1e-6 {
            return None;
        }
        // Orbit the whole frame together. The car's screen position, zoom,
        // height, pitch and roll are preserved even during braking.
        let (s, c) = turn.sin_cos();
        let rotated = |a, b| [c * a - s * b, s * a + c * b];
        for axis in &mut self.axes {
            [axis[0], axis[1]] = rotated(axis[0], axis[1]);
        }
        for (i, d) in rotated(x, y).into_iter().enumerate() {
            let local = car.pos[i] + d;
            let shift = if car.cell[i] < 0 || (car.cell[i] == 0 && local < 0.) {
                (local / 32.).ceil()
            } else {
                (local / 32.).floor()
            };
            self.cell[i] = car.cell[i].checked_add(shift as i16)?;
            self.pos[i] = local - shift * 32.;
        }
        self.valid().then_some(self)
    }
}

// Soften the initial clamp when the camera is first acquired.
fn bounded(angle: f32, limit: f32) -> f32 {
    if limit == 0. {
        return 0.;
    }
    let width = limit * 0.2;
    let excess = angle.abs() - limit;
    if excess <= -width {
        angle
    } else if excess >= width {
        limit.copysign(angle)
    } else {
        (limit - (width - excess).powi(2) / (4. * width)).copysign(angle)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pengvin_mod::title::{pack, split, unpack};
    use std::time::Duration;

    fn forward_limit(level: usize) -> Limit {
        Limit {
            direction: Direction::Forward,
            radians: FORWARD_DEGREES[level].to_radians(),
            return_scale: return_scale(auto_return_speed(level as i64)),
        }
    }

    #[test]
    fn donut_hold_does_not_change_bends_short_spins_or_tight_levels() {
        let start = Instant::now();
        for level in 0..=9 {
            let cap = Some(forward_limit(level));
            let (mut swing, mut control) = (Swing::default(), Swing::default());
            let (mut blend, mut baseline) = (Handoff::default(), Handoff::default());
            let mut yaw = 0_f32;
            for frame in 0..900 {
                // Long circles, a wide drift, quick reversals, then one fast lap.
                let (rate, native) = match frame {
                    0..200 => (95_f32, 45_f32),
                    200..400 => (100., 110.),
                    400..600 => (150., 50.),
                    600..700 => (-160., 110.),
                    700..800 => (160., -110.),
                    _ => (-180., 110.),
                };
                yaw += rate.to_radians() * 0.02;
                let angle = yaw.sin().atan2(yaw.cos());
                let now = start + Duration::from_millis(frame * 20);
                control.spin = SteadySpin::default();
                assert_eq!(
                    swing.display(now, angle, native.to_radians(), cap, &mut blend),
                    control.display(now, angle, native.to_radians(), cap, &mut baseline)
                );
            }
        }
    }

    #[test]
    fn variable_donut_counts_a_whole_turn_and_survives_uneven_updates() {
        // A fast entry, a slower part of the lap, then acceleration. The
        // airport measurements also had two unequal updates around the end.
        let start = Instant::now();
        for level in 4..=9 {
            for sign in [-1_f32, 1.] {
                for hz in [30, 48, 60, 144] {
                    let mut swing = Swing::default();
                    let mut blend = Handoff::default();
                    let mut yaw = 0_f32;
                    let cap = Some(forward_limit(level));
                    let mut settled = None;
                    for i in 0..=6 * hz {
                        let time = i as f32 / hz as f32;
                        let rate = match time {
                            t if t < 0.6 => 202_f32,
                            t if t < 1.2 => 121.,
                            t if t < 2.3 => 198.,
                            t if t < 3.7 => 155.,
                            t if t < 4.7 => 205.,
                            _ => 168.,
                        };
                        yaw += sign * rate.to_radians() / hz as f32;
                        let jitter = match i - 5 * hz {
                            0 => 0.35,
                            1 => 0.18,
                            _ => 0.,
                        };
                        let now = start + Duration::from_secs_f32(time + jitter / hz as f32);
                        let angle = swing.display(
                            now,
                            yaw.sin().atan2(yaw.cos()),
                            -sign * 118_f32.to_radians(),
                            cap,
                            &mut blend,
                        );
                        if yaw.abs() < std::f32::consts::TAU {
                            assert_eq!(swing.trace_hold, 0.);
                        }
                        if time > 3. {
                            assert_eq!(swing.trace_hold, 1., "level {level} hz {hz} t {time}");
                            assert_eq!(angle, *settled.get_or_insert(angle));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn brief_rate_dip_keeps_the_lap_but_slow_circle_cannot_qualify() {
        for rate in [105_f32, 170.] {
            let mut spin = SteadySpin::default();
            let mut peak = 0_f32;
            for i in 0..240 {
                let speed = match i {
                    0..=15 => 170_f32,
                    16..=27 => 106.,
                    _ => rate,
                };
                let hold = spin.weight(46_f32.to_radians(), speed.to_radians() * 0.025, 0.025);
                if i == 27 {
                    assert!(spin.sweep.to_degrees() > 65.);
                }
                peak = peak.max(hold);
            }
            assert_eq!(peak, if rate < 120. { 0. } else { 1. });
        }
    }

    #[test]
    fn sustained_donut_settles_at_the_current_angle_and_eases_out() {
        let start = Instant::now();
        for level in 4..=9 {
            let cap = forward_limit(level);
            for side in [-1_f32, 1.] {
                for hz in [30, 60, 144] {
                    let mut swing = Swing::default();
                    let mut blend = Handoff::default();
                    let mut yaw = 0_f32;
                    let mut last = 0_f32;
                    for frame in 0..=hz * 16 {
                        let t = frame as f32 / hz as f32;
                        let coast = ((8.55 - t) / 0.55).clamp(0., 1.);
                        let rate = side * (150. + 5. * (2.6 * t).sin()) * coast;
                        yaw += rate.to_radians() / hz as f32;
                        let native = -side * (110. + 2. * (3. * t).cos()).to_radians() * coast;
                        let now = start + Duration::from_secs_f32(t);
                        let angle = swing.display(
                            now,
                            yaw.sin().atan2(yaw.cos()),
                            native,
                            Some(cap),
                            &mut blend,
                        );
                        assert!(angle.abs() <= cap.radians);
                        if (5.0..8.0).contains(&t) {
                            assert_eq!(swing.trace_hold, 1.);
                            assert!(-side * angle > 0.8 * cap.radians);
                            assert!((angle - last).abs().to_degrees() < 0.001);
                        }
                        if t > 8. {
                            let speed = side * (angle - last).to_degrees() * hz as f32;
                            assert!((-0.01..180.).contains(&speed), "{level} {hz} {t} {speed}");
                        }
                        if t > 8.3 {
                            assert_eq!(swing.trace_hold, 0.);
                            assert_eq!(swing.spin.sweep, 0.);
                        }
                        last = angle;
                    }
                    assert!(last.abs().to_degrees() < 0.02);
                }
            }
        }
    }

    #[test]
    fn settled_spin_yields_to_look_countersteer_cuts_and_preset_changes() {
        let start = Instant::now();
        let at = |i: u64| start + Duration::from_millis(i * 25);
        let cap = Some(forward_limit(8));
        let native = -110_f32.to_radians();
        let step = (150_f32 / 40.).to_radians();
        for action in 0..5 {
            let mut swing = Swing::default();
            let mut blend = Handoff::default();
            for i in 0..=240 {
                swing.display(at(i), step * i as f32, native, cap, &mut blend);
            }
            assert!(swing.spin.sweep > std::f32::consts::TAU);
            let old = blend.last.unwrap().1;
            let yaw = step * 241.;
            match action {
                0 => {
                    blend.manual = true;
                    let view = swing.display(at(241), yaw, native + 0.05, None, &mut blend);
                    assert!((view - old - 0.05).abs() < 1e-5);
                }
                1 => {
                    swing.display(at(241), yaw - 2. * step, native, cap, &mut blend);
                }
                2 => {
                    swing.display(at(260), yaw, native, cap, &mut blend);
                }
                3 => {
                    swing.display(at(241), yaw, native, Some(forward_limit(9)), &mut blend);
                }
                _ => {
                    swing.display(
                        at(241),
                        yaw,
                        native,
                        Some(reverse_limit(6, false)),
                        &mut blend,
                    );
                }
            }
            assert_eq!(swing.spin.sweep, 0.);
        }
    }

    #[test]
    fn short_look_uses_visible_heading_and_keeps_delta_in_both_directions() {
        let start = Instant::now();
        for (old, shown) in [
            (-111.567_f32, 0_f32),
            (-49.62, 0.),
            (133.59, 180.),
            (-170., -180.),
        ] {
            for sign in [-1_f32, 1.] {
                let mut swing = Swing::default();
                let mut blend = Handoff {
                    raw: Some(old.to_radians()),
                    last: Some((start, shown.to_radians())),
                    manual: true,
                    ..Default::default()
                };
                for i in 1..=90 {
                    let step = (i.min(4) as f32) * sign;
                    let now = start + Duration::from_millis(i * 25);
                    let a = swing.display(now, 0., (old + step).to_radians(), None, &mut blend);
                    let error = a - (shown + step).to_radians();
                    assert!(error.sin().atan2(error.cos()).abs() < 0.0001);
                }
                blend.manual = false;
                let direction = if shown == 0. {
                    Direction::Forward
                } else {
                    Direction::Reverse {
                        after_look: true,
                        assist: true,
                    }
                };
                let limit = Some(Limit {
                    direction,
                    radians: 0.,
                    return_scale: 1.,
                });
                for i in 91..=145 {
                    let a = swing.display(
                        start + Duration::from_millis(i * 25),
                        0.,
                        (old + 4. * sign).to_radians(),
                        limit,
                        &mut blend,
                    );
                    let error = a - shown.to_radians();
                    assert!(error.sin().atan2(error.cos()).abs().to_degrees() <= 4.01);
                }
            }
        }
    }

    #[test]
    fn short_turn_rate_dip_does_not_stop_the_background() {
        // Brief reduction during a bend, as in drive 3 around 25.95 s.
        for hz in [30, 60, 144] {
            for sign in [-1_f32, 1.] {
                let start = Instant::now();
                let mut swing = Swing::default();
                let mut blend = Handoff::default();
                let cap = Some(Limit {
                    direction: Direction::Forward,
                    radians: 99_f32.to_radians(),
                    return_scale: 1.,
                });
                let mut yaw = 0.;
                let mut prev = 0.;
                for i in 0..=hz * 2 {
                    let t = i as f32 / hz as f32;
                    let turn = if (1.5..1.6).contains(&t) { 10_f32 } else { 32. };
                    yaw += sign * turn.to_radians() / hz as f32;
                    let orbit = swing.display(
                        start + Duration::from_secs_f32(t),
                        yaw,
                        -sign * 12_f32.to_radians(),
                        cap,
                        &mut blend,
                    );
                    let speed = sign * (yaw + orbit - prev).to_degrees() * hz as f32;
                    if (1.5..1.7).contains(&t) {
                        assert!(speed > 16., "{hz} Hz, {speed}");
                    }
                    prev = yaw + orbit;
                }
            }
        }
    }

    #[test]
    fn small_correction_keeps_return_moving() {
        // Level 9, 21.17–21.55 s. Approximate the observed orbit and speed
        // at entry. The native camera angle isn't recorded, so test both bounds.
        for side in [-1_f32, 1.] {
            for native in [0_f32, 20.] {
                let start = Instant::now();
                let mut swing = Swing {
                    offset: -side * 13.3_f32.to_radians(),
                    velocity: side * 19_f32.to_radians(),
                    rate: side * 5_f32.to_radians(),
                    previous: Some((start, 0.)),
                    ..Default::default()
                };
                let mut blend = Handoff {
                    last: Some((start, swing.offset)),
                    ..Default::default()
                };
                let cap = Some(Limit {
                    direction: Direction::Forward,
                    radians: 99_f32.to_radians(),
                    return_scale: 1.,
                });
                let mut yaw = 0.;
                let mut world = swing.offset;
                let mut time = 0;
                for (ms, rate) in [
                    (50, 1.3_f32),
                    (30, -1.7),
                    (50, -3.4),
                    (30, -3.3),
                    (20, -2.2),
                    (30, -1.4),
                    (30, -1.2),
                    (20, -1.),
                    (30, -0.8),
                    (30, -0.6),
                    (30, -0.5),
                    (30, -0.3),
                ] {
                    time += ms;
                    let dt = ms as f32 * 0.001;
                    yaw += side * rate.to_radians() * dt;
                    let offset = swing.display(
                        start + Duration::from_millis(time),
                        yaw,
                        -side * native.to_radians(),
                        cap,
                        &mut blend,
                    );
                    let speed = side * (yaw + offset - world).to_degrees() / dt;
                    assert!(speed > 5. && speed < 32., "time {time} speed {speed}");
                    world = yaw + offset;
                }
            }
        }
    }

    #[test]
    fn straightening_keeps_world_spin_and_eases_out() {
        for level in 4..10 {
            for turn in [30_f32, 60., 100.] {
                let mut swing = Swing::default();
                let mut blend = Handoff::default();
                let start = Instant::now();
                let cap = Some(Limit {
                    direction: Direction::Forward,
                    radians: FORWARD_DEGREES[level].to_radians(),
                    return_scale: 1.,
                });
                let (mut prev, mut low, mut trace) = (0., f32::MAX, Vec::new());
                for i in 0..=360 {
                    let t = i as f32 / 60.;
                    let yaw = turn.to_radians() * t.min(2.);
                    let at = start + Duration::from_secs_f32(t);
                    let orbit = swing.display(at, yaw.sin().atan2(yaw.cos()), 0., cap, &mut blend);
                    let world = yaw + orbit;
                    let diff: f32 = world - prev;
                    let speed = diff.sin().atan2(diff.cos()).to_degrees() * 60.;
                    prev = world;
                    if (121..150).contains(&i) {
                        low = low.min(speed);
                        if i % 4 == 1 {
                            trace.push(speed.round());
                        }
                    }
                    if i > 120 {
                        assert!(orbit <= 0.001, "crossed center");
                    }
                }
                assert!(trace[0] > 0.1 * turn && low > 0., "stall: {low} {trace:?}");
            }
        }
    }

    #[test]
    fn auto_return_speed_follows_the_swing_level() {
        let speeds: Vec<i64> = (1..STOCK).map(auto_return_speed).collect();
        assert_eq!(speeds, [1, 1, 1, 3, 3, 3, 5, 5, 5]);
    }

    #[test]
    fn measured_jump_dissolves_without_delaying_new_input() {
        let mut blend = Handoff::default();
        let start = Instant::now();
        let t = |m| start + Duration::from_millis(m);
        let last = (-3.798_f32).to_radians();
        let raw = (-14.726_f32).to_radians();
        blend.step(start, raw, Orbit::Forward(last));
        assert!((blend.step(t(49), raw, Orbit::Native) - last).abs() < 1e-6);
        for frame in 1..=28 {
            let at = t(49 + frame * 10);
            let a = blend.step(at, raw, Orbit::Native);
            let b = blend.step(at, raw + 0.02, Orbit::Native);
            assert!((b - a - 0.02).abs() < 1e-6);
            assert!((raw..=last).contains(&a));
        }
        assert!(blend.done());
        let first = blend.step(t(1200), 0.025, Orbit::Forward(0.));
        assert!((first - 0.025).abs() < 1e-6);
        assert_eq!(blend.step(t(1550), 0.025, Orbit::Forward(0.)), 0.);
    }

    #[test]
    fn release_matches_recorded_orbit_and_keeps_current_zoom() {
        // Relative orbit samples from the two abrupt changes in the 30 s
        // drive. Model a release on the first frame after each change.
        for (dt, last, raw, radius) in [
            (49, -3.798_f32, -14.726_f32, 8.590_f32),
            (26, 2.681, 13.627, 8.901),
        ] {
            let start = Instant::now();
            let car = pose(0., [0.; 3]);
            let (s, c) = raw.to_radians().sin_cos();
            let frame = pose(raw.to_radians(), [s * radius, -c * radius, 2.]);
            let mut blend = Handoff::default();
            let mut swing = Swing::default();
            blend.step(start, raw.to_radians(), Orbit::Forward(last.to_radians()));
            let mut previous = last;
            for n in 0..=30 {
                let t = start + Duration::from_millis(dt + n * 10);
                let out = frame
                    .transition(&car, None, &mut swing, &mut blend, t)
                    .unwrap_or(frame);
                let [x, y, z] = world(out);
                let angle = x.atan2(-y).to_degrees();
                assert!((x.hypot(y) - radius).abs() < 1e-5 && z == 2.);
                if n == 0 {
                    assert!((last - angle).abs() < 1e-4);
                }
                assert!((angle - previous).abs() < 0.8);
                previous = angle;
            }
            assert!(blend.done() && (previous - raw).abs() < 1e-4);
        }
    }

    #[test]
    fn rapid_reversal_and_pi_wrap_take_short_path() {
        let mut b = Handoff::default();
        let t = Instant::now();
        b.step(t, 0., Orbit::Reverse(3.13));
        let a = b.step(t, -3.13, Orbit::Native);
        assert!((a + 3.1531854).abs() < 1e-5);
        let now = t + Duration::from_millis(75);
        let mid = b.step(now, -3.12, Orbit::Native);
        let back = b.step(now, -3.12, Orbit::Forward(0.));
        assert!((mid - back).sin().abs() < 1e-5 && (mid - back).cos() > 0.);
        assert_eq!(
            b.step(t + Duration::from_secs(2), 0., Orbit::Forward(0.)),
            0.
        );
    }

    // Measure the camera in world space. A bounded car-relative angle
    // alone does not guarantee that the view follows the turn.
    #[test]
    fn centered_pullaway_follows_turn_instead_of_panning_backwards() {
        for level in [8, 9, 7, 6, 5, 4, 0] {
            for sign in [-1., 1.] {
                for hz in [30, 60, 144] {
                    for warm in [true, false] {
                        for rate in [15_f32, 60., 148.432] {
                            let mut swing = Swing::default();
                            let mut blend = Handoff {
                                released: !warm,
                                ..Default::default()
                            };
                            let start = Instant::now();
                            let cap = FORWARD_DEGREES[level].to_radians();
                            let limit = Some(Limit {
                                direction: Direction::Forward,
                                radians: cap,
                                return_scale: 1.,
                            });
                            let initial = sign * 3.1;
                            let mut prev = initial;
                            for i in 0..=hz * 3 {
                                let t = i as f32 / hz as f32;
                                let yaw = initial + sign * rate.to_radians() * t;
                                let car = pose(yaw, [0.; 3]);
                                let raw =
                                    pose(initial, [initial.sin() * 7., -initial.cos() * 7., 1.5]);
                                let view = raw
                                    .transition(
                                        &car,
                                        limit,
                                        &mut swing,
                                        &mut blend,
                                        start + Duration::from_secs_f32(t),
                                    )
                                    .unwrap_or(raw);
                                let [x, y, z] = world(view);
                                let angle = x.atan2(-y);
                                let turn = angle - prev;
                                let advance = sign * turn.sin().atan2(turn.cos()).to_degrees();
                                assert!(
                                    advance >= -0.0001,
                                    "level {level}, {hz} Hz, warm={warm}, {rate} deg/s, frame {i}: {advance} deg"
                                );
                                assert!(
                                    ((angle - yaw).sin().atan2((angle - yaw).cos())).abs()
                                        <= cap + 1e-5
                                );
                                assert!((x.hypot(y) - 7.).abs() < 1e-5 && z == 1.5);
                                prev = angle;
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn steady_circle_can_tighten_without_straightening_first() {
        // The stock circle recorded roughly 45 then 27 degrees of orbit.
        // Hold yaw rate constant to isolate the effect of GTA pulling in.
        for side in [-1., 1.] {
            for hz in [30, 60, 144] {
                let mut swing = Swing::default();
                let mut blend = Handoff::default();
                let limit = Some(Limit {
                    direction: Direction::Forward,
                    radians: FORWARD_DEGREES[8].to_radians(),
                    return_scale: 1.,
                });
                let start = Instant::now();
                let mut prev = 0.;
                for i in 0..=hz * 10 {
                    let t = i as f32 / hz as f32;
                    let yaw = side * t.min(6.) * 95_f32.to_radians();
                    let native = -side
                        * match i {
                            0 => 0.,
                            _ if t <= 3. => 45_f32.to_radians(),
                            _ if t <= 6. => 27_f32.to_radians(),
                            _ => 0.,
                        };
                    let now = start + Duration::from_secs_f32(t);
                    let orbit =
                        swing.display(now, yaw.sin().atan2(yaw.cos()), native, limit, &mut blend);
                    let angle = -side * orbit.to_degrees();
                    if i == 3 * hz {
                        assert!((34.0..37.0).contains(&angle), "{angle}");
                    }
                    if i == 6 * hz {
                        assert!((21.0..24.0).contains(&angle));
                    }
                    if t > 3. {
                        assert!(angle <= prev + 0.001 && angle >= -0.001);
                        // Once the car stops turning, the view coasts at up to the
                        // car's former rate instead of stopping first.
                        let fastest = if t > 6. { 95. } else { 60. };
                        assert!((prev - angle) * (hz as f32) < fastest);
                    }
                    prev = angle;
                }
                assert!(prev.abs() < 0.02);
            }
        }
    }

    #[test]
    fn wide_orbit_uses_native_extent_but_ignores_its_side() {
        let start = Instant::now();
        for &cap in &FORWARD_DEGREES[4..] {
            let mut left = Swing::default();
            let mut right = Swing::default();
            for i in 0..=420 {
                let t = i as f32 / 60.;
                let yaw = (t.min(3.) - 1.5).abs();
                let now = start + Duration::from_secs_f32(t);
                let native = if i == 0 { 0. } else { 0.75 };
                let a = left.step(now, yaw, native, cap.to_radians(), 1.);
                let b = right.step(now, yaw, -native, cap.to_radians(), 1.);
                assert_eq!(a, b);
                if i == 80 {
                    assert!(a > 0.1);
                }
                if i == 175 {
                    assert!(a < -0.1);
                }
                if i == 420 {
                    assert!(a.abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn wide_follow_reverses_with_the_car_then_recenters_at_rest() {
        for &cap in &FORWARD_DEGREES[4..] {
            let limit = Some(Limit {
                direction: Direction::Forward,
                radians: cap.to_radians(),
                return_scale: 1.,
            });
            let mut swing = Swing::default();
            let mut blend = Handoff::default();
            let start = Instant::now();
            let mut before = 0.;
            for i in 0..=360 {
                let t = i as f32 / 60.;
                let yaw = if t < 1. {
                    t
                } else if t < 3. {
                    2. - t
                } else {
                    -1.
                };
                let now = start + Duration::from_secs_f32(t);
                let angle = swing.display(now, yaw, 0., limit, &mut blend);
                assert_eq!(swing.display(now, yaw, 0., limit, &mut blend), angle);
                if (61..=180).contains(&i) {
                    assert!(yaw + angle < before);
                }
                if i == 180 {
                    assert!(angle > 0.1);
                }
                if i == 360 {
                    assert!(angle.abs() < 0.001, "{angle} {cap}");
                }
                before = yaw + angle;
            }
        }
    }

    #[test]
    fn forward_presets_preserve_old_five_and_spread_upper_levels() {
        let start = Instant::now();
        for sign in [-1., 1.] {
            let mut last = 0.;
            for (i, d) in FORWARD_DEGREES.iter().enumerate().skip(1) {
                let mut swing = Swing::default();
                let mut old = Swing::default();
                let mut angle = 0.;
                for frame in 0..=240 {
                    let t = frame as f32 / 60.;
                    let now = start + Duration::from_secs_f32(t);
                    let yaw = sign * 148.432_f32.to_radians() * t;
                    // Stock orbit builds to about 110 degrees in a donut.
                    let native = -sign * (148.432 * t).min(110.).to_radians();
                    angle = swing.step(now, yaw, native, d.to_radians(), 1.);
                    if i == 3 {
                        assert_eq!(angle, old.step(now, yaw, native, 12_f32.to_radians(), 1.));
                    }
                }
                let degrees = -sign * angle.to_degrees();
                assert!(degrees > last + if i >= 6 { 12. } else { 3. });
                last = degrees;
            }
        }
        assert_eq!(FORWARD_DEGREES.len(), STOCK as usize);
    }

    #[test]
    fn countersteer_centers_before_native_camera_changes_sides() {
        // The native orbit stays on its old side for 350 ms after reversal.
        // Its eventual jump must not propagate into the rendered pose.
        for side in [-1., 1.] {
            let start = Instant::now();
            let mut swing = Swing::default();
            let mut previous = 0.;
            let mut crossed = false;
            for frame in 0..=200 {
                let t = frame as f32 * 0.01;
                let now = start + Duration::from_millis(frame * 10);
                let yaw = 1.35 + side * (1. - (t - 1.).abs());
                let stale = side * if t < 1.35 { -0.5 } else { 0.5 };
                let car = pose(yaw, [0.; 3]);
                let (s, c) = (yaw + stale).sin_cos();
                let native = pose(yaw + stale, [s * 7., -c * 7., 1.8]);
                let out = native
                    .followed(&car, REVERSE_DEGREES[1].to_radians(), &mut swing, now)
                    .unwrap_or(native);
                let [x, y, z] = world(out);
                let angle = (x.atan2(-y) - yaw).to_degrees() * side;
                assert!(angle.abs() <= 2.0001 && z == 1.8);
                if frame > 0 {
                    assert!((angle - previous).abs() < 0.35);
                }
                if frame == 100 {
                    assert!(angle < -1.5);
                }
                if frame > 100 && angle > 0. && previous <= 0. {
                    assert!(!crossed && frame < 118);
                    crossed = true;
                }
                previous = angle;
            }
            assert!(crossed && previous > 1.5);
        }
    }

    #[test]
    fn swing_matches_across_frame_rates_and_settles_at_rest() {
        let run = |hz: u32| {
            let mut swing = Swing::default();
            let start = Instant::now();
            let mut trace = Vec::new();
            for i in 0..=hz * 4 {
                let t = i as f32 / hz as f32;
                let yaw = 3.1 + (t.min(3.) * std::f32::consts::TAU).sin() * 0.2;
                // This crosses the heading seam at every other turn.
                let yaw = yaw.sin().atan2(yaw.cos());
                let now = start + Duration::from_secs_f32(t);
                let value = swing
                    .step(now, yaw, 0., REVERSE_DEGREES[1].to_radians(), 1.)
                    .to_degrees();
                assert!(value.abs() <= 2.0001);
                if i.is_multiple_of(hz / 6) {
                    trace.push(value);
                }
            }
            assert!(trace.last().unwrap().abs() < 0.001);
            trace
        };
        let reference = run(240);
        for hz in [30, 60, 90, 120, 144] {
            let trace = run(hz);
            for (a, b) in trace.iter().zip(&reference) {
                assert!((a - b).abs() < 0.05, "{hz} fps: {a} versus {b}");
            }
        }
    }

    #[test]
    fn return_speed_scales_inward_travel_and_keeps_the_same_limit() {
        for &cap in &FORWARD_DEGREES[1..] {
            for hz in [30, 60, 144] {
                for sign in [-1., 1.] {
                    let mut slower = f32::INFINITY;
                    for speed in 1..=10 {
                        let start = Instant::now();
                        let mut swing = Swing::default();
                        let mut blend = Handoff::default();
                        let limit = Some(Limit {
                            direction: Direction::Forward,
                            radians: cap.to_radians(),
                            return_scale: return_scale(speed),
                        });
                        let mut previous = cap;
                        for frame in 0..=hz * 10 {
                            let at = start + Duration::from_secs_f32(frame as f32 / hz as f32);
                            let native = if frame == 0 { sign * 2.5 } else { 0. };
                            let angle = sign
                                * swing
                                    .display(at, 0., native, limit, &mut blend)
                                    .to_degrees();
                            if frame == 0 {
                                assert!((angle - cap).abs() < 0.001);
                            }
                            if frame == hz / 3 {
                                assert!(angle < slower, "level {cap} speed {speed} @ {hz}Hz");
                                slower = angle;
                            }
                            assert!((0. ..=previous + 0.0001).contains(&angle));
                            previous = angle;
                        }
                        assert!(previous < 0.001);
                    }
                }
            }
        }
    }

    #[test]
    fn wide_return_leaves_room_near_center() {
        // Recorded stock exit at 50.8 s: 7.5°, 4.5°, 2.8°, 1.8° at 250 ms intervals.
        // Isolate the coast by holding vehicle heading steady.
        for hz in [30, 60, 144] {
            for side in [-1_f32, 1.] {
                let start = Instant::now();
                let mut swing = Swing {
                    previous: Some((start, 0.)),
                    offset: side * 7.5_f32.to_radians(),
                    velocity: -side * 15_f32.to_radians(),
                    ..Default::default()
                };
                let mut last = 7.5;
                for i in 1..=hz * 3 {
                    let at = start + Duration::from_secs_f32(i as f32 / hz as f32);
                    let angle = side * swing.step(at, 0., 0., 99_f32.to_radians(), 1.).to_degrees();
                    assert!(angle >= 0. && angle < last);
                    if i == hz / 2 {
                        assert!((2.1..3.3).contains(&angle), "{hz} Hz: {angle}");
                    }
                    if i == hz {
                        assert!((0.55..1.35).contains(&angle));
                    }
                    last = angle;
                }
                assert!(last < 0.03);
            }
        }
    }

    #[test]
    fn forward_return_builds_speed_before_settling_at_center() {
        let start = Instant::now();
        let mut swing = Swing::default();
        let mut blend = Handoff::default();
        let cap = Some(Limit {
            direction: Direction::Forward,
            radians: FORWARD_DEGREES[8].to_radians(),
            return_scale: return_scale(DEFAULT_RETURN),
        });
        let mut prev = swing.display(start, 0., 10_f32.to_radians(), cap, &mut blend);
        let mut peak = 0_f32;
        let mut last_speed = 0_f32;
        for i in 1..=180 {
            let at = start + Duration::from_secs_f32(i as f32 / 60.);
            let angle = swing.display(at, 0., 0., cap, &mut blend);
            let speed = (prev - angle).to_degrees() * 60.;
            assert!(speed >= 0. && (speed - last_speed).abs() < 5.);
            peak = peak.max(speed);
            last_speed = speed;
            prev = angle;
        }
        assert!((12. ..30.).contains(&peak) && last_speed < 0.1);
    }

    #[test]
    fn fastest_return_ramps_up_and_brakes_on_both_sides() {
        for hz in [30, 60, 144] {
            for side in [-1., 1.] {
                let mut swing = Swing::default();
                let mut blend = Handoff::default();
                let start = Instant::now();
                let cap = Some(Limit {
                    direction: Direction::Forward,
                    radians: FORWARD_DEGREES[9].to_radians(),
                    return_scale: return_scale(10),
                });
                let mut last =
                    swing.display(start, 0., side * 12_f32.to_radians(), cap, &mut blend);
                let mut prev_speed = 0.;
                let mut peak = 0_f32;
                let mut peak_frame = 0;
                for i in 1..=hz * 2 {
                    let at = start + Duration::from_secs_f32(i as f32 / hz as f32);
                    let angle = swing.display(at, 0., 0., cap, &mut blend);
                    let speed = side * (last - angle).to_degrees() * hz as f32;
                    assert!(angle * side >= 0. && speed >= 0.);
                    assert!((speed - prev_speed).abs() * (hz as f32) < 240.);
                    if speed > peak {
                        peak = speed;
                        peak_frame = i;
                    }
                    last = angle;
                    prev_speed = speed;
                }
                assert!(peak_frame > hz / 8 && peak_frame < hz / 2);
                assert!(peak > 15. && prev_speed < 0.01 && last.abs() < 0.0001);
            }
        }
    }

    #[test]
    fn no_stale_turn_after_cuts_and_no_swing_on_zero() {
        let mut swing = Swing::default();
        let start = Instant::now();
        let limit = REVERSE_DEGREES[1].to_radians();
        swing.step(start, 0., 0., limit, 1.);
        let now = start + Duration::from_millis(60);
        let offset = swing.step(now, 0.05, 0., limit, 1.);
        assert!(offset < 0.);
        assert_eq!(swing.step(now, 0.05, 0.5, limit, 1.), offset);
        assert_eq!(
            swing.step(now + Duration::from_secs(2), -0.7, 0., limit, 1.),
            0.
        );
        assert_eq!(
            swing.step(now + Duration::from_millis(2020), 0.2, 0.5, 0., 1.),
            0.
        );
        assert!(swing.previous.is_none());
    }

    impl Tracking {
        // Straight travel, with no lateral component.
        fn track(&mut self, now: u64, forward: f32, reverse_gear: bool) -> Option<Direction> {
            self.track_motion(now, forward, forward.abs(), reverse_gear)
        }
    }

    #[test]
    fn drift_through_negative_forward_speed_keeps_rear_view_until_stopped() {
        let mut state = Tracking::default();
        // Elapsed ms, speed and longitudinal speed in km/h from a donut.
        for (now, speed, forward) in [
            (20473, 29.12, 2.03),
            (20519, 26.70, -1.71),
            (20747, 17.39, -10.66),
            (21064, 6.68, -5.70),
            (21109, 5.09, -4.76),
            (21333, 1.21, -1.20),
            (21379, 0.44, -0.43),
        ] {
            assert_eq!(
                state.track_motion(now, forward / 3.6, speed / 3.6, false),
                Some(Direction::Forward)
            );
        }
        assert_eq!(
            state.track(21423, -0.3, true),
            Some(Direction::Reverse {
                after_look: false,
                assist: false
            })
        );
    }

    #[test]
    fn reverse_after_sliding_requires_continuous_alignment() {
        let mut state = Tracking::Forward;
        for (now, forward) in [(0, -0.5), (100, -5.), (400, -3.), (450, -5.), (799, -5.)] {
            assert_eq!(
                state.track_motion(now, forward, 5., true),
                Some(Direction::Forward)
            );
        }
        assert_eq!(
            state.track(800, -5., true),
            Some(Direction::Reverse {
                after_look: false,
                assist: false
            })
        );
        assert_eq!(state.track(900, 2., false), Some(Direction::Forward));
        state.track_motion(950, -0.5, 5., false);
        assert_eq!(state.track(1000, 2., false), Some(Direction::Forward));
        assert_eq!(state, Tracking::Forward);
        state.track_motion(1100, -0.5, 5., false);
        state.release();
        assert_eq!(state, Tracking::Idle);
    }

    #[test]
    fn hold_on_both_turn_directions_until_actual_reverse() {
        for side in [-1., 1.] {
            let mut state = Tracking::default();
            assert_eq!(state.track(0, 0., false), None);
            assert_eq!(state.track(1, 5., false), Some(Direction::Forward));
            for frame in 0..=180 {
                let forward = (150 - frame).max(0) as f32 * 0.02;
                let turn = side * frame as f32 * 0.01;
                assert_eq!(
                    state.track(frame as u64 + 2, forward, frame >= 155),
                    Some(Direction::Forward)
                );
                let car = pose(turn, [0.; 3]);
                let cam = pose(0., [0., -5., 2.]);
                let out = cam.limited(&car, 0.).unwrap_or(cam);
                let [x, y, z] = world(out);
                assert!((x - 5. * turn.sin()).abs() < 1e-5);
                assert!((y + 5. * turn.cos()).abs() < 1e-5);
                assert_eq!(z, 2.);
            }
            assert_eq!(state.track(183, -0.02, true), Some(Direction::Forward));
            let reverse = Some(Direction::Reverse {
                after_look: false,
                assist: false,
            });
            assert_eq!(state.track(184, -0.25, true), reverse);
            assert_eq!(state.track(185, 0., false), reverse);
            assert_eq!(state.track(186, 0.25, false), Some(Direction::Forward));
        }
    }

    #[test]
    fn no_auto_lock_on_parked_entry_or_while_looking_around() {
        let mut state = Tracking::default();
        assert_eq!(state.track(0, 0.24, false), None);
        assert_eq!(state.track(1, 0.3, true), None);
        state = Tracking::FreeLook { last_input_ms: 10 };
        state.release();
        assert_eq!(state.track(20, 0., false), None);
        assert_eq!(state.track(259, 2., false), None);
        state = Tracking::FreeLook { last_input_ms: 260 };
        assert_eq!(state.track(509, 2., false), None);
        assert_eq!(state.track(510, 2., false), Some(Direction::Forward));
        state.release();
        assert_eq!(state.track(520, 0., false), None);
    }

    fn pose(yaw: f32, pos: [f32; 3]) -> Pose {
        let (s, c) = yaw.sin_cos();
        let (pos, cell) = split(pos);
        Pose {
            axes: [[c, s, 0., 5.], [-s, c, 0., 6.], [0., 0., 1., 7.]],
            pos,
            cell,
        }
    }
    fn world(p: Pose) -> [f32; 3] {
        unpack(&pack(p.pos, p.cell))
    }

    #[test]
    fn parked_side_view_returns_during_a_slow_circle_without_crossing_center() {
        let start = Instant::now();
        for side in [-1., 1.] {
            for hz in [30, 60, 144] {
                for cap in REVERSE_DEGREES {
                    let mut state = Tracking::FreeLook { last_input_ms: 0 };
                    assert_eq!(state.track(3000, 0., false), None);
                    let mut swing = Swing::default();
                    let mut blend = Handoff {
                        released: true,
                        ..Default::default()
                    };
                    let mut prev = 90.;
                    // GTA keeps the same relative side view for a full lap.
                    for i in 0..=40 * hz {
                        let sec = i as f32 / hz as f32;
                        let dir = state.track(3100 + (sec * 1000.) as u64, 0.64, false);
                        let limit = dir.map(|direction| Limit {
                            direction,
                            radians: cap.to_radians(),
                            return_scale: 1.,
                        });
                        let yaw = side * sec * 0.16;
                        let (s, c) = yaw.sin_cos();
                        let car = pose(yaw, [side * 4. * c, side * 4. * s, 0.]);
                        let [x, y, _] = world(car);
                        let raw = yaw - side * std::f32::consts::FRAC_PI_2;
                        let cam = pose(raw, [x + raw.sin() * 5., y - raw.cos() * 5., 2.]);
                        let now = start + Duration::from_secs_f32(sec);
                        let out = cam
                            .transition(&car, limit, &mut swing, &mut blend, now)
                            .unwrap_or(cam);
                        let [cx, cy, z] = world(out);
                        let angle = (cx - x).atan2(y - cy) - yaw;
                        let degrees = -side * angle.sin().atan2(angle.cos()).to_degrees();
                        assert_eq!(z, 2.);
                        assert!(((cx - x).hypot(cy - y) - 5.).abs() < 1e-5);
                        assert!((degrees - prev).abs() * (hz as f32) < 155.);
                        if i == 0 {
                            assert!((degrees - 90.).abs() < 0.001);
                        }
                        if i == hz / 2 {
                            assert!((40.0..55.0).contains(&degrees));
                        }
                        if sec > 1.03 {
                            assert!(degrees.abs() <= cap + 0.001);
                        }
                        if cap == 0. {
                            assert!(degrees >= -0.001 && degrees <= prev + 0.001);
                        }
                        prev = degrees;
                    }
                }
            }
        }
    }

    #[test]
    fn countersteering_through_center_and_interrupting_a_return_do_not_snap() {
        let start = Instant::now();
        let t = |ms| start + Duration::from_millis(ms);
        for side in [-1., 1.] {
            let mut blend = Handoff::default();
            let mut swing = Swing::default();
            let limit = Some(Limit {
                direction: Direction::Forward,
                radians: 0.,
                return_scale: 1.,
            });
            let mut prev = blend.step(start, side, Orbit::Native);
            for i in 1..=35 {
                // While returning, the native camera sweeps through zero
                // and reaches the opposite side. The displayed view must not.
                let raw = side * (1. - i as f32 / 20.);
                let now = t(i * 10);
                let desired = swing.target(now, 0., raw, limit, blend.released);
                let angle = blend.step(now, raw, desired);
                assert!(angle * side > 0. && angle.abs() <= prev.abs() + 1e-6);
                assert!((angle - prev).abs() < 0.022);
                prev = angle;
            }
            let manual = blend.step(t(360), -side, Orbit::Native);
            assert!((manual - prev).abs() < 1e-6);
            assert!((blend.step(t(360), -side + 0.08, Orbit::Native) - manual - 0.08).abs() < 1e-6);
            let mid = blend.step(t(600), -side, Orbit::Native);
            assert!((blend.step(t(610), -side, Orbit::Forward(0.)) - mid).abs() < 1e-6);
            assert_eq!(blend.step(t(2500), -side, Orbit::Forward(0.)), 0.);
        }
    }

    #[test]
    fn reverse_motion_uses_the_front_until_forward_motion_or_free_look() {
        let mut state = Tracking::default();
        let front = Some(Direction::Reverse {
            after_look: false,
            assist: false,
        });
        assert_eq!(state.track(0, -0.2, true), None);
        assert_eq!(state.track(1, -0.25, false), front);
        for velocity in [-8., -0.07, 0., 0.1, 0.24] {
            assert_eq!(state.track(2, velocity, false), front);
        }
        state = Tracking::FreeLook { last_input_ms: 3 };
        assert_eq!(state.track(4, 0., true), None);
        assert_eq!(
            state.track(5, -1., true),
            Some(Direction::Reverse {
                after_look: true,
                assist: false
            })
        );
        assert_eq!(state.track(6, 1., false), Some(Direction::Forward));
    }

    fn reverse_limit(level: usize, after_look: bool) -> Limit {
        Limit {
            direction: Direction::Reverse {
                after_look,
                assist: false,
            },
            radians: REVERSE_DEGREES[level].to_radians(),
            return_scale: 1.,
        }
    }

    #[test]
    fn reverse_uses_longitudinal_speed_or_continuous_time() {
        let mut view = CameraView::default();
        let mut tick = |ms, v: f32| view.track_motion(ms, -v, v, true, true);
        for ms in (0..=2500).step_by(50) {
            assert_eq!(tick(ms, 15. / 3.6), Some(Direction::Forward));
        }
        assert_eq!(tick(2550, 0.), Some(Direction::Forward));
        for ms in (2600..5600).step_by(50) {
            assert_eq!(tick(ms, 1.), Some(Direction::Forward));
        }
        assert!(matches!(tick(5600, 1.), Some(Direction::Reverse { .. })));
        let mut view = CameraView::default();
        assert_eq!(
            view.track_motion(0, -4., 4., true, true),
            Some(Direction::Forward)
        );
        assert!(matches!(
            view.track_motion(25, -4.2, 4.2, true, true),
            Some(Direction::Reverse { .. })
        ));
    }
    #[test]
    fn parking_ignores_nudges_and_finishes_a_confirmed_orbit_at_rest() {
        for side in [-1., 1.] {
            let mut view = CameraView::default();
            let mut swing = Swing::default();
            let mut blend = Handoff::default();
            let start = Instant::now();
            let mut last = 0_f32;
            let mut frame = |ms, forward: f32, native: f32| {
                let direction = view
                    .track_motion(ms, forward, forward.abs(), forward < 0., true)
                    .unwrap();
                let cap = match direction {
                    Direction::Forward => FORWARD_DEGREES[6],
                    Direction::Reverse { .. } => REVERSE_DEGREES[6],
                };
                let at = start + Duration::from_millis(ms);
                let angle = swing.display(
                    at,
                    0.,
                    side * native.to_radians(),
                    Some(Limit {
                        direction,
                        radians: cap.to_radians(),
                        return_scale: return_scale(10),
                    }),
                    &mut blend,
                );
                let diff = angle - last;
                assert!(diff.sin().atan2(diff.cos()).to_degrees().abs() < 9.);
                last = angle;
                angle.sin().atan2(angle.cos()).to_degrees().abs()
            };
            frame(0, 4., 0.);
            // Separate nudges and a native side view must never add up.
            for ms in (50..1000).step_by(50) {
                let speed = if ms % 250 == 0 { 0. } else { -1. };
                assert!(frame(ms, speed, 84.) < 0.01);
            }
            frame(1000, 0., 84.);
            for ms in (1050..=3400).step_by(50) {
                let angle = frame(ms, if ms < 1500 { -5. } else { 0. }, 84.);
                if ms >= 3300 {
                    assert!(angle > 179.99);
                }
            }
            // A single 1.2 km/h forward sample used to trigger a full turn.
            for ms in (3450..=5500).step_by(50) {
                assert!(frame(ms, if ms == 3450 { 1.2 / 3.6 } else { 0. }, 0.) > 179.99);
            }
            for ms in (5550..=8000).step_by(50) {
                let angle = frame(ms, if ms < 6100 { 2. } else { 0. }, 0.);
                if ms >= 7800 {
                    assert!(angle < 0.01);
                }
            }
        }
    }

    #[test]
    fn rapid_parking_reversal_brakes_before_reversing_the_orbit() {
        let mut swing = Swing::default();
        let mut blend = Handoff::default();
        let start = Instant::now();
        let mut previous = 0.;
        let mut velocity = 0_f32;
        for ms in (0..=3500).step_by(20) {
            let direction = if (100..1300).contains(&ms) {
                Direction::Reverse {
                    after_look: false,
                    assist: true,
                }
            } else {
                Direction::Forward
            };
            let at = start + Duration::from_millis(ms);
            let angle = swing.display(
                at,
                0.,
                0.,
                Some(Limit {
                    direction,
                    radians: 16_f32.to_radians(),
                    return_scale: 1.,
                }),
                &mut blend,
            );
            let delta: f32 = angle - previous;
            let speed = delta.sin().atan2(delta.cos()).to_degrees() / 0.02;
            assert!((speed - velocity).abs() < 20.);
            if ms == 1300 {
                assert!(speed * velocity > 0. && speed.abs() > 80.);
            }
            velocity = speed;
            previous = angle;
        }
        assert!(previous.abs() < 0.001);
    }

    #[test]
    fn reverse_assist_needs_continuous_backing_after_a_look_or_stop() {
        let mut state = Tracking::default();
        let assist = |state: &mut Tracking, ms, forward| {
            matches!(
                state.track(ms, forward, true),
                Some(Direction::Reverse { assist: true, .. })
            )
        };
        assert!(!assist(&mut state, 0, -4.));
        assert!(!assist(&mut state, 799, -4.));
        assert!(!assist(&mut state, 800, -1.));
        assert!(!assist(&mut state, 1800, -1.));
        assert!(!assist(&mut state, 1900, -4.));
        assert!(!assist(&mut state, 2500, 0.));
        assert!(!assist(&mut state, 2600, -4.));
        assert!(!assist(&mut state, 3399, -4.));
        assert!(!assist(&mut state, 3400, -4.));
        state = Tracking::FreeLook {
            last_input_ms: 3500,
        };
        assert!(!assist(&mut state, 3600, -4.));
        assert!(!assist(&mut state, 4399, -4.));
        assert!(assist(&mut state, 4400, -5.));
        assert_eq!(state.track(4410, 1., false), Some(Direction::Forward));
        assert!(!assist(&mut state, 4420, -4.));
    }

    #[test]
    fn reverse_circle_reaches_front_even_if_native_view_never_does() {
        for hz in [30, 60, 144] {
            for side in [-1., 1.] {
                for &cap in &REVERSE_DEGREES[1..] {
                    for raw in [0_f32, 90., 129.] {
                        let start = Instant::now();
                        let mut tracking = Tracking::FreeLook { last_input_ms: 0 };
                        let mut swing = Swing::default();
                        let mut blend = Handoff {
                            released: true,
                            ..Default::default()
                        };
                        let mut prev = side * raw.to_radians();
                        for i in 0..=hz * 4 {
                            let t = i as f32 / hz as f32;
                            let yaw = side * t * 95_f32.to_radians();
                            let direction =
                                tracking.track_motion(i * 1000 / hz, -6., 7., true).unwrap();
                            let limit = Some(Limit {
                                direction,
                                radians: cap.to_radians(),
                                return_scale: 1.,
                            });
                            // GTA crosses the seam and switches sides during the return.
                            let native = side * if t < 1.1 { raw.to_radians() } else { -1.7 };
                            let angle = swing.display(
                                start + Duration::from_secs_f32(t),
                                yaw.sin().atan2(yaw.cos()),
                                native,
                                limit,
                                &mut blend,
                            );
                            let delta = angle - prev;
                            assert!(
                                delta.sin().atan2(delta.cos()).to_degrees().abs() * (hz as f32)
                                    < 200.
                            );
                            if t <= 0.8 {
                                assert!((angle - native).sin().abs() < 1e-5);
                            }
                            if t >= 2.6 {
                                assert!(swing.front);
                                assert!(front_offset(angle).to_degrees().abs() <= cap + 0.001);
                            }
                            prev = angle;
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn manual_orbit_interrupts_assisted_reverse_without_a_jump() {
        let start = Instant::now();
        let mut swing = Swing::default();
        let mut blend = Handoff {
            released: true,
            ..Default::default()
        };
        let cap = Some(Limit {
            direction: Direction::Reverse {
                after_look: true,
                assist: true,
            },
            radians: 16_f32.to_radians(),
            return_scale: 1.,
        });
        for i in 0..=25 {
            swing.display(
                start + Duration::from_millis(i * 16),
                0.,
                1.4,
                cap,
                &mut blend,
            );
        }
        let prev = blend.last.unwrap().1;
        let a = swing.display(
            start + Duration::from_millis(416),
            0.,
            1.45,
            None,
            &mut blend,
        );
        assert!((prev - a).abs() < 1e-5 && !swing.front);
        let b = swing.display(
            start + Duration::from_millis(432),
            0.,
            1.55,
            None,
            &mut blend,
        );
        assert!(b > a + 0.08);
    }

    #[test]
    fn reverse_carries_the_native_orbit_through_takeover() {
        // Last two samples of a native swing and the next render interval
        // from the straight backing test. Also cover normal acquisition at 135°.
        for (a, b, assist) in [(53.598_f32, 62.413_f32, true), (124., 132., false)] {
            for side in [-1., 1.] {
                let mut swing = Swing::default();
                let mut blend = Handoff {
                    released: true,
                    ..Default::default()
                };
                let start = Instant::now();
                let mut frame = |ms, degrees: f32, help| {
                    let mut cap = reverse_limit(6, false);
                    cap.direction = Direction::Reverse {
                        after_look: false,
                        assist: help,
                    };
                    let native = side * degrees.to_radians();
                    let at = start + Duration::from_millis(ms);
                    swing.display(at, 0., native, Some(cap), &mut blend)
                };
                frame(0, a, false);
                let mut last = frame(47, b, false);
                let incoming = (b - a) / 0.047;
                for i in 1..=40 {
                    // Cross the +/-180° seam while the mod is still blending.
                    let native = if i < 4 { b + i as f32 * 8. } else { -179. };
                    let angle = frame(47 + 48 * i, native, assist);
                    let delta = angle - last;
                    let speed = side * delta.sin().atan2(delta.cos()).to_degrees() / 0.048;
                    if i == 1 {
                        assert!((speed - incoming).abs() < incoming * 0.15);
                    }
                    assert!((-0.01..=incoming * 1.15).contains(&speed), "{speed}");
                    last = angle;
                }
                assert!(front_offset(last).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn reverse_waits_for_the_actual_front_view_then_blends() {
        let start = Instant::now();
        for sign in [-1., 1.] {
            for after_look in [false, true] {
                let mut swing = Swing::default();
                let mut blend = Handoff::default();
                let limit = Some(reverse_limit(1, after_look));
                let car = pose(0., [0.; 3]);
                let delta = if after_look { 1. } else { 40. };
                let mut prev = None;
                for (i, degrees) in [0_f32, 60., 100., 134., 180. - delta, 180. - delta]
                    .into_iter()
                    .enumerate()
                {
                    let t = start + Duration::from_millis(i as u64 * 16);
                    let a = sign * degrees.to_radians();
                    let view = pose(a, [5. * a.sin(), -5. * a.cos(), 2.]);
                    let out = view
                        .transition(&car, limit, &mut swing, &mut blend, t)
                        .unwrap_or(view);
                    if i < 4 {
                        assert_eq!(view, out);
                        assert!(!swing.front);
                    }
                    if i == 3 {
                        prev = Some(world(out));
                    }
                    if i == 4 {
                        // Even a native jump to center after free look must
                        // blend from the last displayed position.
                        assert!(swing.front);
                        let last = prev.unwrap();
                        for (a, b) in world(out).into_iter().zip(last) {
                            assert!((a - b).abs() < 1e-5);
                        }
                    }
                    if i == 5 {
                        assert!(world(out)[0].abs() < prev.unwrap()[0].abs());
                    }
                }
                let view = pose(sign * 2.7, [sign * 3., 4., 2.]);
                let out = view
                    .transition(
                        &car,
                        limit,
                        &mut swing,
                        &mut blend,
                        start + Duration::from_millis(800),
                    )
                    .unwrap_or(view);
                let [x, y, z] = world(out);
                assert!(x.atan2(y).to_degrees().abs() <= 2.001 && z == 2.);
            }
        }
    }

    #[test]
    fn reverse_limits_follow_turns_across_the_angle_wrap_at_all_frame_rates() {
        let start = Instant::now();
        for fps in [30., 60., 144.] {
            for (level, &cap) in REVERSE_DEGREES.iter().enumerate().skip(1) {
                let mut swing = Swing::default();
                let mut blend = Handoff::default();
                let limit = Some(reverse_limit(level, false));
                let mut last = 0_f32;
                let mut peak = 0_f32;
                for frame in 0..(5. * fps) as u32 {
                    let sec = frame as f32 / fps;
                    let yaw = 3.1 + (sec * 3.).sin();
                    let t = start + Duration::from_secs_f32(sec);
                    let origin = [95., -64., 3.];
                    let car = pose(yaw, origin);
                    // Deliberately alternate around the +180°/-180° seam.
                    let raw =
                        yaw + std::f32::consts::PI + if frame % 2 == 0 { 0.005 } else { -0.005 };
                    let r = 5. + sec.sin();
                    let view = pose(
                        raw,
                        [origin[0] + r * raw.sin(), origin[1] - r * raw.cos(), 5.],
                    );
                    let out = view
                        .transition(&car, limit, &mut swing, &mut blend, t)
                        .unwrap_or(view);
                    let [x, y, z] = world(out);
                    let (x, y) = (x - origin[0], y - origin[1]);
                    let d = (-x).atan2(y) - yaw;
                    let offset = d.sin().atan2(d.cos()).to_degrees();
                    assert!(offset.abs() <= cap + 0.001);
                    assert!(
                        (offset - last).abs() < 9.,
                        "jump at {fps} fps, level {level}"
                    );
                    assert!(out.valid() && z == 5. && (x.hypot(y) - r).abs() < 0.0001);
                    peak = peak.max(offset.abs());
                    last = offset;
                }
                assert!(peak > cap * 0.45);
            }
        }
    }

    #[test]
    fn reverse_yields_to_mouse_and_waits_for_recentering() {
        let start = Instant::now();
        let mut swing = Swing::default();
        let mut blend = Handoff::default();
        let mut evaluate = |ms, deg: f32, limit| {
            let at = start + Duration::from_millis(ms);
            let native = deg.to_radians();
            let desired = swing.target(at, 0., native, limit, blend.released);
            (
                blend.step(at, native, desired),
                matches!(desired, Orbit::Reverse(_)),
            )
        };
        let driving = Some(reverse_limit(1, false));
        let returning = Some(reverse_limit(1, true));
        evaluate(0, 180., driving);
        evaluate(16, 180., driving);
        let last = evaluate(200, 150., driving).0;
        let released = evaluate(216, -146., None).0;
        assert!((released - last).sin().abs() < 1e-5);
        assert!(!evaluate(900, 156., returning).1);
        assert!(!evaluate(920, -178., returning).1);
        assert!(evaluate(940, -179., returning).1);
    }

    #[test]
    fn always_within_selected_limit_in_both_directions() {
        for i in -1800..=1800 {
            let a = (i as f32 * 0.1).to_radians();
            let mut last = 0.;
            for d in REVERSE_DEGREES {
                let v = bounded(a, d.to_radians());
                assert!(v.abs() >= last && v.abs() <= d.to_radians() + 1e-6);
                assert!(v.abs() <= a.abs() + 1e-6 && v * a >= 0.);
                last = v.abs();
            }
        }
        assert_eq!(STOCK as usize, REVERSE_DEGREES.len());
    }

    #[test]
    fn no_extra_motion_inside_limit_and_no_jump_at_boundary() {
        let car = pose(0., [0.; 3]);
        assert!(pose(0., [0.1, -8., 1.5]).limited(&car, 0.1).is_none());
        for i in 0..5000 {
            let a = i as f32 / 10000.;
            let delta = bounded(a + 0.0001, 0.2) - bounded(a, 0.2);
            assert!((0.0..0.000101).contains(&delta));
        }
    }

    #[test]
    fn lock_tracks_current_car_across_grid_and_angle_seams() {
        for i in -720..720 {
            let angle = (i as f32 / 2.).to_radians();
            let pos = [-32. + angle, 63.9, 100.];
            let car = pose(angle, pos);
            let yaw = angle + 0.56;
            let (s, c) = yaw.sin_cos();
            let cam = pose(yaw, [pos[0] + s * 8., pos[1] - c * 8., 102.]);
            for d in REVERSE_DEGREES {
                let limit = d.to_radians();
                let out = cam.limited(&car, limit).unwrap();
                let [x, y, z] = world(out);
                let error = (x - pos[0]).atan2(pos[1] - y) - angle - bounded(0.56, limit);
                assert!(error.sin().abs() < 0.00001 && error.cos() > 0.99);
                assert!(((x - pos[0]).hypot(y - pos[1]) - 8.).abs() < 0.00002);
                assert_eq!(z, 102.);
            }
        }
    }

    #[test]
    fn pitched_view_retains_projection_of_car() {
        let car = pose(0., [0., 0., 0.]);
        let mut cam = pose(0., [4., -6., 1.8]);
        cam.axes[1] = [0., 0.96, -0.28, 6.];
        cam.axes[2] = [0., 0.28, 0.96, 7.];
        let out = cam.limited(&car, 0.).unwrap();
        for i in 0..3 {
            let project = |p: Pose| (0..3).map(|k| p.axes[i][k] * world(p)[k]).sum::<f32>();
            assert!((project(cam) - project(out)).abs() < 0.00001);
            assert_eq!(cam.axes[i][2..], out.axes[i][2..]);
        }
    }

    #[test]
    fn ignore_broken_views() {
        let car = pose(0., [0.; 3]);
        for cam in [
            Pose::default(),
            car,
            pose(0., [90., 5., 0.]),
            pose(f32::NAN, [1., 2., 3.]),
        ] {
            assert!(cam.limited(&car, 0.).is_none());
        }
    }

    // Optional replay at the recorded timestamps. The measured offset is
    // not a raw pre-hook pose. Only use it to reconstruct the input geometry.
    #[test]
    fn replay_camera_samples() {
        let Ok(input) = std::env::var("VICE_CAMERA_CSV") else {
            return;
        };
        let csv = std::fs::read_to_string(input).unwrap();
        let mut rows = 0;
        let start = Instant::now();
        let mut swings = FORWARD_DEGREES.map(|_| Swing::default());
        let mut blends = FORWARD_DEGREES.map(|_| Handoff::default());
        let mut previous = None::<(f32, f32, f32)>;
        let mut last_turn = None::<(f32, f32, f32, f32)>;
        let (mut turns, mut recorded_opposite, mut replay_opposite) = (0, 0, 0);
        let (mut measured, mut simulated) = (0_f32, 0_f32);
        let mut tracking = [Tracking::default(), Tracking::default()];
        let mut reversals = [0; 2];
        for row in csv.lines().skip(1) {
            let v: Vec<f32> = row.split(',').map(|s| s.parse().unwrap()).collect();
            if v.len() >= 9 {
                // Compare the old longitudinal-only decision to full motion.
                // The recording includes look input but no selected gear.
                let ms = v[0] as u64;
                for (i, speed) in [v[7].abs(), v[1]].into_iter().enumerate() {
                    let state = &mut tracking[i];
                    if v[8] != 0. {
                        *state = Tracking::FreeLook { last_input_ms: ms };
                        continue;
                    }
                    let following = matches!(state, Tracking::Forward | Tracking::Sliding { .. });
                    let dir = state.track_motion(ms, v[7] / 3.6, speed / 3.6, false);
                    if following && matches!(dir, Some(Direction::Reverse { .. })) {
                        reversals[i] += 1;
                    }
                }
            }
            let yaw = v[2].to_radians() - std::f32::consts::FRAC_PI_2;
            let angle = yaw + v[3].to_radians();
            let car = pose(yaw, [0.; 3]);
            let (s, c) = angle.sin_cos();
            let view = pose(angle, [s * v[4], -c * v[4], v[5]]);
            let now = start + Duration::from_millis(v[0] as u64);
            for (i, degrees) in FORWARD_DEGREES.into_iter().enumerate() {
                let out = view
                    .transition(
                        &car,
                        Some(Limit {
                            direction: Direction::Forward,
                            radians: degrees.to_radians(),
                            return_scale: 1.,
                        }),
                        &mut swings[i],
                        &mut blends[i],
                        now,
                    )
                    .unwrap_or(view);
                let [x, y, z] = world(out);
                let angle = x.atan2(-y) - yaw;
                let actual = angle.sin().atan2(angle.cos()).to_degrees();
                assert!(actual.abs() <= degrees + 0.0001);
                assert_eq!(z, v[5]);
                assert!((x.hypot(y) - v[4]).abs() < 0.00001);
                if i == 8 {
                    if let Some((ms, heading, raw, simulated)) = last_turn {
                        let dt = (v[0] - ms) * 0.001;
                        let change = yaw - heading;
                        let deg = change.sin().atan2(change.cos()).to_degrees();
                        if dt > 0. && dt <= 0.12 && deg.abs() > 3. * dt && deg.abs() < 90. {
                            turns += 1;
                            if (deg + v[3] - raw) * deg < 0. {
                                recorded_opposite += 1;
                            }
                            if (deg + actual - simulated) * deg < 0. {
                                replay_opposite += 1;
                            }
                        }
                    }
                    last_turn = Some((v[0], yaw, v[3], actual));
                }
                if i == 1 {
                    if let Some((ms, raw, predicted)) = previous
                        && v[0] - ms <= 120.
                    {
                        measured = measured.max((v[3] - raw).abs());
                        simulated = simulated.max((actual - predicted).abs());
                    }
                    previous = Some((v[0], v[3], actual));
                }
            }
            rows += 1;
        }
        assert!(rows > 0);
        println!(
            "Forward to reverse entries: {} longitudinal only, {} with slide detection",
            reversals[0], reversals[1]
        );
        println!(
            "{turns} turning intervals over 3 deg/s. Opposite direction: {recorded_opposite} recorded, {replay_opposite} simulated on level 8."
        );
        println!(
            "{rows} samples, levels 0..=9, peak step (deg), recorded {measured:.3}, simulated level 1 {simulated:.3}"
        );
    }
}
