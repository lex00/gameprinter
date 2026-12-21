//! `gp code listing`, `gp code tables`, `gp reach` and `gp coverage` on an
//! arcade romset (port wave 6): the main and sound Z80s' code, read with
//! gp-arcade's disassembler ([`gp_arcade::dasm`]) and what runs of it did
//! ([`gp_arcade::levels`]), a listing and a code map per CPU, by ROM chip.
//!
//! The code map is a recursive descent from each CPU's reset at 0000 (a
//! restart vector or the NMI's at 66 is code only once something reaches
//! it: an `rst`, or a run's interrupt) and from every instruction a run
//! started, every interrupt handler, every entry of a jump table handed to
//! an indexed-jump helper (a routine that jumps to the word at HL plus
//! twice A, found by running it alone: [`jump_helper`]), with HL a
//! constant or a word read from a table of tables ([`table_of_tables`]:
//! each of its words starts a jump table), every routine handed to a
//! list of records a `jp (hl)` runs later (a timer's routine:
//! [`callback_fields`]), and every target
//! a `jp (hl)`, `jp (ix)` or `jp (iy)` went to in a run, which no reading
//! of the code alone otherwise finds. A routine is a call's or restart's
//! target, an interrupt handler, a jump table's entry, or an entry; each
//! instruction belongs to the nearest routine at or below it.
//!
//! The MCR main CPU sees 56 KB of ROM at 0000-DFFF with no banking (the
//! board has no bank switch: mcr.rs maps it whole), so an address is a
//! place in one chip; the sound CPU's 16 KB is at 0000-3FFF.
//!
//! Nothing here goes in the repo: a listing is ROM-derived, so `--write`
//! refuses a git work tree, as for the NES.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use anyhow::{Context as _, Result, bail};
use gp_arcade::dasm::{self, Flow, Insn};
use gp_arcade::levels::{CpuLevels, EdgeKind, Levels, Watcher};
use gp_arcade::romset::{self, Region};
use gp_arcade::{Board, Controls, Romset};
use gp_evidence::input_log::InputFrame;
use serde_json::{Value, json};

use crate::reach::ClipInput;

/// The two CPUs, by the names the output uses.
pub(crate) const CPUS: [&str; 2] = ["main", "sound"];

/// The ROM a CPU runs, and where its ROM ends in its address space.
pub(crate) fn program(set: &Romset, cpu: usize) -> (&[u8], u32) {
    if cpu == 0 {
        (&set.maincpu, 0xe000)
    } else {
        (&set.ssiocpu, 0x4000)
    }
}

/// A CPU's chips: name, first address, end (excluded).
pub(crate) fn chips(set: &Romset, cpu: usize) -> Vec<(&'static str, u32, u32)> {
    let region = if cpu == 0 {
        Region::MainCpu
    } else {
        Region::SsioCpu
    };
    romset::set(set.name)
        .map(|s| {
            s.chips
                .iter()
                .filter(|c| c.region == region)
                .map(|c| (c.name, c.offset as u32, (c.offset + c.size) as u32))
                .collect()
        })
        .unwrap_or_else(|| vec![("program", 0, program(set, cpu).1)])
}

