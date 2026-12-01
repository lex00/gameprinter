//! One record of an instruction that says the same things whichever CPU
//! ran it (cpu-neutral-instruction-trace), so an analysis of a ROM's code
//! is written once over it rather than once per CPU. Both readers make it:
//! [`of_6502`] from the NES's decoder (`gp_nes::codemap`, through
//! [`crate::code::insn_on`]) and [`of_z80`] from gp-arcade's
//! ([`gp_arcade::dasm`]).
//!
//! A [`Step`] holds the instruction's address, its bytes and text, where
//! control goes after it ([`Flow`]), the registers it reads and writes by
//! the CPU's own names, its memory operand ([`Mem`]) and, where a run
//! counted them, its cycles. An address is a `u32`: the CPU's 16-bit
//! address in the low half and, above it, what tells one place at that
//! address from another (the NES's bank, `gp_nes::codemap::Va`; the
//! arcade board's CPU, 0 main and 1 sound).
//!
//! The reach window (`gp reach --window`, crate::reach_window) reads its
//! routines' bodies as Steps; the other paired analyses (code map, cycle
//! counts) still read each CPU's own decoder.

use gp_arcade::dasm::{self, Addr, reg};
use gp_nes::codemap::{Board, Mn, Mode, Va, va_add, va_cpu};

/// Where control goes after an instruction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    /// The next instruction.
    Next,
    /// To `to` (`None`: wherever a register or pointer says), or, when
    /// `cond`, there or on to the next instruction.
    Jump { to: Option<u32>, cond: bool },
    /// A call (a restart and the 6502's `brk` too): on to `to` and back
    /// to the next instruction.
    Call { to: Option<u32>, cond: bool },
    /// Back to whoever called (or the interrupted code).
    Return { cond: bool },
    /// The same instruction until an interrupt.
    Halt,
}

/// An instruction's memory operand.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // read by the analyses joined after the reach window
pub(crate) struct Mem {
    /// The number the operand holds: the whole address when `via` is
    /// empty, else the base or displacement `via`'s register adds to, or
    /// where a pointer is read.
    pub at: Option<u16>,
    /// How the address is made, in the CPU's own words: `""`, `x`, `y`,
    /// `(zp,x)`, `(zp),y`, `(abs)`, `bc`, `de`, `hl`, `ix`, `iy`, `stack`.
    pub via: &'static str,
    pub read: bool,
    pub write: bool,
    /// More than one byte (a word, or a 6502 `brk`/`rti`'s three).
    pub word: bool,
}

/// One instruction, as either CPU's reader gives it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // read by the analyses joined after the reach window
pub(crate) struct Step {
    pub at: u32,
    pub bytes: Vec<u8>,
    pub text: String,
    pub flow: Flow,
    /// Registers it reads and writes, flags included (`p` on the 6502,
    /// `f` on the Z80).
    pub reads: Vec<&'static str>,
    pub writes: Vec<&'static str>,
    pub mem: Option<Mem>,
    /// The cycles a run counted for it; `None` from a reading of the ROM
    /// alone.
    pub cycles: Option<u32>,
}

impl Step {
    /// The address after it, in the same bank or CPU.
    pub fn next(&self) -> u32 {
        (self.at & 0xFFFF_0000) | u32::from((self.at as u16).wrapping_add(self.bytes.len() as u16))
    }

    /// Whether it goes one of two ways (a branch, `djnz`, a conditional
    /// call or return).
    pub fn conditional(&self) -> bool {
        matches!(
            self.flow,
            Flow::Jump { cond: true, .. }
                | Flow::Call { cond: true, .. }
                | Flow::Return { cond: true }
        )
    }

    /// Whether the next instruction can run after it.
    #[allow(dead_code)] // read by the analyses joined after the reach window
    pub fn falls_through(&self) -> bool {
        !matches!(
            self.flow,
            Flow::Jump { cond: false, .. } | Flow::Return { cond: false } | Flow::Halt
        )
    }
}

