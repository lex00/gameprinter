// license:BSD-3-Clause
// copyright-holders:Dan Boris, Mirko Buffoni, Aaron Giles, Couriersud
//
// A port of MAME 0.264 src/devices/cpu/mcs48/mcs48.cpp (Intel MCS-48 Portable
// Emulator; Copyright Mirko Buffoni, based on the original work Copyright Dan
// Boris, an 8048 emulator).
//
// Only the MB8884 / 8035 / 8048 feature set is here: I8048_FEATURE
// (MB_FEATURE | EXT_BUS_FEATURE), the s_mcs48_opcodes table, no internal ROM
// and 64 bytes of internal RAM. The UPI-41 and 8021/8022 tables, the
// disassembler and the debugger state strings are left out. The order of
// operations inside each handler follows MAME's, so that a bus callback that
// looks at the remaining cycle count sees what MAME's would.

//! MCS-48 CPU core (MB8884, an 8035 clone), cycle for cycle with MAME 0.264.

use crate::state::{Reader, Writer};

// timer/counter enable bits
const TIMER_ENABLED: u8 = 0x01;
const COUNTER_ENABLED: u8 = 0x02;

// flag bits
const C_FLAG: u8 = 0x80;
const A_FLAG: u8 = 0x40;
const F_FLAG: u8 = 0x20;
const B_FLAG: u8 = 0x10;

// status bits (UPI-41); m_sts stays 0 on this chip but check_irqs reads it
const STS_IBF: u8 = 0x02;

/// 8243 expander operations (`expander_op` in MAME).
pub const EXPANDER_OP_READ: u8 = 0;
pub const EXPANDER_OP_WRITE: u8 = 1;
pub const EXPANDER_OP_OR: u8 = 2;
pub const EXPANDER_OP_AND: u8 = 3;

/// Internal RAM size of the 8035/8048/MB8884 and its address mask (the 6-bit
/// AS_DATA space of `data_6bit`).
pub const RAM_SIZE: usize = 64;
const RAM_MASK: u8 = 0x3f;

/// What the core reaches outside itself. Each callback that MAME makes while
/// `m_icount` is live gets the count, as it stands at that moment.
pub trait Mcs48Bus {
    /// Program space read (opcode/argument fetch, MOVP, MOVP3, JMPP). With no
    /// internal ROM the whole 12-bit space is external; `addr` is 0..=0xfff.
    fn rom(&mut self, addr: u16) -> u8;
    /// MOVX A,@Rr (AS_IO / external RAM).
    fn io_read(&mut self, addr: u8, icount: &mut i32) -> u8;
    /// MOVX @Rr,A.
    fn io_write(&mut self, addr: u8, data: u8, icount: &mut i32);
    /// INS A,BUS and the read half of ANL/ORL BUS,#n.
    fn bus_read(&mut self, icount: &mut i32) -> u8;
    fn bus_write(&mut self, data: u8, icount: &mut i32);
    fn p1_read(&mut self, icount: &mut i32) -> u8;
    fn p1_write(&mut self, data: u8, icount: &mut i32);
    fn p2_read(&mut self, icount: &mut i32) -> u8;
    fn p2_write(&mut self, data: u8, icount: &mut i32);
    fn t0(&mut self, icount: &mut i32) -> bool;
    fn t1(&mut self, icount: &mut i32) -> bool;
    /// The PROG line's high-to-low edge of an 8243 expander operation
    /// (MOVD/ANLD/ORLD): `port` is 4..=7, `data` the low nibble of A, `op` one
    /// of the `EXPANDER_OP_*` values. MAME has only `prog_w(0)` / `prog_w(1)`
    /// here and carries everything else over port 2, which this port also
    /// does through `p2_write` / `p2_read`; the value returned is not used.
    fn expander(&mut self, _port: u8, _data: u8, _op: u8) -> u8 {
        0
    }
}

/// Which MAME release's core to behave as. MAME rewrote the order of
/// operations between 0.221 and 0.241 (cycles burnt before the handler's work
/// rather than after it, interrupts looked at before every instruction
/// rather than once a slice); 0.241 and 0.264 are the same for this chip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Core {
    #[default]
    Mame264,
    Mame221,
}

/// The CPU state, field for field as MAME's `mcs48_cpu_device` holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mcs48 {
    /// Cycles left in the current slice (`m_icount`).
    pub icount: i32,

    pub prevpc: u16,
    pub pc: u16,

    pub a: u8,
    pub psw: u8,
    pub f1: bool,
    /// A11 value, either 0x000 or 0x800.
    pub a11: u16,
    pub p1: u8,
    pub p2: u8,
    /// Latched EA input. 0.264 only stores it: program reads never look at it
    /// ("FIXME: Current implementation suboptimal").
    pub ea: u8,
    pub timer: u8,
    /// 5-bit timer prescaler.
    pub prescaler: u8,
    /// 8-bit history of the T1 input.
    pub t1_history: u8,
    /// UPI-41 only; kept because `check_irqs` reads it and reset clears it.
    pub sts: u8,
    /// UPI-41 only.
    pub dbbi: u8,
    /// UPI-41 / 802x only; reset sets it to 0xff.
    pub dbbo: u8,

    pub irq_state: bool,
    /// True if the last instruction was JNI (and not taken).
    pub irq_polled: bool,
    pub irq_in_progress: bool,
    /// True on a timer overflow; cleared by taking the interrupt.
    pub timer_overflow: bool,
    /// True on a timer overflow; cleared on JTF.
    pub timer_flag: bool,
    pub tirq_enabled: bool,
    pub xirq_enabled: bool,
    /// Bitmask of timer/counter enabled.
    pub timecount_enabled: u8,
    /// UPI-41 only.
    pub flags_enabled: bool,
    /// UPI-41 only.
    pub dma_enabled: bool,

    /// Internal RAM (the "data" share): register banks at 0 and 24, the stack
    /// at 8..24.
    pub ram: [u8; RAM_SIZE],

    /// Which MAME core `execute_run` and `reset` follow. Under `Mame221`, F1
    /// is bit 3 of `sts` (and F0 is mirrored in bit 2); `f1` is not used.
    pub core: Core,
}

impl Default for Mcs48 {
    fn default() -> Self {
        Self::new()
    }
}

impl Mcs48 {
    /// Power-on state, as the constructor and `device_start` leave it.
    pub fn new() -> Self {
        Self {
            icount: 0,
            prevpc: 0,
            pc: 0,
            a: 0,
            psw: 0,
            f1: false,
            a11: 0,
            p1: 0,
            p2: 0,
            // External access line, EA=1: read from external rom. m_ea =
            // (m_int_rom_size ? 0 : 1), and this chip has no internal ROM.
            ea: 1,
            timer: 0,
            prescaler: 0,
            t1_history: 0,
            // device_start does not touch m_sts; the first reset clears it.
            sts: 0,
            dbbi: 0,
            dbbo: 0,
            irq_state: false,
            irq_polled: false,
            irq_in_progress: false,
            timer_overflow: false,
            timer_flag: false,
            tirq_enabled: false,
            xirq_enabled: false,
            timecount_enabled: 0,
            flags_enabled: false,
            dma_enabled: false,
            ram: [0; RAM_SIZE],
            core: Core::Mame264,
        }
    }

    /// Power-on state for the given core. 0.221's `device_start` zeroes fewer
    /// members than 0.264's; the rest are taken as zero here too.
    pub fn with_core(core: Core) -> Self {
        Self {
            core,
            ..Self::new()
        }
    }

    /// `device_reset`. It drives the bus and both ports to 0xff through their
    /// write callbacks, in that order. A, the timer, the prescaler, the T1
    /// history, the IRQ line state and RAM are left as they were.
    pub fn reset<B: Mcs48Bus>(&mut self, bus: &mut B) {
        if self.core == Core::Mame221 {
            return self.reset_221(bus);
        }
        // confirmed from reset description
        self.pc = 0;
        self.psw &= C_FLAG | A_FLAG;
        self.f1 = false;
        self.a11 = 0;
        self.dbbo = 0xff;
        bus.bus_write(0xff, &mut self.icount);
        self.p1 = 0xff;
        self.p2 = 0xff;
        bus.p1_write(self.p1, &mut self.icount);
        bus.p2_write(self.p2, &mut self.icount);
        self.tirq_enabled = false;
        self.xirq_enabled = false;
        self.timecount_enabled = 0;
        self.timer_flag = false;
        self.sts = 0;
        self.flags_enabled = false;
        self.dma_enabled = false;

        // confirmed from interrupt logic description
        self.irq_in_progress = false;
        self.timer_overflow = false;

        self.irq_polled = false;
    }

    /// `execute_set_input(MCS48_INPUT_IRQ, state)`.
    pub fn set_irq(&mut self, asserted: bool) {
        self.irq_state = asserted;
    }

    /// `execute_set_input(MCS48_INPUT_EA, state)`.
    pub fn set_ea(&mut self, asserted: bool) {
        self.ea = u8::from(asserted);
    }

    pub fn save(&self, w: &mut Writer) {
        w.i32(self.icount);
        w.u16(self.prevpc);
        w.u16(self.pc);
        w.u8(self.a);
        w.u8(self.psw);
        w.bool(self.f1);
        w.u16(self.a11);
        w.u8(self.p1);
        w.u8(self.p2);
        w.u8(self.ea);
        w.u8(self.timer);
        w.u8(self.prescaler);
        w.u8(self.t1_history);
        w.u8(self.sts);
        w.u8(self.dbbi);
        w.u8(self.dbbo);
        w.bool(self.irq_state);
        w.bool(self.irq_polled);
        w.bool(self.irq_in_progress);
        w.bool(self.timer_overflow);
        w.bool(self.timer_flag);
        w.bool(self.tirq_enabled);
        w.bool(self.xirq_enabled);
        w.u8(self.timecount_enabled);
        w.bool(self.flags_enabled);
        w.bool(self.dma_enabled);
        w.bytes(&self.ram);
        w.u8(match self.core {
            Core::Mame264 => 0,
            Core::Mame221 => 1,
        });
    }

    pub fn load(&mut self, r: &mut Reader) -> Result<(), String> {
        self.load_before_core(r)?;
        self.core = match r.u8()? {
            0 => Core::Mame264,
            1 => Core::Mame221,
            other => return Err(format!("mcs48 snapshot names core {other}")),
        };
        Ok(())
    }

    /// [`Mcs48::load`] of a state saved before there were two cores: all
    /// but the core's byte, which it leaves as it is.
    pub fn load_before_core(&mut self, r: &mut Reader) -> Result<(), String> {
        self.icount = r.i32()?;
        self.prevpc = r.u16()?;
        self.pc = r.u16()?;
        self.a = r.u8()?;
        self.psw = r.u8()?;
        self.f1 = r.bool()?;
        self.a11 = r.u16()?;
        self.p1 = r.u8()?;
        self.p2 = r.u8()?;
        self.ea = r.u8()?;
        self.timer = r.u8()?;
        self.prescaler = r.u8()?;
        self.t1_history = r.u8()?;
        self.sts = r.u8()?;
        self.dbbi = r.u8()?;
        self.dbbo = r.u8()?;
        self.irq_state = r.bool()?;
        self.irq_polled = r.bool()?;
        self.irq_in_progress = r.bool()?;
        self.timer_overflow = r.bool()?;
        self.timer_flag = r.bool()?;
        self.tirq_enabled = r.bool()?;
        self.xirq_enabled = r.bool()?;
        self.timecount_enabled = r.u8()?;
        self.flags_enabled = r.bool()?;
        self.dma_enabled = r.bool()?;
        r.fill(&mut self.ram)?;
        Ok(())
    }

    // ---------------------------------------------------------------------
    // data access helpers
    // ---------------------------------------------------------------------

    /// ROM is mapped to AS_PROGRAM, a 12-bit space (MB_FEATURE).
    #[inline]
    fn program_r<B: Mcs48Bus>(bus: &mut B, a: u16) -> u8 {
        bus.rom(a & 0xfff)
    }

    /// RAM is mapped to AS_DATA, a 6-bit space: the address wraps.
    #[inline]
    fn ram_r(&self, a: u8) -> u8 {
        self.ram[usize::from(a & RAM_MASK)]
    }

    #[inline]
    fn ram_w(&mut self, a: u8, v: u8) {
        self.ram[usize::from(a & RAM_MASK)] = v;
    }

    /// `update_regptr`: r0-r7 live at 0 or 24 by the PSW's bank bit. Worked
    /// out at each use here, in place of MAME's cached pointer.
    #[inline]
    fn regbase(&self) -> usize {
        if self.psw & B_FLAG != 0 { 24 } else { 0 }
    }

    #[inline]
    fn r(&self, n: u8) -> u8 {
        self.ram[self.regbase() + usize::from(n & 7)]
    }

    #[inline]
    fn set_r(&mut self, n: u8, v: u8) {
        let at = self.regbase() + usize::from(n & 7);
        self.ram[at] = v;
    }

    // ---------------------------------------------------------------------
    // inline functions
    // ---------------------------------------------------------------------

    /// `opcode_fetch`: the PC steps inside its 2K bank before the read.
    #[inline]
    fn opcode_fetch<B: Mcs48Bus>(&mut self, bus: &mut B) -> u8 {
        let address = self.pc;
        self.pc = (self.pc.wrapping_add(1) & 0x7ff) | (self.pc & 0x800);
        Self::program_r(bus, address)
    }

