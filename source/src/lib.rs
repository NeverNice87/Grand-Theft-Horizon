//! Grand Theft Horizon 1.0.1, single-player PengVIn 1.8, build 1.0.2.3.
mod bindings;
mod camera;
mod context;
mod controls;
mod drive;
mod game;
mod gear;
mod hud;
mod ignition;
mod odometer;
mod phone_app;
mod phone_focus;
mod selector;
mod share;
mod signals;
mod steering;
mod telemetry;
#[cfg(test)]
mod tests;
use controls::{Cmd, Controls, Settings};
use game::{Car, Handle, Seat};
use gear::Transmission;
use hud::Hud;
use pengvin_mod::{
    Host, LogLevel, NativeMod,
    actions::{ActionId, KeyChord},
    config::ConfigId,
    declare_mod,
    input::*,
    overlay::Overlay,
};
use std::sync::{
    LazyLock, Mutex, MutexGuard, OnceLock,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::Instant;

static START: LazyLock<Instant> = LazyLock::new(Instant::now);
fn ms() -> u64 {
    START.elapsed().as_millis() as u64
}
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy)]
struct Options {
    progressive: ConfigId,
    sensitivity: ConfigId,
    bikes: ConfigId,
    camera_lag: ConfigId,
    reverse_camera_lag: ConfigId,
    auto_return_speed: ConfigId,
    camera_return_speed: ConfigId,
    manual: ConfigId,
    vanilla_share: ConfigId,
    custom: ConfigId,
    holster: ConfigId,

    hold: ConfigId,
    bindings: bindings::Ids,
    hud: ConfigId,
    mph: ConfigId,
    racing: ConfigId,
    scale: ConfigId,
    enabled: ConfigId,
}
impl Options {
    fn register(h: Host) -> Result<Self, String> {
        let c = h.config();
        let flag = |name: &str, label: &str, desc: &str, default: bool| {
            c.register_bool(name, label, desc, default, None, 0)
                .ok_or_else(|| format!("Missing setting {name}"))
        };
        Ok(Self {
            enabled: flag(
                "active",
                "Enable Grand Theft Horizon",
                "Adjustable chase cam, steering, manual shifting and two HUDs.",
                true,
            )?,
            progressive: flag(
                "progressive",
                "Progressive steering",
                "Small stick movements give finer control in fast turns.",
                true,
            )?,
            sensitivity: c
                .register_int(
                    "sensitivity",
                    "Steering sensitivity",
                    "Lower softens center response. Full travel still gives 100%.",
                    4,
                    1,
                    10,
                    1,
                    None,
                    0,
                )
                .ok_or("sensitivity")?,
            bikes: flag(
                "motorcycles",
                "Apply steering to motorcycles",
                "Use the same steering sensitivity on motorcycles.",
                false,
            )?,
            camera_lag: c
                .register_int(
                    "camera_lag",
                    "Camera swing in turns",
                    "0 locks the view. Try 3 for turns or 10 for GTA.",
                    3,
                    0,
                    camera::STOCK,
                    1,
                    None,
                    0,
                )
                .ok_or("camera_lag")?,
            reverse_camera_lag: c
                .register_int(
                    "reverse_camera_lag",
                    "Camera swing in reverse",
                    "Lower levels limit swing in reverse. 10 keeps GTA.",
                    6,
                    1,
                    camera::STOCK,
                    1,
                    None,
                    0,
                )
                .ok_or("reverse_camera_lag")?,
            auto_return_speed: flag(
                "auto_return_speed",
                "Auto camera return speed",
                "Match return speed to forward swing. Turn off to set it below.",
                true,
            )?,
            camera_return_speed: c
                .register_int(
                    "camera_return_speed",
                    "Camera return speed",
                    "With auto return speed off, 1 is slowest and 10 fastest.",
                    4,
                    1,
                    10,
                    1,
                    None,
                    0,
                )
                .ok_or("camera_return_speed")?,
            manual: flag(
                "manual",
                "Transmission (Manual / Auto)",
                "In-game keys: Settings → PengVIn → Mods → Grand Theft Horizon → Hotkeys",
                true,
            )?,
            custom: flag(
                "custom_controls",
                "Custom driving controls",
                "Off keeps Vanilla controls and allows manual shifting.",
                true,
            )?,
            vanilla_share: flag(
                "vanilla_share",
                "Xbox Share in Vanilla",
                "Turn off to free Share in Vanilla. Custom stays unchanged.",
                true,
            )?,
            holster: flag(
                "holster_on_entry",
                "Holster weapon on entry",
                "Put your weapon away when entering a vehicle.",
                true,
            )?,
            hold: c
                .register_int(
                    "hold_ms",
                    "Hold threshold (ms)",
                    "Time to hold for actions such as refueling with X.",
                    250,
                    180,
                    500,
                    10,
                    None,
                    0,
                )
                .ok_or("hold")?,
            bindings: bindings::Ids::register(h)?,
            hud: flag(
                "hud",
                "Show speedometer",
                "Show speed, gear, engine RPM, turn signals and headlights.",
                true,
            )?,
            racing: flag("racing_hud", "Racing HUD", "Choose Racing or Classic. The HUD shortcut works in Custom.", true)?,
            mph: flag("mph", "Show speed in mph", "Turn off to show km/h.", true)?,
            scale: c
                .register_float(
                    "hud_scale",
                    "Speedometer size",
                    "",
                    1.,
                    0.6,
                    1.8,
                    0.1,
                    None,
                    0,
                )
                .ok_or("scale")?,
        })
    }
    fn settings(&self, h: Host, custom: bool) -> Settings {
        let c = h.config();
        Settings {
            custom,
            lights: custom,
            indicators: custom,
            hold: c.get_int(self.hold).clamp(180, 500) as u64,
            invert: false,
            layout: bindings::DEFAULT,
            prefer: c.get_bool(self.manual),
        }
    }
}
#[derive(Default)]
struct DisplayState {
    car: Option<(Handle, Handle)>,
    // Last driven car, for its trunk after getting out.
    own: Option<Car>,
    hazard: Option<u32>,
    reverse_car: Option<Handle>,
    tracking: camera::CameraView,
    workshop_paused: bool,
    entry: Option<context::Entry>,
    phase: signals::Signals,
    hud: Hud,
    trip: hud::Trip,
    ignition: ignition::Ignition,
    light_time: u64,

