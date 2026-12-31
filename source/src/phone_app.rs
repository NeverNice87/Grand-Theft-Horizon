//! The phone and the launcher edit the same saved preferences.
use super::{ConfigId, Host, LogLevel, Options};
use pengvin_mod::input::{PAD_LEFT_SHOULDER as LB, PAD_RIGHT_SHOULDER as RB};
use pengvin_mod::phone::*;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, AtomicUsize, Ordering::Relaxed},
};

enum Setting {
    Switch(ConfigId, &'static str, &'static str),
    Number(ConfigId, i64, i64, i64, fn(i64) -> String),
    Size(ConfigId),
}
const PAGES: [(&str, std::ops::Range<usize>); 4] = [
    ("CAMERA", 0..4),
    ("STEERING", 4..7),
    ("GENERAL", 7..11),
    ("CONTROLS", 11..16),
];

#[derive(Default)]
struct Navigation {
    open: bool,
    held: u32,
    consumed: u32,
    pending: i32,
}

pub(super) struct Panel {
    nav: Mutex<Navigation>,
    host: Host,
    id: AtomicU32,
    cursor: AtomicUsize,
    rows: [(&'static str, Setting, [&'static str; 2]); 16],
    custom: ConfigId,
    manual: ConfigId,
    holster: ConfigId,
    auto_return: ConfigId,
    camera_lag: ConfigId,
    camera_return: ConfigId,
}

