use super::*;
use game::Light::{High, Low, Off};
const LB: u32 = PAD_LEFT_SHOULDER;
const RB: u32 = PAD_RIGHT_SHOULDER;
const L: u32 = PAD_DPAD_LEFT;
const R: u32 = PAD_DPAD_RIGHT;
const ID: Option<[u64; 2]> = Some([1, 2]);

fn in_car() -> Controls {
    let mut c = Controls::default();
    c.refresh(
        ID,
        0,
        Settings {
            prefer: true,
            ..Default::default()
        },
        true,
    );
    c.interaction(false, Some(12.0));
    c
}
fn pad(c: &mut Controls, t: u64, raw: u32) -> u32 {
    c.refreshed = t;
    let mut p = Pad {
        buttons: raw,
        ..Default::default()
    };
    c.filter(&mut p, true, t);
    p.buttons
}
fn drain(c: &mut Controls) -> Vec<Cmd> {
    c.drain().into_iter().collect()
}
#[test]
fn no_driver_no_remap() {
    let mut c = Controls::default();
    for bits in 0..=PAD_ALL_BUTTONS {
        assert_eq!(pad(&mut c, 0, bits), bits);
    }
}
#[test]
fn shoulders_short_never_attack() {
    for (button, out) in [(LB, L), (RB, R)] {
        for duration in 1..250 {
            let mut c = in_car();
            assert_eq!(pad(&mut c, 0, button), 0);
            assert_eq!(pad(&mut c, duration - 1, button), 0);
            assert_eq!(pad(&mut c, duration, 0), out);
            assert_eq!(pad(&mut c, duration + 50, 0), out);
            assert_eq!(pad(&mut c, duration + 80, 0), 0);
            assert!(drain(&mut c).is_empty());
        }
    }
}
#[test]
fn original_holds_no_blink_or_light() {
    for k in [LB, RB, L, R] {
        let mut c = in_car();
        let limit = c.config.hold;
        for t in [0, 70, limit - 1] {
            assert_eq!(pad(&mut c, t, k), 0);
        }
        for t in [limit, limit + 11, limit + 320, 1100] {
            assert_eq!(pad(&mut c, t, k), k);
        }
        assert_eq!(pad(&mut c, 1300, 0), 0);
        if k == L || k == R {
            assert_eq!(drain(&mut c), [Cmd::ReleaseLights]);
        } else {
            assert!(drain(&mut c).is_empty());
        }
    }
}
#[test]
fn configurable_hold_threshold() {
    let mut c = in_car();
    c.config.hold = 390;
    assert_eq!(pad(&mut c, 0, RB), 0);
    assert_eq!(pad(&mut c, 380, RB), 0);
    assert_eq!(pad(&mut c, 390, RB), RB);
}
#[test]
fn one_hazard_per_chord() {
    for (a, b) in [(LB, RB), (RB, LB)] {
        for delay in [0, 45, 190, 249] {
            let mut c = in_car();
            assert_eq!(pad(&mut c, 0, a), 0);
            assert!(drain(&mut c).is_empty());
            // Touching both is enough, no hold needed.
            assert_eq!(pad(&mut c, delay, a | b), 0);
            assert_eq!(drain(&mut c), [Cmd::Hazard]);
            for (t, k) in [
                (1200, a | b),
                (1500, b),
                (1650, a | b),
                (2000, a),
                (2200, 0),
            ] {
                assert_eq!(pad(&mut c, t, k), 0);
                assert!(drain(&mut c).is_empty());
            }
            assert_eq!(pad(&mut c, 2300, a | b), 0);
            assert_eq!(pad(&mut c, 2600, a | b), 0);
            assert_eq!(drain(&mut c), [Cmd::Hazard]);
        }
    }
}
#[test]
fn short_tap_on_both_shoulders_toggles_once_without_leaking() {
    for last in [LB, RB, 0] {
        let mut c = in_car();
        for (t, k) in [(0, LB | RB), (40, last), (60, 0)] {
            assert_eq!(pad(&mut c, t, k), 0);
        }
        assert_eq!(drain(&mut c), [Cmd::Hazard]);
        assert_eq!(pad(&mut c, 500, LB | RB), 0);
        assert_eq!(pad(&mut c, 1100, LB | RB), 0);
        assert_eq!(drain(&mut c), [Cmd::Hazard]);
    }
}

#[test]
fn view_tap_opens_the_map_and_hold_works_the_trunk() {
    let mut c = in_car();
    assert_eq!(pad(&mut c, 0, PAD_VIEW), 0);
    assert_eq!(pad(&mut c, 100, 0), PAD_VIEW);
    assert!(drain(&mut c).is_empty());
    assert_eq!(pad(&mut c, 500, 0), 0);
    assert_eq!(pad(&mut c, 600, PAD_VIEW), 0);
    assert_eq!(pad(&mut c, 850, PAD_VIEW), 0);
    assert_eq!(drain(&mut c), [Cmd::Trunk]);
    assert_eq!(pad(&mut c, 2000, PAD_VIEW), 0);
    assert_eq!(pad(&mut c, 2100, 0), 0);
    assert!(drain(&mut c).is_empty());
}

#[test]
fn view_on_foot_works_the_trunk_only_beside_the_car() {
    let mut c = Controls::default();
    // Away from the car the button is left alone.
    assert_eq!(pad(&mut c, 0, PAD_VIEW), PAD_VIEW);
    assert_eq!(pad(&mut c, 400, PAD_VIEW), PAD_VIEW);
    assert_eq!(pad(&mut c, 410, 0), 0);
    assert!(!c.take_foot_trunk());
    c.allow_foot_trunk(500);
    assert_eq!(pad(&mut c, 500, PAD_VIEW), 0);
    assert_eq!(pad(&mut c, 600, 0), PAD_VIEW);
    assert!(!c.take_foot_trunk());
    assert_eq!(pad(&mut c, 700, 0), 0);
    c.allow_foot_trunk(800);
    assert_eq!(pad(&mut c, 800, PAD_VIEW), 0);
    assert_eq!(pad(&mut c, 1050, PAD_VIEW), 0);
    assert!(c.take_foot_trunk());
    assert_eq!(pad(&mut c, 1500, PAD_VIEW), 0);
    assert!(!c.take_foot_trunk());
    assert_eq!(pad(&mut c, 1600, 0), 0);
}