    /// `argument_fetch`.
    #[inline]
    fn argument_fetch<B: Mcs48Bus>(&mut self, bus: &mut B) -> u8 {
        let address = self.pc;
        self.pc = (self.pc.wrapping_add(1) & 0x7ff) | (self.pc & 0x800);
        Self::program_r(bus, address)
    }

    /// `push_pc_psw`.
    fn push_pc_psw(&mut self) {
        let sp = self.psw & 0x07;
        self.ram_w(8 + 2 * sp, self.pc as u8);
        self.ram_w(
            9 + 2 * sp,
            (((self.pc >> 8) & 0x0f) as u8) | (self.psw & 0xf0),
        );
        self.psw = (self.psw & 0xf0) | ((sp + 1) & 0x07);
    }

    /// `pull_pc_psw`.
    fn pull_pc_psw(&mut self) {
        let sp = self.psw.wrapping_sub(1) & 0x07;
        self.pc = u16::from(self.ram_r(8 + 2 * sp));
        self.pc |= u16::from(self.ram_r(9 + 2 * sp)) << 8;
        self.psw = (((self.pc >> 8) & 0xf0) as u8) | sp;
        self.pc &= if self.irq_in_progress { 0x7ff } else { 0xfff };
    }

    /// `pull_pc`: the upper part of PSW stays.
    fn pull_pc(&mut self) {
        let sp = self.psw.wrapping_sub(1) & 0x07;
        self.pc = u16::from(self.ram_r(8 + 2 * sp));
        self.pc |= u16::from(self.ram_r(9 + 2 * sp)) << 8;
        self.pc &= if self.irq_in_progress { 0x7ff } else { 0xfff };
        self.psw = (self.psw & 0xf0) | sp;
    }

    /// `execute_add`.
    fn execute_add(&mut self, dat: u8) {
        let temp = u16::from(self.a) + u16::from(dat);
        let temp4 = u16::from(self.a & 0x0f) + u16::from(dat & 0x0f);

        self.psw &= !(C_FLAG | A_FLAG);
        self.psw |= ((temp4 << 2) as u8) & A_FLAG;
        self.psw |= ((temp >> 1) as u8) & C_FLAG;
        self.a = temp as u8;
    }

    /// `execute_addc`.
    fn execute_addc(&mut self, dat: u8) {
        let carryin = u16::from((self.psw & C_FLAG) >> 7);
        let temp = u16::from(self.a) + u16::from(dat) + carryin;
        let temp4 = u16::from(self.a & 0x0f) + u16::from(dat & 0x0f) + carryin;

        self.psw &= !(C_FLAG | A_FLAG);
        self.psw |= ((temp4 << 2) as u8) & A_FLAG;
        self.psw |= ((temp >> 1) as u8) & C_FLAG;
        self.a = temp as u8;
    }

    /// `execute_jmp`: A11 is forced to 0 while an interrupt is in progress.
    fn execute_jmp(&mut self, address: u16) {
        let a11 = if self.irq_in_progress { 0 } else { self.a11 };
        self.pc = address | a11;
    }

    /// `execute_call`.
    fn execute_call(&mut self, address: u16) {
        self.push_pc_psw();
        self.execute_jmp(address);
    }

    /// `execute_jcc`. MAME takes the page from the PC as it stands before the
    /// offset byte is fetched, so a conditional jump whose offset byte is the
    /// first of the next page lands in the page of its opcode.
    fn execute_jcc<B: Mcs48Bus>(&mut self, bus: &mut B, result: bool) {
        let pch = self.pc & 0xf00;
        let offset = self.argument_fetch(bus);
        if result {
            self.pc = pch | u16::from(offset);
        }
    }

    /// `expander_operation`: an operation via the 8243 expander chip. On this
    /// chip `p2_mask()` is 0xff and does not come into it.
    fn expander_operation<B: Mcs48Bus>(&mut self, bus: &mut B, operation: u8, port: u8) {
        // put opcode on low 4 bits of P2 (overwriting latch)
        self.p2 = (self.p2 & 0xf0) | (operation << 2) | (port & 3);
        bus.p2_write(self.p2, &mut self.icount);

        // generate high-to-low transition on PROG line
        bus.expander(port, self.a & 0x0f, operation);

        // transfer data on low 4 bits of P2
        if operation != EXPANDER_OP_READ {
            self.p2 = (self.p2 & 0xf0) | (self.a & 0x0f);
            bus.p2_write(self.p2, &mut self.icount);
        } else {
            // place P20-P23 in input mode
            self.p2 |= 0x0f;
            bus.p2_write(self.p2, &mut self.icount);

            // input data to lower 4 bits of A (upper 4 bits are cleared)
            self.a = bus.p2_read(&mut self.icount) & 0x0f;
        }

        // generate low-to-high transition on PROG line: prog_w(1), which has
        // no counterpart on the bus trait
    }

    // ---------------------------------------------------------------------
    // execution
    // ---------------------------------------------------------------------

    /// `check_irqs`: check for and process IRQs.
    fn check_irqs<B: Mcs48Bus>(&mut self, bus: &mut B) {
        // if something is in progress, we do nothing
        if self.irq_in_progress {
            return;
        }

        // external interrupts take priority
        if (self.irq_state || (self.sts & STS_IBF) != 0) && self.xirq_enabled {
            // (standard_irq_callback(0, m_pc) has nothing attached)
            self.burn_cycles(bus, 2);
            self.irq_in_progress = true;

            // force JNI to be taken (hack)
            if self.irq_polled {
                self.pc = (self.prevpc.wrapping_add(1) & 0x7ff) | (self.prevpc & 0x800);
                self.execute_jcc(bus, true);
            }

            // transfer to location 0x03
            self.execute_call(0x03);
        }
        // timer overflow interrupts follow
        else if self.timer_overflow && self.tirq_enabled {
            self.burn_cycles(bus, 2);
            self.irq_in_progress = true;

            // transfer to location 0x07
            self.execute_call(0x07);

            // timer overflow flip-flop is reset once taken
            self.timer_overflow = false;
        }
    }

    /// `burn_cycles`: burn cycles, processing timers and counters.
    fn burn_cycles<B: Mcs48Bus>(&mut self, bus: &mut B, mut count: i32) {
        if self.timecount_enabled != 0 {
            let mut timerover = false;

            // if the timer is enabled, accumulate prescaler cycles
            if self.timecount_enabled & TIMER_ENABLED != 0 {
                let oldtimer = self.timer;
                self.prescaler = self.prescaler.wrapping_add(count as u8);
                self.timer = self.timer.wrapping_add(self.prescaler >> 5);
                self.prescaler &= 0x1f;
                timerover = oldtimer != 0 && self.timer == 0;
            }
            // if the counter is enabled, poll the T1 test input once for each
            // cycle; the count drops after each poll, so T1 is read with the
            // cycle it belongs to still unspent
            else if self.timecount_enabled & COUNTER_ENABLED != 0 {
                while count > 0 {
                    self.t1_history = (self.t1_history << 1) | u8::from(bus.t1(&mut self.icount));
                    if (self.t1_history & 3) == 2 {
                        self.timer = self.timer.wrapping_add(1);
                        if self.timer == 0 {
                            timerover = true;
                        }
                    }
                    count -= 1;
                    self.icount -= 1;
                }
            }

            // if either source caused a timer overflow, set the flags
            if timerover {
                self.timer_flag = true;

                // according to the docs, if an overflow occurs with interrupts
                // disabled, the overflow is not stored
                if self.tirq_enabled {
                    self.timer_overflow = true;
                }
            }
        }

        // (note: if timer counter is enabled, count was already reduced to 0)
        self.icount -= count;
    }

    /// `execute_run`: execute until we run out of cycles, guaranteeing at
    /// least one instruction.
    pub fn execute_run<B: Mcs48Bus>(&mut self, bus: &mut B) {
        if self.core == Core::Mame221 {
            return self.execute_run_221(bus);
        }
        loop {
            // check interrupts
            self.check_irqs(bus);
            self.irq_polled = false;

            self.prevpc = self.pc;

            // fetch and process opcode
            let opcode = self.opcode_fetch(bus);
            self.execute_opcode(bus, opcode);

            if self.icount <= 0 {
                break;
            }
        }
    }

