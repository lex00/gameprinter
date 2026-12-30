//! gp_controls.wasm's exports, wasm32 only: numbers in, numbers out, no
//! memory shared with the page. scripts/web/page/controls.js is the one
//! caller; every page that plays a game imports it.

#![allow(unsafe_code)]

use std::cell::RefCell;

use crate::{Controls, Layout, Options, RawPad, analog};

thread_local! {
    static CONTROLS: RefCell<Controls> = RefCell::new(Controls::default());
    /// The triggers of the pad handed in next ([`gp_controls_triggers`]).
    static TRIGGERS: RefCell<[f32; 2]> = const { RefCell::new([0.0; 2]) };
    static CALIBRATION: RefCell<Option<crate::Calibration>> = const { RefCell::new(None) };
}

/// Starts the controls over in a layout: 1 an arcade cabinet's, 2 the
/// four lanes', else the NES's. The settings stay.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_layout(arcade: u32) {
    CONTROLS.with(|c| {
        let mut c = c.borrow_mut();
        let opts = c.options();
        let layout = match arcade {
            1 => Layout::Arcade,
            2 => Layout::Lanes,
            _ => Layout::Nes,
        };
        *c = Controls::new(layout, opts);
    });
}

/// The timing's settings: the lead and the assist in ms, and the lever's
/// travel as a percent of its reach. Each is kept inside its range.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_options(lead_ms: f64, assist_ms: f64, stick_travel: f64) {
    CONTROLS.with(|c| {
        let mut c = c.borrow_mut();
        let offset_ms = c.options().offset_ms;
        c.set_options(Options {
            lead_ms,
            assist_ms,
            stick_travel,
            offset_ms,
        });
    });
}

/// The sound offset in ms, kept inside its range
/// ([`crate::SOUND_OFFSET_MS`]): how long after a frame is played the
/// person hears it. `gp_controls_option(3)` reads it back.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_offset(ms: f64) {
    CONTROLS.with(|c| {
        let mut c = c.borrow_mut();
        let opts = Options {
            offset_ms: ms,
            ..c.options()
        };
        c.set_options(opts);
    });
}

/// Starts finding the sound offset by ear ([`crate::Calibration`]): the
/// page plays a click every `period` ms from `first`, by the clock the
/// presses are timed on.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_calibrate(first: f64, period: f64) {
    CALIBRATION.with(|c| *c.borrow_mut() = Some(crate::Calibration::new(first, period)));
}

/// A press at `t` while a calibration runs: how many it has counted, 0
/// with none running.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_calibrate_press(t: f64) -> u32 {
    CALIBRATION.with(|c| c.borrow_mut().as_mut().map_or(0, |c| c.press(t) as u32))
}

/// The offset the calibration proposes, in ms: NaN before its last press
/// and with none running.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_calibrated() -> f64 {
    CALIBRATION
        .with(|c| {
            let c = c.borrow();
            c.as_ref().and_then(crate::Calibration::offset)
        })
        .unwrap_or(f64::NAN)
}

/// A connected gamepad as it reads now: the browser's index, its pressed
/// buttons (bit i for `buttons[i]`) and its first four axes (NaN for one
/// it hasn't got). Called for each pad in the browser's order, before
/// [`gp_controls_set`].
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_pad(index: u32, buttons: u32, a0: f32, a1: f32, a2: f32, a3: f32) {
    CONTROLS.with(|c| {
        c.borrow_mut().pad(RawPad {
            index,
            buttons,
            axes: [a0, a1, a2, a3],
            triggers: TRIGGERS.take(),
        });
    });
}

/// How far the triggers of the pad the next [`gp_controls_pad`] hands in
/// are pressed, 0 to 1 each.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_triggers(left: f32, right: f32) {
    TRIGGERS.set([left, right]);
}

/// [`gp_controls_set`] with the keys held that stand in for a right stick
/// and the triggers ([`analog::stand_in`]'s bits).
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_set_with(keys: u32, stand: u32, t: f64) -> u32 {
    CONTROLS.with(|c| c.borrow_mut().set_with(keys, stand, t))
}

/// The buttons fingers hold on the page's own buttons from time `t` (ms)
/// on, in the layout's bits ([`Controls::touch`]). The buttons the
/// controls give.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_touch(bits: u32, t: f64) -> u32 {
    CONTROLS.with(|c| c.borrow_mut().touch(bits, t))
}

/// What made the newest press ([`crate::Kind`]): 0 the keys (and before
/// any), 1 a gamepad, 2 a finger.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_kind() -> u32 {
    CONTROLS.with(|c| c.borrow().kind().code())
}

/// A finger pressed something of the page that is no button of the
/// layout: the newest press is a touch ([`Controls::touched`]).
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_touched() {
    CONTROLS.with(|c| c.borrow_mut().touched());
}

/// The pointer at time `t`: `state` 0 gone, 1 over the picture, 2 pressed,
/// at `x`, `y` from the corner of the picture, which is `w` by `h`, all in
/// the page's own pixels ([`analog::spot`]).
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_pointer(x: f64, y: f64, w: f64, h: f64, state: u32, t: f64) {
    let spot = if state == 0 {
        None
    } else {
        analog::spot(x, y, w, h, state == 2)
    };
    CONTROLS.with(|c| c.borrow_mut().pointer(spot, t));
}

/// An axis the last frame taken read ([`analog::AXES`]): -127 to 127, 0
/// for another number.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_axis(which: usize) -> i32 {
    CONTROLS.with(|c| {
        let axes = c.borrow().reading().axes;
        axes.get(which).copied().map_or(0, i32::from)
    })
}

/// The pointer the last frame taken read: `which` 0 its state (0 none, 1
/// over the picture, 2 pressed), 1 and 2 its place across and down in
/// [`analog::PLACE_ONE`]ths of the picture.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_spot(which: u32) -> u32 {
    CONTROLS.with(|c| {
        let Some(s) = c.borrow().reading().spot else {
            return 0;
        };
        match which {
            0 => 1 + u32::from(s.down),
            1 => s.x,
            2 => s.y,
            _ => 0,
        }
    })
}

/// The controls at time `t` (ms): the pads handed in since the last call
/// with the keyboard's buttons `keys` in the layout's bits. The buttons
/// they give.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_set(keys: u32, t: f64) -> u32 {
    CONTROLS.with(|c| c.borrow_mut().set(keys, t))
}

/// The buttons the game frame at time `t` reads, at `now`.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_take(t: f64, now: f64) -> u32 {
    CONTROLS.with(|c| c.borrow_mut().take(t, now))
}

/// One of the settings as kept, inside its range: 0 the lead, 1 the
/// assist (ms), 2 the lever's travel (a percent), 3 the sound offset (ms);
/// NaN for another.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_option(which: u32) -> f64 {
    CONTROLS.with(|c| {
        let o = c.borrow().options();
        match which {
            0 => o.lead_ms,
            1 => o.assist_ms,
            2 => o.stick_travel,
            3 => o.offset_ms,
            _ => f64::NAN,
        }
    })
}

/// The newest press let go: the ms it was held, -1 before the first.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_last_ms() -> f64 {
    CONTROLS.with(|c| c.borrow().last_press().map_or(-1.0, |p| p.0))
}

/// The frames that read the newest press let go: 0 before the first.
#[unsafe(no_mangle)]
pub extern "C" fn gp_controls_last_frames() -> u32 {
    CONTROLS.with(|c| c.borrow().last_press().map_or(0, |p| p.1))
}
