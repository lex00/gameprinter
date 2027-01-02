// license:BSD-3-Clause
// copyright-holders:Couriersud
//
// A port of the Donkey Kong (TKG-04, two board set) machine of MAME:
// src/mame/nintendo/dkong.cpp, dkong_v.cpp and dkong_a.cpp (Couriersud,
// and the authors those files name), with the parts of src/emu it leans
// on: schedule.cpp and diexec.cpp (Aaron Giles) for the suspend, trigger
// and quantum rules, screen.cpp (Aaron Giles) for the beam, and
// src/devices/machine/latch8.cpp (Couriersud) and watchdog.cpp
// (Aaron Giles).
//
// Two versions of those files are followed, chosen by [`Timing`]: 0.276,
// the oracle's, and 0.264. They differ in how the Z80 gives the 8257 the
// bus. The recordings of real games (.inp) that exist were made on MAME
// 0.264 or before, and a recording only plays on a machine that times
// the bus as its MAME did: on 0.276 itself each one loses its place
// within a minute.

//! Nintendo's Donkey Kong board, as MAME runs it.
//!
//! What decides the game's random numbers is how long the main loop idles
//! each frame, and that depends on how long the 8257 holds the bus to copy
//! the sprites. MAME doesn't model that as a fixed cost: the controller is
//! a device of its own on the scheduler, the Z80 is halted through an
//! input line, and how much time the halted Z80 is charged depends on
//! where each timeslice ends. So this file follows MAME's scheduler step
//! for step, every timer of the machine included, rather than the board's
//! schematics.

pub mod i8257;
pub mod mcs48;
pub mod sound;
pub mod video;

use std::sync::Arc;

use crate::attotime::{ATTOSECONDS_PER_SECOND, Attotime};
use crate::events::{BoardEvent, Happened};
use crate::irq::IrqLine;
use crate::mcr::{Access, AccessKind, Controls, Force, Trace};
use crate::romset::Romset;
use crate::sched::{Exec, Scheduler};
use crate::state::{Reader, Writer};
use crate::z80::{Z80, Z80Bus};
use i8257::I8257;
use mcs48::{Mcs48, Mcs48Bus};

/// CLOCK_1H: the 61.44 MHz crystal over 5, over 4.
pub const MAIN_CLOCK: u32 = 3_072_000;
/// The sound CPU's crystal; an MCS-48 cycle is 15 clocks.
pub const SOUND_CLOCK: u32 = 6_000_000;
const SOUND_CYCLES: u32 = SOUND_CLOCK.div_ceil(15);

const MAIN: usize = 0;
const DMA: usize = 1;
const SND: usize = 2;

pub const HTOTAL: i64 = 384;
pub const VTOTAL: i64 = 264;
pub const VBSTART: i64 = 240;
pub const VBEND: i64 = 16;
/// The picture's size before the cabinet's quarter turn.
pub const WIDTH: usize = 256;
pub const HEIGHT: usize = 224;
/// set_raw's frame period: whole attoseconds of the 6.144 MHz pixel clock.
pub const FRAME_PERIOD: i64 = (ATTOSECONDS_PER_SECOND / 6_144_000) * HTOTAL * VTOTAL;
const SCANTIME: i64 = FRAME_PERIOD / VTOTAL;
const PIXELTIME: i64 = FRAME_PERIOD / (VTOTAL * HTOTAL);
const VBLANK_PERIOD: i64 = SCANTIME * (VTOTAL - (VBSTART - VBEND));

/// The bytes a capture keeps each frame: work RAM, sprite RAM, video RAM.
pub const RAM_RECORD: usize = 0xc00 + 0x400 + 0x400;

const SUSPEND_HALT: u32 = 1;
const SUSPEND_RESET: u32 = 2;
const SUSPEND_TRIGGER: u32 = 8;

/// Which MAME the board keeps time as. The two differ in how the Z80
/// gives the 8257 the bus, and so in how long the main loop idles each
/// frame, which is what the game draws its random numbers from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Timing {
    /// MAME 0.276, the oracle's: the Z80 (generated from z80.lst) takes
    /// the bus request on its BUSRQ line, stops at the next instruction
    /// and acknowledges, and only then does the 8257 start.
    #[default]
    Mame276,
    /// MAME 0.264 and the versions before it back to 0.200 at least,
    /// which the recordings of real games were made on: the 8257 is told
    /// it has the bus at once, and the Z80 is stopped through its HALT
    /// line, a timeslice later. Its Z80 runs whole instructions.
    Mame264,
    /// MAME 0.217 to 0.221 (and perhaps a little either side): as 0.264,
    /// but with the sound CPU core MAME had before it was rewritten for
    /// 0.241, which spends an instruction's cycles after it runs and
    /// looks for interrupts once a timeslice. Its port writes land a few
    /// microseconds apart from the later core's, which moves the ends of
    /// the timeslices the halted Z80 is charged.
    Mame221,
}

impl Timing {
    /// Whether the Z80 and the bus follow 0.264's rules (0.221 too).
    fn halts(self) -> bool {
        self != Self::Mame276
    }

    fn code(self) -> u8 {
        match self {
            Self::Mame276 => 0,
            Self::Mame264 => 1,
            Self::Mame221 => 2,
        }
    }
}

/// What a timer does when it fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    SoundUpdate,
    Watchdog,
    VblankBegin,
    VblankEnd,
    Scanline0,
    /// The driver's own timer, every line.
    Scanline,
    Nmi,
    Busrq,
    Halt,
    SoundIrq,
    /// The three latch8 devices: the sound command, the sound signals, and
    /// the sound CPU's port 2.
    Latch3d,
    Latch6h,
    LatchVp2,
    SoftReset,
}

impl What {
    const ALL: [Self; 14] = [
        Self::SoundUpdate,
        Self::Watchdog,
        Self::VblankBegin,
        Self::VblankEnd,
        Self::Scanline0,
        Self::Scanline,
        Self::Nmi,
        Self::Busrq,
        Self::Halt,
        Self::SoundIrq,
        Self::Latch3d,
        Self::Latch6h,
        Self::LatchVp2,
        Self::SoftReset,
    ];
}

impl crate::sched::TimerCode for What {
    fn code(self) -> (u8, u8) {
        (
            Self::ALL.iter().position(|w| *w == self).expect("listed") as u8,
            0,
        )
    }

    fn from_code(tag: u8, _arg: u8) -> Result<Self, String> {
        Self::ALL
            .get(usize::from(tag))
            .copied()
            .ok_or_else(|| format!("unknown timer {tag} in snapshot"))
    }
}

/// A device's place in the scheduler: why it is stopped, and what MAME
/// will have that be at the next timeslice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Suspend {
    now: u32,
    next: u32,
    eat: bool,
    next_eat: bool,
    trigger: i32,
}

/// A scheduling quantum: how long a slice may be, until it expires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Quantum {
    requested: i64,
    actual: i64,
    expire: Attotime,
}

/// The controls as the board's ports read them (active high): IN0, IN1,
/// IN2 and the DIP switches.
#[must_use]
pub fn ports_of(c: Controls) -> [u8; 4] {
    let bit = |on: bool, b: u8| if on { b } else { 0 };
    [
        bit(c.right, 0x01)
            | bit(c.left, 0x02)
            | bit(c.up, 0x04)
            | bit(c.down, 0x08)
            | bit(c.tap, 0x10),
        0,
        bit(c.start, 0x04) | bit(c.coin, 0x80),
        DIPS,
    ]
}

/// The DIP switches as MAME's defaults have them: three lives, a bonus
/// at 7000, one coin a credit, an upright cabinet.
pub const DIPS: u8 = 0x80;

/// Everything on the board but the two CPUs.
#[derive(Clone)]
pub struct Board {
    pub sched: Scheduler<What>,
    suspend: [Suspend; 3],
    /// MAME's execute list: the running devices, then the suspended.
    order: [usize; 3],
    suspend_changes_pending: bool,
    quanta: Vec<Quantum>,
    quantum_minimum: i64,
    pub timing: Timing,

    pub rom: Arc<[u8]>,
    pub sound_rom: Arc<[u8]>,
    pub ram: [u8; 0xc00],
    pub sprite_ram: [u8; 0x400],
    pub video_ram: [u8; 0x400],

