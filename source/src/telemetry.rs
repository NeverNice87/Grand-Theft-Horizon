//! Measurements for 1.0.1. The camera callback only copies numeric data into
//! an already allocated buffer. File creation and CSV formatting run on the
//! script thread after we have relinquished control.
use crate::{game::Handle, lock};
use pengvin_mod::{Host, LogLevel};
use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering::*},
};

const PASSIVE: &str = concat!("donut-", env!("CARGO_PKG_VERSION"));
const PRE_MS: u64 = 1600;
const TAIL_MS: u64 = 9000;
const MAX_FRAMES: usize = 12000;
const MAX_TICKS: usize = 9000;

#[derive(Clone, Copy, Default)]
pub struct Frame {
    pub us: u64,
    pub yaw: f32,
    pub native: f32,
    pub output: f32,
    pub radius: f32,
    pub height: f32,
    pub aim: f32,
    pub pitch: f32,
    pub roll: f32,
    pub cap: f32,
    pub sweep: f32,
    pub rate: f32,
    pub hold: f32,
    pub fading: bool,
    pub written: bool,
    pub vanilla: bool,
}

#[derive(Clone, Copy, Default)]
pub struct Tick {
    pub wall: u64,
    pub clock: u32,
    pub frame: u32,
    pub elapsed: i32,
    pub level: i64,
    pub return_speed: i64,
    pub speed: f32,
    pub forward: f32,
    pub sent: Option<Command>,
    pub view: Option<View>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Command {
    pub time: i32,
    pub steer: f32,
    pub rt: f32,
    pub lt: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct View {
    pub yaw: f32,
    pub angle: f32,
    pub radius: f32,
    pub height: f32,
    pub fov: f32,
}

#[derive(Default)]
struct Buffer {
    explicit: bool,
    triggered: Option<u64>,
    car: Option<Handle>,
    tick: Tick,
    rows: VecDeque<(Frame, Tick)>,
    ticks: Vec<Tick>,
    truncated: bool,
}
impl Buffer {
    fn new() -> Self {
        Self {
            rows: VecDeque::with_capacity(MAX_FRAMES),
            ticks: Vec::with_capacity(MAX_TICKS),
            ..Default::default()
        }
    }
    fn clear(&mut self, explicit: bool) {
        self.rows.clear();
        self.ticks.clear();
        self.triggered = None;
        self.car = None;
        self.tick = Tick::default();
        self.explicit = explicit;
        self.truncated = false;
    }

    fn push(&mut self, f: Frame) {
        if self.car.is_none() {
            return;
        }
        if !self.explicit && self.triggered.is_none() {
            if f.vanilla || self.tick.level >= 10 || f.cap.is_nan() || f.fading {
                self.rows.clear();
                return;
            }
            if self.rows.back().is_some_and(|(prev, last)| {
                f.us.saturating_sub(prev.us) > 250_000 || last.level != self.tick.level
            }) {
                self.rows.clear();
            }
            while self
                .rows
                .front()
                .is_some_and(|(start, _)| f.us.saturating_sub(start.us) > PRE_MS * 1000)
            {
                self.rows.pop_front();
            }
            // Independent of the solver, its native-angle gate and its rate
            // threshold. The shortest arc crosses 135° even over +/-180°.
            if let Some((start, _)) = self.rows.front() {
                let arc = (f.yaw - start.yaw + 180.).rem_euclid(360.) - 180.;
                if arc.abs() >= 135. && f.us.saturating_sub(start.us) >= 300_000 {
                    self.triggered = Some(f.us / 1000);
                }
            }
        }
        if self.rows.len() < MAX_FRAMES {
            self.rows.push_back((f, self.tick));
        } else {
            self.truncated = true;
        }
    }

    fn tick(&mut self, id: Handle, t: Tick) {
        if self.car != Some(id) && self.triggered.is_none() && !self.explicit {
            self.rows.clear();
        }
        self.car = Some(id);
        self.tick = t;
        if self.explicit || self.triggered.is_some() {
            if self.ticks.len() < MAX_TICKS {
                self.ticks.push(t);
            } else {
                self.truncated = true;
            }
        }
    }

    fn write(&self, files: &mut Files, complete: bool) -> io::Result<()> {
        let c = &mut files.camera;
        let s = &mut files.drive;
        writeln!(
            c,
            "wall_us,frame,game_ms,run_ms,level,kmh,forward_kmh,car_yaw_deg,native_deg,output_deg,radius_m,height_m,aim_deg,pitch_deg,roll_deg,limit_deg,spin_sweep_deg,spin_dps,hold,fade,written,vanilla,return_speed,complete"
        )?;
        for (f, t) in &self.rows {
            writeln!(
                c,
                "{},{},{},{},{},{:.4},{:.4},{:.6},{:.6},{:.6},{:.5},{:.5},{:.5},{:.5},{:.5},{:.2},{:.4},{:.4},{:.5},{},{},{},{},{}",
                f.us,
                t.frame,
                t.clock,
                t.elapsed,
                t.level,
                t.speed * 3.6,
                t.forward * 3.6,
                f.yaw,
                f.native,
                f.output,
                f.radius,
                f.height,
                f.aim,
                f.pitch,
                f.roll,
                f.cap,
                f.sweep,
                f.rate,
                f.hold,
                u8::from(f.fading),
                u8::from(f.written),
                u8::from(f.vanilla),
                t.return_speed,
                u8::from(complete)
            )?;
        }
        writeln!(
            s,
            "wall_ms,frame,game_ms,run_ms,level,kmh,forward_kmh,pad_ms,steer,rt,lt,car_yaw_deg,game_angle_deg,radius_m,height_m,fov_deg,return_speed,complete"
        )?;
        for t in &self.ticks {
            write!(
                s,
                "{},{},{},{},{},{:.4},{:.4},",
                t.wall,
                t.frame,
                t.clock,
                t.elapsed,
                t.level,
                t.speed * 3.6,
                t.forward * 3.6
            )?;
            if let Some(a) = t.sent {
                write!(s, "{},{:.5},{:.5},{:.5},", a.time, a.steer, a.rt, a.lt)?;
            } else {
                write!(s, ",,,,")?;
            }
            if let Some(v) = t.view {
                write!(
                    s,
                    "{:.6},{:.6},{:.5},{:.5},{:.4}",
                    v.yaw, v.angle, v.radius, v.height, v.fov
                )?;
            } else {
                write!(s, ",,,,")?;
            }
            writeln!(s, ",{},{}", t.return_speed, u8::from(complete))?;
        }
        c.flush()?;
        s.flush()
    }
}

// Reserve a unique output pair before the countdown. Never overwrite another run.
pub struct Files {
    name: String,
    camera: BufWriter<File>,
    drive: BufWriter<File>,
}
impl Files {
    pub fn open(dir: &str, name: String) -> io::Result<Self> {
        if dir.is_empty() {
            return Err(io::ErrorKind::NotFound.into());
        }
        let open = |tag: &str| {
            let path = Path::new(dir).join(format!("{name}-{tag}.csv"));
            OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(path)
                .map(BufWriter::new)
        };
        Ok(Self {
            camera: open("camera")?,
            drive: open("drive")?,
            name,
        })
    }
}

pub struct Recorder {
    enabled: AtomicBool,
    passive: AtomicBool,
    buffer: Mutex<Buffer>,
}
impl Recorder {
    pub fn new(dir: &str) -> Self {
        let passive = !dir.is_empty()
            && !Path::new(dir)
                .join(format!("{PASSIVE}-camera.csv"))
                .exists();
        Self {
            enabled: passive.into(),
            passive: passive.into(),
            buffer: Mutex::new(Buffer::new()),
        }
    }
    pub fn enabled(&self) -> bool {
        self.enabled.load(Relaxed)
    }
    pub fn frame(&self, f: Frame) {
        if let Ok(mut b) = self.buffer.try_lock()
            && self.enabled()
        {
            b.push(f);
        }
    }
    pub fn start(&self) {
        lock(&self.buffer).clear(true);
        self.enabled.store(true, Release);
    }
    pub fn tick(&self, id: Handle, t: Tick) {
        lock(&self.buffer).tick(id, t);
    }
    pub fn triggered(&self) -> bool {
        self.passive.load(Relaxed) && lock(&self.buffer).triggered.is_some()
    }
    pub fn recent(&self, now: u64) -> bool {
        let b = lock(&self.buffer);
        b.rows
            .back()
            .is_some_and(|(f, _)| now.saturating_sub(f.us / 1000) < 500)
    }
    // A complete explicit comparison needs captures in the sustained turn,
    // even if the steady-spin logic did not engage at all.
    pub fn end(&self, h: Host, mut files: Files, complete: bool) -> Option<f32> {
        self.enabled.store(false, Release);
        let mut b = lock(&self.buffer);
        let mut turn_samples = 0;
        let mut peak = 0_f32;
        for (f, t) in &b.rows {
            if !b.explicit || (9500..17000).contains(&t.elapsed) {
                peak = peak.max(f.hold);
                turn_samples += 1;
            }
        }
        let complete = complete && !b.truncated && (!b.explicit || turn_samples >= 20);
        let result = b.write(&mut files, complete);
        let good = result.is_ok() && complete && !b.rows.is_empty();
        let info = format!(
            "GTH {}: {} ticks, {} frames, {} writes, max hold {:.3}, complete={}, truncated={}, save={:?}",
            files.name,
            b.ticks.len(),
            b.rows.len(),
            b.rows.iter().filter(|(r, _)| r.written).count(),
            peak,
            complete,
            b.truncated,
            result
        );
        b.clear(false);
        drop(b);
        self.enabled.store(self.passive.load(Relaxed), Release);
        h.log(if good { LogLevel::Info } else { LogLevel::Warn }, &info);
        good.then_some(peak)
    }
    pub fn flush_passive(&self, h: Host, now: u64, car: Option<Handle>, force: bool) {
        if !self.passive.load(Relaxed) {
            return;
        }
        {
            let b = lock(&self.buffer);
            let Some(start) = b.triggered else {
                return;
            };
            if !force && car == b.car && now.saturating_sub(start) < TAIL_MS {
                return;
            }
        }
        self.passive.store(false, Release);
        match Files::open(h.data_dir(), PASSIVE.into()) {
            Ok(files) => {
                self.end(h, files, true);
            }
            Err(e) => {
                self.enabled.store(false, Release);
                h.log(LogLevel::Warn, &format!("GTH donut log: {e}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circle(i: u64, rate: f32) -> Frame {
        Frame {
            us: i * 25_000,
            yaw: (170. + rate * (i as f32) * 0.025 + 180.).rem_euclid(360.) - 180.,
            cap: 46.,
            native: -42.,
            hold: 0.,
            ..Default::default()
        }
    }

    #[test]
    fn passive_detects_signed_rotation_without_any_hold_or_native_gate() {
        for side in [-1., 1.] {
            let mut b = Buffer::new();
            b.tick(
                [1, 2],
                Tick {
                    level: 6,
                    ..Default::default()
                },
            );
            for i in 0..400 {
                b.push(circle(i, side * 100.));
            }
            assert!(matches!(b.triggered, Some(1325..=1375)));
            assert_eq!(b.rows.len(), 400);
            assert!(b.rows.iter().all(|(f, _)| f.hold == 0.));
        }
    }
    #[test]
    fn no_passive_trigger_on_bends_camera_handoffs_or_cuts() {
        let mut b = Buffer::new();
        b.tick([1, 2], Tick::default());
        for i in 0..1000 {
            b.push(circle(i, 65.));
        }
        assert!(b.triggered.is_none());
        assert!(b.rows.len() <= 65);
        for i in 1100..1180 {
            b.push(Frame {
                fading: true,
                ..circle(i, 180.)
            });
        }
        assert!(b.rows.is_empty());
        for i in 1200..1240 {
            b.push(circle(i, 100.));
        }
        b.tick([1, 3], Tick::default());
        for i in 1240..1280 {
            b.push(circle(i, 100.));
        }
        assert!(b.triggered.is_none());
        b.clear(true);
        b.tick([1, 2], Tick::default());
        for i in 0..MAX_FRAMES + 5 {
            b.push(circle(i as u64, 140.));
        }
        assert!(b.triggered.is_none());
        assert_eq!(b.rows.len(), MAX_FRAMES);
        assert!(b.truncated);
    }
}
