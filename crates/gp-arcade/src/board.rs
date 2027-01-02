//! The board trait: what the tools outside the emulator see of an arcade
//! board, so a second board is a second case of one trait and not a change
//! to every caller.
//!
//! A board has five parts, each a group of the trait's methods:
//!
//! | Part | Methods |
//! |---|---|
//! | CPU | `step`, `frame`, `time`, `frame_start`, the instruction trace, the access log, the watch list, forced draws, `watchdog_fired` |
//! | Memory map | `peek`, `ram_record`, `work_ram`, `sprite_ram`, `sound_ram`, `palette_ram`, and [`BoardSpec::memory`] |
//! | Video | `picture`, `pens`, `gfx`, `sprite_mask`, `picture_hash`, and [`BoardSpec::screen`] |
//! | Sound | `ay_writes`, `ay_registers_written`, the speakers' samples, the latch log |
//! | Inputs | [`Controls`], `ports`, `polled`, and [`BoardSpec::inputs`] |
//!
//! With the state (`snapshot`, `restore`, `state_hash`) and the event log.
//! What doesn't change while a board runs (its CPUs and clocks, its memory
//! map, its screen, its input columns, how a sprite is named and what a
//! bank is) is its [`BoardSpec`]: the kit and a theme's names are written
//! through [`BoardSpec::sprite_name`] and [`BoardSpec::bank_of`], so a
//! theme record holds only those names and none changes when a second
//! board comes.
//!
//! The first case is Midway MCR with the 91490 CPU board, [`MCR_91490`],
//! run by [`crate::Mcr`]. [`power_on`] gives the board a loaded set runs
//! on, and [`spec_of_set`] says which that is; a set no board runs is said
//! to be unsupported by [`crate::mamelist`], from MAME's own list.

use crate::attotime::Attotime;
use crate::events::BoardEvent;
use crate::romset::Romset;
use crate::video::Gfx;

/// The board's CPU records and its inputs: an instruction traced, a memory
/// access, a forced draw and a frame's controls.
pub use crate::mcr::{Access, AccessKind, Controls, Force, Trace};

/// One CPU of a board: MAME's tag for it, its kind and its clock in Hz.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cpu {
    pub tag: &'static str,
    pub kind: &'static str,
    pub clock: u32,
}

/// One range of a CPU's address space and what is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemoryRange {
    /// The CPU's tag ([`Cpu::tag`]).
    pub cpu: &'static str,
    pub start: u16,
    pub end: u16,
    /// What it is: `rom`, `work-ram`, `sprite-ram`, `video-ram`,
    /// `palette-ram`, `sound-ram` or `io`.
    pub what: &'static str,
}

/// One ROM region a set fills: MAME's name for it and its size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RomRegion {
    pub name: &'static str,
    pub size: usize,
}

/// What a board is, apart from any one run of it.
#[derive(Debug)]
pub struct BoardSpec {
    /// gp's id for the board, its hardware name (`mcr-91490`).
    pub id: &'static str,
    /// Its name in words.
    pub name: &'static str,
    /// MAME's source file whose sets may run on it (`midway/mcr.cpp`).
    pub mame_source: &'static str,
    pub cpus: &'static [Cpu],
    pub memory: &'static [MemoryRange],
    pub rom_regions: &'static [RomRegion],
    /// The screen's width and height in pixels, and its frames a second.
    pub screen: (u32, u32, u32),
    /// The bytes of a frame's RAM record ([`Board::ram_record`]).
    pub ram_record: usize,
    /// The sound chips, by MAME's device name.
    pub sound: &'static [&'static str],
    /// The input log's columns, one letter a control from bit 0
    /// ([`Controls::from_bits`]).
    pub inputs: &'static str,
    /// How many sprite pictures the board has: a sprite's code is below it.
    pub sprite_codes: u16,
    /// How many colour banks a sprite is drawn in.
    pub banks: u8,
}

