//! The preview's exports to JavaScript, wasm32 only. Every function works
//! on one preview held by this module. Bytes go in through a buffer from
//! `gp_alloc`; text comes back in the output buffer, read with
//! `gp_out_ptr` and `gp_out_len`. A function returning `i32` returns 0 when
//! it worked and 1 when it didn't, with the error's text in the output
//! buffer.
//!
//! The browser runs a module on one thread, so the cells below are never
//! reached from two places at once.

#![allow(unsafe_code)]

use std::cell::RefCell;

use crate::Preview;

/// A save slot the page handed over: its number, the record kept and when
/// it was saved.
type Handed = (usize, Option<Vec<u8>>, Option<u64>);

thread_local! {
    static PREVIEW: RefCell<Option<Preview>> = const { RefCell::new(None) };
    static SETTINGS: RefCell<Option<gp_present::settings::Screen>> = const { RefCell::new(None) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static SOUND_OFFSET: std::cell::Cell<i32> = const { std::cell::Cell::new(0) };
    /// The Sound line as the last settings screen closed, if it had one.
    static SOUND_CHOSEN: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    static HASH: RefCell<[u8; 32]> = const { RefCell::new([0; 32]) };
    /// The slots handed over for the Saves line, until gp_settings_saves.
    static SLOTS: RefCell<Vec<Handed>> = const { RefCell::new(Vec::new()) };
    /// The shell's settings the last screen closed with.
    static SHELL: RefCell<Option<gp_present::shell::Settings>> = const { RefCell::new(None) };
}

fn set_out(bytes: &[u8]) {
    OUT.with(|o| {
        let mut o = o.borrow_mut();
        o.clear();
        o.extend_from_slice(bytes);
    });
}

fn result(r: Result<String, String>) -> i32 {
    match r {
        Ok(text) => {
            set_out(text.as_bytes());
            0
        }
        Err(e) => {
            set_out(e.as_bytes());
            1
        }
    }
}

fn with_preview<T>(f: impl FnOnce(&mut Preview) -> Result<T, String>) -> Result<T, String> {
    PREVIEW.with(|p| match p.borrow_mut().as_mut() {
        Some(p) => {
            p.set_sound_offset(SOUND_OFFSET.with(std::cell::Cell::get));
            f(p)
        }
        None => Err("no model loaded: call gp_load first".into()),
    })
}

/// Takes back the `len` bytes JavaScript wrote at `ptr`, a buffer from
/// `gp_alloc`.
fn input(ptr: *mut u8, len: usize) -> Box<[u8]> {
    // SAFETY: `ptr` and `len` are a boxed slice `gp_alloc` leaked, which
    // JavaScript filled and hands back here exactly once.
    unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)) }
}

/// A buffer of `len` bytes for JavaScript to fill. The function it's passed
/// to frees it.
#[unsafe(no_mangle)]
pub extern "C" fn gp_alloc(len: usize) -> *mut u8 {
    Box::into_raw(vec![0u8; len].into_boxed_slice()) as *mut u8
}

#[unsafe(no_mangle)]
pub extern "C" fn gp_out_ptr() -> *const u8 {
    OUT.with(|o| o.borrow().as_ptr())
}

#[unsafe(no_mangle)]
pub extern "C" fn gp_out_len() -> usize {
    OUT.with(|o| o.borrow().len())
}

thread_local! {
    static SESSIONS: std::cell::RefCell<crate::rt::Sessions> = std::cell::RefCell::default();
}

/// The words of the module's last panic, kept by [`keep_panics`]'s hook.
/// A panic in the browser module aborts, which reaches the host as a bare
/// `unreachable` trap; the host asks [`gp_panic`] for what it said.
static PANIC: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

/// Sets the hook that keeps each panic's words in [`PANIC`], once.
fn keep_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        std::panic::set_hook(Box::new(|info| {
            if let Ok(mut p) = PANIC.lock() {
                // `panicked at FILE:LINE:COL:` then the message on a line
                // of its own: one line, for the page.
                *p = info.to_string().replace('\n', " ");
            }
        }));
    });
}

/// The last panic's words in the output buffer, as `panicked at FILE:LINE:COL:
/// MESSAGE`, taken so a later trap doesn't give them again; returns their
/// length, 0 when the module hasn't panicked since. The host calls it after
/// a call trapped.
#[unsafe(no_mangle)]
pub extern "C" fn gp_panic() -> i32 {
    let words = PANIC
        .lock()
        .map(|mut p| std::mem::take(&mut *p))
        .unwrap_or_default();
    set_out(words.as_bytes());
    words.len() as i32
}

/// One runtime protocol call from `gp`'s host: an op number and its bytes
/// (`gp_runtime::wire`). 0 with the answer in the output buffer, 1 with the
/// error's words there.
#[unsafe(no_mangle)]
pub extern "C" fn gp_rt(op: u32, ptr: *mut u8, len: usize) -> i32 {
    keep_panics();
    let bytes = input(ptr, len);
    let mut w = gp_runtime::wire::Writer::default();
    match SESSIONS.with(|s| s.borrow_mut().call(op, &bytes, &mut w)) {
        Ok(()) => {
            set_out(&w.0);
            0
        }
        Err(e) => {
            set_out(e.as_bytes());
            1
        }
    }
}

