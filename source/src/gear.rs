//! Gear limits and over-rev protection.
//! Changes 2026-12-26: select only the
//! verified driver's transmission, isolate braking from reverse and open the clutch at rest.
use crate::{
    controls::{MAX_AGE, PedalRoute},
    game::Handle,
    lock, ms,
    selector::{Input, Pedals, Position, Selector, stopped},
};
use pengvin_mod::{Host, hooks::Regs, title::plausible};
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering::*},
};

const UPDATE: usize = 0x5199c60;
const ENTRY: [u8; 8] = [0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54];
// Read-only vehicle accessors for build 1.0.2.1.
const OBJECT: usize = 0xd35050;
// Start of the title's plate setup. No wildcards: the hosts' syntax for them
// is not documented. Later bytes confirm the match.
const PLATE_SETUP: &str = "41 57 41 56 41 54 56 57 55 53 48 81 EC A0 00 00 00 C5 F8 29 BC 24 90 00 00 00 C5 F8 29 B4 24 80 00 00 00 31 C0 48 85 D2 0F 84";
// Printable ASCII only, which is all the phone font can draw.
fn plate_text(raw: [u8; 8]) -> Option<String> {
    let text: String = raw
        .iter()
        .take_while(|b| **b != 0)
        .filter(|b| (b' '..=b'~').contains(*b))
        .map(|b| char::from(*b))
        .collect();
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}
const TRANS: usize = 0x5056860;
// Short driver inputs.
const CONTROL: usize = 0x4ec2d10;
const PEDAL_WRITE: usize = 0x5299a50;
const COMPONENT: [u8; 16] = [
    0x89, 0xc8, 0x25, 0, 0, 0x3e, 0, 0x3d, 0, 0, 4, 0, 0x75, 0x3a, 0x81, 0xe1,
];
const DRIVE_STATE: usize = 0x50;
const DRIVE_NONE: i32 = 3;
const ACCESSORS: [(usize, [u8; 16]); 4] = [
    (
        OBJECT,
        [
            0x56, 0x48, 0x83, 0xec, 0x20, 0xe8, 0x76, 0x22, 0x70, 0xff, 0x48, 0x85, 0xc0, 0x74,
            0x1e, 0x48,
        ],
    ),
    (TRANS, COMPONENT),
    (CONTROL, COMPONENT),
    (
        PEDAL_WRITE,
        [
            0x48, 0x83, 0xec, 0x38, 0x8b, 0x44, 0x24, 0x60, 0x4d, 0x8b, 0x10, 0x4c, 0x8d, 0x44,
            0x24, 0x30,
        ],
    ),
];

#[derive(Default, Debug, Clone, Copy)]
pub struct Reading {
    pub seen: Option<u64>,
    pub gear: i32,
    pub top: i32,
    pub rpm: u32,
    pub rev: f32,
    pub redline: u32,
    pub can_shift: bool,
    pub refused_until: u64,
}
impl Reading {
    pub fn fresh(&self, now: u64) -> bool {
        self.seen.is_some_and(|t| now.saturating_sub(t) < MAX_AGE)
    }
}
#[derive(Default)]
struct Current {
    target: usize,
    entity: u32,
    checked: u64,
    manual: bool,
    bike_reverse: bool,
    starting: bool,
    held: Option<i32>,
    pending: i32,
    view: Reading,
    layout: Option<BoxState>,
    selector: Selector,
}
#[derive(Clone, Copy)]
pub struct Target {
    pub body: usize,
    gb: usize,
    pub entity: u32,
}
pub struct Transmission {
    host: Host,
    installed: AtomicBool,
    target: AtomicUsize,
    current: Mutex<Current>,
    opened: AtomicUsize,
    saved: Mutex<Option<(usize, i32)>>,
    failed: AtomicBool,
}