impl BoardSpec {
    /// The colour bank of a sprite drawn with these flags, 0 to
    /// `banks - 1`: on MCR the flags' low two bits as the sprite RAM holds
    /// them (the board's palette select is their inverse, `!flags & 3`);
    /// every banked name goes by this number, never by the inverted one.
    #[must_use]
    pub fn bank_of(&self, flags: u8) -> u8 {
        flags & (self.banks - 1)
    }

    /// The name a theme gives a sprite of the board: its entity and its
    /// picture code in hex, `sprite-mug-4d`.
    #[must_use]
    pub fn sprite_name(&self, entity: &str, code: u16) -> String {
        format!("sprite-{entity}-{code:02x}")
    }

    /// The name of a board sprite's picture in one colour bank,
    /// `sprite-ENTITY-CODE@BANK`.
    #[must_use]
    pub fn banked_name(&self, entity: &str, code: u16, bank: u8) -> String {
        format!(
            "{}@{}",
            self.sprite_name(entity, code),
            bank & (self.banks - 1)
        )
    }

    /// Whether a set with these ROM regions (MAME's names and sizes) fits
    /// the board's: each is one of its regions and no larger.
    #[must_use]
    pub fn fits_regions<'a>(&self, regions: impl IntoIterator<Item = (&'a str, usize)>) -> bool {
        regions.into_iter().all(|(name, size)| {
            self.rom_regions
                .iter()
                .any(|r| r.name == name && size <= r.size)
        })
    }
}

/// Midway MCR with the 91490 CPU board and the 90913 SSIO sound board,
/// as MAME 0.276's mcr.cpp has it (`mcr_91490`): what [`crate::Mcr`] runs.
pub static MCR_91490: BoardSpec = BoardSpec {
    id: "mcr-91490",
    name: "Midway MCR (91490 CPU board, 90913 SSIO sound board)",
    mame_source: "midway/mcr.cpp",
    cpus: &[
        Cpu {
            tag: "maincpu",
            kind: "Z80",
            clock: crate::mcr::MAIN_CLOCK,
        },
        Cpu {
            tag: "ssio:cpu",
            kind: "Z80",
            clock: crate::mcr::SSIO_CPU_CLOCK,
        },
    ],
    memory: &[
        MemoryRange {
            cpu: "maincpu",
            start: 0x0000,
            end: 0xdfff,
            what: "rom",
        },
        MemoryRange {
            cpu: "maincpu",
            start: 0xe000,
            end: 0xe7ff,
            what: "work-ram",
        },
        MemoryRange {
            cpu: "maincpu",
            start: 0xe800,
            end: 0xebff,
            what: "sprite-ram",
        },
        MemoryRange {
            cpu: "maincpu",
            start: 0xf000,
            end: 0xf7ff,
            what: "video-ram",
        },
        MemoryRange {
            cpu: "maincpu",
            start: 0xf800,
            end: 0xffff,
            what: "palette-ram",
        },
        MemoryRange {
            cpu: "ssio:cpu",
            start: 0x0000,
            end: 0x3fff,
            what: "rom",
        },
        MemoryRange {
            cpu: "ssio:cpu",
            start: 0x8000,
            end: 0x8fff,
            what: "sound-ram",
        },
        MemoryRange {
            cpu: "ssio:cpu",
            start: 0x9000,
            end: 0xefff,
            what: "io",
        },
    ],
    rom_regions: &[
        RomRegion {
            name: "maincpu",
            size: 0x10000,
        },
        RomRegion {
            name: "ssio:cpu",
            size: 0x10000,
        },
        RomRegion {
            name: "gfx1",
            size: 0x8000,
        },
        RomRegion {
            name: "gfx2",
            size: 0x20000,
        },
    ],
    screen: (512, 480, 30),
    ram_record: crate::mcr::RAM_RECORD,
    sound: &["ay8910", "ay8910"],
    inputs: "CSRLDUTX",
    sprite_codes: 512,
    banks: 4,
};