    next_read: u64,
    next_condition: u64,
    gearbox_status: Option<bool>,
    was_manual: bool,
}
fn trunk(h: Host, car: Car) {
    if car.toggle_trunk().is_none() {
        h.log(
            LogLevel::Warn,
            "Grand Theft Horizon: Trunk control unavailable.",
        );
    }
}
impl DisplayState {
    fn set_reverse_car(&mut self, h: Host, wanted: Option<Handle>) {
        if self.reverse_car == wanted {
            return;
        }
        if let Some(old) = self.reverse_car.take() {
            game::reverse_lamps(h, old, false);
        }
        if let Some(id) = wanted && game::reverse_lamps(h, id, true) {
            self.reverse_car = Some(id);
        }
    }
    fn stop_hazard(&mut self, h: Host) {
        if self.hazard.take().is_some()
            && let Some((id, _)) = self.car
        {
            if !game::hazard_switch(h, id, false) {
                h.log(
                    LogLevel::Warn,
                    "Grand Theft Horizon: Could not reset hazard lights.",
                );
            }
            self.phase = signals::Signals::default();
        }
    }
}
struct GrandTheftHorizon {
    steering: steering::Steering,
    external_until: AtomicU64,
    subscription: AtomicU64,
    host: Host,
    options: OnceLock<Options>,
    panel: OnceLock<std::sync::Arc<phone_app::Panel>>,
    mouse_look: AtomicBool,
    camera_confirmed: AtomicBool,
    key_shift: Mutex<i32>,
    toggle: AtomicBool,
    controls: Mutex<Controls>,
    layout: Mutex<bindings::Cache>,
    share: Mutex<share::Share>,
    gear: Transmission,
    follow: camera::Follow,
    trial: drive::Trial,
    garage: Mutex<odometer::Garage>,
    plate_lookup: OnceLock<usize>,
    phone_focus: phone_focus::PhoneFocus,
    workshop: context::Workshop,
    display: Mutex<DisplayState>,
    published: Mutex<Hud>,
    tach: Mutex<hud::Tach>,
}
impl GrandTheftHorizon {
    fn suspended(&self, now: u64) -> bool {
        now < self.external_until.load(Ordering::Acquire)
    }
}

