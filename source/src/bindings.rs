//! Launcher choices are saved individually. Reconcile them against the last
//! applied permutation so changing one field exchanges the two assignments.
use super::{ConfigId, Host, LogLevel};
use pengvin_mod::input::*;
use std::path::Path;

pub const KEYS: [u32; 6] = [
    PAD_LEFT_SHOULDER,
    PAD_RIGHT_SHOULDER,
    PAD_DPAD_LEFT,
    PAD_DPAD_RIGHT,
    PAD_X,
    PAD_B,
];
const TAPS: [&str; 6] = ["LB", "RB", "D-pad Left", "D-pad Right", "X", "B"];
const EXTRA: [&str; 4] = ["Xbox button", "Share tap", "Share hold", "View hold"];
#[derive(Clone, Copy)]
pub struct Ids {
    taps: [ConfigId; 6],
    extra: [ConfigId; 4],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub taps: [u8; 6],
    pub extra: [u8; 4],
}
pub const DEFAULT: Layout = Layout {
    taps: [0, 1, 2, 3, 4, 5],
    extra: [0, 1, 2, 3],
};
impl Layout {
    fn bytes(self) -> Vec<u8> {
        [self.taps.as_slice(), self.extra.as_slice()].concat()
    }

    // Vanilla keeps one fixed shortcut, even when Share is remapped in Custom.
    pub fn shortcuts(
        self,
        custom: bool,
        guide: bool,
        share: Option<crate::share::Press>,
        view: bool,
    ) -> [bool; 4] {
        use crate::share::Press;
        let tap = share == Some(Press::Tap);
        if !custom {
            return [false, tap, false, false];
        }
        let events = [guide, tap, share == Some(Press::Hold), view];
        self.extra.map(|i| events[i as usize])
    }
}
fn permutation<const N: usize>(a: [u8; N]) -> bool {
    (0..N).all(|i| a.contains(&(i as u8)))
}
fn resolve<const N: usize>(old: [u8; N], requested: [u8; N]) -> [u8; N] {
    let mut result = old;
    // Unchanged fields give way to explicit edits. For two requests for
    // the same button the later row wins and the first receives its old slot.
    for (i, key) in requested.into_iter().enumerate() {
        if key != old[i]
            && let Some(other) = result.iter().position(|&x| x == key)
        {
            result.swap(i, other);
        }
    }
    result
}
impl Ids {
    pub fn register(h: Host) -> Result<Self, String> {
        let c = h.config();
        let group = |k: &str, l: &str, items: &[&str], i: u32| {
            c.register_choice(k,l,
            "Custom only. Assigned buttons swap when the mod loads.",
            items,i,None,0).ok_or_else(||format!("Missing binding {k}"))
        };
        let mut taps = [0; 6];
        for (i, (k, l)) in [
            ("signal_left", "Signal left"),
            ("signal_right", "Signal right"),
            ("headlights", "Headlights on / off"),
            ("beam", "Low / high beam"),
            ("downshift", "Shift down"),
            ("upshift", "Shift up"),
        ]
        .into_iter()
        .enumerate()
        {
            taps[i] = group(k, l, &TAPS, i as u32)?;
        }
        let mut extra = [0; 4];
        for (i, (k, l)) in [
            ("engine_key", "Engine on / off"),
            ("mode_key", "Manual / automatic"),
            ("hud_key", "Switch HUD style"),
            ("trunk_key", "Open / close trunk"),
        ]
        .into_iter()
        .enumerate()
        {
            extra[i] = group(k, l, &EXTRA, i as u32)?;
        }
        Ok(Self { taps, extra })
    }
    fn read(self, h: Host) -> Layout {
        let read = |id| h.config().get_choice(id) as u8;
        Layout {
            taps: self.taps.map(read),
            extra: self.extra.map(read),
        }
    }
}
#[derive(Default)]
pub struct Cache {
    last: Option<Layout>,
    next: u64,
}
impl Cache {
    pub fn update(&mut self, ids: Ids, h: Host, now: u64) -> Layout {
        if let Some(last) = self.last
            && now < self.next
        {
            return last;
        }
        self.next = now + 200;
        let wanted = ids.read(h);
        if self.last == Some(wanted) {
            return wanted;
        }
        let path = Path::new(h.data_dir()).join("button-layout.bin");
        let mut old = self.last.unwrap_or(DEFAULT);
        if self.last.is_none()
            && !h.data_dir().is_empty()
            && let Ok(v) = std::fs::read(&path)
            && v.len() == 10
        {
            let mut saved = DEFAULT;
            saved.taps.copy_from_slice(&v[..6]);
            saved.extra.copy_from_slice(&v[6..]);
            if permutation(saved.taps) && permutation(saved.extra) {
                old = saved;
            }
        }
        let layout = Layout {
            taps: resolve(old.taps, wanted.taps),
            extra: resolve(old.extra, wanted.extra),
        };
        for ((id, value), requested) in ids
            .taps
            .into_iter()
            .chain(ids.extra)
            .zip(layout.bytes())
            .zip(wanted.bytes())
        {
            if value != requested && !h.config().set_choice(id, value.into()) {
                h.log(LogLevel::Warn, "Could not save swapped controller binding.");
            }
        }
        if layout.bytes() != old.bytes() && !h.data_dir().is_empty() {
            let tmp = path.with_extension("tmp");
            if std::fs::write(&tmp, layout.bytes())
                .and_then(|_| std::fs::rename(tmp, path))
                .is_err()
            {
                h.log(LogLevel::Warn, "Could not save controller layout history.");
            }
        }
        self.last = Some(layout);
        layout
    }
}
#[test]
fn assignments_swap_instead_of_sharing() {
    let signals = resolve(DEFAULT.taps, [2, 3, 2, 3, 4, 5]);
    assert_eq!(signals, [2, 3, 0, 1, 4, 5]);
    assert_eq!(resolve(signals, [2, 3, 0, 1, 0, 1]), [2, 3, 4, 5, 0, 1]);
    assert_eq!(resolve(DEFAULT.extra, [3, 1, 2, 3]), [3, 1, 2, 0]);
}

#[test]
fn vanilla_share_only_switches_transmission_even_with_custom_rebindings() {
    use crate::share::Press;
    let mut swapped = DEFAULT;
    swapped.extra.swap(0, 1);
    for layout in [DEFAULT, swapped] {
        assert_eq!(
            layout.shortcuts(false, true, Some(Press::Tap), true),
            [false, true, false, false]
        );
        for press in [None, Some(Press::Hold)] {
            assert_eq!(layout.shortcuts(false, true, press, true), [false; 4]);
        }
    }
    assert_eq!(
        swapped.shortcuts(true, false, Some(Press::Tap), false),
        [true, false, false, false]
    );
    assert_eq!(
        DEFAULT.shortcuts(true, false, Some(Press::Hold), false),
        [false, false, true, false]
    );
}