/// Every board gp emulates, the first first.
/// Nintendo's Donkey Kong board (the two board set, TKG-04).
pub static DKONG_TKG04: BoardSpec = BoardSpec {
    id: "dkong-tkg04",
    name: "Nintendo Donkey Kong (TKG-04, two board set)",
    mame_source: "nintendo/dkong.cpp",
    cpus: &[
        Cpu {
            tag: "maincpu",
            kind: "Z80",
            clock: crate::dkong::MAIN_CLOCK,
        },
        Cpu {
            tag: "soundcpu",
            kind: "MB8884",
            clock: crate::dkong::SOUND_CLOCK,
        },
    ],
    memory: &[
        MemoryRange {
            cpu: "maincpu",
            start: 0x0000,
            end: 0x3fff,
            what: "rom",
        },
        MemoryRange {
            cpu: "maincpu",
            start: 0x6000,
            end: 0x6bff,
            what: "work-ram",
        },
        MemoryRange {
            cpu: "maincpu",
            start: 0x7000,
            end: 0x73ff,
            what: "sprite-ram",
        },
        MemoryRange {
            cpu: "maincpu",
            start: 0x7400,
            end: 0x77ff,
            what: "video-ram",
        },
        MemoryRange {
            cpu: "maincpu",
            start: 0x7800,
            end: 0x7d87,
            what: "io",
        },
        MemoryRange {
            cpu: "soundcpu",
            start: 0x0000,
            end: 0x0fff,
            what: "rom",
        },
    ],
    rom_regions: &[
        RomRegion {
            name: "maincpu",
            size: 0x10000,
        },
        RomRegion {
            name: "soundcpu",
            size: 0x1800,
        },
        RomRegion {
            name: "gfx1",
            size: 0x1000,
        },
        RomRegion {
            name: "gfx2",
            size: 0x2000,
        },
        RomRegion {
            name: "proms",
            size: 0x300,
        },
    ],
    // The picture after the cabinet's quarter turn; 60.606 frames a second.
    screen: (224, 256, 61),
    ram_record: crate::dkong::RAM_RECORD,
    sound: &["discrete", "dac"],
    inputs: "CSRLDUT",
    sprite_codes: 128,
    banks: 1,
};

#[must_use]
pub fn boards() -> &'static [&'static BoardSpec] {
    static ALL: [&BoardSpec; 2] = [&MCR_91490, &DKONG_TKG04];
    &ALL
}

/// The board a loaded set runs on. Every set [`crate::romset`] loads has
/// the MCR 91490's regions, so today it is that one.
#[must_use]
pub fn spec_of_set(rom: &Romset) -> &'static BoardSpec {
    if rom.dkong { &DKONG_TKG04 } else { &MCR_91490 }
}

/// The board a set runs on, at power-on (the oracle's frame 0).
#[must_use]
pub fn power_on(rom: &Romset) -> Box<dyn Board> {
    if rom.dkong {
        Box::new(crate::dkong::Dkong::power_on(rom))
    } else {
        Box::new(crate::Mcr::power_on(rom))
    }
}

/// An arcade board as the tools outside the emulator use it. Every method
/// is the board's own, unchanged: on MCR, [`crate::Mcr`]'s of the same
/// name.
pub trait Board: Send + Sync {
    /// What the board is.
    fn spec(&self) -> &'static BoardSpec;
    /// A copy of the whole board, to run on from here.
    fn clone_board(&self) -> Box<dyn Board>;

