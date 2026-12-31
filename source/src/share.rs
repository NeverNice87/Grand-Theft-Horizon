//! Xbox Series Share on Linux. PengVIn's CREATE is View on Xbox.
//! Read only the state of KEY_RECORD on the primary Xbox joystick, never grab it.
use std::{fs::File, os::fd::AsRawFd, path::Path};

const KEY_RECORD: usize = 167;
const BTN_GAMEPAD: usize = 0x130;
const KEY_BYTES: usize = 40;

unsafe extern "C" {
    fn ioctl(fd: i32, request: u64, ...) -> i32;
}

// Linux x86_64 _IOC(_IOC_READ, 'E', nr, len) from linux/input.h.
fn query<const N: usize>(file: &File, nr: u8) -> Option<[u8; N]> {
    let request = 0x8000_4500 | ((N as u64) << 16) | u64::from(nr);
    let mut bytes = [0u8; N];
    // SAFETY: the three read-only requests below write at most N bytes.
    (unsafe { ioctl(file.as_raw_fd(), request, bytes.as_mut_ptr()) } >= 0).then_some(bytes)
}

fn bit(keys: &[u8; KEY_BYTES], code: usize) -> bool {
    keys[code / 8] & (1 << (code % 8)) != 0
}

fn controller() -> Option<File> {
    let path = Path::new("/sys/class/input/js0/device");
    if std::fs::read_to_string(path.join("id/vendor")).ok()?.trim() != "045e" {
        return None;
    }
    let event = path
        .read_dir()
        .ok()?
        .flatten()
        .map(|e| e.file_name())
        .find(|name| {
            name.to_str()
                .and_then(|n| n.strip_prefix("event"))
                .is_some_and(|n| n.parse::<u32>().is_ok())
        })?;
    let file = File::open(Path::new("/dev/input").join(event)).ok()?;
    // Check the opened node too, in case the device changed during discovery.
    let id = query::<8>(&file, 0x02)?; // EVIOCGID
    let keys = query(&file, 0x21)?; // EVIOCGBIT(EV_KEY)
    (id[2..4] == 0x045eu16.to_le_bytes() && bit(&keys, BTN_GAMEPAD) && bit(&keys, KEY_RECORD))
        .then_some(file)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Tap,
    Hold,
}

#[derive(Default)]
pub struct Share {
    device: Option<File>,
    retry_at: u64,
    previous: Option<bool>,
    // Start of a new press that is not yet a tap or a hold.
    since: Option<u64>,
}

impl Share {
    pub fn reset(&mut self) {
        self.device = None;
        self.previous = None;
        self.since = None;
    }

    // A tap counts on release, a hold as soon as the threshold has passed.
    // A button already held on focus return is ignored until released.
    fn update(&mut self, held: bool, now: u64, hold: u64) -> Option<Press> {
        if self.previous.replace(held) == Some(false) && held {
            self.since = Some(now);
        }
        let start = self.since?;
        let press = if now.saturating_sub(start) >= hold {
            Press::Hold
        } else if !held {
            Press::Tap
        } else {
            return None;
        };
        self.since = None;
        Some(press)
    }

    pub fn read(&mut self, now: u64, hold: u64) -> Option<Press> {
        if self.device.is_none() {
            if now < self.retry_at {
                return None;
            }
            self.device = controller();
            if self.device.is_none() {
                self.retry_at = now + 2000;
                return None;
            }
        }
        let Some(keys) = self.device.as_ref().and_then(|file| query(file, 0x18)) else {
            self.reset();
            self.retry_at = now + 500;
            return None;
        };
        self.update(bit(&keys, KEY_RECORD), now, hold)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn share_tap_and_hold() {
        let mut s = Share::default();
        for _ in 0..2 {
            // Held when focus returns: neither a tap nor a hold.
            assert_eq!(s.update(true, 0, 250), None);
            assert_eq!(s.update(true, 900, 250), None);
            assert_eq!(s.update(false, 910, 250), None);
            assert_eq!(s.update(true, 1000, 250), None);
            assert_eq!(s.update(false, 1100, 250), Some(Press::Tap));
            assert_eq!(s.update(true, 1200, 250), None);
            assert_eq!(s.update(true, 1449, 250), None);
            assert_eq!(s.update(true, 1450, 250), Some(Press::Hold));
            assert_eq!(s.update(true, 2500, 250), None);
            assert_eq!(s.update(false, 2600, 250), None);
            s.reset();
        }
    }

    #[test]
    fn view_is_not_share() {
        let mut keys = [0; KEY_BYTES];
        keys[0x13a / 8] = 1 << (0x13a % 8); // BTN_SELECT
        assert!(!bit(&keys, KEY_RECORD));
        keys[20] = 0x80;
        assert!(bit(&keys, KEY_RECORD));
    }

    #[test]
    #[ignore = "requires a connected Xbox Series controller on js0"]
    fn connected_xbox() {
        let mut s = Share::default();
        assert_eq!(s.read(0, 250), None);
        assert!(s.device.is_some() && s.previous.is_some());
    }
}