    pub dma: I8257,
    dma_latch: u8,
    pub nmi_mask: bool,
    pub flip: bool,
    pub sprite_bank: u8,
    pub palette_bank: u8,
    pub grid_on: bool,
    pub grid_col: u8,
    /// latch8 values: ls175.3d, ls259.6h and the sound CPU's port 2.
    pub latch_3d: u8,
    pub latch_6h: u8,
    pub latch_vp2: u8,
    /// The sound CPU's port 1: the DAC.
    pub dac: u8,

    nmi: IrqLine<What>,
    busrq: IrqLine<What>,
    halt: IrqLine<What>,
    sound_irq: IrqLine<What>,

    t_watchdog: usize,
    t_vblank_begin: usize,
    t_vblank_end: usize,
    t_scanline0: usize,
    t_scanline: usize,
    vblank_start: Attotime,
    vblank_end: Attotime,
    pub frame_number: u64,
    pub watchdog_fired: bool,

    /// IN0, IN1, IN2, DSW0.
    pub ports: [u8; 4],
    pub polled: bool,
    frame_done: bool,
    pub frame_start: Attotime,
    /// Main CPU cycles the DMA controller held the bus this frame, for
    /// the tools that explain a frame's timing.
    pub trace: Option<Vec<Trace>>,
    /// The main CPU's reads and writes, each with the PC of its
    /// instruction, when the log is on.
    pub accesses: Option<Vec<Access>>,
    /// The PCs the trace and the access log keep; `None` keeps all.
    watch: Option<Box<[u64; 1024]>>,
    cur_pc: u16,
    last_pc: u16,
    /// Draws to force: A set at a PC, each once.
    forces: Vec<Force>,
    forced: Vec<Force>,
    /// The sound CPU's status bit of IN2 as the frame began: what
    /// [`Dkong::ports`] reports, since the oracle reads a frame's ports
    /// as it sets them, before the frame runs.
    status_at_start: u8,
    /// What happened inside the frame, when the log is on.
    pub events: Option<Vec<BoardEvent>>,
    /// Each write of the sound command (latch 0) and of the effects'
    /// lines (latch 1, the 6H latch's byte after it), as it lands.
    pub latch_log: Option<Vec<(Attotime, u8, u8)>>,
    /// What reaches the sound circuit, when sound is kept: the time, the
    /// input ([`sound`]'s numbers) and its new value.
    pub sound_log: Option<Vec<(Attotime, u8, u8)>>,
    /// The sound circuit, fed and run while the speakers' samples are
    /// kept ([`Dkong::set_audio`]).
    pub circuit: sound::Sound,
    /// Whether the circuit runs.
    audio: bool,

    /// The graphics ROMs decoded and the palette the PROMs give.
    pub gfx: Arc<video::Gfx>,
    /// The screen's picture and its partial-update books.
    pub screen: video::Screen,
}

impl Board {
    fn now(&self) -> Attotime {
        self.sched.time()
    }

    /// screen_device::update_partial: the lines not drawn yet, up to
    /// `scanline`, from the memory and the latches as they are now.
    fn update_partial(&mut self, scanline: i32) {
        let now = self.sched.time();
        let src = video::Source {
            video_ram: &self.video_ram,
            sprite_ram: &self.sprite_ram,
            flip: self.flip,
            sprite_bank: self.sprite_bank,
            palette_bank: self.palette_bank,
        };
        self.screen
            .update_partial(scanline, now, self.timing, &self.gfx, src);
    }

    /// video_manager::frame_update, as far as the picture goes.
    fn frame_update(&mut self) {
        let now = self.sched.time();
        let src = video::Source {
            video_ram: &self.video_ram,
            sprite_ram: &self.sprite_ram,
            flip: self.flip,
            sprite_bank: self.sprite_bank,
            palette_bank: self.palette_bank,
        };
        self.screen.frame_update(now, self.timing, &self.gfx, src);
    }

    /// screen_device::time_until_pos, for the start of a line.
    fn time_until_pos(&self, vpos: i64) -> Attotime {
        let vpos = (vpos + VTOTAL - VBSTART) % VTOTAL;
        let mut target = vpos * SCANTIME;
        let cur = (self.now() - self.vblank_start).as_attoseconds();
        if target <= cur + PIXELTIME / 2 {
            target += FRAME_PERIOD;
        }
        while target <= cur {
            target += FRAME_PERIOD;
        }
        Attotime::new(0, target - cur)
    }

    fn time_until_vblank_end(&self) -> Attotime {
        let now = self.now();
        let mut target = self.vblank_end;
        if now >= self.vblank_end {
            target += Attotime::new(0, FRAME_PERIOD);
        }
        target - now
    }

    // --- device_execute_interface -------------------------------------

    /// abort_timeslice, for `cpu`: nothing unless it is the one running.
    /// 0.264 takes the count to zero whatever its sign.
    fn abort_timeslice(&mut self, cpu: usize) {
        if self.sched.executing != Some(cpu) {
            return;
        }
        let delta = self.sched.icount;
        // 0.276 leaves a count that has already run out alone.
        if !self.timing.halts() && delta <= 0 {
            return;
        }
        let e = &mut self.sched.execs[cpu];
        e.cycles_stolen += delta;
        e.cycles_running -= delta;
        self.sched.icount = 0;
    }

    /// device_scheduler::abort_timeslice: whichever device is running.
    fn abort_running(&mut self) {
        if let Some(cpu) = self.sched.executing {
            self.abort_timeslice(cpu);
        }
    }

    fn suspend(&mut self, cpu: usize, reason: u32, eat: bool) {
        self.suspend[cpu].next |= reason;
        self.suspend[cpu].next_eat = eat;
        self.suspend_changes_pending = true;
        self.abort_timeslice(cpu);
    }

    fn resume(&mut self, cpu: usize, reason: u32) {
        self.suspend[cpu].next &= !reason;
        self.suspend_changes_pending = true;
        self.abort_timeslice(cpu);
    }

    fn suspend_until_trigger(&mut self, cpu: usize, id: i32, eat: bool) {
        self.suspend(cpu, SUSPEND_TRIGGER, eat);
        self.suspend[cpu].trigger = id;
    }

    fn trigger(&mut self, cpu: usize, id: i32) {
        self.abort_timeslice(cpu);
        if self.suspend[cpu].next & SUSPEND_TRIGGER != 0 && self.suspend[cpu].trigger == id {
            self.resume(cpu, SUSPEND_TRIGGER);
            self.suspend[cpu].trigger = 0;
        }
    }

    /// device_scheduler::eat_all_cycles: the running device loses the rest
    /// of its slice, charged as if it had run it.
    fn eat_all_cycles(&mut self) {
        if self.sched.executing.is_some() {
            let eat = 1_000_000_000;
            self.sched.icount = if eat > self.sched.icount {
                0
            } else {
                self.sched.icount - eat
            };
        }
    }

    /// device_scheduler::apply_suspend_changes and rebuild_execute_list.
    fn apply_suspend_changes(&mut self) {
        let mut changed = 0;
        for s in &mut self.suspend {
            changed |= s.now ^ s.next;
            s.now = s.next;
            s.eat = s.next_eat;
        }
        if changed != 0 {
            self.rebuild_execute_list();
        }
        self.suspend_changes_pending = false;
    }

    fn rebuild_execute_list(&mut self) {
        let mut order = [0; 3];
        let mut n = 0;
        for pass in [true, false] {
            for cpu in [MAIN, DMA, SND] {
                if (self.suspend[cpu].now == 0) == pass {
                    order[n] = cpu;
                    n += 1;
                }
            }
        }
        self.order = order;
    }

    /// device_scheduler::add_quantum.
    fn add_quantum(&mut self, requested: i64, duration: Attotime) {
        let cur = self.now();
        let expire = cur + duration;
        self.quanta.retain(|q| cur < q.expire);
        let after = self.quanta.iter().rposition(|q| q.requested <= requested);
        match after {
            Some(i) if self.quanta[i].requested == requested => {
                self.quanta[i].expire = self.quanta[i].expire.max(expire);
            }
            _ => self.quanta.insert(
                after.map_or(0, |i| i + 1),
                Quantum {
                    requested,
                    actual: requested.max(self.quantum_minimum),
                    expire,
                },
            ),
        }
    }

    // --- the 8257 -------------------------------------------------------