#[test]
fn native_burnout_only_exposes_both_pedals_together() {
    let mut c = in_car();
    c.filter(&mut Pad::default(), true, 0);
    c.route_pedals(0, controls::PedalRoute::Burnout);
    for (t, lt, rt, buttons, expected) in [
        (1, 1., 1., 0, (1., 1.)),
        (2, 1., 0., 0, (0., 0.)),
        (3, 1., 1., 0, (1., 1.)),
        (4, 0., 1., 0, (0., 1.)),
        (5, 1., 1., PAD_A, (0., 0.)),
        (6, 1., 0.5, 0, (0., 0.)),
    ] {
        let mut p = Pad {
            left_trigger: lt,
            right_trigger: rt,
            buttons,
            ..Default::default()
        };
        c.filter(&mut p, true, t);
        assert_eq!((p.left_trigger, p.right_trigger), expected);
        assert_eq!(c.take_triggers(), (lt, rt));
    }
}
#[test]
fn dpad_taps_dont_blink() {
    let mut c = in_car();
    for (t, k) in [(0, L), (100, 0), (210, R), (301, 0)] {
        assert_eq!(pad(&mut c, t, k), 0);
    }
    assert_eq!(drain(&mut c), [Cmd::Power, Cmd::Beam]);
}
#[test]
fn brightness() {
    assert_eq!(Off.next(false), Low);
    assert_eq!(Low.next(false), Off);
    assert_eq!(High.next(false), Off);
    assert_eq!(Off.next(true), Off);
    assert_eq!(Low.next(true), High);
    assert_eq!(High.next(true), Low);
}
#[test]
fn f6_preference_and_shift_edges() {
    let mut c = in_car();
    for (t, k) in [(0, PAD_X), (500, PAD_X), (520, 0), (540, PAD_B), (551, 0)] {
        assert_eq!(pad(&mut c, t, k), 0);
    }
    assert_eq!(drain(&mut c), [Cmd::Shift(-1), Cmd::Shift(1)]);
    c.config.prefer = false;
    assert_eq!(pad(&mut c, 600, PAD_X), 0);
    assert_eq!(pad(&mut c, 660, 0), LB);
    assert!(drain(&mut c).is_empty());
}
#[test]
fn automatic_x_toggles_weapon_without_light_or_signal_commands() {
    for speed in [0., 25.] {
        let mut c = in_car();
        c.config.prefer = false;
        c.interaction(false, Some(speed));
        for t in [0, 300] {
            assert_eq!(pad(&mut c, t, PAD_X), 0);
            assert!(c.weapon_input(t));
            assert_eq!(pad(&mut c, t + 60, 0), LB);
            assert!(c.weapon_input(t + 61));
            assert_eq!(pad(&mut c, t + 150, 0), 0);
            assert!(!c.weapon_input(t + 150));
            assert!(drain(&mut c).is_empty());
        }
        assert_eq!(pad(&mut c, 501, 0), 0);
        assert_eq!(pad(&mut c, 600, 0), 0);
        assert_eq!(pad(&mut c, 610, PAD_X), 0);
        assert_eq!(pad(&mut c, 900, PAD_X), if speed == 0. { PAD_X } else { 0 });
        assert_eq!(pad(&mut c, 950, 0), 0);
    }
}
#[test]
fn automatic_x_respects_prompts_menus_and_setting_changes() {
    let mut c = in_car();
    c.config.prefer = false;
    assert_eq!(pad(&mut c, 0, PAD_X), 0);
    c.interaction(true, Some(0.));
    assert_eq!(pad(&mut c, 10, PAD_X), PAD_X);
    assert_eq!(pad(&mut c, 20, 0), 0);
    assert_eq!(pad(&mut c, 30, PAD_X), PAD_X);
    c.interaction(false, Some(0.));
    assert_eq!(pad(&mut c, 40, 0), 0);
    pad(&mut c, 50, PAD_X);
    assert_eq!(pad(&mut c, 60, PAD_MENU), PAD_MENU);
    assert_eq!(pad(&mut c, 300, 0), 0);
    pad(&mut c, 310, PAD_X);
    c.refresh(
        ID,
        320,
        Settings {
            prefer: true,
            ..c.config
        },
        true,
    );
    assert_eq!(pad(&mut c, 330, 0), 0);
    assert!(drain(&mut c).is_empty());
    c.refresh(
        ID,
        340,
        Settings {
            prefer: false,
            lights: false,
            ..c.config
        },
        true,
    );
    assert_eq!(pad(&mut c, 350, PAD_X), PAD_X);
    assert_eq!(pad(&mut c, 360, 0), 0);
}
#[test]
fn keyboard_then_controller() {
    let mut c = in_car();
    let mut p = Pad {
        right_trigger: 0.6,
        ..Default::default()
    };
    c.filter(&mut p, true, 0);
    assert!(c.manual(0));
    c.refresh(ID, 5, c.config, true);
    assert!(c.manual(5));
    for t in [50, 100, 190, 300] {
        c.refresh(ID, t, c.config, true);
        p.left_x = 0.11;
        c.filter(&mut p, true, t);
        assert!(c.manual(t));
    }
    p.left_x = 0.61;
    c.filter(&mut p, true, 310);
    assert!(c.manual(310));
    c.config.prefer = false;
    p.right_trigger = 1.;
    c.filter(&mut p, true, 312);
    assert!(!c.manual(312));
}
#[test]
fn menu_and_disconnect() {
    let mut c = in_car();
    pad(&mut c, 1, RB);
    assert_eq!(pad(&mut c, 5, RB | PAD_MENU), PAD_MENU);
    assert_eq!(pad(&mut c, 100, PAD_X | LB), PAD_X | LB);
    c.filter(&mut Pad::default(), false, 120);
    assert!(c.manual(120));
    assert!(drain(&mut c).is_empty());
}
#[test]
fn no_action_leaks_on_car_change() {
    let mut c = in_car();
    pad(&mut c, 10, L);
    pad(&mut c, 15, 0);
    pad(&mut c, 30, RB);
    c.refresh(Some([3, 5]), 31, c.config, true);
    assert_eq!(pad(&mut c, 37, RB), 0);
    assert_eq!(pad(&mut c, 45, 0), 0);
    assert!(drain(&mut c).is_empty());
}
#[test]
fn fails_open_if_tick_stalls() {
    let mut c = in_car();
    let mut p = Pad {
        buttons: LB | PAD_X,
        ..Default::default()
    };
    c.filter(&mut p, true, 500);
    assert_eq!(p.buttons, LB | PAD_X);
    assert!(!c.manual(500));
}
#[test]
fn manual_available_on_entry_without_pad() {
    let mut c = in_car();
    pad(&mut c, 0, 0);
    c.refresh(ID, 1, c.config, true);
    assert!(c.manual(1));
    c.refresh(None, 2, c.config, false);
    c.refresh(ID, 3, c.config, true);
    assert!(c.manual(3));
    assert_eq!(pad(&mut c, 4, PAD_B), 0);
    assert!(drain(&mut c).is_empty());
    assert_eq!(pad(&mut c, 4 + 1, 0), 0);
    assert_eq!(drain(&mut c), [Cmd::Shift(1)]);
    c.refresh(Some([3, 4]), 5, c.config, true);
    assert!(c.manual(5));
}
#[test]
fn ignition_passes_accelerate_and_captures_short_brake_taps() {
    let mut c = in_car();
    c.route_pedals(0, controls::PedalRoute::Ignition);
    for (t, lt) in [(1, 0.6), (2, 0.)] {
        let mut p = Pad {
            left_trigger: lt,
            right_trigger: 0.75,
            ..Default::default()
        };
        c.filter(&mut p, true, t);
        assert_eq!((p.left_trigger, p.right_trigger), (0., 0.75));
    }
    assert_eq!(c.take_triggers(), (0.6, 0.75));
    assert_eq!(c.take_triggers(), (0., 0.75));
    c.route_pedals(3, controls::PedalRoute::Mixed);
    let mut p = Pad {
        right_trigger: 0.75,
        ..Default::default()
    };
    c.filter(&mut p, true, 4);
    assert_eq!((p.left_trigger, p.right_trigger), (0., 0.));
    assert_eq!(c.take_triggers(), (0., 0.75));
}
#[test]
fn bike_backing_uses_physical_throttle_only_and_releases_on_exit() {
    let mut c = in_car();
    c.route_pedals(0, controls::PedalRoute::BikeReverse);
    for (t, btn, lt, rt, roll) in [
        (1, 0, 0., 0.01, 0.),
        (2, 0, 0., 0.7, 0.7),
        (3, PAD_A, 0., 0.8, 0.),
        (4, 0, 0.4, 1., 0.),
        (5, 0, 0.3, 0., 0.),
        (70, 0, 0., 0.9, 0.9),
    ] {
        let mut p = Pad {
            buttons: btn,
            left_trigger: lt,
            right_trigger: rt,
            ..Default::default()
        };
        c.filter(&mut p, true, t);
        assert_eq!((p.left_trigger, p.right_trigger), (roll, 0.));
        assert_eq!(c.take_triggers(), (lt, rt));
    }
    c.refresh(None, 80, c.config, false);
    let mut p = Pad {
        right_trigger: 0.6,
        ..Default::default()
    };
    c.filter(&mut p, true, 81);
    assert_eq!((p.left_trigger, p.right_trigger), (0., 0.6));
}
#[test]
fn unavailable_manual_gearbox_does_not_toggle_lights() {
    let mut c = in_car();
    c.gearbox = false;
    assert_eq!(pad(&mut c, 0, PAD_X | PAD_B), 0);
    assert!(drain(&mut c).is_empty());
}
#[test]
fn do_not_affect_other_inputs() {
    let mut c = in_car();
    let mut p = Pad {
        buttons: PAD_A | PAD_Y | PAD_LEFT_THUMB | LB,
        left_x: 0.75,
        right_trigger: 1.,
        left_trigger: 0.,
        ..Default::default()
    };
    c.filter(&mut p, true, 1);
    assert_eq!(p.buttons, PAD_A | PAD_Y | PAD_LEFT_THUMB);
    assert_eq!((p.left_x, p.right_trigger, p.left_trigger), (0.75, 1., 0.));
}
#[test]
fn allowed_vehicles() {
    use pengvin_mod::vehicles::{VEHICLES, VehicleCategory as C};
    assert!(game::road(0x321B763D05866BAD).is_some());
    assert!(game::road(0).is_none());
    for v in VEHICLES {
        match v.category {
            C::Boats | C::Helicopters | C::Planes | C::Bicycles | C::TrailersTrains => {
                assert!(game::road(v.key).is_none())
            }
            C::Motorcycles => assert_eq!(game::road(v.key), Some(C::Motorcycles)),
            _ => {}
        }
    }
}
#[test]
fn rapid_return_to_trigger() {
    let mut c = in_car();
    let mut p = Pad::default();
    c.filter(&mut p, true, 0);
    c.refresh(ID, 1, c.config, true);
    c.refresh(ID, 18, c.config, true);
    p.right_trigger = 0.85;
    c.filter(&mut p, true, 28);
    assert!(c.manual(28));
    c.refresh(ID, 200, c.config, true);
    c.filter(&mut p, true, 200);
    assert!(c.manual(200));
}
#[test]
fn manual_downshift_with_controller_after_refresh() {
    let mut c = in_car();
    c.refresh(ID, 0, c.config, true);
    assert_eq!(pad(&mut c, 190, PAD_X), 0);
    assert_eq!(drain(&mut c), [Cmd::Shift(-1)]);
    assert!(c.manual(190));
}
#[test]
fn brake_routing_resumes_after_stale_input() {
    let mut c = in_car();
    let raw = Pad {
        left_trigger: 0.45,
        right_trigger: 0.8,
        ..Default::default()
    };
    let mut p = raw;
    c.filter(&mut p, true, 0);
    assert_eq!((p.left_trigger, p.right_trigger), (0., 0.));
    assert_eq!(c.take_triggers(), (0.45, 0.8));
    c.route_pedals(0, controls::PedalRoute::Mixed);
    let mut p = raw;
    c.filter(&mut p, true, 1);
    assert_eq!(c.take_triggers(), (0.45, 0.8));
    assert_eq!((p.left_trigger, p.right_trigger), (0., 0.));
    let mut p = raw;
    c.filter(&mut p, true, 49);
    assert_eq!((p.left_trigger, p.right_trigger), (0.45, 0.8));
    c.route_pedals(50, controls::PedalRoute::Mixed);
    c.refresh(ID, 51, c.config, true);
    c.filter(&mut p, true, 52);
    assert_eq!((p.left_trigger, p.right_trigger), (0., 0.));
}
#[test]
fn brake_tap_lasts_one_tick_and_held_pressure_tracks_the_trigger() {
    let mut c = in_car();
    for (t, lt) in [(0, 0.02), (1, 0.4), (2, 0.58), (3, 0.)] {
        let mut p = Pad {
            left_trigger: lt,
            ..Default::default()
        };
        c.filter(&mut p, true, t);
        assert_eq!(p.left_trigger, 0.);
    }
    assert_eq!(c.take_triggers(), (0.58, 0.));
    assert_eq!(c.take_triggers(), (0., 0.));
    for lt in [0.85, 0.23] {
        let mut p = Pad {
            left_trigger: lt,
            ..Default::default()
        };
        c.filter(&mut p, true, 5);
        assert_eq!(p.left_trigger, 0.);
    }
    assert_eq!(c.take_triggers(), (0.23, 0.));
}
#[test]
fn pending_brake_never_leaks_into_another_car_or_automatic() {
    let mut c = in_car();
    let raw = Pad {
        left_trigger: 1.,
        ..Default::default()
    };
    let mut p = raw;
    c.filter(&mut p, true, 1);
    c.filter(&mut Pad::default(), true, 2);
    c.refresh(Some([13, 15]), 3, c.config, true);
    assert_eq!(c.take_triggers(), (0., 0.));
    c.config.prefer = false;
    let mut p = raw;
    c.filter(&mut p, true, 4);
    assert_eq!(p.left_trigger, 1.);
}

