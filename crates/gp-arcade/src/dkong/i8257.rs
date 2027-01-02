// license:BSD-3-Clause
// copyright-holders:Curt Coder,Carl
//
// A port of MAME 0.264's src/devices/machine/i8257.cpp (the same in
// 0.276): the registers and the channel choice of the Intel 8257 DMA
// controller. The state machine that runs a transfer is in the board
// (dkong/mod.rs, `dma_run`), since each of its steps talks to the
// scheduler and the bus.

//! The Intel 8257 programmable DMA controller, as MAME has it.

use crate::state::{Reader, Writer};

pub const SI: u8 = 0;
pub const S0: u8 = 1;
pub const S1: u8 = 2;
pub const S2: u8 = 3;
pub const S3: u8 = 4;
pub const SW: u8 = 5;
pub const S4: u8 = 6;

pub const VERIFY: u8 = 0;
pub const WRITE: u8 = 1;
pub const READ: u8 = 2;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Channel {
    pub address: u16,
    pub count: u16,
    pub mode: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct I8257 {
    /// set_reverse_rw_mode: the board swaps the read and write modes.
    pub reverse_rw: bool,
    pub tc: bool,
    pub msb: bool,
    /// -1 after a reset, until the first set_hreq.
    pub hreq: i8,
    pub hack: bool,
    pub ready: bool,
    pub state: u8,
    pub current_channel: i8,
    pub last_channel: u8,
    pub transfer_mode: u8,
    pub status: u8,
    pub request: u8,
    pub temp: u8,
    pub channel: [Channel; 4],
}

impl I8257 {
    pub fn new(reverse_rw: bool) -> Self {
        Self {
            reverse_rw,
            tc: false,
            msb: false,
            hreq: 0,
            hack: false,
            ready: true,
            state: SI,
            current_channel: 0,
            last_channel: 0,
            transfer_mode: 0,
            status: 0,
            request: 0,
            temp: 0,
            channel: [Channel::default(); 4],
        }
    }

    /// device_reset, up to its set_hreq(0), which the board does.
    pub fn reset(&mut self) {
        self.state = SI;
        self.transfer_mode = 0;
        self.status = 0;
        self.msb = false;
        self.current_channel = -1;
        self.last_channel = 3;
        self.hreq = -1;
        self.tc = false;
        self.channel = [Channel::default(); 4];
    }

    fn autoload(&self) -> bool {
        self.transfer_mode & 0x80 != 0
    }

    pub fn tc_stop(&self) -> bool {
        self.transfer_mode & 0x40 != 0
    }

    pub fn extended_write(&self) -> bool {
        self.transfer_mode & 0x20 != 0
    }

    fn is_request_active(&self, channel: u8) -> bool {
        self.request & (1 << channel) != 0 && self.transfer_mode & (1 << channel) != 0
    }

    /// The mode of the channel in service.
    pub fn mode(&self) -> u8 {
        self.channel[self.current_channel as usize].mode
    }

    pub fn cur(&mut self) -> &mut Channel {
        &mut self.channel[self.current_channel as usize]
    }

    pub fn next_channel(&mut self) -> bool {
        let mut priority = [0u8, 1, 2, 3];
        if self.transfer_mode & 0x10 != 0 {
            let mut last = self.last_channel as i8;
            for channel in (0..4).rev() {
                priority[channel] = last as u8;
                last -= 1;
                if last < 0 {
                    last = 3;
                }
            }
        }
        for c in priority {
            if self.is_request_active(c) {
                self.current_channel = c as i8;
                self.last_channel = c;
                return true;
            }
        }
        false
    }

    /// advance(): after a byte, the count and address move on, and a
    /// terminal count sets the status and stops or reloads the channel.
    pub fn advance(&mut self) {
        let tc = self.tc;
        let al = self.autoload() && self.current_channel == 2;
        self.tc = false;
        if tc {
            self.status |= 1 << self.current_channel;
            if al {
                self.channel[2] = self.channel[3];
            } else if self.tc_stop() {
                self.transfer_mode &= !(1 << self.current_channel);
            }
        }
        if !(al && tc) {
            let c = self.cur();
            c.count = c.count.wrapping_sub(1) & 0x3fff;
            c.address = c.address.wrapping_add(1);
        }
    }

    pub fn read(&mut self, offset: u8) -> u8 {
        let mut data = 0;
        if offset & 8 == 0 {
            let c = self.channel[usize::from((offset >> 1) & 3)];
            if offset & 1 == 0 {
                data = if self.msb {
                    (c.address >> 8) as u8
                } else {
                    c.address as u8
                };
            } else if self.msb {
                data = (c.count >> 8) as u8;
                if self.reverse_rw && c.mode != 0 {
                    data |= if c.mode == 1 { 0x80 } else { 0x40 };
                } else {
                    data |= c.mode << 6;
                }
            } else {
                data = c.count as u8;
            }
            self.msb = !self.msb;
        } else if offset == 8 {
            data = self.status;
            self.status &= 0xf0;
        }
        data
    }

    /// A register write. True when a transfer is now wanted, for which
    /// MAME eats every CPU's cycles and triggers the controller.
    pub fn write(&mut self, offset: u8, data: u8) -> bool {
        if offset & 8 == 0 {
            let ch = usize::from((offset >> 1) & 3);
            let al = self.autoload() && ch == 2;
            let d = u16::from(data);
            if offset & 1 == 0 {
                if self.msb {
                    self.channel[ch].address = (d << 8) | (self.channel[ch].address & 0xff);
                    if al {
                        self.channel[3].address = (d << 8) | (self.channel[3].address & 0xff);
                    }
                } else {
                    self.channel[ch].address = (self.channel[ch].address & 0xff00) | d;
                    if al {
                        self.channel[3].address = (self.channel[3].address & 0xff00) | d;
                    }
                }
            } else if self.msb {
                self.channel[ch].count = ((d & 0x3f) << 8) | (self.channel[ch].count & 0xff);
                self.channel[ch].mode = data >> 6;
                if self.reverse_rw && self.channel[ch].mode != 0 {
                    self.channel[ch].mode = if self.channel[ch].mode == 1 { 2 } else { 1 };
                }
                if al {
                    self.channel[3].count = ((d & 0x3f) << 8) | (self.channel[3].count & 0xff);
                    self.channel[3].mode = self.channel[2].mode;
                }
            } else {
                self.channel[ch].count = (self.channel[ch].count & 0xff00) | d;
                if al {
                    self.channel[3].count = (self.channel[3].count & 0xff00) | d;
                }
            }
            self.msb = !self.msb;
        } else if offset == 8 {
            self.transfer_mode = data;
        }
        self.transfer_mode & self.request & 0x0f != 0
    }

    pub fn save(&self, w: &mut Writer) {
        w.bool(self.tc);
        w.bool(self.msb);
        w.u8(self.hreq as u8);
        w.bool(self.hack);
        w.bool(self.ready);
        w.u8(self.state);
        w.u8(self.current_channel as u8);
        w.u8(self.last_channel);
        w.u8(self.transfer_mode);
        w.u8(self.status);
        w.u8(self.request);
        w.u8(self.temp);
        for c in &self.channel {
            w.u16(c.address);
            w.u16(c.count);
            w.u8(c.mode);
        }
    }

    pub fn load(&mut self, r: &mut Reader) -> Result<(), String> {
        self.tc = r.bool()?;
        self.msb = r.bool()?;
        self.hreq = r.u8()? as i8;
        self.hack = r.bool()?;
        self.ready = r.bool()?;
        self.state = r.u8()?;
        self.current_channel = r.u8()? as i8;
        self.last_channel = r.u8()?;
        self.transfer_mode = r.u8()?;
        self.status = r.u8()?;
        self.request = r.u8()?;
        self.temp = r.u8()?;
        for c in &mut self.channel {
            c.address = r.u16()?;
            c.count = r.u16()?;
            c.mode = r.u8()?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_write_swaps_read_and_write_on_a_reversed_board() {
        let mut d = I8257::new(true);
        d.reset();
        d.write(1, 0x7f);
        d.write(1, 0x41); // mode bits 01, count high 1
        assert_eq!(d.channel[0].count, 0x17f);
        assert_eq!(d.channel[0].mode, READ);
        d.write(3, 0x00);
        d.write(3, 0x80);
        assert_eq!(d.channel[1].mode, WRITE);
    }

    #[test]
    fn a_write_wants_a_transfer_only_for_an_enabled_channel_with_a_request() {
        let mut d = I8257::new(true);
        d.reset();
        d.request = 0b01;
        assert!(!d.write(8, 0b10));
        assert!(d.write(8, 0b01));
        assert!(d.next_channel());
        assert_eq!(d.current_channel, 0);
    }

    #[test]
    fn terminal_count_stops_the_channel_when_the_mode_says_so() {
        let mut d = I8257::new(true);
        d.reset();
        d.request = 1;
        d.write(8, 0x41);
        assert!(d.next_channel());
        d.tc = true;
        d.advance();
        assert_eq!(d.status & 1, 1);
        assert_eq!(d.transfer_mode & 1, 0);
        assert_eq!(d.channel[0].count, 0x3fff);
    }
}
