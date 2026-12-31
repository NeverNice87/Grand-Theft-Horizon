//! Script-tick only. Vehicle and ped handles belong to the current frame.
//! The headlight selector and beam signatures are checked against title build 1.0.2.3.
use pengvin_mod::{
    Host,
    phone::PhoneState,
    vehicles::{VEHICLES, VehicleCategory},
};
pub type Handle = [u64; 2];
const PED: u64 = 0x6471F11FF69D8A77;
const SEATED: u64 = 0x124601077D955A79;
const USING: u64 = 0xE5D157829F6B52FE;
const SEAT: u64 = 0x8F49AC9944BF22DD;
const MODEL: u64 = 0x6DEF2C9A2589560C;
const PHONE_TASK: u64 = 0x7D0DA88AD501AD08;
const PHONE: u64 = 0x7030AF245D52AA90;
const DRIVE_SUBTASK: u64 = 0xE78CFDF3E21262AF;
const FADING_IN: u64 = 0x005D10DBF313339C;
const PAUSE: u64 = 0x720E1FEEB8C2F549;
const CAM: u64 = 0xB7CB1BED799F158E;
const FIRST_PERSON: u64 = 0xE391F2AC5DB3E2CB;
const CINEMATIC: u64 = 0xCE552407408387F8;
const AIMING: u64 = 0x46F61F889670BA90;
const LOOK_BEHIND: u64 = 0x02FB2A5D701F2DB0;
const SPEED_VECTOR: u64 = 0x95BE623A0D24F67E;
const FADED: u64 = 0x20D007B80AB8D37F;
const FADING_OUT: u64 = 0x184772FFFD0C6410;
const INTERIOR: u64 = 0xA89B909E4BE89767;
const ENTITY_FROZEN: u64 = 0xA848BFF0F7C2B682;
const PROMPT: u64 = 0x3F87DCBC45A6BB22;
const DOOR_ANGLE: u64 = 0x098A5D55219FEBD4; // GET_VEHICLE_DOOR_ANGLE_RATIO
const DOOR_OPEN: u64 = 0x5B98DBEDAAF31C6D; // SET_VEHICLE_DOOR_OPEN
const DOOR_SHUT: u64 = 0xE02F15F695C3DB46; // SET_VEHICLE_DOOR_SHUT
const TRUNK: u64 = 5;
const COORDS: u64 = 0x6C660BB25792A0F9; // GET_ENTITY_COORDS
const TRUNK_REACH: f32 = 5.; // metres from the middle of the car
const ENGINE_RUNNING: u64 = 0xD33613CFE552CF8A;
const SET_ENGINE: u64 = 0x3465D18749B305EB; // SET_VEHICLE_ENGINE_ON
const WEAPON_ENTITY: u64 = 0x650F4A03C4C6F56C;
const HELD_WEAPON: u64 = 0xA8FED2547BDA3A0F;
const HOLSTERED: u64 = 0x272EFAD142263DCA;
const SHOOTING: u64 = 0x32F80E5ECB9E97D7;
const SET_CONTROL: u64 = 0x045C4FA1175DA798;
const TOGGLE_HOLSTER: u64 = 0xB238FE0B; // INPUT_TOGGLE_HOLSTER (short LB)
const SPEED: u64 = 0x5ACC207E04945AEF;
const LAMP_FLAG: u64 = 0x4D649D5A69C1BD17;
const TIMER: u64 = 0x582C0998B0981713;
const GROUP: u64 = 0x67AB7A0838693A63;
const GET_HEADLIGHT_STATE: u64 = 0x869C1F4818C690F1;
const SET_HEADLIGHT_STATE: u64 = 0x4F5D183C846CFE99;
const HIGH: u64 = 0x9408EC238C9C66B2;
const SIGNAL: u64 = 0x1561A233A564614A;
const SET_GROUP: u64 = 0x322DBCF7D628E999;
const RELEASE_GROUP: u64 = 0xE4DD7ADCA161102B;
pub(crate) const EXISTS: u64 = 0xD1F0E9882BD42914;
const CURRENT_WEAPON: u64 = 0x465FE2ABC5781BB4;
const UNARMED_HASH: u64 = 0x12D191DEF700EF66;
const SELECT_WEAPON: u64 = 0xAB6883F352096D4D;
const UNARMED: u32 = 0x5595784F;
const LOW_GROUP: u64 = 0xC6A2C4F2;
const HIGH_GROUP: u64 = 0xE3A0BAC9;
const LEFT_GROUP: u64 = 0xE91D4563;
const RIGHT_GROUP: u64 = 0xF9C8D7FC;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Light {
    #[default]
    Off,
    Low,
    High,
}
impl Light {
    pub fn next(self, beam: bool) -> Self {
        match (self, beam) {
            (Self::Off, true) => Self::Off,
            (Self::Off, false) | (Self::High, true) => Self::Low,
            (Self::Low, true) => Self::High,
            (_, false) => Self::Off,
        }
    }
}
pub fn road(model: u64) -> Option<VehicleCategory> {
    VEHICLES
        .iter()
        .find(|v| v.key == model)
        .filter(|v| {
            !v.is_aircraft()
                && !v.is_boat()
                && !matches!(
                    v.category,
                    VehicleCategory::Bicycles | VehicleCategory::TrailersTrains
                )
        })
        .map(|v| v.category)
}
#[derive(Clone, Copy)]
pub struct Car {
    host: Host,
    pub id: Handle,
    pub ped: Handle,
    pub phone: bool,
    pub phone_menu: bool,
    pub motorcycle: bool,
}
// A pause or missing frame is not evidence that the player left the car.
#[derive(Clone, Copy)]
pub enum Seat {
    Outside,
    Fade,
    Driver(Car),
}
fn get<const N: usize>(h: Host, func: u64, args: &[u64]) -> Option<[u64; N]> {
    // SAFETY: private wrapper for the scalar/handle signatures below, script tick only.
    unsafe { h.natives().call::<N>(func, args) }
}
pub(crate) fn yes(h: Host, func: u64, args: &[u64]) -> Option<bool> {
    Some(get::<1>(h, func, args)?[0] & 255 != 0)
}
pub struct WeaponState {
    pub armed: bool,
    pub visible: bool,
    pub fists: u32,
}
impl Car {
    pub fn seat(
        h: Host,
        ready: bool,
        focus: &crate::phone_focus::PhoneFocus,
        now: u64,
    ) -> Option<Seat> {
        if !ready || !h.input().window_focused() || !h.natives().on_script_thread() {
            return None;
        }
        if get::<1>(h, PAUSE, &[])?[0] as u32 != 0 {
            return None;
        }
        let p = get::<2>(h, PED, &[])?;
        if p == [0, 0] {
            return None;
        }
        if !yes(h, SEATED, &p)? {
            return Some(Seat::Outside);
        }
        if yes(h, FADING_IN, &[]).unwrap_or(false)
            || yes(h, FADED, &[]).unwrap_or(false)
            || yes(h, FADING_OUT, &[]).unwrap_or(false)
        {
            return Some(Seat::Fade);
        }
        if !yes(h, CAM, &[])? {
            return None;
        }
        let id = get::<2>(h, USING, &[p[0], p[1], 0])?;
        if id == [0, 0] {
            return None;
        }
        if get::<2>(h, SEAT, &[id[0], id[1], u32::MAX as u64, 0])? != p {
            return Some(Seat::Outside);
        }
        let Some(category) = road(get::<1>(h, MODEL, &id)?[0]) else {
            return Some(Seat::Outside);
        };
        let ui = h.phone().state();
        let mobile = yes(h, PHONE, &p).unwrap_or(false)
            || yes(h, PHONE_TASK, &[p[0], p[1], 0]).unwrap_or(false)
            || yes(h, PHONE_TASK, &[p[0], p[1], 1]).unwrap_or(false);
        let phone_menu = focus.menu(ui, mobile, now);
        let phone = phone_menu || mobile;
        Some(Seat::Driver(Self {
            host: h,
            id,
            ped: p,
            phone,
            phone_menu,
            motorcycle: category == VehicleCategory::Motorcycles,
        }))
    }
    pub fn scripted_drive(self) -> bool {
        yes(self.host, DRIVE_SUBTASK, &self.id) == Some(true)
    }
    pub fn inside(self) -> bool {
        get::<1>(self.host, INTERIOR, &self.id).is_some_and(|r| r[0] as i32 > 0)
    }
    pub fn steering_available(self) -> bool {
        !self.phone_menu
            && yes(self.host, AIMING, &[]) == Some(false)
            && yes(self.host, ENTITY_FROZEN, &self.id) == Some(false)
    }
    pub fn frozen(self) -> bool {
        yes(self.host, ENTITY_FROZEN, &self.id) == Some(true)
    }
    // Returns the new state, or None if it could not be read or set.
    pub fn toggle_engine(self) -> Option<bool> {
        let on = !yes(self.host, ENGINE_RUNNING, &self.id)?;
        let [a, b] = self.id;
        // SAFETY: script tick, live two-cell vehicle, value, instantly and
        // disableAutoStart. Auto start stays on so the accelerator still works.
        unsafe {
            self.host
                .natives()
                .call_void(SET_ENGINE, &[a, b, on as u64, 0, 0])
        }
        .then_some(on)
    }
    // True while the player stands on foot next to this (earlier driven) car.
    pub fn player_beside(self) -> bool {
        let h = self.host;
        let Some(ped) = get::<2>(h, PED, &[]) else {
            return false;
        };
        let ui = h.phone().state();
        if ped == [0, 0]
            || ui.open != 0
            || ui.flags & (PhoneState::FREE | PhoneState::HOME) != 0
            || yes(h, SEATED, &ped) != Some(false)
            || yes(h, EXISTS, &self.id) != Some(true)
        {
            return false;
        }
        let at = |id: Handle| {
            get::<2>(h, COORDS, &[id[0], id[1], 1])
                .map(|v| [v[0] as u32, (v[0] >> 32) as u32, v[1] as u32].map(f32::from_bits))
        };
        let (Some(a), Some(b)) = (at(ped), at(self.id)) else {
            return false;
        };
        let squared: f32 = a.iter().zip(b).map(|(a, b)| (a - b) * (a - b)).sum();
        squared <= TRUNK_REACH * TRUNK_REACH
    }
    // Returns true if the trunk was told to open, false if to close.
    pub fn toggle_trunk(self) -> Option<bool> {
        let [a, b] = self.id;
        let angle = get::<1>(self.host, DOOR_ANGLE, &[a, b, TRUNK])?;
        let open = f32::from_bits(angle[0] as u32) < 0.05;
        let n = self.host.natives();
        // SAFETY: script tick, live two-cell vehicle and door index. Opening
        // takes loose and instantly, closing takes instantly: all off.
        unsafe {
            if open {
                n.call_void(DOOR_OPEN, &[a, b, TRUNK, 0, 0])
            } else {
                n.call_void(DOOR_SHUT, &[a, b, TRUNK, 0])
            }
        }
        .then_some(open)
    }
    pub fn engine_running(self) -> Option<bool> {
        yes(self.host, ENGINE_RUNNING, &self.id)
    }
    pub fn engine_off(self) -> bool {
        yes(self.host, ENGINE_RUNNING, &self.id) == Some(false)
    }
    pub fn interaction(self, speed: Option<f32>) -> bool {
        // GET_ACTIVE_PROMPT_TEXT returns null when no prompt is active.
        // Never hold onto a script string or depend on localized text.
        speed.is_some_and(|v| {
            v < crate::controls::INTERACTION_SPEED
                && get::<1>(self.host, PROMPT, &[]).is_some_and(|text| text[0] != 0)
        })
    }
    pub fn shooting(self) -> bool {
        yes(self.host, SHOOTING, &self.ped).unwrap_or(false)
    }
    pub fn weapon(self) -> Option<WeaponState> {
        #[repr(align(16))]
        struct Weapon([u64; 2]);
        let [a, b] = self.ped;
        let mut out = Weapon([0; 2]);
        let ptr = out.0.as_mut_ptr() as u64;
        // SAFETY: script tick with a current player ped, synchronous write to
        // an aligned two-cell buffer which outlives the native call.
        let n = self.host.natives();
        let ok = unsafe { n.call::<1>(CURRENT_WEAPON, &[a, b, ptr, 0, 0]) };
        let selected = out.0[0] as u32;
        let held = get::<1>(self.host, HELD_WEAPON, &self.ped).map(|r| r[0] as u32);
        let fists = get::<1>(self.host, UNARMED_HASH, &self.ped)
            .map(|r| r[0] as u32)
            .filter(|v| *v != 0)
            .unwrap_or(UNARMED);
        // During entry GTA can report bare hands before it attaches the gun.
        let visible = get::<2>(self.host, WEAPON_ENTITY, &[a, b, 0])
            .is_some_and(|id| id != [0, 0] && yes(self.host, EXISTS, &id) == Some(true));
        if !visible && ok.is_none() && held.is_none() {
            return None;
        }
        let named = |w| w != 0 && w != UNARMED && w != fists;
        let armed =
            held.is_some_and(named) || (ok.is_some_and(|r| r[0] & 255 != 0) && named(selected));
        // A selected weapon may already be holstered. The entry animation can
        // also leave a visible weapon in hand despite a positive holster flag.
        let armed = armed && (visible || yes(self.host, HOLSTERED, &self.ped) != Some(true));
        Some(WeaponState {
            armed,
            visible,
            fists,
        })
    }
    pub fn select_fists(self, fists: u32) -> bool {
        let [a, b] = self.ped;
        // SAFETY: verified ped, weapon and five scalar options on the script thread.
        unsafe {
            self.host
                .natives()
                .call_void(SELECT_WEAPON, &[a, b, fists as u64, 1, 0, 0, 0, 0])
        }
    }
    pub fn holster_input(self) -> bool {
        yes(
            self.host,
            SET_CONTROL,
            &[0, TOGGLE_HOLSTER, u64::from(1f32.to_bits())],
        ) == Some(true)
    }
    pub fn model(self) -> Option<u64> {
        Some(get::<1>(self.host, MODEL, &self.id)?[0])
    }
    pub fn speed(self) -> Option<f32> {
        let speed = f32::from_bits(get::<1>(self.host, SPEED, &self.id)?[0] as u32);
        (0.0..500.0).contains(&speed).then_some(speed)
    }
    // Car::seat already requires the gameplay camera, focus and a road vehicle.
    pub fn camera_forward_speed(self) -> Option<f32> {
        let h = self.host;
        if self.phone_menu
            || yes(h, FIRST_PERSON, &[0, 0, 1])?
            || yes(h, CINEMATIC, &[])?
            || yes(h, AIMING, &[])?
            || yes(h, LOOK_BEHIND, &[])?
        {
            return None;
        }
        // GET_ENTITY_SPEED_VECTOR in local space. Packed y is forward speed.
        let [a, b] = self.id;
        let velocity = get::<2>(h, SPEED_VECTOR, &[a, b, 1])?;
        let forward = f32::from_bits((velocity[0] >> 32) as u32);
        (forward.is_finite() && forward.abs() < 500.).then_some(forward)
    }
    fn group(self, id: u64) -> Option<bool> {
        yes(self.host, GROUP, &[self.id[0], self.id[1], id])
    }
    pub fn condition(self) -> [Option<f32>; 2] {
        // GET_VEHICLE_ENGINE_HEALTH already returns 1 - relative damage.
        let engine = get::<1>(self.host, 0xBC4DDF7E6F240053, &self.id)
            .map(|r| f32::from_bits(r[0] as u32))
            .filter(|n| (0.0..=1.0).contains(n));
        let [a, b] = self.id;
        let mut capacity = u64::from(f32::NAN.to_bits());
        let mut level = capacity;
        // SAFETY: _GET_VEHICLE_PETROL_CAPACITY_AND_LEVEL, build 1.0.2.3.
        // Two-cell vehicle followed by two writable, aligned output slots.
        let ok = unsafe {
            self.host.natives().call_void(
                0x9D3825FF88C2ACF0,
                &[
                    a,
                    b,
                    std::ptr::addr_of_mut!(capacity) as u64,
                    std::ptr::addr_of_mut!(level) as u64,
                ],
            )
        };
        let (c, l) = (
            f32::from_bits(capacity as u32),
            f32::from_bits(level as u32),
        );
        let fuel =
            (ok && c.is_finite() && c > 0. && l.is_finite() && l >= 0.).then(|| (l / c).min(1.));
        [engine, fuel]
    }
    pub fn lights(self) -> Option<Light> {
        if self.group(HIGH_GROUP)? {
            Some(Light::High)
        } else if self.group(LOW_GROUP)? {
            Some(Light::Low)
        } else {
            Some(Light::Off)
        }
    }
    // The switches stay active between flashes even when the bulbs are dark.
    pub fn signal_sides(self) -> [Option<bool>; 2] {
        [self.group(LEFT_GROUP), self.group(RIGHT_GROUP)]
    }
    pub fn indicators(
        self,
        switches: [Option<bool>; 2],
        phase: &mut crate::signals::Signals,
        half: u32,
        fallback: u32,
    ) -> [bool; 2] {
        let sides = switches.map(Option::unwrap_or_default);
        let active = if sides[0] {
            Some(LEFT_GROUP)
        } else if sides[1] {
            Some(RIGHT_GROUP)
        } else {
            None
        };
        let flag = active.and_then(|id| yes(self.host, LAMP_FLAG, &[self.id[0], self.id[1], id]));
        let now = get::<1>(self.host, TIMER, &[]).map_or(fallback, |v| v[0] as u32);
        phase.sample(sides, flag, now, half)
    }
    // The title uses selector 2 for both driving beams, plus a separate
    // full-beam flag. SET_VEHICLE_LIGHTS alone only changes lamp groups.
    pub fn select_lights(self, from: Light, to: Light) -> bool {
        if from == to {
            return true;
        }
        let [a, b] = self.id;
        let n = self.host.natives();
        let on = to != Light::Off;
        // Don't disturb a manual selector on a beam-only change. Also cover
        // entering a car with its low beams already on in automatic mode.
        let set_mode = !on
            || from == Light::Off
            || get::<1>(self.host, GET_HEADLIGHT_STATE, &self.id) != Some([2]);
        // SAFETY: script tick, current two-cell vehicle, selector plus two
        // zero transition parameters, or vehicle plus a scalar full-beam flag.
        unsafe {
            if set_mode && !n.call_void(SET_HEADLIGHT_STATE, &[a, b, if on { 2 } else { 1 }, 0, 0])
            {
                return false;
            }
            if (from == Light::High) != (to == Light::High) {
                return n.call_void(HIGH, &[a, b, (to == Light::High) as u64]);
            }
        }
        true
    }
    // Same script-thread queries as the standalone camera test. No world
    // coordinates or entity IDs are saved in the diagnostic output.
    pub fn diagnostic_view(self) -> Option<crate::telemetry::View> {
        let unpack = |[xy, z]: [u64; 2]| [xy, xy >> 32, z].map(|v| f32::from_bits(v as u32));
        let h = self.host;
        let [a, b] = self.id;
        let [x, y, z] = unpack(get::<2>(h, COORDS, &[a, b, 1])?);
        let [fx, fy, _] = unpack(get::<2>(h, 0xA44F6468DBED263F, &self.id)?);
        let [cx, cy, cz] = unpack(get::<2>(h, 0x13D4BE90ACAD1FDA, &[])?);
        let fov = f32::from_bits(get::<1>(h, 0xE1AF7095FB508868, &[])?[0] as u32);
        let (dx, dy) = (x - cx, y - cy);
        let radius = dx.hypot(dy);
        let height = cz - z;
        if !(0.3..=1.1).contains(&fx.hypot(fy))
            || !(1.0..=35.).contains(&radius)
            || !(-10.0..=20.).contains(&height)
            || !fov.is_finite()
        {
            return None;
        }
        Some(crate::telemetry::View {
            yaw: fy.atan2(fx).to_degrees(),
            angle: (fx * dy - fy * dx).atan2(fx * dx + fy * dy).to_degrees(),
            radius,
            height,
            fov,
        })
    }