#[test]
fn phone_owns_buttons_until_closing_press_is_released() {
    let mut c = in_car();
    assert_eq!(pad(&mut c, 1, PAD_DPAD_UP), PAD_DPAD_UP);
    for t in [10, 315, 620, 740, 2100] {
        c.phone_focus(t, true, true);
        for key in [PAD_A, PAD_B, PAD_X, PAD_Y, L, R, LB, RB] {
            assert_eq!(pad(&mut c, t, key), key);
            assert!(!c.handbrake(t));
            pad(&mut c, t, 0);
        }
    }
    assert_eq!(pad(&mut c, 2200, PAD_B), PAD_B);
    assert_eq!(pad(&mut c, 2500, PAD_B), PAD_B);
    pad(&mut c, 2501, 0);
    assert!(drain(&mut c).is_empty());
    assert_eq!(pad(&mut c, 2502, PAD_B), 0);
    assert!(drain(&mut c).is_empty());
    assert_eq!(pad(&mut c, 2502 + 1, 0), 0);
    assert_eq!(drain(&mut c), [Cmd::Shift(1)]);
}

#[test]
fn wheels_own_whole_pad_including_radio() {
    for opener in [LB, L, R, PAD_MENU] {
        let mut c = in_car();
        pad(&mut c, 0, opener);
        let held = 260;
        assert_eq!(pad(&mut c, held, opener), opener);
        drain(&mut c);
        for t in [held + 40, held + 300, 2000] {
            c.refreshed = t;
            let buttons = opener | L | LB | RB | PAD_X | PAD_B | PAD_Y | PAD_A;
            let expected = buttons;
            let mut p = Pad {
                buttons,
                left_trigger: 0.8,
                right_trigger: 0.7,
                ..Default::default()
            };
            c.filter(&mut p, true, t);
            assert_eq!(
                (p.buttons, p.left_trigger, p.right_trigger),
                (expected, 0.8, 0.7)
            );
            assert_eq!(c.take_triggers(), (0., 0.));
            assert!(!c.handbrake(t));
            assert!(drain(&mut c).is_empty());
            pad(&mut c, t + 1, opener);
        }
        pad(&mut c, 2050, 0);
        assert_eq!(pad(&mut c, 2300, PAD_B), 0);
        assert!(drain(&mut c).is_empty());
        assert_eq!(pad(&mut c, 2300 + 1, 0), 0);
        assert_eq!(drain(&mut c), [Cmd::Shift(1)]);
    }
}

