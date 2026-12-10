//! The arcade player's exports to JavaScript, wasm32 only: gp-play's
//! (its abi.rs) by the same names, so the mechanic page drives either
//! module the same way, plus `gp_play_info` and `gp_play_pictures`. As in
//! gp-play, bytes go in through a buffer from `gp_alloc`; text comes
//! back in the output buffer, read with `gp_out_ptr` and `gp_out_len`. A
//! function returning `i32` returns 0 when it worked and 1 when it didn't,
//! with the error's text in the output buffer. One module holds two
//! players: slot 0 for playing, slot 1 for a replay beside the model.
//!
//! The browser runs a module on one thread, so the cells below are never
//! reached from two places at once.

#![allow(unsafe_code)]

use std::cell::RefCell;

use crate::Player;

thread_local! {
    static PLAYERS: RefCell<[Option<Player>; 2]> = const { RefCell::new([None, None]) };
    static OUT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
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

fn with_player<T>(
    slot: u32,
    f: impl FnOnce(&mut Player) -> Result<T, String>,
) -> Result<T, String> {
    PLAYERS.with(|p| match p.borrow_mut().get_mut(slot as usize) {
        Some(Some(p)) => f(p),
        Some(None) => Err(format!("no game in slot {slot}: call gp_play_load first")),
        None => Err(format!("no slot {slot}: 0 and 1")),
    })
}

fn put(slot: u32, p: Result<Player, String>) -> i32 {
    result(p.and_then(|p| {
        PLAYERS.with(|c| match c.borrow_mut().get_mut(slot as usize) {
            Some(s) => {
                *s = Some(p);
                Ok(String::new())
            }
            None => Err(format!("no slot {slot}: 0 and 1")),
        })
    }))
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

/// A player for the page: sound on ([`Player::set_audio`]).
fn sounding(p: Result<Player, String>) -> Result<Player, String> {
    p.map(|mut p| {
        p.set_audio(true);
        p
    })
}

/// Adds the arcade sets a roms.toml lists (its `[[source.chip]]` rows,
/// docs/sources.md "Arcade chips") to those the board knows, so a zip of
/// one of them loads: call it before `gp_play_load` or `gp_sound_load`.
/// The board knows no set of its own. 0 with how many were new in the
/// output buffer, or 1 with the error.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sets_load(ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(
        std::str::from_utf8(&bytes)
            .map_err(|e| e.to_string())
            .and_then(gp_arcade::romset::add_roms_toml)
            .map(|n| n.to_string()),
    )
}

/// Powers on the romset (a MAME zip's bytes) in a slot.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_load(slot: u32, ptr: *mut u8, len: usize) -> i32 {
    let rom = input(ptr, len);
    put(slot, sounding(Player::new(&rom)))
}

/// Powers on the romset to replay an arcade input log: `rom_len` bytes of
/// zip then the log's text, in one buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_replay(slot: u32, ptr: *mut u8, len: usize, rom_len: usize) -> i32 {
    let bytes = input(ptr, len);
    if rom_len > bytes.len() {
        return result(Err("rom_len is past the buffer".into()));
    }
    let (rom, log) = bytes.split_at(rom_len);
    put(
        slot,
        std::str::from_utf8(log)
            .map_err(|e| e.to_string())
            .and_then(|log| sounding(Player::replay(rom, log))),
    )
}

/// Runs one frame with the controls in `pad`'s bits 0 to 6 (coin, start,
/// right, left, down, up, tap); 1 when the game read them, 0 when it
/// didn't, -1 on an error (its text in the output buffer).
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_step(slot: u32, pad: u32, reset: u32) -> i32 {
    match with_player(slot, |p| p.step(pad, reset != 0)) {
        Ok(polled) => i32::from(polled),
        Err(e) => {
            set_out(e.as_bytes());
            -1
        }
    }
}

/// Plays the next frame of a replayed log: 1 if it did, 0 at its end.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_advance(slot: u32) -> i32 {
    match with_player(slot, |p| p.advance()) {
        Ok(more) => i32::from(more),
        Err(e) => {
            set_out(e.as_bytes());
            -1
        }
    }
}

