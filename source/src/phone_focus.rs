//! Distinguish title phone apps from a call. PengVIn reports its own apps
//! in "open", but a title app such as Messages can leave only HOME set.
use pengvin_mod::{Host, LogLevel, native_watch::NativeWatchDesc, phone::PhoneState};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

// Same screen lifecycle and call identifier as pengvin-runtime/src/phone.
const REGISTER: u64 = 0xA6F1_6282_0AC1_73A1;
const UNREGISTER: u64 = 0x74EC_2C52_5D39_9F5C;
const CALL_SCREEN: u32 = 0xDD43_96C6;
const SET_INPUT_EXCLUSIVE: u64 = 0x11D6_124E_121B_891A;
const MENU_CANCEL: u32 = 0x3085_88E6; // joaat("INPUT_GAME_MENU_CANCEL")

#[derive(Default)]
pub struct PhoneFocus {
    watches: [AtomicU64; 3],
    call: AtomicU64,
    menu_until: AtomicU64,
}

unsafe extern "C" fn observe(user: usize, hash: u64, args: *const u64, n: u32, _: *const u64) {
    if user == 0 || args.is_null() || n == 0 {
        return;
    }
    // SAFETY: the watch pins its owner until unwatch, and the argument
    // cells are borrowed only during this callback.
    let focus = unsafe { &*(user as *const PhoneFocus) };
    let first = unsafe { args.read() };
    match hash {
        REGISTER if n >= 2 && first as u32 == CALL_SCREEN => {
            // SAFETY: the second cell is present. Only compare its identity.
            let object = unsafe { args.add(1).read() };
            focus.menu_until.store(0, Relaxed);
            focus.call.store(object, Relaxed);
        }
        UNREGISTER => {
            let _ = focus.call.compare_exchange(first, 0, Relaxed, Relaxed);
        }
        SET_INPUT_EXCLUSIVE if n >= 2 => {
            // SAFETY: PAD takes an input group followed by the control id.
            if unsafe { args.add(1).read() } as u32 == MENU_CANCEL {
                // Refreshed each menu frame. A call alone does not capture Back.
                focus.menu_until.store(crate::ms() + 100, Relaxed);
            }
        }
        _ => {}
    }
}

impl PhoneFocus {
    pub fn register(&self, h: Host) {
        let api = h.raw().native_watch;
        for (index, hash) in [SET_INPUT_EXCLUSIVE, UNREGISTER, REGISTER]
            .into_iter()
            .enumerate()
        {
            let desc = NativeWatchDesc {
                size: size_of::<NativeWatchDesc>() as u32,
                hash,
                pre: None,
                post: Some(observe),
                user: std::ptr::from_ref(self) as usize,
            };
            // SAFETY: the SDK copies the descriptor and shutdown removes the watch.
            let handle = unsafe { (api.watch)(api.ctx, &desc) };
            self.watches[index].store(handle, Relaxed);
            if handle == 0 {
                h.log(
                    LogLevel::Warn,
                    "Grand Theft Horizon: Limited phone focus detection.",
                );
                if hash == UNREGISTER {
                    break; // Never track a call without its matching close event.
                }
            }
        }
    }

    pub fn shutdown(&self, h: Host) {
        let api = h.raw().native_watch;
        for slot in self.watches.iter().rev() {
            let handle = slot.swap(0, Relaxed);
            if handle != 0 {
                // SAFETY: handle issued by this host.
                unsafe { (api.unwatch)(api.ctx, handle) };
            }
        }
    }

    pub fn menu(&self, ui: PhoneState, mobile: bool, now: u64) -> bool {
        if ui.open != 0 || ui.flags & PhoneState::FREE != 0 {
            return true;
        }
        let home = ui.flags & PhoneState::HOME != 0;
        // A prompt alone (incoming SMS) or a call task is not a menu.
        // Also cover direct entry to an app before HOME is registered.
        ((home || mobile) && now < self.menu_until.load(Relaxed))
            || (home && mobile && self.call.load(Relaxed) == 0)
    }
}