#[test]
fn mode_change_stops_injected_pulses() {
    let mut c = in_car();
    pad(&mut c, 0, LB);
    assert_eq!(pad(&mut c, 30, 0), L);
    assert_eq!(pad(&mut c, 33, 0), L);
    c.refresh(
        ID,
        34,
        Settings {
            prefer: false,
            ..c.config
        },
        true,
    );
    assert_eq!(pad(&mut c, 35, PAD_A), PAD_A);
}

#[test]
fn interaction_keeps_x_for_taps_holds_and_release_in_both_layouts() {
    for inverse in [false, true] {
        let mut c = in_car();
        c.config.invert = inverse;
        c.interaction(true, Some(0.));
        assert_eq!(pad(&mut c, 0, PAD_X), PAD_X);
        pad(&mut c, 15, 0);
        assert_eq!(pad(&mut c, 50, PAD_X), PAD_X);
        for t in 51..850 {
            c.interaction(t < 735, Some(0.));
            assert_eq!(pad(&mut c, t, PAD_X), PAD_X);
        }
        pad(&mut c, 850, 0);
        assert!(drain(&mut c).is_empty());
        assert_eq!(pad(&mut c, 851, PAD_X), 0);
        assert!(drain(&mut c).is_empty());
        pad(&mut c, 890, 0);
        assert_eq!(drain(&mut c), [Cmd::Shift(if inverse { 1 } else { -1 })]);
    }
}