#[derive(Clone, Copy, Debug)]
struct BoxState {
    engaged: i32,
    count: i32,
    high: i32,
    low: i32,
    reverse: i32,
    first: i32,
    cvt: bool,
}
impl BoxState {
    // Both the parked snapshot and the live update use exactly the same
    // validated layout. Only the live update ever writes gearbox limits.
    fn read(host: Host, gb: usize) -> Option<Self> {
        let mem = host.memory();
        // SAFETY: the receiver is from the driver's checked transmission.
        // These guarded scalar reads stay inside its 0xf6-byte extent.
        let b = unsafe {
            let p = |off: usize| mem.read_val::<i32>(gb + off);
            Self {
                engaged: p(0xc4)?,
                count: p(0xd4)?,
                high: p(0xd8)?,
                low: p(0xdc)?,
                reverse: p(0xe4)?,
                first: p(0xe8)?,
                cvt: mem.read_val::<u8>(gb + 0xf5)? != 0,
            }
        };
        b.valid().then_some(b)
    }
    fn valid(self) -> bool {
        (1..=16).contains(&self.count)
            && (0..self.count).contains(&self.first)
            && (-1..self.first).contains(&self.reverse)
            && (0..self.count).contains(&self.engaged)
            && (0..self.count).contains(&self.high)
            && (0..=self.high).contains(&self.low)
    }
    fn display(self) -> i32 {
        if self.engaged < self.first {
            0
        } else {
            self.engaged - self.first + 1
        }
    }
    fn allowed(self) -> bool {
        if !self.valid() || self.cvt || self.high <= self.low {
            return false;
        }
        // A genuine single-speed can still select R and 1. Do not treat
        // a multi-speed box temporarily capped at first as a single-speed.
        self.high > self.first
            || (self.count == self.first + 1 && self.high == self.first && self.can_reverse())
    }
    fn request(
        self,
        held: Option<i32>,
        delta: i32,
        share: Option<f32>,
        ratios: &[f32],
    ) -> (i32, bool) {
        let first = self.first.max(self.low);
        let gear = held.unwrap_or(self.engaged).clamp(first, self.high);
        let proposed = (gear + delta.clamp(-16, 16)).clamp(first, self.high);
        if proposed < gear && proposed < self.engaged {
            let from = ratios
                .get(self.engaged as usize)
                .copied()
                .unwrap_or_default();
            let to = ratios.get(proposed as usize).copied().unwrap_or_default();
            // Refuse the downshift on invalid measurements, too.
            if !(from > 0.0
                && to > 0.0
                && from.is_finite()
                && to.is_finite()
                && share.is_some_and(|r| r >= 0.0 && r * to / from <= 1.05))
            {
                return (gear, true);
            }
        }
        (proposed, false)
    }
    fn can_reverse(self) -> bool {
        self.reverse >= self.low && self.reverse < self.first
    }
    fn lacks_reverse(self) -> bool {
        self.reverse == -1 && self.low <= self.first
    }
    fn limits(self, gear: i32, pos: Position) -> [i32; 2] {
        let selected = if pos == Position::Reverse && self.can_reverse() {
            self.reverse
        } else {
            gear.clamp(self.first.max(self.low), self.high)
        };
        [selected, selected]
    }
}
type Restore = (usize, [i32; 2], bool);
thread_local! { static STACK:RefCell<Vec<Option<Restore>>>=const{RefCell::new(Vec::new())}; }