pub(super) fn register(host: Host, o: Options) -> Option<Arc<Panel>> {
    use Setting::*;
    let flag = |id| Switch(id, "Off", "On");
    let stock = |v: i64| {
        if v == 10 {
            "10 (Vanilla)".into()
        } else {
            v.to_string()
        }
    };
    let app = Arc::new(Panel {
        host,
        id: AtomicU32::new(0),
        nav: Mutex::default(),
        cursor: AtomicUsize::new(0),
        custom: o.custom,
        manual: o.manual,
        holster: o.holster,
        auto_return: o.auto_return_speed,
        camera_lag: o.camera_lag,
        camera_return: o.camera_return_speed,
        rows: [
            (
                "Forward swing",
                Number(o.camera_lag, 0, 10, 1, stock),
                [
                    "Limit camera swing in forward turns.",
                    "0 locks the view. 10 is the original.",
                ],
            ),
            (
                "Reverse swing",
                Number(o.reverse_camera_lag, 1, 10, 1, stock),
                [
                    "Limit camera swing while reversing.",
                    "1 is tightest. 10 is the original.",
                ],
            ),
            (
                "Auto return",
                flag(o.auto_return_speed),
                [
                    "Match return speed to the swing.",
                    "Small swings settle more calmly.",
                ],
            ),
            (
                "Return speed",
                Number(o.camera_return_speed, 1, 10, 1, |v| v.to_string()),
                [
                    "For Forward swing levels 1-9.",
                    "1 slow, 5 normal, 10 fast return.",
                ],
            ),
            (
                "Progressive steering",
                flag(o.progressive),
                [
                    "Soften small left stick movements.",
                    "Full stick still gives full input.",
                ],
            ),
            (
                "Sensitivity",
                Number(o.sensitivity, 1, 10, 1, stock),
                [
                    "1 is the gentlest near the center.",
                    "10 keeps the original response.",
                ],
            ),
            (
                "Motorcycles",
                flag(o.bikes),
                [
                    "Apply this steering curve to",
                    "motorcycles as well as cars.",
                ],
            ),
            (
                "Enable mod",
                flag(o.enabled),
                [
                    "Turn driving features and the",
                    "speedometer on or off together.",
                ],
            ),
            (
                "Speed units",
                Switch(o.mph, "km/h", "mph"),
                ["Show speed in kilometers or miles", "per hour."],
            ),
            (
                "HUD size",
                Size(o.scale),
                [
                    "Resize the entire speedometer.",
                    "100% is the original size.",
                ],
            ),
            (
                "HUD style",
                Switch(o.racing, "Classic", "Racing"),
                ["Choose Classic or Racing.", "Set shortcuts in PengVIn."],
            ),
            (
                "Transmission",
                Switch(o.manual, "Auto", "Manual"),
                [
                    "Choose your preferred shift mode.",
                    "Calls keep your shift mode.",
                ],
            ),
            (
                "Button layout",
                Switch(o.custom, "Vanilla", "Custom"),
                [
                    "Choose your driving controls.",
                    "In Manual, tap X or B to shift.",
                ],
            ),
            (
                "Holster on entry",
                flag(o.holster),
                ["Put your weapon away when you", "take the driver's seat."],
            ),
            (
                "Hold time",
                Number(o.hold, 180, 500, 10, |v| format!("{v} ms")),
                [
                    "Sets the tap and hold threshold.",
                    "Hold for the original action.",
                ],
            ),
            (
                "Vanilla Share",
                flag(o.vanilla_share),
                ["Vanilla only. Tap Xbox Share", "to switch Auto and Manual."],
            ),
        ],
    });
    let mut icon = Canvas::new(128, 128);
    icon.logo(0, 0);
    // The phone draws its own focus ring. Feather only the outer pixel.
    for (i, pixel) in icon.data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let x = (i % 128) as f32 - 63.5;
        let y = (i / 128) as f32 - 63.5;
        pixel[3] = (255.0 * (64.5 - x.hypot(y)).clamp(0.0, 1.0)).round() as u8;
    }
    let tile = Listing {
        key: "horizon",
        name: "Grand Theft Horizon",
        icon: Some((128, 128, &icon.data)),
        ..Default::default()
    };
    if let Some(id) = host.phone().add(&tile, app.clone()) {
        app.id.store(id, Relaxed);
        Some(app)
    } else {
        host.log(
            LogLevel::Warn,
            "Phone app unavailable. Settings remain available in PengVIn.",
        );
        None
    }
}
impl Panel {
    // The phone API only forwards arrows and face buttons. Queue page
    // changes on the input thread and paint on the script thread.
    pub(super) fn shoulders(&self, buttons: u32) -> u32 {
        let mut nav = super::lock(&self.nav);
        let held = buttons & (LB | RB);
        if nav.open {
            if nav.held == 0 {
                let step = match held {
                    LB => -1,
                    RB => 1,
                    _ => 0,
                };
                nav.pending = (nav.pending + step) % PAGES.len() as i32;
            }
            nav.consumed = held;
        }
        // Keep swallowing a held button through Back, calls and closing.
        nav.consumed &= held;
        nav.held = held;
        nav.consumed
    }
    fn page(&self) -> usize {
        let at = self.cursor.load(Relaxed);
        PAGES
            .iter()
            .position(|(_, range)| range.contains(&at))
            .unwrap()
    }
    pub(super) fn apply_pages(&self) {
        let delta = std::mem::take(&mut super::lock(&self.nav).pending);
        if delta != 0 {
            let next = (self.page() as i32 + delta).rem_euclid(PAGES.len() as i32) as usize;
            self.cursor.store(PAGES[next].1.start, Relaxed);
            self.draw();
        }
    }