    pub fn diagnostic_clock(self) -> Option<u32> {
        get::<1>(self.host, TIMER, &[]).map(|[v]| v as u32)
    }
    pub fn clock(self, fallback: u32) -> u32 {
        self.diagnostic_clock().unwrap_or(fallback)
    }
    pub fn hazard_phase(self, lit: bool) -> bool {
        let [a, b] = self.id;
        // SAFETY: Verified light group ABI. Only override the two indicator
        // groups, leaving headlights, brakes and interior lighting alone.
        let n = self.host.natives();
        unsafe {
            n.call_void(SET_GROUP, &[a, b, LEFT_GROUP, lit as u64, 0, 0])
                && n.call_void(SET_GROUP, &[a, b, RIGHT_GROUP, lit as u64, 0, 0])
        }
    }
}
// Build 1.0.2.3 normally drives this group with signed throttle < -0.01.
// Override only the lights so a stationary car needs no synthetic throttle.
pub fn reverse_lamps(h: Host, id: Handle, on: bool) -> bool {
    const REVERSE: u64 = 0x6AD8E078;
    let [a, b] = id;
    let n = h.natives();
    if !on && yes(h, EXISTS, &id) != Some(true) {
        return false;
    }
    // SAFETY: script tick, current driver or validated previous vehicle.
    unsafe {
        if on {
            n.call_void(SET_GROUP, &[a, b, REVERSE, 1, 0, 0])
        } else {
            n.call_void(RELEASE_GROUP, &[a, b, REVERSE, 0, 0, 0])
        }
    }
}

pub fn hazard_switch(h: Host, id: Handle, on: bool) -> bool {
    // On exit we only have the previous identity. Validate it before use.
    if !on && yes(h, EXISTS, &id) != Some(true) {
        return false;
    }
    let [a, b] = id;
    let n = h.natives();
    let mut ok = true;
    // SAFETY: live vehicle on the script tick. Return both groups to the
    // vehicle's inputs even if one of the indicator calls failed.
    unsafe {
        for (side, group) in [(1, LEFT_GROUP), (0, RIGHT_GROUP)] {
            ok &= n.call_void(SIGNAL, &[a, b, side, on as u64]);
            if !on {
                ok &= n.call_void(SET_GROUP, &[a, b, group, 0, 0, 0]);
                ok &= n.call_void(RELEASE_GROUP, &[a, b, group, 0, 0, 0]);
            }
        }
    }
    ok
}