#[test]
fn prompt_appearing_mid_press_gives_held_x_back_and_drops_stale_shift() {
    let mut c = in_car();
    assert_eq!(pad(&mut c, 0, PAD_X), 0);
    c.interaction(true, Some(0.));
    assert_eq!(pad(&mut c, 16, PAD_X), PAD_X);
    assert!(drain(&mut c).is_empty());
    assert_eq!(pad(&mut c, 32, PAD_B), 0);
    assert!(drain(&mut c).is_empty());
    assert_eq!(pad(&mut c, 32 + 1, 0), 0);
    assert_eq!(drain(&mut c), [Cmd::Shift(1)]);
}

#[test]
fn service_back_survives_navigation_and_waiting_in_both_layouts() {
    for invert in [false, true] {
        for prompt in [false, true] {
            let mut c = in_car();
            c.config.invert = invert;
            c.interaction(prompt, Some(0.));
            assert_eq!(pad(&mut c, 0, PAD_X), if prompt { PAD_X } else { 0 });
            assert_eq!(pad(&mut c, 250, PAD_X), PAD_X);
            c.interaction(false, Some(0.));
            pad(&mut c, 700, 0);
            for (at, key) in [(800, PAD_DPAD_DOWN), (1500, PAD_DPAD_UP)] {
                assert_eq!(pad(&mut c, at, key), key);
                pad(&mut c, at + 60, 0);
                assert!(c.manual(at + 60));
            }
            for t in (1600..60_000).step_by(100) {
                c.refresh(ID, t, c.config, true);
                c.interaction(false, Some(0.));
                c.list_menu(false, false);
            }
            assert_eq!(pad(&mut c, 60_000, PAD_B), PAD_B);
            assert_eq!(pad(&mut c, 60_120, PAD_B), PAD_B);
            pad(&mut c, 60_160, 0);
            assert!(drain(&mut c).is_empty());
            assert_eq!(pad(&mut c, 60_200, PAD_B), 0);
            assert!(drain(&mut c).is_empty());
            assert_eq!(pad(&mut c, 60_200 + 1, 0), 0);
            assert_eq!(drain(&mut c), [Cmd::Shift(if invert { -1 } else { 1 })]);
        }
    }
}

#[test]
fn service_back_resets_on_confirm_keyboard_exit_departure_or_seat_change() {
    for scenario in 0..4 {
        let mut c = in_car();
        c.interaction(false, Some(0.));
        pad(&mut c, 0, PAD_X);
        assert_eq!(pad(&mut c, 300, PAD_X), PAD_X);
        pad(&mut c, 320, 0);
        match scenario {
            0 => assert_eq!(pad(&mut c, 350, PAD_A), PAD_A),
            1 => c.list_menu(false, true),
            2 => c.interaction(false, Some(2.5)),
            _ => c.refresh(Some([3, 4]), 350, c.config, true),
        }
        pad(&mut c, 360, 0);
        assert_eq!(pad(&mut c, 380, PAD_B), 0);
        assert!(drain(&mut c).is_empty());
        assert_eq!(pad(&mut c, 380 + 1, 0), 0);
        assert_eq!(drain(&mut c), [Cmd::Shift(1)]);
    }
}

#[test]
fn native_list_accepts_back_even_when_opened_without_x() {
    let mut c = in_car();
    c.interaction(false, Some(0.));
    c.list_menu(true, false);
    for key in [PAD_DPAD_UP, PAD_A, PAD_B] {
        assert_eq!(pad(&mut c, 50, key), key);
    }
    c.list_menu(false, false);
    assert_eq!(pad(&mut c, 80, PAD_B), PAD_B);
    assert!(drain(&mut c).is_empty());
    pad(&mut c, 90, 0);
    assert_eq!(pad(&mut c, 100, PAD_B), 0);
    assert!(drain(&mut c).is_empty());
    assert_eq!(pad(&mut c, 100 + 1, 0), 0);
    assert_eq!(drain(&mut c), [Cmd::Shift(1)]);
}

#[test]
fn slow_x_without_prompt_passes_holds_and_shifts_once_on_tap() {
    for speed in [Some(0.), Some(2.49), None] {
        for inverse in [false, true] {
            for hold in [180, 250, 500] {
                let mut c = in_car();
                c.config.invert = inverse;
                c.config.hold = hold;
                c.interaction(false, speed);
                assert_eq!(pad(&mut c, 0, PAD_X), 0);
                assert_eq!(pad(&mut c, hold - 1, PAD_X), 0);
                assert!(drain(&mut c).is_empty());
                for t in [hold, hold + 1, 1500, 2500] {
                    assert_eq!(pad(&mut c, t, PAD_X), PAD_X);
                    assert!(drain(&mut c).is_empty());
                }
                pad(&mut c, 2501, 0);
                assert!(drain(&mut c).is_empty());
                assert_eq!(pad(&mut c, 2600, PAD_X), 0);
                assert!(drain(&mut c).is_empty());
                pad(&mut c, 2600 + hold - 1, 0);
                assert_eq!(drain(&mut c), [Cmd::Shift(if inverse { 1 } else { -1 })]);
                pad(&mut c, 3300, 0);
                assert!(drain(&mut c).is_empty());
            }
        }
    }
}