/// A profile's name as it is played ([`crate::profile_held`]): the text of
/// `profiles.toml` and the name, each from `gp_alloc`. The held name is in
/// the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_profile_held(
    profiles: *mut u8,
    profiles_len: usize,
    name: *mut u8,
    name_len: usize,
) -> i32 {
    let (p, n) = (input(profiles, profiles_len), input(name, name_len));
    let held = String::from_utf8(p.to_vec())
        .map_err(|e| e.to_string())
        .and_then(|p| {
            let n = String::from_utf8(n.to_vec()).map_err(|e| e.to_string())?;
            crate::profile_held(&p, &n)
        });
    match held {
        Ok(name) => {
            set_out(name.as_bytes());
            0
        }
        Err(e) => {
            set_out(e.as_bytes());
            1
        }
    }
}

/// A model bundle in a profile ([`crate::profile_bundle`]): the bundle,
/// the text of `profiles.toml` and the profile's name, each from
/// `gp_alloc`. The new bundle's bytes are in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_profile_bundle(
    bundle: *mut u8,
    bundle_len: usize,
    profiles: *mut u8,
    profiles_len: usize,
    name: *mut u8,
    name_len: usize,
) -> i32 {
    let (b, p, n) = (
        input(bundle, bundle_len),
        input(profiles, profiles_len),
        input(name, name_len),
    );
    let made = String::from_utf8(p.to_vec())
        .map_err(|e| e.to_string())
        .and_then(|p| {
            let n = String::from_utf8(n.to_vec()).map_err(|e| e.to_string())?;
            crate::profile_bundle(&b, &p, &n)
        });
    match made {
        Ok(bytes) => {
            set_out(&bytes);
            0
        }
        Err(e) => {
            set_out(e.as_bytes());
            1
        }
    }
}

/// Loads a model bundle (JSON bytes) and powers it on with its model's
/// `ext` hooks. The output buffer holds the hooks' label, empty for a model
/// without hooks; a model naming a hook the module has no crate for is
/// refused ([`Preview::load`]).
#[unsafe(no_mangle)]
pub extern "C" fn gp_load(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    // The game's regions (gp_set_regions) are the build's, not the load's:
    // a restart in new settings keeps them.
    // So are the start rules of the look's scenes (gp_scene_rules), and
    // which of them fired `once`.
    let (regions, starter) = PREVIEW
        .with(|c| c.borrow_mut().take())
        .map(|mut p| (p.take_regions(), p.take_starter()))
        .unwrap_or_default();
    result(Preview::load(&bytes).map(|mut p| {
        p.keep_regions(regions);
        p.keep_starter(starter);
        let hooks = p.hooks().to_owned();
        PREVIEW.with(|c| *c.borrow_mut() = Some(p));
        hooks
    }))
}

/// Runs one frame: controller 1's bits in the low byte of `buttons`,
/// controller 2's in the next.
#[unsafe(no_mangle)]
pub extern "C" fn gp_step(buttons: u32, reset: u32) -> i32 {
    result(with_preview(|p| p.step_pads(buttons as u16, reset != 0)).map(|_| String::new()))
}

/// [`gp_step`] with the frame's analog input, for a model that declares it
/// (`input.axes`, `input.pointer`): the six axes in `gp_runtime::AXES`'
/// order, and the pointer's `state` (0 none, 1 there, 2 pressed) with its
/// place in the game's units ([`gp_place`]'s).
#[unsafe(no_mangle)]
pub extern "C" fn gp_step_input(
    buttons: u32,
    reset: u32,
    a0: i32,
    a1: i32,
    a2: i32,
    a3: i32,
    a4: i32,
    a5: i32,
    state: u32,
    x: i32,
    y: i32,
) -> i32 {
    let axes = [a0, a1, a2, a3, a4, a5];
    let input = gp_runtime::InputFrame {
        buttons: buttons & 0xffff,
        // Past its range: left to the step to refuse.
        axes: axes
            .iter()
            .map(|&a| i16::try_from(a).unwrap_or(i16::MAX))
            .collect(),
        reset: reset != 0,
        pointer: (state != 0).then_some(gp_runtime::Pointer {
            x,
            y,
            down: state == 2,
        }),
    };
    result(with_preview(|p| p.step_input(&input)).map(|()| String::new()))
}

/// The sound offset in ms (docs/controls.md, "The sound offset"), from
/// now on and for a model loaded later: a song that follows its counter
/// is played that far ahead of it, so it is heard where the game is.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_offset(ms: i32) {
    SOUND_OFFSET.with(|s| s.set(ms.clamp(-50, 400)));
}

/// What made the newest press of the person playing, from now on: 0 the
/// keys, 1 a gamepad, 2 a finger (`gp_sim::input::Kind`; another number is
/// the keys). A hook's `input_kind` and a text's `input.kind` read it, to
/// name a button as the device in hand has it. It is no part of a frame's
/// input, of the state or of its hash.
#[unsafe(no_mangle)]
pub extern "C" fn gp_input_kind(kind: u32) -> i32 {
    result(
        with_preview(|p| {
            p.set_input_kind(gp_sim::input::Kind::of(kind));
            Ok(())
        })
        .map(|()| String::new()),
    )
}