    /// One handler of `s_mcs48_opcodes`. Every handler burns its cycles first
    /// and only then touches memory, ports or the bus. The match names all
    /// 256 opcodes and has no catch-all arm, so the compiler holds it
    /// complete.
    fn execute_opcode<B: Mcs48Bus>(&mut self, bus: &mut B, opcode: u8) {
        match opcode {
            // illegal: one cycle and nothing else. (MAME also logs the opcode
            // byte, read back through the program cache; that read has no
            // effect and is not made here.)
            0x01
            | 0x06
            | 0x0b
            | 0x22
            | 0x33
            | 0x38
            | 0x3b
            | 0x63
            | 0x66
            | 0x73
            | 0x82
            | 0x87
            | 0x8b
            | 0x9b
            | 0xa2
            | 0xa6
            | 0xb7
            | 0xc0..=0xc3
            | 0xd6
            | 0xe0..=0xe2
            | 0xf3 => {
                self.burn_cycles(bus, 1);
            }

            // nop
            0x00 => self.burn_cycles(bus, 1),

            // outl_bus_a
            0x02 => {
                self.burn_cycles(bus, 2);
                bus.bus_write(self.a, &mut self.icount);
            }

            // add_a_n
            0x03 => {
                self.burn_cycles(bus, 2);
                let d = self.argument_fetch(bus);
                self.execute_add(d);
            }

            // jmp_0..jmp_7
            0x04 | 0x24 | 0x44 | 0x64 | 0x84 | 0xa4 | 0xc4 | 0xe4 => {
                self.burn_cycles(bus, 2);
                let lo = self.argument_fetch(bus);
                self.execute_jmp(u16::from(lo) | (u16::from(opcode & 0xe0) << 3));
            }

            // en_i
            0x05 => {
                self.burn_cycles(bus, 1);
                self.xirq_enabled = true;
            }

            // dec_a
            0x07 => {
                self.burn_cycles(bus, 1);
                self.a = self.a.wrapping_sub(1);
            }

            // ins_a_bus
            0x08 => {
                self.burn_cycles(bus, 2);
                self.a = bus.bus_read(&mut self.icount);
            }

            // in_a_p1
            0x09 => {
                self.burn_cycles(bus, 2);
                self.a = bus.p1_read(&mut self.icount) & self.p1;
            }

            // in_a_p2
            0x0a => {
                self.burn_cycles(bus, 2);
                self.a = bus.p2_read(&mut self.icount) & self.p2;
            }

            // movd_a_p4..p7
            0x0c..=0x0f => {
                self.burn_cycles(bus, 2);
                self.expander_operation(bus, EXPANDER_OP_READ, 4 + (opcode & 3));
            }

            // inc_xr0, inc_xr1
            0x10 | 0x11 => {
                self.burn_cycles(bus, 1);
                let at = self.r(opcode & 1);
                self.ram_w(at, self.ram_r(at).wrapping_add(1));
            }

            // jb_0..jb_7
            0x12 | 0x32 | 0x52 | 0x72 | 0x92 | 0xb2 | 0xd2 | 0xf2 => {
                self.burn_cycles(bus, 2);
                let taken = (self.a & (1 << (opcode >> 5))) != 0;
                self.execute_jcc(bus, taken);
            }

            // adc_a_n
            0x13 => {
                self.burn_cycles(bus, 2);
                let d = self.argument_fetch(bus);
                self.execute_addc(d);
            }

            // call_0..call_7
            0x14 | 0x34 | 0x54 | 0x74 | 0x94 | 0xb4 | 0xd4 | 0xf4 => {
                self.burn_cycles(bus, 2);
                let lo = self.argument_fetch(bus);
                self.execute_call(u16::from(lo) | (u16::from(opcode & 0xe0) << 3));
            }

            // dis_i
            0x15 => {
                self.burn_cycles(bus, 1);
                self.xirq_enabled = false;
            }

            // jtf
            0x16 => {
                self.burn_cycles(bus, 2);
                let taken = self.timer_flag;
                self.execute_jcc(bus, taken);
                self.timer_flag = false;
            }

            // inc_a
            0x17 => {
                self.burn_cycles(bus, 1);
                self.a = self.a.wrapping_add(1);
            }

            // inc_r0..r7
            0x18..=0x1f => {
                self.burn_cycles(bus, 1);
                self.set_r(opcode, self.r(opcode).wrapping_add(1));
            }

            // xch_a_xr0, xch_a_xr1
            0x20 | 0x21 => {
                self.burn_cycles(bus, 1);
                let at = self.r(opcode & 1);
                let tmp = self.a;
                self.a = self.ram_r(at);
                self.ram_w(at, tmp);
            }

            // mov_a_n
            0x23 => {
                self.burn_cycles(bus, 2);
                self.a = self.argument_fetch(bus);
            }

            // en_tcnti
            0x25 => {
                self.burn_cycles(bus, 1);
                self.tirq_enabled = true;
            }

            // jnt_0
            0x26 => {
                self.burn_cycles(bus, 2);
                let taken = !bus.t0(&mut self.icount);
                self.execute_jcc(bus, taken);
            }

            // clr_a
            0x27 => {
                self.burn_cycles(bus, 1);
                self.a = 0;
            }

            // xch_a_r0..r7
            0x28..=0x2f => {
                self.burn_cycles(bus, 1);
                let tmp = self.a;
                self.a = self.r(opcode);
                self.set_r(opcode, tmp);
            }

            // xchd_a_xr0, xchd_a_xr1
            0x30 | 0x31 => {
                self.burn_cycles(bus, 1);
                let at = self.r(opcode & 1);
                let oldram = self.ram_r(at);
                self.ram_w(at, (oldram & 0xf0) | (self.a & 0x0f));
                self.a = (self.a & 0xf0) | (oldram & 0x0f);
            }

            // dis_tcnti
            0x35 => {
                self.burn_cycles(bus, 1);
                self.tirq_enabled = false;
                self.timer_overflow = false;
            }

            // jt_0
            0x36 => {
                self.burn_cycles(bus, 2);
                let taken = bus.t0(&mut self.icount);
                self.execute_jcc(bus, taken);
            }

            // cpl_a
            0x37 => {
                self.burn_cycles(bus, 1);
                self.a ^= 0xff;
            }

            // outl_p1_a
            0x39 => {
                self.burn_cycles(bus, 2);
                self.p1 = self.a;
                bus.p1_write(self.p1, &mut self.icount);
            }

            // outl_p2_a (p2_mask() is 0xff without UPI41_FEATURE)
            0x3a => {
                self.burn_cycles(bus, 2);
                self.p2 = self.a;
                bus.p2_write(self.p2, &mut self.icount);
            }

            // movd_p4_a..p7_a
            0x3c..=0x3f => {
                self.burn_cycles(bus, 2);
                self.expander_operation(bus, EXPANDER_OP_WRITE, 4 + (opcode & 3));
            }

            // orl_a_xr0, orl_a_xr1
            0x40 | 0x41 => {
                self.burn_cycles(bus, 1);
                self.a |= self.ram_r(self.r(opcode & 1));
            }

            // mov_a_t
            0x42 => {
                self.burn_cycles(bus, 1);
                self.a = self.timer;
            }

            // orl_a_n
            0x43 => {
                self.burn_cycles(bus, 2);
                self.a |= self.argument_fetch(bus);
            }

            // strt_cnt
            0x45 => {
                self.burn_cycles(bus, 1);
                if self.timecount_enabled & COUNTER_ENABLED == 0 {
                    self.t1_history = u8::from(bus.t1(&mut self.icount));
                }
                self.timecount_enabled = COUNTER_ENABLED;
            }

            // jnt_1
            0x46 => {
                self.burn_cycles(bus, 2);
                let taken = !bus.t1(&mut self.icount);
                self.execute_jcc(bus, taken);
            }

            // swap_a
            0x47 => {
                self.burn_cycles(bus, 1);
                self.a = self.a.rotate_left(4);
            }

            // orl_a_r0..r7
            0x48..=0x4f => {
                self.burn_cycles(bus, 1);
                self.a |= self.r(opcode);
            }

            // anl_a_xr0, anl_a_xr1
            0x50 | 0x51 => {
                self.burn_cycles(bus, 1);
                self.a &= self.ram_r(self.r(opcode & 1));
            }

            // anl_a_n
            0x53 => {
                self.burn_cycles(bus, 2);
                self.a &= self.argument_fetch(bus);
            }

            // strt_t
            0x55 => {
                self.burn_cycles(bus, 1);
                self.timecount_enabled = TIMER_ENABLED;
                self.prescaler = 0;
            }

            // jt_1
            0x56 => {
                self.burn_cycles(bus, 2);
                let taken = bus.t1(&mut self.icount);
                self.execute_jcc(bus, taken);
            }

            // da_a
            0x57 => {
                self.burn_cycles(bus, 1);

                if (self.a & 0x0f) > 0x09 || (self.psw & A_FLAG) != 0 {
                    if self.a > 0xf9 {
                        self.psw |= C_FLAG;
                    }
                    self.a = self.a.wrapping_add(0x06);
                }
                if (self.a & 0xf0) > 0x90 || (self.psw & C_FLAG) != 0 {
                    self.a = self.a.wrapping_add(0x60);
                    self.psw |= C_FLAG;
                }
            }

            // anl_a_r0..r7
            0x58..=0x5f => {
                self.burn_cycles(bus, 1);
                self.a &= self.r(opcode);
            }

            // add_a_xr0, add_a_xr1
            0x60 | 0x61 => {
                self.burn_cycles(bus, 1);
                let d = self.ram_r(self.r(opcode & 1));
                self.execute_add(d);
            }

            // mov_t_a
            0x62 => {
                self.burn_cycles(bus, 1);
                self.timer = self.a;
            }

            // stop_tcnt
            0x65 => {
                self.burn_cycles(bus, 1);
                self.timecount_enabled = 0;
            }

            // rrc_a
            0x67 => {
                self.burn_cycles(bus, 1);
                let newc = (self.a << 7) & C_FLAG;
                self.a = (self.a >> 1) | (self.psw & C_FLAG);
                self.psw = (self.psw & !C_FLAG) | newc;
            }

            // add_a_r0..r7
            0x68..=0x6f => {
                self.burn_cycles(bus, 1);
                let d = self.r(opcode);
                self.execute_add(d);
            }

            // adc_a_xr0, adc_a_xr1
            0x70 | 0x71 => {
                self.burn_cycles(bus, 1);
                let d = self.ram_r(self.r(opcode & 1));
                self.execute_addc(d);
            }

            // ent0_clk: no T0 clock function is attached, so MAME only logs
            0x75 => self.burn_cycles(bus, 1),

            // jf1
            0x76 => {
                self.burn_cycles(bus, 2);
                let taken = self.f1;
                self.execute_jcc(bus, taken);
            }

            // rr_a
            0x77 => {
                self.burn_cycles(bus, 1);
                self.a = self.a.rotate_right(1);
            }

            // adc_a_r0..r7
            0x78..=0x7f => {
                self.burn_cycles(bus, 1);
                let d = self.r(opcode);
                self.execute_addc(d);
            }

            // movx_a_xr0, movx_a_xr1
            0x80 | 0x81 => {
                self.burn_cycles(bus, 2);
                let at = self.r(opcode & 1);
                self.a = bus.io_read(at, &mut self.icount);
            }

            // ret
            0x83 => {
                self.burn_cycles(bus, 2);
                self.pull_pc();
            }

            // clr_f0
            0x85 => {
                self.burn_cycles(bus, 1);
                self.psw &= !F_FLAG;
            }

            // jni
            0x86 => {
                self.burn_cycles(bus, 2);
                self.irq_polled = !self.irq_state;
                let taken = self.irq_state;
                self.execute_jcc(bus, taken);
            }

            // orl_bus_n: bus_w(bus_r() | argument_fetch()). C++ leaves the
            // order of the two reads to the compiler; the bus is read first
            // here. Neither read moves the cycle count.
            0x88 => {
                self.burn_cycles(bus, 2);
                let b = bus.bus_read(&mut self.icount);
                let n = self.argument_fetch(bus);
                bus.bus_write(b | n, &mut self.icount);
            }

            // orl_p1_n
            0x89 => {
                self.burn_cycles(bus, 2);
                self.p1 |= self.argument_fetch(bus);
                bus.p1_write(self.p1, &mut self.icount);
            }

            // orl_p2_n
            0x8a => {
                self.burn_cycles(bus, 2);
                self.p2 |= self.argument_fetch(bus);
                bus.p2_write(self.p2, &mut self.icount);
            }

            // orld_p4_a..p7_a
            0x8c..=0x8f => {
                self.burn_cycles(bus, 2);
                self.expander_operation(bus, EXPANDER_OP_OR, 4 + (opcode & 3));
            }

            // movx_xr0_a, movx_xr1_a
            0x90 | 0x91 => {
                self.burn_cycles(bus, 2);
                let at = self.r(opcode & 1);
                bus.io_write(at, self.a, &mut self.icount);
            }

            // retr
            0x93 => {
                self.burn_cycles(bus, 2);

                // implicitly clear the IRQ in progress flip flop
                self.irq_in_progress = false;
                self.pull_pc_psw();
            }

            // cpl_f0
            0x95 => {
                self.burn_cycles(bus, 1);
                self.psw ^= F_FLAG;
            }

            // jnz
            0x96 => {
                self.burn_cycles(bus, 2);
                let taken = self.a != 0;
                self.execute_jcc(bus, taken);
            }

            // clr_c
            0x97 => {
                self.burn_cycles(bus, 1);
                self.psw &= !C_FLAG;
            }

            // anl_bus_n (see orl_bus_n for the order of the two reads)
            0x98 => {
                self.burn_cycles(bus, 2);
                let b = bus.bus_read(&mut self.icount);
                let n = self.argument_fetch(bus);
                bus.bus_write(b & n, &mut self.icount);
            }

            // anl_p1_n
            0x99 => {
                self.burn_cycles(bus, 2);
                self.p1 &= self.argument_fetch(bus);
                bus.p1_write(self.p1, &mut self.icount);
            }

            // anl_p2_n
            0x9a => {
                self.burn_cycles(bus, 2);
                self.p2 &= self.argument_fetch(bus);
                bus.p2_write(self.p2, &mut self.icount);
            }

            // anld_p4_a..p7_a
            0x9c..=0x9f => {
                self.burn_cycles(bus, 2);
                self.expander_operation(bus, EXPANDER_OP_AND, 4 + (opcode & 3));
            }

            // mov_xr0_a, mov_xr1_a
            0xa0 | 0xa1 => {
                self.burn_cycles(bus, 1);
                self.ram_w(self.r(opcode & 1), self.a);
            }

            // movp_a_xa: the page is that of the PC after the opcode fetch
            0xa3 => {
                self.burn_cycles(bus, 2);
                self.a = Self::program_r(bus, (self.pc & 0xf00) | u16::from(self.a));
            }

            // clr_f1
            0xa5 => {
                self.burn_cycles(bus, 1);
                self.f1 = false;
            }

            // cpl_c
            0xa7 => {
                self.burn_cycles(bus, 1);
                self.psw ^= C_FLAG;
            }

            // mov_r0_a..r7_a
            0xa8..=0xaf => {
                self.burn_cycles(bus, 1);
                self.set_r(opcode, self.a);
            }

            // mov_xr0_n, mov_xr1_n
            0xb0 | 0xb1 => {
                self.burn_cycles(bus, 2);
                let at = self.r(opcode & 1);
                let n = self.argument_fetch(bus);
                self.ram_w(at, n);
            }

            // jmpp_xa
            0xb3 => {
                self.burn_cycles(bus, 2);
                self.pc &= 0xf00;
                self.pc |= u16::from(Self::program_r(bus, self.pc | u16::from(self.a)));
            }

            // cpl_f1
            0xb5 => {
                self.burn_cycles(bus, 1);
                self.f1 = !self.f1;
            }

            // jf0
            0xb6 => {
                self.burn_cycles(bus, 2);
                let taken = (self.psw & F_FLAG) != 0;
                self.execute_jcc(bus, taken);
            }

            // mov_r0_n..r7_n
            0xb8..=0xbf => {
                self.burn_cycles(bus, 2);
                let n = self.argument_fetch(bus);
                self.set_r(opcode, n);
            }

            // sel_rb0
            0xc5 => {
                self.burn_cycles(bus, 1);
                self.psw &= !B_FLAG;
            }

            // jz
            0xc6 => {
                self.burn_cycles(bus, 2);
                let taken = self.a == 0;
                self.execute_jcc(bus, taken);
            }

            // mov_a_psw
            0xc7 => {
                self.burn_cycles(bus, 1);
                self.a = self.psw | 0x08;
            }

            // dec_r0..r7
            0xc8..=0xcf => {
                self.burn_cycles(bus, 1);
                self.set_r(opcode, self.r(opcode).wrapping_sub(1));
            }

            // xrl_a_xr0, xrl_a_xr1
            0xd0 | 0xd1 => {
                self.burn_cycles(bus, 1);
                self.a ^= self.ram_r(self.r(opcode & 1));
            }

            // xrl_a_n
            0xd3 => {
                self.burn_cycles(bus, 2);
                self.a ^= self.argument_fetch(bus);
            }

            // sel_rb1
            0xd5 => {
                self.burn_cycles(bus, 1);
                self.psw |= B_FLAG;
            }

            // mov_psw_a
            0xd7 => {
                self.burn_cycles(bus, 1);
                self.psw = self.a & !0x08;
            }

            // xrl_a_r0..r7
            0xd8..=0xdf => {
                self.burn_cycles(bus, 1);
                self.a ^= self.r(opcode);
            }

            // movp3_a_xa
            0xe3 => {
                self.burn_cycles(bus, 2);
                self.a = Self::program_r(bus, 0x300 | u16::from(self.a));
            }

            // sel_mb0
            0xe5 => {
                self.burn_cycles(bus, 1);
                self.a11 = 0x000;
            }

            // jnc
            0xe6 => {
                self.burn_cycles(bus, 2);
                let taken = (self.psw & C_FLAG) == 0;
                self.execute_jcc(bus, taken);
            }

            // rl_a
            0xe7 => {
                self.burn_cycles(bus, 1);
                self.a = self.a.rotate_left(1);
            }

            // djnz_r0..r7: the register drops before the offset is fetched
            0xe8..=0xef => {
                self.burn_cycles(bus, 2);
                let v = self.r(opcode).wrapping_sub(1);
                self.set_r(opcode, v);
                self.execute_jcc(bus, v != 0);
            }

            // mov_a_xr0, mov_a_xr1
            0xf0 | 0xf1 => {
                self.burn_cycles(bus, 1);
                self.a = self.ram_r(self.r(opcode & 1));
            }

            // sel_mb1
            0xf5 => {
                self.burn_cycles(bus, 1);
                self.a11 = 0x800;
            }

            // jc
            0xf6 => {
                self.burn_cycles(bus, 2);
                let taken = (self.psw & C_FLAG) != 0;
                self.execute_jcc(bus, taken);
            }

            // rlc_a
            0xf7 => {
                self.burn_cycles(bus, 1);
                let newc = self.a & C_FLAG;
                self.a = (self.a << 1) | (self.psw >> 7);
                self.psw = (self.psw & !C_FLAG) | newc;
            }

            // mov_a_r0..r7
            0xf8..=0xff => {
                self.burn_cycles(bus, 1);
                self.a = self.r(opcode);
            }
        }
    }
}