    fn change(&self, delta: i64, again: bool) {
        use Setting::*;
        let c = self.host.config();
        let at = self.cursor.load(Relaxed);
        if self.locked(at) {
            return;
        }
        // A fresh tap wraps. Auto-repeat stops at the endpoint so a
        // held direction can still reliably select the minimum or maximum.
        let advance = |value: i64, min: i64, max: i64, step: i64| {
            let next = value + step * delta;
            if !again && next > max {
                min
            } else if !again && next < min {
                max
            } else {
                next.clamp(min, max)
            }
        };
        match self.rows[at].1 {
            Switch(k, ..) => {
                if !again {
                    c.set_bool(k, !c.get_bool(k));
                }
            }
            Number(k, min, max, step, _) => {
                c.set_int(k, advance(c.get_int(k), min, max, step));
            }
            Size(k) => {
                let value = (c.get_float(k) * 10.).round() as i64;
                c.set_float(k, advance(value, 6, 18, 1) as f64 / 10.);
            }
        }
    }
    fn custom_only(&self, row: usize) -> bool {
        matches!(self.rows[row].1, Setting::Switch(id, ..) if id == self.holster)
            && !self.host.config().get_bool(self.custom)
    }
    fn locked(&self, row: usize) -> bool {
        self.custom_only(row)
            || matches!(self.rows[row].1, Setting::Number(id, ..) if id == self.camera_return)
                && self.host.config().get_bool(self.auto_return)
    }
    fn move_by(&self, n: i64) {
        self.cursor.store(
            (self.cursor.load(Relaxed) as i64 + n).rem_euclid(self.rows.len() as i64) as usize,
            Relaxed,
        );
        self.draw();
    }
    fn draw(&self) {
        let at = self.cursor.load(Relaxed);
        let page_index = self.page();
        let (heading, range) = PAGES[page_index].clone();
        let page = format!("{} / {}", page_index + 1, PAGES.len());
        let top = 312 + 90 * range.len();
        let mut p = Canvas::new(512, 1024);
        p.logo(12, 87);
        p.text(151, 123, "Grand Theft", 1, WHITE);
        p.text(149, 166, "Horizon", 2, MINT);
        let version = format!("v{}", env!("CARGO_PKG_VERSION").strip_suffix(".0")
            .unwrap_or(env!("CARGO_PKG_VERSION")));
        p.text(480 - width(&version, 0), 180, &version, 0, WHITE);
        p.text(32, 246, heading, 0, MINT);
        p.text(418, 246, &page, 0, WHITE);
        let c = self.host.config();
        for (i, index) in range.enumerate() {
            use Setting::*;
            let (label, ref setting, _) = self.rows[index];
            let value = match *setting {
                Switch(id, no, yes) => if c.get_bool(id) { yes } else { no }.to_owned(),
                Number(id, _, _, _, format_value) => format_value(c.get_int(id)),
                Size(id) => format!("{:.0}%", 100. * c.get_float(id)),
            };
            let locked = self.locked(index);
            // Show what Auto currently uses in place of the manual value.
            let value = if self.custom_only(index) {
                "-".to_owned()
            } else if locked {
                crate::camera::auto_return_speed(c.get_int(self.camera_lag)).to_string()
            } else {
                value
            };
            let y = 318 + 90 * i;
            let (bg, fg, accent) = if locked {
                let bg = if at == index {
                    [70, 68, 88]
                } else {
                    [32, 31, 46]
                };
                (bg, GREY, GREY)
            } else if at == index {
                (MINT, INK, INK)
            } else {
                ([44, 43, 61], WHITE, PINK)
            };
            p.row(y, bg);
            p.text(44, y, label, 1, fg);
            p.text(467 - width(&value, 1), y, &value, 1, accent);
        }
        let selected = &self.rows[at].1;
        let help = if matches!(selected, Setting::Switch(id, ..) if *id == self.manual)
            && !c.get_bool(self.custom)
        {
            [
                "Tap X to shift down and B to shift up.",
                "Hold X or B for GTA actions.",
            ]
        } else if self.custom_only(at) {
            ["Choose Custom under Controls", "to use this setting."]
        } else if matches!(selected, Setting::Switch(id, ..) if *id == self.custom)
            && c.get_bool(self.custom)
        {
            [
                "Set your buttons in PengVIn.",
                "Tap LB + RB for hazard lights.",
            ]
        } else if self.locked(at) {
            [
                "Set automatically. Turn Auto return",
                "off to choose your own speed.",
            ]
        } else {
            self.rows[at].2
        };
        for (i, line) in help.iter().enumerate() {
            debug_assert!(width(line, 0) <= 448, "{line}");
            p.text(32, top + i * 34, line, 0, WHITE);
        }
        p.keycap(150, 953, "LB");
        p.text(256 - width("Pages", 0) / 2, 953, "Pages", 0, WHITE);
        p.keycap(362, 953, "RB");
        self.host.phone().paint(self.id.load(Relaxed), &p.data);
    }
}
impl App for Panel {
    fn closed(&self, _why: u32) {
        let mut nav = super::lock(&self.nav);
        nav.open = false;
        nav.pending = 0;
    }
    fn opened(&self) {
        super::lock(&self.nav).open = true;
        self.cursor.store(0, Relaxed);
        self.draw();
    }
    fn press(&self, key: u32, again: bool) -> bool {
        self.apply_pages();
        match key {
            PRESS_UP => self.move_by(-1),
            PRESS_DOWN => self.move_by(1),
            PRESS_LEFT | PRESS_RIGHT | PRESS_ACCEPT => {
                if !again || key != PRESS_ACCEPT {
                    self.change(if key == PRESS_LEFT { -1 } else { 1 }, again);
                    self.draw();
                }
            }
            _ => return false,
        }
        true
    }
    fn wheel(&self, n: i32) {
        self.apply_pages();
        self.move_by(-i64::from(n));
    }
}

