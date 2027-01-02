//! The runtime protocol (`gp_runtime::Runtime`) for an arcade original:
//! the time, state and observe operations over a [`Mcr`].
//!
//! An `InputFrame`'s `buttons` low byte holds the controls, bits 0 to 6
//! coin, start, right, left, down, up and tap ([`Controls::from_bits`]);
//! the higher bytes, axes and the reset button are refused, since the
//! board has none of them.
//!
//! Selectors (docs/runtime-protocol.md has the grammar):
//!
//! | Selector | What it reads |
//! |---|---|
//! | `frame` | Frames run since power-on |
//! | `ram[A]` | The main CPU's address space at `A` (0 to 0xFFFF) as the CPU reads it, without side effects: work RAM at 0xE000, sprite RAM at 0xE800, video RAM at 0xF000, the program below |
//! | `bus[A]` | The same read as `ram[A]`, under the name the NES gives its CPU's address space |
//! | `sound_ram[A]` | The SSIO board's 1 KB of RAM, by offset (its Z80 sees it at 0x8000) |
//! | `palette[A]` | The 128 bytes of palette RAM, which the main CPU only writes (at 0xF800) |
//! | `ports[N]` | The five input ports as the game read them in the last frame |
//! | `cpu.pc`, `sound_cpu.pc` | The two Z80s' program counters |
//!
//! The canonical state is the machine's snapshot ([`Mcr::snapshot`]):
//! both CPUs, the timers, every RAM and the last frame's picture. Its hash
//! is [`Mcr::state_hash`]. Each frame stepped gives one `frame` event
//! with a `polled` flag, false on a frame where the game didn't read its
//! inputs. With `set("ay_events", true)` it also gives an `ay-write` event
//! for each AY register the sound CPU wrote in the frame, in order, with
//! `chip`, `reg` and `value`: the original's side of a sound measure, as
//! gp-nes's `apu-write` events are for the NES. A model has no AY hook
//! yet, so nothing compares them. With `set("latch_events", true)` it gives
//! a `latch-write` event for each byte the main CPU wrote to the sound
//! board's latches in the frame, in order, with `latch` (0 to 3) and
//! `value`: the sound requests, which a model's hooks make as
//! `sound-request` events (gp_sim::Ext::sound_requests) and the lockstep
//! holds to these.

use gp_runtime::select::{Condition, Index, Selector, hex};
use gp_runtime::{
    Capabilities, Entry, Event, InputFrame, LoadNote, PatchResult, Rect, Runtime, Until, Value,
    input_at,
};

use crate::{Board, Controls, Romset};

/// The kind of the events that carry the AY writes.
pub const AY_KIND: &str = "ay-write";

/// The kind of the events that carry the main CPU's sound latch writes.
pub const LATCH_KIND: &str = "latch-write";

/// An arcade board behind the runtime protocol.
#[derive(Clone)]
pub struct ArcadeRuntime {
    mcr: Box<dyn Board>,
    /// Whether a step gives `ay-write` events.
    ay_events: bool,
    /// Whether a step gives `latch-write` events.
    latch_events: bool,
}

impl ArcadeRuntime {
    /// Powers the set on.
    pub fn load(rom: &Romset) -> Self {
        Self::new(crate::board::power_on(rom))
    }

    /// Powers on the set in a MAME zip's bytes.
    pub fn load_zip(zip: &[u8]) -> Result<Self, String> {
        Ok(Self::load(
            &Romset::from_zip(zip).map_err(|e| e.to_string())?,
        ))
    }

    /// Wraps a machine already running, such as one restored from a start.
    pub fn new(mcr: Box<dyn Board>) -> Self {
        Self {
            mcr,
            ay_events: false,
            latch_events: false,
        }
    }

    pub fn mcr(&self) -> &dyn Board {
        &*self.mcr
    }

    /// The machine, for a caller that steps it watched (its trace or
    /// access log on), as gp-cli's covered steps do.
    pub fn mcr_mut(&mut self) -> &mut dyn Board {
        &mut *self.mcr
    }

    pub fn into_mcr(self) -> Box<dyn Board> {
        self.mcr
    }