/// The game's place under a spot of the picture shown (`Preview::place`),
/// `x,y` in the output buffer, empty for a model that reads no pointer and
/// for a spot that is no place of the game.
#[unsafe(no_mangle)]
pub extern "C" fn gp_place(x: u32, y: u32) -> i32 {
    result(with_preview(|p| {
        Ok(p.place(x, y)
            .map_or_else(String::new, |[x, y]| format!("{x},{y}")))
    }))
}

/// The storage name the model's high scores are kept under
/// (`Preview::kept_file`) in the output buffer; 1 when the model keeps none.
#[unsafe(no_mangle)]
pub extern "C" fn gp_kept_file() -> i32 {
    result(with_preview(|p| {
        p.kept_file()
            .ok_or_else(|| "the model keeps no high scores".to_owned())
    }))
}

/// The kept counters' values now (`Preview::kept_text`), as their file
/// holds them, in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_kept_text() -> i32 {
    result(with_preview(|p| Ok(p.kept_text())))
}

/// Puts kept values back (`Preview::kept_load`), their text from
/// `gp_alloc`: the output buffer holds how many counters were set.
#[unsafe(no_mangle)]
pub extern "C" fn gp_kept_load(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(with_preview(|p| {
        let t = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        Ok(p.kept_load(t).to_string())
    }))
}

/// Puts every kept counter back at its start (`Preview::kept_clear`).
#[unsafe(no_mangle)]
pub extern "C" fn gp_kept_clear() -> i32 {
    result(with_preview(|p| {
        p.kept_clear();
        Ok(String::new())
    }))
}

/// Loads a canonical model state (`Preview::load_state`).
#[unsafe(no_mangle)]
pub extern "C" fn gp_load_state(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(with_preview(|p| p.load_state(&bytes)).map(|()| String::new()))
}

/// Gives the model a random draws script (`Preview::set_draws`): its
/// text from `gp_alloc`, and the original's frame the next state loaded
/// stands for.
#[unsafe(no_mangle)]
pub extern "C" fn gp_set_draws(ptr: *mut u8, len: usize, base: u32) -> i32 {
    let bytes = input(ptr, len);
    result(with_preview(|p| {
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        p.set_draws(text, u64::from(base)).map(|()| String::new())
    }))
}

/// Adds draws to the model's script (`Preview::add_draws`).
#[unsafe(no_mangle)]
pub extern "C" fn gp_add_draws(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(with_preview(|p| {
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        p.add_draws(text).map(|()| String::new())
    }))
}

/// How the model took its draws (`Preview::draws_report`), JSON in the
/// output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_draws_report() -> i32 {
    result(with_preview(|p| Ok(p.draws_report())))
}

/// The canonical model state's bytes (`Preview::state`), in the output
/// buffer, for the page's save slots and rewind.
#[unsafe(no_mangle)]
pub extern "C" fn gp_state() -> i32 {
    match with_preview(|p| Ok(p.state())) {
        Ok(b) => {
            set_out(&b);
            0
        }
        Err(e) => {
            set_out(e.as_bytes());
            1
        }
    }
}

/// The game as a save record (`Preview::save_record`) in the output
/// buffer: the profile's name, from `gp_alloc`, is the one the page runs
/// the game in.
#[unsafe(no_mangle)]
pub extern "C" fn gp_save_record(ptr: *mut u8, len: usize) -> i32 {
    let name = input(ptr, len);
    match std::str::from_utf8(&name)
        .map_err(|e| e.to_string())
        .and_then(|n| with_preview(|p| Ok(p.save_record(n))))
    {
        Ok(b) => {
            set_out(&b);
            0
        }
        Err(e) => {
            set_out(e.as_bytes());
            1
        }
    }
}

/// Loads a save record (`Preview::load_record`), the record and the
/// profile the page runs the game in each from `gp_alloc`. Returns 0 when
/// it loaded; 1 when it was refused, with the sentence for the player in
/// the output buffer; 2 when it was saved in another profile, with that
/// profile's name in the output buffer and nothing loaded.
#[unsafe(no_mangle)]
pub extern "C" fn gp_load_record(ptr: *mut u8, len: usize, name: *mut u8, name_len: usize) -> i32 {
    let (bytes, name) = (input(ptr, len), input(name, name_len));
    let judged = std::str::from_utf8(&name)
        .map_err(|e| e.to_string())
        .and_then(|n| with_preview(|p| crate::save_profile(&bytes, p.model(), n)));
    match judged {
        Err(e) => return result(Err(e)),
        Ok(Some(other)) => {
            set_out(other.as_bytes());
            return 2;
        }
        Ok(None) => {}
    }
    result(with_preview(|p| p.load_record(&bytes)).map(|()| String::new()))
}

/// Sizes and empties the rewind ring (`Preview::ring_reset`) for
/// `num`/`den` frames a second.
#[unsafe(no_mangle)]
pub extern "C" fn gp_ring_reset(num: u32, den: u32) -> i32 {
    result(with_preview(|p| {
        p.ring_reset(f64::from(num) / f64::from(den.max(1)));
        Ok(String::new())
    }))
}

