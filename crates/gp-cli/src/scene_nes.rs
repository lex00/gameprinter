//! The iNES side of `gp scene find` and `gp scene check`: a clip's window
//! on the NES console as a [`Trace`] of its 6502, the same frame-by-frame
//! runs the arcade's Z80 reader makes. The console is run as `gp code
//! listing --writes` runs it (gp_nes's `step_with`, which sees the console
//! before each instruction), and each instruction is read as
//! gp-events' footprint and `gp draws find` read it: its effective address
//! by `footprint::target`, a branch's way by the flags, an interrupt by
//! the bus's `interrupt_taken`.
//!
//! [`runs_6502`] is the reading of one instruction: its call, return or
//! branch, and the byte it writes with where the value came from, by the
//! loads into A, X and Y before it in the frame. Its tests read made-up
//! instructions.

use anyhow::Result;
use gp_events::footprint::{target, writes_memory};
use gp_evidence::input_log::InputFrame;
use tetanes_core::cpu::instr::{AddrMode, Instr};
use tetanes_core::cpu::{Cpu, Status};
use tetanes_core::debug::FrameKind;

use crate::scene_find::{From, Op, Run, Trace};

/// One 6502 instruction as it was about to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Insn6502 {
    pub pc: u16,
    pub instr: Instr,
    pub mode: AddrMode,
    /// The address it reads or writes, or a `JSR`'s target.
    pub target: Option<u16>,
    /// A conditional branch's way.
    pub taken: Option<bool>,
    /// An interrupt was taken just before it: it is the handler's first.
    pub interrupt: bool,
}

/// Where A, X and Y's values came from, as far as the frame's loads say.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Regs6502 {
    a: Option<From>,
    x: Option<From>,
    y: Option<From>,
}

/// Where a byte read at `a` came from: the program (at $8000 and up) or
/// RAM.
fn from_mem(a: u16) -> From {
    if a >= 0x8000 {
        From::Rom(a)
    } else {
        From::Ram(a)
    }
}

/// The runs of one instruction but its write's value, and the write it
/// makes (its address and where the value came from), which the caller
/// reads once the instruction has run.
pub(crate) fn runs_6502(i: &Insn6502, regs: &mut Regs6502) -> (Vec<Run>, Option<(u16, From)>) {
    let pc = i.pc;
    let mut out = Vec::new();
    if i.interrupt {
        *regs = Regs6502::default();
        out.push(Run {
            pc,
            op: Op::Call(pc),
        });
    }
    let loaded = || {
        if i.mode == AddrMode::IMM {
            Some(From::Rom(pc.wrapping_add(1)))
        } else {
            i.target.map(from_mem)
        }
    };
    let mut write = None;
    match i.instr {
        Instr::JSR => {
            *regs = Regs6502::default();
            if let Some(t) = i.target {
                out.push(Run {
                    pc,
                    op: Op::Call(t),
                });
            }
        }
        Instr::RTS | Instr::RTI => {
            *regs = Regs6502::default();
            out.push(Run { pc, op: Op::Return });
        }
        Instr::BCC
        | Instr::BCS
        | Instr::BEQ
        | Instr::BMI
        | Instr::BNE
        | Instr::BPL
        | Instr::BVC
        | Instr::BVS => out.push(Run {
            pc,
            op: Op::Branch(i.taken.unwrap_or(false)),
        }),
        Instr::LDA => regs.a = loaded(),
        Instr::LDX => regs.x = loaded(),
        Instr::LDY => regs.y = loaded(),
        Instr::LAX => (regs.a, regs.x) = (loaded(), loaded()),
        Instr::TAX => regs.x = regs.a,
        Instr::TAY => regs.y = regs.a,
        Instr::TXA => regs.a = regs.x,
        Instr::TYA => regs.a = regs.y,
        Instr::INX | Instr::DEX | Instr::TSX => regs.x = None,
        Instr::INY | Instr::DEY => regs.y = None,
        Instr::STA => write = Some(regs.a.unwrap_or(From::Unknown)),
        Instr::STX => write = Some(regs.x.unwrap_or(From::Unknown)),
        Instr::STY => write = Some(regs.y.unwrap_or(From::Unknown)),
        Instr::INC => write = Some(From::Add(1)),
        Instr::DEC => write = Some(From::Add(-1)),
        // Compares, flags, jumps, pushes and the like leave the registers.
        Instr::CMP
        | Instr::CPX
        | Instr::CPY
        | Instr::BIT
        | Instr::NOP
        | Instr::CLC
        | Instr::SEC
        | Instr::CLD
        | Instr::SED
        | Instr::CLI
        | Instr::SEI
        | Instr::CLV
        | Instr::JMP
        | Instr::PHA
        | Instr::PHP
        | Instr::PLP
        | Instr::TXS => {}
        // Arithmetic on A, a pull into it and the rest lose A; a write of
        // memory they make is of a value not followed.
        _ => {
            regs.a = None;
            if writes_memory(i.instr, i.mode) {
                write = Some(From::Unknown);
            }
        }
    }
    let write = match (write, i.target) {
        (Some(from), Some(t)) if writes_memory(i.instr, i.mode) => Some((t, from)),
        _ => None,
    };
    (out, write)
}