/// Plays a replayed log to a frame without drawing; returns the frame
/// reached.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_run_to(slot: u32, frame: u32) -> i32 {
    match with_player(slot, |p| p.run_to(u64::from(frame))) {
        Ok(f) => f as i32,
        Err(e) => {
            set_out(e.as_bytes());
            -1
        }
    }
}

/// The player's whole state ([`Player::save`]) at the returned pointer,
/// `gp_out_len` bytes, valid until the next call; null on an error, with
/// its text in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_save(slot: u32) -> *const u8 {
    match with_player(slot, |p| p.save()) {
        Ok(bytes) => {
            set_out(&bytes);
            gp_out_ptr()
        }
        Err(e) => {
            set_out(e.as_bytes());
            std::ptr::null()
        }
    }
}

/// Goes back to bytes `gp_play_save` gave, in a buffer from `gp_alloc`.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_restore(slot: u32, ptr: *mut u8, len: usize) -> i32 {
    let bytes = input(ptr, len);
    result(with_player(slot, |p| {
        p.restore(&bytes).map(|()| String::new())
    }))
}

/// Records the game's random draws at the draw sites in the buffer, one
/// a line ([`crate::Player::set_draw_sites`]); empty stops.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_draw_sites(slot: u32, ptr: *mut u8, len: usize) -> i32 {
    let bytes = if len == 0 {
        Box::default()
    } else {
        input(ptr, len)
    };
    result(with_player(slot, |p| {
        let text = std::str::from_utf8(&bytes).map_err(|e| e.to_string())?;
        p.set_draw_sites(text).map(|()| String::new())
    }))
}

/// The last frame's random draws in the output buffer, `SITE VALUE` a
/// line, the value in decimal ([`crate::Player::draws`]).
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_draws(slot: u32) -> i32 {
    result(with_player(slot, |p| {
        Ok(p.draws()
            .iter()
            .map(|(site, v)| format!("{site} {v}\n"))
            .collect())
    }))
}

/// Frames played since power-on.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_frame(slot: u32) -> u32 {
    with_player(slot, |p| Ok(p.frame() as u32)).unwrap_or(0)
}

/// The last frame's picture: 512 by 480 RGBA at the returned pointer, valid
/// until the next call. Null without a game.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_rgba(slot: u32) -> *const u8 {
    PLAYERS.with(|c| match c.borrow_mut().get_mut(slot as usize) {
        Some(Some(p)) => p.rgba().as_ptr(),
        _ => std::ptr::null(),
    })
}

/// What was played, as input log text, in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_input_log(slot: u32) -> i32 {
    result(with_player(slot, |p| Ok(p.input_log())))
}

/// The picture hash digest (hex, [`Player::digest`]), in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_digest(slot: u32) -> i32 {
    result(with_player(slot, |p| Ok(p.digest().to_hex())))
}

/// The machine's state hash now (hex), in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_hash(slot: u32) -> i32 {
    result(with_player(slot, |p| Ok(p.state_hash().to_hex())))
}

/// The last frame's sound in the output buffer: f32 samples, little
/// endian, left and right interleaved (`gp_play_audio_channels`).
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_audio(slot: u32) -> *const u8 {
    match with_player(slot, |p| {
        Ok(p.audio()
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect::<Vec<u8>>())
    }) {
        Ok(bytes) => {
            set_out(&bytes);
            gp_out_ptr()
        }
        Err(e) => {
            set_out(e.as_bytes());
            std::ptr::null()
        }
    }
}

/// Samples a second of `gp_play_audio`, each speaker.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_audio_rate() -> u32 {
    crate::AUDIO_RATE
}

/// The speakers `gp_play_audio` interleaves: 2. gp-play has no such
/// export, and the page reads its sound as one.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_audio_channels() -> u32 {
    crate::AUDIO_CHANNELS
}