/// Empties the rewind ring (`Preview::ring_clear`).
#[unsafe(no_mangle)]
pub extern "C" fn gp_ring_clear() -> i32 {
    result(with_preview(|p| {
        p.ring_clear();
        Ok(String::new())
    }))
}

/// Keeps the state in the rewind ring when its step says so
/// (`Preview::ring_note`), after a frame.
#[unsafe(no_mangle)]
pub extern "C" fn gp_ring_note() -> i32 {
    result(with_preview(|p| {
        p.ring_note();
        Ok(String::new())
    }))
}

/// One step of held rewind (`Preview::ring_back`): 0 when a state was put
/// back, 2 when the ring has none, 1 on an error.
#[unsafe(no_mangle)]
pub extern "C" fn gp_ring_back() -> i32 {
    match with_preview(|p| p.ring_back()) {
        Ok(true) => 0,
        Ok(false) => 2,
        Err(e) => {
            set_out(e.as_bytes());
            1
        }
    }
}

/// The state hash's 32 bytes, at a pointer valid until the next call.
#[unsafe(no_mangle)]
pub extern "C" fn gp_hash() -> *const u8 {
    let h = with_preview(|p| Ok(p.hash())).unwrap_or([0; 32]);
    HASH.with(|c| {
        *c.borrow_mut() = h;
        c.as_ptr() as *const u8
    })
}

/// The spec digest in hex, in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_spec_digest() -> i32 {
    result(with_preview(|p| Ok(p.spec_digest())))
}

/// The draw state as JSON, in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_draw_state() -> i32 {
    result(with_preview(|p| Ok(p.draw_state())))
}

/// Runs a frames file and writes its hash lines to the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_run_frames(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(
        String::from_utf8(bytes.into_vec())
            .map_err(|e| e.to_string())
            .and_then(|text| with_preview(|p| p.run_frames(&text))),
    )
}

/// Loads the presentation (`present.txt`, UTF-8 bytes) for `gp_scene`.
#[unsafe(no_mangle)]
pub extern "C" fn gp_load_present(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(
        String::from_utf8(bytes.into_vec())
            .map_err(|e| e.to_string())
            .and_then(|text| with_preview(|p| p.load_present(&text)))
            .map(|_| String::new()),
    )
}

/// What to draw this frame as JSON (`Preview::scene`), in the output
/// buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_scene() -> i32 {
    result(with_preview(|p| p.scene()))
}

/// Loads a large-art look's rules (`Preview::load_art`, UTF-8 bytes;
/// empty takes them away) and writes its art files as JSON.
#[unsafe(no_mangle)]
pub extern "C" fn gp_load_art(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(
        String::from_utf8(bytes.into_vec())
            .map_err(|e| e.to_string())
            .and_then(|text| with_preview(|p| p.load_art(&text))),
    )
}

/// Gives the look one of its font files (`Preview::set_font`): the name
/// its `#+ font` line has, UTF-8, and the file's bytes, each from
/// `gp_alloc`.
#[unsafe(no_mangle)]
pub extern "C" fn gp_font(name: *mut u8, name_len: usize, ptr: *mut u8, len: usize) -> i32 {
    let (n, b) = (input(name, name_len), input(ptr, len));
    result((|| {
        let n = std::str::from_utf8(&n).map_err(|e| e.to_string())?;
        with_preview(|p| p.set_font(n, &b)).map(|()| String::new())
    })())
}

/// The canvas pixels to a game pixel the page draws the look at
/// (`Preview::set_canvas`); 0 for the look's own.
#[unsafe(no_mangle)]
pub extern "C" fn gp_canvas(scale: u32) -> i32 {
    result(with_preview(|p| {
        p.set_canvas(scale);
        Ok(String::new())
    }))
}

/// A letter's picture (`Preview::letter`) in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_letter(font: u32, ch: u32, size: u32) -> i32 {
    match with_preview(|p| p.letter(font, ch, size)) {
        Ok(b) => {
            set_out(&b);
            0
        }
        Err(e) => {
            set_out(e.as_bytes());
            1
        }
    }
}

/// Gives the start rules of the look's scenes (`Preview::set_scene_rules`:
/// the look's `#+ scene` and `#+ scene_when` lines under the `gp-art 1`
/// line, UTF-8 from `gp_alloc`; empty takes them away). The output buffer
/// holds how many rules there are. Each `gp_step` after it tests them on
/// the model's counters, and `gp_scene_due` says when one fires. The page
/// calls it for keyboard and gamepad play only.
#[unsafe(no_mangle)]
pub extern "C" fn gp_scene_rules(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(
        String::from_utf8(bytes.into_vec())
            .map_err(|e| e.to_string())
            .and_then(|text| with_preview(|p| p.set_scene_rules(&text)))
            .map(|n| n.to_string()),
    )
}

/// The scene a start rule said starts since the last call
/// (`Preview::scene_due`): 0 with its name in the output buffer, 2 with
/// none.
#[unsafe(no_mangle)]
pub extern "C" fn gp_scene_due() -> i32 {
    match with_preview(|p| Ok(p.scene_due())) {
        Ok(Some(name)) => {
            set_out(name.as_bytes());
            0
        }
        _ => {
            set_out(b"");
            2
        }
    }
}