/// The 6502 instruction at banked address `p` of a board.
pub(crate) fn of_6502(b: &Board, p: Va) -> Option<Step> {
    let ins = crate::code::insn_on(b, p)?;
    let (mn, mode) = (ins.mn, ins.mode);
    let flow = match (mn, mode) {
        (_, Mode::Rel) => Flow::Jump {
            to: Some(ins.arg),
            cond: true,
        },
        (Mn::Jmp, Mode::Abs) => Flow::Jump {
            to: Some(ins.arg),
            cond: false,
        },
        (Mn::Jmp, _) => Flow::Jump {
            to: None,
            cond: false,
        },
        (Mn::Jsr, _) => Flow::Call {
            to: Some(ins.arg),
            cond: false,
        },
        (Mn::Brk, _) => Flow::Call {
            to: None,
            cond: false,
        },
        (Mn::Rts | Mn::Rti, _) => Flow::Return { cond: false },
        _ => Flow::Next,
    };
    let (mut reads, writes) = regs_6502(mn, mode);
    match mode {
        Mode::ZpX | Mode::AbsX | Mode::IndX => reads.push("x"),
        Mode::ZpY | Mode::AbsY | Mode::IndY => reads.push("y"),
        _ => {}
    }
    Some(Step {
        at: p,
        bytes: (0..mode.len()).map(|d| b.read(va_add(p, d))).collect(),
        text: ins.text(),
        flow,
        reads,
        writes,
        mem: mem_6502(mn, mode, ins.arg),
        cycles: None,
    })
}

/// The registers a 6502 instruction reads and writes, apart from the
/// index its mode adds.
fn regs_6502(mn: Mn, mode: Mode) -> (Vec<&'static str>, Vec<&'static str>) {
    let acc = mode == Mode::Acc;
    let (r, w): (&[&str], &[&str]) = match mn {
        Mn::Adc | Mn::Sbc => (&["a", "p"], &["a", "p"]),
        Mn::And | Mn::Eor | Mn::Ora => (&["a"], &["a", "p"]),
        Mn::Asl | Mn::Lsr if acc => (&["a"], &["a", "p"]),
        Mn::Asl | Mn::Lsr => (&[], &["p"]),
        Mn::Rol | Mn::Ror if acc => (&["a", "p"], &["a", "p"]),
        Mn::Rol | Mn::Ror => (&["p"], &["p"]),
        Mn::Bcc | Mn::Bcs | Mn::Beq | Mn::Bmi | Mn::Bne | Mn::Bpl | Mn::Bvc | Mn::Bvs => {
            (&["p"], &[])
        }
        Mn::Bit => (&["a"], &["p"]),
        Mn::Brk => (&["p", "s"], &["p", "s"]),
        Mn::Clc | Mn::Cld | Mn::Cli | Mn::Clv | Mn::Sec | Mn::Sed | Mn::Sei => (&[], &["p"]),
        Mn::Cmp => (&["a"], &["p"]),
        Mn::Cpx => (&["x"], &["p"]),
        Mn::Cpy => (&["y"], &["p"]),
        Mn::Dec | Mn::Inc => (&[], &["p"]),
        Mn::Dex | Mn::Inx => (&["x"], &["x", "p"]),
        Mn::Dey | Mn::Iny => (&["y"], &["y", "p"]),
        Mn::Jmp | Mn::Nop => (&[], &[]),
        Mn::Jsr | Mn::Rts => (&["s"], &["s"]),
        Mn::Lda => (&[], &["a", "p"]),
        Mn::Ldx => (&[], &["x", "p"]),
        Mn::Ldy => (&[], &["y", "p"]),
        Mn::Pha => (&["a", "s"], &["s"]),
        Mn::Php => (&["p", "s"], &["s"]),
        Mn::Pla => (&["s"], &["a", "s", "p"]),
        Mn::Plp | Mn::Rti => (&["s"], &["p", "s"]),
        Mn::Sta => (&["a"], &[]),
        Mn::Stx => (&["x"], &[]),
        Mn::Sty => (&["y"], &[]),
        Mn::Tax => (&["a"], &["x", "p"]),
        Mn::Tay => (&["a"], &["y", "p"]),
        Mn::Tsx => (&["s"], &["x", "p"]),
        Mn::Txa => (&["x"], &["a", "p"]),
        Mn::Txs => (&["x"], &["s"]),
        Mn::Tya => (&["y"], &["a", "p"]),
    };
    (r.to_vec(), w.to_vec())
}