    // The CPU.
    /// Runs one frame with a frame's controls.
    fn step(&mut self, controls: Controls);
    /// Frames run since power-on.
    fn frame(&self) -> u64;
    /// The board's time now.
    fn time(&self) -> Attotime;
    /// When the last frame run started, where trace and event positions
    /// count from.
    fn frame_start(&self) -> Attotime;
    /// Turns the instruction trace on or off. Off drops what it held.
    fn set_trace(&mut self, on: bool);
    /// The instructions every CPU started since the last call.
    fn take_trace(&mut self) -> Vec<Trace>;
    /// Keeps the trace and the access log to the main CPU's instructions
    /// at `pcs`, or with `None` to every instruction again.
    fn set_watch(&mut self, pcs: Option<&[u16]>);
    /// Turns the access log on or off. Off drops what it held.
    fn set_accesses(&mut self, on: bool);
    /// The accesses since the last call.
    fn take_accesses(&mut self) -> Vec<Access>;
    /// Sets the game's next random draws where its call of the random
    /// routine comes back.
    fn force_draws(&mut self, forces: &[Force]);
    /// The forced draws not yet landed.
    fn forces_waiting(&self) -> &[Force];
    /// The forced draws that landed.
    fn forced(&self) -> &[Force];
    /// Whether the watchdog has run out since power-on.
    fn watchdog_fired(&self) -> bool;
    /// The program counter of CPU `cpu` (0 the main CPU, in
    /// [`BoardSpec::cpus`]' order).
    fn cpu_pc(&self, cpu: usize) -> u16;
    /// CPU `cpu`'s whole state when it is a Z80, for the tools that run
    /// its instructions again (`gp cycles`).
    fn z80(&self, cpu: usize) -> Option<&crate::z80::Z80>;
    /// Turns the event log on or off ([`crate::events`]).
    fn set_events(&mut self, on: bool);
    /// The events since the last call.
    fn take_events(&mut self) -> Vec<BoardEvent>;

    // The memory map.
    /// A byte as the main CPU would read it, without side effects.
    fn peek(&self, addr: u16) -> u8;
    /// The oracle's RAM record (docs/oracle-mame.md).
    fn ram_record(&self) -> Vec<u8>;
    /// The main CPU's work RAM.
    fn work_ram(&self) -> &[u8];
    /// The sprite RAM, as the main CPU writes it.
    fn sprite_ram(&self) -> &[u8];
    /// The sound CPU's RAM.
    fn sound_ram(&self) -> &[u8];
    /// The palette RAM.
    fn palette_ram(&self) -> &[u8];

    // The video.
    /// The last frame's picture as 0xRRGGBB, rows from the top.
    fn picture(&self) -> Vec<u32>;
    /// The last frame's picture as pens, and the palette they were drawn
    /// with: 64 colours on the MCR board, 256 on Donkey Kong's.
    fn pens(&self) -> (&[u8], &[u32]);
    /// The graphics ROMs decoded as the MCR board's tiles and sprites;
    /// `None` on a board whose graphics aren't of that shape.
    fn gfx(&self) -> Option<&Gfx>;
    /// Which pixels of the last frame a sprite drew.
    fn sprite_mask(&self) -> Vec<bool>;
    /// The oracle's hash of the last frame's picture.
    fn picture_hash(&self) -> u64;

    // The sound.
    /// The sound CPU's writes to its sound chips in the last frame run.
    fn ay_writes(&self) -> &[(u8, u8, u8)];
    /// The sound chips' registers written in the last frame run.
    fn ay_registers_written(&self) -> &[(u8, u8, u8)];
    /// Keeps the speakers' samples from now on, or stops.
    fn set_audio(&mut self, on: bool);
    /// The speakers' samples made since the last call.
    fn take_audio(&mut self) -> Vec<[f32; 2]>;
    /// Logs each latch write as it reaches the sound board, or stops.
    fn set_latch_log(&mut self, on: bool);
    /// The latch writes that reached the sound board since the last call.
    fn take_latch_log(&mut self) -> Vec<(Attotime, u8, u8)>;

    // The inputs.
    /// The input ports as the last frame's controls set them.
    fn ports(&self) -> [u8; 5];
    /// Whether the game read its input ports in the last frame run.
    fn polled(&self) -> bool;

    // The state.
    /// The whole machine state, without the ROMs.
    fn snapshot(&self) -> Vec<u8>;
    /// Puts back a snapshot of this board (same ROMs).
    fn restore(&mut self, snap: &[u8]) -> Result<(), String>;
    /// A hash of the whole state.
    fn state_hash(&self) -> u64;
    /// The recorded state a recording keeps for each checkpoint
    /// ([`crate::canonical`]).
    fn recorded_state(&self) -> Vec<u8>;
}