    /// Runs one frame and returns whether the game read its inputs.
    pub fn advance(&mut self, input: &InputFrame) -> Result<bool, String> {
        if input.is_analog() {
            return Err("the arcade board has no analog axes and no pointer".into());
        }
        if input.reset {
            return Err("the arcade board's reset isn't modelled".into());
        }
        if input.buttons > 0x7f {
            return Err(format!(
                "buttons {:#x}: the arcade board reads bits 0 to 6 only (coin, start, right, left, down, up, tap)",
                input.buttons
            ));
        }
        self.mcr.step(Controls::from_bits(input.buttons));
        Ok(self.mcr.polled())
    }

    fn step_frame(&mut self, input: &InputFrame) -> Result<Vec<Event>, String> {
        let polled = self.advance(input)?;
        let frame = self.mcr.frame();
        let mut events = vec![Event {
            frame,
            kind: "frame".into(),
            entity: None,
            data: vec![Entry {
                path: "polled".into(),
                value: Value::Flag(polled),
            }],
        }];
        if self.ay_events {
            let int = |path: &str, v: u8| Entry {
                path: path.into(),
                value: Value::Int(i64::from(v)),
            };
            events.extend(
                self.mcr
                    .ay_registers_written()
                    .iter()
                    .map(|&(chip, reg, value)| Event {
                        frame,
                        kind: AY_KIND.into(),
                        entity: None,
                        data: vec![int("chip", chip), int("reg", reg), int("value", value)],
                    }),
            );
        }
        if self.latch_events {
            let int = |path: &str, v: u8| Entry {
                path: path.into(),
                value: Value::Int(i64::from(v)),
            };
            events.extend(
                self.mcr
                    .take_latch_log()
                    .into_iter()
                    .map(|(_, latch, value)| Event {
                        frame,
                        kind: LATCH_KIND.into(),
                        entity: None,
                        data: vec![int("latch", latch), int("value", value)],
                    }),
            );
        }
        Ok(events)
    }

    /// Reads a parsed selector.
    pub fn read(&self, sel: &Selector) -> Result<Vec<Entry>, String> {
        read_board(&*self.mcr, sel)
    }

    fn holds(&self, cond: &Condition) -> Result<bool, String> {
        holds_on(&*self.mcr, cond)
    }
}

/// Whether `cond` holds on the board as it stands, its selectors read as
/// [`read_board`] reads them: what `run_until` stops on, and the goal
/// a game's auto-player's `--until` plays to.
pub fn holds_on(t: &dyn Board, cond: &Condition) -> Result<bool, String> {
    cond.eval(&mut |sel| read_one(t, sel))
}

fn read_one(t: &dyn Board, sel: &Selector) -> Result<i64, String> {
    match read_board(t, sel)?.as_slice() {
        [Entry { value, .. }] => value
            .as_int()
            .ok_or_else(|| format!("{sel} isn't a number")),
        many => Err(format!(
            "{sel} names {} values; a condition needs exactly one",
            many.len()
        )),
    }
}

/// Reads a parsed selector on the board ([`ArcadeRuntime::read`]).
pub fn read_board(t: &dyn Board, sel: &Selector) -> Result<Vec<Entry>, String> {
    {
        let name = sel.name();
        let index = sel.last_index()?;
        let int = |path: String, v: i64| Entry {
            path,
            value: Value::Int(v),
        };
        match (name.as_str(), index) {
            ("frame", None) => Ok(vec![int(name, t.frame() as i64)]),
            // The board has no mapper: the main CPU's address space is the
            // one read, by either name.
            ("ram" | "bus", Some(index)) => Ok(range(&name, index, 0x1_0000)?
                .map(|a| {
                    int(
                        format!("{name}[{}]", hex(a as i64)),
                        t.peek(a as u16).into(),
                    )
                })
                .collect()),
            ("sound_ram", Some(index)) => indexed(&name, index, t.sound_ram()),
            ("palette", Some(index)) => indexed(&name, index, t.palette_ram()),
            ("ports", Some(index)) => indexed(&name, index, &t.ports()),
            ("cpu.pc", None) => Ok(vec![int(name, t.cpu_pc(0).into())]),
            ("sound_cpu.pc", None) => Ok(vec![int(name, t.cpu_pc(1).into())]),
            ("ram" | "bus" | "sound_ram" | "palette" | "ports", None) => Err(format!(
                "{name} takes an index: one ({name}[0x10]), a range ({name}[0..16]) or all ({name}[*])"
            )),
            _ => Err(format!(
                "no selector {sel} on the arcade board: frame, ram[...] (or bus[...], the same read), sound_ram[...], palette[...], ports[...], cpu.pc and sound_cpu.pc"
            )),
        }
    }
}