/// A 6502 instruction's memory operand: its mode's, or the stack's.
fn mem_6502(mn: Mn, mode: Mode, arg: Va) -> Option<Mem> {
    let stack = |read, word| Mem {
        at: None,
        via: "stack",
        read,
        write: !read,
        word,
    };
    match mn {
        Mn::Pha | Mn::Php => return Some(stack(false, false)),
        Mn::Pla | Mn::Plp => return Some(stack(true, false)),
        Mn::Jsr | Mn::Brk => return Some(stack(false, true)),
        Mn::Rts | Mn::Rti => return Some(stack(true, true)),
        _ => {}
    }
    let via = match mode {
        Mode::Imp | Mode::Acc | Mode::Imm | Mode::Rel => return None,
        Mode::Ind => "(abs)",
        Mode::Zp | Mode::Abs => "",
        Mode::ZpX | Mode::AbsX => "x",
        Mode::ZpY | Mode::AbsY => "y",
        Mode::IndX => "(zp,x)",
        Mode::IndY => "(zp),y",
    };
    let (read, write) = match mn {
        Mn::Sta | Mn::Stx | Mn::Sty => (false, true),
        Mn::Asl | Mn::Lsr | Mn::Rol | Mn::Ror | Mn::Inc | Mn::Dec => (true, true),
        _ => (true, false),
    };
    Some(Mem {
        at: Some(va_cpu(arg)),
        via,
        read,
        write,
        word: mode == Mode::Ind,
    })
}

/// The Z80 registers by their [`reg`] bits, as Steps name them.
const Z80_REGS: [(u32, &str); 16] = [
    (reg::A, "a"),
    (reg::F, "f"),
    (reg::B, "b"),
    (reg::C, "c"),
    (reg::D, "d"),
    (reg::E, "e"),
    (reg::H, "h"),
    (reg::L, "l"),
    (reg::IXH, "ixh"),
    (reg::IXL, "ixl"),
    (reg::IYH, "iyh"),
    (reg::IYL, "iyl"),
    (reg::SP, "sp"),
    (reg::I, "i"),
    (reg::R, "r"),
    (reg::ALT, "alt"),
];

fn z80_names(r: dasm::Regs) -> Vec<&'static str> {
    Z80_REGS
        .iter()
        .filter(|(b, _)| r & b != 0)
        .map(|(_, n)| *n)
        .collect()
}