#[test]
fn x_press_keeps_its_route_across_speed_changes() {
    let mut c = in_car();
    c.interaction(false, Some(2.5));
    assert_eq!(pad(&mut c, 1, PAD_X), 0);
    assert_eq!(drain(&mut c), [Cmd::Shift(-1)]);
    c.interaction(false, Some(0.));
    assert_eq!(pad(&mut c, 320, PAD_X), 0);
    pad(&mut c, 330, 0);
    assert_eq!(pad(&mut c, 340, PAD_X), 0);
    c.interaction(false, Some(3.));
    assert_eq!(pad(&mut c, 590, PAD_X), PAD_X);
    assert_eq!(pad(&mut c, 600, PAD_X), PAD_X);
    pad(&mut c, 610, 0);
    assert!(drain(&mut c).is_empty());
}

#[test]
fn fast_x_tap_cannot_turn_into_reverse_at_rest() {
    let mut c = in_car();
    for speed in [Some(2.2), None] {
        c.interaction(false, speed);
        pad(&mut c, 0, PAD_X);
        pad(&mut c, 90, 0);
        c.interaction(false, Some(0.));
        assert!(drain(&mut c).is_empty());
    }
    pad(&mut c, 100, PAD_X);
    pad(&mut c, 190, 0);
    assert_eq!(drain(&mut c), [Cmd::Shift(-1)]);
}

#[test]
fn pending_x_yields_to_late_prompt_and_cancels_on_context_change() {
    for scenario in 0..6 {
        let mut c = in_car();
        c.interaction(false, Some(0.));
        assert_eq!(pad(&mut c, 1, PAD_X), 0);
        match scenario {
            0 => {
                c.interaction(true, Some(0.));
                assert_eq!(pad(&mut c, 20, PAD_X), PAD_X);
                c.interaction(false, Some(0.));
                assert_eq!(pad(&mut c, 40, PAD_X), PAD_X);
            }
            1 => c.refresh(ID, 20, Settings::default(), true),
            2 => c.refresh(ID, 20, c.config, false),
            3 => c.refresh(None, 20, c.config, false),
            4 => {
                c.phone_focus(20, true, true);
            }
            _ => {
                pad(&mut c, 20, PAD_DPAD_DOWN | PAD_X);
            }
        }
        pad(&mut c, 60, 0);
        assert!(drain(&mut c).is_empty());
    }
}

#[test]
fn one_tap_switches_both_ways_after_native_cancel() {
    for (key, direction, old) in [(LB, L, [false, true]), (RB, R, [true, false])] {
        let mut c = in_car();
        c.observe_signals(old.map(Some), 0);
        assert_eq!(pad(&mut c, 5, key), 0);
        assert_eq!(pad(&mut c, 35, 0), direction);
        c.observe_signals([Some(false); 2], 55);
        assert_eq!(pad(&mut c, 90, 0), direction);
        assert_eq!(pad(&mut c, 110, 0), 0);
        c.observe_signals([Some(false); 2], 120);
        assert_eq!(pad(&mut c, 121, 0), 0);
        c.observe_signals([Some(false); 2], 150);
        assert_eq!(pad(&mut c, 152, 0), direction);
        for t in [225, 260, 310] {
            c.observe_signals([Some(false); 2], t);
            assert_eq!(pad(&mut c, t, 0), 0);
        }
        assert!(drain(&mut c).is_empty());
    }
}

#[test]
fn only_retry_confirmed_opposite_cancellation() {
    for (initial, observed) in [
        ([false, true], [Some(false); 2]),          // same side
        ([false, false], [Some(false); 2]),         // normal activation
        ([true, true], [Some(false); 2]),           // hazards
        ([true, false], [Some(false), Some(true)]), // native switch then auto-cancel
        ([true, false], [None, Some(false)]),
        ([true, false], [Some(true), None]),
    ] {
        let mut c = in_car();
        c.observe_signals(initial.map(Some), 0);
        pad(&mut c, 1, RB);
        assert_eq!(pad(&mut c, 10, 0), R);
        c.observe_signals(observed, 25);
        assert_eq!(pad(&mut c, 85, 0), 0);
        c.observe_signals([Some(false); 2], 130);
        assert_eq!(pad(&mut c, 132, 0), 0);
    }
}

#[test]
fn signal_switch_cannot_survive_interruption_or_timeout() {
    for key in [LB, LB | RB, PAD_MENU, PAD_DPAD_UP, L, 0] {
        let mut c = in_car();
        c.observe_signals([Some(true), Some(false)], 0);
        pad(&mut c, 1, RB);
        assert_eq!(pad(&mut c, 10, 0), R);
        assert_eq!(pad(&mut c, 85, 0), 0);
        pad(&mut c, 100, key);
        let t = if key == 0 { 285 } else { 145 };
        c.observe_signals([Some(false); 2], t);
        assert_eq!(pad(&mut c, t, key) & R, 0);
    }
}

#[test]
fn single_shoulder_cancels_hazards_without_starting_a_signal() {
    for (key, direction) in [(LB, L), (RB, R)] {
        let mut c = in_car();
        c.set_hazards(true);
        assert_eq!(pad(&mut c, 0, key), 0);
        assert_eq!(pad(&mut c, 40, 0), 0);
        assert_eq!(drain(&mut c), [Cmd::EndHazard]);
        c.set_hazards(false);
        c.observe_signals([Some(false); 2], 130);
        assert_eq!(pad(&mut c, 155, 0), 0);
        assert_eq!(pad(&mut c, 170, key), 0);
        assert_eq!(pad(&mut c, 190, 0), direction);
    }
}