type Color = [u8; 3];
const INK: Color = [22, 21, 35];
const MINT: Color = [98, 237, 214];
const PINK: Color = [255, 163, 203];
const WHITE: Color = [248, 247, 255];
const GREY: Color = [128, 126, 148];
struct Canvas {
    stride: usize,
    data: Vec<u8>,
}
fn glyph(ch: u8, size: usize) -> &'static [u8] {
    const FONT: &[u8] = include_bytes!("../assets/phone.font");
    let pos = (size * 95 + (ch - 32) as usize) * (1 + 48 * 56);
    &FONT[pos..pos + 1 + 48 * 56]
}
fn width(label: &str, size: usize) -> usize {
    label.bytes().map(|b| glyph(b, size)[0] as usize).sum()
}
impl Canvas {
    fn new(stride: usize, height: usize) -> Self {
        Self {
            stride,
            data: [INK[0], INK[1], INK[2], 255].repeat(stride * height),
        }
    }
    fn pixel(&mut self, x: usize, y: usize, color: Color, a: u8) {
        let start = (y * self.stride + x) * 4;
        for (dst, src) in self.data[start..start + 3].iter_mut().zip(color) {
            *dst = ((u16::from(*dst) * (255 - u16::from(a)) + u16::from(src) * u16::from(a)) / 255)
                as u8;
        }
    }
    fn text(&mut self, mut x: usize, y: usize, s: &str, size: usize, color: Color) {
        let top = y + [8, 10, 14][size] - 42;
        for b in s.bytes() {
            let g = glyph(b, size);
            for (i, &a) in g[1..].iter().enumerate() {
                if a != 0 {
                    self.pixel(x + i % 48 - 3, top + i / 48, color, a);
                }
            }
            x += g[0] as usize;
        }
    }
    fn keycap(&mut self, x: usize, y: usize, label: &str) {
        for j in y - 18..y + 18 {
            for i in x - 30..x + 30 {
                let dx = i.abs_diff(x).saturating_sub(22);
                let dy = j.abs_diff(y).saturating_sub(10);
                if dx * dx + dy * dy <= 64 {
                    self.pixel(i, j, MINT, 255);
                }
            }
        }
        self.text(x - width(label, 0) / 2, y, label, 0, INK);
    }
    fn row(&mut self, y: usize, color: Color) {
        for j in y - 40..y + 40 {
            for x in 20usize..492 {
                let dx = x.abs_diff(256).saturating_sub(222);
                let dy = j.abs_diff(y).saturating_sub(26);
                if dx * dx + dy * dy <= 196 {
                    self.pixel(x, j, color, 255);
                }
            }
        }
    }
    fn logo(&mut self, left: usize, top: usize) {
        // Fit the diagonal tips inside the phone's focus ring.
        const RGB: &[u8; 116 * 116 * 3] = include_bytes!("../assets/phone.rgb");
        for y in 0usize..128 {
            for x in 0usize..128 {
                let i = 3 * ((y.clamp(6, 121) - 6) * 116 + x.clamp(6, 121) - 6);
                let r = (x as f32 - 63.5).hypot(y as f32 - 63.5);
                let alpha = if self.stride == 128 {
                    255
                } else {
                    (255. * (64.5 - r).clamp(0., 1.)).round() as u8
                };
                self.pixel(left + x, top + y, [RGB[i], RGB[i + 1], RGB[i + 2]], alpha);
            }
        }
    }
}