/// The screen, the frame rate and the buttons as JSON ([`crate::info`]),
/// in the output buffer. Needs no game loaded: with none, the set is `""`.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_info(slot: u32) -> i32 {
    let system = with_player(slot, |p| Ok(p.system().to_owned())).unwrap_or_default();
    result(Ok(crate::info(&system)))
}

/// Every frame's picture hash, frame 0 first, one in hex a line, in the
/// output buffer: what `just play-web-arcade` compares with the native
/// build's.
#[unsafe(no_mangle)]
pub extern "C" fn gp_play_pictures(slot: u32) -> i32 {
    result(with_player(slot, |p| {
        Ok(p.pictures().iter().map(|h| format!("{h:016x}\n")).collect())
    }))
}

thread_local! {
    static SOUND: RefCell<Option<crate::SoundPlayer>> = const { RefCell::new(None) };
}

fn with_sound<T>(
    f: impl FnOnce(&mut crate::SoundPlayer) -> Result<T, String>,
) -> Result<T, String> {
    SOUND.with(|s| match s.borrow_mut().as_mut() {
        Some(p) => f(p),
        None => Err("no sound board: call gp_sound_load first".into()),
    })
}

/// Powers on the sound board alone ([`crate::SoundPlayer`]) from a MAME
/// zip's bytes: for a page whose game is a model, which writes the latches
/// itself.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_load(ptr: *mut u8, len: usize) -> i32 {
    let rom = input(ptr, len);
    result(crate::SoundPlayer::new(&rom).map(|p| {
        SOUND.with(|s| *s.borrow_mut() = Some(p));
        String::new()
    }))
}

/// Runs the sound board one frame with the latch writes in the buffer
/// ([`crate::LATCH_RECORD`] bytes each; `len` 0 for none, with any `ptr`).
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_frame(ptr: *mut u8, len: usize) -> i32 {
    let records = if len == 0 {
        Box::default()
    } else {
        input(ptr, len)
    };
    result(with_sound(|p| p.frame(&records).map(|()| String::new())))
}

/// Runs the sound board one frame with a model's sound requests, two bytes
/// each (the latch, then the byte; `len` 0 for none, with any `ptr`),
/// timed as the game's interrupt sends them ([`crate::REQUEST_AT`]).
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_requests_frame(ptr: *mut u8, len: usize) -> i32 {
    let bytes = if len == 0 {
        Box::default()
    } else {
        input(ptr, len)
    };
    let requests: Vec<(u8, u8)> = bytes.chunks_exact(2).map(|r| (r[0], r[1])).collect();
    if bytes.len() % 2 != 0 {
        return result(Err(format!(
            "{} bytes of requests: 2 a request",
            bytes.len()
        )));
    }
    result(with_sound(|p| {
        p.requests(&requests).map(|()| String::new())
    }))
}

/// The sound board's last frame in the output buffer, as `gp_play_audio`
/// gives a player's: f32, little endian, left and right interleaved.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_audio() -> *const u8 {
    match with_sound(|p| {
        Ok(p.audio()
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect::<Vec<u8>>())
    }) {
        Ok(bytes) => {
            set_out(&bytes);
            gp_out_ptr()
        }
        Err(e) => {
            set_out(e.as_bytes());
            std::ptr::null()
        }
    }
}

/// Keeps the sound board as it is ([`crate::SoundPlayer::keep`]), for
/// `gp_sound_back`: a theme's scene plays a tune on it while the game holds.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_keep() -> i32 {
    result(with_sound(|p| {
        p.keep();
        Ok(String::new())
    }))
}

/// Puts back the sound board `gp_sound_keep` kept, every part as it was.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_back() -> i32 {
    result(with_sound(|p| p.back().map(|()| String::new())))
}

/// The byte latch `latch` (0 to 3) holds, or -1 with no board.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_latch(latch: u32) -> i32 {
    with_sound(|p| Ok(i32::from(p.latch(latch as u8)))).unwrap_or(-1)
}

/// A hash of the sound board's state (hex), in the output buffer.
#[unsafe(no_mangle)]
pub extern "C" fn gp_sound_hash() -> i32 {
    result(with_sound(|p| Ok(format!("{:016x}", p.state_hash()))))
}
