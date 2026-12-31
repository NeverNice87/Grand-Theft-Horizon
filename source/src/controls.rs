//! Controller logic. This module has no game calls. Time values are monotonic milliseconds.
use crate::bindings::{DEFAULT, KEYS, Layout};
use crate::phone_focus::PhoneB;
use crate::selector::{TRIGGER_ON, burnout_pressure, reverse_speed};
use pengvin_mod::input::{
    PAD_A, PAD_B, PAD_DPAD_DOWN, PAD_DPAD_LEFT as DL, PAD_DPAD_RIGHT as DR, PAD_DPAD_UP,
    PAD_LEFT_SHOULDER as LB, PAD_MENU, PAD_RIGHT_SHOULDER as RB, PAD_VIEW, PAD_X, Pad,
};
use std::collections::VecDeque;

pub const MAX_AGE: u64 = 220;
pub const INTERACTION_SPEED: f32 = 2.5;
const PEDAL_WINDOW: u64 = 48;
const PULSE: u64 = 68;
const BLOCK: u32 = PAD_MENU | PAD_VIEW;
const BUTTONS: [u32; 4] = [LB, RB, DL, DR];

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum PedalRoute {
    #[default]
    Normal,
    Mixed,
    ForwardBrake,
    Burnout,
    Ignition,
    BikeReverse,
}

#[derive(Default, Clone, Copy, PartialEq, Debug)]
enum Key {
    #[default]
    Up,
    Waiting(u64),
    Used,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cmd {
    ReleaseLights,
    Power,
    Beam,
    Hazard,
    EndHazard,
    Shift(i32),
    RollingDownshift,
    Trunk,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    pub custom: bool,
    pub layout: Layout,
    pub lights: bool,
    pub indicators: bool,
    pub hold: u64,
    pub invert: bool,
    pub prefer: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            custom: true,
            layout: DEFAULT,
            lights: true,
            indicators: true,
            hold: 250,
            invert: false,
            prefer: false,
        }
    }
}
// GTA may consume the opposite direction just to cancel the current signal.
// Only a confirmed cancellation needs a second, distinct native press.
struct SignalSwitch {
    button: u32,
    expires: u64,
    released: Option<u64>,
}

