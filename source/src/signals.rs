//! Follow the vehicle's lights whenever either live channel has a pulse.
//! Some vehicles expose only the switch. In that case run a shared fallback
//! phase from the rising edge, on game time so pauses do not shift the beat.
#[derive(Default)]
pub struct Signals {
    sides: [bool; 2],
    since: u32,
    last_off: Option<([bool; 2], u32)>,
    pulsing: bool,
    flag: Option<bool>,
    edge: Option<u32>,
}
impl Signals {
    pub fn sample(
        &mut self,
        sides: [bool; 2],
        flag: Option<bool>,
        now: u32,
        half: u32,
    ) -> [bool; 2] {
        if sides == [false, false] {
            if self.sides != sides {
                self.last_off = Some((self.sides, now));
                self.sides = sides;
            }
            return sides;
        }
        if self.sides != sides {
            self.pulsing = self.last_off.take().is_some_and(|(prev, t)| {
                prev == sides && (90..=950).contains(&now.wrapping_sub(t))
            });
            self.sides = sides;
            self.since = now;
            self.flag = flag;
            self.edge = None;
        }
        let elapsed = now.wrapping_sub(self.since);
        if self.pulsing && elapsed <= 950 {
            return sides;
        }
        if let Some(value) = flag {
            if self.flag == Some(!value) {
                self.edge = Some(now);
            }
            self.flag = flag;
            if self.edge.is_some_and(|t| now.wrapping_sub(t) <= 950) {
                return if value { sides } else { [false, false] };
            }
        }
        if (elapsed / half.max(1)).is_multiple_of(2) {
            sides
        } else {
            [false, false]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const L: [bool; 2] = [true, false];
    const R: [bool; 2] = [false, true];
    const BOTH: [bool; 2] = [true, true];
    const OFF: [bool; 2] = [false, false];
    #[test]
    fn steady_switch_blinks_and_cancels() {
        let mut s = Signals::default();
        for (t, sides, shown) in [
            (0, L, L),
            (399, L, L),
            (400, L, OFF),
            (799, L, OFF),
            (800, L, L),
            (868, OFF, OFF),
            (900, R, R),
            (1350, R, OFF),
            (1360, BOTH, BOTH),
            (1760, BOTH, OFF),
            (2160, BOTH, BOTH),
        ] {
            assert_eq!(s.sample(sides, None, t, 400), shown);
        }
    }
    #[test]
    fn actual_light_changes_override_clock() {
        let mut s = Signals::default();
        for (t, lamp) in [
            (0, true),
            (281, false),
            (795, true),
            (801, false),
            (1083, true),
            (1090, true),
        ] {
            assert_eq!(s.sample(BOTH, Some(lamp), t, 400), [lamp; 2]);
        }
        let mut s = Signals::default();
        for (t, sides) in [
            (0, L),
            (331, OFF),
            (600, L),
            (1120, L),
            (1140, OFF),
            (1590, L),
        ] {
            assert_eq!(s.sample(sides, None, t, 400), sides);
        }
    }
    #[test]
    fn timer_wrap_and_pause() {
        let mut s = Signals::default();
        for t in [u32::MAX - 100, 1, 1, 1] {
            assert_eq!(s.sample(R, None, t, 400), R);
        }
        assert_eq!(s.sample(R, None, 299, 400), OFF);
    }
}