// -------------------------------------------------------------------------
// The MAME 0.221 core (`Core::Mame221`)
//
// A port of MAME 0.221 src/devices/cpu/mcs48/mcs48.cpp, same licence and
// copyright holders as above. In 0.221 each handler does its work first and
// RETURNS its cycle count; `execute_run` then takes the count off `m_icount`
// and, if the timer or counter is on, calls `burn_cycles`. So every bus,
// port, T0 and T1 callback made by a handler sees the count with that
// instruction's cycles still unspent. `check_irqs` returns a cycle count and
// is called once at the top of `execute_run`, from EN I, EN TCNTI and RETR,
// and (its count thrown away) from `burn_cycles` on a timer overflow.
// -------------------------------------------------------------------------

// status bits that 0.221 keeps the flags in: F1 lives only in m_sts, and F0
// is mirrored there by CLR F0 / CPL F0
const STS_F1: u8 = 0x08;
const STS_F0: u8 = 0x04;

impl Mcs48 {
    /// 0.221 `device_reset`: PSW bit 3 is set, F1 goes with `m_sts`, and
    /// `m_irq_polled` is left alone.
    fn reset_221<B: Mcs48Bus>(&mut self, bus: &mut B) {
        // confirmed from reset description
        self.pc = 0;
        self.psw = (self.psw & (C_FLAG | A_FLAG)) | 0x08;
        self.a11 = 0x000;
        self.dbbo = 0xff;
        bus.bus_write(0xff, &mut self.icount);
        self.p1 = 0xff;
        self.p2 = 0xff;
        bus.p1_write(self.p1, &mut self.icount);
        bus.p2_write(self.p2, &mut self.icount);
        self.tirq_enabled = false;
        self.xirq_enabled = false;
        self.timecount_enabled = 0;
        self.timer_flag = false;
        self.sts = 0;
        self.flags_enabled = false;
        self.dma_enabled = false;

        // confirmed from interrupt logic description
        self.irq_in_progress = false;
        self.timer_overflow = false;
    }

    /// 0.221 `push_pc_psw`: PSW bit 3 stays as it is.
    fn push_pc_psw_221(&mut self) {
        let sp = self.psw & 0x07;
        self.ram_w(8 + 2 * sp, self.pc as u8);
        self.ram_w(
            9 + 2 * sp,
            (((self.pc >> 8) & 0x0f) as u8) | (self.psw & 0xf0),
        );
        self.psw = (self.psw & 0xf8) | ((sp + 1) & 0x07);
    }

    /// 0.221 `pull_pc_psw`: PSW bit 3 comes back set, and the PC keeps all
    /// twelve bits whether or not an interrupt is in progress.
    fn pull_pc_psw_221(&mut self) {
        let sp = self.psw.wrapping_sub(1) & 0x07;
        self.pc = u16::from(self.ram_r(8 + 2 * sp));
        self.pc |= u16::from(self.ram_r(9 + 2 * sp)) << 8;
        self.psw = (((self.pc >> 8) & 0xf0) as u8) | 0x08 | sp;
        self.pc &= 0xfff;
    }

    /// 0.221 `pull_pc`.
    fn pull_pc_221(&mut self) {
        let sp = self.psw.wrapping_sub(1) & 0x07;
        self.pc = u16::from(self.ram_r(8 + 2 * sp));
        self.pc |= u16::from(self.ram_r(9 + 2 * sp)) << 8;
        self.pc &= 0xfff;
        self.psw = (self.psw & 0xf0) | 0x08 | sp;
    }

    /// 0.221 `execute_call`.
    fn execute_call_221(&mut self, address: u16) {
        self.push_pc_psw_221();
        self.execute_jmp(address);
    }

    /// 0.221 `execute_jcc`: the page is that of `m_pc - 1` after the offset
    /// fetch. That is the offset byte's page, except where the fetch wrapped
    /// the PC inside its 2K bank: an offset byte at 0x7ff gives page 0xf00
    /// (0 - 1 as a 16-bit number), one at 0xfff gives page 0x700.
    fn execute_jcc_221<B: Mcs48Bus>(&mut self, bus: &mut B, result: bool) {
        let offset = self.argument_fetch(bus);
        if result {
            self.pc = (self.pc.wrapping_sub(1) & 0xf00) | u16::from(offset);
        }
    }

    /// 0.221 `check_irqs`: returns the cycles the vectoring took (0 or 2).
    fn check_irqs_221<B: Mcs48Bus>(&mut self, bus: &mut B) -> i32 {
        // if something is in progress, we do nothing
        if self.irq_in_progress {
            return 0;
        }

        // external interrupts take priority
        if (self.irq_state || (self.sts & STS_IBF) != 0) && self.xirq_enabled {
            self.irq_in_progress = true;

            // force JNI to be taken (hack): the PC still points past the JNI,
            // so the byte before it is the JNI's offset
            if self.irq_polled {
                let at = self.pc.wrapping_sub(1);
                self.pc = (at & 0xf00) | u16::from(Self::program_r(bus, at));
            }

            // transfer to location 0x03
            self.push_pc_psw_221();
            self.pc = 0x03;

            // (standard_irq_callback(0) has nothing attached)
            return 2;
        }

        // timer overflow interrupts follow
        if self.timer_overflow && self.tirq_enabled {
            self.irq_in_progress = true;

            // transfer to location 0x07
            self.push_pc_psw_221();
            self.pc = 0x07;

            // timer overflow flip-flop is reset once taken
            self.timer_overflow = false;
            return 2;
        }
        0
    }

    /// 0.221 `burn_cycles`: timers and counters only; the cycle count has
    /// already come off `m_icount` in `execute_run`.
    fn burn_cycles_221<B: Mcs48Bus>(&mut self, bus: &mut B, count: i32) {
        let mut timerover = false;

        // if the timer is enabled, accumulate prescaler cycles
        if self.timecount_enabled & TIMER_ENABLED != 0 {
            let oldtimer = self.timer;
            self.prescaler = self.prescaler.wrapping_add(count as u8);
            self.timer = self.timer.wrapping_add(self.prescaler >> 5);
            self.prescaler &= 0x1f;
            timerover = oldtimer != 0 && self.timer == 0;
        }
        // if the counter is enabled, poll the T1 test input once for each
        // cycle
        else if self.timecount_enabled & COUNTER_ENABLED != 0 {
            for _ in 0..count {
                self.t1_history = (self.t1_history << 1) | u8::from(bus.t1(&mut self.icount));
                if (self.t1_history & 3) == 2 {
                    // `timerover = (++m_timer == 0)`: an assignment, so a
                    // later edge in the same call would take the overflow
                    // back
                    self.timer = self.timer.wrapping_add(1);
                    timerover = self.timer == 0;
                }
            }
        }

        // if either source caused a timer overflow, set the flags and check
        // IRQs
        if timerover {
            self.timer_flag = true;

            // according to the docs, if an overflow occurs with interrupts
            // disabled, the overflow is not stored
            if self.tirq_enabled {
                self.timer_overflow = true;
                // the cycles this returns are thrown away: an interrupt taken
                // from here costs nothing
                self.check_irqs_221(bus);
            }
        }
    }

    /// The top of 0.221's `execute_run`: "external interrupts may have been
    /// set since we last checked".
    fn slice_start_221<B: Mcs48Bus>(&mut self, bus: &mut B) {
        let curcycles = self.check_irqs_221(bus);
        self.icount -= curcycles;
        if self.timecount_enabled != 0 {
            self.burn_cycles_221(bus, curcycles);
        }
    }

    /// One turn of the loop in 0.221's `execute_run`.
    fn instruction_221<B: Mcs48Bus>(&mut self, bus: &mut B) {
        // fetch next opcode
        self.prevpc = self.pc;
        self.irq_polled = false;
        let opcode = self.opcode_fetch(bus);

        // process opcode and count cycles
        let curcycles = self.execute_opcode_221(bus, opcode);

        // burn the cycles
        self.icount -= curcycles;
        if self.timecount_enabled != 0 {
            self.burn_cycles_221(bus, curcycles);
        }
    }

    /// 0.221 `execute_run`.
    fn execute_run_221<B: Mcs48Bus>(&mut self, bus: &mut B) {
        self.slice_start_221(bus);

        // iterate over remaining cycles, guaranteeing at least one instruction
        loop {
            self.instruction_221(bus);
            if self.icount <= 0 {
                break;
            }
        }
    }