#[derive(Default)]
pub struct Controls {
    pub config: Settings,
    pub driver: Option<[u64; 2]>,
    pub refreshed: u64,
    pub pad_present: bool,
    pub gearbox: bool,
    interaction_x: bool,
    list_open: bool,
    service_x: Key,
    speed: Option<f32>,
    pending_x: Option<(u64, Cmd)>,
    pending_b: Option<u64>,
    weapon_x: Option<u64>,
    weapon_until: u64,
    door_until: u64,
    look_held: bool,
    look_moved: bool,
    last: u32,
    menu_key: u32,
    guide_held: Option<bool>,
    view: Key,
    view_until: u64,
    // On foot next to the last driven car. Kept apart from the driving
    // state, which is cleared on every poll without a driver.
    foot_until: u64,
    foot_view: Key,
    foot_pulse: u64,
    foot_trunk: bool,
    blocked_until: u64,
    phone_until: u64,
    pub phone_b: PhoneB,
    b_route: PhoneB,
    axes: [f32; 3],
    routed_until: u64,
    route: PedalRoute,
    pending_brake: f32,
    state: [Key; 6],
    chord: Key,
    pulse: Option<(u32, u64)>,
    signal_sides: [Option<bool>; 2],
    signal_switch: Option<SignalSwitch>,
    hazards: bool,
    swallowed: u32,
    queue: VecDeque<Cmd>,
}
impl Controls {
    pub fn fresh(&self, now: u64) -> bool {
        self.driver.is_some() && now.saturating_sub(self.refreshed) < MAX_AGE
    }
    pub fn manual(&self, now: u64) -> bool {
        self.fresh(now)
            && !self.phone_ui(now)
            && self.gearbox
            && self.config.prefer

    }
    fn clear_buttons(&mut self) {
        self.clear_weapon();
        self.state = [Key::Up; 6];
        self.chord = Key::Up;
        self.pending_x = None;
        self.pending_b = None;
        self.pulse = None;
        self.signal_switch = None;
        self.signal_sides = [None; 2];
        self.view = Key::Up;
        self.view_until = 0;
        self.queue.clear();
    }
    // Keep the hazard mode separate from the on/off phase of the lamps.
    pub fn set_hazards(&mut self, active: bool) {
        self.hazards = active;
        if active {
            self.pulse = None;
            self.signal_switch = None;
        }
    }
    pub fn observe_signals(&mut self, sides: [Option<bool>; 2], now: u64) {
        self.signal_sides = sides;
        let Some(pending) = &self.signal_switch else {
            return;
        };
        let target = usize::from(pending.button == DR);
        // Never re-arm after GTA switched directly, lost telemetry or entered hazards.
        if now >= pending.expires || sides[target] != Some(false) || sides[1 - target].is_none() {
            self.signal_switch = None;
        } else if sides == [Some(false); 2]
            && pending
                .released
                .is_some_and(|t| now.saturating_sub(t) >= 32)
        {
            self.pulse = Some((pending.button, now + PULSE));
            self.signal_switch = None;
        }
    }
    fn clear_weapon(&mut self) {
        self.door_until = 0;
        self.weapon_x = None;
        self.weapon_until = 0;
    }
    pub fn interaction(&mut self, active: bool, speed: Option<f32>) {
        self.speed = speed;
        if speed.is_some_and(|v| v >= INTERACTION_SPEED) {
            self.service_x = Key::Up;
        }
        self.interaction_x = active;
        if active && (!self.config.custom || self.config.layout.taps != DEFAULT.taps) {
            self.state[4] = Key::Up;
            self.swallowed &= !PAD_X;
            return;
        }
        if active {
            self.pending_x = None;
            self.clear_weapon();
            self.swallowed &= !PAD_X;
            let x = if self.config.invert { 1 } else { -1 };
            self.queue
                .retain(|cmd| *cmd != Cmd::Shift(x) && *cmd != Cmd::RollingDownshift);
        }
    }
    pub fn list_menu(&mut self, open: bool, keyboard_exit: bool) {
        self.list_open = open;
        if open || keyboard_exit {
            self.service_x = Key::Up;
        }
        if open {
            self.clear_buttons();
        }
    }