/// Gives the look a scene's text (`Preview::add_scene`): the scene's name
/// and its file's text, UTF-8, each from `gp_alloc`. The output buffer
/// holds every art file of the look as a JSON list, the scene's own last.
#[unsafe(no_mangle)]
pub extern "C" fn gp_art_scene(
    name: *mut u8,
    name_len: usize,
    text: *mut u8,
    text_len: usize,
) -> i32 {
    let (n, t) = (input(name, name_len), input(text, text_len));
    result((|| {
        let n = std::str::from_utf8(&n).map_err(|e| e.to_string())?;
        let t = std::str::from_utf8(&t).map_err(|e| e.to_string())?;
        with_preview(|p| p.add_scene(n, t))
    })())
}

/// Frame `frame` of the scene `name` (`Preview::scene_frame`, the name
/// from `gp_alloc`): 0 with it as JSON in `gp_art_frame`'s shape, 2 when
/// the scene is over or the look has none of that name, 1 on an error.
#[unsafe(no_mangle)]
pub extern "C" fn gp_art_scene_frame(name: *mut u8, name_len: usize, frame: u32) -> i32 {
    let n = input(name, name_len);
    let r = std::str::from_utf8(&n)
        .map_err(|e| e.to_string())
        .and_then(|n| with_preview(|p| p.scene_frame(n, u64::from(frame))));
    match r {
        Ok(Some(json)) => {
            set_out(json.as_bytes());
            0
        }
        Ok(None) => {
            set_out(b"");
            2
        }
        Err(e) => {
            set_out(e.as_bytes());
            1
        }
    }
}

/// Gives the regions of the stage the game's level kit names
/// (`Preview::set_regions`: preview.json's `regions` as UTF-8 JSON), which
/// a large-art look's `#+ in REGION` lines are drawn by.
#[unsafe(no_mangle)]
pub extern "C" fn gp_set_regions(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(
        String::from_utf8(bytes.into_vec())
            .map_err(|e| e.to_string())
            .and_then(|text| with_preview(|p| p.set_regions(&text)))
            .map(|()| String::new()),
    )
}

/// Builds the large-art look's stage over a level picture
/// (`Preview::art_stage`): the input is the picture's number, width and
/// height (three little-endian u32s), then its pixels, RGBA row by row.
#[unsafe(no_mangle)]
pub extern "C" fn gp_art_stage(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(with_preview(|p| {
        if bytes.len() < 12 {
            return Err("a stage's input starts with the picture, width and height".into());
        }
        let n = |i: usize| u32::from_le_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        p.art_stage(n(0), n(4) as usize, n(8) as usize, &bytes[12..])
    }))
}

/// A frame of the large-art look as JSON (`Preview::art_frame`).
#[unsafe(no_mangle)]
pub extern "C" fn gp_art_frame() -> i32 {
    result(with_preview(|p| p.art_frame()))
}

/// The pose sequences shown now or within `frames` frames, as JSON
/// (`Preview::art_ahead`): what the page reads the pictures of ahead. A
/// module with no such export (one built before it) says none, and the
/// page reads a sequence's pictures when a frame first draws one.
#[unsafe(no_mangle)]
pub extern "C" fn gp_art_ahead(frames: u32) -> i32 {
    result(with_preview(|p| Ok(p.art_ahead(u64::from(frames)))))
}

/// Sets the picture and sound options (`Preview::set_view`, UTF-8 bytes).
#[unsafe(no_mangle)]
pub extern "C" fn gp_view(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(with_preview(|p| {
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        p.set_view(text).map(|()| String::new())
    }))
}

/// Loads `assets/sound.json`; then each `gp_step` makes a frame of sound.
#[unsafe(no_mangle)]
pub extern "C" fn gp_load_sound(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(with_preview(|p| {
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        p.load_sound(text).map(|()| String::new())
    }))
}

/// The last frame's samples (16-bit little-endian mono at 44,100 Hz) in
/// the output buffer; returns how many samples.
#[unsafe(no_mangle)]
pub extern "C" fn gp_audio() -> i32 {
    match with_preview(|p| {
        let mut b = Vec::with_capacity(p.audio().len() * 2);
        for s in p.audio() {
            b.extend_from_slice(&s.to_le_bytes());
        }
        Ok(b)
    }) {
        Ok(b) => {
            let n = (b.len() / 2) as i32;
            set_out(&b);
            n
        }
        Err(_) => -1,
    }
}

/// The sound requests the hooks made on the last frame in the output
/// buffer, two bytes each (the latch, then the byte), and how many there
/// are (Preview::sound_requests); -1 with no game loaded. A page whose
/// module has no such export (one built before it) plays silent.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_requests() -> i32 {
    match with_preview(|p| {
        Ok(p.sound_requests()
            .into_iter()
            .flat_map(|(l, v)| [l, v])
            .collect::<Vec<u8>>())
    }) {
        Ok(b) => {
            let n = (b.len() / 2) as i32;
            set_out(&b);
            n
        }
        Err(_) => -1,
    }
}