#[test]
fn cancel_even_if_hazard_start_has_not_reached_the_game_yet() {
    let mut c = in_car();
    for (t, input) in [(0, LB | RB), (255, LB | RB), (260, 0), (270, LB), (290, 0)] {
        assert_eq!(pad(&mut c, t, input), 0);
    }
    assert_eq!(drain(&mut c), [Cmd::Hazard, Cmd::EndHazard]);
}

#[test]
fn vanilla_share_works_in_both_modes_and_respects_menu_and_disconnect() {
    for prefer in [false, true] {
        let mut c = in_car();
        c.config.custom = false;
        c.config.prefer = prefer;
        pad(&mut c, 1, 0);
        assert!(c.xbox_shortcuts([1, 2], 1, Some(false)).1);
        assert!(!c.xbox_shortcuts([1, 2], 2, None).1);
        assert_eq!(pad(&mut c, 3, PAD_MENU), PAD_MENU);
        assert!(!c.xbox_shortcuts([1, 2], 3, Some(false)).1);
        pad(&mut c, 4, 0);
        pad(&mut c, 200, 0);
        assert!(c.xbox_shortcuts([1, 2], 200, Some(false)).1);
        c.phone_focus(201, true, true);
        assert!(!c.xbox_shortcuts([1, 2], 201, Some(false)).1);
        c.phone_focus(202, true, false);
        c.filter(&mut Pad::default(), false, 203);
        assert!(!c.xbox_shortcuts([1, 2], 203, Some(false)).1);
    }
}

#[test]
fn share_requires_active_driver() {
    let mut c = in_car();
    assert!(!c.xbox_shortcuts([1, 2], 0, Some(false)).1);
    pad(&mut c, 1, 0);
    assert!(c.xbox_shortcuts([1, 2], 1, Some(false)).1);
    assert!(!c.xbox_shortcuts([3, 4], 1, Some(false)).1);
    assert!(!c.xbox_shortcuts([1, 2], 500, Some(false)).1);
    c.list_menu(true, false);
    assert!(!c.xbox_shortcuts([1, 2], 3, Some(false)).1);
    c.list_menu(false, false);
    c.phone_focus(4, true, true);
    assert!(!c.xbox_shortcuts([1, 2], 5, Some(false)).1);
    pad(&mut c, 501, PAD_MENU);
    assert!(!c.xbox_shortcuts([1, 2], 501, Some(false)).1);
}

#[test]
fn physical_b_separates_door_from_shift_at_all_speeds() {
    for speed in [None, Some(0.), Some(2.), Some(25.)] {
        for invert in [false, true] {
            for hold in [180, 250, 500] {
                let mut c = in_car();
                c.config.invert = invert;
                c.config.hold = hold;
                c.interaction(false, speed);
                assert_eq!(pad(&mut c, 0, PAD_B), 0);
                assert_eq!(pad(&mut c, hold - 1, PAD_B), 0);
                assert!(drain(&mut c).is_empty());
                assert_eq!(pad(&mut c, hold, PAD_B), PAD_B);
                assert_eq!(pad(&mut c, hold + 70, PAD_B), PAD_B);
                assert_eq!(pad(&mut c, hold + 80, 0), 0);
                assert!(drain(&mut c).is_empty());
                assert_eq!(pad(&mut c, 700, PAD_B), 0);
                assert_eq!(pad(&mut c, 700 + hold - 1, 0), 0);
                assert_eq!(drain(&mut c), [Cmd::Shift(if invert { -1 } else { 1 })]);
            }
        }
    }
}

#[test]
fn phone_cancels_pending_b_without_deferred_shift() {
    let mut c = in_car();
    assert_eq!(pad(&mut c, 0, PAD_B), 0);
    c.phone_focus(10, true, true);
    assert_eq!(pad(&mut c, 20, PAD_B), PAD_B);
    pad(&mut c, 40, 0);
    pad(&mut c, 410, 0);
    assert!(drain(&mut c).is_empty());
}

fn vanilla(manual: bool) -> Controls {
    let mut c = in_car();
    c.refresh(
        ID,
        1,
        Settings {
            custom: false,
            prefer: manual,
            lights: false,
            indicators: false,
            ..Default::default()
        },
        true,
    );
    c.interaction(false, Some(12.));
    c
}
#[test]
fn vanilla_taps_shift_and_holds_reach_the_game() {
    for speed in [0., 12., 42.] {
        for (button, delta) in [(PAD_X, -1), (PAD_B, 1)] {
            let mut c = vanilla(true);
            c.interaction(false, Some(speed));
            assert_eq!(pad(&mut c, 10, button), 0);
            assert!(drain(&mut c).is_empty());
            assert_eq!(pad(&mut c, 190, 0), 0);
            assert_eq!(drain(&mut c), [Cmd::Shift(delta)]);
            assert_eq!(pad(&mut c, 300, button), 0);
            assert_eq!(pad(&mut c, 549, button), 0);
            assert_eq!(pad(&mut c, 550, button), button);
            assert_eq!(pad(&mut c, 800, button), button);
            assert_eq!(pad(&mut c, 820, 0), 0);
            assert!(drain(&mut c).is_empty());
        }
    }
}
#[test]
fn vanilla_passthrough_and_phone_priority() {
    for manual in [true, false] {
        for button in [
            L,
            R,
            LB,
            RB,
            LB | RB,
            PAD_VIEW,
            PAD_DPAD_DOWN | PAD_A,
            PAD_Y,
            PAD_X,
            PAD_B,
        ] {
            let mut c = vanilla(manual);
            if manual && button & (PAD_X | PAD_B) != 0 {
                c.phone_focus(1, true, true);
            }
            for t in [10, 100, 260] {
                assert_eq!(pad(&mut c, t, button), button);
            }
            assert_eq!(pad(&mut c, 270, 0), 0);
            assert!(drain(&mut c).is_empty());
        }
    }
    let mut c = vanilla(true);
    c.interaction(true, Some(0.));
    assert_eq!(pad(&mut c, 10, PAD_X), PAD_X);
    pad(&mut c, 50, 0);
    assert!(drain(&mut c).is_empty());
}
#[test]
fn mapped_buttons_never_fire_two_commands() {
    for (key, output, expected) in [
        (LB, 0, Some(Cmd::Shift(-1))),
        (RB, 0, Some(Cmd::Shift(1))),
        (L, L, None),
        (R, R, None),
        (PAD_X, 0, Some(Cmd::Power)),
        (PAD_B, 0, Some(Cmd::Beam)),
        (LB | RB, 0, Some(Cmd::Hazard)),
    ] {
        let mut c = in_car();
        c.config.layout.taps = [2, 3, 4, 5, 0, 1];
        assert_eq!(pad(&mut c, 10, key), 0);
        assert_eq!(pad(&mut c, 110, 0), output);
        assert_eq!(drain(&mut c), expected.into_iter().collect::<Vec<_>>());
    }
}