    /// dkong_state::busreq_w (0.264): the bus request goes to the Z80's
    /// BUSRQ line, which that Z80 ignores, and to its HALT line; and the
    /// controller is told at once that it has the bus.
    ///
    /// In 0.276 the request goes to the BUSRQ line alone, and the Z80
    /// answers through [`Board::hlda_w`] when it gives the bus up.
    fn busreq_w(&mut self, state: bool) {
        self.busrq.set(&mut self.sched, state);
        if self.timing.halts() {
            self.halt.set(&mut self.sched, state);
            self.hlda_w(state);
        }
    }

    /// i8257_device::hlda_w: the bus is the controller's, or no longer.
    fn hlda_w(&mut self, state: bool) {
        self.dma.hack = state;
        self.trigger(DMA, 1);
    }

    fn dma_set_hreq(&mut self, state: bool) {
        if self.dma.hreq != i8::from(state) {
            self.busreq_w(state);
            self.dma.hreq = i8::from(state);
            self.abort_timeslice(DMA);
        }
    }

    fn dma_read(&mut self) {
        let offset = self.dma.cur().address;
        match self.dma.mode() {
            i8257::VERIFY | i8257::WRITE => {
                // in_ior_cb: only channel 1 has one (p8257_ctl_r).
                self.dma.temp = if self.dma.current_channel == 1 {
                    self.dma_latch
                } else {
                    0
                };
            }
            i8257::READ => self.dma.temp = self.main_read(offset),
            _ => {}
        }
    }

    fn dma_write(&mut self) {
        let offset = self.dma.cur().address;
        match self.dma.mode() {
            i8257::VERIFY => {
                let _ = self.main_read(offset);
            }
            i8257::WRITE => {
                let v = self.dma.temp;
                self.main_write(offset, v);
            }
            // out_iow_cb: only channel 0 has one (p8257_ctl_w).
            i8257::READ if self.dma.current_channel == 0 => {
                self.dma_latch = self.dma.temp;
            }
            _ => {}
        }
    }

    /// i8257_device::execute_run, with the scheduler's count as its own.
    fn dma_run(&mut self) {
        loop {
            match self.dma.state {
                i8257::SI => {
                    self.dma.tc = false;
                    if self.dma.next_channel() {
                        self.dma.state = i8257::S0;
                    } else {
                        self.sched.icount = 0;
                        self.suspend_until_trigger(DMA, 1, true);
                    }
                }
                i8257::S0 => {
                    self.dma_set_hreq(true);
                    if self.dma.hack {
                        self.dma.state = i8257::S1;
                    } else {
                        self.sched.icount = 0;
                        self.suspend_until_trigger(DMA, 1, true);
                    }
                }
                i8257::S1 => {
                    self.dma.tc = false;
                    self.dma.state = i8257::S2;
                }
                i8257::S2 => self.dma.state = i8257::S3,
                i8257::S3 => {
                    self.dma_read();
                    if self.dma.extended_write() {
                        self.dma_write();
                    }
                    if self.dma.ready {
                        self.dma.state = i8257::S4;
                        if self.dma.cur().count == 0 && self.dma.mode() != i8257::READ {
                            self.dma.tc = true;
                        }
                    } else {
                        self.dma.state = i8257::SW;
                    }
                }
                i8257::SW => {
                    if self.dma.ready {
                        self.dma.state = i8257::S4;
                        if self.dma.cur().count == 0 && self.dma.mode() != i8257::READ {
                            self.dma.tc = true;
                        }
                    }
                }
                _ => {
                    if !self.dma.extended_write() {
                        self.dma_write();
                    }
                    if self.dma.cur().count == 0 && self.dma.mode() == i8257::READ {
                        self.dma.tc = true;
                    }
                    self.dma.advance();
                    if self.dma.hack && self.dma.next_channel() {
                        self.dma.state = i8257::S1;
                    } else {
                        self.dma_set_hreq(false);
                        self.dma.current_channel = -1;
                        self.dma.state = i8257::SI;
                    }
                }
            }
            self.sched.icount -= 1;
            if self.sched.icount <= 0 {
                break;
            }
        }
    }

    // --- the main CPU's memory -----------------------------------------

    fn main_read(&mut self, addr: u16) -> u8 {
        let a = usize::from(addr);
        match addr {
            0x0000..=0x4fff => self.rom[a],
            0x6000..=0x6bff => self.ram[a - 0x6000],
            0x7000..=0x73ff => self.sprite_ram[a - 0x7000],
            0x7400..=0x77ff => self.video_ram[a - 0x7400],
            0x7800..=0x780f => self.dma.read((addr & 0xf) as u8),
            0x7c00 => {
                self.polled = true;
                self.event(Happened::PortRead, addr, self.ports[0]);
                self.ports[0]
            }
            0x7c80 => {
                self.event(Happened::PortRead, addr, self.ports[1]);
                self.ports[1]
            }
            0x7d00 => {
                // dkong_in2_r: the watchdog, then the port, with the sound
                // CPU's status (its port 2 bit 4, inverted) on bit 6.
                self.sched
                    .adjust(self.t_watchdog, Attotime::new(3, 0), 0, Attotime::NEVER);
                let v = self.ports[2] | if self.latch_vp2 & 0x10 == 0 { 0x40 } else { 0 };
                self.event(Happened::Watchdog, addr, 0);
                self.event(Happened::PortRead, addr, v);
                v
            }
            0x7d80 => {
                self.event(Happened::PortRead, addr, self.ports[3]);
                self.ports[3]
            }
            _ => 0,
        }
    }

    /// A read with no side effect, for the tools.
    fn peek(&self, addr: u16) -> u8 {
        let a = usize::from(addr);
        match addr {
            0x0000..=0x4fff => self.rom[a],
            0x6000..=0x6bff => self.ram[a - 0x6000],
            0x7000..=0x73ff => self.sprite_ram[a - 0x7000],
            0x7400..=0x77ff => self.video_ram[a - 0x7400],
            _ => 0,
        }
    }

    fn main_write(&mut self, addr: u16, v: u8) {
        let a = usize::from(addr);
        match addr {
            0x6000..=0x6bff => self.ram[a - 0x6000] = v,
            0x7000..=0x73ff => self.sprite_ram[a - 0x7000] = v,
            0x7400..=0x77ff => self.video_ram[a - 0x7400] = v,
            0x7800..=0x780f => {
                if self.dma.write((addr & 0xf) as u8, v) {
                    self.eat_all_cycles();
                    self.trigger(DMA, 1);
                }
            }
            // latch8_device::write: through a timer, so the sound CPU
            // catches up first.
            0x7c00 => self.sched.synchronize(What::Latch3d, 0xff00 | i32::from(v)),
            0x7c80 => self.grid_col = (v & 7) ^ 7,
            0x7d00..=0x7d07 => {
                let bit = i32::from(addr & 7);
                self.sched
                    .synchronize(What::Latch6h, ((1 << bit) << 8) | (i32::from(v & 1) << bit));
            }
            0x7d80 => self.sound_irq.set(&mut self.sched, v != 0),
            0x7d81 => self.grid_on = v & 1 != 0,
            0x7d82 => self.flip = v & 1 != 0,
            0x7d83 => self.sprite_bank = v & 1,
            0x7d84 => {
                self.nmi_mask = v & 1 != 0;
                if !self.nmi_mask {
                    self.nmi.set(&mut self.sched, false);
                }
            }
            0x7d85 => {
                // p8257_drq_w: both channels' requests, then the slice is
                // cut short and a finer quantum asked for 100 µs.
                for ch in 0..2 {
                    if v & 1 != 0 {
                        self.dma.request |= 1 << ch;
                    } else {
                        self.dma.request &= !(1 << ch);
                    }
                    self.trigger(DMA, 1);
                }
                self.abort_running();
                self.add_quantum(0, Attotime::new(0, 100_000_000_000_000));
            }
            0x7d86 | 0x7d87 => {
                let bit = 1 << (addr & 1);
                if v & 1 != 0 {
                    self.palette_bank |= bit;
                } else {
                    self.palette_bank &= !bit;
                }
            }
            _ => {}
        }
    }

    // --- the sound CPU's side ------------------------------------------

    /// latch8_device::read of the sound CPU's port 2: bit 5 comes from
    /// the 6H latch's bit 3, and is inverted.
    fn vp2_read(&self) -> u8 {
        let v = (self.latch_vp2 & !0x20) | ((self.latch_6h >> 3) & 1) << 5;
        v ^ 0x20
    }