impl Transmission {
    pub fn new(host: Host) -> Self {
        Self {
            host,
            installed: false.into(),
            target: 0.into(),
            current: Mutex::default(),
            opened: 0.into(),
            saved: Mutex::default(),
            failed: false.into(),
        }
    }
    pub fn register(&self) -> bool {
        let base = self.host.title_base();
        let mem = self.host.memory();
        if base == 0
            || !ACCESSORS.iter().all(|(rva, expected)| {
                let mut got = [0; 16];
                mem.read(base + rva, &mut got) && got == *expected
            })
        {
            return false;
        }
        // SAFETY: init on the validated build. The host checks the original
        // prologue and owns both callbacks for the pinned mod lifetime.
        let ok = unsafe {
            self.host.hooks().stage_entry(
                base + UPDATE,
                &ENTRY,
                Some(before),
                Some(after),
                std::ptr::from_ref(self) as usize,
                None,
            )
        };
        self.installed.store(ok, Release);
        ok
    }
    pub fn ready(&self) -> bool {
        self.installed.load(Acquire) && !self.failed.load(Acquire)
    }
    pub fn identify(&self, veh: Handle) -> Option<Target> {
        if !self.ready() || !self.host.natives().on_script_thread() {
            return None;
        }
        let base = self.host.title_base();
        // SAFETY: read-only object/component queries of build 1.0.2.1. Both
        // entries matched before registration. Only called synchronously on
        // the script tick with a vehicle just verified by the driver-seat query.
        unsafe {
            let mem = self.host.memory();
            let fault = |code: u32| {
                self.failed.store(true, Release);
                self.host.log(
                    pengvin_mod::LogLevel::Warn,
                    &format!(
                        "Grand Theft Horizon: Transmission query failed ({code}). Automatic mode remains active."
                    ),
                );
            };
            #[repr(align(16))]
            struct Aligned(Handle);
            let aligned = Aligned(veh);
            let v = plausible(
                mem.call_win64(base + OBJECT, &[aligned.0.as_ptr() as u64])
                    .map_err(fault)
                    .ok()?,
            )?;
            let id = self.host.memory().read_val::<u32>(v + 0x9c)?;
            if id & 0x3e0000 != 0x40000 || id & 0x1ffff == 0x1ffff {
                return None;
            }
            let t = plausible(
                mem.call_win64(base + TRANS, &[u64::from(id)])
                    .map_err(fault)
                    .ok()?,
            )?;
            (t & 7 == 0 && self.host.memory().is_readable(t + 0x10, 0xf6)).then_some(Target {
                body: v,
                gb: t + 0x10,
                entity: id,
            })
        }
    }
    // The game has no native for plate text. Its plate setup calls a lookup
    // from entity id to render object, which holds the 8 plate characters.
    // Validate the lookup before reading the plate.
    pub fn plate_lookup(&self) -> Option<usize> {
        let base = self.host.title_base();
        let mem = self.host.memory();
        let end = base + self.host.title_image_size() as usize;
        let mut from = base;
        while let Some(setup) = mem.find_pattern(from, end - from, PLATE_SETUP) {
            let call = setup + 0x8d;
            // SAFETY: plain bytes read from the matched title code.
            unsafe {
                // A later instruction of the same setup, then the lookup call.
                if mem.read_val::<[u8; 4]>(setup + 0x4b) == Some([0x48, 0x89, 0xcb, 0xe8])
                    && mem.read_val::<u8>(call) == Some(0xe8)
                {
                    let offset = mem.read_val::<i32>(call + 1)?;
                    return Some((call + 5).wrapping_add_signed(offset as isize));
                }
            }
            from = setup + 1;
        }
        None
    }
    pub fn plate(&self, veh: Handle, lookup: usize) -> Option<String> {
        if !self.ready() || !self.host.natives().on_script_thread() {
            return None;
        }
        let base = self.host.title_base();
        let mem = self.host.memory();
        #[repr(align(16))]
        struct Aligned(Handle);
        let aligned = Aligned(veh);
        // SAFETY: read-only queries on the script tick for the vehicle just
        // verified by the driver-seat query. Faults are caught by the host.
        unsafe {
            let v = plausible(
                mem.call_win64(base + OBJECT, &[aligned.0.as_ptr() as u64])
                    .ok()?,
            )?;
            let id = mem.read_val::<u32>(v + 0x9c)?;
            let record = plausible(mem.call_win64(lookup, &[u64::from(id)]).ok()?)?;
            let owner = mem.read_val::<u64>(record + 8)?;
            if owner & !0xf != v as u64 & !0xf {
                return None;
            }
            plate_text(mem.read_val::<[u8; 8]>(record + 0x508)?)
        }
    }
    // Called exclusively from the driver's script tick. Never cache the controller.
    fn apply_pedals(
        &self,
        target: Target,
        Pedals { gas, brake }: Pedals,
        brake_only: bool,
    ) -> bool {
        if !self.host.natives().on_script_thread()
            || !self.ready()
            || !(-1.0..=1.0).contains(&gas)
            || !(0.0..=1.0).contains(&brake)
        {
            return false;
        }
        let base = self.host.title_base();
        let mem = self.host.memory();
        // SAFETY: build and both entry signatures checked during registration.
        // Control is queried from the same entity as the transmission on this
        // frame. The two floats are copied synchronously, with a 55 ms expiry.
        unsafe {
            let Ok(addr) = mem.call_win64(base + CONTROL, &[u64::from(target.entity)]) else {
                return false;
            };
            let Some(control) = plausible(addr).filter(|p| p & 7 == 0 && mem.is_readable(*p, 8))
            else {
                return false;
            };
            let channels = [(0xEA0151DC00000000, gas), (0x0E83633C00000000, brake)];
            for &(channel, value) in &channels[usize::from(brake_only)..] {
                let pair = [value, 0.0f32];
                if mem
                    .call_win64(
                        base + PEDAL_WRITE,
                        &[control as u64, channel, pair.as_ptr() as u64, 1, 55],
                    )
                    .is_err()
                {
                    return false;
                }
            }
        }
        true
    }
    // Bind before input is filtered, so a new seat never inherits the last
    // vehicle's controls. A parked engine can go silent for many frames.
    pub fn prepare(&self, target: Option<Target>, now: u64, speed: Option<f32>) -> Option<Reading> {
        let t = target.map_or(0, |t| t.gb);
        let entity = target.map_or(0, |t| t.entity);
        let mut c = lock(&self.current);
        if c.target != t || c.entity != entity || now.saturating_sub(c.checked) >= MAX_AGE {
            *c = Current {
                target: t,
                entity,
                ..Default::default()
            };
            self.target.store(t, Release);
        }
        c.checked = now;
        if t == 0 {
            return None;
        }
        if !c.view.fresh(now)
            && stopped(speed)
            && let Some(b) = BoxState::read(self.host, t)
        {
            c.layout = Some(b);
            c.view = Reading {
                seen: Some(now),
                gear: b.display(),
                top: b.count - b.first,
                can_shift: b.allowed(),
                ..Default::default()
            };
        }
        c.view.fresh(now).then_some(c.view)
    }
    pub fn sync(
        &self,
        target: Option<Target>,
        now: u64,
        manual: bool,
        input: Input,
    ) -> (Reading, PedalRoute, bool) {
        let t = target.map_or(0, |t| t.gb);
        let mut c = lock(&self.current);
        let active = manual && t != 0 && c.view.fresh(now) && c.view.can_shift;
        if !active || !c.manual {
            c.pending = 0;
            c.held = None;
            c.selector = Selector::default();
            // Keep an already reversing car controllable on a D -> M change.
            if active && c.view.gear == 0 && input.speed.is_some_and(|v| v > 0.22) {
                c.selector.position = Position::Reverse;
            }
        }
        c.manual = active;
        c.starting = false;
        c.bike_reverse = false;
        let mut pedals = None;
        let mut route = PedalRoute::Normal;
        if active && let Some(b) = c.layout {
            let gear = c
                .held
                .unwrap_or(b.engaged)
                .clamp(b.first.max(b.low), b.high);
            let virtual_r = input.motorcycle && b.lacks_reverse();
            let cmd = c
                .selector
                .step(gear - b.first + 1, b.can_reverse() || virtual_r, input);
            let reverse = c.selector.position == Position::Reverse;
            c.bike_reverse = reverse && virtual_r;
            c.starting = reverse && input.engine_off;
            if cmd.first {
                // At a complete stop there is no wheel-speed over-rev risk.
                // Discard any queued step instead of applying it to first.
                c.held = Some(b.first.max(b.low));
                c.pending = 0;
                c.view.refused_until = 0;
            } else if stopped(input.speed) {
                // Parked shifts must also work before the first engine tick.
                // Downshifts at rest have already resolved to first or R.
                c.held = Some((gear + cmd.shift.max(0)).min(b.high));
                c.pending = 0;
            } else {
                c.held = Some(gear);
                c.pending = (c.pending + cmd.shift).clamp(-8, 8);
            }
            if stopped(input.speed) {
                c.view.gear = if reverse {
                    0
                } else {
                    c.held.unwrap_or(gear) - b.first + 1
                };
            }
            pedals = cmd.pedals;
            if c.starting || c.bike_reverse {
                // Let the game start the engine or walk the bike. Neither
                // action takes a signed throttle override. LT still brakes.
                route = if c.starting {
                    PedalRoute::Ignition
                } else {
                    PedalRoute::BikeReverse
                };
                pedals = pedals.filter(|p| p.brake > 0.);
            } else if cmd.burnout {
                route = PedalRoute::Burnout;
            }
        } else if let Some(b) = c.layout {
            c.view.gear = b.display();
        }
        let reverse_lamps = active && !input.motorcycle && c.layout.is_some_and(BoxState::can_reverse)
            && c.selector.position == Position::Reverse;
        let view = c.view;
        drop(c);
        if let (Some(t), Some(values)) = (target, pedals) {
            let brake_only = matches!(route, PedalRoute::Ignition | PedalRoute::BikeReverse);
            if self.apply_pedals(t, values, brake_only) {
                let routing = if brake_only {
                    route
                } else if view.gear > 0 && values.brake > 0. && values.gas == 0. {
                    PedalRoute::ForwardBrake
                } else {
                    PedalRoute::Mixed
                };
                return (view, routing, reverse_lamps);
            }
            if !self.failed.swap(true, AcqRel) {
                self.host.log(
                    pengvin_mod::LogLevel::Warn,
                    "Grand Theft Horizon: Pedal input unavailable. Switching to automatic.",
                );
            }
        }
        (view, route, reverse_lamps)
    }
    fn set_drive(&self, gb: usize, state: i32) -> bool {
        // SAFETY: only called during the matching live gearbox update.
        unsafe {
            self.host
                .memory()
                .write(gb + DRIVE_STATE, &state.to_le_bytes())
        }
    }
    fn restore_drive(&self, gb: usize) {
        if self.opened.load(Acquire) != gb {
            return;
        }
        let mut saved = lock(&self.saved);
        if let Some((_, prev)) = saved.take_if(|(ptr, _)| *ptr == gb) {
            self.opened.store(0, Release);
            // SAFETY: current receiver, guarded integer read. Respect a change
            // made by the game between updates instead of overwriting it.
            if unsafe { self.host.memory().read_val::<i32>(gb + DRIVE_STATE) } == Some(DRIVE_NONE)
                && !self.set_drive(gb, prev)
            {
                self.failed.store(true, Release);
            }
        }
    }
    fn disconnect(&self, gb: usize) {
        if self.target.load(Acquire) != gb || !self.ready() {
            return;
        }
        // SAFETY: same verified gearbox, immediately after its update.
        let state = unsafe { self.host.memory().read_val::<i32>(gb + DRIVE_STATE) };
        let Some(prev @ 0..=4) = state else {
            self.failed.store(true, Release);
            return;
        };
        if prev == DRIVE_NONE {
            return;
        }
        let mut saved = lock(&self.saved);
        if self.set_drive(gb, DRIVE_NONE) {
            *saved = Some((gb, prev));
            self.opened.store(gb, Release);
        } else {
            self.failed.store(true, Release);
        }
    }
    fn write_limits(&self, gb: usize, [high, low]: [i32; 2]) -> bool {
        let mut data = [0; 8];
        data[..4].copy_from_slice(&high.to_le_bytes());
        data[4..].copy_from_slice(&low.to_le_bytes());
        // SAFETY: contiguous high/low fields within this one update, in
        // the driver's matched and validated gearbox. Restored in 'after'.
        unsafe { self.host.memory().write(gb + 0xd8, &data) }
    }
    fn update(&self, r: &Regs) -> Option<Restore> {
        let gb = r.rcx as usize;
        if gb == 0 {
            return None;
        }
        self.restore_drive(gb);
        if gb != self.target.load(Acquire) || !self.ready() {
            return None;
        }
        let now = ms();
        let mut c = lock(&self.current);
        if c.target != gb || now.saturating_sub(c.checked) >= MAX_AGE {
            return None;
        }
        let mem = self.host.memory();
        let b = BoxState::read(self.host, gb)?;
        // SAFETY: guarded scalar read from this live call's stack.
        let rpm = unsafe { mem.read_val::<f32>((r.rsp as usize).checked_add(0x28)?)? };
        let red = r.xmm_f32(3);
        let share =
            (red > 0.0 && red.is_finite() && rpm.is_finite() && rpm >= 0.0).then(|| rpm / red);
        c.layout = Some(b);
        c.view = Reading {
            seen: Some(now),
            gear: b.display(),
            top: b.count - b.first,
            rev: share.unwrap_or(0.).clamp(0., 1.5),
            redline: if share.is_some() {
                (red * 9.549297).round().clamp(0., 40000.) as u32
            } else {
                0
            },
            rpm: (rpm * 9.549297).clamp(0., 40000.) as u32,
            can_shift: b.allowed(),
            refused_until: c.view.refused_until,
        };
        if !c.manual || !b.allowed() {
            return None;
        }
        // Virtual R is only a controller mapping and a HUD state. Never
        // force an invalid ratio or fight the native walking animation.
        if c.bike_reverse && !c.starting && b.lacks_reverse() {
            c.view.gear = 0;
            return None;
        }
        let mut ratios = [0.0; 16];
        if c.pending < 0 {
            // SAFETY: guarded reads of the validated ratio table, capped at 16.
            unsafe {
                if let Some(table) = mem.read_val::<u64>(gb + 0x28).and_then(plausible) {
                    for (i, d) in ratios.iter_mut().take(b.count as usize).enumerate() {
                        *d = mem.read_val::<f32>(table + 4 * i).unwrap_or_default();
                    }
                }
            }
        }
        let (gear, refused) = b.request(c.held, c.pending, share, &ratios);
        c.pending = 0;
        c.held = Some(gear);
        if refused {
            c.view.refused_until = now + 800;
        }
        let limits = b.limits(gear, c.selector.position);
        c.view.gear = match c.selector.position {
            Position::Reverse if b.can_reverse() || c.bike_reverse => 0,
            _ => gear - b.first + 1,
        };
        if limits == [b.high, b.low] {
            return None;
        }
        if self.write_limits(gb, limits) {
            let open = c.starting || c.selector.disconnect(rpm, r.xmm_f32(2), red);
            Some((gb, [b.high, b.low], open))
        } else {
            self.failed.store(true, Release);
            None
        }
    }
}
unsafe extern "C" fn before(user: usize, regs: *mut Regs) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        STACK.with(|s| {
            let mut stack = s.borrow_mut();
            stack.push(None);
            if user != 0 && !regs.is_null() {
                // SAFETY: pinned state and live register context supplied by PengVIn.
                let holder = unsafe { &*(user as *const Transmission) };
                let rec = holder.update(unsafe { &*regs });
                if let Some(last) = stack.last_mut() {
                    *last = rec;
                }
            }
        });
    }));
}
unsafe extern "C" fn after(user: usize, _: *mut Regs) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if let Some(Some((gb, old, open))) = STACK.with(|s| s.borrow_mut().pop()) {
            // SAFETY: paired with before on this same thread and same call.
            let m = unsafe { &*(user as *const Transmission) };
            if !m.write_limits(gb, old) {
                m.failed.store(true, Release);
            } else if open {
                m.disconnect(gb);
            }
        }
    }));
}
#[cfg(test)]
mod tests {
    use super::*;
    const EIGHT: BoxState = BoxState {
        count: 9,
        first: 1,
        reverse: 0,
        low: 0,
        high: 8,
        engaged: 6,
        cvt: false,
    };
    #[test]
    fn up_to_real_top() {
        assert_eq!(EIGHT.request(None, 1, None, &[]), (7, false));
        assert_eq!(EIGHT.request(Some(7), 1, None, &[]), (8, false));
        assert_eq!(EIGHT.request(Some(8), 1, None, &[]), (8, false));
        assert_eq!(EIGHT.request(None, 0, None, &[]), (6, false));
        assert_eq!(EIGHT.limits(1, Position::Forward), [1, 1]);
        assert_eq!(EIGHT.limits(4, Position::Forward), [4, 4]);
    }
    #[test]
    fn downshift_guard() {
        let ratios = [0., 4., 3., 2.2, 1.8, 1.4, 1., 0.9, 0.8];
        assert_eq!(EIGHT.request(None, -1, Some(0.9), &ratios), (6, true));
        assert_eq!(EIGHT.request(None, -1, Some(0.48), &ratios), (5, false));
        assert_eq!(EIGHT.request(None, -1, Some(0.48), &[]), (6, true));
        assert_eq!(EIGHT.request(None, -1, None, &ratios), (6, true));
    }
    #[test]
    fn no_reverse() {
        let bike = BoxState {
            first: 0,
            reverse: -1,
            engaged: 0,
            high: 5,
            count: 6,
            ..EIGHT
        };
        assert!(bike.valid());
        assert!(bike.lacks_reverse());
        assert!(!EIGHT.lacks_reverse());
        assert!(!BoxState { low: 1, ..EIGHT }.lacks_reverse());
        assert_eq!(bike.limits(0, Position::Reverse), [0, 0]);
        assert!(!bike.can_reverse());
        assert_eq!(EIGHT.limits(1, Position::Reverse), [0, 0]);
        assert_eq!(bike.display(), 1);
        assert_eq!(bike.request(None, -1, None, &[]), (0, false));
        assert_eq!(bike.request(None, 1, None, &[]), (1, false));
    }
    #[test]
    fn single_speed_only_selects_first_and_reverse() {
        let single = BoxState { count: 2, high: 1, engaged: 1, ..EIGHT };
        assert!(single.allowed());
        assert_eq!(single.request(None, 1, None, &[]), (1, false));
        assert_eq!(single.limits(2, Position::Forward), [1, 1]);
        assert_eq!(single.limits(1, Position::Reverse), [0, 0]);
        assert!(!BoxState { cvt: true, ..single }.allowed());
        assert!(!BoxState { low: 1, ..single }.allowed());
        assert!(!BoxState { count: 4, ..single }.allowed());
        assert!(!BoxState { reverse: -1, ..single }.allowed());
    }
    #[test]
    fn lockouts() {
        for g in [
            BoxState { count: 17, ..EIGHT },
            BoxState {
                low: 7,
                high: 4,
                ..EIGHT
            },
            BoxState {
                engaged: -1,
                ..EIGHT
            },
            BoxState { cvt: true, ..EIGHT },
            BoxState { high: 1, ..EIGHT },
            BoxState {
                low: 6,
                high: 6,
                ..EIGHT
            },
        ] {
            assert!(!g.allowed())
        }
    }
}

#[cfg(test)]
mod plate_tests {
    #[test]
    fn plate_text_is_trimmed_and_safe_to_draw() {
        assert_eq!(super::plate_text(*b"AH3  76Y").as_deref(), Some("AH3  76Y"));
        assert_eq!(super::plate_text(*b"BOB RU  ").as_deref(), Some("BOB RU"));
        assert_eq!(super::plate_text([b'A', 0xff, b'\t', b'B', 0, b'X', 0, 0]).as_deref(), Some("AB"));
        assert_eq!(super::plate_text([0; 8]), None);
    }
}
