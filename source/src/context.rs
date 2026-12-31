//! Driver transitions during interior changes and fades.
use crate::game::{Car, Seat};
use pengvin_mod::{Host, LogLevel, native_watch::NativeWatchDesc};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

const SHOP_TOGGLED: u64 = 0x1AA4540B8F029320;
const LIST_OPEN: u64 = 0x99E3B31A96BBCDB7; // HUD::_OPEN_LIST_MENU_AT_COORDS
const LIST_CLOSE: u64 = 0x147BAA06E0592E15; // HUD::_CLOSE_LIST_MENU

#[derive(Default)]
pub struct Workshop {
    watches: [AtomicU64; 3],
    open: AtomicBool,
    list_open: AtomicBool,
    resume_at: AtomicU64,
    exit_until: AtomicU64,
}

unsafe extern "C" fn shop_event(
    user: usize,
    hash: u64,
    args: *const u64,
    count: u32,
    _: *const u64,
) {
    if user == 0 {
        return;
    }
    // SAFETY: the SDK pins the instance until unwatch returns.
    let shop = unsafe { &*(user as *const Workshop) };
    match hash {
        LIST_OPEN | LIST_CLOSE => shop.list_open.store(hash == LIST_OPEN, Relaxed),
        SHOP_TOGGLED if count > 0 && !args.is_null() => {
            // SAFETY: the shop event supplies a boolean as its first argument.
            shop.open.store(unsafe { *args as u32 != 0 }, Relaxed);
        }
        _ => {}
    }
}

impl Workshop {
    pub fn register(&self, h: Host) {
        let api = h.raw().native_watch;
        for (slot, hash) in self
            .watches
            .iter()
            .zip([SHOP_TOGGLED, LIST_CLOSE, LIST_OPEN])
        {
            let desc = NativeWatchDesc {
                size: size_of::<NativeWatchDesc>() as u32,
                hash,
                pre: None,
                post: Some(shop_event),
                user: std::ptr::from_ref(self) as usize,
            };
            // SAFETY: descriptor borrowed only during registration. Observe the
            // script event after GTA has processed it, never intercept the call.
            let handle = unsafe { (api.watch)(api.ctx, &desc) };
            slot.store(handle, Relaxed);
            if handle == 0 && hash == LIST_CLOSE {
                // Never enable an open event without its matching close event.
                break;
            }
            if handle == 0 && hash == SHOP_TOGGLED {
                h.log(
                    LogLevel::Warn,
                    "Grand Theft Horizon: Shop menu signal unavailable. Checking stopped cars.",
                );
            }
        }
    }

    pub fn list_open(&self) -> bool {
        self.list_open.load(Relaxed)
    }

    pub fn shutdown(&self, h: Host) {
        for slot in self.watches.iter().rev() {
            let handle = slot.swap(0, Relaxed);
            if handle != 0 {
                let api = h.raw().native_watch;
                // SAFETY: the same SDK instance issued this handle to register.
                unsafe { (api.unwatch)(api.ctx, handle) };
            }
        }
    }

    pub fn check(&self, seat: &Option<Seat>, speed: Option<f32>, now: u64) -> bool {
        // A global player-control flag can be false in ordinary driving.
        // Only a shop or fade can arm the temporary exit check.
        let transition = self.in_shop(seat, speed) || matches!(seat, Some(Seat::Fade));
        if matches!(seat, Some(Seat::Outside)) {
            self.resume_at.store(0, Relaxed);
            self.exit_until.store(0, Relaxed);
            return false;
        }
        if transition {
            self.exit_until.store(now + 6000, Relaxed);
        }
        let exiting = now < self.exit_until.load(Relaxed)
            && (seat.is_none() || matches!(seat, Some(Seat::Driver(car)) if car.scripted_drive()));
        if transition || exiting {
            self.resume_at.store(now + 700, Relaxed);
        }
        if now < self.resume_at.load(Relaxed) {
            return true;
        }
        self.exit_until.store(0, Relaxed);
        false
    }

    fn in_shop(&self, seat: &Option<Seat>, speed: Option<f32>) -> bool {
        match seat {
            Some(Seat::Outside) => self.clear(),
            Some(Seat::Driver(car)) => {
                if speed.is_some_and(|v| v >= 1.25) {
                    // Recover from a missed close event on departure.
                    self.clear();
                } else if self.open.load(Relaxed) {
                    return true;
                } else if speed.is_some_and(|v| v < 0.5) {
                    // Pay 'n' Spray and tuning garages raise no menu signal and
                    // don't freeze the car. Standing indoors is what remains;
                    // driving off ends the pause.
                    return car.frozen() || car.inside();
                }
            }
            _ => {}
        }
        false
    }

    fn clear(&self) {
        self.list_open.store(false, Relaxed);
        if self.open.load(Relaxed) {
            self.open.store(false, Relaxed);
        }
    }
}

// Short, bounded checks across the entry animation. Never continuously police
// the weapon selection. A deliberate aim, shot or menu ends the entry job.
pub struct Entry {
    start: u32,
    next: u32,
    attempts: u8,
    empty_after_attempt: bool,
}

impl Entry {
    pub fn new(start: u32) -> Self {
        Self {
            start,
            next: 0,
            attempts: 0,
            empty_after_attempt: false,
        }
    }

    pub fn pending(&mut self, h: Host, car: Car, time: u32, cancel: bool) -> bool {
        let elapsed = time.wrapping_sub(self.start);
        // A drawn weapon alone can put GTA into its aiming camera. Rely on
        // the actual aim/fire inputs from the caller and the shooting task.
        if cancel || elapsed > 2200 || car.shooting() {
            return false;
        }
        if elapsed < self.next {
            return true;
        }
        self.next = elapsed + 180;
        let Some(w) = car.weapon() else { return true };
        if !w.armed && !w.visible {
            if self.attempts > 0 {
                if self.empty_after_attempt {
                    return false;
                }
                self.empty_after_attempt = true;
            }
            return true;
        }
        self.empty_after_attempt = false;
        if self.attempts >= 3 {
            h.log(
                LogLevel::Warn,
                "Grand Theft Horizon: Weapon still drawn after vehicle entry.",
            );
            return false;
        }
        // Only toggle once, and only with positive evidence from both
        // queries after direct weapon selection already failed.
        let tapped = self.attempts == 1 && w.visible && w.armed && car.holster_input();
        if !tapped && !car.select_fists(w.fists) {
            h.log(
                LogLevel::Warn,
                "Grand Theft Horizon: Could not switch to unarmed.",
            );
        }
        self.attempts += 1;
        self.next = elapsed + 420;
        true
    }
}