    /// dkong_tune_r: the sound command, or a byte of the tune ROM's page.
    fn tune_r(&self, offset: u8) -> u8 {
        let page = self.vp2_read() & 0x47;
        if page & 0x40 != 0 {
            (self.latch_3d & 0x0f) ^ 0x0f
        } else {
            self.sound_rom[0x1000 + usize::from(page & 7) * 256 + usize::from(offset)]
        }
    }
}

impl Board {
    /// Logs an event at the scheduler's time, when the log is on.
    fn event(&mut self, what: Happened, addr: u16, value: u8) {
        if self.events.is_none() {
            return;
        }
        let (line, dot) = crate::events::position_in(
            self.frame_start,
            self.sched.time(),
            SCANTIME,
            VTOTAL as u16 + 1,
            HTOTAL as u16,
        );
        if let Some(log) = &mut self.events {
            log.push(BoardEvent {
                what,
                line,
                dot,
                addr,
                value,
            });
        }
    }

    /// A write reaches the sound circuit: to the circuit while it runs,
    /// and to the log when that is on.
    fn sound_write(&mut self, at: Attotime, input: u8, value: u8) {
        if self.audio {
            self.circuit.write(at, input, value);
        }
        if let Some(log) = &mut self.sound_log {
            log.push((at, input, value));
        }
    }

    /// A byte lands in one of the three latches (latch8_device::update):
    /// the logs, and the sound circuit's inputs that hang on its bits.
    fn latch_landed(&mut self, what: What, old: u8, new: u8, param: i32) {
        let now = self.sched.time();
        match what {
            What::Latch3d => {
                self.event(Happened::SoundLatch, 0x7c00, new);
                if let Some(log) = &mut self.latch_log {
                    log.push((now, 0, new));
                }
            }
            What::Latch6h => {
                let bit = (param >> 8).trailing_zeros() as u16;
                self.event(Happened::SoundLatch, 0x7d00 + bit, (new >> bit) & 1);
                if let Some(log) = &mut self.latch_log {
                    log.push((now, 1, new));
                }
                for (bit, input) in [(0, sound::SOUND0), (1, sound::SOUND1), (2, sound::SOUND2)] {
                    if (old ^ new) & (1 << bit) != 0 {
                        self.sound_write(now, input, (new >> bit) & 1);
                    }
                }
            }
            _ => {
                if (old ^ new) & 0x80 != 0 {
                    self.sound_write(now, sound::DISCHARGE, new >> 7);
                }
            }
        }
    }

    /// Whether the trace and the access log keep the instruction at `pc`.
    fn kept(&self, pc: u16) -> bool {
        self.watch
            .as_ref()
            .is_none_or(|w| w[usize::from(pc >> 6)] & (1 << (pc & 63)) != 0)
    }

    /// Logs an access by the main CPU's running instruction, when the log
    /// is on. The DMA controller's copies aren't the CPU's and aren't
    /// logged.
    fn access(&mut self, addr: u16, value: u8, kind: AccessKind) {
        if self.accesses.is_none() || !self.kept(self.cur_pc) {
            return;
        }
        let time = self.sched.time();
        let pc = self.cur_pc;
        if let Some(log) = &mut self.accesses {
            log.push(Access {
                cpu: 0,
                pc,
                addr,
                value,
                kind,
                time,
            });
        }
    }
}

struct MainBus<'a>(&'a mut Board);

impl Z80Bus for MainBus<'_> {
    fn read(&mut self, addr: u16, icount: &mut i32) -> u8 {
        self.0.sched.icount = *icount;
        let v = self.0.main_read(addr);
        self.0.access(addr, v, AccessKind::Read);
        *icount = self.0.sched.icount;
        v
    }
    fn write(&mut self, addr: u16, value: u8, icount: &mut i32) {
        self.0.sched.icount = *icount;
        self.0.access(addr, value, AccessKind::Write);
        self.0.main_write(addr, value);
        *icount = self.0.sched.icount;
    }
    fn fetch(&mut self, addr: u16) -> u8 {
        self.0.peek(addr)
    }
    fn io_read(&mut self, _port: u16, _icount: &mut i32) -> u8 {
        0
    }
    fn io_write(&mut self, _port: u16, _value: u8, _icount: &mut i32) {}
    fn irq_ack(&mut self, _icount: &mut i32) -> i32 {
        0xff
    }
    fn reti(&mut self, _icount: &mut i32) {}
    fn busack(&mut self, state: bool, icount: &mut i32) {
        self.0.sched.icount = *icount;
        self.0.hlda_w(state);
        *icount = self.0.sched.icount;
    }
    fn instruction(&mut self, cpu: &mut Z80) {
        let b = &mut *self.0;
        if let Some(k) = b.forces.iter().position(|f| f.pc == cpu.pc) {
            let f = b.forces.remove(k);
            cpu.af = (cpu.af & 0x00ff) | (u16::from(f.value) << 8);
            b.forced.push(f);
        }
        if b.trace.is_none() && b.accesses.is_none() {
            return;
        }
        b.cur_pc = cpu.pc;
        if b.trace.is_some() && b.kept(cpu.pc) {
            let x = &b.sched.execs[MAIN];
            let pc = cpu.pc;
            let e = Trace {
                cpu: 0,
                time: x.local_time(cpu.icount),
                pc,
                af: cpu.af,
                bc: cpu.bc,
                de: cpu.de,
                hl: cpu.hl,
                ix: cpu.ix,
                iy: cpu.iy,
                sp: cpu.sp,
                r: cpu.r,
                r2: cpu.r2,
                i: cpu.i,
                bytes: [
                    b.peek(pc),
                    b.peek(pc.wrapping_add(1)),
                    b.peek(pc.wrapping_add(2)),
                    b.peek(pc.wrapping_add(3)),
                ],
                cycles: x.totalcycles + (x.cycles_running - cpu.icount).max(0) as u64,
                prev_pc: b.last_pc,
                interrupt: None,
            };
            if let Some(t) = &mut b.trace {
                t.push(e);
            }
        }
        b.last_pc = cpu.pc;
    }
}

struct SoundBus<'a>(&'a mut Board);

impl Mcs48Bus for SoundBus<'_> {
    fn rom(&mut self, addr: u16) -> u8 {
        self.0.sound_rom[usize::from(addr & 0xfff)]
    }
    fn io_read(&mut self, addr: u8, _icount: &mut i32) -> u8 {
        self.0.tune_r(addr)
    }
    fn io_write(&mut self, _addr: u8, _data: u8, _icount: &mut i32) {}
    fn bus_read(&mut self, _icount: &mut i32) -> u8 {
        self.0.tune_r(0)
    }
    fn bus_write(&mut self, _data: u8, _icount: &mut i32) {}
    fn p1_read(&mut self, _icount: &mut i32) -> u8 {
        0xff
    }
    fn p1_write(&mut self, data: u8, icount: &mut i32) {
        self.0.dac = data;
        let at = self.0.sched.execs[SND].local_time(*icount);
        self.0.sound_write(at, sound::DAC, data);
    }
    fn p2_read(&mut self, _icount: &mut i32) -> u8 {
        self.0.vp2_read()
    }
    fn p2_write(&mut self, data: u8, icount: &mut i32) {
        self.0.sched.icount = *icount;
        self.0
            .sched
            .synchronize(What::LatchVp2, 0xff00 | i32::from(data));
        *icount = self.0.sched.icount;
    }
    fn t0(&mut self, _icount: &mut i32) -> bool {
        self.0.latch_6h & 0x20 == 0
    }
    fn t1(&mut self, _icount: &mut i32) -> bool {
        self.0.latch_6h & 0x10 == 0
    }
}

/// The snapshot's first bytes: the board and the layout's version.
pub const SNAPSHOT_MAGIC: &[u8] = b"gp-arcade dkong 2";
/// The first layout's, which [`Dkong::restore`] still reads.
pub const SNAPSHOT_MAGIC_1: &[u8] = b"gp-arcade dkong 1";

/// The Donkey Kong machine.
#[derive(Clone)]
pub struct Dkong {
    pub main: Z80,
    pub sound: Mcs48,
    pub board: Board,
    frame: u64,
}