/// The Z80 instruction `ins` at `pc` of CPU `cpu`, whose program is `rom`.
pub(crate) fn of_z80(cpu: usize, pc: u16, ins: &dasm::Insn, rom: &[u8]) -> Step {
    let to = |t: u16| Some(((cpu as u32) << 16) | u32::from(t));
    let flow = match ins.flow {
        dasm::Flow::Next => Flow::Next,
        dasm::Flow::Jump(t) => Flow::Jump {
            to: to(t),
            cond: false,
        },
        dasm::Flow::JumpIf(t) | dasm::Flow::Djnz(t) => Flow::Jump {
            to: to(t),
            cond: true,
        },
        dasm::Flow::Call(t) | dasm::Flow::Rst(t) => Flow::Call {
            to: to(t),
            cond: false,
        },
        dasm::Flow::CallIf(t) => Flow::Call {
            to: to(t),
            cond: true,
        },
        dasm::Flow::Ret => Flow::Return { cond: false },
        dasm::Flow::RetIf => Flow::Return { cond: true },
        dasm::Flow::Indirect(_) => Flow::Jump {
            to: None,
            cond: false,
        },
        dasm::Flow::Halt => Flow::Halt,
    };
    let mem = ins.mem.map(|m| {
        let (at, via) = match m.addr {
            Addr::Abs(n) => (Some(n), ""),
            Addr::Pair(p) if p == reg::BC => (None, "bc"),
            Addr::Pair(p) if p == reg::DE => (None, "de"),
            Addr::Pair(_) => (None, "hl"),
            Addr::Index(p, d) => (Some(d as i16 as u16), p.name()),
            Addr::Stack => (None, "stack"),
        };
        Mem {
            at,
            via,
            read: m.read,
            write: m.write,
            word: m.word,
        }
    });
    let at = usize::from(pc);
    Step {
        at: ((cpu as u32) << 16) | u32::from(pc),
        bytes: (0..usize::from(ins.len))
            .map(|i| rom.get(at + i).copied().unwrap_or(0))
            .collect(),
        text: ins.text.clone(),
        flow,
        reads: z80_names(ins.reads),
        writes: z80_names(ins.writes),
        mem,
        cycles: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same five instructions hand-assembled for each CPU (a branch if
    /// zero, a call, a jump, a store to a fixed address and a return) read
    /// as the same Steps but for their addresses and words.
    #[test]
    fn both_cpus_readers_make_the_same_steps() {
        // 6502 at $8000: beq +3; jsr $8030; jmp $8004; sta $0200; rts.
        let nes: &[u8] = &[
            0xF0, 0x03, 0x20, 0x30, 0x80, 0x4C, 0x04, 0x80, 0x8D, 0x00, 0x02, 0x60,
        ];
        let board = Board::flat(nes);
        let mut a = Vec::new();
        let mut p: Va = 0x8000;
        for _ in 0..5 {
            let s = of_6502(&board, p).unwrap();
            p = s.next();
            a.push(s);
        }
        // Z80 at 0000: jr z,+3; call $0030; jp $0004; ld ($0200),a; ret.
        let z80: &[u8] = &[
            0x28, 0x03, 0xCD, 0x30, 0x00, 0xC3, 0x04, 0x00, 0x32, 0x00, 0x02, 0xC9,
        ];
        let mut b = Vec::new();
        let mut pc = 0u16;
        for _ in 0..5 {
            let at = usize::from(pc);
            let bytes: Vec<u8> = (at..at + 4)
                .map(|i| z80.get(i).copied().unwrap_or(0))
                .collect();
            let ins = dasm::decode(&bytes, pc);
            let s = of_z80(1, pc, &ins, z80);
            pc = s.next() as u16;
            b.push(s);
        }
        let shape = |s: &Step| {
            let f = match s.flow {
                Flow::Jump { to, cond } => Flow::Jump {
                    to: to.map(|t| t & 0xFF),
                    cond,
                },
                Flow::Call { to, cond } => Flow::Call {
                    to: to.map(|t| t & 0xFF),
                    cond,
                },
                f => f,
            };
            (f, s.bytes.len(), s.conditional(), s.falls_through())
        };
        let sa: Vec<_> = a.iter().map(shape).collect();
        let sb: Vec<_> = b.iter().map(shape).collect();
        assert_eq!(sa, sb);
        assert_eq!(
            a[0].flow,
            Flow::Jump {
                to: Some(0x8005),
                cond: true
            }
        );
        assert_eq!(
            b[0].flow,
            Flow::Jump {
                to: Some(0x1_0005),
                cond: true
            }
        );
        assert_eq!(a[2].text, "jmp $8004");
        assert_eq!(b[1].bytes, vec![0xCD, 0x30, 0x00]);
        // The store: A read, a write to $0200 named in the operand.
        for s in [&a[3], &b[3]] {
            assert!(s.reads.contains(&"a"), "{s:?}");
            let m = s.mem.as_ref().unwrap();
            assert_eq!(
                (m.at, m.via, m.read, m.write),
                (Some(0x0200), "", false, true)
            );
        }
        // The return reads the stack.
        for s in [&a[4], &b[4]] {
            assert_eq!(s.flow, Flow::Return { cond: false });
            assert_eq!(
                s.mem.as_ref().map(|m| (m.via, m.read)),
                Some(("stack", true))
            );
        }
        assert!(a[1].writes.contains(&"s") && b[1].writes.contains(&"sp"));
    }
}