/// Opens the standard settings screen (docs/settings.md) over the game:
/// the text of the model's `profiles.toml` and the profile the game runs
/// in, by the name the player chose (`retro`, `normal`, or switches joined
/// by `+`), each from `gp_alloc`.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_open(
    profiles: *mut u8,
    profiles_len: usize,
    name: *mut u8,
    name_len: usize,
) -> i32 {
    let (p, n) = (input(profiles, profiles_len), input(name, name_len));
    result((|| {
        let p = std::str::from_utf8(&p).map_err(|e| e.to_string())?;
        let n = std::str::from_utf8(&n).map_err(|e| e.to_string())?;
        let screen = crate::settings_screen(p, n)?;
        SETTINGS.with(|s| *s.borrow_mut() = Some(screen));
        Ok(String::new())
    })())
}

/// Gives the open screen its Sound line, on (1) or off (0) as the page
/// plays the sound now. The page gives it where it has sound.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_sound(on: u32) -> i32 {
    result((|| {
        SETTINGS.with(|s| {
            let mut s = s.borrow_mut();
            let screen = s.take().ok_or("the settings screen is not open")?;
            *s = Some(screen.with_sound(on != 0));
            Ok::<String, String>(String::new())
        })
    })())
}

/// The Sound line as the last screen closed: 1 on, 0 off, -1 where the
/// screen had no such line.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_sound_chosen() -> i32 {
    SOUND_CHOSEN.with(|s| s.get().map_or(-1, i32::from))
}

/// Gives the open screen its Scale line: the scales the look shown can be
/// drawn at, as whole numbers with spaces between and the one its pictures
/// were made at first (from `gp_alloc`), and the one drawn. One scale or
/// none shows no line. The page gives it after the Theme line.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_scales(list: *mut u8, list_len: usize, current: u32) -> i32 {
    let l = input(list, list_len);
    result((|| {
        let l = std::str::from_utf8(&l).map_err(|e| e.to_string())?;
        let scales = l
            .split_whitespace()
            .map(|k| match k.parse::<u32>() {
                Ok(k) if k >= 1 => Ok(k),
                _ => Err(format!("{k:?} is no scale")),
            })
            .collect::<Result<Vec<u32>, String>>()?;
        SETTINGS.with(|s| {
            let mut s = s.borrow_mut();
            let screen = s.take().ok_or("no settings screen is open")?;
            *s = Some(screen.with_scales(scales, current));
            Ok::<_, String>(())
        })?;
        Ok(String::new())
    })())
}

/// Gives the open screen a line for each scene of the look shown that its
/// rules offer there (`#+ scene NAME FILE settings TITLE`): a line each as
/// `name<TAB>title`, from `gp_alloc`. The page gives it after the Scale
/// line. A close on one of the lines has the scene's name on a fourth
/// line of the output.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_scenes(list: *mut u8, list_len: usize) -> i32 {
    let l = input(list, list_len);
    result((|| {
        let l = std::str::from_utf8(&l).map_err(|e| e.to_string())?;
        let scenes: Vec<(String, String)> = l
            .lines()
            .filter_map(|x| x.split_once('\t'))
            .map(|(n, t)| (n.to_owned(), t.to_owned()))
            .collect();
        SETTINGS.with(|s| {
            let mut s = s.borrow_mut();
            let screen = s.take().ok_or("no settings screen is open")?;
            *s = Some(screen.with_scenes(scenes));
            Ok::<_, String>(())
        })?;
        Ok(String::new())
    })())
}

/// Gives the open screen its Theme line: the looks found, a line each as
/// `id<TAB>title`, the build's own first, and the one shown by id, each
/// from `gp_alloc`. One look or none shows no line.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_themes(
    list: *mut u8,
    list_len: usize,
    current: *mut u8,
    current_len: usize,
) -> i32 {
    let (l, c) = (input(list, list_len), input(current, current_len));
    result((|| {
        let l = std::str::from_utf8(&l).map_err(|e| e.to_string())?;
        let c = std::str::from_utf8(&c).map_err(|e| e.to_string())?;
        let mut themes: Vec<(String, String)> = Vec::new();
        for x in l.lines().filter(|x| !x.is_empty()) {
            let f: Vec<&str> = x.split('\t').collect();
            themes.push((f[0].to_owned(), f.get(1).unwrap_or(&f[0]).to_string()));
        }
        SETTINGS.with(|s| {
            let mut s = s.borrow_mut();
            let screen = s.take().ok_or("no settings screen is open")?;
            *s = Some(screen.with_themes(themes, c));
            Ok::<_, String>(())
        })?;
        Ok(String::new())
    })())
}

/// Sets a theme's sound for a role: its name and a 16-bit PCM WAV file,
/// each from `gp_alloc`. 0 when set, 1 with the reason in the output
/// buffer (no sound loaded, no such role, not a WAV).
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_role(
    name: *mut u8,
    name_len: usize,
    wav: *mut u8,
    wav_len: usize,
) -> i32 {
    let (n, w) = (input(name, name_len), input(wav, wav_len));
    result((|| {
        let n = std::str::from_utf8(&n).map_err(|e| e.to_string())?;
        if with_preview(|p| p.set_sound_role(n, &w))? {
            Ok(String::new())
        } else {
            Err(format!("the model has no sound role `{n}`"))
        }
    })())
}