    // Some stations supply neither a prompt nor list events. Remember the
    // physical X hold until confirmation, Back, another X press or departure.
    // A stationary car alone must never reserve B.
    fn service_input(&mut self, raw: u32, down: u32, now: u64) -> bool {
        if self.list_open {
            return true;
        }
        if down & PAD_X != 0 {
            self.service_x = if !self.menu(now)
                && self.manual(now)
                && self.speed.is_none_or(|v| v < INTERACTION_SPEED)
            {
                Key::Waiting(now)
            } else {
                Key::Up
            };
        }
        if let Key::Waiting(start) = self.service_x {
            if raw & PAD_X == 0 {
                self.service_x = Key::Up;
            } else if now.saturating_sub(start) >= self.config.hold
                && (self.pending_x.is_some() || self.swallowed & PAD_X == 0)
            {
                self.service_x = Key::Used;
            }
        }
        let active = self.service_x == Key::Used;
        if down & (PAD_A | PAD_B) != 0 {
            self.service_x = Key::Up;
        }
        active
    }
    pub fn weapon_input(&self, now: u64) -> bool {
        self.menu(now)
            || self.last & (LB | RB) != 0
            || now < self.phone_until
            || self.weapon_x.is_some()
            || now < self.weapon_until
    }
    fn clear(&mut self) {
        self.list_open = false;
        self.service_x = Key::Up;
        self.interaction_x = false;
        self.speed = None;
        self.clear_buttons();
        self.menu_key = 0;
        self.blocked_until = 0;
        self.phone_until = 0;
        self.phone_b = PhoneB::Driving;
        self.b_route = PhoneB::Driving;
        self.routed_until = 0;
        self.pending_brake = 0.;
    }
    pub fn refresh(
        &mut self,
        driver: Option<[u64; 2]>,
        now: u64,
        cfg: Settings,
        gearbox: bool,
    ) {
        if !gearbox || now.saturating_sub(self.refreshed) >= PEDAL_WINDOW {
            self.pending_brake = 0.;
        }
        // A mode change must not restart a pending Left hold.
        let mode_changed = cfg.prefer != self.config.prefer;
        let same_bindings = cfg
            == Settings {
                prefer: cfg.prefer,
                ..self.config
            };
        if cfg.custom != self.config.custom {
            self.foot_view = Key::Up;
            self.foot_pulse = 0;
            self.foot_until = 0;
            self.foot_trunk = false;
            self.guide_held = None;
            self.swallowed = 0;
        }
        // Changing a binding does not interrupt the Guide button history.
        if driver != self.driver || !self.fresh(now) {
            self.guide_held = None;
        }
        if driver != self.driver || !self.fresh(now) || !same_bindings {
            self.clear();
        }
        if mode_changed || !gearbox {
            self.pending_x = None;
            self.pending_b = None;
            self.queue
                .retain(|cmd| !matches!(cmd, Cmd::Shift(_) | Cmd::RollingDownshift));
        }
        if (mode_changed || !gearbox)
            && (!self.config.custom || self.config.layout.taps != DEFAULT.taps)
        {
            if mode_changed {
                self.state.fill(Key::Up);
            } else if !self.config.custom {
                self.state[4..].fill(Key::Up);
            }
            self.chord = Key::Up;
        }
        if mode_changed {
            self.service_x = Key::Up;
            self.clear_weapon();
            // End injected button pulses without breaking the physical hold.
            self.pulse = None;
            self.signal_switch = None;
            self.pending_brake = 0.;
            self.routed_until = 0;
        }
        self.driver = driver;
        self.refreshed = now;
        self.config = cfg;
        self.gearbox = gearbox;
    }
    // Take requests on the script thread only, before reading the F6 preference.
    pub fn take_view(&mut self, driver: [u64; 2], now: u64) -> bool {
        let pressed = self.queue.contains(&Cmd::Trunk);
        self.queue.retain(|cmd| *cmd != Cmd::Trunk);
        pressed && self.driver == Some(driver) && self.fresh(now) && !self.menu(now)
    }
    // A held Guide on entry, reconnect or focus return is not a new press.
    // Returns a new Guide press and whether Share may be read.
    pub fn xbox_shortcuts(
        &mut self,
        driver: [u64; 2],
        now: u64,
        guide: Option<bool>,
    ) -> (bool, bool) {
        let active = guide.is_some()
            && self.driver == Some(driver)
            && self.fresh(now)
            && self.pad_present
            && !self.phone_ui(now)
            && !self.menu(now)
            // Vanilla Auto passes menu buttons through before menu detection.
            && (self.config.custom || self.last & BLOCK == 0)
            && self.service_x != Key::Used;
        let guide_pressed = active && self.guide_held == Some(false) && guide == Some(true);
        self.guide_held = if active { guide } else { None };
        (guide_pressed, active)
    }
    pub fn route_pedals(&mut self, now: u64, route: PedalRoute) {
        // The channel write lasts 55 ms. Relinquish the raw triggers before
        // it expires, and immediately on any loss of driver/control context.
        self.routed_until = now + PEDAL_WINDOW;
        self.route = route;
    }
    pub fn hud_axes(&self) -> [f32; 3] {
        self.axes
    }
    pub fn take_triggers(&mut self) -> (f32, f32) {
        if self.menu(self.refreshed) {
            return (0., 0.);
        }
        // A brief tap can begin and end between script ticks. Deliver it
        // once, but use the latest analog pressure while LT remains held.
        let pending = std::mem::take(&mut self.pending_brake);
        let lt = if pending > 0. && self.axes[1] < TRIGGER_ON {
            pending
        } else {
            self.axes[1]
        };
        (lt, self.axes[0])
    }
    pub fn phone_focus(&mut self, now: u64, active: bool, menu: bool) -> bool {
        // A call is not a menu. Keep the selector, pedals and tap/hold
        // state alive even when GTA starts a phone task mid-press.
        if menu {
            self.phone_until = now + 300;
            self.pending_brake = 0.;
            self.routed_until = 0;
            self.clear_buttons();
        } else if active {
            // Answering closes the UI. Resume immediately, including reverse.
            self.phone_until = 0;
        }
        self.phone_ui(now)
    }
    fn phone_ui(&self, now: u64) -> bool {
        now < self.phone_until
    }
    pub fn take_camera_input(&mut self, now: u64) -> bool {
        std::mem::take(&mut self.look_moved) || self.look_held || self.menu(now)
    }
    pub fn menu(&self, now: u64) -> bool {
        self.list_open || self.menu_key != 0 || now < self.blocked_until
    }
    pub fn handbrake(&self, now: u64) -> bool {
        // Classic vehicle layout. Observe A without consuming the button.
        !self.menu(now)
            && !self.phone_ui(now)
            && self.pad_present
            && self.last & !self.swallowed & PAD_A != 0
    }
    pub fn drain(&mut self) -> VecDeque<Cmd> {
        // Resolve deferred taps against the latest script tick. A tap begun
        // above the reverse limit must not turn into R on release.
        if reverse_speed(self.speed) {
            self.queue.retain(|cmd| *cmd != Cmd::RollingDownshift);
        }
        for cmd in &mut self.queue {
            if *cmd == Cmd::RollingDownshift {
                *cmd = Cmd::Shift(-1);
            }
        }
        std::mem::take(&mut self.queue)
    }
    fn push(&mut self, c: Cmd) {
        if self.queue.len() < 16 {
            self.queue.push_back(c);
        }
    }
    fn filter_pedals(&mut self, p: &mut Pad, now: u64) {
        let walking = self.route == PedalRoute::BikeReverse && self.routed_until != 0;
        // The bike mapping needs no throttle override. Keep RT from turning
        // into forward throttle on a slow frame while the driver is fresh.
        if !walking && now.saturating_sub(self.refreshed) >= PEDAL_WINDOW {
            return;
        }
        let routed = now < self.routed_until;
        let handbrake = p.buttons & !self.swallowed & PAD_A != 0;
        // Never allow LT alone to reach the native reverse binding when
        // breaking out of a burnout, even between two script ticks.
        if routed
            && self.route == PedalRoute::Burnout
            && !handbrake
            && burnout_pressure(p.left_trigger, p.right_trigger, true)
        {
            self.pending_brake = 0.;
            return;
        }
        let lt = std::mem::take(&mut p.left_trigger);
        if lt.is_finite() && lt >= TRIGGER_ON {
            self.pending_brake = self.pending_brake.max(lt.min(1.));
        }
        if walking {
            // GTA walks a bike backwards with LT. Brake and handbrake win.
            let rt = std::mem::take(&mut p.right_trigger);
            if lt < 0.035
                && self.pending_brake == 0.
                && !handbrake
                && rt.is_finite()
                && rt >= TRIGGER_ON
            {
                p.left_trigger = rt.min(1.);
            }
            return;
        }
        if routed && self.route == PedalRoute::Ignition {
            // GTA needs the real accelerate input to start the engine.
            return;
        }
        // GTA drops the brake lights once it sees the handbrake. At rest the
        // foot brake already holds the car, so keep A from the game. The mod
        // still sees it and opens the clutch.
        if routed
            && handbrake
            && matches!(self.route, PedalRoute::Mixed | PedalRoute::ForwardBrake)
            && self.speed.is_some_and(|v| v <= 0.45)
            && lt >= TRIGGER_ON
            && p.right_trigger < TRIGGER_ON
        {
            p.buttons &= !PAD_A;
            p.right_trigger = 0.;
            return;
        }
        // Keep the native brake signal present when A joins an established
        // foot brake. Only expose LT under a fresh forward brake override.
        if routed
            && self.route == PedalRoute::ForwardBrake
            && handbrake
            && lt >= TRIGGER_ON
            && lt <= 1.
            && p.right_trigger < TRIGGER_ON
        {
            p.left_trigger = lt;
        }
        if (routed && matches!(self.route, PedalRoute::Mixed | PedalRoute::ForwardBrake))
            || self.pending_brake > 0.
        {
            p.right_trigger = 0.;
        }
    }
    // While driving, a View tap still opens the map (sent on release) and a
    // hold works the trunk. Returns true if the physical button is taken.
    fn view_input(&mut self, raw: u32, down: u32, now: u64) -> bool {
        let driving = !self.phone_ui(now) && !self.list_open && self.menu_key == 0;
        if down & PAD_VIEW != 0 && driving {
            self.view = Key::Waiting(now);
        }
        let taken = self.view != Key::Up;
        if let Key::Waiting(start) = self.view {
            if now.saturating_sub(start) >= self.config.hold {
                self.push(Cmd::Trunk);
                self.view = Key::Used;
            } else if raw & PAD_VIEW == 0 {
                self.view_until = now + PULSE;
            }
        }
        if raw & PAD_VIEW == 0 {
            self.view = Key::Up;
        } else if taken {
            self.swallowed |= PAD_VIEW;
        }
        taken
    }
    pub fn allow_foot_trunk(&mut self, now: u64) {
        self.foot_until = now + MAX_AGE;
    }
    pub fn take_foot_trunk(&mut self) -> bool {
        std::mem::take(&mut self.foot_trunk)
    }
    fn foot_input(&mut self, p: &mut Pad, raw: u32, down: u32, now: u64) {
        if down & PAD_VIEW != 0 && now < self.foot_until {
            self.foot_view = Key::Waiting(now);
        }
        if let Key::Waiting(start) = self.foot_view {
            if now.saturating_sub(start) >= self.config.hold {
                self.foot_trunk = true;
                self.foot_view = Key::Used;
            } else if raw & PAD_VIEW == 0 {
                self.foot_pulse = now + PULSE;
            }
        }
        if raw & PAD_VIEW == 0 {
            self.foot_view = Key::Up;
        } else if self.foot_view != Key::Up {
            self.swallowed |= PAD_VIEW;
            p.buttons &= !PAD_VIEW;
        }
        if now < self.foot_pulse {
            p.buttons |= PAD_VIEW;
        }
    }
    pub fn filter(&mut self, p: &mut Pad, connected: bool, now: u64) {
        // Decide once per physical press. Declining removes the prompt
        // before release, which must never create a second driving action.
        let b = connected && p.buttons & PAD_B != 0;
        if !b {
            self.b_route = PhoneB::Driving;
        } else if self.last & PAD_B == 0 && self.fresh(now) && !self.phone_ui(now) {
            self.b_route = self.phone_b;
        }
        if self.b_route == PhoneB::Decline {
            p.buttons &= !PAD_B;
        }
        self.driving_input(p, connected, now);
        match self.b_route {
            PhoneB::Decline => {
                self.last |= PAD_B;
                if self.phone_b == PhoneB::Decline {
                    p.buttons |= PAD_B;
                }
            }
            // GTA times the hold. A short release still runs the shift logic.
            PhoneB::HangUp => p.buttons |= PAD_B,
            PhoneB::Driving => {}
        }
    }
    fn driving_input(&mut self, p: &mut Pad, connected: bool, now: u64) {
        self.look_held = connected
            && (p.right_x.abs() > 0.12
                || p.right_y.abs() > 0.12
                || p.buttons & pengvin_mod::input::PAD_RIGHT_THUMB != 0);
        self.look_moved |= self.look_held;
        if !connected && !self.pad_present { return; }
        self.pad_present = connected;
        if !connected {
            self.guide_held = None;
            self.foot_view = Key::Up;
            self.foot_trunk = false;
            self.clear();
            self.axes = [0.; 3];
            self.last = 0;
            self.swallowed = 0;
            return;
        }
        let raw = p.buttons;
        let down = raw & !self.last;
        self.last = raw;
        self.axes = [p.right_trigger, p.left_trigger, p.left_x];
        // Vanilla Auto, on foot and unsupported vehicles pass through untouched.
        if !self.config.custom && (!self.config.prefer || !self.gearbox || !self.fresh(now)) {
            return;
        }
        // A button already eaten in the car must not turn into a new press on
        // a transition to a menu, especially an RB tap with a weapon drawn.
        self.swallowed &= raw;
        if !self.fresh(now) {
            self.clear();
            p.buttons &= !self.swallowed;
            self.foot_input(p, raw, down, now);
            return;
        }
        self.foot_view = Key::Up;
        // A View press handled here must not count as opening a menu.
        let view = self.config.custom && self.view_input(raw, down, now);
        let raw = if view { raw & !PAD_VIEW } else { raw };
        // Up can dismiss a notification without opening the phone.
        let service = self.service_input(raw, down, now);
        if down & PAD_DPAD_UP != 0 {
            self.signal_switch = None;
        }
        let phone = now < self.phone_until;
        let mapped = !self.config.custom || self.config.layout.taps != DEFAULT.taps;
        let hold = KEYS
            .into_iter()
            .take(if mapped { 6 } else { 4 })
            .enumerate()
            .find(|&(i, key)| {
                raw & key != 0
                    && matches!(self.state[i], Key::Waiting(t)
                if now.saturating_sub(t) >= self.config.hold)
            });
        if let Some((_, key)) = hold {
            self.menu_key = key;
        }
        let native_menu = (!self.config.indicators && raw & LB != 0)
            || (!self.config.lights && raw & (DL | DR) != 0);
        let other_menu = self.menu_key != 0 || raw & BLOCK != 0 || native_menu;
        // Navigation alone is not proof of an open menu. Cancel a pending
        // parked X interaction without bypassing unrelated driving controls.
        if down & PAD_DPAD_DOWN != 0 {
            self.pending_x = None;
        }
        if other_menu {
            self.menu_key &= raw;
            self.blocked_until = now + 180;
        }
        if self.menu(now) {
            let release = self.queue.contains(&Cmd::ReleaseLights);
            self.clear_buttons();
            self.swallowed &= !self.menu_key;
            p.buttons &= !self.swallowed;
            self.pending_brake = 0.;
            self.routed_until = 0;
            if release || matches!(hold, Some((2 | 3, _))) {
                self.push(Cmd::ReleaseLights);
            }
            return;
        }
        if self.phone_ui(now) {
            self.clear_buttons();
            self.swallowed &= LB | RB | DL;
        }
        if self.manual(now) {
            self.filter_pedals(p, now);
        }
        if phone {
            p.buttons &= !self.swallowed;
            return;
        }
        // A button already taken must not also shift, signal or change lights.
        let down = down & !self.swallowed;
        if !self.config.custom {
            if self.manual(now) {
                for (i, key) in [(4, PAD_X), (5, PAD_B)] {
                    if down & key != 0
                        && !(key == PAD_X && self.interaction_x || key == PAD_B && service)
                    {
                        self.state[i] = Key::Waiting(now);
                        self.swallowed |= key;
                    }
                    if raw & key == 0
                        && let Key::Waiting(start) = std::mem::take(&mut self.state[i])
                        && now.saturating_sub(start) < self.config.hold
                    {
                        self.push(Cmd::Shift(if key == PAD_X { -1 } else { 1 }));
                    }
                }
            }
            p.buttons &= !self.swallowed;
            return;
        }
        if mapped {
            self.mapped_input(raw, down, now, service);
        } else {
            self.standard_input(raw, down, now, service);
        }
        p.buttons &= !self.swallowed;
        // A short native LB tap toggles the equipped weapon. Inject it after
        // shoulder processing so it cannot start a signal or a hazard chord.
        if now < self.weapon_until {
            p.buttons |= LB;
        }
        if now < self.door_until {
            p.buttons |= PAD_B;
        }
        if now < self.view_until {
            p.buttons |= PAD_VIEW;
        }
        if let Some((button, end)) = self.pulse {
            if now < end && p.buttons & (DL | DR) == 0 {
                p.buttons |= button;
            } else {
                self.pulse = None;
                // Start the gap only when the game actually sees a neutral sample.
                if p.buttons & (DL | DR) != 0 {
                    self.signal_switch = None;
                } else if let Some(pending) = &mut self.signal_switch {
                    pending.released = Some(now);
                }
            }
        }
    }