impl Clone for Box<dyn Board> {
    fn clone(&self) -> Self {
        self.clone_board()
    }
}

/// [`power_on`] with the board timed as a MAME version times it: "0.276"
/// (what [`power_on`] gives), and on Donkey Kong's board "0.264" and
/// "0.221" as well, the versions whose recordings it plays
/// ([`crate::dkong::Timing`]).
pub fn power_on_as(rom: &Romset, mame: &str) -> Result<Box<dyn Board>, String> {
    use crate::dkong::Timing;
    let timing = match mame {
        "0.276" => return Ok(power_on(rom)),
        "0.264" => Timing::Mame264,
        "0.221" => Timing::Mame221,
        _ => {
            return Err(format!(
                "no board is timed as MAME {mame}: 0.276, 0.264 or 0.221"
            ));
        }
    };
    if !rom.dkong {
        return Err(format!(
            "{} is timed as MAME 0.276 only; {mame} is one of Donkey Kong's board's",
            spec_of_set(rom).name
        ));
    }
    Ok(Box::new(crate::dkong::Dkong::power_on_as(rom, timing)))
}

impl Board for crate::Mcr {
    fn spec(&self) -> &'static BoardSpec {
        &MCR_91490
    }
    fn clone_board(&self) -> Box<dyn Board> {
        Box::new(self.clone())
    }
    fn step(&mut self, controls: Controls) {
        crate::Mcr::step(self, controls);
    }
    fn frame(&self) -> u64 {
        crate::Mcr::frame(self)
    }
    fn time(&self) -> Attotime {
        crate::Mcr::time(self)
    }
    fn frame_start(&self) -> Attotime {
        crate::Mcr::frame_start(self)
    }
    fn set_trace(&mut self, on: bool) {
        crate::Mcr::set_trace(self, on);
    }
    fn take_trace(&mut self) -> Vec<Trace> {
        crate::Mcr::take_trace(self)
    }
    fn set_watch(&mut self, pcs: Option<&[u16]>) {
        crate::Mcr::set_watch(self, pcs);
    }
    fn set_accesses(&mut self, on: bool) {
        crate::Mcr::set_accesses(self, on);
    }
    fn take_accesses(&mut self) -> Vec<Access> {
        crate::Mcr::take_accesses(self)
    }
    fn force_draws(&mut self, forces: &[Force]) {
        crate::Mcr::force_draws(self, forces.iter().copied());
    }
    fn forces_waiting(&self) -> &[Force] {
        crate::Mcr::forces_waiting(self)
    }
    fn forced(&self) -> &[Force] {
        crate::Mcr::forced(self)
    }
    fn watchdog_fired(&self) -> bool {
        crate::Mcr::watchdog_fired(self)
    }
    fn cpu_pc(&self, cpu: usize) -> u16 {
        if cpu == 0 { self.main.pc } else { self.ssio.pc }
    }
    fn z80(&self, cpu: usize) -> Option<&crate::z80::Z80> {
        match cpu {
            0 => Some(&self.main),
            1 => Some(&self.ssio),
            _ => None,
        }
    }
    fn set_events(&mut self, on: bool) {
        crate::Mcr::set_events(self, on);
    }
    fn take_events(&mut self) -> Vec<BoardEvent> {
        crate::Mcr::take_events(self)
    }
    fn peek(&self, addr: u16) -> u8 {
        crate::Mcr::peek(self, addr)
    }
    fn ram_record(&self) -> Vec<u8> {
        crate::Mcr::ram_record(self)
    }
    fn work_ram(&self) -> &[u8] {
        &self.board.nvram
    }
    fn sprite_ram(&self) -> &[u8] {
        &self.board.spriteram
    }
    fn sound_ram(&self) -> &[u8] {
        crate::Mcr::sound_ram(self)
    }
    fn palette_ram(&self) -> &[u8] {
        crate::Mcr::palette_ram(self)
    }
    fn picture(&self) -> Vec<u32> {
        crate::Mcr::picture(self)
    }
    fn pens(&self) -> (&[u8], &[u32]) {
        let (pens, palette) = crate::Mcr::pens(self);
        (pens, &palette[..])
    }
    fn gfx(&self) -> Option<&Gfx> {
        Some(crate::Mcr::gfx(self))
    }
    fn sprite_mask(&self) -> Vec<bool> {
        crate::Mcr::sprite_mask(self)
    }
    fn picture_hash(&self) -> u64 {
        crate::Mcr::picture_hash(self)
    }
    fn ay_writes(&self) -> &[(u8, u8, u8)] {
        crate::Mcr::ay_writes(self)
    }
    fn ay_registers_written(&self) -> &[(u8, u8, u8)] {
        crate::Mcr::ay_registers_written(self)
    }
    fn set_audio(&mut self, on: bool) {
        crate::Mcr::set_audio(self, on);
    }
    fn take_audio(&mut self) -> Vec<[f32; 2]> {
        crate::Mcr::take_audio(self)
    }
    fn set_latch_log(&mut self, on: bool) {
        crate::Mcr::set_latch_log(self, on);
    }
    fn take_latch_log(&mut self) -> Vec<(Attotime, u8, u8)> {
        crate::Mcr::take_latch_log(self)
    }
    fn ports(&self) -> [u8; 5] {
        crate::Mcr::ports(self)
    }
    fn polled(&self) -> bool {
        crate::Mcr::polled(self)
    }
    fn snapshot(&self) -> Vec<u8> {
        crate::Mcr::snapshot(self)
    }
    fn restore(&mut self, snap: &[u8]) -> Result<(), String> {
        crate::Mcr::restore(self, snap)
    }
    fn state_hash(&self) -> u64 {
        crate::Mcr::state_hash(self)
    }
    fn recorded_state(&self) -> Vec<u8> {
        crate::Mcr::recorded_state(self)
    }
}

