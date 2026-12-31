//! Single-player A/B test. The pilot has no access to the game, settings,
//! camera or files. It can only supply axes to a live, centred slot-0 pad
//! while an explicitly started script-thread run is renewing its command.
use crate::{
    camera::{Follow, STOCK},
    game::{Car, Handle},
    lock,
    telemetry::{Command, Files, Tick},
};
use pengvin_mod::{Host, LogLevel, input::Pad, overlay::Overlay};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::*},
};
use std::time::{SystemTime, UNIX_EPOCH};

const COUNTDOWN: i32 = 3000;
const FINISH: i32 = 21000;
const FRESH: u64 = 180;
const STILL: f32 = 0.12;

// Absolute *game* time. These are final axis commands, independent of the
// user's steering curve, keyboard repeat, pad polling rate and camera level.
fn profile(time: i32, forward: f32) -> Command {
    let ramp = |a: i32, b: i32| {
        let u = ((time - a) as f32 / (b - a) as f32).clamp(0., 1.);
        u * u * (3. - 2. * u)
    };
    let mut c = Command {
        time,
        ..Default::default()
    };
    match time {
        0..7000 => {
            c.rt = ramp(0, 500) * (0.50 - 0.27 * ramp(1700, 2300)) * (1. - ramp(6000, 6850));
            let sweep =
                -0.37 * ramp(2000, 2600) + 0.74 * ramp(3000, 3800) - 0.37 * ramp(4200, 4800);
            let flick = -0.65 * (ramp(5300, 5410) - ramp(5660, 5770));
            c.steer = sweep + flick;
        }
        7000..9200 => {
            // Release early: keeping LT down at rest selects reverse in GTA.
            if forward > 1.0 {
                c.lt = 0.73 * ramp(7000, 7280) * (1. - ramp(8750, 9100));
            }
            c.steer = ramp(8750, 9200);
        }
        9200..18000 => {
            c.steer = 1. - ramp(17000, 18000);
            c.rt = ramp(9200, 9450) * (1. - ramp(16950, 17300));
        }
        18000..FINISH if forward > 1.0 => {
            c.lt = 0.85 * ramp(18000, 18250);
        }
        _ => {}
    }
    c
}