fn chip_of(chips: &[(&'static str, u32, u32)], a: u16) -> &'static str {
    chips
        .iter()
        .find(|c| (c.1..c.2).contains(&u32::from(a)))
        .map_or("-", |c| c.0)
}

/// The instruction at `pc` of a CPU's ROM.
pub(crate) fn insn_at(set: &Romset, cpu: usize, pc: u16) -> Option<Insn> {
    let (rom, end) = program(set, cpu);
    if u32::from(pc) >= end {
        return None;
    }
    let at = usize::from(pc);
    let bytes: Vec<u8> = (0..4)
        .map(|i| rom.get(at + i).copied().unwrap_or(0))
        .collect();
    Some(dasm::decode(&bytes, pc))
}

/// Runs each clip from power-on, watching the frames in `window` (frame
/// numbers counted from 1 within the clip), and merges their levels.
pub(crate) fn run_clips(set: &Romset, clips: &[ClipInput], window: (u64, u64)) -> Result<Levels> {
    let mut levels = Levels::default();
    for l in run_clips_each(set, clips, &|_| window)? {
        merge(&mut levels, l);
    }
    Ok(levels)
}

/// Each clip's levels, in the clips' order: each run from power-on on the
/// free helper threads, watching the frames `window` gives it (numbered
/// from 1 within the clip) and stopping after them.
pub(crate) fn run_clips_each(
    set: &Romset,
    clips: &[ClipInput],
    window: &(dyn Fn(&ClipInput) -> (u64, u64) + Sync),
) -> Result<Vec<Levels>> {
    crate::pool::map(
        clips,
        || (),
        |_, _, clip| run_clip(set, clip, window(clip)).map_err(|e| format!("{e:#}")),
        &mut |_| {},
    )
    .into_iter()
    .map(|r| r.map_err(anyhow::Error::msg))
    .collect()
}

fn run_clip(set: &Romset, clip: &ClipInput, window: (u64, u64)) -> Result<Levels> {
    let mut t = gp_arcade::board::power_on(set);
    let mut w = Watcher::new(false);
    for (i, f) in clip.inputs.iter().enumerate() {
        let frame = i as u64 + 1;
        if frame > window.1 {
            break;
        }
        let c = controls(f).with_context(|| format!("clip {}, frame {}", clip.id, i + 1))?;
        if frame < window.0 {
            t.step(c);
        } else {
            w.step_quiet(&mut *t, c);
        }
    }
    Ok(w.finish())
}

/// Runs one input from power-on, watching every frame.
pub(crate) fn run_input(set: &Romset, inputs: &[InputFrame]) -> Result<Levels> {
    run_input_with(set, inputs, &mut |_, _| {})
}

/// [`run_input`], giving each watched frame's logs and the machine after
/// it to `each` (the RAM roles' trace, the reads by address).
pub(crate) fn run_input_with(
    set: &Romset,
    inputs: &[InputFrame],
    each: &mut dyn FnMut(&gp_arcade::levels::Watched, &dyn Board),
) -> Result<Levels> {
    let mut t = gp_arcade::board::power_on(set);
    let mut w = Watcher::new(false);
    for f in inputs {
        let seen = w.step_quiet(&mut *t, controls(f)?);
        each(&seen, &*t);
    }
    Ok(w.finish())
}

fn controls(f: &InputFrame) -> Result<Controls> {
    let bits = f.buttons_word();
    if bits > 0xff || f.reset {
        bail!(
            "an arcade input frame holds bits 0 to 7 (coin, start, right, left, down, up, tap, tilt) and no reset; this one holds {bits:#x}{}",
            if f.reset { " and a reset" } else { "" }
        );
    }
    Ok(Controls::from_bits(bits))
}

pub(crate) fn merge(into: &mut Levels, from: Levels) {
    for (a, b) in into.cpus.iter_mut().zip(from.cpus) {
        for (k, v) in b.starts {
            let e = a.starts.entry(k).or_default();
            e.first = if e.count == 0 {
                v.first
            } else {
                e.first.min(v.first)
            };
            e.count += v.count;
        }
        a.lengths.extend(b.lengths);
        for (k, v) in b.written {
            let e = a.written.entry(k).or_default();
            e.count += v.count;
        }
        for (k, v) in b.writers {
            let e = a.writers.entry(k).or_default();
            for (pc, n) in v {
                *e.entry(pc).or_default() += n;
            }
        }
        for (k, v) in b.ports {
            a.ports.entry(k).or_default().count += v.count;
        }
        for (k, v) in b.edges {
            let e = a.edges.entry(k).or_default();
            e.first = if e.count == 0 {
                v.first
            } else {
                e.first.min(v.first)
            };
            e.count += v.count;
        }
    }
    into.watched += from.watched;
}

/// The MCR main board's CTC, at ports F0 to F3 (gp_arcade::mcr): a
/// control word to channel 0 (F0) with bit 0 clear is the interrupt vector
/// of its four channels.
const CTC_PORTS: std::ops::RangeInclusive<u8> = 0xf0..=0xf3;

/// The interrupt handlers the code in `insns` sets up, read from the code
/// alone: `im 1` sends every interrupt to 0038; `im 2` reads a handler's
/// address from the table at I times 256 plus the vector, with I from an
/// `ld a,n / ld i,a` and, on the main board, the CTC's vector from an
/// `ld a,n / out (F0),a` with bit 0 clear, so the table's four words (one
/// a channel) are the handlers. A table address no code sets up this way
/// (I or the vector from a register) isn't found.
fn interrupt_handlers(set: &Romset, cpu: usize, insns: &BTreeMap<u16, Insn>) -> Vec<u16> {
    let (rom, end) = program(set, cpu);
    let byte = |a: u16| rom.get(usize::from(a)).copied().unwrap_or(0);
    // The constant an `ld a,n` just before `pc` loads, if one does.
    let a_before = |pc: u16| {
        insns
            .range(..pc)
            .next_back()
            .filter(|(at, i)| at.wrapping_add(u16::from(i.len)) == pc && byte(**at) == 0x3e)
            .map(|(at, _)| byte(at.wrapping_add(1)))
    };
    let mut out = Vec::new();
    let (mut im2, mut i_reg, mut vectors) = (false, Vec::new(), Vec::new());
    // Whether the last control word to channel 0 said a time constant
    // follows (bit 2), which isn't a vector whatever its bit 0.
    let mut constant_next = false;
    for (&pc, i) in insns {
        match (byte(pc), byte(pc.wrapping_add(1))) {
            (0xed, 0x56) => out.push(0x0038),
            (0xed, 0x5e) => im2 = true,
            (0xed, 0x47) => i_reg.extend(a_before(pc)),
            (0xd3, port) if cpu == 0 && CTC_PORTS.contains(&port) && i.len == 2 => {
                if port != 0xf0 {
                    continue;
                }
                let Some(v) = a_before(pc) else {
                    constant_next = false;
                    continue;
                };
                if constant_next {
                    constant_next = false;
                } else if v & 1 == 0 {
                    vectors.push(v & 0xf8);
                } else {
                    constant_next = v & 4 != 0;
                }
            }
            _ => {}
        }
    }
    if im2 {
        for &hi in &i_reg {
            for &v in &vectors {
                for ch in 0..4u16 {
                    let at = (u16::from(hi) << 8) | (u16::from(v) + 2 * ch);
                    let h = u16::from_le_bytes([byte(at), byte(at.wrapping_add(1))]);
                    if u32::from(h) < end {
                        out.push(h);
                    }
                }
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Where the table probe of [`jump_helper`] lives in the probe's memory:
/// its bytes, its stack and the return address a call pushes. The table's
/// bytes are E0, E1, E2 and so on, so a word read from it at offset `o` is
/// (E1 + o) * 256 + E0 + o, an address past the ROM, and from a landing
/// there the offset follows; the return address (the ROM's end) has a low
/// byte of 00, which no word of the table has.
const PROBE_TABLE: u16 = 0xf000;
const PROBE_STACK: u16 = 0xfff0;
const PROBE_BYTES: u16 = 0x20;
/// Instructions a helper may take from its entry to the jump.
const PROBE_STEPS: u32 = 64;

/// The flat machine a probe runs on: the ROM below `end` (writes there
/// do nothing), RAM above it, no interrupts, ports reading FF. Before each
/// instruction it notes where the CPU is; once it has left the ROM, or
/// taken too many steps, the run is over.
struct Probe {
    mem: Vec<u8>,
    end: u16,
    steps: u32,
    left: Option<u16>,
}

impl Probe {
    fn stop(&self, icount: &mut i32) {
        if self.left.is_some() || self.steps > PROBE_STEPS {
            *icount = 0;
        }
    }
}

impl gp_arcade::z80::Z80Bus for Probe {
    fn read(&mut self, addr: u16, icount: &mut i32) -> u8 {
        self.stop(icount);
        self.mem[usize::from(addr)]
    }
    fn write(&mut self, addr: u16, value: u8, icount: &mut i32) {
        self.stop(icount);
        if addr >= self.end {
            self.mem[usize::from(addr)] = value;
        }
    }
    fn fetch(&mut self, addr: u16) -> u8 {
        self.mem[usize::from(addr)]
    }
    fn io_read(&mut self, _port: u16, icount: &mut i32) -> u8 {
        self.stop(icount);
        0xff
    }
    fn io_write(&mut self, _port: u16, _value: u8, icount: &mut i32) {
        self.stop(icount);
    }
    fn irq_ack(&mut self, _icount: &mut i32) -> i32 {
        0xff
    }
    fn reti(&mut self, _icount: &mut i32) {}
    fn instruction(&mut self, cpu: &mut gp_arcade::z80::Z80) {
        if self.left.is_none() && cpu.pc >= self.end {
            self.left = Some(cpu.pc);
        }
        self.steps += 1;
    }
}

/// Whether the code at `at` is an indexed-jump helper, read from what its
/// instructions do: run alone from `at` with HL at a made-up table and A
/// at 0, 1 and 2, it must jump to the word at HL + 2A + c each time, for
/// one small c, within [`PROBE_STEPS`] instructions and without returning.
/// The answer is c: the helper's table starts c bytes past HL. A helper
/// that reads its table from another register, scales A otherwise, or
/// checks A against a bound below 3 isn't found.
fn jump_helper(rom: &[u8], end: u32, at: u16) -> Option<u16> {
    if end > u32::from(PROBE_TABLE) || u32::from(at) >= end {
        return None;
    }
    let end = end as u16;
    let mut base = vec![0u8; 0x1_0000];
    base[..usize::from(end)].copy_from_slice(&rom[..usize::from(end).min(rom.len())]);
    for o in 0..PROBE_BYTES {
        base[usize::from(PROBE_TABLE + o)] = 0xe0 + o as u8;
    }
    let ret = end.to_le_bytes();
    base[usize::from(PROBE_STACK)] = ret[0];
    base[usize::from(PROBE_STACK) + 1] = ret[1];
    let mut c = None;
    for k in 0..3u16 {
        let mut bus = Probe {
            mem: base.clone(),
            end,
            steps: 0,
            left: None,
        };
        let mut cpu = gp_arcade::z80::Z80::new();
        cpu.pc = at;
        cpu.sp = PROBE_STACK;
        cpu.af = k << 8;
        cpu.hl = PROBE_TABLE;
        cpu.icount = 4 * PROBE_STEPS as i32 * 23;
        cpu.execute_run(&mut bus);
        let to = bus.left?;
        let [lo, hi] = to.to_le_bytes();
        if lo < 0xe0 || hi != lo.wrapping_add(1) {
            return None;
        }
        let o = u16::from(lo - 0xe0);
        let ck = o.checked_sub(2 * k)?;
        if c.is_some_and(|c| c != ck) {
            return None;
        }
        c = Some(ck);
    }
    c
}

/// The constant HL holds at `pc`, when the straight run of instructions
/// before it sets it with `ld hl,nn` and nothing after that writes H or L.
fn hl_before(insns: &BTreeMap<u16, Insn>, rom: &[u8], pc: u16) -> Option<u16> {
    let mut at = pc;
    for _ in 0..8 {
        let (&p, i) = insns
            .range(..at)
            .next_back()
            .filter(|(p, i)| p.wrapping_add(u16::from(i.len)) == at)?;
        if !matches!(i.flow, Flow::Next) {
            return None;
        }
        if i.writes & (dasm::reg::HL | dasm::reg::ALT) != 0 {
            let b = |k: u16| rom.get(usize::from(p.wrapping_add(k))).copied();
            return (b(0)? == 0x21)
                .then(|| u16::from_le_bytes([b(1).unwrap_or(0), b(2).unwrap_or(0)]));
        }
        at = p;
    }
    None
}

/// Runs the routine at `at` alone on the probe machine with HL and A
/// set, until it returns: HL as it returns, or None when it doesn't
/// return within [`PROBE_STEPS`] instructions or jumps out of the ROM.
fn hl_after(rom: &[u8], end: u32, at: u16, hl: u16, a: u8) -> Option<u16> {
    if end > u32::from(PROBE_TABLE) || u32::from(at) >= end {
        return None;
    }
    let end = end as u16;
    let mut mem = vec![0u8; 0x1_0000];
    mem[..usize::from(end)].copy_from_slice(&rom[..usize::from(end).min(rom.len())]);
    let ret = end.to_le_bytes();
    mem[usize::from(PROBE_STACK)] = ret[0];
    mem[usize::from(PROBE_STACK) + 1] = ret[1];
    let mut bus = Probe {
        mem,
        end,
        steps: 0,
        left: None,
    };
    let mut cpu = gp_arcade::z80::Z80::new();
    cpu.pc = at;
    cpu.sp = PROBE_STACK;
    cpu.af = u16::from(a) << 8;
    cpu.hl = hl;
    // A count or divisor in B, C, D or E isn't zero, so a loop on one ends.
    cpu.bc = 0x0303;
    cpu.de = 0x0303;
    cpu.icount = 4 * PROBE_STEPS as i32 * 23;
    cpu.execute_run(&mut bus);
    (bus.left == Some(end) && cpu.sp == PROBE_STACK.wrapping_add(2)).then_some(cpu.hl)
}

/// What a call does to HL, by running it alone: leaves it (`Keeps`), adds
/// A to it (`AddsA`, the indexing helpers games have), or something else.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum HlCall {
    Keeps,
    AddsA,
    Other,
}

fn hl_call(rom: &[u8], end: u32, at: u16) -> HlCall {
    let probe = |hl: u16, a: u8| hl_after(rom, end, at, hl, a);
    let base = PROBE_TABLE;
    let runs = [
        (0u8, probe(base, 0)),
        (3, probe(base, 3)),
        (5, probe(base + 0xf0, 5)),
    ];
    if runs
        .iter()
        .enumerate()
        .all(|(k, (_, r))| *r == Some(if k == 2 { base + 0xf0 } else { base }))
    {
        return HlCall::Keeps;
    }
    if runs.iter().enumerate().all(|(k, (a, r))| {
        let from = if k == 2 { base + 0xf0 } else { base };
        *r == Some(from.wrapping_add(u16::from(*a)))
    }) {
        return HlCall::AddsA;
    }
    HlCall::Other
}

/// A table of jump tables: at `pc`, a call or jump to an indexed-jump
/// helper whose HL is a word read from another table, `ld a,(hl) / inc hl
/// / ld h,(hl) / ld l,a` (or the same through E and D, then `ex de,hl`),
/// with HL before it a constant `ld hl,nn` indexed only by calls that add
/// A to HL. Between the word's load and `pc`, and between `ld hl,nn` and
/// the load, nothing may write H or L but those calls, and a call there
/// must leave HL as it was (each call's effect on HL is read by running
/// it alone, as [`jump_helper`] is). The answer is the outer table's
/// address: each of its words starts a jump table.
fn table_of_tables(
    insns: &BTreeMap<u16, Insn>,
    rom: &[u8],
    end: u32,
    pc: u16,
    calls: &mut BTreeMap<u16, HlCall>,
) -> Option<u16> {
    use dasm::reg;
    // The straight run of instructions before `pc`, latest first.
    let mut run: Vec<(u16, &Insn)> = Vec::new();
    let mut at = pc;
    for _ in 0..24 {
        let Some((&p, i)) = insns
            .range(..at)
            .next_back()
            .filter(|(p, i)| p.wrapping_add(u16::from(i.len)) == at)
        else {
            break;
        };
        if !matches!(i.flow, Flow::Next | Flow::Call(_)) {
            break;
        }
        run.push((p, i));
        at = p;
    }
    let texts: Vec<&str> = run.iter().map(|(_, i)| i.text.as_str()).collect();
    let mut call_does = |t: u16| *calls.entry(t).or_insert_with(|| hl_call(rom, end, t));
    // Up to the word's load: nothing writes H or L, a call keeps HL.
    let mut k = 0;
    let load = loop {
        let (_, i) = run.get(k)?;
        let tail = &texts[k..];
        let through_a = tail.starts_with(&["ld l,a", "ld h,(hl)", "inc hl", "ld a,(hl)"]);
        let through_de = tail.starts_with(&["ex de,hl", "ld d,(hl)", "inc hl", "ld e,(hl)"]);
        if through_a || through_de {
            break k + 4;
        }
        match i.flow {
            Flow::Call(t) if call_does(t) == HlCall::Keeps => {}
            Flow::Call(_) => return None,
            _ if i.writes & (reg::HL | reg::ALT) != 0 => return None,
            _ => {}
        }
        k += 1;
    };
    // Before the load: `ld hl,nn`, indexed by calls that add A to HL.
    for (p, i) in run.iter().skip(load) {
        match i.flow {
            Flow::Call(t) if call_does(t) == HlCall::AddsA => continue,
            Flow::Call(_) => return None,
            _ => {}
        }
        if i.writes & (reg::HL | reg::ALT) != 0 {
            let b = |k: u16| rom.get(usize::from(p.wrapping_add(k))).copied();
            return (b(0)? == 0x21)
                .then(|| u16::from_le_bytes([b(1).unwrap_or(0), b(2).unwrap_or(0)]));
        }
    }
    None
}

/// The jump tables a table of tables at `from` names: its words, in
/// order, to the first that can't start one (past the ROM, zero, inside
/// the outer table, or inside code the map holds: a jump table is data),
/// or whose own slot is code or a table it named.
fn tables_named(from: u16, insns: &BTreeMap<u16, Insn>, rom: &[u8], end: u32) -> Vec<u16> {
    let covered = |a: u16| {
        insns
            .range(..=a)
            .next_back()
            .is_some_and(|(p, i)| u32::from(*p) + u32::from(i.len) > u32::from(a))
    };
    let mut out: Vec<u16> = Vec::new();
    for n in 0..TABLE_MAX {
        let Some(slot) = from.checked_add(2 * n) else {
            break;
        };
        // The outer table ends where the first table it names starts.
        if u32::from(slot) + 2 > end
            || covered(slot)
            || covered(slot + 1)
            || out.iter().any(|&t| t <= slot + 1 && t >= from)
        {
            break;
        }
        let w = u16::from_le_bytes([rom[usize::from(slot)], rom[usize::from(slot) + 1]]);
        if w == 0 || u32::from(w) >= end || (from..=slot + 1).contains(&w) || covered(w) {
            break;
        }
        out.push(w);
    }
    out
}

/// Entries a jump table may hold at most.
const TABLE_MAX: u16 = 128;

/// A word field of a list of records in RAM that code jumps through: the
/// list's base (`ld ix,nn` or `ld iy,nn` in the routine that holds the
/// jump) and the offsets of the word's high and low bytes in a record.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct CallbackField {
    index: char,
    base: u16,
    hi: u8,
    lo: u8,
}

/// The instructions of the routine that holds `pc`: from the nearest
/// routine entry at or below it to the next one.
fn routine_of<'a>(
    insns: &'a BTreeMap<u16, Insn>,
    routines: &BTreeMap<u16, &'static str>,
    pc: u16,
) -> impl Iterator<Item = &'a Insn> {
    let from = routines.range(..=pc).next_back().map_or(0, |(a, _)| *a);
    let to = routines
        .range(pc.wrapping_add(1)..)
        .next()
        .map_or(u32::from(u16::MAX) + 1, |(a, _)| u32::from(*a));
    insns
        .range(from..)
        .take_while(move |(a, _)| u32::from(**a) < to)
        .map(|(_, i)| i)
}

/// The bases `ld ix,nn` / `ld iy,nn` load in the instructions `it`, by
/// index register.
fn index_bases<'a>(it: impl Iterator<Item = &'a Insn>) -> BTreeSet<(char, u16)> {
    let mut out = BTreeSet::new();
    for i in it {
        for x in ['x', 'y'] {
            if let Some(n) = i.text.strip_prefix(&format!("ld i{x},$"))
                && let Ok(v) = u16::from_str_radix(n, 16)
            {
                out.insert((x, v));
            }
        }
    }
    out
}

/// The offset `d` of an operand `(ix+$dd)` (or iy) at the start of `s`.
fn index_offset(s: &str, x: char) -> Option<u8> {
    let rest = s.strip_prefix(&format!("(i{x}+$"))?;
    u8::from_str_radix(rest.get(..2)?, 16).ok()
}

/// The callback fields the `jp (hl)` at `pc` jumps through: in the
/// straight run before it, H and L loaded from one record (`ld h,(ix+a)`,
/// `ld l,(ix+b)`) with nothing after them writing H or L, in a routine
/// that loads the list's base into that index register. A game's timers
/// (a list of records, each a count and the routine to run when it ends)
/// may be run this way.
fn callback_fields(
    insns: &BTreeMap<u16, Insn>,
    routines: &BTreeMap<u16, &'static str>,
    pc: u16,
) -> Vec<CallbackField> {
    let mut hi: Option<(char, u8)> = None;
    let mut lo: Option<(char, u8)> = None;
    let mut at = pc;
    for _ in 0..12 {
        let Some((&p, i)) = insns
            .range(..at)
            .next_back()
            .filter(|(p, i)| p.wrapping_add(u16::from(i.len)) == at)
        else {
            break;
        };
        if !matches!(i.flow, Flow::Next) {
            break;
        }
        if i.writes & (dasm::reg::HL | dasm::reg::ALT) != 0 {
            let mut got = false;
            for x in ['x', 'y'] {
                if let Some(s) = i.text.strip_prefix("ld h,")
                    && let Some(d) = index_offset(s, x)
                    && hi.is_none()
                {
                    hi = Some((x, d));
                    got = true;
                }
                if let Some(s) = i.text.strip_prefix("ld l,")
                    && let Some(d) = index_offset(s, x)
                    && lo.is_none()
                {
                    lo = Some((x, d));
                    got = true;
                }
            }
            if !got {
                break;
            }
        }
        if hi.is_some() && lo.is_some() {
            break;
        }
        at = p;
    }
    let (Some((x, h)), Some((y, l))) = (hi, lo) else {
        return Vec::new();
    };
    if x != y || h == l {
        return Vec::new();
    }
    index_bases(routine_of(insns, routines, pc))
        .into_iter()
        .filter(|(r, _)| *r == x)
        .map(|(_, base)| CallbackField {
            index: x,
            base,
            hi: h,
            lo: l,
        })
        .collect()
}

/// Whether the routine at `entry` stores HL into the callback field `f`:
/// it loads the same base into the same index register and writes H and
/// L at the field's offsets (`ld (ix+a),h`, `ld (ix+b),l`).
fn stores_callback(
    insns: &BTreeMap<u16, Insn>,
    routines: &BTreeMap<u16, &'static str>,
    entry: u16,
    f: &CallbackField,
) -> bool {
    let body: Vec<&Insn> = routine_of(insns, routines, entry).collect();
    if !index_bases(body.iter().copied()).contains(&(f.index, f.base)) {
        return false;
    }
    let writes = |r: char, d: u8| {
        body.iter().any(|i| {
            i.text
                .strip_prefix("ld ")
                .and_then(|s| s.strip_suffix(&format!(",{r}")))
                .and_then(|s| index_offset(s, f.index))
                == Some(d)
        })
    };
    writes('h', f.hi) && writes('l', f.lo)
}

/// A jump table behind an indexed-jump helper: where it starts, and how
/// many of its entries the map has taken so far (`None` once it has
/// ended).
struct JumpTable {
    from: u16,
    taken: Option<u16>,
}

/// The next entry of `t`, if it is still one. The table ends at the
/// first slot that isn't in the ROM, overlaps an instruction the map
/// holds, lies at or past code a taken entry points to, or holds a word
/// that isn't a plausible code address: past the ROM, inside the table,
/// or inside an instruction rather than at its start, or at an
/// instruction the map holds that nothing else enters (no call, jump,
/// handler or earlier entry of the table names it: a word that lands in
/// the middle of known code is more likely data). The map takes one
/// entry a round and descends from it before looking at the next, so
/// code an earlier entry reaches can end the table: a wrong entry would
/// make the map lie, a missed one only leaves a routine out.
fn next_entry(
    t: &JumpTable,
    targets: &[u16],
    insns: &BTreeMap<u16, Insn>,
    entered: &BTreeSet<u16>,
    rom: &[u8],
    end: u32,
) -> Option<u16> {
    let i = t.taken?;
    if i >= TABLE_MAX {
        return None;
    }
    let slot = t.from.checked_add(2 * i)?;
    if u32::from(slot) + 2 > end {
        return None;
    }
    let covered = |a: u16| {
        insns
            .range(..=a)
            .next_back()
            .is_some_and(|(p, i)| u32::from(*p) + u32::from(i.len) > u32::from(a))
    };
    if covered(slot) || covered(slot + 1) {
        return None;
    }
    if targets.iter().any(|&to| to >= t.from && to <= slot + 1) {
        return None;
    }
    let w = u16::from_le_bytes([rom[usize::from(slot)], rom[usize::from(slot) + 1]]);
    if w == 0 || u32::from(w) >= end || (t.from..=slot + 1).contains(&w) {
        return None;
    }
    if covered(w) && !(entered.contains(&w) || targets.contains(&w)) {
        return None;
    }
    Some(w)
}

/// One CPU's code map.
pub(crate) struct CodeMap {
    pub cpu: usize,
    pub insns: BTreeMap<u16, Insn>,
    /// Routine entries and why each is one.
    pub routines: BTreeMap<u16, &'static str>,
    pub chips: Vec<(&'static str, u32, u32)>,
    /// The CPU's program, for the listing's bytes.
    pub rom: Vec<u8>,
}

/// What one descent found: the instructions, the routines and the jump
/// tables' entries it took, by table.
struct Descent {
    insns: BTreeMap<u16, Insn>,
    routines: BTreeMap<u16, &'static str>,
    tables: BTreeMap<u16, Vec<u16>>,
}

/// The descent from the entries and what `ran` saw, taking at most
/// `limits[t]` entries of the jump table at `t`.
fn descend(
    set: &Romset,
    cpu: usize,
    ran: Option<&CpuLevels>,
    limits: &BTreeMap<u16, u16>,
) -> Descent {
    let (rom, end) = program(set, cpu);
    let mut routines: BTreeMap<u16, &'static str> = BTreeMap::new();
    routines.insert(0, "reset");
    let mut todo: Vec<u16> = vec![0];
    if let Some(r) = ran {
        todo.extend(r.starts.keys());
        for (_, to, kind) in r.edges.keys() {
            match kind {
                EdgeKind::Interrupt => {
                    routines.entry(*to).or_insert("interrupt handler");
                }
                EdgeKind::Indirect => {
                    routines.entry(*to).or_insert("jp (..) target");
                }
                _ => {}
            }
            todo.push(*to);
        }
    }
    let mut insns = BTreeMap::new();
    let mut seen = BTreeSet::new();
    // Indexed-jump helpers by entry (None: not one), and the tables their
    // callers hand them, by start.
    let mut helpers: BTreeMap<u16, Option<u16>> = BTreeMap::new();
    // What each call before a helper does to HL.
    let mut hl_calls: BTreeMap<u16, HlCall> = BTreeMap::new();
    let mut tables: BTreeMap<u16, JumpTable> = BTreeMap::new();
    let mut taken: BTreeMap<u16, Vec<u16>> = BTreeMap::new();
    // The descent, then again from the interrupt handlers the code read
    // so far sets up, then from one more entry of each jump table, until
    // it finds no more.
    loop {
        while let Some(pc) = todo.pop() {
            if u32::from(pc) >= end || !seen.insert(pc) {
                continue;
            }
            let Some(i) = insn_at(set, cpu, pc) else {
                continue;
            };
            let next = pc.wrapping_add(u16::from(i.len));
            match i.flow {
                Flow::Call(t) | Flow::CallIf(t) => {
                    routines.entry(t).or_insert("called");
                    todo.push(t);
                }
                Flow::Rst(t) => {
                    routines.entry(t).or_insert("restart");
                    todo.push(t);
                }
                Flow::Jump(t) | Flow::JumpIf(t) | Flow::Djnz(t) => todo.push(t),
                _ => {}
            }
            if i.flow.falls_through() {
                todo.push(next);
            }
            insns.insert(pc, i);
        }
        for h in interrupt_handlers(set, cpu, &insns) {
            if let std::collections::btree_map::Entry::Vacant(e) = routines.entry(h) {
                e.insert("interrupt handler");
                todo.push(h);
            }
        }
        if !todo.is_empty() {
            continue;
        }
        // Calls and jumps to an indexed-jump helper with HL set just
        // before: each names a table; with HL read from a table of
        // tables, each of its words names one.
        for (&pc, i) in &insns {
            let (Flow::Call(t) | Flow::CallIf(t) | Flow::Jump(t) | Flow::JumpIf(t)) = i.flow else {
                continue;
            };
            let Some(c) = *helpers.entry(t).or_insert_with(|| jump_helper(rom, end, t)) else {
                continue;
            };
            let starts = match hl_before(&insns, rom, pc) {
                Some(hl) => vec![hl],
                None => table_of_tables(&insns, rom, end, pc, &mut hl_calls)
                    .map(|outer| tables_named(outer, &insns, rom, end))
                    .unwrap_or_default(),
            };
            for hl in starts {
                let from = hl.wrapping_add(c);
                tables.entry(from).or_insert(JumpTable {
                    from,
                    taken: Some(0),
                });
            }
        }
        // Routines handed to a list of records that a `jp (hl)` runs
        // later (a timer's routine): a call to a routine that stores HL
        // into the field the jump reads, with HL a constant just before
        // (a routine) or a word read from a table (each of its words is
        // one, taken as a jump table's are).
        let fields: BTreeSet<CallbackField> = insns
            .iter()
            .filter(|(_, i)| matches!(i.flow, Flow::Indirect(dasm::Ptr::Hl)))
            .flat_map(|(&pc, _)| callback_fields(&insns, &routines, pc))
            .collect();
        if !fields.is_empty() {
            let mut registrars: BTreeMap<u16, bool> = BTreeMap::new();
            let mut found: Vec<u16> = Vec::new();
            for (&pc, i) in &insns {
                let (Flow::Call(t) | Flow::CallIf(t) | Flow::Jump(t)) = i.flow else {
                    continue;
                };
                let stores = *registrars.entry(t).or_insert_with(|| {
                    fields
                        .iter()
                        .any(|f| stores_callback(&insns, &routines, t, f))
                });
                if !stores {
                    continue;
                }
                match hl_before(&insns, rom, pc) {
                    Some(hl) => found.push(hl),
                    None => {
                        if let Some(outer) = table_of_tables(&insns, rom, end, pc, &mut hl_calls) {
                            tables.entry(outer).or_insert(JumpTable {
                                from: outer,
                                taken: Some(0),
                            });
                        }
                    }
                }
            }
            for hl in found {
                // Not inside an instruction the map holds.
                let inside = insns
                    .range(..hl)
                    .next_back()
                    .is_some_and(|(p, i)| u32::from(*p) + u32::from(i.len) > u32::from(hl));
                if u32::from(hl) < end && !inside && !routines.contains_key(&hl) {
                    routines.insert(hl, CALLBACK);
                    todo.push(hl);
                }
            }
        }
        let entered = entered(&insns, &routines);
        for t in tables.values_mut() {
            let took = taken.entry(t.from).or_default();
            let limit = limits.get(&t.from).copied().unwrap_or(TABLE_MAX);
            let next = t
                .taken
                .filter(|&n| n < limit)
                .and_then(|_| next_entry(t, took, &insns, &entered, rom, end));
            match next {
                Some(w) => {
                    took.push(w);
                    t.taken = t.taken.map(|n| n + 1);
                    routines.entry(w).or_insert(TABLE_ENTRY);
                    todo.push(w);
                }
                None => t.taken = None,
            }
        }
        if todo.is_empty() {
            break;
        }
    }
    routines.retain(|at, _| insns.contains_key(at));
    Descent {
        insns,
        routines,
        tables: taken,
    }
}

/// Why a routine is one when only a jump table names it.
const TABLE_ENTRY: &str = "jump table entry";

/// Why a routine is one when it is handed, as a constant, to a routine
/// that stores it in a list of records a `jp (hl)` runs.
const CALLBACK: &str = "callback";

/// The addresses something other than a jump table enters: routines for
/// another reason and the targets of calls, restarts and jumps.
fn entered(insns: &BTreeMap<u16, Insn>, routines: &BTreeMap<u16, &'static str>) -> BTreeSet<u16> {
    let mut out: BTreeSet<u16> = routines
        .iter()
        .filter(|(_, why)| **why != TABLE_ENTRY)
        .map(|(at, _)| *at)
        .collect();
    out.extend(insns.values().filter_map(|i| i.flow.target()));
    out
}

/// How many entries of the table at `from` (its entries `took`, in order)
/// still hold once the descent is over: the first that fails ends it.
/// An entry fails when its slot overlaps code, or its word lands inside
/// an instruction, or on one the instruction before it falls into while
/// nothing but a jump table enters it (the middle of known code, so more
/// likely data than a table's word). An entry the same table named
/// before holds.
fn entries_that_hold(d: &Descent, from: u16, took: &[u16], entered: &BTreeSet<u16>) -> u16 {
    let covered = |a: u16| {
        d.insns
            .range(..=a)
            .next_back()
            .is_some_and(|(p, i)| u32::from(*p) + u32::from(i.len) > u32::from(a))
    };
    for (n, &w) in took.iter().enumerate() {
        let slot = from.wrapping_add(2 * n as u16);
        let before = &took[..n];
        let fallen_into =
            d.insns.range(..w).next_back().is_some_and(|(p, i)| {
                p.wrapping_add(u16::from(i.len)) == w && i.flow.falls_through()
            });
        let bad = covered(slot)
            || covered(slot.wrapping_add(1))
            || (covered(w) && !d.insns.contains_key(&w))
            || (fallen_into && !entered.contains(&w) && !before.contains(&w));
        if bad {
            return n as u16;
        }
    }
    took.len() as u16
}

impl CodeMap {
    /// The descent from the entries and what `ran` saw. A jump table's
    /// entries are taken one at a time, then checked again against the
    /// whole map; when an entry fails, the descent runs again with the
    /// table cut before it, until every entry taken holds.
    pub fn of(set: &Romset, cpu: usize, ran: Option<&CpuLevels>) -> Self {
        let mut limits: BTreeMap<u16, u16> = BTreeMap::new();
        let d = loop {
            let d = descend(set, cpu, ran, &limits);
            let entered = entered(&d.insns, &d.routines);
            let mut cut = false;
            for (&from, took) in &d.tables {
                let hold = entries_that_hold(&d, from, took, &entered);
                if hold < took.len() as u16 {
                    limits.insert(from, hold);
                    cut = true;
                }
            }
            if !cut {
                break d;
            }
        };
        Self {
            cpu,
            insns: d.insns,
            routines: d.routines,
            chips: chips(set, cpu),
            rom: program(set, cpu).0.to_vec(),
        }
    }

    /// Where the routine at `at` ends (excluded): the next routine's
    /// start.
    pub fn end_of(&self, at: u16) -> u32 {
        self.routines
            .range(at.saturating_add(1)..)
            .next()
            .map_or(0x1_0000, |(a, _)| u32::from(*a))
    }

    /// The routine holding the instruction that covers `addr`: the nearest
    /// routine at or below that instruction. None when no instruction of
    /// the map covers it.
    pub fn holder(&self, addr: u16) -> Option<u16> {
        let (&pc, i) = self.insns.range(..=addr).next_back()?;
        if u32::from(pc) + u32::from(i.len) <= u32::from(addr) {
            return None;
        }
        self.routines.range(..=pc).next_back().map(|(a, _)| *a)
    }

    /// The listing of one routine's instructions, with what `ran` did and,
    /// for each clip of `clips`, how often it entered the routine and how
    /// many of its instructions it ran.
    pub fn routine_text(
        &self,
        at: u16,
        ran: Option<&CpuLevels>,
        clips: &[(String, &CpuLevels)],
        out: &mut String,
    ) -> Value {
        let end = self.end_of(at);
        let why = self.routines.get(&at).copied().unwrap_or("entry");
        let body: Vec<u16> = self
            .insns
            .range(at..)
            .map(|(p, _)| *p)
            .take_while(|p| u32::from(*p) < end)
            .collect();
        let run_of = |lv: &CpuLevels| body.iter().filter(|p| lv.starts.contains_key(p)).count();
        let entered = ran.map(|r| entered_count(r, at, end));
        let _ = writeln!(
            out,
            "; {} ${at:04X}, {why}, chip {}{}",
            CPUS[self.cpu],
            chip_of(&self.chips, at),
            entered.map_or(String::new(), |n| format!(", entered {n} times"))
        );
        let mut by_clip = Vec::new();
        if !clips.is_empty() {
            let mut parts = Vec::new();
            for (id, lv) in clips {
                let (n, r) = (entered_count(lv, at, end), run_of(lv));
                if n == 0 && r == 0 {
                    continue;
                }
                parts.push(format!("{id} entered {n}, ran {r} of {}", body.len()));
                by_clip.push(json!({"clip": id, "entered": n, "run": r}));
            }
            let _ = writeln!(
                out,
                "; by clip: {}",
                if parts.is_empty() {
                    "no clip ran it".to_owned()
                } else {
                    parts.join("; ")
                }
            );
        }
        let row = json!({
            "cpu": CPUS[self.cpu],
            "addr": format!("{at:04X}"),
            "why": why,
            "chip": chip_of(&self.chips, at),
            "instructions": body.len(),
            "run": ran.map(run_of),
            "entered": entered,
            "by_clip": (!clips.is_empty()).then_some(by_clip),
        });
        for (&pc, i) in self.insns.range(at..) {
            if u32::from(pc) >= end {
                break;
            }
            let bytes = (0..i.len)
                .map(|k| {
                    let b = self.rom.get(usize::from(pc) + usize::from(k));
                    format!("{:02X}", b.copied().unwrap_or(0))
                })
                .collect::<Vec<_>>()
                .join(" ");
            let mut note = String::new();
            if let Some(r) = ran {
                let n = r.starts.get(&pc).map_or(0, |s| s.count);
                let _ = write!(note, "ran {n}");
                if i.flow.conditional() {
                    let (mut t, mut f) = (0, 0);
                    for ((_, _, k), s) in r
                        .edges
                        .range((pc, 0, EdgeKind::Jump)..=(pc, u16::MAX, EdgeKind::Loop))
                    {
                        match k {
                            EdgeKind::Fall => f += s.count,
                            _ => t += s.count,
                        }
                    }
                    let _ = write!(note, ", taken {t}, fell {f}");
                }
                if matches!(i.flow, Flow::Indirect(_)) {
                    let targets = r.indirect_targets(pc);
                    let list: Vec<String> = targets
                        .iter()
                        .map(|(to, n)| format!("${to:04X} {n}"))
                        .collect();
                    let _ = write!(note, ", to {}", list.join(", "));
                }
            }
            let _ = writeln!(
                out,
                "{pc:04X}  {bytes:<12} {:<24}{}",
                i.text,
                if note.is_empty() {
                    String::new()
                } else {
                    format!("; {note}")
                }
            );
        }
        row
    }
}

/// How often the runs in `lv` entered the routine at `at` (its body below
/// `end`): each call, restart, interrupt, jump or `jp (..)` to its first
/// instruction from outside it, and each time the instruction before it
/// fell into it (its first instruction's runs that no transfer of control
/// reached).
pub(crate) fn entered_count(lv: &CpuLevels, at: u16, end: u32) -> u64 {
    let inside = |pc: u16| pc >= at && u32::from(pc) < end;
    let (mut from_outside, mut by_edges) = (0, 0);
    for ((from, to, k), s) in &lv.edges {
        if *to != at {
            continue;
        }
        by_edges += s.count;
        if *k != EdgeKind::Return && !inside(*from) {
            from_outside += s.count;
        }
    }
    let ran = lv.starts.get(&at).map_or(0, |s| s.count);
    from_outside + ran.saturating_sub(by_edges)
}

/// What `gp code listing` lists on a romset.
#[derive(Default)]
pub(crate) struct Pick<'a> {
    /// The routines holding these addresses, each on its CPU (None: the
    /// main CPU's when one of its routines holds it, else the sound's).
    pub addrs: &'a [(Option<usize>, u16)],
    /// Every routine, run or not.
    pub all: bool,
    /// Only this CPU.
    pub cpu: Option<usize>,
    /// Each clip's own levels, by ID, for a count per clip.
    pub clips: &'a [(String, Levels)],
}

/// `gp code listing` on a romset: every routine that ran (every one with
/// `all`, or those holding `addrs`) of both CPUs.
pub(crate) fn listing(set: &Romset, ran: Option<&Levels>, pick: &Pick) -> (String, Value) {
    let mut text = String::new();
    let mut maps = Vec::new();
    let mut rows = Vec::new();
    // The addresses a routine of some CPU holds.
    let mut held: BTreeSet<(Option<usize>, u16)> = BTreeSet::new();
    #[allow(clippy::needless_range_loop)] // c picks the CPU's ROM too
    for c in 0..2 {
        if pick.cpu.is_some_and(|w| w != c) {
            continue;
        }
        let lv = ran.map(|r| &r.cpus[c]);
        let map = CodeMap::of(set, c, lv);
        let mut wanted: BTreeSet<u16> = BTreeSet::new();
        for &(on, addr) in pick.addrs {
            let here = match on {
                Some(w) => w == c,
                None => !held.contains(&(None, addr)),
            };
            if here && let Some(r) = map.holder(addr) {
                wanted.insert(r);
                held.insert((on, addr));
            }
        }
        let clips: Vec<(String, &CpuLevels)> = pick
            .clips
            .iter()
            .map(|(id, l)| (id.clone(), &l.cpus[c]))
            .collect();
        for &at in map.routines.keys() {
            let chosen = if pick.addrs.is_empty() {
                pick.all || lv.is_none_or(|l| routine_ran(&map, l, at))
            } else {
                wanted.contains(&at)
            };
            if !chosen {
                continue;
            }
            rows.push(map.routine_text(at, lv, &clips, &mut text));
            text.push('\n');
        }
        maps.push(json!({
            "cpu": CPUS[c],
            "instructions": map.insns.len(),
            "routines": map.routines.len(),
            "ran": lv.map(|l| l.starts.len()),
        }));
    }
    let not_held: Vec<String> = pick
        .addrs
        .iter()
        .filter(|a| !held.contains(a))
        .map(|(on, addr)| match on {
            Some(c) => format!("{} ${addr:04X}", CPUS[*c]),
            None => format!("${addr:04X}"),
        })
        .collect();
    for a in &not_held {
        let _ = writeln!(
            text,
            "; {a}: no instruction of the code map covers it, so no routine holds it"
        );
    }
    (
        text,
        json!({ "set": set.name, "cpus": maps, "routines": rows, "not_in_code_map": not_held }),
    )
}

/// `gp code listing --writes`: every instruction that wrote each of
/// `addrs` in the runs, by CPU, with how many bytes it wrote there, the
/// routine it is in, and where the runs called that routine from (every
/// call into it the runs made, not only the calls that wrote this byte).
/// A block clear or copy (`ldir`, `lddr`) is the instruction that wrote,
/// once a byte; a push or a call writes the stack.
pub(crate) fn writes(set: &Romset, ran: &Levels, addrs: &[u16]) -> (String, Value) {
    let mut text = String::new();
    let mut rows = Vec::new();
    for &addr in addrs {
        for (c, lv) in ran.cpus.iter().enumerate() {
            let Some(by) = lv.writers.get(&addr) else {
                if c == 0 {
                    let _ = writeln!(text, "; {} ${addr:04X}: no run wrote it", CPUS[c]);
                    rows.push(json!({"cpu": CPUS[c], "addr": format!("{addr:04X}"), "writes": 0, "writers": []}));
                }
                continue;
            };
            let map = CodeMap::of(set, c, Some(lv));
            let total: u64 = by.values().sum();
            // The watcher counts the machine's frames from 0; a clip's
            // frames count from 1, as `gp reach --detail` numbers them.
            let first = lv.written.get(&addr).map(|s| s.first + 1);
            let _ = writeln!(
                text,
                "; {} ${addr:04X}: {total} writes by {} instructions{}",
                CPUS[c],
                by.len(),
                first.map_or(String::new(), |f| format!(", first on frame {f}")),
            );
            let mut writers = Vec::new();
            for (&pc, &n) in by {
                let insn = map
                    .insns
                    .get(&pc)
                    .map(|i| i.text.clone())
                    .or_else(|| insn_at(set, c, pc).map(|i| i.text))
                    .unwrap_or_default();
                let routine = map.routines.range(..=pc).next_back().map(|(a, _)| *a);
                let callers: Vec<(u16, u64)> = routine
                    .map(|r| {
                        lv.edges
                            .iter()
                            .filter(|((_, to, k), _)| {
                                *to == r && matches!(k, EdgeKind::Call | EdgeKind::Rst)
                            })
                            .map(|((from, _, _), s)| (*from, s.count))
                            .collect()
                    })
                    .unwrap_or_default();
                let mut line = format!("{pc:04X}  {insn:<20} {n:>8}");
                if let Some(r) = routine {
                    let _ = write!(line, "  in sub_{r:04X}");
                }
                if !callers.is_empty() {
                    let list: Vec<String> = callers
                        .iter()
                        .map(|(f, n)| format!("${f:04X} ({n})"))
                        .collect();
                    let _ = write!(line, ", called from {}", list.join(", "));
                }
                let _ = writeln!(text, "{line}");
                writers.push(json!({
                    "pc": format!("{pc:04X}"),
                    "insn": insn,
                    "writes": n,
                    "routine": routine.map(|r| format!("sub_{r:04X}")),
                    "called_from": callers
                        .iter()
                        .map(|(f, n)| json!({"pc": format!("{f:04X}"), "calls": n}))
                        .collect::<Vec<_>>(),
                }));
            }
            text.push('\n');
            rows.push(json!({
                "cpu": CPUS[c],
                "addr": format!("{addr:04X}"),
                "writes": total,
                "first_frame": first,
                "writers": writers,
            }));
        }
    }
    (text, json!({ "writes": rows }))
}

fn routine_ran(map: &CodeMap, lv: &CpuLevels, at: u16) -> bool {
    let end = map
        .routines
        .range(at.saturating_add(1)..)
        .next()
        .map_or(0x1_0000, |(a, _)| u32::from(*a));
    lv.starts
        .range(at..)
        .next()
        .is_some_and(|(pc, _)| u32::from(*pc) < end)
}

/// `gp reach` on a romset: what the runs' code did, per CPU and chip.
pub(crate) fn reach(set: &Romset, levels: &Levels) -> (String, Value) {
    let mut text = String::new();
    let mut cpus = Vec::new();
    #[allow(clippy::needless_range_loop)] // c picks the CPU's ROM too
    for c in 0..2 {
        let lv = &levels.cpus[c];
        let map = CodeMap::of(set, c, Some(lv));
        let ranges = lv.executed_ranges();
        let executed = |lo: u32, hi: u32| -> u32 {
            ranges
                .iter()
                .map(|(a, b)| (*b).min(hi).saturating_sub((*a).max(lo)))
                .sum()
        };
        let mut chip_rows = Vec::new();
        for (name, lo, hi) in chips(set, c) {
            let n = executed(lo, hi);
            chip_rows.push(
                json!({"chip": name, "from": lo, "to": hi, "bytes_executed": n, "bytes": hi - lo}),
            );
            let _ = writeln!(
                text,
                "{} chip {name} ({lo:04X}-{:04X}): {n} of {} bytes executed",
                CPUS[c],
                hi - 1,
                hi - lo
            );
        }
        let mut kinds: BTreeMap<&str, (usize, u64)> = BTreeMap::new();
        for ((_, _, k), s) in &lv.edges {
            let e = kinds.entry(k.name()).or_default();
            e.0 += 1;
            e.1 += s.count;
        }
        let indirect: Vec<Value> = lv
            .edges
            .keys()
            .filter(|(_, _, k)| *k == EdgeKind::Indirect)
            .map(|(f, _, _)| *f)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|pc| {
                let t = lv.indirect_targets(pc);
                let _ = writeln!(
                    text,
                    "{} {} at ${pc:04X} went to {}",
                    CPUS[c],
                    insn_at(set, c, pc).map_or_else(|| "?".into(), |i| i.text),
                    t.iter()
                        .map(|(to, n)| format!("${to:04X} ({n})"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                json!({"at": pc, "targets": t.iter().map(|(to, n)| json!([to, n])).collect::<Vec<_>>()})
            })
            .collect();
        let _ = writeln!(
            text,
            "{}: {} instructions ran of {} in the code map, {} routines; edges {}",
            CPUS[c],
            lv.starts.len(),
            map.insns.len(),
            map.routines.len(),
            kinds
                .iter()
                .map(|(k, (n, c))| format!("{k} {n} ({c} times)"))
                .collect::<Vec<_>>()
                .join(", ")
        );
        cpus.push(json!({
            "cpu": CPUS[c],
            "instructions_ran": lv.starts.len(),
            "instructions_mapped": map.insns.len(),
            "routines": map.routines.len(),
            "chips": chip_rows,
            "edges": kinds.iter().map(|(k, (n, c))| json!({"kind": k, "edges": n, "count": c})).collect::<Vec<_>>(),
            "indirect": indirect,
            "ports": lv.ports.iter().map(|((p, w), s)| json!({"port": p, "write": w, "count": s.count})).collect::<Vec<_>>(),
            "ram_written": lv.written.len(),
        }));
    }
    (
        text.trim_end().to_owned(),
        json!({"schema": "gp-arcade reach 0.1.0", "set": set.name, "frames": levels.watched, "cpus": cpus}),
    )
}

/// Coverage of a run on a romset: of the code map, the instructions run,
/// and of its conditional branches, those that went both ways.
pub(crate) fn coverage(set: &Romset, levels: &Levels) -> Value {
    let mut cpus = Vec::new();
    #[allow(clippy::needless_range_loop)] // c picks the CPU's ROM too
    for c in 0..2 {
        let lv = &levels.cpus[c];
        let map = CodeMap::of(set, c, Some(lv));
        let branches: Vec<u16> = map
            .insns
            .iter()
            .filter(|(_, i)| i.flow.conditional())
            .map(|(pc, _)| *pc)
            .collect();
        let ways = |pc: u16| {
            let mut kinds = BTreeSet::new();
            for ((_, _, k), _) in lv
                .edges
                .range((pc, 0, EdgeKind::Jump)..=(pc, u16::MAX, EdgeKind::Loop))
            {
                kinds.insert(*k == EdgeKind::Fall);
            }
            kinds.len()
        };
        let both = branches.iter().filter(|&&pc| ways(pc) == 2).count();
        let one = branches.iter().filter(|&&pc| ways(pc) == 1).count();
        cpus.push(json!({
            "cpu": CPUS[c],
            "instructions": map.insns.len(),
            "instructions_run": map.insns.keys().filter(|pc| lv.starts.contains_key(pc)).count(),
            "branches": branches.len(),
            "branches_both_ways": both,
            "branches_one_way": one,
        }));
    }
    json!({"set": set.name, "frames": levels.watched, "cpus": cpus})
}

/// `gp code tables` on a romset: ROM reads whose address came from the
/// index byte's value, found by following its reads through a run, as
/// tables with their entry size and the entry each value read.
pub(crate) fn tables(set: &Romset, inputs: &[InputFrame], index: u16) -> Result<(String, Value)> {
    use gp_arcade::board::AccessKind;
    use gp_arcade::dasm::{Addr, Ptr, reg};
    let mut t = gp_arcade::board::power_on(set);
    // (reader pc) -> index value -> addresses read
    let mut reads: BTreeMap<u16, BTreeMap<u8, BTreeSet<u16>>> = BTreeMap::new();
    for f in inputs {
        t.set_trace(true);
        t.set_accesses(true);
        t.step(controls(f)?);
        let mut trace: Vec<_> = t.take_trace().into_iter().filter(|e| e.cpu == 0).collect();
        trace.sort_by_key(|e| e.time);
        let acc: Vec<_> = t
            .take_accesses()
            .into_iter()
            .filter(|a| a.cpu == 0)
            .collect();
        t.set_trace(false);
        t.set_accesses(false);
        // Each read of the index byte, followed for 32 instructions through
        // the registers: (taint, value, age).
        let mut active: Vec<(u32, u8, u32)> = Vec::new();
        let mut j = 0;
        for (n, e) in trace.iter().enumerate() {
            let end = trace.get(n + 1).map(|x| x.time);
            let from = j;
            while j < acc.len() && end.is_none_or(|end| acc[j].time < end) {
                j += 1;
            }
            if e.interrupt.is_some() {
                continue;
            }
            let i = dasm::decode(&e.bytes, e.pc);
            let mine = &acc[from..j];
            let addr_regs = match i.mem.map(|m| m.addr) {
                Some(Addr::Pair(b)) => b,
                Some(Addr::Index(Ptr::Ix, _)) => reg::IX,
                Some(Addr::Index(Ptr::Iy, _)) => reg::IY,
                _ => 0,
            };
            for (taint, value, age) in &mut active {
                *age += 1;
                if addr_regs & *taint != 0 {
                    for a in mine
                        .iter()
                        .filter(|a| a.kind == AccessKind::Read && a.addr < 0xe000)
                    {
                        reads
                            .entry(e.pc)
                            .or_default()
                            .entry(*value)
                            .or_default()
                            .insert(a.addr);
                    }
                }
                let src = !i.constant && *taint & (i.reads & !addr_regs) != 0;
                *taint = (*taint & !i.writes) | if src { i.writes } else { 0 };
            }
            active.retain(|(taint, _, age)| *taint != 0 && *age < 32);
            if let Some(a) = mine
                .iter()
                .find(|a| a.kind == AccessKind::Read && a.addr == index)
                && i.writes != 0
            {
                active.push((i.writes & !reg::F, a.value, 0));
            }
        }
    }
    let mut text = String::new();
    let mut out = Vec::new();
    for (pc, by_value) in &reads {
        let all: BTreeSet<u16> = by_value.values().flatten().copied().collect();
        let (lo, hi) = (*all.first().expect("read"), *all.last().expect("read"));
        // The entry size: the smallest step between the first addresses
        // two values read.
        let firsts: BTreeSet<u16> = by_value
            .values()
            .filter_map(|s| s.first().copied())
            .collect();
        let size = firsts
            .iter()
            .zip(firsts.iter().skip(1))
            .map(|(a, b)| b - a)
            .min()
            .unwrap_or(1);
        let text_at = insn_at(set, 0, *pc).map_or_else(|| "?".into(), |i| i.text);
        let _ = writeln!(
            text,
            "table ${lo:04X}-${hi:04X}, entries of {size} bytes, read by ${pc:04X} `{text_at}` with ${index:04X} as the index:"
        );
        for (v, addrs) in by_value {
            let _ = writeln!(
                text,
                "  ${index:04X} = {v:3} reads {}",
                addrs
                    .iter()
                    .map(|a| format!("${a:04X}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        let _ = writeln!(
            text,
            "  [[assets]] name = \"table_{lo:04x}\" region = \"maincpu\" offset = 0x{lo:04x} size = {}",
            u32::from(hi) - u32::from(lo) + 1
        );
        out.push(json!({
            "reader": pc,
            "text": text_at,
            "from": lo,
            "to": hi,
            "entry_size": size,
            "rows": by_value.iter().map(|(v, a)| json!({"value": v, "reads": a})).collect::<Vec<_>>(),
        }));
    }
    if out.is_empty() {
        text = format!(
            "no ROM table was read with ${index:04X} as the index in {} frames",
            inputs.len()
        );
    }
    Ok((
        text.trim_end().to_owned(),
        json!({"index": index, "tables": out}),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up program whose jump table's address is read from another
    /// table: HL is the word at 0040 plus A (by a call that adds A to HL,
    /// found by running it), and the helper at 0020 jumps to the word at
    /// HL + 2A. Both tables the outer one names are followed, to their
    /// four routines, and each call's effect on HL is read by running it.
    #[test]
    fn a_jump_table_read_from_a_table_of_tables_is_followed() {
        let mut main = vec![
            0x31, 0xf0, 0xe7, // 0000: ld sp,e7f0
            0x21, 0x40, 0x00, // 0003: ld hl,0040
            0xaf, // 0006: xor a
            0xcd, 0x30, 0x00, // 0007: call 0030
            0x7e, 0x23, 0x66, 0x6f, // 000a: ld a,(hl) ; inc hl ; ld h,(hl) ; ld l,a
            0xcd, 0x38, 0x00, // 000e: call 0038 (keeps HL)
            0xc3, 0x20, 0x00, // 0011: jp 0020
        ];
        main.resize(0x20, 0);
        // 0020: add a,a ; add a,l ; ld l,a ; jr nc,+1 ; inc h ;
        //       ld a,(hl) ; inc hl ; ld h,(hl) ; ld l,a ; jp (hl)
        main.extend([
            0x87, 0x85, 0x6f, 0x30, 0x01, 0x24, 0x7e, 0x23, 0x66, 0x6f, 0xe9,
        ]);
        main.resize(0x30, 0);
        main.extend([0x85, 0x6f, 0xd0, 0x24, 0xc9]); // 0030: add a,l ; ld l,a ; ret nc ; inc h ; ret
        main.resize(0x38, 0);
        main.extend([0x3e, 0x00, 0xc9]); // 0038: ld a,0 ; ret
        main.resize(0x40, 0);
        main.extend([0x50, 0x00, 0x60, 0x00]); // 0040: the outer table
        main.resize(0x50, 0);
        main.extend([0x70, 0x00, 0x78, 0x00]); // 0050: a jump table
        main.resize(0x60, 0);
        main.extend([0x80, 0x00, 0x88, 0x00]); // 0060: another
        for at in [0x70, 0x78, 0x80, 0x88] {
            main.resize(at, 0);
            main.extend([0x3e, 0x01, 0x32, 0x01, 0xe0, 0x18, 0xfe]); // ld a,1 ; ld (e001),a ; jr $
        }
        let set = gp_arcade::testrom::romset(&main, &[0x18, 0xfe]);
        let (rom, end) = program(&set, 0);
        assert_eq!(hl_call(rom, end, 0x30), HlCall::AddsA);
        assert_eq!(hl_call(rom, end, 0x38), HlCall::Keeps);
        assert_eq!(jump_helper(rom, end, 0x20), Some(0));
        let m = CodeMap::of(&set, 0, None);
        let mut calls = BTreeMap::new();
        assert_eq!(
            table_of_tables(&m.insns, rom, end, 0x11, &mut calls),
            Some(0x40)
        );
        assert_eq!(tables_named(0x40, &m.insns, rom, end), vec![0x50, 0x60]);
        for at in [0x70u16, 0x78, 0x80, 0x88] {
            assert_eq!(m.routines.get(&at), Some(&TABLE_ENTRY), "{at:04X}");
        }
    }

    /// A made-up program with a list of records whose routine a `jp (hl)`
    /// runs (a timer list): 0030 stores HL at (ix+4) and (ix+3) of the list
    /// at E100, and 0020 jumps through the same field. The routine handed
    /// as a constant (0070) and both words of the table read at 0010
    /// (0078, 0080) are routines from the code alone.
    #[test]
    fn routines_handed_to_a_list_a_jump_runs_are_followed() {
        let mut main = vec![
            0x31, 0xf0, 0xe7, // 0000: ld sp,e7f0
            0x21, 0x70, 0x00, // 0003: ld hl,0070
            0xcd, 0x30, 0x00, // 0006: call 0030
            0x21, 0x60, 0x00, // 0009: ld hl,0060
            0xaf, // 000c: xor a
            0xcd, 0x40, 0x00, // 000d: call 0040 (adds A to HL)
            0x7e, 0x23, 0x66, 0x6f, // 0010: ld a,(hl) ; inc hl ; ld h,(hl) ; ld l,a
            0xcd, 0x30, 0x00, // 0014: call 0030
            0xcd, 0x20, 0x00, // 0017: call 0020
            0x18, 0xfe, // 001a: jr $
        ];
        main.resize(0x20, 0);
        // 0020: ld ix,e100 ; ld h,(ix+4) ; ld l,(ix+3) ; jp (hl)
        main.extend([
            0xdd, 0x21, 0x00, 0xe1, 0xdd, 0x66, 0x04, 0xdd, 0x6e, 0x03, 0xe9,
        ]);
        main.resize(0x30, 0);
        // 0030: ld ix,e100 ; ld (ix+4),h ; ld (ix+3),l ; ret
        main.extend([
            0xdd, 0x21, 0x00, 0xe1, 0xdd, 0x74, 0x04, 0xdd, 0x75, 0x03, 0xc9,
        ]);
        main.resize(0x40, 0);
        main.extend([0x85, 0x6f, 0xd0, 0x24, 0xc9]); // 0040: add a,l ; ld l,a ; ret nc ; inc h ; ret
        main.resize(0x60, 0);
        main.extend([0x78, 0x00, 0x80, 0x00]); // 0060: the table of routines
        for at in [0x70, 0x78, 0x80] {
            main.resize(at, 0);
            main.extend([0x3e, 0x01, 0x32, 0x01, 0xe0, 0xc9]); // ld a,1 ; ld (e001),a ; ret
        }
        main.resize(0x90, 0);
        let set = gp_arcade::testrom::romset(&main, &[0x18, 0xfe]);
        let m = CodeMap::of(&set, 0, None);
        assert_eq!(m.routines.get(&0x70), Some(&CALLBACK));
        for at in [0x78u16, 0x80] {
            assert_eq!(m.routines.get(&at), Some(&TABLE_ENTRY), "{at:04X}");
        }
        // The table ends at its first zero word.
        assert_eq!(m.routines.len(), 7, "{:?}", m.routines);
    }

    fn busy_levels(frames: usize) -> (Romset, Levels) {
        let set = gp_arcade::testrom::busy();
        let inputs = vec![InputFrame::default(); frames];
        let lv = run_input(&set, &inputs).unwrap();
        (set, lv)
    }

    /// `--writes` names every instruction that wrote a byte: a block clear
    /// through a called routine (`ld (hl),0 / ldir`, made-up bytes) is the
    /// `ldir`, with the call that reached it.
    #[test]
    fn writes_name_a_block_clear_and_its_caller() {
        let mut main = vec![
            0x31, 0xf0, 0xe7, // 0000: ld sp,e7f0
            0x21, 0x10, 0xe0, // 0003: ld hl,e010
            0x01, 0x04, 0x00, // 0006: ld bc,0004
            0xcd, 0x10, 0x00, // 0009: call 0010
            0x18, 0xf5, // 000c: jr 0003
        ];
        main.resize(0x10, 0);
        main.extend([
            0x54, 0x5d, 0x13, // 0010: ld d,h / ld e,l / inc de
            0x36, 0x00, // 0013: ld (hl),0
            0xed, 0xb0, // 0015: ldir
            0xc9, // 0017: ret
        ]);
        let set = gp_arcade::testrom::romset(&main, &[0x18, 0xfe]);
        let lv = run_input(&set, &[InputFrame::default(); 2]).unwrap();
        let (text, json) = writes(&set, &lv, &[0xe012, 0xe010, 0xe100]);
        assert!(
            text.contains("; main $E012: ") && text.contains("by 1 instructions"),
            "{text}"
        );
        let e012 = &json["writes"][0]["writers"][0];
        assert_eq!(e012["pc"], "0015");
        assert_eq!(e012["insn"], "ldir");
        assert_eq!(e012["routine"], "sub_0010");
        assert_eq!(e012["called_from"][0]["pc"], "0009");
        assert_eq!(json["writes"][1]["writers"][0]["pc"], "0013");
        assert_eq!(json["writes"][2]["writes"], 0);
        assert!(text.contains("; main $E100: no run wrote it"), "{text}");
    }

    /// The code alone finds the interrupt handlers it sets up (made-up
    /// bytes): `ld a,00 / ld i,a`, the CTC's vector 10 to port F0, `im 2`,
    /// so the table at 0010 names four handlers; and `im 1` on the sound
    /// CPU sends its interrupts to 0038.
    #[test]
    fn the_map_follows_the_interrupt_handlers_the_code_sets_up() {
        let mut main = vec![
            0x3e, 0x00, // 0000: ld a,00
            0xed, 0x47, // 0002: ld i,a
            0x3e, 0x10, // 0004: ld a,10
            0xd3, 0xf0, // 0006: out (f0),a
            0xed, 0x5e, // 0008: im 2
            0xfb, // 000a: ei
            0x18, 0xfe, // 000b: jr 000b
        ];
        main.resize(0x10, 0);
        // The table: 0040, 0048, 0050, 0058.
        main.extend([0x40, 0x00, 0x48, 0x00, 0x50, 0x00, 0x58, 0x00]);
        main.resize(0x40, 0);
        for _ in 0..4 {
            main.extend([0xfb, 0xed, 0x4d, 0, 0, 0, 0, 0]); // ei / reti
        }
        let mut sound = vec![0xed, 0x56, 0x18, 0xfe]; // im 1 / jr $
        sound.resize(0x38, 0);
        sound.extend([0xfb, 0xed, 0x4d]); // 0038: ei / reti
        let set = gp_arcade::testrom::romset(&main, &sound);
        let map = CodeMap::of(&set, 0, None);
        for h in [0x0040, 0x0048, 0x0050, 0x0058] {
            assert_eq!(map.routines.get(&h), Some(&"interrupt handler"), "{h:04X}");
        }
        let sound_map = CodeMap::of(&set, 1, None);
        assert_eq!(sound_map.routines.get(&0x0038), Some(&"interrupt handler"));
    }

    /// The code alone follows a jump table behind an indexed-jump helper
    /// (made-up bytes): `ld hl,0040 / ld a,(e000) / jp 0020`, where 0020
    /// doubles A, adds it to HL in a called routine and jumps to the word
    /// there. The table's third word lands on an instruction the code
    /// before it falls into, so the table ends with two entries. A
    /// routine called with a constant HL that returns (0030) isn't a
    /// helper, so the words at the HL it is given (0070) aren't code.
    #[test]
    fn the_map_follows_a_jump_table_behind_an_indexed_jump_helper() {
        let mut main = vec![
            0x31, 0xf0, 0xe7, // 0000: ld sp,e7f0
            0x21, 0x70, 0x00, // 0003: ld hl,0070
            0xcd, 0x30, 0x00, // 0006: call 0030
            0x21, 0x40, 0x00, // 0009: ld hl,0040
            0x3a, 0x00, 0xe0, // 000c: ld a,(e000)
            0xc3, 0x20, 0x00, // 000f: jp 0020
        ];
        main.resize(0x20, 0);
        // 0020: rlca / call 0030 / ld a,(hl) / inc hl / ld h,(hl) /
        // ld l,a / jp (hl)
        main.extend([0x07, 0xcd, 0x30, 0x00, 0x7e, 0x23, 0x66, 0x6f, 0xe9]);
        main.resize(0x30, 0);
        // 0030: add a,l / ld l,a / ret nc / inc h / ret
        main.extend([0x85, 0x6f, 0xd0, 0x24, 0xc9]);
        main.resize(0x40, 0);
        // The table: 0050, 0058, then 0055 (inside 0050's code), 0058.
        main.extend([0x50, 0x00, 0x58, 0x00, 0x55, 0x00, 0x58, 0x00]);
        main.resize(0x50, 0);
        for v in [1, 2] {
            // ld a,v / ld (e003),a / jp 0003
            main.extend([0x3e, v, 0x32, 0x03, 0xe0, 0xc3, 0x03, 0x00]);
        }
        main.resize(0x68, 0);
        main.extend([0x3e, 0x05, 0xc9]); // 0068: ld a,5 / ret
        main.resize(0x70, 0);
        main.extend([0x68, 0x00, 0x68, 0x00]);
        let set = gp_arcade::testrom::romset(&main, &[0x18, 0xfe]);
        assert_eq!(jump_helper(&set.maincpu, 0xe000, 0x0020), Some(0));
        assert_eq!(jump_helper(&set.maincpu, 0xe000, 0x0030), None);
        let map = CodeMap::of(&set, 0, None);
        for e in [0x0050, 0x0058] {
            assert_eq!(map.routines.get(&e), Some(&TABLE_ENTRY), "{e:04X}");
        }
        assert!(map.insns.contains_key(&0x0055));
        assert!(!map.routines.contains_key(&0x0055), "inside 0050's code");
        assert!(!map.insns.contains_key(&0x0068), "0030 isn't a helper");
    }

    /// The busy program's map: the descent finds its loop, the run adds
    /// the table targets only `jp (hl)` reaches, and the listing counts.
    #[test]
    fn the_map_takes_jp_hl_targets_from_the_run() {
        let (set, lv) = busy_levels(4);
        let bare = CodeMap::of(&set, 0, None);
        assert!(bare.insns.contains_key(&0x0029));
        assert!(!bare.insns.contains_key(&0x0050), "only a run finds it");
        let map = CodeMap::of(&set, 0, Some(&lv.cpus[0]));
        assert!(map.insns.contains_key(&0x0050) && map.insns.contains_key(&0x0058));
        assert_eq!(map.routines.get(&0x0050), Some(&"jp (..) target"));
        let pick = Pick {
            addrs: &[(None, 0x0000)],
            cpu: Some(0),
            ..Pick::default()
        };
        let (text, json) = listing(&set, Some(&lv), &pick);
        assert!(
            text.starts_with("; main $0000, reset, chip program"),
            "{text}"
        );
        assert!(text.contains("0029  E9           jp (hl)"), "{text}");
        assert!(text.contains(", to $0050"), "{text}");
        assert!(
            text.contains("0010  30 02        jr nc,$0014             ; ran 3"),
            "{text}"
        );
        assert!(text.contains(", taken "), "{text}");
        assert_eq!(json["cpus"][0]["cpu"], "main");
    }

    #[test]
    fn reach_and_coverage_count_the_run() {
        let (set, lv) = busy_levels(3);
        let (text, json) = reach(&set, &lv);
        assert!(text.contains("jp (hl) at $0029 went to $0050"), "{text}");
        assert!(json["cpus"][0]["ports"].as_array().unwrap().len() >= 3);
        let cov = coverage(&set, &lv);
        assert!(cov["cpus"][0]["branches"].as_u64().unwrap() >= 1);
    }

    /// The busy program indexes its table at 0040 with e002's low bit.
    #[test]
    fn tables_follow_the_index_byte() {
        let set = gp_arcade::testrom::busy();
        let (text, json) = tables(&set, &[InputFrame::default(); 3], 0xe002).unwrap();
        assert!(text.contains("read by $0025"), "{text}");
        let t = &json["tables"][0];
        assert_eq!(t["from"], 0x40);
        assert_eq!(t["entry_size"], 2);
    }

    /// A made-up program that runs one of two handlers through a jump
    /// table behind an indexed-jump helper (`ld hl,0040 / xor a /
    /// jp 0020`), so the run takes handler 0050 by the helper's `jp (hl)`
    /// and never 0060. `--routine` with an address
    /// inside each handler lists the handler holding it, the one no run
    /// reached too; the handler reached by the jump counts as entered as
    /// often as the jump went there; and the table's bytes, which no
    /// instruction covers, are named as in no routine.
    #[test]
    fn a_handler_reached_through_a_jump_table_is_listed_and_entered() {
        let mut main = vec![
            0x31, 0xf0, 0xe7, // 0000: ld sp,e7f0
            0x21, 0x40, 0x00, // 0003: ld hl,0040
            0xaf, 0x00, 0x00, // 0006: xor a / nop / nop
            0xc3, 0x20, 0x00, // 0009: jp 0020
        ];
        main.resize(0x20, 0);
        // 0020: rlca / call 0030 / ld a,(hl) / inc hl / ld h,(hl) /
        // ld l,a / jp (hl)
        main.extend([0x07, 0xcd, 0x30, 0x00, 0x7e, 0x23, 0x66, 0x6f, 0xe9]);
        main.resize(0x30, 0);
        // 0030: add a,l / ld l,a / ret nc / inc h / ret
        main.extend([0x85, 0x6f, 0xd0, 0x24, 0xc9]);
        main.resize(0x40, 0);
        main.extend([0x50, 0x00, 0x60, 0x00]); // 0040: the table
        for (at, v) in [(0x50, 1u8), (0x60, 2)] {
            main.resize(at, 0);
            // ld a,v / ld (e001),a / jp 0003
            main.extend([0x3e, v, 0x32, 0x01, 0xe0, 0xc3, 0x03, 0x00]);
        }
        let set = gp_arcade::testrom::romset(&main, &[0x18, 0xfe]);
        let lv = run_input(&set, &[InputFrame::default(); 2]).unwrap();
        let bare = CodeMap::of(&set, 0, None);
        assert_eq!(bare.routines.get(&0x0060), Some(&TABLE_ENTRY));
        let jumps: u64 = lv.cpus[0]
            .edges
            .iter()
            .filter(|((_, to, k), _)| *to == 0x0050 && *k == EdgeKind::Indirect)
            .map(|(_, s)| s.count)
            .sum();
        assert!(jumps > 0);
        let pick = Pick {
            addrs: &[(None, 0x0052), (Some(0), 0x0065), (None, 0x0042)],
            cpu: Some(0),
            ..Pick::default()
        };
        let (text, json) = listing(&set, Some(&lv), &pick);
        assert!(
            text.contains(&format!(
                "; main $0050, jp (..) target, chip program, entered {jumps} times"
            )),
            "{text}"
        );
        assert!(
            text.contains("; main $0060, jump table entry, chip program, entered 0 times"),
            "{text}"
        );
        assert!(text.contains("0052  32 01 E0"), "{text}");
        let rows = json["routines"].as_array().unwrap();
        assert_eq!(rows.len(), 2, "{json}");
        assert_eq!(rows[0]["entered"], jumps);
        assert_eq!(json["not_in_code_map"], json!(["$0042"]));
    }
}