// The RICO prompt table describes the live instructional buttons. Its
// offsets are for the title build checked in NativeMod::init. Take one
// bounded copy, without retaining any pointers across frames.
const PROMPT_TABLE: usize = 0x7bc_5dd8;
const ROW: usize = 0x58;
const ANSWER: u32 = 0x085e_9ac1;
const END_CALL: u32 = 0xed3b_b0ff;
const BACK_CALL: u32 = 0x514c_df47;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PhoneB {
    #[default]
    Driving,
    Decline,
    HangUp,
}

fn prompt_route(rows: &[u8], call: bool) -> PhoneB {
    let mut answer = false;
    let mut end = false;
    for row in rows.chunks_exact(ROW) {
        let field = |at: usize| u32::from_le_bytes(row[at..at + 4].try_into().unwrap());
        if field(0x4c) != 1 || field(0x10) == u32::MAX {
            continue;
        }
        match field(8) {
            ANSWER => answer = true,
            END_CALL | BACK_CALL if field(0x38) & 2 != 0 => end = true,
            _ => {}
        }
    }
    match (answer, end) {
        (true, true) => PhoneB::Decline,
        (false, true) if call => PhoneB::HangUp,
        _ => PhoneB::Driving,
    }
}

impl PhoneFocus {
    pub fn button(&self, h: Host, mobile: bool, menu: bool) -> PhoneB {
        // Ringing can start before the ped takes out the phone.
        if menu {
            return PhoneB::Driving;
        }
        let mem = h.memory();
        let guest = |ptr: usize| (0x1_0000_0000..0x7_8040_0000).contains(&ptr);
        let mut ptr = [0; 8];
        if !mem.read(h.title_base() + PROMPT_TABLE, &mut ptr) {
            return PhoneB::Driving;
        }
        let header = usize::from_le_bytes(ptr);
        let mut meta = [0; 16];
        if !guest(header) || !mem.read(header, &mut meta) {
            return PhoneB::Driving;
        }
        let entries = usize::from_le_bytes(meta[..8].try_into().unwrap());
        let size = u32::from_le_bytes(meta[8..12].try_into().unwrap()) as usize;
        let capacity = u32::from_le_bytes(meta[12..].try_into().unwrap()) as usize;
        if !guest(entries) || size != ROW || !(1..=64).contains(&capacity) {
            return PhoneB::Driving;
        }
        let mut buf = [0; 64 * ROW];
        let rows = &mut buf[..capacity * ROW];
        if !mem.read(entries, rows) {
            return PhoneB::Driving;
        }
        prompt_route(rows, mobile || self.call.load(Relaxed) != 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ringing_and_conversation_use_different_b_routes() {
        let row = |action: u32| {
            let mut r = [0; ROW];
            r[8..12].copy_from_slice(&action.to_le_bytes());
            r[0x38] = 2;
            r[0x4c] = 1;
            r
        };
        let mut answer = row(ANSWER);
        for id in [END_CALL, BACK_CALL] {
            let mut end = row(id);
            assert_eq!(prompt_route(&end, true), PhoneB::HangUp);
            assert_eq!(prompt_route(&end, false), PhoneB::Driving);
            assert_eq!(
                prompt_route(&[answer, end].concat(), false),
                PhoneB::Decline
            );
            assert_eq!(prompt_route(&[end, answer].concat(), true), PhoneB::Decline);
            end[0x38] = 0;
            assert_eq!(prompt_route(&end, true), PhoneB::Driving);
            end = row(id);
            end[0x4c] = 0;
            assert_eq!(prompt_route(&end, true), PhoneB::Driving);
        }
        answer[0x10..0x14].fill(0xff);
        assert_eq!(
            prompt_route(&[answer, row(END_CALL)].concat(), true),
            PhoneB::HangUp
        );
    }
}