/// Answers `sel` from a RAM record (the oracle's layout, a board's
/// [`Board::ram_record`]) alone, as [`ArcadeRuntime::read`] would on the
/// machine that made it; the record's size tells the board. An MCR
/// board's answers `ram[...]` (or `bus[...]`) from 0xE000 up,
/// `sound_ram[...]` and `palette[...]`; the TKG-04 board's answers `ram[...]`
/// and `bus[...]` in its work, sprite and video RAM (0x6000 to 0x6BFF and
/// 0x7000 to 0x77FF). `None` for a selector the record can't answer (the
/// program, the ports, the CPUs, the latches), which a score tape keeps
/// by selector instead.
pub fn read_record(record: &[u8], sel: &Selector) -> Option<Result<Vec<Entry>, String>> {
    let mcr = record.len() == crate::mcr::RAM_RECORD;
    if !mcr && record.len() != crate::dkong::RAM_RECORD {
        return None;
    }
    let index = match sel.last_index() {
        Err(e) => return Some(Err(e)),
        Ok(None) => return None,
        Ok(Some(i)) => i,
    };
    let name = sel.name();
    match name.as_str() {
        "sound_ram" if mcr => Some(indexed("sound_ram", index, &record[4736..])),
        "palette" if mcr => Some(indexed("palette", index, &record[4608..4736])),
        "ram" | "bus" => {
            let r = match range(&name, index, 0x1_0000) {
                Ok(r) => r,
                Err(e) => return Some(Err(e)),
            };
            // The whole range, or the record doesn't answer.
            let bytes: Option<Vec<u8>> = r.clone().map(|a| record_byte(record, a as u16)).collect();
            Some(Ok(r
                .zip(bytes?)
                .map(|(a, b)| Entry {
                    path: format!("{name}[{}]", hex(a as i64)),
                    value: Value::Int(b.into()),
                })
                .collect()))
        }
        _ => None,
    }
}

/// `ram[addr]` read from a RAM record as [`read_record`] reads it, without
/// a selector: None where `read_record` gives None (a record of no
/// board's size, or an address the record doesn't hold).
pub fn record_byte(record: &[u8], addr: u16) -> Option<u8> {
    let a = usize::from(addr);
    if record.len() == crate::mcr::RAM_RECORD {
        // Board::main_read for 0xE000 up.
        return (addr >= 0xe000).then(|| match a {
            0xe000..=0xe7ff => record[a & 0x7ff],
            0xe800..=0xebff => record[2048 + (a & 0x1ff)],
            0xf000..=0xf7ff => record[2560 + (a & 0x7ff)],
            _ => 0xff,
        });
    }
    if record.len() == crate::dkong::RAM_RECORD {
        return match a {
            0x6000..=0x6bff => Some(record[a - 0x6000]),
            0x7000..=0x77ff => Some(record[0xc00 + a - 0x7000]),
            _ => None,
        };
    }
    None
}

/// Whether a RAM record of `len` bytes holds `addr`: what [`record_byte`]
/// answers, before there is a record to ask.
pub fn record_holds(len: usize, addr: u16) -> bool {
    if len == crate::dkong::RAM_RECORD {
        matches!(addr, 0x6000..=0x6bff | 0x7000..=0x77ff)
    } else {
        len == crate::mcr::RAM_RECORD && addr >= 0xe000
    }
}

/// The positions an index selects in a memory of `len` bytes.
fn range(name: &str, index: Index, len: usize) -> Result<std::ops::Range<usize>, String> {
    let outside = || {
        format!(
            "{name} has {len} bytes, indexed 0 to {}",
            hex(len as i64 - 1)
        )
    };
    let (start, end) = match index {
        Index::At(i) => (i, i.checked_add(1).ok_or_else(outside)?),
        Index::Range(a, b) => (a, b),
        Index::All => (0, len as i64),
    };
    if start >= end {
        return Err(format!(
            "{name}[{}..{}] selects nothing",
            hex(start),
            hex(end)
        ));
    }
    match (usize::try_from(start), usize::try_from(end)) {
        (Ok(start), Ok(end)) if end <= len => Ok(start..end),
        _ => Err(outside()),
    }
}