// An optional external camera can request a clear frame. The lease expires
// even if the other mod disappears before it sends its closing event.
unsafe extern "C" fn external_camera(
    user: usize,
    _: pengvin_mod::Utf8,
    payload: pengvin_mod::Utf8,
) {
    if user == 0 {
        return;
    }
    // SAFETY: the SDK pins the subscriber through unsubscribe. The bus
    // provides the payload for the duration of this synchronous call.
    let (m, value) = unsafe { (&*(user as *const GrandTheftHorizon), payload.text(5)) };
    match value {
        Some("true") => {
            let now = ms();
            if m.external_until.swap(now + 750, Ordering::AcqRel) <= now {
                m.follow.suspend();
            }
        }
        Some("false") => m.external_until.store(0, Ordering::Release),
        _ => {}
    }
}

unsafe extern "C" fn toggle(user: usize, _id: ActionId) {
    if user != 0 {
        // SAFETY: pinned by the SDK, the action is delivered on the script tick.
        unsafe { &*(user as *const GrandTheftHorizon) }
            .toggle
            .fetch_xor(true, Ordering::Relaxed);
    }
}
unsafe extern "C" fn downshift(user: usize, _: ActionId) {
    // SAFETY: pinned mod instance registered with this action.
    let app = unsafe { &*(user as *const GrandTheftHorizon) };
    *lock(&app.key_shift) -= 1;
}
unsafe extern "C" fn upshift(user: usize, _: ActionId) {
    // SAFETY: pinned mod instance registered with this action.
    let app = unsafe { &*(user as *const GrandTheftHorizon) };
    *lock(&app.key_shift) += 1;
}
unsafe extern "C" fn airport(user: usize, _id: ActionId) {
    if user != 0 {
        // SAFETY: pinned by the SDK, same script action contract as F6.
        let app = unsafe { &*(user as *const GrandTheftHorizon) };
        app.trial.cancel();
        app.trial.button.store(true, Ordering::Release);
    }
}
fn using_keys(h: Host) -> bool {
    let m = h.raw().input_more;
    // SAFETY: host-pinned input context. Mouse movement alone never changes modes.
    let buttons = unsafe { (m.mouse_buttons)(m.ctx) };
    buttons & (MOUSE_LEFT | MOUSE_RIGHT) != 0
        || [VK_W, VK_A, VK_S, VK_D]
            .iter()
            .any(|k| h.input().is_key_down(*k))
}