fn branch_taken(instr: Instr, p: Status) -> Option<bool> {
    Some(match instr {
        Instr::BEQ => p.contains(Status::Z),
        Instr::BNE => !p.contains(Status::Z),
        Instr::BMI => p.contains(Status::N),
        Instr::BPL => !p.contains(Status::N),
        Instr::BCS => p.contains(Status::C),
        Instr::BCC => !p.contains(Status::C),
        Instr::BVS => p.contains(Status::V),
        Instr::BVC => !p.contains(Status::V),
        _ => return None,
    })
}

/// Memory as a frame left it, read by address.
type Peek = Box<dyn Fn(u16) -> u8>;

/// The window `first..=last` of one clip's input on the NES console, as a
/// [`Trace`] of its 6502 from `before` frames before the window, and the
/// memory as the frame before the window left it (the slots' IDs as the
/// scene begins), as a reader of an address.
pub(crate) fn nes_trace(
    rom: &[u8],
    power_on: gp_evidence::manifest::PowerOn,
    inputs: &[InputFrame],
    (first, last): (u64, u64),
    before: u64,
) -> Result<(Trace, Peek)> {
    let feed = |i: &InputFrame| InputFrame {
        polled: true,
        pads: i.pads,
        reset: i.reset,
        analog: i.analog,
    };
    if (inputs.len() as u64) < last {
        anyhow::bail!(
            "the clip has {} frames: the window ends past it",
            inputs.len()
        );
    }
    let mut nes = gp_nes::Nes::power_on(rom, power_on)?;
    nes.set_video(false);
    let from = first.saturating_sub(before).max(1);
    for i in &inputs[..(from - 1) as usize] {
        nes.step(feed(i))?;
    }
    // Stale until the next interrupt.
    nes.bus_mut_for_observers().interrupt_taken = None;
    let mut trace = Trace {
        first: from,
        window: first,
        frames: Vec::new(),
    };
    let mut at_start: Option<Vec<u8>> = None;
    for n in from..=last {
        if n == first {
            at_start = Some((0..=0x7FFFu16).map(|a| nes.peek(a)).collect());
        }
        // A frame starts with no register followed, as a Z80 trace's does.
        let mut regs = Regs6502::default();
        let mut runs: Vec<Run> = Vec::new();
        let mut pending: Option<(u16, u16, From)> = None;
        nes.step_with(feed(&inputs[(n - 1) as usize]), |bus| {
            if let Some((pc, addr, from)) = pending.take() {
                runs.push(Run {
                    pc,
                    op: Op::Write {
                        addr,
                        value: bus.peek(addr),
                        from,
                    },
                });
            }
            let interrupt = matches!(
                bus.interrupt_taken.take(),
                Some(FrameKind::Nmi | FrameKind::Irq)
            );
            let pc = bus.cpu.pc;
            let r = Cpu::INSTR_REF[usize::from(bus.peek(pc))];
            let t = if r.instr == Instr::JSR {
                Some(u16::from_le_bytes([
                    bus.peek(pc.wrapping_add(1)),
                    bus.peek(pc.wrapping_add(2)),
                ]))
            } else {
                target(bus, pc, r.instr, r.addr_mode)
            };
            let i = Insn6502 {
                pc,
                instr: r.instr,
                mode: r.addr_mode,
                target: t,
                taken: branch_taken(r.instr, bus.cpu.status),
                interrupt,
            };
            let (mut more, write) = runs_6502(&i, &mut regs);
            runs.append(&mut more);
            pending = write.map(|(addr, from)| (pc, addr, from));
        })?;
        if let Some((pc, addr, from)) = pending.take() {
            runs.push(Run {
                pc,
                op: Op::Write {
                    addr,
                    value: nes.peek(addr),
                    from,
                },
            });
        }
        trace.frames.push(runs);
    }
    let mem = at_start.unwrap_or_default();
    Ok((
        trace,
        Box::new(move |a: u16| mem.get(usize::from(a)).copied().unwrap_or(0)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn insn(pc: u16, instr: Instr, mode: AddrMode, target: Option<u16>) -> Insn6502 {
        Insn6502 {
            pc,
            instr,
            mode,
            target,
            taken: None,
            interrupt: false,
        }
    }

    /// A made-up scene routine: an immediate into a slot's x, a copy of
    /// that x into another slot's through X, a count down and its branch,
    /// and a row of a table in the program.
    #[test]
    fn scene_nes_reads_where_each_written_value_came_from() {
        let mut regs = Regs6502::default();
        let mut write = |i: Insn6502| runs_6502(&i, &mut regs);
        // LDA #$10 ; STA $0300
        assert_eq!(write(insn(0xC40A, Instr::LDA, AddrMode::IMM, None)).1, None);
        let (_, w) = write(insn(0xC40C, Instr::STA, AddrMode::ABS, Some(0x0300)));
        assert_eq!(w, Some((0x0300, From::Rom(0xC40B))));
        // LDX $0300 ; STX $0310
        write(insn(0xC40F, Instr::LDX, AddrMode::ABS, Some(0x0300)));
        let (_, w) = write(insn(0xC412, Instr::STX, AddrMode::ABS, Some(0x0310)));
        assert_eq!(w, Some((0x0310, From::Ram(0x0300))));
        // LDA $D200,Y ; TAY ; STY $0301: a row of a table, through Y.
        write(insn(0xC415, Instr::LDA, AddrMode::ABY, Some(0xD203)));
        write(insn(0xC418, Instr::TAY, AddrMode::IMP, None));
        let (_, w) = write(insn(0xC419, Instr::STY, AddrMode::ZP0, Some(0x0001)));
        assert_eq!(w, Some((0x0001, From::Rom(0xD203))));
        // DEC $40 ; BNE: the count and its branch.
        let (_, w) = write(insn(0xC41B, Instr::DEC, AddrMode::ZP0, Some(0x0040)));
        assert_eq!(w, Some((0x0040, From::Add(-1))));
        let mut b = insn(0xC41D, Instr::BNE, AddrMode::REL, Some(0xC430));
        b.taken = Some(true);
        let (runs, _) = write(b);
        assert_eq!(runs[0].op, Op::Branch(true));
        // ADC loses A; a store of it is a value not followed.
        write(insn(0xC41F, Instr::ADC, AddrMode::IMM, None));
        let (_, w) = write(insn(0xC421, Instr::STA, AddrMode::ABS, Some(0x0302)));
        assert_eq!(w, Some((0x0302, From::Unknown)));
        // A call, a return, and an interrupt's handler.
        let (runs, _) = write(insn(0xC424, Instr::JSR, AddrMode::ABS, Some(0xC500)));
        assert_eq!(runs[0].op, Op::Call(0xC500));
        let (runs, _) = write(insn(0xC500, Instr::RTS, AddrMode::IMP, None));
        assert_eq!(runs[0].op, Op::Return);
        let mut nmi = insn(0xC000, Instr::PHA, AddrMode::IMP, None);
        nmi.interrupt = true;
        let (runs, w) = write(nmi);
        assert_eq!(runs[0].op, Op::Call(0xC000));
        assert_eq!(w, None);
    }

    /// A made-up iNES image (NROM, 16 KB of program at $C000): the reset
    /// turns the NMI on over and over; the NMI calls a scene routine that
    /// puts an immediate in $0300 and counts $0301 up.
    fn made_up_rom() -> Vec<u8> {
        let mut prg = vec![0xEAu8; 0x4000];
        let mut put = |at: u16, bytes: &[u8]| {
            let o = usize::from(at - 0xC000);
            prg[o..o + bytes.len()].copy_from_slice(bytes);
        };
        // SEI ; LDA #$80 ; STA $2000 ; JMP $C001
        put(
            0xC000,
            &[0x78, 0xA9, 0x80, 0x8D, 0x00, 0x20, 0x4C, 0x01, 0xC0],
        );
        // NMI: JSR $C020 ; RTI
        put(0xC010, &[0x20, 0x20, 0xC0, 0x40]);
        // LDA #$10 ; STA $0300 ; INC $0301 ; RTS
        put(
            0xC020,
            &[0xA9, 0x10, 0x8D, 0x00, 0x03, 0xEE, 0x01, 0x03, 0x60],
        );
        put(0xFFFA, &[0x10, 0xC0, 0x00, 0xC0, 0x00, 0xC0]);
        let mut rom = b"NES\x1a\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
        rom.extend(prg);
        rom.extend(vec![0u8; 0x2000]);
        rom
    }

    #[test]
    fn scene_nes_traces_a_made_up_rom_s_nmi_and_its_writes() {
        let rom = made_up_rom();
        let inputs = vec![InputFrame::default(); 10];
        let (t, peek) = nes_trace(
            &rom,
            gp_evidence::manifest::PowerOn::default(),
            &inputs,
            (6, 8),
            2,
        )
        .unwrap();
        assert_eq!((t.first, t.window, t.frames.len()), (4, 6, 5));
        let window: Vec<&Run> = t.frames[2..].iter().flatten().collect();
        let has = |op: Op| window.iter().any(|r| r.op == op);
        assert!(has(Op::Call(0xC010)), "the NMI: {window:?}");
        assert!(has(Op::Call(0xC020)));
        assert!(has(Op::Return));
        assert!(has(Op::Write {
            addr: 0x0300,
            value: 0x10,
            from: From::Rom(0xC021),
        }));
        assert!(window.iter().any(|r| matches!(
            r.op,
            Op::Write {
                addr: 0x0301,
                from: From::Add(1),
                ..
            }
        )));
        // The memory as the window starts: the routine has run before it.
        assert_eq!(peek(0x0300), 0x10);
        assert!(peek(0x0301) > 0);
    }
}