#[derive(Default)]
struct Pilot {
    last_neutral: Option<u64>,
    armed: Option<(u64, Command)>,
    sent: Option<Command>,
}
impl Pilot {
    fn fresh(&self, now: u64) -> bool {
        self.last_neutral
            .is_some_and(|last| now.saturating_sub(last) < FRESH)
    }
    fn arm(&mut self, now: u64) -> bool {
        if !self.fresh(now) {
            return false;
        }
        self.sent = None;
        self.armed = Some((now, profile(-COUNTDOWN, 0.)));
        true
    }
    fn renew(&mut self, now: u64, c: Command) -> bool {
        if !self.fresh(now)
            || self
                .armed
                .is_none_or(|(t, _)| now.saturating_sub(t) >= FRESH)
        {
            self.armed = None;
            return false;
        }
        self.armed = Some((now, c));
        true
    }
    fn filter(&mut self, raw: Pad, connected: bool, pad: &mut Pad, now: u64) {
        let neutral = connected
            && raw.buttons == 0
            && raw.left_x.hypot(raw.left_y) < 0.18
            && raw.right_x.hypot(raw.right_y) < 0.12
            && raw.left_trigger.abs() < 0.06
            && raw.right_trigger.abs() < 0.06;
        // A missing poll or any user intervention latches the abort. Returning
        // to neutral must never resume a run between two script ticks.
        if !neutral || !self.fresh(now) {
            self.armed = None;
        }
        self.last_neutral = neutral.then_some(now);
        let Some((at, c)) = self.armed else {
            return;
        };
        if now.saturating_sub(at) >= FRESH {
            self.armed = None;
            return;
        }
        pad.left_x = c.steer;
        pad.left_trigger = c.lt;
        pad.right_trigger = c.rt;
        self.sent = Some(c);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Pair {
    vehicle: Handle,
    level: i64,
    return_speed: i64,
    id: u128,
}
struct Run {
    pair: Pair,
    vanilla: bool,
    start: u32,
    last: u32,
    progress: u64,
    started: u64,
    files: Files,
    moving: bool,
}

#[derive(Default)]
struct Session {
    run: Option<Run>,
    second: Option<Pair>,
}

#[derive(Clone, Copy)]
struct Status {
    time: i32,
    level: i64,
}

pub struct Driver {
    pub car: Car,
    pub level: i64,
    pub return_speed: i64,
    pub clock: Option<u32>,
    pub automatic: bool,
    pub clear: bool,
    pub speed: Option<f32>,
    pub forward: Option<f32>,
}

#[derive(Default)]
pub struct Trial {
    pub button: AtomicBool,
    pilot: Mutex<Pilot>,
    session: Mutex<Session>,
    status: Mutex<Option<Status>>,
}
impl Trial {
    pub fn cancel(&self) {
        lock(&self.pilot).armed = None;
    }
    pub fn filter(&self, raw: Pad, connected: bool, pad: &mut Pad, now: u64) {
        lock(&self.pilot).filter(raw, connected, pad, now);
    }
    pub fn overlay(&self, hud: &Overlay) {
        let Some(s) = *lock(&self.status) else {
            return;
        };
        let u = hud.height / 1080.;
        let scale = hud.text_scale(19. / 1080.);
        let leg = if s.level == STOCK {
            "1/2   Vanilla".into()
        } else {
            format!("2/2   Stufe {}", s.level)
        };
        let phase = match s.time {
            ..0 => "Start in",
            0..2000 => "Anfahren",
            2000..5200 => "S-Kurve",
            5200..7000 => "Lenkimpuls",
            7000..9200 => "Abbremsen",
            9200..17000 => "Vollanschlag",
            17000..18000 => "Auslenken",
            _ => "Abbremsen",
        };
        let sec = if s.time < 0 { -s.time } else { FINISH - s.time };
        let label = format!(
            "Kameratest   {leg}     |     {phase}   {} s     |     Eingreifen zum Abbruch",
            (sec + 999) / 1000
        );
        let (w, h) = hud.measure(&label, scale);
        let x = (hud.width - w) * 0.5;
        let y = 34. * u;
        hud.rect(
            x - 16. * u,
            y - 9. * u,
            w + 32. * u,
            h + 18. * u,
            [0.04, 0.04, 0.06, 0.88],
            8. * u,
        );
        hud.text(x, y, &label, scale, [0.95, 0.96, 1., 1.], 0);
    }
    fn stop(&self, h: Host, follow: &Follow, session: &mut Session, reason: Option<&str>) {
        self.cancel();
        *lock(&self.status) = None;
        let Some(run) = session.run.take() else {
            return;
        };
        follow.boundary(false);
        let complete = reason.is_none();
        let saved = follow.trace.end(h, run.files, complete);
        if let Some(reason) = reason {
            h.toast(&format!("Kameratest abgebrochen. {reason}"), 3500);
        } else if saved.is_none() {
            h.toast(
                "Messung unvollständig. Bitte denselben Lauf wiederholen.",
                4000,
            );
        } else if run.vanilla {
            session.second = Some(run.pair);
            h.toast(
                &format!(
                    "Vanilla gespeichert. Zurück zum Start, dann Strg + F8 für Stufe {}.",
                    run.pair.level
                ),
                6000,
            );
        } else {
            session.second = None;
            let status = match saved {
                Some(peak) if peak >= 0.999 => "Donut-Stabilisierung wurde voll aktiv.",
                Some(peak) if peak > 0. => "Donut-Stabilisierung griff teilweise ein.",
                _ => "Kein Eingriff der Donut-Stabilisierung gemessen.",
            };
            h.toast(&format!("Beide Fahrten gespeichert. {status}"), 6000);
        }
    }
    pub fn shutdown(&self, h: Host, follow: &Follow) {
        self.cancel();
        follow.trace.flush_passive(h, crate::ms(), None, true);
        if let Some(run) = lock(&self.session).run.take() {
            follow.trace.end(h, run.files, false);
        }
    }
    pub fn tick(
        &self,
        h: Host,
        follow: &Follow,
        driver: Option<Driver>,
        now: u64,
        frame: u32,
    ) -> bool {
        let press = self.button.swap(false, AcqRel);
        let mut session = lock(&self.session);
        let id = driver.as_ref().map(|d| d.car.id);
        follow.trace.flush_passive(h, now, id, press);
        if session.run.is_none() && !press {
            if let Some(d) = driver
                && follow.trace.enabled()
            {
                let triggered = follow.trace.triggered();
                follow.trace.tick(
                    d.car.id,
                    Tick {
                        wall: now,
                        frame,
                        clock: d.clock.unwrap_or(now as u32),
                        return_speed: d.return_speed,
                        level: d.level,
                        speed: d.speed.unwrap_or(f32::NAN),
                        forward: d.forward.unwrap_or(f32::NAN),
                        view: if triggered {
                            d.car.diagnostic_view()
                        } else {
                            None
                        },
                        ..Default::default()
                    },
                );
            }
            return false;
        }
        if press && session.run.is_some() {
            self.stop(h, follow, &mut session, Some("Du steuerst wieder."));
            return false;
        }
        let mut refuse = |msg: &str| {
            if session.run.is_some() {
                self.stop(h, follow, &mut session, Some(msg));
            } else {
                h.toast(msg, 3800);
            }
            false
        };
        let Some(d) = driver else {
            return refuse("Im Spiel am Steuer eines Autos starten.");
        };
        if !d.clear
            || d.car.phone
            || d.car.motorcycle
            || !d.car.steering_available()
            || d.car.scripted_drive()
            || d.car.inside()
            || d.car.engine_running() != Some(true)
        {
            return refuse("Motor an, Menüs schließen und alle Bedienelemente loslassen.");
        }
        if !d.automatic {
            return refuse("Für beide Fahrten Automatik wählen (F6).");
        }
        if d.level >= STOCK {
            return refuse("Forward swing für Lauf 2 auf 0 bis 9 stellen.");
        }
        let (Some(speed), Some(forward), Some(clock)) = (d.speed, d.forward, d.clock) else {
            return refuse("Außenkamera und freie Fahrt erforderlich.");
        };
        if !follow.available() || speed > 40. {
            return refuse("Kamera oder Geschwindigkeit außerhalb des Testbereichs.");
        }
        let mut t = Tick {
            wall: now,
            clock,
            frame,
            speed,
            forward,
            view: d.car.diagnostic_view(),
            ..Default::default()
        };
        if session.run.is_none() {
            if speed > STILL {
                h.toast("Kameratest nur im Stand starten.", 3000);
                return false;
            }
            if !lock(&self.pilot).fresh(now) {
                h.toast(
                    "Controller verbinden und beide Sticks und Trigger loslassen.",
                    3500,
                );
                return false;
            }
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let pair = Pair {
                vehicle: d.car.id,
                level: d.level,
                return_speed: d.return_speed,
                id: session.second.map_or(stamp, |p| p.id),
            };
            if session.second.is_some_and(|first| first != pair) {
                session.second = None;
                h.toast(
                    "Wagen oder Einstellung geändert. Erneut drücken für einen neuen Vergleich.",
                    4500,
                );
                return false;
            }
            let vanilla = session.second.is_none();
            let tag = if vanilla {
                "1-vanilla".into()
            } else {
                format!("2-level-{}", pair.level)
            };
            let name = if vanilla {
                format!("airport-{}-{tag}", pair.id)
            } else {
                format!("airport-{}-{tag}-{stamp}", pair.id)
            };
            let files = match Files::open(h.data_dir(), name) {
                Ok(files) => files,
                Err(e) => {
                    h.log(LogLevel::Warn, &format!("GTH airport trial: {e}"));
                    h.toast("Keine Messdatei verfügbar. Kein Start.", 3500);
                    return false;
                }
            };
            follow.boundary(vanilla);
            follow.trace.start();
            session.run = Some(Run {
                pair,
                vanilla,
                start: clock,
                last: clock,
                progress: now,
                started: now,
                files,
                moving: false,
            });
            lock(&self.pilot).arm(now);
        }
        let run = session.run.as_mut().unwrap();
        let delta = clock.wrapping_sub(run.last);
        let age = clock.wrapping_sub(run.start);
        if delta > 250
            || age >= (COUNTDOWN + FINISH + 300) as u32
            || now.saturating_sub(run.progress) > 300
            || now.saturating_sub(run.started) > 32_000
            || run.pair.vehicle != d.car.id
            || run.pair.level != d.level
            || run.pair.return_speed != d.return_speed
        {
            self.stop(
                h,
                follow,
                &mut session,
                Some("Fahrt oder Zeitmessung unterbrochen."),
            );
            return false;
        }
        if delta > 0 {
            run.progress = now;
            run.last = clock;
        }
        let elapsed = age as i32 - COUNTDOWN;
        run.moving |= speed > 1.;
        // The mod may have yielded the camera while parked after a free look.
        // Verify acquisition once moving without changing its normal behavior.
        let check_after = if run.vanilla { -500 } else { 2200 };
        let problem = if elapsed < 0 && speed > STILL {
            Some("Beim Countdown stehen bleiben.")
        } else if elapsed >= check_after && (run.vanilla || speed > 1.) && !follow.trace.recent(now)
        {
            Some("Keine Kamerabilder erfasst.")
        } else if elapsed >= 2500 && !run.moving {
            Some("Fahrzeug ist nicht angefahren.")
        } else {
            None
        };
        let vanilla = run.vanilla;
        let level = if vanilla { STOCK } else { run.pair.level };
        let mut pilot = lock(&self.pilot);
        let ok = pilot.renew(now, profile(elapsed, forward));
        t.sent = pilot.sent;
        drop(pilot);
        if !ok || problem.is_some() || elapsed >= FINISH {
            self.stop(
                h,
                follow,
                &mut session,
                if !ok {
                    Some("Du steuerst wieder.")
                } else {
                    problem
                },
            );
            return false;
        }
        t.elapsed = elapsed;
        t.level = level;
        t.return_speed = if vanilla { 0 } else { d.return_speed };
        follow.trace.tick(d.car.id, t);
        *lock(&self.status) = Some(Status {
            time: elapsed,
            level,
        });
        vanilla
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pengvin_mod::input::PAD_B;

    #[test]
    fn bounded_steering_both_directions_and_never_brake_into_reverse() {
        for t in -COUNTDOWN..FINISH + 500 {
            let c = profile(t, 12.);
            assert!((-1.0..=1.0).contains(&c.steer));
            assert!((0.0..=1.0).contains(&c.lt) && (0.0..=1.0).contains(&c.rt));
            assert_eq!(c.lt * c.rt, 0.);
            let stopped = profile(t, 0.2);
            assert_eq!(stopped.lt, 0.);
            assert_eq!(profile(t, -3.).lt, 0.);
            assert_eq!(stopped.steer, c.steer);
            assert_eq!(stopped.rt, c.rt);
            if !(0..FINISH).contains(&t) {
                assert_eq!(
                    c,
                    Command {
                        time: t,
                        ..Default::default()
                    }
                );
            }
        }
        assert!(profile(3000, 0.).steer < 0. && profile(4000, 0.).steer > 0.);
        assert_eq!(profile(9500, 0.).steer, 1.);
        assert_eq!(profile(9500, 0.).rt, 1.);
        assert_eq!(profile(17000, 0.).steer, 1.);
    }

    fn poll(p: &mut Pilot, raw: Pad, connected: bool, now: u64) -> Pad {
        let mut output = raw;
        p.filter(raw, connected, &mut output, now);
        output
    }
    fn running() -> Pilot {
        let mut p = Pilot::default();
        assert!(!p.arm(0));
        let tiny = Pad {
            left_x: 0.03,
            ..Default::default()
        };
        assert_eq!(poll(&mut p, tiny, true, 5), tiny);
        assert!(p.arm(6));
        assert!(p.renew(10, profile(12_000, 15.)));
        let sent = poll(&mut p, tiny, true, 16);
        assert_eq!((sent.left_x, sent.right_trigger), (1., 1.));
        p
    }
    #[test]
    fn manual_override_latches_and_preserves_input() {
        for raw in [
            Pad {
                buttons: PAD_B,
                ..Default::default()
            },
            Pad {
                left_trigger: 0.1,
                ..Default::default()
            },
            Pad {
                right_trigger: 0.5,
                ..Default::default()
            },
            Pad {
                left_x: -0.2,
                ..Default::default()
            },
            Pad {
                left_y: 0.2,
                ..Default::default()
            },
            Pad {
                right_x: 0.2,
                ..Default::default()
            },
            Pad {
                right_y: 0.2,
                ..Default::default()
            },
        ] {
            let mut p = running();
            assert_eq!(poll(&mut p, raw, true, 18), raw);
            assert_eq!(poll(&mut p, Pad::default(), true, 19), Pad::default());
            assert!(!p.renew(20, profile(12_100, 5.)));
        }
    }
    #[test]
    fn disconnect_and_stalls_are_terminal_until_rearmed() {
        let neutral = Pad::default();
        let mut p = running();
        assert_eq!(poll(&mut p, neutral, false, 18), neutral);
        assert_eq!(poll(&mut p, neutral, true, 19), neutral);
        assert!(!p.renew(22, profile(12_100, 1.)));
        let mut p = running();
        assert_eq!(poll(&mut p, neutral, true, FRESH + 10), neutral);
        assert!(!p.renew(FRESH + 11, profile(12_200, 1.)));
        let mut p = running();
        assert!(p.renew(100, profile(12_100, 5.)));
        assert_eq!(poll(&mut p, neutral, true, FRESH + 16), neutral);
        assert!(!p.renew(FRESH + 17, profile(12_300, 5.)));
    }
}