fn indexed(name: &str, index: Index, bytes: &[u8]) -> Result<Vec<Entry>, String> {
    let r = range(name, index, bytes.len())?;
    Ok(bytes[r.clone()]
        .iter()
        .zip(r)
        .map(|(b, i)| Entry {
            path: format!("{name}[{}]", hex(i as i64)),
            value: Value::Int((*b).into()),
        })
        .collect())
}

impl Runtime for ArcadeRuntime {
    fn capabilities(&self) -> Capabilities {
        Capabilities::SNAPSHOT.union(Capabilities::FORK)
    }

    fn step(&mut self, inputs: &[InputFrame]) -> Result<Vec<Event>, String> {
        let mut events = Vec::with_capacity(inputs.len());
        for input in inputs {
            events.extend(self.step_frame(input)?);
        }
        Ok(events)
    }

    fn run_until(
        &mut self,
        condition: &str,
        inputs: &[InputFrame],
        max_frames: u32,
    ) -> Result<Until, String> {
        let cond = Condition::parse(condition)?;
        let mut events = Vec::new();
        if self.holds(&cond)? {
            return Ok(Until { met: true, events });
        }
        for i in 0..max_frames as usize {
            events.extend(self.step_frame(&input_at(inputs, i))?);
            if self.holds(&cond)? {
                return Ok(Until { met: true, events });
            }
        }
        Ok(Until { met: false, events })
    }

    fn frame(&self) -> u64 {
        self.mcr.frame()
    }

    fn snapshot(&self) -> Vec<u8> {
        self.mcr.snapshot()
    }

    fn restore(&mut self, snap: &[u8]) -> Result<(), String> {
        self.mcr.restore(snap)
    }

    fn fork(&self) -> Self {
        self.clone()
    }

    fn canonical_state(&self) -> Vec<u8> {
        self.mcr.snapshot()
    }

    fn state_hash(&self) -> u64 {
        self.mcr.state_hash()
    }

    /// Refused: the board has no model state to load.
    fn load_state(&mut self, _state: &[u8]) -> Result<Vec<LoadNote>, String> {
        Err("gp-arcade runs the original, which has no model state to load; restore takes its snapshots".into())
    }

    fn query(&self, selector: &str) -> Result<Vec<Entry>, String> {
        // One RAM byte, the read a comparison makes most, answered without
        // a parsed selector: the same entry `read_board` gives.
        if let Some(addr) = gp_runtime::select::canonical_ram(selector) {
            return Ok(vec![Entry {
                path: selector.to_owned(),
                value: Value::Int(self.mcr.peek(addr).into()),
            }]);
        }
        self.read(&Selector::parse(selector)?)
    }

    fn sample(
        &mut self,
        selectors: &[String],
        inputs: &[InputFrame],
        frames: u32,
    ) -> Result<Vec<Vec<Entry>>, String> {
        let parsed = selectors
            .iter()
            .map(|s| Selector::parse(s))
            .collect::<Result<Vec<_>, _>>()?;
        let mut rows = Vec::with_capacity(frames as usize);
        for i in 0..frames as usize {
            self.step_frame(&input_at(inputs, i))?;
            let mut row = Vec::new();
            for sel in &parsed {
                row.extend(self.read(sel)?);
            }
            rows.push(row);
        }
        Ok(rows)
    }

    /// The original has no entities: a state mapping names them.
    fn entities_at(&self, _area: Rect) -> Vec<u64> {
        Vec::new()
    }

    fn patch(&mut self, _model_diff: &str) -> PatchResult {
        PatchResult::Rejected("the original game can't be patched".into())
    }

    fn set(&mut self, p: &str, v: Value) -> Result<(), String> {
        match (p, v) {
            ("ay_events", Value::Flag(on)) => {
                self.ay_events = on;
                Ok(())
            }
            ("latch_events", Value::Flag(on)) => {
                self.latch_events = on;
                self.mcr.set_latch_log(on);
                Ok(())
            }
            _ => Err(format!(
                "{p}: gp-arcade sets only ay_events and latch_events (on or off); the original runs as it is"
            )),
        }
    }

    fn explain(&self, _p: &str) -> Vec<String> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testrom::looping;