/// Sets a further take of a sound role (issue #30): its name, the take's
/// number (2 and up; 1 is `gp_sound_role`'s file) and a 16-bit PCM WAV
/// file, the name and the file from `gp_alloc`. Each start of the role
/// plays its next take in turn. 0 when set, 1 with the reason in the
/// output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_role_take(
    name: *mut u8,
    name_len: usize,
    take: u32,
    wav: *mut u8,
    wav_len: usize,
) -> i32 {
    let (n, w) = (input(name, name_len), input(wav, wav_len));
    result((|| {
        let n = std::str::from_utf8(&n).map_err(|e| e.to_string())?;
        if with_preview(|p| p.set_sound_role_take(n, take, &w))? {
            Ok(String::new())
        } else {
            Err(format!(
                "the model has no sound role `{n}`, or {take} isn't a take"
            ))
        }
    })())
}

/// Each start of a sound role so far in the output buffer, a line each:
/// `FRAME ROLE TAKE`. 0, or 1 with no model loaded.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_role_log() -> i32 {
    result(with_preview(|p| Ok(p.sound_role_log())))
}

/// Takes every role's sound away: the model's own sound plays again.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_roles_clear() -> i32 {
    match with_preview(|p| {
        p.clear_sound_roles();
        Ok(())
    }) {
        Ok(()) => 0,
        Err(_) => 1,
    }
}

/// Whether the last frame started a level, so the page autosaves into slot
/// 0 (`gp_present::shell::autosaves`): 1 or 0.
#[unsafe(no_mangle)]
pub extern "C" fn gp_autosave_due() -> i32 {
    with_preview(|p| Ok(i32::from(p.autosave_due()))).unwrap_or(0)
}

/// Gives the open screen the shell's settings the game runs in, as their
/// file holds them (`gp_present::shell::Settings::parse`), from
/// `gp_alloc`: the Console only and Quick save buttons lines.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_shell(ptr: *mut u8, len: usize) -> i32 {
    let text = input(ptr, len);
    result((|| {
        let t = std::str::from_utf8(&text).map_err(|e| e.to_string())?;
        let shell = gp_present::shell::Settings::parse(t);
        // The Keep high scores line, for a model that keeps some.
        let scores = with_preview(|p| Ok(p.kept_file().is_some())).unwrap_or(false);
        SETTINGS.with(|s| {
            let mut s = s.borrow_mut();
            let screen = s.take().ok_or("no settings screen is open")?;
            *s = Some(screen.with_shell(shell).with_scores(scores));
            Ok(String::new())
        })
    })())
}

/// Puts the open screen's Sound offset line at `ms`: what the page's
/// calibration found (`Screen::set_sound_offset`).
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_sound_offset(ms: i32) -> i32 {
    result(SETTINGS.with(|s| {
        s.borrow_mut()
            .as_mut()
            .ok_or("no settings screen is open")?
            .set_sound_offset(ms);
        Ok(String::new())
    }))
}

/// The shell's settings the last screen closed with, as their file holds
/// them, in the output buffer; 1 when no screen offered them.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_shell_chosen() -> i32 {
    match SHELL.with(|s| *s.borrow()) {
        Some(x) => result(Ok(x.to_text())),
        None => result(Err("no screen closed with the shell's settings".into())),
    }
}

/// Hands over one save slot for the Saves line: its number, the record
/// kept from `gp_alloc` (length 0 for an empty slot) and when it was saved
/// in seconds since 1970 (negative for no stamp). gp_settings_saves lists
/// the slots handed over.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_slot(slot: u32, ptr: *mut u8, len: usize, when: f64) -> i32 {
    let bytes = (len > 0).then(|| input(ptr, len).into_vec());
    let when = (when >= 0.0).then_some(when as u64);
    SLOTS.with(|s| s.borrow_mut().push((slot as usize, bytes, when)));
    0
}

/// Lists the slots handed over on the open screen's Saves line, each read
/// by the preview (`Preview::slot_line`): `profile` (from `gp_alloc`) is
/// the one the page runs the game in, `now` the page's clock in seconds
/// since 1970, `num`/`den` the frame rate, and `files` whether a save can
/// be loaded from a file.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_saves(
    profile: *mut u8,
    profile_len: usize,
    now: f64,
    num: u32,
    den: u32,
    files: u32,
) -> i32 {
    let profile = input(profile, profile_len);
    let slots = SLOTS.with(|s| std::mem::take(&mut *s.borrow_mut()));
    result((|| {
        let profile = std::str::from_utf8(&profile).map_err(|e| e.to_string())?;
        let lines = with_preview(|p| {
            Ok(slots
                .iter()
                .map(|(n, b, w)| p.slot_line(*n, b.as_deref(), *w, profile))
                .collect())
        })?;
        let saves = gp_present::settings::Saves {
            lines,
            now: (now >= 0.0).then_some(now as u64),
            rate: f64::from(num) / f64::from(den.max(1)),
            files: files != 0,
        };
        SETTINGS.with(|s| {
            let mut s = s.borrow_mut();
            let screen = s.as_mut().ok_or("no settings screen is open")?;
            screen.set_saves(saves);
            Ok(String::new())
        })
    })())
}