    /// One handler of 0.221's `s_mcs48_opcodes` (the table itself is the same
    /// as 0.264's). The value is the handler's cycle count; nothing has come
    /// off `icount` while the handler runs.
    fn execute_opcode_221<B: Mcs48Bus>(&mut self, bus: &mut B, opcode: u8) -> i32 {
        match opcode {
            // illegal (MAME also logs the opcode byte, read back through the
            // program cache; that read is not made here)
            0x01
            | 0x06
            | 0x0b
            | 0x22
            | 0x33
            | 0x38
            | 0x3b
            | 0x63
            | 0x66
            | 0x73
            | 0x82
            | 0x87
            | 0x8b
            | 0x9b
            | 0xa2
            | 0xa6
            | 0xb7
            | 0xc0..=0xc3
            | 0xd6
            | 0xe0..=0xe2
            | 0xf3 => 1,

            // nop
            0x00 => 1,

            // outl_bus_a
            0x02 => {
                bus.bus_write(self.a, &mut self.icount);
                2
            }

            // add_a_n
            0x03 => {
                let d = self.argument_fetch(bus);
                self.execute_add(d);
                2
            }

            // jmp_0..jmp_7
            0x04 | 0x24 | 0x44 | 0x64 | 0x84 | 0xa4 | 0xc4 | 0xe4 => {
                let lo = self.argument_fetch(bus);
                self.execute_jmp(u16::from(lo) | (u16::from(opcode & 0xe0) << 3));
                2
            }

            // en_i: interrupts are checked inside the handler
            0x05 => {
                self.xirq_enabled = true;
                1 + self.check_irqs_221(bus)
            }

            // dec_a
            0x07 => {
                self.a = self.a.wrapping_sub(1);
                1
            }

            // ins_a_bus
            0x08 => {
                self.a = bus.bus_read(&mut self.icount);
                2
            }

            // in_a_p1
            0x09 => {
                self.a = bus.p1_read(&mut self.icount) & self.p1;
                2
            }

            // in_a_p2
            0x0a => {
                self.a = bus.p2_read(&mut self.icount) & self.p2;
                2
            }

            // movd_a_p4..p7
            0x0c..=0x0f => {
                self.expander_operation(bus, EXPANDER_OP_READ, 4 + (opcode & 3));
                2
            }

            // inc_xr0, inc_xr1
            0x10 | 0x11 => {
                let at = self.r(opcode & 1);
                self.ram_w(at, self.ram_r(at).wrapping_add(1));
                1
            }

            // jb_0..jb_7
            0x12 | 0x32 | 0x52 | 0x72 | 0x92 | 0xb2 | 0xd2 | 0xf2 => {
                let taken = (self.a & (1 << (opcode >> 5))) != 0;
                self.execute_jcc_221(bus, taken);
                2
            }

            // adc_a_n
            0x13 => {
                let d = self.argument_fetch(bus);
                self.execute_addc(d);
                2
            }

            // call_0..call_7
            0x14 | 0x34 | 0x54 | 0x74 | 0x94 | 0xb4 | 0xd4 | 0xf4 => {
                let lo = self.argument_fetch(bus);
                self.execute_call_221(u16::from(lo) | (u16::from(opcode & 0xe0) << 3));
                2
            }

            // dis_i
            0x15 => {
                self.xirq_enabled = false;
                1
            }

            // jtf: the flag is read before this instruction's own cycles
            // reach the timer
            0x16 => {
                let taken = self.timer_flag;
                self.execute_jcc_221(bus, taken);
                self.timer_flag = false;
                2
            }

            // inc_a
            0x17 => {
                self.a = self.a.wrapping_add(1);
                1
            }

            // inc_r0..r7
            0x18..=0x1f => {
                self.set_r(opcode, self.r(opcode).wrapping_add(1));
                1
            }

            // xch_a_xr0, xch_a_xr1
            0x20 | 0x21 => {
                let at = self.r(opcode & 1);
                let tmp = self.a;
                self.a = self.ram_r(at);
                self.ram_w(at, tmp);
                1
            }

            // mov_a_n
            0x23 => {
                self.a = self.argument_fetch(bus);
                2
            }

            // en_tcnti: interrupts are checked inside the handler
            0x25 => {
                self.tirq_enabled = true;
                1 + self.check_irqs_221(bus)
            }

            // jnt_0
            0x26 => {
                let taken = !bus.t0(&mut self.icount);
                self.execute_jcc_221(bus, taken);
                2
            }

            // clr_a
            0x27 => {
                self.a = 0;
                1
            }

            // xch_a_r0..r7
            0x28..=0x2f => {
                let tmp = self.a;
                self.a = self.r(opcode);
                self.set_r(opcode, tmp);
                1
            }

            // xchd_a_xr0, xchd_a_xr1
            0x30 | 0x31 => {
                let at = self.r(opcode & 1);
                let oldram = self.ram_r(at);
                self.ram_w(at, (oldram & 0xf0) | (self.a & 0x0f));
                self.a = (self.a & 0xf0) | (oldram & 0x0f);
                1
            }

            // dis_tcnti
            0x35 => {
                self.tirq_enabled = false;
                self.timer_overflow = false;
                1
            }

            // jt_0
            0x36 => {
                let taken = bus.t0(&mut self.icount);
                self.execute_jcc_221(bus, taken);
                2
            }

            // cpl_a
            0x37 => {
                self.a ^= 0xff;
                1
            }

            // outl_p1_a
            0x39 => {
                self.p1 = self.a;
                bus.p1_write(self.p1, &mut self.icount);
                2
            }

            // outl_p2_a (p2_mask() is 0xff without UPI41_FEATURE)
            0x3a => {
                self.p2 = self.a;
                bus.p2_write(self.p2, &mut self.icount);
                2
            }

            // movd_p4_a..p7_a
            0x3c..=0x3f => {
                self.expander_operation(bus, EXPANDER_OP_WRITE, 4 + (opcode & 3));
                2
            }

            // orl_a_xr0, orl_a_xr1
            0x40 | 0x41 => {
                self.a |= self.ram_r(self.r(opcode & 1));
                1
            }

            // mov_a_t: one more than the timer while the timer (not the
            // counter) runs
            0x42 => {
                self.a = self
                    .timer
                    .wrapping_add(u8::from(self.timecount_enabled & TIMER_ENABLED != 0));
                1
            }

            // orl_a_n
            0x43 => {
                self.a |= self.argument_fetch(bus);
                2
            }

            // strt_cnt: T1 is sampled every time, counter already on or not;
            // this instruction's own cycle is then polled as well
            0x45 => {
                self.timecount_enabled = COUNTER_ENABLED;
                self.t1_history = u8::from(bus.t1(&mut self.icount));
                1
            }

            // jnt_1
            0x46 => {
                let taken = !bus.t1(&mut self.icount);
                self.execute_jcc_221(bus, taken);
                2
            }

            // swap_a
            0x47 => {
                self.a = self.a.rotate_left(4);
                1
            }

            // orl_a_r0..r7
            0x48..=0x4f => {
                self.a |= self.r(opcode);
                1
            }

            // anl_a_xr0, anl_a_xr1
            0x50 | 0x51 => {
                self.a &= self.ram_r(self.r(opcode & 1));
                1
            }

            // anl_a_n
            0x53 => {
                self.a &= self.argument_fetch(bus);
                2
            }

            // strt_t: the prescaler is cleared, then this instruction's own
            // cycle counts into it
            0x55 => {
                self.timecount_enabled = TIMER_ENABLED;
                self.prescaler = 0;
                1
            }

            // jt_1
            0x56 => {
                let taken = bus.t1(&mut self.icount);
                self.execute_jcc_221(bus, taken);
                2
            }

            // da_a
            0x57 => {
                if (self.a & 0x0f) > 0x09 || (self.psw & A_FLAG) != 0 {
                    self.a = self.a.wrapping_add(0x06);
                    if (self.a & 0xf0) == 0x00 {
                        self.psw |= C_FLAG;
                    }
                }
                if (self.a & 0xf0) > 0x90 || (self.psw & C_FLAG) != 0 {
                    self.a = self.a.wrapping_add(0x60);
                    self.psw |= C_FLAG;
                } else {
                    self.psw &= !C_FLAG;
                }
                1
            }

            // anl_a_r0..r7
            0x58..=0x5f => {
                self.a &= self.r(opcode);
                1
            }

            // add_a_xr0, add_a_xr1
            0x60 | 0x61 => {
                let d = self.ram_r(self.r(opcode & 1));
                self.execute_add(d);
                1
            }

            // mov_t_a
            0x62 => {
                self.timer = self.a;
                1
            }

            // stop_tcnt: off before this instruction's own cycle is burnt, so
            // that cycle is not counted
            0x65 => {
                self.timecount_enabled = 0;
                1
            }

            // rrc_a
            0x67 => {
                let newc = (self.a << 7) & C_FLAG;
                self.a = (self.a >> 1) | (self.psw & C_FLAG);
                self.psw = (self.psw & !C_FLAG) | newc;
                1
            }

            // add_a_r0..r7
            0x68..=0x6f => {
                let d = self.r(opcode);
                self.execute_add(d);
                1
            }

            // adc_a_xr0, adc_a_xr1
            0x70 | 0x71 => {
                let d = self.ram_r(self.r(opcode & 1));
                self.execute_addc(d);
                1
            }

            // ent0_clk: no T0 clock function is attached, so MAME only logs
            0x75 => 1,

            // jf1 (F1 is a bit of m_sts)
            0x76 => {
                let taken = (self.sts & STS_F1) != 0;
                self.execute_jcc_221(bus, taken);
                2
            }

            // rr_a
            0x77 => {
                self.a = self.a.rotate_right(1);
                1
            }

            // adc_a_r0..r7
            0x78..=0x7f => {
                let d = self.r(opcode);
                self.execute_addc(d);
                1
            }

            // movx_a_xr0, movx_a_xr1
            0x80 | 0x81 => {
                let at = self.r(opcode & 1);
                self.a = bus.io_read(at, &mut self.icount);
                2
            }

            // ret
            0x83 => {
                self.pull_pc_221();
                2
            }

            // clr_f0
            0x85 => {
                self.psw &= !F_FLAG;
                self.sts &= !STS_F0;
                1
            }

            // jni
            0x86 => {
                self.irq_polled = !self.irq_state;
                let taken = self.irq_state;
                self.execute_jcc_221(bus, taken);
                2
            }

            // orl_bus_n (the bus is read before the argument, as in the
            // 0.264 port; C++ leaves the order open)
            0x88 => {
                let b = bus.bus_read(&mut self.icount);
                let n = self.argument_fetch(bus);
                bus.bus_write(b | n, &mut self.icount);
                2
            }

            // orl_p1_n
            0x89 => {
                self.p1 |= self.argument_fetch(bus);
                bus.p1_write(self.p1, &mut self.icount);
                2
            }

            // orl_p2_n
            0x8a => {
                self.p2 |= self.argument_fetch(bus);
                bus.p2_write(self.p2, &mut self.icount);
                2
            }

            // orld_p4_a..p7_a
            0x8c..=0x8f => {
                self.expander_operation(bus, EXPANDER_OP_OR, 4 + (opcode & 3));
                2
            }

            // movx_xr0_a, movx_xr1_a
            0x90 | 0x91 => {
                let at = self.r(opcode & 1);
                bus.io_write(at, self.a, &mut self.icount);
                2
            }

            // retr: implicitly clear the IRQ in progress flip flop and
            // re-check interrupts
            0x93 => {
                self.pull_pc_psw_221();
                self.irq_in_progress = false;
                2 + self.check_irqs_221(bus)
            }

            // cpl_f0
            0x95 => {
                self.psw ^= F_FLAG;
                self.sts ^= STS_F0;
                1
            }

            // jnz
            0x96 => {
                let taken = self.a != 0;
                self.execute_jcc_221(bus, taken);
                2
            }

            // clr_c
            0x97 => {
                self.psw &= !C_FLAG;
                1
            }

            // anl_bus_n
            0x98 => {
                let b = bus.bus_read(&mut self.icount);
                let n = self.argument_fetch(bus);
                bus.bus_write(b & n, &mut self.icount);
                2
            }

            // anl_p1_n
            0x99 => {
                self.p1 &= self.argument_fetch(bus);
                bus.p1_write(self.p1, &mut self.icount);
                2
            }

            // anl_p2_n
            0x9a => {
                self.p2 &= self.argument_fetch(bus);
                bus.p2_write(self.p2, &mut self.icount);
                2
            }

            // anld_p4_a..p7_a
            0x9c..=0x9f => {
                self.expander_operation(bus, EXPANDER_OP_AND, 4 + (opcode & 3));
                2
            }

            // mov_xr0_a, mov_xr1_a
            0xa0 | 0xa1 => {
                self.ram_w(self.r(opcode & 1), self.a);
                1
            }

            // movp_a_xa
            0xa3 => {
                self.a = Self::program_r(bus, (self.pc & 0xf00) | u16::from(self.a));
                2
            }

            // clr_f1
            0xa5 => {
                self.sts &= !STS_F1;
                1
            }

            // cpl_c
            0xa7 => {
                self.psw ^= C_FLAG;
                1
            }

            // mov_r0_a..r7_a
            0xa8..=0xaf => {
                self.set_r(opcode, self.a);
                1
            }

            // mov_xr0_n, mov_xr1_n
            0xb0 | 0xb1 => {
                let at = self.r(opcode & 1);
                let n = self.argument_fetch(bus);
                self.ram_w(at, n);
                2
            }

            // jmpp_xa
            0xb3 => {
                self.pc &= 0xf00;
                self.pc |= u16::from(Self::program_r(bus, self.pc | u16::from(self.a)));
                2
            }

            // cpl_f1
            0xb5 => {
                self.sts ^= STS_F1;
                1
            }

            // jf0
            0xb6 => {
                let taken = (self.psw & F_FLAG) != 0;
                self.execute_jcc_221(bus, taken);
                2
            }

            // mov_r0_n..r7_n
            0xb8..=0xbf => {
                let n = self.argument_fetch(bus);
                self.set_r(opcode, n);
                2
            }

            // sel_rb0
            0xc5 => {
                self.psw &= !B_FLAG;
                1
            }

            // jz
            0xc6 => {
                let taken = self.a == 0;
                self.execute_jcc_221(bus, taken);
                2
            }

            // mov_a_psw: the PSW as stored, bit 3 and all
            0xc7 => {
                self.a = self.psw;
                1
            }

            // dec_r0..r7
            0xc8..=0xcf => {
                self.set_r(opcode, self.r(opcode).wrapping_sub(1));
                1
            }

            // xrl_a_xr0, xrl_a_xr1
            0xd0 | 0xd1 => {
                self.a ^= self.ram_r(self.r(opcode & 1));
                1
            }

            // xrl_a_n
            0xd3 => {
                self.a ^= self.argument_fetch(bus);
                2
            }

            // sel_rb1
            0xd5 => {
                self.psw |= B_FLAG;
                1
            }

            // mov_psw_a: all eight bits, bit 3 included
            0xd7 => {
                self.psw = self.a;
                1
            }

            // xrl_a_r0..r7
            0xd8..=0xdf => {
                self.a ^= self.r(opcode);
                1
            }

            // movp3_a_xa
            0xe3 => {
                self.a = Self::program_r(bus, 0x300 | u16::from(self.a));
                2
            }

            // sel_mb0
            0xe5 => {
                self.a11 = 0x000;
                1
            }

            // jnc
            0xe6 => {
                let taken = (self.psw & C_FLAG) == 0;
                self.execute_jcc_221(bus, taken);
                2
            }

            // rl_a
            0xe7 => {
                self.a = self.a.rotate_left(1);
                1
            }

            // djnz_r0..r7
            0xe8..=0xef => {
                let v = self.r(opcode).wrapping_sub(1);
                self.set_r(opcode, v);
                self.execute_jcc_221(bus, v != 0);
                2
            }

            // mov_a_xr0, mov_a_xr1
            0xf0 | 0xf1 => {
                self.a = self.ram_r(self.r(opcode & 1));
                1
            }

            // sel_mb1
            0xf5 => {
                self.a11 = 0x800;
                1
            }

            // jc
            0xf6 => {
                let taken = (self.psw & C_FLAG) != 0;
                self.execute_jcc_221(bus, taken);
                2
            }

            // rlc_a
            0xf7 => {
                let newc = self.a & C_FLAG;
                self.a = (self.a << 1) | (self.psw >> 7);
                self.psw = (self.psw & !C_FLAG) | newc;
                1
            }

            // mov_a_r0..r7
            0xf8..=0xff => {
                self.a = self.r(opcode);
                1
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A bus with a hand-written program, and a record of what reached it.
    struct FakeBus {
        rom: Vec<u8>,
        io: [u8; 256],
        bus_in: u8,
        p1_in: u8,
        p2_in: u8,
        t0: bool,
        /// T1 levels handed out one per poll; the last one repeats.
        t1: Vec<bool>,
        t1_at: usize,
        /// (what, value, icount as the callback saw it)
        log: Vec<(&'static str, u8, i32)>,
        expander: Vec<(u8, u8, u8)>,
    }

    impl FakeBus {
        fn new() -> Self {
            Self {
                rom: vec![0; 0x1000],
                io: [0; 256],
                bus_in: 0xff,
                p1_in: 0xff,
                p2_in: 0xff,
                t0: false,
                t1: vec![false],
                t1_at: 0,
                log: Vec::new(),
                expander: Vec::new(),
            }
        }
        fn put(&mut self, at: usize, bytes: &[u8]) {
            self.rom[at..at + bytes.len()].copy_from_slice(bytes);
        }
    }

    impl Mcs48Bus for FakeBus {
        fn rom(&mut self, addr: u16) -> u8 {
            self.rom[usize::from(addr)]
        }
        fn io_read(&mut self, addr: u8, icount: &mut i32) -> u8 {
            self.log.push(("io_r", addr, *icount));
            self.io[usize::from(addr)]
        }
        fn io_write(&mut self, addr: u8, data: u8, icount: &mut i32) {
            self.log.push(("io_w", addr, *icount));
            self.io[usize::from(addr)] = data;
        }
        fn bus_read(&mut self, icount: &mut i32) -> u8 {
            self.log.push(("bus_r", self.bus_in, *icount));
            self.bus_in
        }
        fn bus_write(&mut self, data: u8, icount: &mut i32) {
            self.log.push(("bus_w", data, *icount));
        }
        fn p1_read(&mut self, icount: &mut i32) -> u8 {
            self.log.push(("p1_r", self.p1_in, *icount));
            self.p1_in
        }
        fn p1_write(&mut self, data: u8, icount: &mut i32) {
            self.log.push(("p1_w", data, *icount));
        }
        fn p2_read(&mut self, icount: &mut i32) -> u8 {
            self.log.push(("p2_r", self.p2_in, *icount));
            self.p2_in
        }
        fn p2_write(&mut self, data: u8, icount: &mut i32) {
            self.log.push(("p2_w", data, *icount));
        }
        fn t0(&mut self, icount: &mut i32) -> bool {
            self.log.push(("t0", u8::from(self.t0), *icount));
            self.t0
        }
        fn t1(&mut self, icount: &mut i32) -> bool {
            let v = self.t1[self.t1_at.min(self.t1.len() - 1)];
            self.t1_at += 1;
            self.log.push(("t1", u8::from(v), *icount));
            v
        }
        fn expander(&mut self, port: u8, data: u8, op: u8) -> u8 {
            self.expander.push((port, data, op));
            0
        }
    }

    /// Run for `cycles` and return how many were spent.
    fn run(cpu: &mut Mcs48, bus: &mut FakeBus, cycles: i32) -> i32 {
        cpu.icount = cycles;
        cpu.execute_run(bus);
        cycles - cpu.icount
    }

    /// One instruction (a slice of one cycle always ends after it).
    fn step(cpu: &mut Mcs48, bus: &mut FakeBus) -> i32 {
        run(cpu, bus, 1)
    }

    fn fresh(bus: &mut FakeBus) -> Mcs48 {
        let mut cpu = Mcs48::new();
        cpu.reset(bus);
        bus.log.clear();
        cpu
    }

    #[test]
    fn power_on_and_reset() {
        let mut bus = FakeBus::new();
        let mut cpu = Mcs48::new();
        assert_eq!(cpu.ea, 1);
        assert_eq!((cpu.p1, cpu.p2, cpu.dbbo), (0, 0, 0));
        cpu.psw = 0xff;
        cpu.a = 0x5a;
        cpu.timer = 0x77;
        cpu.a11 = 0x800;
        cpu.irq_in_progress = true;
        cpu.xirq_enabled = true;
        cpu.tirq_enabled = true;
        cpu.timecount_enabled = TIMER_ENABLED;
        cpu.pc = 0x123;
        cpu.icount = 9;
        cpu.reset(&mut bus);
        // the bus first, then port 1, then port 2, all 0xff
        assert_eq!(
            bus.log,
            vec![("bus_w", 0xff, 9), ("p1_w", 0xff, 9), ("p2_w", 0xff, 9)]
        );
        assert_eq!(cpu.pc, 0);
        assert_eq!(cpu.psw, C_FLAG | A_FLAG);
        assert_eq!((cpu.p1, cpu.p2, cpu.dbbo), (0xff, 0xff, 0xff));
        assert_eq!(cpu.a11, 0);
        assert!(!cpu.irq_in_progress && !cpu.xirq_enabled && !cpu.tirq_enabled);
        assert_eq!(cpu.timecount_enabled, 0);
        // reset leaves these alone
        assert_eq!((cpu.a, cpu.timer), (0x5a, 0x77));
    }

    #[test]
    fn cycle_counts_of_a_mixed_program() {
        let mut bus = FakeBus::new();
        bus.put(
            0,
            &[
                0x00, // NOP            1
                0x23, 0x12, // MOV A,#12     2
                0x17, // INC A          1
                0x03, 0x30, // ADD A,#30     2
                0xa8, // MOV R0,A       1
                0xb9, 0x20, // MOV R1,#20    2
                0xa1, // MOV @R1,A      1
                0x91, // MOVX @R1,A     2
                0x39, // OUTL P1,A      2
                0x01, // illegal        1
                0x04, 0x40, // JMP 040       2
            ],
        );
        let mut cpu = fresh(&mut bus);
        let spent: Vec<i32> = (0..11).map(|_| step(&mut cpu, &mut bus)).collect();
        assert_eq!(spent, vec![1, 2, 1, 2, 1, 2, 1, 2, 2, 1, 2]);
        assert_eq!(cpu.pc, 0x040);
        assert_eq!(cpu.a, 0x43);
        assert_eq!(cpu.ram[0], 0x43);
        assert_eq!(cpu.ram[0x20], 0x43);
        assert_eq!(bus.io[0x20], 0x43);
        // both cycles of a two-cycle instruction are gone before its bus
        // access: a one-cycle slice shows -1 to the callback
        assert_eq!(bus.log, vec![("io_w", 0x20, -1), ("p1_w", 0x43, -1)]);

        // the same program in one slice spends the same 17 cycles, and a slice
        // that ends inside a two-cycle instruction overruns by one
        let mut cpu = fresh(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 17), 17);
        assert_eq!(cpu.pc, 0x040);
        let mut cpu = fresh(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 2), 3);
        assert_eq!(cpu.pc, 0x003);
    }

    /// Cycle counts of all 256 opcodes, taken from the `burn_cycles` argument
    /// of each handler named in MAME's `s_mcs48_opcodes`.
    #[test]
    fn cycle_count_of_every_opcode() {
        #[rustfmt::skip]
        const CYCLES: [i32; 256] = [
            1, 1, 2, 2, 2, 1, 1, 1, 2, 2, 2, 1, 2, 2, 2, 2, // 00
            1, 1, 2, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 10
            1, 1, 1, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 20
            1, 1, 2, 1, 2, 1, 2, 1, 1, 2, 2, 1, 2, 2, 2, 2, // 30
            1, 1, 1, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 40
            1, 1, 2, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 50
            1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 60
            1, 1, 2, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 70
            2, 2, 1, 2, 2, 1, 2, 1, 2, 2, 2, 1, 2, 2, 2, 2, // 80
            2, 2, 2, 2, 2, 1, 2, 1, 2, 2, 2, 1, 2, 2, 2, 2, // 90
            1, 1, 1, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // A0
            2, 2, 2, 2, 2, 1, 2, 1, 2, 2, 2, 2, 2, 2, 2, 2, // B0
            1, 1, 1, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // C0
            1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // D0
            1, 1, 1, 2, 2, 1, 2, 1, 2, 2, 2, 2, 2, 2, 2, 2, // E0
            1, 1, 2, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // F0
        ];
        const ILLEGAL: [u8; 26] = [
            0x01, 0x06, 0x0b, 0x22, 0x33, 0x38, 0x3b, 0x63, 0x66, 0x73, 0x82, 0x87, 0x8b, 0x9b,
            0xa2, 0xa6, 0xb7, 0xc0, 0xc1, 0xc2, 0xc3, 0xd6, 0xe0, 0xe1, 0xe2, 0xf3,
        ];
        for opcode in 0..=255u8 {
            // with the timer off, with the timer on, and with the counter on
            for mode in [0, TIMER_ENABLED, COUNTER_ENABLED] {
                let mut bus = FakeBus::new();
                bus.put(0x100, &[opcode, 0x80]);
                let mut cpu = fresh(&mut bus);
                cpu.pc = 0x100;
                cpu.timecount_enabled = mode;
                let before = cpu.clone();
                let spent = step(&mut cpu, &mut bus);
                assert_eq!(
                    spent,
                    CYCLES[usize::from(opcode)],
                    "opcode {opcode:02x} mode {mode}"
                );
                if ILLEGAL.contains(&opcode) && mode == 0 {
                    // an illegal opcode moves the PC by one and nothing else
                    let mut want = before;
                    want.pc = 0x101;
                    want.prevpc = 0x100;
                    want.icount = 0;
                    assert_eq!(cpu, want, "illegal opcode {opcode:02x}");
                    assert!(bus.log.is_empty());
                }
            }
        }
    }

    #[test]
    fn timer_overflow_raises_the_timer_interrupt() {
        let mut bus = FakeBus::new();
        bus.put(0x000, &[0x04, 0x10]); // JMP 010
        bus.put(0x007, &[0x1f, 0x93]); // INC R7; RETR
        bus.put(
            0x010,
            &[
                0x23, 0xff, // MOV A,#FF
                0x62, // MOV T,A
                0x25, // EN TCNTI
                0x55, // STRT T
                0x04, 0x15, // 015: JMP 015
            ],
        );
        let mut cpu = fresh(&mut bus);
        // 7 cycles to the loop, then 31 more: the prescaler is one short
        assert_eq!(run(&mut cpu, &mut bus, 7), 7);
        assert_eq!((cpu.pc, cpu.prescaler, cpu.timer), (0x015, 0, 0xff));
        assert_eq!(run(&mut cpu, &mut bus, 30), 30);
        assert_eq!((cpu.prescaler, cpu.timer), (30, 0xff));
        assert!(!cpu.timer_overflow && !cpu.timer_flag);
        // the 16th JMP carries the prescaler over 32: the timer wraps
        assert_eq!(step(&mut cpu, &mut bus), 2);
        assert_eq!((cpu.pc, cpu.prescaler, cpu.timer), (0x015, 0, 0x00));
        assert!(cpu.timer_overflow && cpu.timer_flag && !cpu.irq_in_progress);

        // the interrupt is taken before the next instruction: 2 cycles for
        // the vectoring and 1 for the handler's first instruction
        assert_eq!(step(&mut cpu, &mut bus), 3);
        assert_eq!(cpu.pc, 0x008);
        assert!(cpu.irq_in_progress && !cpu.timer_overflow && cpu.timer_flag);
        assert_eq!(cpu.psw & 0x07, 1);
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x15, 0x00));
        assert_eq!(cpu.ram[7], 1);
        // the vectoring's two cycles ran the prescaler as well
        assert_eq!(cpu.prescaler, 3);

        assert_eq!(step(&mut cpu, &mut bus), 2); // RETR
        assert_eq!(cpu.pc, 0x015);
        assert!(!cpu.irq_in_progress);
        assert_eq!(cpu.psw & 0x07, 0);

        // with the timer interrupt off, an overflow sets only the flag
        cpu.tirq_enabled = false;
        cpu.timer = 0xff;
        cpu.prescaler = 31;
        cpu.timer_flag = false;
        assert_eq!(step(&mut cpu, &mut bus), 2);
        assert!(cpu.timer_flag && !cpu.timer_overflow);
        assert_eq!(cpu.timer, 0);
    }