    #[test]
    fn steps_reads_and_snapshots() {
        let mut rt = ArcadeRuntime::load(&looping());
        let ev = rt
            .step(&[InputFrame::default(), InputFrame::default()])
            .unwrap();
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[1].frame, 2);
        assert_eq!(ev[1].data[0].value, Value::Flag(false));
        assert_eq!(rt.frame(), 2);
        assert_eq!(rt.query("frame").unwrap()[0].value, Value::Int(2));
        // The program's first byte, through the main CPU's address space.
        assert_eq!(rt.query("ram[0]").unwrap()[0].value, Value::Int(0x18));
        assert_eq!(rt.query("ram[0xe000..0xe004]").unwrap().len(), 4);
        assert_eq!(rt.query("sound_ram[*]").unwrap().len(), 0x400);
        assert!(rt.query("ram").is_err());
        assert!(rt.query("oam[0]").is_err());
        let snap = rt.snapshot();
        let h = rt.state_hash();
        let mut other = rt.fork();
        other.step(&[InputFrame::default()]).unwrap();
        assert_ne!(other.state_hash(), h);
        other.restore(&snap).unwrap();
        assert_eq!(other.state_hash(), h);
        assert_eq!(other.canonical_state(), rt.canonical_state());
        let until = rt.run_until("frame >= 5", &[], 10).unwrap();
        assert!(until.met);
        assert_eq!(rt.frame(), 5);
    }

    /// `bus[...]` reads the main CPU's address space, as `ram[...]` does on
    /// this board, so a selector written for the NES reads the same here.
    #[test]
    fn bus_reads_the_address_space_as_ram_does() {
        let mut rt = ArcadeRuntime::load(&looping());
        rt.step(&vec![InputFrame::default(); 3]).unwrap();
        let bus = rt.query("bus[0..4]").unwrap();
        let ram = rt.query("ram[0..4]").unwrap();
        assert_eq!(bus.len(), 4);
        assert_eq!(bus[0].path, "bus[0x0000]");
        assert_eq!(bus[0].value, Value::Int(0x18));
        let values = |e: &[Entry]| e.iter().map(|e| e.value.clone()).collect::<Vec<_>>();
        assert_eq!(values(&bus), values(&ram));
        assert_eq!(
            rt.query("bus[0xe000..0xe004]").unwrap().len(),
            rt.query("ram[0xe000..0xe004]").unwrap().len()
        );
        assert!(rt.query("bus").is_err());
    }

    #[test]
    fn refuses_what_the_board_has_not() {
        let mut rt = ArcadeRuntime::load(&looping());
        let pad2 = InputFrame::pads([0, 1, 0, 0]);
        assert!(rt.step(&[pad2]).is_err());
        let reset = InputFrame {
            reset: true,
            ..InputFrame::default()
        };
        assert!(rt.step(&[reset]).is_err());
        assert!(rt.load_state(&[]).is_err());
    }

    /// `ay_events` turns the AY write events on; with a made-up set whose
    /// sound program writes the AYs, the sound board's writes come out as
    /// events.
    #[test]
    fn ay_events_carry_the_sound_cpus_writes() {
        let mut rt = ArcadeRuntime::load(&looping());
        assert!(rt.set("ay_events", Value::Flag(true)).is_ok());
        assert!(rt.set("volume", Value::Int(3)).is_err());
        let rom = crate::testrom::sounding();
        let mut rt = ArcadeRuntime::load(&rom);
        rt.set("ay_events", Value::Flag(true)).unwrap();
        let ev = rt.step(&vec![InputFrame::default(); 30]).unwrap();
        let ay: Vec<&Event> = ev.iter().filter(|e| e.kind == AY_KIND).collect();
        assert!(!ay.is_empty());
        assert_eq!(ay[0].data[0].path, "chip");
    }

    /// `latch_events` gives the main CPU's latch writes as events, as the
    /// latch log has them (a made-up set that asks for sounds).
    #[test]
    fn latch_events_carry_the_main_cpus_latch_writes() {
        let rom = crate::testrom::sounding();
        let mut logged = crate::Mcr::power_on(&rom);
        logged.set_latch_log(true);
        let mut rt = ArcadeRuntime::load(&rom);
        rt.set("latch_events", Value::Flag(true)).unwrap();
        let mut seen = 0;
        for _ in 0..30 {
            logged.step(Controls::default());
            let want: Vec<(i64, i64)> = logged
                .take_latch_log()
                .into_iter()
                .map(|(_, l, v)| (l.into(), v.into()))
                .collect();
            let ev = rt.step(&[InputFrame::default()]).unwrap();
            let got: Vec<(i64, i64)> = ev
                .iter()
                .filter(|e| e.kind == LATCH_KIND)
                .map(|e| {
                    assert_eq!(e.data[0].path, "latch");
                    (
                        e.data[0].value.as_int().unwrap(),
                        e.data[1].value.as_int().unwrap(),
                    )
                })
                .collect();
            assert_eq!(got, want);
            seen += got.len();
        }
        assert!(seen > 0);
        rt.set("latch_events", Value::Flag(false)).unwrap();
        let ev = rt.step(&vec![InputFrame::default(); 10]).unwrap();
        assert!(ev.iter().all(|e| e.kind != LATCH_KIND));
    }

    /// A RAM record answers what the machine answers, for the parts it
    /// holds, and nothing else.
    #[test]
    fn a_ram_record_answers_as_the_machine() {
        let mut rt = ArcadeRuntime::load(&looping());
        rt.step(&vec![InputFrame::default(); 3]).unwrap();
        let rec = rt.mcr().ram_record();
        for sel in [
            "ram[0xe000..0xe010]",
            "ram[0xe9f0..0xec10]",
            "ram[0xf7f0..0xf810]",
            "sound_ram[0..8]",
            "palette[*]",
        ] {
            let s = Selector::parse(sel).unwrap();
            assert_eq!(read_record(&rec, &s).unwrap(), rt.read(&s), "{sel}");
        }
        let bus = Selector::parse("bus[0xe000..0xe010]").unwrap();
        assert_eq!(
            read_record(&rec, &bus).unwrap(),
            rt.read(&bus),
            "bus[0xe000..0xe010]"
        );
        for sel in ["ram[0x100]", "bus[0x100]", "ports[0]", "cpu.pc", "frame"] {
            assert!(
                read_record(&rec, &Selector::parse(sel).unwrap()).is_none(),
                "{sel}"
            );
        }
    }

    /// A RAM byte asked as `ram_text` writes it answers as the parsed
    /// selector does, at every address; and a RAM record's byte reads as
    /// `read_record` reads it.
    #[test]
    fn a_ram_byte_answers_as_the_parsed_selector_does() {
        let mut rt = ArcadeRuntime::load(&looping());
        rt.step(&vec![InputFrame::default(); 3]).unwrap();
        for addr in 0..=u16::MAX {
            let text = gp_runtime::select::ram_text(addr);
            assert_eq!(rt.query(&text), rt.read(&Selector::ram(addr)), "{}", &*text);
        }
        // A made-up record: each byte its offset's low bits.
        let record: Vec<u8> = (0..crate::mcr::RAM_RECORD).map(|i| (i * 7) as u8).collect();
        for addr in 0..=u16::MAX {
            let by_sel = read_record(&record, &Selector::ram(addr))
                .map(|r| r.map(|e| e[0].value.as_int().unwrap() as u8));
            assert_eq!(record_byte(&record, addr).map(Ok), by_sel, "{addr:#06x}");
        }
        assert_eq!(record_byte(&record[1..], 0xe000), None);
        // The TKG-04 board's record, told by its size.
        let record: Vec<u8> = (0..crate::dkong::RAM_RECORD)
            .map(|i| (i * 5) as u8)
            .collect();
        for addr in 0..=u16::MAX {
            let by_sel = read_record(&record, &Selector::ram(addr))
                .map(|r| r.map(|e| e[0].value.as_int().unwrap() as u8));
            assert_eq!(record_byte(&record, addr).map(Ok), by_sel, "{addr:#06x}");
            assert_eq!(
                record_byte(&record, addr).is_some(),
                record_holds(record.len(), addr)
            );
        }
        assert_eq!(record_byte(&record, 0x6000), Some(record[0]));
        assert_eq!(record_byte(&record, 0x7000), Some(record[0xc00]));
        assert_eq!(record_byte(&record, 0x77ff), Some(record[0x13ff]));
        assert_eq!(record_byte(&record, 0x6c00), None);
        assert_eq!(record_byte(&record, 0xe000), None);
        assert!(!record_holds(crate::mcr::RAM_RECORD, 0x6018));
        assert!(record_holds(crate::mcr::RAM_RECORD, 0xe000));
        assert!(!record_holds(7, 0xe000));
    }
}