impl Dkong {
    /// The machine as MAME has it when its first timeslice starts: every
    /// device started, then reset.
    pub fn power_on(rom: &Romset) -> Self {
        Self::power_on_as(rom, Timing::default())
    }

    /// [`Dkong::power_on`], keeping time as `timing`'s MAME does.
    pub fn power_on_as(rom: &Romset, timing: Timing) -> Self {
        let execs = vec![
            Exec::new(MAIN_CLOCK),
            Exec::new(MAIN_CLOCK),
            Exec::new(SOUND_CYCLES),
        ];
        // compute_perfect_interleave: the second smallest of the devices'
        // least steps. 0.264's Z80 says two cycles, 0.276's one, and the
        // other two devices one.
        let z80_least = if timing.halts() { 2 } else { 1 };
        let mut least = [
            execs[MAIN].attoseconds_per_cycle * z80_least,
            execs[DMA].attoseconds_per_cycle,
            execs[SND].attoseconds_per_cycle,
        ];
        least.sort_unstable();
        let quantum_minimum = least[1];
        let sixtieth = Attotime::from_hz(60);
        let mut sched = Scheduler::new(execs, sixtieth);
        // The sound manager starts before the devices.
        let t_sound = sched.alloc(What::SoundUpdate);
        let fifty = Attotime::from_hz(50);
        sched.adjust(t_sound, fifty, 0, fifty);
        let t_vblank_begin = sched.alloc(What::VblankBegin);
        let t_vblank_end = sched.alloc(What::VblankEnd);
        let t_scanline0 = sched.alloc(What::Scanline0);
        let t_watchdog = sched.alloc(What::Watchdog);
        let t_scanline = sched.alloc(What::Scanline);
        let stopped = Suspend {
            now: SUSPEND_RESET,
            next: SUSPEND_RESET,
            eat: false,
            next_eat: false,
            trigger: 0,
        };
        let mut board = Board {
            sched,
            suspend: [stopped; 3],
            order: [MAIN, DMA, SND],
            suspend_changes_pending: false,
            quanta: vec![Quantum {
                requested: sixtieth.attoseconds,
                actual: sixtieth.attoseconds.max(quantum_minimum),
                expire: Attotime::NEVER,
            }],
            quantum_minimum,
            timing,
            rom: rom.maincpu.clone().into(),
            sound_rom: rom.soundcpu.clone().into(),
            ram: [0; 0xc00],
            sprite_ram: [0; 0x400],
            video_ram: [0; 0x400],
            dma: I8257::new(true),
            dma_latch: 0,
            nmi_mask: false,
            flip: false,
            sprite_bank: 0,
            palette_bank: 0,
            grid_on: false,
            grid_col: 0,
            latch_3d: 0,
            latch_6h: 0,
            latch_vp2: 0,
            dac: 0,
            nmi: IrqLine::new(What::Nmi, 0xff),
            busrq: IrqLine::new(What::Busrq, 0xff),
            halt: IrqLine::new(What::Halt, 0xff),
            sound_irq: IrqLine::new(What::SoundIrq, 0xff),
            t_watchdog,
            t_vblank_begin,
            t_vblank_end,
            t_scanline0,
            t_scanline,
            vblank_start: Attotime::ZERO,
            vblank_end: Attotime::ZERO,
            frame_number: 0,
            watchdog_fired: false,
            ports: ports_of(Controls::default()),
            polled: false,
            frame_done: false,
            frame_start: Attotime::ZERO,
            trace: None,
            accesses: None,
            watch: None,
            cur_pc: 0,
            last_pc: 0,
            forces: Vec::new(),
            forced: Vec::new(),
            status_at_start: 0x40,
            events: None,
            latch_log: None,
            sound_log: None,
            circuit: {
                let mut c = sound::Sound::new();
                c.set_keep(false);
                c
            },
            audio: false,
            gfx: Arc::new(video::Gfx::decode(&rom.gfx1, &rom.gfx2, &rom.proms)),
            screen: video::Screen::new(),
        };
        // The screen's configure(): VBLANK starts a frame from now, and
        // the line-0 tick is set for its first line 0.
        let until = board.time_until_pos(VBSTART);
        board
            .sched
            .adjust(t_vblank_begin, until, 0, Attotime::NEVER);
        let until = board.time_until_pos(0);
        board.sched.adjust(t_scanline0, until, 0, Attotime::NEVER);
        // VIDEO_START: the driver's line timer, started last.
        board.sched.adjust(t_scanline, until, 0, Attotime::NEVER);
        let mut m = Self {
            main: Z80::new(),
            sound: Mcs48::with_core(if timing == Timing::Mame221 {
                mcs48::Core::Mame221
            } else {
                mcs48::Core::Mame264
            }),
            board,
            frame: 0,
        };
        m.reset_devices();
        m
    }

    /// running_machine::soft_reset: every device's reset, in device order.
    fn reset_devices(&mut self) {
        let b = &mut self.board;
        // sound_manager::reset resets the circuit.
        if b.audio {
            let now = b.sched.time();
            b.circuit.reset(now);
        }
        // maincpu
        b.sched.execs[MAIN].totalcycles = 0;
        b.resume(MAIN, !0);
        self.main.reset();
        // dma8257
        b.sched.execs[DMA].totalcycles = 0;
        b.resume(DMA, !0);
        b.dma.reset();
        b.dma_set_hreq(false);
        // The watchdog starts off: it counts from the first read of IN2.
        // The latches.
        b.latch_3d = 0;
        b.latch_6h = 0;
        b.latch_vp2 = 0;
        // soundcpu
        b.sched.execs[SND].totalcycles = 0;
        b.resume(SND, !0);
        self.sound.reset(&mut SoundBus(b));
    }

    /// How many frames it has run.
    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn time(&self) -> Attotime {
        self.board.sched.basetime
    }

    /// Runs to the next VBLANK, with `controls` held for the frame.
    pub fn step(&mut self, controls: Controls) {
        self.step_ports(ports_of(controls));
    }

    /// [`Dkong::step`] with the ports' own bytes: IN0, IN1, IN2, DSW0.
    pub fn step_ports(&mut self, ports: [u8; 4]) {
        self.board.ports = ports;
        self.board.status_at_start = if self.board.latch_vp2 & 0x10 == 0 {
            0x40
        } else {
            0
        };
        self.board.polled = false;
        self.board.forced.clear();
        self.board.frame_start = self.board.sched.basetime;
        loop {
            while let Some((handle, what, param, enabled)) = self.board.sched.pop_due() {
                if enabled {
                    self.fire(what, param);
                }
                self.board.sched.finish_due(handle);
                if self.board.frame_done {
                    self.board.frame_done = false;
                    self.frame += 1;
                    return;
                }
            }
            self.timeslice();
        }
    }

    /// device_scheduler::timeslice, up to its execute_timers.
    fn timeslice(&mut self) {
        while self.board.sched.basetime >= self.board.quanta[0].expire {
            self.board.quanta.remove(0);
        }
        while self.board.sched.basetime < self.board.sched.next_expire() {
            let base = self.board.sched.basetime;
            let mut target = base + Attotime::new(0, self.board.quanta[0].actual);
            let next = self.board.sched.next_expire();
            if next < target {
                target = next;
            }
            if self.board.suspend_changes_pending {
                self.board.apply_suspend_changes();
            }
            for cpu in self.board.order {
                let s = self.board.suspend[cpu];
                if s.now != 0 && !s.eat {
                    continue;
                }
                let Some(cycles) = self.board.sched.cycles_to_run(cpu, target) else {
                    continue;
                };
                {
                    let e = &mut self.board.sched.execs[cpu];
                    e.cycles_running = cycles;
                    e.cycles_stolen = 0;
                }
                let left = if s.now != 0 {
                    // Halted: charged the slice without running it.
                    0
                } else {
                    self.board.sched.executing = Some(cpu);
                    let left = match cpu {
                        MAIN => {
                            self.main.icount = cycles;
                            if self.board.timing.halts() {
                                self.main.execute_run_whole(&mut MainBus(&mut self.board));
                            } else {
                                self.main.execute_run(&mut MainBus(&mut self.board));
                            }
                            self.main.icount
                        }
                        DMA => {
                            self.board.sched.icount = cycles;
                            self.board.dma_run();
                            self.board.sched.icount
                        }
                        _ => {
                            self.sound.icount = cycles;
                            self.sound.execute_run(&mut SoundBus(&mut self.board));
                            self.sound.icount
                        }
                    };
                    self.board.sched.executing = None;
                    left
                };
                let local = self.board.sched.account(cpu, cycles, left);
                if local < target {
                    target = local.max(base);
                }
            }
            self.board.sched.basetime = target;
        }
    }