    #[test]
    fn external_int_vectors_to_003_and_retr_restores_psw() {
        let mut bus = FakeBus::new();
        bus.put(0x000, &[0x04, 0x10]); // JMP 010
        bus.put(0x003, &[0xa7, 0xd5, 0x93]); // CPL C; SEL RB1; RETR
        bus.put(
            0x010,
            &[
                0x95, // CPL F0
                0xf5, // SEL MB1
                0x05, // EN I
                0x04, 0x13, // 013: JMP 813 (MB1)
            ],
        );
        bus.put(0x813, &[0x04, 0x13]); // 813: JMP 813
        let mut cpu = fresh(&mut bus);
        // the line does nothing until EN I
        cpu.set_irq(true);
        assert_eq!(run(&mut cpu, &mut bus, 4), 4);
        assert_eq!(cpu.pc, 0x012);
        assert!(!cpu.irq_in_progress);
        cpu.set_irq(false);
        assert_eq!(run(&mut cpu, &mut bus, 3), 3);
        assert_eq!(cpu.pc, 0x813);
        assert_eq!(cpu.psw, F_FLAG);

        cpu.set_irq(true);
        assert_eq!(step(&mut cpu, &mut bus), 3); // vectoring + CPL C
        assert_eq!(cpu.pc, 0x004);
        assert!(cpu.irq_in_progress);
        assert_eq!(cpu.psw, C_FLAG | F_FLAG | 1);
        // the return address keeps bit 11, with the PSW's top nibble above it
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x13, 0x08 | F_FLAG));

        // still asserted, but one is in progress: no second entry
        assert_eq!(step(&mut cpu, &mut bus), 1); // SEL RB1
        assert_eq!(cpu.pc, 0x005);
        assert_eq!(cpu.psw, C_FLAG | F_FLAG | B_FLAG | 1);

        cpu.set_irq(false);
        assert_eq!(step(&mut cpu, &mut bus), 2); // RETR
        assert_eq!(cpu.pc, 0x813);
        assert_eq!(cpu.psw, F_FLAG);
        assert!(!cpu.irq_in_progress);
        assert_eq!(cpu.a11, 0x800);
    }

    #[test]
    fn jni_not_taken_is_forced_taken_by_the_interrupt() {
        let mut bus = FakeBus::new();
        bus.put(0x000, &[0x05, 0x86, 0x20, 0x00]); // EN I; JNI 020; NOP
        bus.put(0x003, &[0x00]);
        let mut cpu = fresh(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 3), 3);
        assert_eq!(cpu.pc, 0x003);
        assert!(cpu.irq_polled);
        cpu.set_irq(true);
        assert_eq!(step(&mut cpu, &mut bus), 3);
        // the return address is the JNI's target, not the instruction after it
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x20, 0x00));
        assert_eq!(cpu.pc, 0x004);
        assert!(!cpu.irq_polled);
    }

    #[test]
    fn djnz_jmp_call_ret_and_the_a11_bank_bit() {
        let mut bus = FakeBus::new();
        bus.put(
            0x000,
            &[
                0xb8, 0x03, // 000: MOV R0,#3
                0xe8, 0x02, // 002: DJNZ R0,002
                0xf5, // 004: SEL MB1
                0x34, 0x20, // 005: CALL 120 -> 920
                0x04, 0x50, // 007: JMP 050
            ],
        );
        bus.put(0x050, &[0xf5, 0x44, 0x34]); // SEL MB1; JMP 234 -> A34
        bus.put(0x920, &[0xe5, 0x83]); // SEL MB0; RET
        let mut cpu = fresh(&mut bus);

        assert_eq!(run(&mut cpu, &mut bus, 2 + 6), 8);
        assert_eq!((cpu.pc, cpu.ram[0]), (0x004, 0));

        assert_eq!(run(&mut cpu, &mut bus, 3), 3); // SEL MB1; CALL
        assert_eq!(cpu.pc, 0x920);
        assert_eq!(cpu.a11, 0x800);
        assert_eq!(cpu.psw & 0x07, 1);
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x07, 0x00));

        assert_eq!(run(&mut cpu, &mut bus, 3), 3); // SEL MB0; RET
        assert_eq!(cpu.pc, 0x007);
        assert_eq!(cpu.a11, 0x000);
        assert_eq!(cpu.psw & 0x07, 0);

        assert_eq!(step(&mut cpu, &mut bus), 2); // JMP 050, bank 0
        assert_eq!(cpu.pc, 0x050);

        assert_eq!(run(&mut cpu, &mut bus, 3), 3); // SEL MB1; JMP 234
        assert_eq!(cpu.pc, 0xa34);

        // the PC wraps inside its 2K bank and keeps bit 11
        bus.put(0xfff, &[0x00]);
        cpu.pc = 0xfff;
        step(&mut cpu, &mut bus);
        assert_eq!(cpu.pc, 0x800);
    }

    #[test]
    fn counter_polls_t1_once_a_cycle() {
        let mut bus = FakeBus::new();
        bus.put(
            0,
            &[
                0x23, 0xfe, // MOV A,#FE
                0x62, // MOV T,A
                0x45, // STRT CNT
                0x00, // NOP
                0x00, // NOP
                0x23, 0x00, // MOV A,#00
            ],
        );
        // STRT CNT's own sample, then one per cycle: two falling edges
        bus.t1 = vec![false, true, false, true, false];
        let mut cpu = fresh(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 8), 8);
        assert_eq!(cpu.timer, 0);
        assert!(cpu.timer_flag && !cpu.timer_overflow);
        // STRT CNT reads T1 after its cycle is spent; each counted cycle
        // reads T1 before that cycle is spent
        let seen: Vec<i32> = bus.log.iter().map(|&(_, _, n)| n).collect();
        assert_eq!(seen, vec![4, 4, 3, 2, 1]);
        assert!(bus.log.iter().all(|&(what, _, _)| what == "t1"));
    }

    #[test]
    fn ports_bus_and_expander() {
        let mut bus = FakeBus::new();
        bus.put(
            0,
            &[
                0x23, 0xa5, // MOV A,#A5
                0x3a, // OUTL P2,A
                0x9a, 0xf0, // ANL P2,#F0
                0x3d, // MOVD P5,A
                0x0e, // MOVD A,P6
                0x09, // IN A,P1
                0x98, 0x0f, // ANL BUS,#0F
                0xb8, 0x7f, // MOV R0,#7F
                0x80, // MOVX A,@R0
            ],
        );
        bus.p2_in = 0x3c;
        bus.p1_in = 0x5a;
        bus.bus_in = 0x3c;
        bus.io[0x7f] = 0x99;
        let mut cpu = fresh(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 18), 18);
        assert_eq!(cpu.a, 0x99);
        assert_eq!(cpu.p2, 0xaf);
        let log: Vec<(&str, u8)> = bus.log.iter().map(|&(w, v, _)| (w, v)).collect();
        assert_eq!(
            log,
            vec![
                ("p2_w", 0xa5),
                ("p2_w", 0xa0),
                ("p2_w", 0xa5), // WRITE << 2 | port 5 & 3
                ("p2_w", 0xa5), // data nibble of A
                ("p2_w", 0xa2), // READ << 2 | port 6 & 3
                ("p2_w", 0xaf), // P20-P23 to input
                ("p2_r", 0x3c),
                ("p1_r", 0x5a),
                ("bus_r", 0x3c),
                ("bus_w", 0x0c),
                ("io_r", 0x7f),
            ]
        );
        assert_eq!(
            bus.expander,
            vec![(5, 0x05, EXPANDER_OP_WRITE), (6, 0x05, EXPANDER_OP_READ)]
        );
    }

    #[test]
    fn arithmetic_flags_and_register_banks() {
        let mut bus = FakeBus::new();
        bus.put(
            0,
            &[
                0x23, 0x99, // MOV A,#99
                0x03, 0x01, // ADD A,#01  -> 9A, no carry out of bit 3
                0x57, // DA A        -> 00, C set
                0x13, 0x00, // ADDC A,#00 -> 01
                0xd5, // SEL RB1
                0xa8, // MOV R0,A   (ram[24])
                0xc7, // MOV A,PSW
            ],
        );
        let mut cpu = fresh(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 4), 4);
        assert_eq!((cpu.a, cpu.psw), (0x9a, 0));
        step(&mut cpu, &mut bus);
        assert_eq!((cpu.a, cpu.psw), (0x00, C_FLAG));
        step(&mut cpu, &mut bus);
        assert_eq!((cpu.a, cpu.psw), (0x01, 0));
        assert_eq!(run(&mut cpu, &mut bus, 3), 3);
        assert_eq!(cpu.ram[24], 0x01);
        assert_eq!(cpu.a, B_FLAG | 0x08);
    }

    #[test]
    fn save_then_load_gives_the_same_state() {
        let mut bus = FakeBus::new();
        bus.put(0x000, &[0x04, 0x10]);
        bus.put(0x007, &[0x1f, 0xd5, 0xb8, 0x44, 0x04, 0x0b]);
        bus.put(
            0x010,
            &[0x23, 0xfd, 0x62, 0x25, 0x55, 0xf5, 0x05, 0x18, 0x04, 0x17],
        );
        bus.put(0x817, &[0x18, 0x04, 0x17]);
        let mut cpu = fresh(&mut bus);
        run(&mut cpu, &mut bus, 120);
        assert!(cpu.irq_in_progress);
        cpu.set_irq(true);
        cpu.icount = -1;

        let mut w = Writer::default();
        cpu.save(&mut w);
        let mut back = Mcs48::new();
        let mut r = Reader::new(&w.out);
        back.load(&mut r).expect("loads");
        r.done().expect("nothing left over");
        assert_eq!(back, cpu);

        // and the two go on alike
        let mut bus2 = FakeBus::new();
        bus2.rom = bus.rom.clone();
        run(&mut cpu, &mut bus, 50);
        run(&mut back, &mut bus2, 50);
        assert_eq!(back, cpu);

        // a short snapshot is an error, not a panic
        let mut r = Reader::new(&w.out[..w.out.len() - 1]);
        assert!(Mcs48::new().load(&mut r).is_err());
    }

    // ---------------------------------------------------------------------
    // Core::Mame221
    // ---------------------------------------------------------------------

    fn fresh221(bus: &mut FakeBus) -> Mcs48 {
        let mut cpu = Mcs48::with_core(Core::Mame221);
        cpu.reset(bus);
        bus.log.clear();
        cpu
    }

    #[test]
    fn core_choice_and_reset_221() {
        assert_eq!(Mcs48::new().core, Core::Mame264);
        assert_eq!(Mcs48::default().core, Core::Mame264);
        assert_eq!(Mcs48::with_core(Core::Mame264), Mcs48::new());
        let mut bus = FakeBus::new();
        let mut cpu = Mcs48::with_core(Core::Mame221);
        cpu.psw = 0xf7;
        cpu.sts = 0xff;
        cpu.irq_polled = true;
        cpu.icount = 5;
        cpu.reset(&mut bus);
        assert_eq!(
            bus.log,
            vec![("bus_w", 0xff, 5), ("p1_w", 0xff, 5), ("p2_w", 0xff, 5)]
        );
        // bit 3 of the PSW is set, and irq_polled is not reset
        assert_eq!(cpu.psw, C_FLAG | A_FLAG | 0x08);
        assert_eq!(cpu.sts, 0);
        assert!(cpu.irq_polled);
        assert_eq!((cpu.p1, cpu.p2, cpu.dbbo), (0xff, 0xff, 0xff));
    }

    #[test]
    fn callbacks_see_the_count_before_221_and_after_264() {
        let program = [
            0x23, 0x43, // MOV A,#43
            0x39, // OUTL P1,A
            0xb8, 0x7f, // MOV R0,#7F
            0x90, // MOVX @R0,A
            0x26, 0x00, // JNT0 000
        ];
        // 0.221: the instruction's two cycles are not yet spent
        let mut bus = FakeBus::new();
        bus.put(0, &program);
        bus.t0 = true;
        let mut cpu = fresh221(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 10), 10);
        assert_eq!(
            bus.log,
            vec![("p1_w", 0x43, 8), ("io_w", 0x7f, 4), ("t0", 1, 2)]
        );
        // 0.264: they are
        let mut bus = FakeBus::new();
        bus.put(0, &program);
        bus.t0 = true;
        let mut cpu = fresh(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 10), 10);
        assert_eq!(
            bus.log,
            vec![("p1_w", 0x43, 6), ("io_w", 0x7f, 2), ("t0", 1, 0)]
        );
    }

    /// Same table as 0.264's for this chip: generated from the `return`
    /// values of the handlers named in 0.221's `s_mcs48_opcodes`, with EN I
    /// and EN TCNTI (`1 + check_irqs()`) and RETR (`2 + check_irqs()`) at
    /// their counts when no interrupt is pending.
    #[test]
    fn cycle_count_of_every_opcode_221() {
        #[rustfmt::skip]
        const CYCLES: [i32; 256] = [
            1, 1, 2, 2, 2, 1, 1, 1, 2, 2, 2, 1, 2, 2, 2, 2, // 00
            1, 1, 2, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 10
            1, 1, 1, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 20
            1, 1, 2, 1, 2, 1, 2, 1, 1, 2, 2, 1, 2, 2, 2, 2, // 30
            1, 1, 1, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 40
            1, 1, 2, 2, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 50
            1, 1, 1, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 60
            1, 1, 2, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // 70
            2, 2, 1, 2, 2, 1, 2, 1, 2, 2, 2, 1, 2, 2, 2, 2, // 80
            2, 2, 2, 2, 2, 1, 2, 1, 2, 2, 2, 1, 2, 2, 2, 2, // 90
            1, 1, 1, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // A0
            2, 2, 2, 2, 2, 1, 2, 1, 2, 2, 2, 2, 2, 2, 2, 2, // B0
            1, 1, 1, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // C0
            1, 1, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, // D0
            1, 1, 1, 2, 2, 1, 2, 1, 2, 2, 2, 2, 2, 2, 2, 2, // E0
            1, 1, 2, 1, 2, 1, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, // F0
        ];
        const ILLEGAL: [u8; 26] = [
            0x01, 0x06, 0x0b, 0x22, 0x33, 0x38, 0x3b, 0x63, 0x66, 0x73, 0x82, 0x87, 0x8b, 0x9b,
            0xa2, 0xa6, 0xb7, 0xc0, 0xc1, 0xc2, 0xc3, 0xd6, 0xe0, 0xe1, 0xe2, 0xf3,
        ];
        for opcode in 0..=255u8 {
            for mode in [0, TIMER_ENABLED, COUNTER_ENABLED] {
                let mut bus = FakeBus::new();
                bus.put(0x100, &[opcode, 0x80]);
                let mut cpu = fresh221(&mut bus);
                cpu.pc = 0x100;
                cpu.timecount_enabled = mode;
                let before = cpu.clone();
                let spent = step(&mut cpu, &mut bus);
                assert_eq!(
                    spent,
                    CYCLES[usize::from(opcode)],
                    "opcode {opcode:02x} mode {mode}"
                );
                if ILLEGAL.contains(&opcode) && mode == 0 {
                    let mut want = before;
                    want.pc = 0x101;
                    want.prevpc = 0x100;
                    want.icount = 0;
                    assert_eq!(cpu, want, "illegal opcode {opcode:02x}");
                    assert!(bus.log.is_empty());
                }
            }
        }
    }

    #[test]
    fn int_raised_mid_slice_waits_for_the_next_slice_221() {
        let mut bus = FakeBus::new();
        bus.put(0x000, &[0x04, 0x10]); // JMP 010
        bus.put(0x003, &[0x00, 0x93]); // NOP; RETR
        bus.put(0x010, &[0x05, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]); // EN I; NOPs

        // 0.221, one slice walked a turn at a time so the line can rise
        // inside it
        let mut cpu = fresh221(&mut bus);
        cpu.icount = 100;
        cpu.slice_start_221(&mut bus);
        cpu.instruction_221(&mut bus); // JMP 010
        cpu.instruction_221(&mut bus); // EN I
        cpu.instruction_221(&mut bus); // NOP
        cpu.set_irq(true);
        for _ in 0..4 {
            cpu.instruction_221(&mut bus);
        }
        // four more instructions ran straight through: nothing was taken
        assert_eq!(cpu.pc, 0x016);
        assert!(!cpu.irq_in_progress);
        assert_eq!(cpu.icount, 100 - 8);
        // the next slice takes it first thing, for two cycles
        assert_eq!(step(&mut cpu, &mut bus), 3); // vectoring + NOP at 003
        assert!(cpu.irq_in_progress);
        assert_eq!(cpu.pc, 0x004);
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x16, 0x00));
        assert_eq!(cpu.psw, 0x08 | 1);
        // RETR with the line still up re-enters inside the handler: 2 + 2
        assert_eq!(step(&mut cpu, &mut bus), 4);
        assert_eq!(cpu.pc, 0x003);
        assert!(cpu.irq_in_progress);
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x16, 0x00));

        // 0.264 looks before every instruction: the one after the line rises
        // is already the handler's
        let mut cpu = fresh(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 4), 4); // JMP 010; EN I; NOP
        cpu.set_irq(true);
        assert_eq!(step(&mut cpu, &mut bus), 3);
        assert!(cpu.irq_in_progress);
        assert_eq!(cpu.pc, 0x004);
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x12, 0x00));
        // and its RETR only returns; the re-entry is the next turn's
        assert_eq!(step(&mut cpu, &mut bus), 2);
        assert_eq!(cpu.pc, 0x012);
        assert!(!cpu.irq_in_progress);
    }

    #[test]
    fn en_i_takes_a_waiting_int_inside_the_instruction_221() {
        let mut bus = FakeBus::new();
        bus.put(0x000, &[0x00, 0x05, 0x00]); // NOP; EN I; NOP
        let mut cpu = fresh221(&mut bus);
        cpu.set_irq(true);
        assert_eq!(step(&mut cpu, &mut bus), 1); // not enabled yet
        assert_eq!(step(&mut cpu, &mut bus), 3); // EN I: 1 + 2
        assert_eq!(cpu.pc, 0x003);
        assert!(cpu.irq_in_progress);
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x02, 0x00));

        // 0.264: EN I is one cycle and the interrupt is the next turn's
        let mut cpu = fresh(&mut bus);
        cpu.set_irq(true);
        assert_eq!(step(&mut cpu, &mut bus), 1);
        assert_eq!(step(&mut cpu, &mut bus), 1);
        assert_eq!(cpu.pc, 0x002);
        assert!(!cpu.irq_in_progress);
    }

    #[test]
    fn jni_hack_221_needs_the_jni_to_end_the_slice() {
        let mut bus = FakeBus::new();
        bus.put(0x000, &[0x05, 0x86, 0x20, 0x00, 0x00]); // EN I; JNI 020; NOP; NOP
        // the JNI is the slice's last instruction: irq_polled outlives it
        let mut cpu = fresh221(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 3), 3);
        assert!(cpu.irq_polled);
        cpu.set_irq(true);
        assert_eq!(step(&mut cpu, &mut bus), 3);
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x20, 0x00));
        assert_eq!(cpu.pc, 0x004);

        // an instruction after the JNI clears irq_polled: plain return address
        let mut cpu = fresh221(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 4), 4);
        assert!(!cpu.irq_polled);
        cpu.set_irq(true);
        assert_eq!(step(&mut cpu, &mut bus), 3);
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x04, 0x00));
    }

    #[test]
    fn timer_overflow_vectors_at_once_and_for_nothing_221() {
        let mut bus = FakeBus::new();
        bus.put(0x000, &[0x04, 0x10]); // JMP 010
        bus.put(0x007, &[0x1f, 0x93]); // INC R7; RETR
        bus.put(
            0x010,
            &[
                0x23, 0xff, // MOV A,#FF
                0x62, // MOV T,A
                0x25, // EN TCNTI
                0x55, // STRT T
                0x04, 0x15, // 015: JMP 015
            ],
        );
        let mut cpu = fresh221(&mut bus);
        // STRT T's own cycle counts: the prescaler is at 1, not 0
        assert_eq!(run(&mut cpu, &mut bus, 7), 7);
        assert_eq!((cpu.pc, cpu.prescaler, cpu.timer), (0x015, 1, 0xff));
        assert_eq!(run(&mut cpu, &mut bus, 30), 30);
        assert_eq!((cpu.prescaler, cpu.timer), (31, 0xff));
        assert!(!cpu.timer_flag && !cpu.irq_in_progress);
        // the 16th JMP wraps the timer, and the interrupt is taken there and
        // then, inside burn_cycles, without a cycle charged for it
        assert_eq!(step(&mut cpu, &mut bus), 2);
        assert_eq!((cpu.pc, cpu.prescaler, cpu.timer), (0x007, 1, 0x00));
        assert!(cpu.irq_in_progress && cpu.timer_flag && !cpu.timer_overflow);
        assert_eq!((cpu.ram[8], cpu.ram[9]), (0x15, 0x00));
        assert_eq!(cpu.psw, 0x08 | 1);

        assert_eq!(step(&mut cpu, &mut bus), 1); // INC R7
        assert_eq!(cpu.ram[7], 1);
        assert_eq!(step(&mut cpu, &mut bus), 2); // RETR
        assert_eq!(cpu.pc, 0x015);
        assert_eq!(cpu.psw, 0x08);
        assert!(!cpu.irq_in_progress);
        // 7 + 30 + 2 + 1 + 2 cycles so far; 0.264 has spent two more here
        // (see timer_overflow_raises_the_timer_interrupt)

        // with the timer interrupt off, an overflow sets only the flag
        cpu.tirq_enabled = false;
        cpu.timer = 0xff;
        cpu.prescaler = 31;
        cpu.timer_flag = false;
        assert_eq!(step(&mut cpu, &mut bus), 2);
        assert!(cpu.timer_flag && !cpu.timer_overflow && !cpu.irq_in_progress);
        assert_eq!(cpu.pc, 0x015);
    }

    #[test]
    fn counter_polls_221() {
        let mut bus = FakeBus::new();
        bus.put(
            0,
            &[
                0x23, 0xfe, // MOV A,#FE
                0x62, // MOV T,A
                0x45, // STRT CNT
                0x00, // NOP
                0x00, // NOP
                0x23, 0x00, // MOV A,#00
            ],
        );
        // STRT CNT's sample, then its own cycle's poll, then one per cycle
        bus.t1 = vec![true, false, true, false, true, false];
        let mut cpu = fresh221(&mut bus);
        assert_eq!(run(&mut cpu, &mut bus, 8), 8);
        // three falling edges: FE -> FF -> 00 (overflow) -> 01
        assert_eq!(cpu.timer, 1);
        assert!(cpu.timer_flag && !cpu.timer_overflow);
        // the sample in STRT CNT sees the count before its cycle; every poll
        // sees it after the whole instruction came off, both polls of a
        // two-cycle instruction alike
        let seen: Vec<i32> = bus.log.iter().map(|&(_, _, n)| n).collect();
        assert_eq!(seen, vec![5, 4, 3, 2, 0, 0]);
    }

    #[test]
    fn handlers_that_differ_221() {
        // MOV A,T reads one high while the timer runs; PSW bit 3 is a real
        // bit; F1 lives in sts
        let mut bus = FakeBus::new();
        bus.put(
            0,
            &[
                0xc7, // MOV A,PSW      -> 08
                0x55, // STRT T
                0x42, // MOV A,T        -> 01 (timer is 00)
                0x65, // STOP TCNT
                0x42, // MOV A,T        -> 00
                0x27, // CLR A
                0xd7, // MOV PSW,A      -> 00
                0xb5, // CPL F1
                0x95, // CPL F0
                0x76, 0x20, // JF1 020
            ],
        );
        let mut cpu = fresh221(&mut bus);
        step(&mut cpu, &mut bus);
        assert_eq!(cpu.a, 0x08);
        step(&mut cpu, &mut bus);
        step(&mut cpu, &mut bus);
        assert_eq!((cpu.a, cpu.timer, cpu.prescaler), (0x01, 0x00, 2));
        step(&mut cpu, &mut bus);
        // STOP TCNT's own cycle is not counted
        assert_eq!(cpu.prescaler, 2);
        step(&mut cpu, &mut bus);
        assert_eq!(cpu.a, 0x00);
        assert_eq!(run(&mut cpu, &mut bus, 2), 2);
        assert_eq!(cpu.psw, 0x00);
        assert_eq!(run(&mut cpu, &mut bus, 2), 2);
        assert_eq!((cpu.sts, cpu.psw, cpu.f1), (STS_F1 | STS_F0, F_FLAG, false));
        assert_eq!(step(&mut cpu, &mut bus), 2);
        assert_eq!(cpu.pc, 0x020);

        // DA A: 0.221 clears carry when the high digit needs no fixing,
        // 0.264 leaves it
        for (core, want) in [(Core::Mame221, 0x08), (Core::Mame264, C_FLAG)] {
            let mut bus = FakeBus::new();
            bus.put(0, &[0x57]); // DA A
            let mut cpu = Mcs48::with_core(core);
            cpu.reset(&mut bus);
            cpu.a = 0x12;
            cpu.psw |= C_FLAG;
            if core == Core::Mame221 {
                // carry in makes 0.221 add 60 and keep it; take the other
                // road: no carry in, nothing to fix, carry cleared
                cpu.psw &= !C_FLAG;
            }
            step(&mut cpu, &mut bus);
            if core == Core::Mame221 {
                assert_eq!((cpu.a, cpu.psw), (0x12, want));
            } else {
                assert_eq!((cpu.a, cpu.psw), (0x72, want));
            }
        }
        // FA: 0.221 sets carry because the +6 left the high digit 0, then
        // adds 60; 0.264 sets it because A was above F9. Same answer.
        for core in [Core::Mame221, Core::Mame264] {
            let mut bus = FakeBus::new();
            bus.put(0, &[0x57]);
            let mut cpu = Mcs48::with_core(core);
            cpu.reset(&mut bus);
            cpu.a = 0xfa;
            step(&mut cpu, &mut bus);
            assert_eq!((cpu.a, cpu.psw & C_FLAG), (0x60, C_FLAG));
        }
    }

    #[test]
    fn save_then_load_carries_the_core() {
        let mut bus = FakeBus::new();
        bus.put(0x000, &[0x04, 0x10]);
        bus.put(0x007, &[0x1f, 0xd5, 0xb8, 0x44, 0x04, 0x0b]);
        bus.put(
            0x010,
            &[0x23, 0xfd, 0x62, 0x25, 0x55, 0xf5, 0x05, 0x18, 0x04, 0x17],
        );
        bus.put(0x817, &[0x18, 0x04, 0x17]);
        let mut cpu = fresh221(&mut bus);
        run(&mut cpu, &mut bus, 120);
        assert!(cpu.irq_in_progress);

        let mut w = Writer::default();
        cpu.save(&mut w);
        assert_eq!(w.out.last(), Some(&1));
        let mut back = Mcs48::new();
        let mut r = Reader::new(&w.out);
        back.load(&mut r).expect("loads");
        r.done().expect("nothing left over");
        assert_eq!(back.core, Core::Mame221);
        assert_eq!(back, cpu);

        let mut bus2 = FakeBus::new();
        bus2.rom = bus.rom.clone();
        run(&mut cpu, &mut bus, 50);
        run(&mut back, &mut bus2, 50);
        assert_eq!(back, cpu);

        // the 0.264 core writes 0 there, after the same bytes as before
        let mut w264 = Writer::default();
        Mcs48::new().save(&mut w264);
        assert_eq!(w264.out.last(), Some(&0));
        assert_eq!(w264.out.len(), w.out.len());

        // a core byte that names neither is an error
        let mut bad = w.out.clone();
        *bad.last_mut().expect("not empty") = 2;
        assert!(Mcs48::new().load(&mut Reader::new(&bad)).is_err());
    }
}