    fn signal_tap(&mut self, i: usize, now: u64) {
        if self.hazards || self.queue.contains(&Cmd::Hazard) {
            // Cancel only. Never pass a direction through to GTA.
            self.pulse = None;
            self.signal_switch = None;
            self.push(Cmd::EndHazard);
        } else {
            let button = if i == 0 { DL } else { DR };
            self.pulse = Some((button, now + PULSE));
            let opposite =
                self.signal_sides[i] == Some(false) && self.signal_sides[1 - i] == Some(true);
            self.signal_switch = opposite.then_some(SignalSwitch {
                button,
                expires: now + 260,
                released: None,
            });
        }
    }
    // Remapped taps resolve on release, so a held physical button keeps
    // its original GTA action. A shoulder chord takes priority over both taps.
    fn mapped_input(&mut self, raw: u32, down: u32, now: u64, service: bool) {
        if down & (LB | RB | DL | DR | PAD_X | PAD_B) != 0 {
            self.signal_switch = None;
        }
        for (i, key) in KEYS.into_iter().enumerate() {
            if down & key == 0 || (key == PAD_X && self.interaction_x) || (key == PAD_B && service)
            {
                continue;
            }
            self.state[i] = Key::Waiting(now);
        }
        if raw & (LB | RB) == LB | RB
            && matches!(self.state, [Key::Waiting(_), Key::Waiting(_), ..])
        {
            self.state[..2].fill(Key::Used);
            self.push(Cmd::Hazard);
        }
        for (i, key) in KEYS.into_iter().enumerate() {
            if raw & key != 0 {
                if self.state[i] != Key::Up {
                    self.swallowed |= key;
                }
                continue;
            }
            let Key::Waiting(start) = std::mem::take(&mut self.state[i]) else {
                continue;
            };
            if now.saturating_sub(start) >= self.config.hold {
                continue;
            }
            let action = self
                .config
                .layout
                .taps
                .iter()
                .position(|&slot| slot as usize == i)
                .unwrap();
            match action {
                0 | 1 => self.signal_tap(action, now),
                2 => self.push(Cmd::Power),
                3 => self.push(Cmd::Beam),
                4 if self.manual(now) => self.push(Cmd::Shift(-1)),
                5 if self.manual(now) => self.push(Cmd::Shift(1)),
                4 if !self.config.prefer => self.weapon_until = now + PULSE,
                5 if !self.config.prefer => self.door_until = now + PULSE,
                _ => {}
            }
        }
    }
    fn standard_input(&mut self, raw: u32, down: u32, now: u64, service: bool) {
        // Pair the shoulders while both are still pending. Once paired,
        // neither can turn into an individual tap, a shot or the weapon wheel.
        if self.config.indicators {
            let shoulders = raw & (LB | RB);
            if down & (LB | RB | DL | DR) != 0 {
                self.signal_switch = None;
            }
            if self.chord == Key::Up {
                for (i, key) in [LB, RB].into_iter().enumerate() {
                    if down & key != 0 {
                        self.state[i] = Key::Waiting(now);
                    }
                }
                if shoulders == LB | RB
                    && matches!(self.state, [Key::Waiting(_), Key::Waiting(_), ..])
                {
                    // A tap is enough. Fire at once, one time per chord.
                    self.push(Cmd::Hazard);
                    self.chord = Key::Used;
                    self.state[..2].fill(Key::Used);
                }
            }
            if self.chord != Key::Up {
                self.swallowed |= shoulders;
                if shoulders == 0 {
                    self.chord = Key::Up;
                }
            }
        }
        for (i, key) in BUTTONS.into_iter().enumerate() {
            if (i < 2 && !self.config.indicators) || (i >= 2 && !self.config.lights) {
                continue;
            }
            if i >= 2 && down & key != 0 && self.swallowed & key == 0 {
                self.state[i] = Key::Waiting(now);
            }
            if let Key::Waiting(t) = self.state[i] {
                if now.saturating_sub(t) >= self.config.hold {
                    // Released between samples after the long-press threshold.
                    self.swallowed &= !key;
                } else if raw & key == 0 {
                    match i {
                        0 | 1 => {
                            self.signal_tap(i, now);
                        }
                        2 => self.push(Cmd::Power),
                        _ => self.push(Cmd::Beam),
                    }
                }
            }
            if raw & key == 0 {
                self.state[i] = Key::Up;
            }
            if matches!(self.state[i], Key::Waiting(_) | Key::Used) {
                self.swallowed |= key;
            }
        }
        if !self.interaction_x && self.config.lights && !self.config.prefer {
            // Only a fresh physical X starts a tap. Leave GTA's synthesized
            // high-beam input below and any already active prompt alone.
            if down & PAD_X != 0 {
                self.swallowed |= PAD_X;
                self.weapon_x = Some(now);
                self.weapon_until = 0;
            }
            if let Some(start) = self.weapon_x {
                if now.saturating_sub(start) >= self.config.hold {
                    if self.speed.is_none_or(|v| v < INTERACTION_SPEED) {
                        self.swallowed &= !PAD_X;
                    }
                    self.weapon_x = None;
                } else if raw & PAD_X == 0 {
                    self.weapon_x = None;
                    self.weapon_until = now + PULSE;
                }
            }
        } else if self.config.prefer && !self.gearbox && self.config.lights {
            // The first input sample may precede the gearbox reading. Never
            // turn an unavailable shift into a native headlight/door tap.
            if !self.interaction_x {
                self.swallowed |= down & PAD_X;
            }
            if !service {
                self.swallowed |= down & PAD_B;
            }
        } else if !self.interaction_x
            && !self.manual(now)
            && down & PAD_X != 0
            && self.config.lights
        {
            self.push(Cmd::ReleaseLights);
        }
        if self.manual(now) {
            let mut edges = down & (PAD_X | PAD_B);
            if self.interaction_x {
                edges &= !PAD_X;
            }
            if service {
                edges &= !PAD_B;
            }
            self.swallowed |= edges;
            // Some hold prompts (notably refueling) have no active prompt
            // text. Decide only once per physical press, even across a
            // speed change. At road speed X still responds on press.
            if edges == PAD_X && self.speed.is_none_or(|v| v < INTERACTION_SPEED) {
                let tap = if self.config.invert {
                    Cmd::Shift(1)
                } else if reverse_speed(self.speed) {
                    Cmd::Shift(-1)
                } else {
                    Cmd::RollingDownshift
                };
                self.pending_x = Some((now, tap));
            } else if edges == PAD_X {
                self.push(Cmd::Shift(if self.config.invert { 1 } else { -1 }));
            } else if edges == PAD_B {
                self.pending_b = Some(now);
            }
            // Only a short release shifts. A physical B hold belongs to GTA
            // at every speed, including when the shift buttons are swapped.
            if let Some(start) = self.pending_b {
                if now.saturating_sub(start) >= self.config.hold {
                    self.swallowed &= !PAD_B;
                    self.pending_b = None;
                } else if raw & PAD_B == 0 {
                    self.pending_b = None;
                    self.push(Cmd::Shift(if self.config.invert { -1 } else { 1 }));
                }
            }
            if let Some((start, tap)) = self.pending_x {
                if now.saturating_sub(start) >= self.config.hold {
                    // Pass the physical hold through continuously until release.
                    self.swallowed &= !PAD_X;
                    self.pending_x = None;
                } else if raw & PAD_X == 0 {
                    self.pending_x = None;
                    self.push(tap);
                }
            }
        }
    }
}