    fn fire(&mut self, what: What, param: i32) {
        let b = &mut self.board;
        match what {
            // sound_manager::update: 20 ms of the speaker's samples.
            What::SoundUpdate => {
                if b.audio {
                    let now = b.sched.time();
                    b.circuit.update(now);
                }
            }
            What::Watchdog => {
                // watchdog_fired: schedule_soft_reset, a timer for now.
                b.watchdog_fired = true;
                b.sched.timer_set(Attotime::ZERO, What::SoftReset, 0);
            }
            What::VblankBegin => {
                let now = b.now();
                b.vblank_start = now;
                b.vblank_end = now + Attotime::new(0, VBLANK_PERIOD);
                // frame_update: what is left of the picture, then shown.
                b.frame_update();
                // vblank_irq.
                if b.nmi_mask {
                    b.nmi.set(&mut b.sched, true);
                }
                let until = b.time_until_pos(VBSTART);
                b.sched.adjust(b.t_vblank_begin, until, 0, Attotime::NEVER);
                let until = b.time_until_vblank_end();
                b.sched.adjust(b.t_vblank_end, until, 0, Attotime::NEVER);
                b.frame_done = true;
            }
            What::VblankEnd => b.frame_number += 1,
            What::Scanline0 => {
                // first_scanline_tick: reset_partial_updates.
                let now = b.now();
                b.screen.reset_partial_updates(now);
                let until = b.time_until_pos(0);
                b.sched.adjust(b.t_scanline0, until, 0, Attotime::NEVER);
            }
            What::Scanline => {
                // scanline_callback: update_partial(vpos()), and this is
                // the line the timer was set for.
                b.update_partial(param);
                let line = (i64::from(param) + 1) % VTOTAL;
                let until = b.time_until_pos(line);
                b.sched
                    .adjust(b.t_scanline, until, line as i32, Attotime::NEVER);
            }
            What::Nmi => {
                for state in b.nmi.take() {
                    if state && self.main.nmi_state == 0 {
                        self.main.nmi_pending = true;
                        b.event(Happened::Irq, 0x0066, 0);
                    }
                    self.main.nmi_state = u8::from(state);
                }
            }
            What::Busrq => {
                // 0.264's Z80 keeps the line's state and never looks at
                // it; 0.276's gives the bus up at its next instruction.
                for state in b.busrq.take() {
                    if !b.timing.halts() {
                        self.main.busrq_state = i32::from(state);
                    }
                }
            }
            What::Halt => {
                for state in b.halt.take() {
                    if state {
                        b.suspend(MAIN, SUSPEND_HALT, true);
                    } else {
                        b.resume(MAIN, SUSPEND_HALT);
                    }
                }
            }
            What::SoundIrq => {
                for state in b.sound_irq.take() {
                    self.sound.set_irq(state);
                    if state {
                        b.event(Happened::SoundIrq, 0x003, 0);
                    }
                }
            }
            What::Latch3d => {
                let old = b.latch_3d;
                b.latch_3d = latch(old, param);
                b.latch_landed(what, old, b.latch_3d, param);
            }
            What::Latch6h => {
                let old = b.latch_6h;
                b.latch_6h = latch(old, param);
                b.latch_landed(what, old, b.latch_6h, param);
            }
            What::LatchVp2 => {
                let old = b.latch_vp2;
                b.latch_vp2 = latch(old, param);
                b.latch_landed(what, old, b.latch_vp2, param);
            }
            What::SoftReset => self.reset_devices(),
        }
    }

    /// The bytes a capture keeps of a frame: work RAM, sprite RAM and
    /// video RAM.
    pub fn ram_record(&self) -> Vec<u8> {
        let b = &self.board;
        let mut out = Vec::with_capacity(RAM_RECORD);
        out.extend_from_slice(&b.ram);
        out.extend_from_slice(&b.sprite_ram);
        out.extend_from_slice(&b.video_ram);
        out
    }

    pub fn peek(&self, addr: u16) -> u8 {
        self.board.peek(addr)
    }

    /// The ports as a capture records them: IN0, IN1, IN2 (with the
    /// sound CPU's status bit as it stood when the frame began) and DSW0.
    pub fn ports(&self) -> [u8; 5] {
        let b = &self.board;
        [
            b.ports[0],
            b.ports[1],
            b.ports[2] | b.status_at_start,
            b.ports[3],
            0,
        ]
    }

    /// The last frame's picture as the cabinet shows it, turned a quarter
    /// (ROT270): 224 wide and 256 high, 0xRRGGBB, rows from the top.
    pub fn picture(&self) -> Vec<u32> {
        self.board.screen.picture(&self.board.gfx)
    }

    /// The oracle's hash of the last frame's picture. Frame 0, before any
    /// picture, is black, as MAME's is.
    pub fn picture_hash(&self) -> u64 {
        crate::video::picture_hash(self.picture())
    }

    /// The graphics ROMs decoded, and the palette.
    pub fn gfx(&self) -> &video::Gfx {
        &self.board.gfx
    }

    /// Draws to force from here on: at each one's PC the main CPU's A is
    /// set to its value, once.
    pub fn force_draws(&mut self, forces: impl IntoIterator<Item = Force>) {
        self.board.forces.extend(forces);
    }

    pub fn forces_waiting(&self) -> &[Force] {
        &self.board.forces
    }

    /// The forces that fired during the last frame.
    pub fn forced(&self) -> &[Force] {
        &self.board.forced
    }

    pub fn set_trace(&mut self, on: bool) {
        self.board.trace = on.then(Vec::new);
    }