#[test]
fn down_and_a_belong_to_the_game() {
    let mut c = in_car();
    for t in [0, 10, 300] {
        assert_eq!(pad(&mut c, t, PAD_DPAD_DOWN | PAD_A), PAD_DPAD_DOWN | PAD_A);
        assert!(drain(&mut c).is_empty());
    }
}

#[test]
fn notification_directions_do_not_disable_driving() {
    for direction in [PAD_DPAD_UP, PAD_DPAD_DOWN] {
        let mut c = in_car();
        assert_eq!(pad(&mut c, 1, direction), direction);
        assert!(c.manual(1));
        assert_eq!(pad(&mut c, 30, PAD_X), 0);
        pad(&mut c, 40, 0);
        assert_eq!(drain(&mut c), [Cmd::Shift(-1)]);
    }
}

#[test]
fn call_keeps_custom_shifts_and_lights() {
    for taps in [[0, 1, 2, 3, 4, 5], [2, 3, 4, 5, 0, 1]] {
        let mut c = in_car();
        c.config.layout.taps = taps;
        let key = |i: usize| bindings::KEYS[taps[i] as usize];
        assert!(c.phone_focus(0, true, true));
        assert!(!c.phone_focus(1, true, false));
        for (step, action) in [4, 5, 2, 0].into_iter().enumerate() {
            let t = 10 + step as u64 * 20;
            assert_eq!(pad(&mut c, t, key(action)), 0);
            assert!(!c.phone_focus(t + 2, true, false));
            assert!(c.manual(t + 2));
            assert_eq!(pad(&mut c, t + 5, 0), if action == 0 { L } else { 0 });
        }
        assert_eq!(drain(&mut c), [Cmd::Shift(-1), Cmd::Shift(1), Cmd::Power]);
    }
}

#[test]
fn call_b_hold_passes_through_without_shift_and_x_can_select_reverse() {
    let mut c = in_car();
    c.interaction(false, Some(0.));
    c.phone_focus(1, true, false);
    assert_eq!(pad(&mut c, 5, PAD_X), 0);
    c.phone_focus(20, true, false);
    pad(&mut c, 30, 0);
    assert_eq!(drain(&mut c), [Cmd::Shift(-1)]);
    for t in [40, 165, 289, 290, 320] {
        c.phone_focus(t, true, false);
        assert_eq!(pad(&mut c, t, PAD_B), if t < 290 { 0 } else { PAD_B });
    }
    c.phone_focus(330, false, false);
    pad(&mut c, 340, 0);
    assert!(drain(&mut c).is_empty());
}

#[test]
fn active_call_receives_b_immediately_but_only_taps_shift() {
    for custom in [true, false] {
        let mut c = in_car();
        c.config.custom = custom;
        c.phone_focus(1, true, false);
        c.phone_b = phone_focus::PhoneB::HangUp;
        assert_eq!(pad(&mut c, 2, PAD_B), PAD_B);
        assert_eq!(pad(&mut c, 60, 0), 0);
        assert_eq!(drain(&mut c), [Cmd::Shift(1)]);
        for t in [90, 160, 300, 341, 510] {
            if t == 160 {
                c.phone_b = phone_focus::PhoneB::Driving;
            }
            assert_eq!(pad(&mut c, t, PAD_B), PAD_B);
        }
        pad(&mut c, 550, 0);
        assert!(drain(&mut c).is_empty());
    }
}

#[test]
fn decline_is_immediate_and_does_not_shift_even_after_prompt_disappears() {
    for custom in [false, true] {
        let mut c = in_car();
        c.config.custom = custom;
        c.phone_b = phone_focus::PhoneB::Decline;
        assert_eq!(pad(&mut c, 10, PAD_B), PAD_B);
        c.phone_b = phone_focus::PhoneB::Driving;
        assert_eq!(pad(&mut c, 20, PAD_B), 0);
        pad(&mut c, 35, 0);
        assert!(drain(&mut c).is_empty());
        assert_eq!(pad(&mut c, 40, PAD_B), 0);
        pad(&mut c, 65, 0);
        assert_eq!(drain(&mut c), [Cmd::Shift(1)]);
    }
}

#[test]
fn handbrake_at_rest_keeps_the_brake_signal_steady() {
    for (speed, seen_by_game) in [(0., false), (8., true)] {
        let mut c = in_car();
        c.interaction(false, Some(speed));
        c.route_pedals(10, controls::PedalRoute::ForwardBrake);
        let mut p = Pad {
            buttons: PAD_A,
            left_trigger: 0.8,
            ..Default::default()
        };
        c.filter(&mut p, true, 20);
        assert_eq!(p.buttons & PAD_A != 0, seen_by_game);
        assert_eq!(p.left_trigger != 0., seen_by_game);
        // The mod itself still knows about the handbrake and the foot brake.
        assert!(c.handbrake(20));
        assert_eq!(c.take_triggers().0, 0.8);
    }
}