impl Board for crate::dkong::Dkong {
    fn spec(&self) -> &'static BoardSpec {
        &DKONG_TKG04
    }
    fn clone_board(&self) -> Box<dyn Board> {
        Box::new(self.clone())
    }
    fn step(&mut self, controls: Controls) {
        crate::dkong::Dkong::step(self, controls);
    }
    fn frame(&self) -> u64 {
        crate::dkong::Dkong::frame(self)
    }
    fn time(&self) -> Attotime {
        crate::dkong::Dkong::time(self)
    }
    fn frame_start(&self) -> Attotime {
        self.board.frame_start
    }
    fn set_trace(&mut self, on: bool) {
        crate::dkong::Dkong::set_trace(self, on);
    }
    fn take_trace(&mut self) -> Vec<Trace> {
        crate::dkong::Dkong::take_trace(self)
    }
    fn set_watch(&mut self, pcs: Option<&[u16]>) {
        crate::dkong::Dkong::set_watch(self, pcs);
    }
    fn set_accesses(&mut self, on: bool) {
        crate::dkong::Dkong::set_accesses(self, on);
    }
    fn take_accesses(&mut self) -> Vec<Access> {
        crate::dkong::Dkong::take_accesses(self)
    }
    fn force_draws(&mut self, forces: &[Force]) {
        crate::dkong::Dkong::force_draws(self, forces.iter().copied());
    }
    fn forces_waiting(&self) -> &[Force] {
        crate::dkong::Dkong::forces_waiting(self)
    }
    fn forced(&self) -> &[Force] {
        crate::dkong::Dkong::forced(self)
    }
    fn watchdog_fired(&self) -> bool {
        self.board.watchdog_fired
    }
    /// The sound CPU isn't a Z80: its PC is 12 bits of an MCS-48's.
    fn cpu_pc(&self, cpu: usize) -> u16 {
        if cpu == 0 {
            self.main.pc
        } else {
            self.sound.pc
        }
    }
    fn z80(&self, cpu: usize) -> Option<&crate::z80::Z80> {
        (cpu == 0).then_some(&self.main)
    }
    fn set_events(&mut self, on: bool) {
        crate::dkong::Dkong::set_events(self, on);
    }
    fn take_events(&mut self) -> Vec<BoardEvent> {
        crate::dkong::Dkong::take_events(self)
    }
    fn peek(&self, addr: u16) -> u8 {
        crate::dkong::Dkong::peek(self, addr)
    }
    fn ram_record(&self) -> Vec<u8> {
        crate::dkong::Dkong::ram_record(self)
    }
    fn work_ram(&self) -> &[u8] {
        &self.board.ram
    }
    fn sprite_ram(&self) -> &[u8] {
        &self.board.sprite_ram
    }
    /// The sound CPU's 64 bytes.
    fn sound_ram(&self) -> &[u8] {
        &self.sound.ram
    }
    /// The colours are in PROMs: the board has no palette RAM.
    fn palette_ram(&self) -> &[u8] {
        &[]
    }
    fn picture(&self) -> Vec<u32> {
        crate::dkong::Dkong::picture(self)
    }
    fn pens(&self) -> (&[u8], &[u32]) {
        crate::dkong::Dkong::pens(self)
    }
    fn gfx(&self) -> Option<&Gfx> {
        None
    }
    fn sprite_mask(&self) -> Vec<bool> {
        crate::dkong::Dkong::sprite_mask(self)
    }
    fn picture_hash(&self) -> u64 {
        crate::dkong::Dkong::picture_hash(self)
    }
    /// The board has no AY chips: its sound is a circuit of discrete
    /// parts and a DAC ([`crate::dkong::sound`]).
    fn ay_writes(&self) -> &[(u8, u8, u8)] {
        &[]
    }
    fn ay_registers_written(&self) -> &[(u8, u8, u8)] {
        &[]
    }
    fn set_audio(&mut self, on: bool) {
        crate::dkong::Dkong::set_audio(self, on);
    }
    fn take_audio(&mut self) -> Vec<[f32; 2]> {
        crate::dkong::Dkong::take_audio(self)
    }
    fn set_latch_log(&mut self, on: bool) {
        crate::dkong::Dkong::set_latch_log(self, on);
    }
    fn take_latch_log(&mut self) -> Vec<(Attotime, u8, u8)> {
        crate::dkong::Dkong::take_latch_log(self)
    }
    fn ports(&self) -> [u8; 5] {
        crate::dkong::Dkong::ports(self)
    }
    fn polled(&self) -> bool {
        self.board.polled
    }
    fn snapshot(&self) -> Vec<u8> {
        crate::dkong::Dkong::snapshot(self)
    }
    fn restore(&mut self, snap: &[u8]) -> Result<(), String> {
        crate::dkong::Dkong::restore(self, snap)
    }
    fn state_hash(&self) -> u64 {
        crate::dkong::Dkong::state_hash(self)
    }
    fn recorded_state(&self) -> Vec<u8> {
        crate::dkong::Dkong::ram_record(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_board_names_sprites_and_banks_as_the_theme_records_do() {
        let b = &MCR_91490;
        assert_eq!(b.sprite_name("mug", 0x4d), "sprite-mug-4d");
        assert_eq!(b.sprite_name("player", 1), "sprite-player-01");
        assert_eq!(b.sprite_name("player", 0x1ff), "sprite-player-1ff");
        assert_eq!(b.banked_name("player", 1, 2), "sprite-player-01@2");
        assert_eq!(b.banked_name("player", 1, 6), "sprite-player-01@2");
        for flags in 0..=255u8 {
            assert_eq!(b.bank_of(flags), flags & 3);
        }
    }

    #[test]
    fn a_set_fits_the_board_by_its_regions() {
        let b = &MCR_91490;
        assert!(b.fits_regions([("maincpu", 0xe000), ("gfx2", 0x20000)]));
        assert!(!b.fits_regions([("maincpu", 0xe000), ("snt:cpu", 0x4000)]));
        assert!(!b.fits_regions([("gfx1", 0x10000)]));
        assert_eq!(boards().len(), 2);
        assert_eq!(boards()[0].id, "mcr-91490");
    }
}