    pub fn take_trace(&mut self) -> Vec<Trace> {
        self.board
            .trace
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    pub fn set_watch(&mut self, pcs: Option<&[u16]>) {
        self.board.watch = pcs.map(|pcs| {
            let mut w = Box::new([0u64; 1024]);
            for &pc in pcs {
                w[usize::from(pc >> 6)] |= 1 << (pc & 63);
            }
            w
        });
    }

    /// Keeps the speaker's samples from now on, or stops. The circuit
    /// runs only while they are kept, so they are MAME's sample for sample
    /// when kept from power-on; turned on later, the circuit starts from
    /// rest. A snapshot holds the circuit's state and whether it runs.
    pub fn set_audio(&mut self, on: bool) {
        if on && !self.board.audio {
            self.board.circuit = sound::Sound::new();
            let now = self.board.sched.time();
            if now > Attotime::ZERO {
                self.board.circuit.reset(now);
            }
        }
        self.board.audio = on;
        self.board.circuit.set_keep(on);
        if !on {
            self.board.circuit.take();
        }
    }

    /// The speaker's samples made since the last call, at
    /// [`sound::RATE`], the one channel on both sides: a 20 ms piece at
    /// each of MAME's 50 Hz updates.
    pub fn take_audio(&mut self) -> Vec<[f32; 2]> {
        self.board.circuit.take()
    }

    pub fn set_events(&mut self, on: bool) {
        self.board.events = on.then(Vec::new);
    }

    pub fn take_events(&mut self) -> Vec<BoardEvent> {
        self.board
            .events
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    pub fn set_latch_log(&mut self, on: bool) {
        self.board.latch_log = on.then(Vec::new);
    }

    pub fn take_latch_log(&mut self) -> Vec<(Attotime, u8, u8)> {
        self.board
            .latch_log
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// Which pixels of the last frame's picture a sprite drew, turned as
    /// the picture is.
    pub fn sprite_mask(&self) -> Vec<bool> {
        self.board.screen.sprite_mask()
    }

    pub fn set_accesses(&mut self, on: bool) {
        self.board.accesses = on.then(Vec::new);
    }

    pub fn take_accesses(&mut self) -> Vec<Access> {
        self.board
            .accesses
            .as_mut()
            .map(std::mem::take)
            .unwrap_or_default()
    }

    /// The last frame's picture as pens (256 wide by 224 high, before the
    /// cabinet's turn; empty before the first frame), and their colours.
    pub fn pens(&self) -> (&[u8], &[u32]) {
        (
            self.board.screen.pens().unwrap_or(&[]),
            &self.board.gfx.palette[..],
        )
    }

    /// Writes a byte as the main CPU would, between frames: a test's way
    /// to set a latch the game leaves alone.
    pub fn poke(&mut self, addr: u16, value: u8) {
        self.board.main_write(addr, value);
    }

    /// The whole state, to put back with [`Dkong::restore`].
    pub fn snapshot(&self) -> Vec<u8> {
        let mut w = Writer::default();
        w.bytes(SNAPSHOT_MAGIC);
        w.u64(self.frame);
        w.u8(self.board.timing.code());
        crate::mcr::save_z80(&mut w, &self.main);
        self.sound.save(&mut w);
        let b = &self.board;
        crate::sched::save(&mut w, &b.sched);
        for s in &b.suspend {
            w.u32(s.now);
            w.u32(s.next);
            w.bool(s.eat);
            w.bool(s.next_eat);
            w.i32(s.trigger);
        }
        for &o in &b.order {
            w.u8(o as u8);
        }
        w.bool(b.suspend_changes_pending);
        w.u32(b.quanta.len() as u32);
        for q in &b.quanta {
            w.i64(q.requested);
            w.i64(q.actual);
            w.time(q.expire);
        }
        w.bytes(&b.ram);
        w.bytes(&b.sprite_ram);
        w.bytes(&b.video_ram);
        b.dma.save(&mut w);
        for v in [
            b.dma_latch,
            u8::from(b.nmi_mask),
            u8::from(b.flip),
            b.sprite_bank,
            b.palette_bank,
            u8::from(b.grid_on),
            b.grid_col,
            b.latch_3d,
            b.latch_6h,
            b.latch_vp2,
            b.dac,
            u8::from(b.watchdog_fired),
        ] {
            w.u8(v);
        }
        for l in [&b.nmi, &b.busrq, &b.halt, &b.sound_irq] {
            w.u32(l.queue.len() as u32);
            for &(s, v) in &l.queue {
                w.bool(s);
                w.i32(v);
            }
            w.bool(l.curstate);
        }
        w.time(b.vblank_start);
        w.time(b.vblank_end);
        w.u64(b.frame_number);
        w.bytes(&b.ports);
        b.screen.save(&mut w);
        w.bool(b.audio);
        b.circuit.save(&mut w);
        w.out
    }

    /// Puts back a snapshot of this machine (same ROMs).
    pub fn restore(&mut self, snap: &[u8]) -> Result<(), String> {
        let mut r = Reader::new(snap);
        // Layout 1 is the board before it had a picture, a second sound
        // CPU core and its sound circuit: it is read as it was written,
        // and those parts start as they are at a frame's end with nothing
        // drawn or heard yet.
        let magic = r.bytes()?;
        let first = magic == SNAPSHOT_MAGIC_1;
        if !first && magic != SNAPSHOT_MAGIC {
            return Err(format!(
                "not a gp-arcade Donkey Kong snapshot ({} or {})",
                String::from_utf8_lossy(SNAPSHOT_MAGIC),
                String::from_utf8_lossy(SNAPSHOT_MAGIC_1)
            ));
        }
        let mut next = self.clone();
        next.frame = r.u64()?;
        next.board.timing = match r.u8()? {
            0 => Timing::Mame276,
            1 => Timing::Mame264,
            2 => Timing::Mame221,
            t => return Err(format!("a snapshot of an unknown timing ({t})")),
        };
        crate::mcr::load_z80(&mut r, &mut next.main)?;
        if first {
            // Its timing was 0.276 or 0.264, both with the later core.
            if next.board.timing == Timing::Mame221 {
                return Err("a layout 1 snapshot of an unknown timing (2)".into());
            }
            next.sound.core = mcs48::Core::Mame264;
            next.sound.load_before_core(&mut r)?;
        } else {
            next.sound.load(&mut r)?;
        }
        let b = &mut next.board;
        crate::sched::load(&mut r, &mut b.sched)?;
        for s in &mut b.suspend {
            s.now = r.u32()?;
            s.next = r.u32()?;
            s.eat = r.bool()?;
            s.next_eat = r.bool()?;
            s.trigger = r.i32()?;
        }
        for o in &mut b.order {
            *o = usize::from(r.u8()?).min(2);
        }
        b.suspend_changes_pending = r.bool()?;
        b.quanta.clear();
        for _ in 0..r.u32()? {
            b.quanta.push(Quantum {
                requested: r.i64()?,
                actual: r.i64()?,
                expire: r.time()?,
            });
        }
        if b.quanta.is_empty() {
            return Err("a snapshot with no scheduling quantum".into());
        }
        r.fill(&mut b.ram)?;
        r.fill(&mut b.sprite_ram)?;
        r.fill(&mut b.video_ram)?;
        b.dma.load(&mut r)?;
        b.dma_latch = r.u8()?;
        b.nmi_mask = r.u8()? != 0;
        b.flip = r.u8()? != 0;
        b.sprite_bank = r.u8()?;
        b.palette_bank = r.u8()?;
        b.grid_on = r.u8()? != 0;
        b.grid_col = r.u8()?;
        b.latch_3d = r.u8()?;
        b.latch_6h = r.u8()?;
        b.latch_vp2 = r.u8()?;
        b.dac = r.u8()?;
        b.watchdog_fired = r.u8()? != 0;
        for l in [&mut b.nmi, &mut b.busrq, &mut b.halt, &mut b.sound_irq] {
            l.queue.clear();
            for _ in 0..r.u32()? {
                let s = r.bool()?;
                l.queue.push((s, r.i32()?));
            }
            l.curstate = r.bool()?;
        }
        b.vblank_start = r.time()?;
        b.vblank_end = r.time()?;
        b.frame_number = r.u64()?;
        r.fill(&mut b.ports)?;
        if first {
            // Saved at a frame's end: the frame's lines are behind it.
            b.screen = video::Screen::new();
            b.screen.last_partial_scan = VBSTART as i32;
            b.audio = false;
            b.circuit = sound::Sound::new();
            b.circuit.set_keep(false);
        } else {
            b.screen.load(&mut r)?;
            b.audio = r.bool()?;
            b.circuit.load(&mut r)?;
            b.circuit.set_keep(b.audio);
        }
        b.status_at_start = if b.latch_vp2 & 0x10 == 0 { 0x40 } else { 0 };
        r.done()?;
        *self = next;
        Ok(())
    }

    /// A hash of the whole state (the snapshot's), for determinism checks.
    pub fn state_hash(&self) -> u64 {
        let h = blake3::hash(&self.snapshot());
        u64::from_le_bytes(h.as_bytes()[..8].try_into().expect("8 bytes"))
    }
}

/// latch8_device::update, from a timer's parameter: the mask, then the
/// new bits.
fn latch(value: u8, param: i32) -> u8 {
    let mask = (param >> 8) as u8;
    (value & !mask) | (param as u8 & mask)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up set: a main program that turns the VBLANK interrupt on,
    /// asks the 8257 for a copy of 6900-6a7f to sprite RAM each interrupt
    /// as the board's games do, and counts in 6000 meanwhile. No game's
    /// bytes.
    fn made_up() -> Romset {
        let mut rom = crate::testrom::romset(&[], &[]);
        rom.dkong = true;
        let main: &[u8] = &[
            0x31, 0x00, 0x6c, // ld sp,6c00
            0x3e, 0x01, 0x32, 0x84, 0x7d, // nmi mask on
            0x21, 0x00, 0x60, // ld hl,6000
            0x34, // loop: inc (hl)
            0x3a, 0x00, 0x7d, // ld a,(7d00): the watchdog
            0x18, 0xfa, // jr loop
        ];
        rom.maincpu[..main.len()].copy_from_slice(main);
        let nmi: &[u8] = &[
            0xf5, // push af
            0xaf, 0x32, 0x84, 0x7d, // nmi mask off
            0x3e, 0x53, 0x32, 0x08, 0x78, // mode: channels 0 and 1, TC stop
            0x3e, 0x00, 0x32, 0x00, 0x78, 0x3e, 0x69, 0x32, 0x00, 0x78, // ch0 from 6900
            0x3e, 0x7f, 0x32, 0x01, 0x78, 0x3e, 0x41, 0x32, 0x01, 0x78, // 180 bytes, read
            0x3e, 0x00, 0x32, 0x02, 0x78, 0x3e, 0x70, 0x32, 0x02, 0x78, // ch1 to 7000
            0x3e, 0x7f, 0x32, 0x03, 0x78, 0x3e, 0x81, 0x32, 0x03, 0x78, // 180 bytes, write
            0x3e, 0x01, 0x32, 0x85, 0x7d, // request
            0xaf, 0x32, 0x85, 0x7d, // request off
            0x3c, 0x32, 0x84, 0x7d, // nmi mask on
            0x3a, 0x00, 0x60, 0x32, 0x00, 0x69, // 6900 = the count
            0xf1, 0xed, 0x45, // pop af; retn
        ];
        rom.maincpu[0x66..0x66 + nmi.len()].copy_from_slice(nmi);
        rom
    }

    #[test]
    fn screen_timing_matches_mame_constants() {
        assert_eq!(FRAME_PERIOD, 16_499_999_999_932_416);
        assert_eq!(SCANTIME * VTOTAL, FRAME_PERIOD);
        assert_eq!(VBLANK_PERIOD, SCANTIME * 40);
    }

    #[test]
    fn the_dma_controller_copies_the_sprites_while_the_z80_is_halted() {
        for timing in [Timing::Mame276, Timing::Mame264] {
            copies_the_sprites(timing);
        }
    }

    #[test]
    fn the_two_mames_idle_for_different_times() {
        let count = |timing| {
            let mut t = Dkong::power_on_as(&made_up(), timing);
            for _ in 0..30 {
                t.step(Controls::default());
            }
            (
                t.peek(0x6000),
                t.main.pc,
                t.board.sched.execs[MAIN].totalcycles,
            )
        };
        assert_ne!(count(Timing::Mame276), count(Timing::Mame264));
    }

    fn copies_the_sprites(timing: Timing) {
        let mut t = Dkong::power_on_as(&made_up(), timing);
        for _ in 0..4 {
            t.step(Controls::default());
        }
        let count = t.peek(0x6900);
        assert_ne!(count, 0, "the interrupt ran");
        t.step(Controls::default());
        assert_eq!(
            t.peek(0x7000),
            count,
            "last frame's byte reached sprite RAM"
        );
        // The copy is over and the Z80 has the bus again.
        assert_eq!(t.board.dma.state, i8257::SI);
        assert_eq!(t.board.suspend[MAIN].next, 0);
        assert!(!t.board.watchdog_fired);
    }

    #[test]
    fn a_frame_is_a_vblank_apart() {
        let mut t = Dkong::power_on(&made_up());
        t.step(Controls::default());
        assert_eq!(t.time(), Attotime::new(0, FRAME_PERIOD));
        t.step(Controls::default());
        assert_eq!(t.time(), Attotime::new(0, 2 * FRAME_PERIOD));
        assert_eq!(t.frame(), 2);
    }

    #[test]
    fn a_snapshot_put_back_plays_on_the_same() {
        let mut a = Dkong::power_on(&made_up());
        for _ in 0..5 {
            a.step(Controls::default());
        }
        let snap = a.snapshot();
        let mut b = Dkong::power_on(&made_up());
        b.restore(&snap).unwrap();
        assert_eq!(b.state_hash(), a.state_hash());
        for _ in 0..5 {
            a.step(Controls::default());
            b.step(Controls::default());
        }
        assert_eq!(b.state_hash(), a.state_hash());
        assert_eq!(b.ram_record(), a.ram_record());
        let e = b.restore(b"\x03\0\0\0abc").unwrap_err();
        assert!(e.contains("Donkey Kong snapshot"), "{e}");
    }

    #[test]
    fn the_controls_are_active_high_on_the_ports() {
        let c = Controls {
            coin: true,
            start: true,
            right: true,
            tap: true,
            ..Controls::default()
        };
        assert_eq!(ports_of(c), [0x11, 0, 0x84, DIPS]);
        assert_eq!(ports_of(Controls::default()), [0, 0, 0, DIPS]);
    }

    /// A snapshot says which layout it is. One of the first layout (the
    /// board before its picture, second sound CPU core and sound circuit)
    /// still loads and plays on to the same RAM; one of no known layout,
    /// or cut short, is refused and changes nothing.
    #[test]
    fn a_snapshot_of_the_first_layout_still_loads() {
        let mut t = Dkong::power_on(&made_up());
        for _ in 0..3 {
            t.step(Controls::default());
        }
        let snap = t.snapshot();
        // The same state as layout 1 wrote it: its name, no core byte
        // after the sound CPU, and nothing after the ports.
        let mut w = Writer::default();
        t.sound.save(&mut w);
        let sound = w.out;
        let at = snap
            .windows(sound.len())
            .position(|x| x == sound)
            .expect("the sound CPU's state is in the snapshot");
        let mut w = Writer::default();
        t.board.screen.save(&mut w);
        w.bool(false);
        t.board.circuit.save(&mut w);
        let tail = w.out.len();
        let mut old = Vec::new();
        let mut head = Writer::default();
        head.bytes(SNAPSHOT_MAGIC_1);
        let head = head.out;
        old.extend_from_slice(&head);
        old.extend_from_slice(&snap[head.len()..at + sound.len() - 1]);
        old.extend_from_slice(&snap[at + sound.len()..snap.len() - tail]);

        let mut from_old = Dkong::power_on(&made_up());
        from_old.restore(&old).unwrap();
        assert_eq!(from_old.ram_record(), t.ram_record());
        assert_eq!(from_old.frame(), t.frame());
        for _ in 0..5 {
            t.step(Controls::default());
            from_old.step(Controls::default());
        }
        assert_eq!(from_old.ram_record(), t.ram_record());
        // The picture is drawn again from the next frame on.
        assert_eq!(from_old.picture_hash(), t.picture_hash());

        let before = t.state_hash();
        let mut unknown = snap.clone();
        let name = snap
            .windows(SNAPSHOT_MAGIC.len())
            .position(|x| x == SNAPSHOT_MAGIC)
            .expect("the snapshot names its layout");
        unknown[name + SNAPSHOT_MAGIC.len() - 1] = b'9';
        assert!(t.restore(&unknown).is_err());
        assert!(t.restore(&snap[..snap.len() - 1]).is_err());
        assert!(t.restore(&old[..old.len() - 1]).is_err());
        assert_eq!(t.state_hash(), before);
    }

    #[test]
    fn the_logs_are_off_until_asked_and_change_nothing() {
        let mut plain = Dkong::power_on(&made_up());
        let mut logged = Dkong::power_on(&made_up());
        logged.set_events(true);
        logged.set_latch_log(true);
        logged.set_accesses(true);
        logged.set_trace(true);
        for _ in 0..4 {
            plain.step(Controls::default());
            logged.step(Controls::default());
        }
        assert_eq!(plain.state_hash(), logged.state_hash());
        assert!(plain.take_events().is_empty());
        assert!(!logged.take_trace().is_empty());
        assert_eq!(logged.sprite_mask().len(), WIDTH * HEIGHT);
        for e in logged.take_events() {
            assert!(
                e.line <= VTOTAL as u16 && i64::from(e.dot) < HTOTAL,
                "{e:?}"
            );
        }
    }

    /// Keeping the sound changes nothing else, a snapshot carries the
    /// circuit, and the samples come 960 at each 50 Hz update.
    #[test]
    fn the_sound_runs_only_when_kept_and_a_snapshot_carries_it() {
        let mut quiet = Dkong::power_on(&made_up());
        let mut loud = Dkong::power_on(&made_up());
        loud.set_audio(true);
        let mut heard = 0;
        for _ in 0..6 {
            quiet.step(Controls::default());
            loud.step(Controls::default());
            heard += loud.take_audio().len();
        }
        assert_eq!(quiet.ram_record(), loud.ram_record());
        assert_eq!(quiet.picture_hash(), loud.picture_hash());
        assert!(quiet.take_audio().is_empty());
        // Six frames of 16.5 ms pass four of the 20 ms updates.
        assert_eq!(heard, 4 * 960);
        let snap = loud.snapshot();
        let mut again = Dkong::power_on(&made_up());
        again.restore(&snap).unwrap();
        for _ in 0..6 {
            loud.step(Controls::default());
            again.step(Controls::default());
        }
        assert_eq!(loud.take_audio(), again.take_audio());
        assert_eq!(loud.state_hash(), again.state_hash());
    }
}