/// The open screen as text (`gp_present::settings::Screen::lines`), in
/// the output buffer: a line each, the cursor's marked, and what is shown
/// under the list last. For the page's checks.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_lines() -> i32 {
    match SETTINGS.with(|s| s.borrow().as_ref().map(|x| x.lines().join("\n"))) {
        Some(t) => result(Ok(t)),
        None => result(Err("no settings screen is open".into())),
    }
}

/// Shows a sentence on the open screen, under the list, until the cursor
/// moves: what the page did with a slot. From `gp_alloc`.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_say(ptr: *mut u8, len: usize) -> i32 {
    let text = input(ptr, len);
    result((|| {
        let t = std::str::from_utf8(&text).map_err(|e| e.to_string())?;
        SETTINGS.with(|s| {
            s.borrow_mut()
                .as_mut()
                .ok_or("no settings screen is open")?
                .say(t);
            Ok(String::new())
        })
    })())
}

/// Closes the open screen after a load from it
/// (`gp_present::settings::Screen::close_loaded`): returns 2 with the
/// setting to keep (and the look, on a second line), as a key that closes
/// it does; -1 when no screen is open.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_close_loaded() -> i32 {
    let out = SETTINGS.with(|s| s.borrow_mut().as_mut().map(|screen| screen.close_loaded()));
    closed(out)
}

/// A key on the open screen ([`crate::settings_key`]'s numbers). Returns 0
/// when nothing changed, 1 to draw it again, 2 when it closed with the
/// game's switches as they were and 3 when it closed with new ones, so the
/// game starts again from power-on; on a close the output buffer holds the
/// setting to keep. 4 when the player asked for something done with a save
/// slot, the screen staying open: the output buffer says what, as `save N`,
/// `load N`, `delete N`, `download N` or `file`, or `scores` for Clear high
/// scores. -1 when no screen is open
/// or the key isn't one.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_key(code: u32) -> i32 {
    let Some(key) = crate::settings_key(code) else {
        return -1;
    };
    let out = SETTINGS.with(|s| s.borrow_mut().as_mut().map(|screen| screen.key(key)));
    closed(out)
}

fn closed(out: Option<gp_present::settings::Outcome>) -> i32 {
    use gp_present::settings::{Outcome, SlotAction};
    match out {
        None => -1,
        Some(Outcome::Nothing) => 0,
        Some(Outcome::Redraw) => 1,
        Some(Outcome::Slot(a)) => {
            let text = match a {
                SlotAction::Save(n) => format!("save {n}"),
                SlotAction::Load(n) => format!("load {n}"),
                SlotAction::Delete(n) => format!("delete {n}"),
                SlotAction::Download(n) => format!("download {n}"),
                SlotAction::LoadFile => "file".to_owned(),
                SlotAction::ClearScores => "scores".to_owned(),
                SlotAction::Calibrate => "calibrate".to_owned(),
            };
            set_out(text.as_bytes());
            4
        }
        Some(Outcome::Closed {
            profile,
            restart,
            theme,
        }) => {
            let shell = SETTINGS.with(|s| s.borrow().as_ref().and_then(|x| x.shell));
            let scale = SETTINGS.with(|s| s.borrow().as_ref().and_then(|x| x.scale_chosen()));
            let sound = SETTINGS.with(|s| s.borrow().as_ref().and_then(|x| x.sound_chosen()));
            SOUND_CHOSEN.with(|s| s.set(sound));
            let scene = SETTINGS.with(|s| {
                s.borrow()
                    .as_ref()
                    .and_then(|x| x.scene_chosen().map(str::to_owned))
            });
            SHELL.with(|s| *s.borrow_mut() = shell);
            SETTINGS.with(|s| *s.borrow_mut() = None);
            // The look chosen follows on a second line when the screen
            // listed looks (gp_settings_themes), and the scale chosen on a
            // third when it listed scales (gp_settings_scales), the second
            // then empty with no looks listed.
            // A scene chosen on its line follows on a fourth, the
            // second and third then there, empty with nothing listed.
            let out = match (theme, scale, scene) {
                (t, k, Some(n)) => format!(
                    "{profile}\n{}\n{}\n{n}",
                    t.unwrap_or_default(),
                    k.map(|k| k.to_string()).unwrap_or_default()
                ),
                (t, Some(k), None) => format!("{profile}\n{}\n{k}", t.unwrap_or_default()),
                (Some(t), None, None) => format!("{profile}\n{t}"),
                (None, None, None) => profile,
            };
            set_out(out.as_bytes());
            if restart { 3 } else { 2 }
        }
    }
}

/// The open screen as RGBA pixels, `w` by `h`, in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_settings_draw(w: u32, h: u32) -> i32 {
    match SETTINGS.with(|s| {
        s.borrow()
            .as_ref()
            .map(|screen| screen.draw(w as usize, h as usize))
    }) {
        Some(px) => {
            set_out(&px);
            0
        }
        None => {
            set_out(b"no settings screen is open");
            1
        }
    }
}

/// The BLAKE3 hash of some bytes from `gp_alloc`, as 64 hex digits in the
/// output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_blake3(ptr: *mut u8, len: usize) -> i32 {
    let b = input(ptr, len);
    set_out(gp_package::hash(&b).as_bytes());
    0
}