impl NativeMod for GrandTheftHorizon {
    const HAS_KEY_LISTENER: bool = true;
    const HAS_MOUSE_LISTENER: bool = true;
    const HAS_GAMEPAD_LISTENER: bool = true;
    const HAS_OVERLAY: bool = true;
    fn init(host: Host) -> Result<Self, String> {
        if host.title_timestamp() != 0x6af783d4
            || host.title_image_size() != 0x0b06d000
            || host.title_base() == 0
        {
            return Err("Grand Theft Horizon requires game build 1.0.2.3".into());
        }
        Ok(Self {
            host,
            options: OnceLock::new(),
            panel: OnceLock::new(),
            steering: Default::default(),
            external_until: 0.into(),
            subscription: 0.into(),
            mouse_look: false.into(),
            camera_confirmed: false.into(),
            key_shift: Mutex::default(),
            toggle: false.into(),
            controls: Mutex::default(),
            layout: Mutex::default(),
            share: Mutex::default(),
            gear: Transmission::new(host),
            follow: camera::Follow::new(host),
            trial: Default::default(),
            garage: Mutex::default(),
            plate_lookup: OnceLock::new(),
            phone_focus: Default::default(),
            workshop: context::Workshop::default(),
            display: Mutex::default(),
            published: Mutex::default(),
            tach: Mutex::default(),
        })
    }
    fn register(&self, h: Host) -> Result<(), String> {
        self.options
            .set(Options::register(h)?)
            .map_err(|_| "Settings already registered")?;
        h.actions()
            .action("toggle_controller", "Switch transmission mode")
            .description("Switch between manual and automatic shifting while driving.")
            .default_key(KeyChord::key(VK_F6))
            .consume(false)
            .on_trigger(toggle, std::ptr::from_ref(self) as usize)
            .ok_or("F6")?;
        for (id, label, key, callback) in [
            ("shift_down", "Shift down", VK_OEM_COMMA, downshift as pengvin_mod::actions::ActionFn),
            ("shift_up", "Shift up", VK_OEM_PERIOD, upshift),
        ] {
            h.actions().action(id, label)
                .description("Manual driving only. Choose a key unused by the game.")
                .default_key(KeyChord::key(key))
                .consume(false)
                .on_trigger(callback, std::ptr::from_ref(self) as usize)
                .ok_or(label)?;
        }
        if h.actions()
            .action("airport_compare", "Camera comparison drive")
            .description("Start at rest in an empty area. First Vanilla, then your setting. Press again to abort.")
            .default_key(KeyChord::new(VK_F8, MOD_CTRL))
            .consume(true)
            .on_trigger(airport, std::ptr::from_ref(self) as usize)
            .is_none()
        {
            h.log(LogLevel::Warn, "GTH camera comparison shortcut unavailable.");
        }
        let file = std::path::Path::new(h.data_dir()).join("odometer.txt");
        if !lock(&self.garage).load(file) {
            h.log(
                LogLevel::Warn,
                "Grand Theft Horizon: odometer.txt is unreadable. It is left unchanged.",
            );
        }
        if let Some(panel) = phone_app::register(h, *self.options.get().unwrap()) {
            let _ = self.panel.set(panel);
        }
        self.workshop.register(h);
        self.phone_focus.register(h);
        let handle = h.events().subscribe(
            "foto-mode:active",
            external_camera,
            std::ptr::from_ref(self) as usize,
        );
        self.subscription
            .store(handle.unwrap_or(0), Ordering::Relaxed);
        let ok = self.gear.register();
        if let Some(lookup) = self.gear.plate_lookup() {
            let _ = self.plate_lookup.set(lookup);
        } else {
            h.log(
                LogLevel::Warn,
                "Grand Theft Horizon: Number plates unavailable. No odometer.",
            );
        }
        if self.follow.register() {
            h.log(
                LogLevel::Info,
                "Grand Theft Horizon: Registered both vehicle cameras for swing limits.",
            );
        } else {
            h.log(
                LogLevel::Warn,
                "Grand Theft Horizon: Camera check failed. Using the GTA camera.",
            );
        }
        h.log(if ok{LogLevel::Info}else{LogLevel::Warn},if ok{
            concat!("Grand Theft Horizon ", env!("CARGO_PKG_VERSION"), " ready. Transmission controls registered.")
        }else{"Grand Theft Horizon: Transmission controls unavailable. Only lights, turn signals and speed are available."});
        Ok(())
    }
    fn on_key(&self, vk: u8, down: bool, _repeats: u16, _modifiers: u8) -> bool {
        if down && !matches!(vk, VK_CONTROL | 0xa2 | 0xa3 | VK_F8) {
            self.trial.cancel();
        }
        false
    }
    fn on_mouse(&self, buttons: u8, dx: i32, dy: i32, wheel: i32) -> bool {
        if dx != 0 || dy != 0 || buttons != 0 || wheel != 0 {
            self.trial.cancel();
        }
        if self.suspended(ms()) {
            return false;
        }
        if dx != 0 || dy != 0 || buttons & MOUSE_RIGHT as u8 != 0 {
            self.mouse_look.store(true, Ordering::Relaxed);
        }
        false
    }
    fn on_gamepad(&self, slot: u32, connected: bool, pad: &mut Pad) -> u32 {
        if slot != 0 { return 0; }
        if self.suspended(ms()) {
            self.trial.cancel();
            return 0;
        }
        let raw = *pad;
        let was = pad.buttons;
        if let Some(panel) = self.panel.get() {
            pad.buttons &= !panel.shoulders(if connected { was } else { 0 });
        }
        if connected {
            self.steering.apply(pad, ms());
        }
        self.trial.filter(raw, connected, pad, ms());
        lock(&self.controls).filter(pad, connected, ms());
        was & !pad.buttons
    }
    fn tick(&self, frame: u32, _dt: f64, ready: bool) {
        if let Some(panel) = self.panel.get() {
            panel.apply_pages();
        }
        let now = ms();
        let h = self.host;
        let Some(o) = self.options.get() else { return };
        let cfg = h.config();
        let key_shift = std::mem::take(&mut *lock(&self.key_shift));
        let f6 = self.toggle.swap(false, Ordering::Relaxed);
        let enabled = cfg.get_bool(o.enabled);
        let custom = cfg.get_bool(o.custom);
        let layout = lock(&self.layout).update(o.bindings, h, now);
        let seat = Car::seat(h, ready && enabled, &self.phone_focus, now);
        let speed = match seat {
            Some(Seat::Driver(car)) => car.speed(),
            _ => None,
        };
        let shop = self.workshop.check(&seat, speed, now);
        let external = self.suspended(now);
        let aside = shop || external;
        let Some(Seat::Driver(car)) = seat.filter(|_| !aside) else {
            self.trial.tick(h, &self.follow, None, now, frame);
            lock(&self.share).reset();
            self.steering.reset();
            {
                let mut c = lock(&self.controls);
                let current = Settings {
                    custom,
                    layout,
                    ..c.config
                };
                c.refresh(None, now, current, false);
            }
            self.gear.prepare(None, now, None);
            let mut d = lock(&self.display);
            if ready && h.natives().on_script_thread() {
                d.set_reverse_car(h, None);
            }
            if matches!(seat, Some(Seat::Outside)) {
                d.stop_hazard(h);
                d.car = None;
            } else if !enabled && ready && h.natives().on_script_thread() {
                d.stop_hazard(h);
            }
            if custom
                && matches!(seat, Some(Seat::Outside))
                && let Some(own) = d.own
                && own.player_beside()
            {
                let mut c = lock(&self.controls);
                c.allow_foot_trunk(now);
                if c.take_foot_trunk() {
                    drop(c);
                    trunk(h, own);
                }
            } else {
                lock(&self.controls).take_foot_trunk();
            }
            d.hud = Hud::default();
            d.trip.pause();
            {
                let mut garage = lock(&self.garage);
                if garage.current.take().is_some() {
                    garage.flush();
                }
            }
            *lock(&self.published) = d.hud;
            d.next_read = 0;
            d.next_condition = 0;
            d.light_time = 0;
            self.follow.suspend();
            if aside || !enabled || matches!(seat, Some(Seat::Outside | Seat::Fade)) {
                d.tracking.release();
            }
            if external {
                return;
            }
            d.entry = None;
            if shop {
                if !d.workshop_paused {
                    h.log(
                        LogLevel::Info,
                        "Grand Theft Horizon: GTA has vehicle control. Speedometer and driving controls paused.",
                    );
                    d.workshop_paused = true;
                }
                d.stop_hazard(h);
            }

            return;
        };
        let sensitivity = if cfg.get_bool(o.progressive) {
            cfg.get_int(o.sensitivity)
        } else {
            10
        };
        self.steering
            .update(car, sensitivity, cfg.get_bool(o.bikes), now);
        // Merge simultaneous keyboard and pad requests. Never write config in
        // the input callback or while holding the controller lock.
        let guide = if !car.phone_menu
            && !self.workshop.list_open()
            && h.input().window_focused()
            && h.input().pad_vendor(0) == PadVendor::Xbox
        {
            let input = h.raw().input_more;
            // SAFETY: host-owned input table, valid throughout the script tick.
            // Some(false) still allows Share in Vanilla, without reading Guide.
            Some(custom && unsafe { (input.pad_extras)(input.ctx, 0) } & PAD_EXTRA_GUIDE != 0)
        } else {
            None
        };
        let ((guide_pressed, share_allowed), view) = {
            let mut c = lock(&self.controls);
            // Drop an unfinished press across a live layout change.
            let guide = guide.filter(|_| c.config.custom == custom);
            (
                c.xbox_shortcuts(car.id, now, guide),
                c.take_view(car.id, now),
            )
        };
        let press = if share_allowed && (custom || cfg.get_bool(o.vanilla_share)) {
            lock(&self.share).read(now, cfg.get_int(o.hold).clamp(180, 500) as u64)
        } else {
            lock(&self.share).reset();
            None
        };
        let [power, mode, hud, trunk_pressed] = if car.phone_menu {
            [false; 4]
        } else {
            layout.shortcuts(custom, guide_pressed, press, view)
        };
        if hud && cfg.get_bool(o.hud) && !cfg.set_bool(o.racing, !cfg.get_bool(o.racing)) {
            h.log(
                LogLevel::Warn,
                "Grand Theft Horizon: Could not save HUD style.",
            );
        }
        let target = self.gear.identify(car.id);
        let reading = self.gear.prepare(target, now, speed);
        let shift_ok = reading.is_some_and(|g| g.can_shift);
        let toggle = (f6 || mode) && !car.phone_menu;
        if toggle {
            let on = !cfg.get_bool(o.manual);
            if !cfg.set_bool(o.manual, on) {
                h.log(
                    LogLevel::Warn,
                    "Grand Theft Horizon: Could not save transmission mode",
                );
            }
        }
        let mut options = o.settings(h, custom);
        if custom {
            options.layout = layout;
        }
        let keyboard = using_keys(h);
        let interaction = car.interaction(speed);
        let phone_b = self.phone_focus.button(h, car.phone, car.phone_menu);
        let keyboard_exit = h.input().is_key_down(VK_ESCAPE) || h.input().is_key_down(VK_RETURN);
        let (manual, mut cmds, (lt, rt), handbrake, pad_look, weapon_input, axes) = {
            let mut c = lock(&self.controls);
            c.refresh(Some(car.id), now, options, shift_ok);
            c.phone_focus(now, car.phone, car.phone_menu);
            c.phone_b = phone_b;
            // A phone prompt can also set the generic interaction text.
            // Keep the normal stationary hold path available for refuelling.
            c.interaction(
                interaction && !(car.phone && !car.phone_menu && options.prefer),
                speed,
            );
            c.list_menu(self.workshop.list_open(), keyboard_exit);
            let manual = c.manual(now);
            let mut cmds = c.drain();
            let (mut lt, mut rt) = c.take_triggers();
            let mut axes = c.hud_axes();
            let mut handbrake = c.handbrake(now);
            if manual && !c.menu(now) && !keyboard_exit {
                if key_shift != 0 && !toggle {
                    cmds.push_back(Cmd::Shift(key_shift));
                }
                let keys = h.input();
                if keys.is_key_down(VK_W) { rt = 1.; }
                if keys.is_key_down(VK_S) { lt = 1.; }
                handbrake |= keys.is_key_down(VK_SPACE);
                axes[0] = rt;
                axes[1] = lt;
                let steer = keys.is_key_down(VK_D) as i32 - keys.is_key_down(VK_A) as i32;
                if steer != 0 { axes[2] = steer as f32; }
            }
            (manual, cmds, (lt, rt), handbrake, c.take_camera_input(now), c.weapon_input(now), axes)
        };
        let delta = cmds
            .iter()
            .map(|cmd| if let Cmd::Shift(n) = cmd { *n } else { 0 })
            .sum();
        let (read, routed, reverse_lamps) = self.gear.sync(
            target,
            now,
            manual,
            selector::Input {
                lt,
                rt,
                handbrake,
                speed,
                delta,
                motorcycle: car.motorcycle,
                engine_off: manual && car.engine_off(),
            },
        );
        lock(&self.controls).route_pedals(now, routed);
        let mut d = lock(&self.display);
        if d.workshop_paused {
            h.log(
                LogLevel::Info,
                "Grand Theft Horizon: Driving controls resumed.",
            );
            d.workshop_paused = false;
        }
        if d.car != Some((car.id, car.ped)) {
            d.stop_hazard(h);
            d.set_reverse_car(h, None);
            *d = DisplayState {
                car: Some((car.id, car.ped)),
                ..Default::default()
            };
            if custom && cfg.get_bool(o.holster) {
                d.entry = Some(context::Entry::new(car.clock(now as u32)));
            }
            h.log(
                LogLevel::Info,
                if target.is_some() {
                    "Grand Theft Horizon: Driver and transmission detected."
                } else {
                    "Grand Theft Horizon: Driver detected. No compatible transmission found."
                },
            );
        }
        d.set_reverse_car(h, reverse_lamps.then_some(car.id));
        d.own = (!car.motorcycle).then_some(car);
        if let Some(entry) = &mut d.entry {
            let input = h.raw().input_more;
            // SAFETY: SDK-owned input context. Do not interrupt a deliberate draw.
            let buttons = unsafe { (input.mouse_buttons)(input.ctx) };
            let cancel = !custom
                || !cfg.get_bool(o.holster)
                || car.phone
                || weapon_input
                || buttons & (MOUSE_LEFT | MOUSE_RIGHT) != 0;
            if !entry.pending(h, car, car.clock(now as u32), cancel) {
                d.entry = None;
            }
        }
        let level = cfg.get_int(o.camera_lag).clamp(0, camera::STOCK);
        let reverse_level = cfg.get_int(o.reverse_camera_lag).clamp(1, camera::STOCK);
        let looking = self.mouse_look.swap(false, Ordering::Relaxed) || pad_look;
        if looking || car.phone_menu {
            d.tracking.free_look(now);
        }
        let forward = if (level < camera::STOCK || reverse_level < camera::STOCK)
            && speed.is_some() && target.is_some()
        {
            car.camera_forward_speed()
        } else {
            None
        };
        let return_speed = if cfg.get_bool(o.auto_return_speed) {
            camera::auto_return_speed(level)
        } else {
            cfg.get_int(o.camera_return_speed)
        };
        let clock = car.diagnostic_clock();
        let vanilla = self.trial.tick(h, &self.follow, Some(drive::Driver {
            car, level, return_speed, speed, forward, clock,
            automatic: !options.prefer && !manual && !toggle,
            clear: !keyboard && !keyboard_exit && !looking && !handbrake
                && !self.workshop.list_open() && !h.input().is_key_down(VK_SPACE)
                && !guide_pressed && press.is_none() && !power && !trunk_pressed,
        }), now, frame);
        if vanilla && let Some(t) = target {
            d.tracking.release();
            self.follow.observe(t, now);
        } else if let (Some(total_speed), Some(t), Some(forward)) = (speed, target, forward) {
            let direction = if looking {
                None
            } else {
                d.tracking.track_motion(
                    now,
                    forward,
                    total_speed,
                    read.fresh(now) && read.gear == 0,
                    level < camera::STOCK && reverse_level < camera::STOCK,
                )
            };
            match direction {
                Some(dir @ camera::Direction::Forward) if level < camera::STOCK => {
                    self.follow.update(t, dir, level, return_speed, now)
                }
                Some(dir @ camera::Direction::Reverse { .. }) if reverse_level < camera::STOCK => {
                    self.follow
                        .update(t, dir, reverse_level, camera::DEFAULT_RETURN, now)
                }
                _ => self.follow.yield_to_game(t, now, d.tracking.in_free_look()),
            }
        } else {
            d.tracking.release();
            self.follow.suspend();
        }
        if !self.camera_confirmed.load(Ordering::Relaxed)
            && self.follow.applied.load(Ordering::Relaxed)
            && !self.camera_confirmed.swap(true, Ordering::Relaxed)
        {
            h.log(
                LogLevel::Info,
                "Grand Theft Horizon: Camera swing limit applied.",
            );
        }
        if read.fresh(now) && d.gearbox_status != Some(read.can_shift) {
            d.gearbox_status = Some(read.can_shift);
            h.log(
                LogLevel::Info,
                &format!(
                    "Grand Theft Horizon: {} forward gears, shifting available={}",
                    read.top, read.can_shift
                ),
            );
        }
        if manual != d.was_manual {
            d.was_manual = manual;
            h.log(
                LogLevel::Info,
                if manual {
                    "Grand Theft Horizon: manual"
                } else {
                    "Grand Theft Horizon: automatic"
                },
            );
        }
        if !options.indicators {
            d.stop_hazard(h);
        }

        while let Some(cmd) = cmds.pop_front() {
            match cmd {
                Cmd::Shift(_) | Cmd::RollingDownshift => {}
                Cmd::Trunk if car.motorcycle => {}
                Cmd::Trunk => trunk(h, car),
                Cmd::Hazard | Cmd::EndHazard => {
                    if d.hazard.is_some() {
                        d.stop_hazard(h);
                    } else if cmd == Cmd::Hazard && options.indicators {
                        d.hazard = Some(car.clock(now as u32));
                        game::hazard_switch(h, car.id, true);
                    }
                }
                Cmd::ReleaseLights => {
                    d.light_time = 0;
                }
                Cmd::Power | Cmd::Beam => {
                    let current = if now < d.light_time {
                        d.hud.light
                    } else {
                        car.lights()
                    };
                    if let Some(light) = current {
                        let to = light.next(cmd == Cmd::Beam);
                        if light == to {
                            continue;
                        }
                        if car.select_lights(light, to) {
                            d.hud.light = Some(to);
                            // Cache the target for quick taps. This never delays the command.
                            d.light_time = now + 60;
                        } else {
                            d.light_time = 0;
                            h.log(
                                LogLevel::Warn,
                                "Grand Theft Horizon: Headlight controls unavailable",
                            );
                        }
                    } else {
                        h.log(
                            LogLevel::Warn,
                            "Grand Theft Horizon: Headlight status unavailable",
                        );
                    }
                }
            }
        }
        if trunk_pressed && !car.motorcycle {
            trunk(h, car);
        }
        if power && car.toggle_engine().is_none() {
            h.log(
                LogLevel::Warn,
                "Grand Theft Horizon: Engine control unavailable.",
            );
        }
        // Drive the vehicle even with the HUD hidden. The arrows use
        // exactly the same phase, without an additional fallback timer.
        const FLASH_PHASE_MS: u32 = 400;
        let mut hazard_arrows = None;
        if let Some(start) = d.hazard {
            let elapsed = car.clock(now as u32).wrapping_sub(start);
            let lit = (elapsed / FLASH_PHASE_MS).is_multiple_of(2);
            if car.hazard_phase(lit) {
                hazard_arrows = Some([lit; 2]);
            } else {
                d.stop_hazard(h);
                h.log(
                    LogLevel::Warn,
                    "Grand Theft Horizon: Hazard lights unavailable.",
                );
            }
        }
        let key = self
            .plate_lookup
            .get()
            .and_then(|f| self.gear.plate(car.id, *f))
            .zip(car.model())
            .map(|(plate, model)| (model, plate));
        let before = d.trip.meters;
        d.trip.update(clock.unwrap_or(now as u32), speed);
        let odometer = {
            let mut garage = lock(&self.garage);
            if garage.current != key {
                garage.flush();
                garage.current = key;
            }
            garage.add(d.trip.meters - before);
            garage.meters()
        };
        let show = cfg.get_bool(o.hud);
        let mut gauges = read;
        // Cosmetic only. Never infer the transmission mode from the gear count.
        let skip_start_flare = !car.motorcycle && (1..=2).contains(&read.top);
        d.ignition
            .apply(now, car.engine_running(), skip_start_flare, &mut gauges);
        let switches = if hazard_arrows.is_none() && (show || options.indicators) {
            car.signal_sides()
        } else {
            [None; 2]
        };
        {
            let mut c = lock(&self.controls);
            c.set_hazards(d.hazard.is_some());
            if options.indicators {
                c.observe_signals(switches, now);
            }
        }
        if show && now >= d.next_read && now >= d.light_time {
            d.next_read = now + 85;
            d.hud.light = car.lights();
        }
        if !show {
            d.hud.scale = 0.;
            *lock(&self.published) = d.hud;
            return;
        }
        d.hud.scale = cfg.get_float(o.scale).clamp(0.6, 1.8) as f32;
        d.hud.stamp = now;
        if now >= d.next_condition {
            d.next_condition = now + 250;
            d.hud.condition = car.condition();
        }
        if read.fresh(now) && d.hud.read.fresh(now) && read.gear != d.hud.read.gear {
            d.hud.shift = Some((now, d.hud.read.gear));
        }
        d.hud.read = gauges;
        d.hud.vehicle = car.id;
        // Show the saved mode even while the game temporarily controls the gearbox.
        d.hud.manual = options.prefer;
        d.hud.speed_mps = speed;
        d.hud.mph = cfg.get_bool(o.mph);
        d.hud.racing = cfg.get_bool(o.racing);
        d.hud.axes = axes;
        d.hud.odo_m = odometer;
        d.hud.arrows = hazard_arrows
            .unwrap_or_else(|| car.indicators(switches, &mut d.phase, FLASH_PHASE_MS, now as u32));
        // Publish only the finished frame. Rendering never waits on game calls.
        *lock(&self.published) = d.hud;
    }
    fn overlay(&self, s: &Overlay) {
        if self.suspended(ms()) {
            return;
        }
        let mut hud = *lock(&self.published);
        let now = ms();
        lock(&self.tach).animate(&mut hud, now);
        hud.draw(s, now);
        self.trial.overlay(s);
    }
    fn shutdown(&self) {
        if self.host.natives().on_script_thread() {
            lock(&self.display).set_reverse_car(self.host, None);
        }
        self.trial.shutdown(self.host, &self.follow);
        lock(&self.garage).flush();
        let handle = self.subscription.swap(0, Ordering::Relaxed);
        if handle != 0 {
            self.host.events().unsubscribe(handle);
        }
        self.follow.suspend();
        self.phone_focus.shutdown(self.host);
        self.workshop.shutdown(self.host);
    }
}
declare_mod!(GrandTheftHorizon);
