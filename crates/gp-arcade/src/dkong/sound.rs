// license:BSD-3-Clause
// copyright-holders:Couriersud, K.Wilkins, Derrick Renaud, Frank Palazzolo, Aaron Giles, Juergen Buchmueller, Curt Coder
//
// A port of the parts of MAME 0.276 that make the TKG-04 board's sound:
//   src/mame/nintendo/dkong_a.cpp   (Couriersud): dkong2b_discrete, the
//       netlist, and dkong_custom_mixer
//   src/devices/sound/discrete.cpp, discrete.h, disc_cls.h
//       (K.Wilkins, Couriersud, Derrick Renaud, Frank Palazzolo): the
//       device, its tasks, the output node
//   src/devices/sound/disc_inp.hxx  (K.Wilkins): the inputs, the buffered
//       input, the adjuster
//   src/devices/sound/disc_wav.hxx, disc_wav.h (K.Wilkins; classes as
//       disc_cls.h): the LFSR noise, the counter, the inverter oscillator
//   src/devices/sound/disc_mth.hxx, disc_mth.h (K.Wilkins, Derrick Renaud):
//       adder, gain, transform, diode mixer, mixer
//   src/devices/sound/disc_flt.hxx, disc_flt.h (K.Wilkins): CR filter,
//       RC discharges, RC integrate, Sallen-Key filter
//   src/devices/sound/disc_dev.hxx, disc_dev.h (K.Wilkins, Derrick Renaud):
//       the 555 astable
//   src/devices/machine/rescap.h    (Juergen Buchmueller, Derrick Renaud,
//       Curt Coder): the resistor and capacitor helpers
//   src/emu/sound.cpp, sound.h, speaker.cpp, disound.cpp (Aaron Giles): the
//       streams' sample positions, the speaker's mix, the compressor and
//       the 16-bit conversion

//! The TKG-04 board's sound circuit: the inputs the board writes, and what
//! reaches the speaker.
//!
//! # How it follows MAME
//!
//! - The discrete device has no clock of its own, so it runs at the
//!   machine's 48,000 samples a second: one pass over the node list makes
//!   one sample, and nothing is resampled on the way to the speaker.
//! - A stream counts its samples within each second, `ceil(1e18 / 48000)`
//!   attoseconds apart. A stream brought up to a time `t` has made every
//!   sample that starts before `t`; so a write at `t` is first heard in the
//!   sample at or after `t`.
//! - The three effect lines and the discharge line are plain inputs: the
//!   write brings the device's stream up to the write's time and then
//!   changes the node. The DAC's byte is a buffered input with a stream of
//!   its own, which is brought up to the sound CPU's time at the write; the
//!   device reads it sample by sample, so the byte too lands at the sample
//!   at or after its time, even when the sound CPU runs ahead of the timer
//!   that next updates the device.
//! - The sound manager's 50 Hz timer takes the speaker's samples. It counts
//!   time in `floor(1e18 / 48000)` attoseconds a sample, one attosecond
//!   short of the streams', so from its second update on it starts one
//!   sample back: the speaker hears sample 959 twice and everything after
//!   one sample late. That is in MAME's WAV and is kept here.
//! - The route to the speaker is `ALL_OUTPUTS` at 0.9, and the buffered
//!   DAC input's stream is an output of the device too: the speaker gets
//!   the circuit's sample and the raw byte (over 32768), each at 0.9, in
//!   single precision. Then the sound manager's compressor (on by default;
//!   this circuit hasn't driven it in any capture), then the float times
//!   32767 in double precision, truncated.
//! - The arithmetic is MAME's in double precision, with a product and the
//!   sum it feeds fused where GCC fuses them in the arm64 build the
//!   captures come from (see `fma`); exp, ln, pow and tan are the
//!   platform's.
//!
//! None of it changes RAM or the picture.

use std::collections::VecDeque;

use crate::attotime::Attotime;
use crate::state::{Reader, Writer};

/// The walk effect's line (the 6H latch's bit 0; MAME's DS_SOUND0_INV).
pub const SOUND0: u8 = 1;
/// The jump effect's line (bit 1; DS_SOUND1_INV).
pub const SOUND1: u8 = 2;
/// The stomp effect's line (bit 2; DS_SOUND2_INV).
pub const SOUND2: u8 = 3;
/// The sound CPU's port 1: the DAC's byte (DS_DAC).
pub const DAC: u8 = 7;
/// The sound CPU's port 2 bit 7 (DS_DISCHARGE_INV).
pub const DISCHARGE: u8 = 8;

/// Samples a second, of the circuit and of the speaker.
pub const RATE: u32 = 48_000;
/// A stream's sample period (stream_buffer's m_sample_attos, rounded up).
const STREAM_ATTOS: i64 = (1_000_000_000_000_000_000 + RATE as i64 - 1) / RATE as i64;
/// The sound manager's sample period (HZ_TO_ATTOSECONDS, rounded down).
const MIXER_ATTOS: i64 = 1_000_000_000_000_000_000 / RATE as i64;
/// The route's gain: add_route(ALL_OUTPUTS, "mono", 0.9).
const ROUTE_GAIN: f32 = 0.9;
/// sound_manager::STREAMS_UPDATE_FREQUENCY.
const UPDATE_HZ: i32 = 50;

// rescap.h
fn res_k(r: f64) -> f64 {
    r * 1e3
}
fn res_m(r: f64) -> f64 {
    r * 1e6
}
fn cap_u(c: f64) -> f64 {
    c * 1e-6
}
fn cap_n(c: f64) -> f64 {
    c * 1e-9
}
fn res_2_parallel(r1: f64, r2: f64) -> f64 {
    (r1 * r2) / (r1 + r2)
}
fn res_voltage_divider(r1: f64, r2: f64) -> f64 {
    r2 / (r1 + r2)
}

// dkong_a.cpp's parts.
const DK_1N5553_V: f64 = 0.4;
const DK_SUP_V: f64 = 5.0;
/// 1 / the sample rate (discrete_device::m_sample_time).
const SAMPLE_TIME: f64 = 1.0 / RATE as f64;

/// RC_CHARGE_EXP
fn rc_charge_exp(rc: f64) -> f64 {
    1.0 - (-SAMPLE_TIME / rc).exp()
}
/// RC_DISCHARGE_EXP
fn rc_discharge_exp(rc: f64) -> f64 {
    (-SAMPLE_TIME / rc).exp()
}
/// a * b + c rounded once. MAME's reference build (Debian's, GCC on
/// arm64) contracts a product and the sum or difference it feeds into one
/// fused operation, as GCC does by default; the places are the ones GCC's
/// rules pick, and the samples only match MAME's with them.
fn fma(a: f64, b: f64, c: f64) -> f64 {
    a.mul_add(b, c)
}
/// c - a * b rounded once.
fn fnma(a: f64, b: f64, c: f64) -> f64 {
    (-a).mul_add(b, c)
}
/// std::min as C++ defines it (the first when neither is less).
fn cmin(a: f64, b: f64) -> f64 {
    if b < a { b } else { a }
}
/// std::max as C++ defines it.
fn cmax(a: f64, b: f64) -> f64 {
    if a < b { b } else { a }
}

/// dss_lfsr_noise with dkong_lfsr: three LS164s, 24 bits, clocked at 2VF
/// (4 kHz), bits 10 and 23 XORed and inverted back into bit 0; the output
/// is the XOR.
#[derive(Clone, Debug, PartialEq)]
struct Lfsr {
    t_clock: f64,
    reg: u32,
    t_left: f64,
    out: f64,
}

impl Lfsr {
    const BITS: u32 = 24;

    fn new() -> Self {
        // CLOCK_2VF: 61.44 MHz / 5 / 4 / 16 / 12 / 2 / 2.
        let clock = 61_440_000.0 / 5.0 / 4.0 / 16.0 / 12.0 / 2.0 / 2.0;
        // The reset value is 0, so the feedback and the output start at 0:
        // -1/2 + the bias of 0.5.
        Self {
            t_clock: 1.0 / clock,
            reg: 0,
            t_left: 0.0,
            out: -1.0 / 2.0 + 0.5,
        }
    }

    fn step(&mut self) {
        let cycles = (self.t_left + SAMPLE_TIME) / self.t_clock;
        let inc = cycles as i32;
        self.t_left = (cycles - f64::from(inc)) * self.t_clock;
        if inc > 0 {
            let mut fbresult = 0;
            for _ in 0..inc {
                // The last feedback, inverted (DISC_LFSR_NOT_IN0), into
                // bit 0 of the shifted register (DISC_LFSR_REPLACE).
                fbresult = ((self.reg >> Self::BITS) & 1) ^ 1;
                self.reg <<= 1;
                self.reg = (fbresult | self.reg) & ((1 << Self::BITS) - 1);
                let fb0 = (self.reg >> 10) & 1;
                let fb1 = (self.reg >> 23) & 1;
                fbresult = fb0 ^ fb1;
                self.reg = (self.reg | (fbresult << Self::BITS)) & ((2 << Self::BITS) - 1);
            }
            // DISC_LFSR_FLAG_OUTPUT_F0, amplitude 1, bias 0.5.
            let v = if fbresult & 1 != 0 {
                1.0 / 2.0
            } else {
                -1.0 / 2.0
            };
            self.out = v + 0.5;
        }
    }
}

/// dss_counter as the LS161 at 3J: counts the noise's rising edges, 0-7.
#[derive(Clone, Debug, PartialEq)]
struct Counter {
    last_clock: i32,
    count: u32,
    out: f64,
}

impl Counter {
    fn new() -> Self {
        Self {
            last_clock: 0,
            count: 0,
            out: 0.0,
        }
    }

    fn step(&mut self, ds_clock: f64) {
        let clock = i32::from(ds_clock as i32 != 0);
        let mut inc = 0;
        if self.last_clock != clock {
            self.last_clock = clock;
            // DISC_CLK_ON_R_EDGE
            if clock == 1 {
                inc = 1;
            }
        }
        let mut count = self.count.wrapping_add(inc);
        while count > 7 {
            count = count.wrapping_sub(8);
        }
        self.count = count;
        self.out = f64::from(count);
    }
}

/// dst_rcdisc_mod: an RC triggered by a logic line and modulated by a
/// second.
#[derive(Clone, Debug, PartialEq)]
struct RcDiscMod {
    vp: f64,
    exp_low: [f64; 2],
    exp_high: [f64; 4],
    gain: [f64; 2],
    vd_gain: [f64; 4],
    v_cap: f64,
    out: f64,
}

impl RcDiscMod {
    fn new(r1: f64, r2: f64, r3: f64, r4: f64, c: f64, vp: f64) -> Self {
        let mut rc = [r1 + r2, r2];
        if rc[0] < 1.0 {
            rc[0] = 1.0;
        }
        if rc[1] < 1.0 {
            rc[1] = 1.0;
        }
        let rc2 = [r4, res_2_parallel(r3, r4)];
        Self {
            vp,
            exp_low: [rc_discharge_exp(c * rc[0]), rc_discharge_exp(c * rc[1])],
            gain: [
                res_voltage_divider(rc[0], r4),
                res_voltage_divider(rc[1], r4),
            ],
            exp_high: [
                rc_discharge_exp(c * (rc[0] + rc2[0])),
                rc_discharge_exp(c * (rc[1] + rc2[0])),
                rc_discharge_exp(c * (rc[0] + rc2[1])),
                rc_discharge_exp(c * (rc[1] + rc2[1])),
            ],
            vd_gain: [
                res_voltage_divider(rc[0], rc2[0]),
                res_voltage_divider(rc[1], rc2[0]),
                res_voltage_divider(rc[0], rc2[1]),
                res_voltage_divider(rc[1], rc2[1]),
            ],
            v_cap: 0.0,
            out: 0.0,
        }
    }

    fn step(&mut self, in1: f64, in2: f64) {
        let mut v_cap = self.v_cap;
        let mod1 = usize::from(in1 > 0.5);
        let mod2 = usize::from(in2 > 0.6);
        let mod_state = (mod2 << 1) + mod1;
        let u = if mod1 != 0 { 0.0 } else { self.vp };
        let mut diff = u - v_cap;
        let vd = diff * self.vd_gain[mod_state];
        if vd < -0.6 {
            diff = u + 0.6 - v_cap;
            diff = fnma(diff, self.exp_low[mod1], diff);
            v_cap += diff;
            self.out = if mod2 != 0 { 0.0 } else { -0.6 };
        } else {
            diff = fnma(diff, self.exp_high[mod_state], diff);
            v_cap += diff;
            self.out = if mod2 != 0 {
                0.0
            } else {
                (u - v_cap) * self.gain[mod1]
            };
        }
        self.v_cap = v_cap;
    }
}

/// dst_rcdisc2: an RC with a switched input and charge resistor.
#[derive(Clone, Debug, PartialEq)]
struct RcDisc2 {
    in0: f64,
    in1: f64,
    exponent0: f64,
    exponent1: f64,
    v_out: f64,
}

impl RcDisc2 {
    fn new(in0: f64, r0: f64, in1: f64, r1: f64, c: f64) -> Self {
        Self {
            in0,
            in1,
            exponent0: rc_discharge_exp(r0 * c),
            exponent1: rc_discharge_exp(r1 * c),
            v_out: 0.0,
        }
    }

    fn step(&mut self, switch: f64) {
        let first = switch == 0.0;
        let mut diff = (if first { self.in0 } else { self.in1 }) - self.v_out;
        diff = fnma(
            diff,
            if first {
                self.exponent0
            } else {
                self.exponent1
            },
            diff,
        );
        self.v_out += diff;
    }
}

/// dst_diode_mix with dkong_diode_mix_table: the higher of the two inputs
/// behind one and two diode drops.
fn diode_mix(in0: f64, in1: f64) -> f64 {
    let mut max = 0.0;
    for val in [in0 - DK_1N5553_V, in1 - DK_1N5553_V * 2.0] {
        if val > max {
            max = val;
        }
    }
    max
}

/// dst_rcintegrate: a transistor charging an RC (Couriersud's Ebers-Moll
/// approximation).
#[derive(Clone, Debug, PartialEq)]
struct RcIntegrate {
    kind: u8,
    r1: f64,
    r2: f64,
    r3: f64,
    vp: f64,
    gain_r1_r2: f64,
    f: f64,
    exp_exponent0: f64,
    exp_exponent1: f64,
    c_exp0: f64,
    c_exp1: f64,
    em_ic_0_7: f64,
    v_cap: f64,
    v_ce: f64,
    out: f64,
}

/// EM_IC: ALPHAT * IES * exp(x / KT - 1).
fn em_ic(x: f64) -> f64 {
    0.99 * 7e-15 * (x / 0.026 - 1.0).exp()
}

impl RcIntegrate {
    /// `kind` is DISC_RC_INTEGRATE_TYPE1 (0: the cap's voltage) or TYPE3
    /// (2: the collector's).
    fn new(r1: f64, r2: f64, r3: f64, c: f64, vp: f64, kind: u8) -> Self {
        let dt = SAMPLE_TIME;
        let r = fma(r1 / r2, r3, r1) + r3;
        let f = res_voltage_divider(r3, r2);
        let exponent0 = -r * f * c;
        let exponent1 = -(r1 + r2) * c;
        let exp_exponent0 = (dt / exponent0).exp();
        let exp_exponent1 = (dt / exponent1).exp();
        Self {
            kind,
            r1,
            r2,
            r3,
            vp,
            gain_r1_r2: res_voltage_divider(r1, r2),
            f,
            exp_exponent0,
            exp_exponent1,
            c_exp0: c / exponent0 * exp_exponent0,
            c_exp1: c / exponent1 * exp_exponent1,
            em_ic_0_7: em_ic(0.7),
            v_cap: 0.0,
            v_ce: 0.0,
            out: 0.0,
        }
    }

    fn step(&mut self, input: f64) {
        let u = input;
        let vp = self.vp;
        let (i_q, rg, mut v_e);
        if u - 0.7 < self.v_cap * self.gain_r1_r2 {
            // Discharging.
            let mut diff = 0.0 - self.v_cap;
            let i_c = self.c_exp1 * diff;
            diff = fnma(diff, self.exp_exponent1, diff);
            self.v_cap += diff;
            i_q = 0.0;
            v_e = self.v_cap * self.gain_r1_r2;
            rg = v_e / i_c;
        } else {
            // Charging.
            let mut diff = fma(vp - self.v_ce, self.f, -self.v_cap);
            let i_c = 0.0 - self.c_exp0 * diff;
            diff = fnma(diff, self.exp_exponent0, diff);
            self.v_cap += diff;
            i_q = i_c + fma(i_c, self.r1, self.v_cap) / self.r2;
            rg = (vp - self.v_ce) / i_q;
            v_e = (rg - self.r3) / rg * (vp - self.v_ce);
        }

        let i_qc = if u > 0.7 + v_e {
            v_e = u - 0.7;
            self.em_ic_0_7
        } else {
            em_ic(u - v_e)
        };

        self.v_ce = cmin(vp - 0.1, fnma(rg, i_qc, vp));
        self.v_ce = cmax(self.v_ce, 0.1);
        self.v_ce = fma(self.v_ce, 0.1, 0.9 * fnma(i_q, self.r3, vp - v_e));

        self.out = match self.kind {
            0 => self.v_cap,
            1 => v_e,
            _ => cmax(0.0, fnma(i_q, self.r3, vp)),
        };
    }
}

/// dss_inverter_osc's table size.
const INV_TAB_SIZE: usize = 500;

/// dss_inverter_osc: an oscillator of CD4049 inverters, type 1 (three
/// inverters) or type 2 (two).
#[derive(Clone, Debug, PartialEq)]
struct InverterOsc {
    type2: bool,
    vb: f64,
    clamp: f64,
    w: f64,
    wc: f64,
    rp: f64,
    r1: f64,
    tf_tab: Vec<f64>,
    v_cap: f64,
    v_g2_old: f64,
    out: f64,
}

impl InverterOsc {
    fn new(rc: f64, rp: f64, c: f64, type2: bool) -> Self {
        // DEFAULT_CD40XX_VALUES(DK_SUP_V)
        let vb = DK_SUP_V;
        let v_out_low = vb * 0.02;
        let v_out_high = vb * 0.98;
        let v_in_fall = vb / 5.0 * 1.5;
        let v_in_rise = vb / 5.0 * 3.5;
        let clamp = 0.1;

        let w = (-SAMPLE_TIME / (rc * c)).exp();
        let wc = (-SAMPLE_TIME / ((rc * rp) / (rp + rc) * c)).exp();
        let tf_b = ((0.0 - (v_out_low / vb).ln()).ln() - (0.0 - (v_out_high / vb).ln()).ln())
            / (v_in_rise / v_in_fall).ln();
        let tf_a = fnma(
            tf_b,
            (v_in_rise / vb).ln(),
            (0.0 - (v_out_low / vb).ln()).ln(),
        );
        let tf_a = tf_a.exp();
        let tf_tab = (0..INV_TAB_SIZE)
            .map(|i| {
                let x = i as f64 / (INV_TAB_SIZE - 1) as f64 * vb;
                let x = x / vb;
                if x > 0.0 {
                    vb * (-tf_a * x.powf(tf_b)).exp()
                } else {
                    vb
                }
            })
            .collect();
        Self {
            type2,
            vb,
            clamp,
            w,
            wc,
            rp,
            r1: rc,
            tf_tab,
            v_cap: 0.0,
            v_g2_old: 0.0,
            out: 0.0,
        }
    }

    fn tf(&self, x: f64) -> f64 {
        if x < 0.0 {
            self.vb
        } else if x <= self.vb {
            self.tf_tab[((INV_TAB_SIZE - 1) as f64 * x / self.vb) as i32 as usize]
        } else {
            self.tf_tab[INV_TAB_SIZE - 1]
        }
    }

    fn step(&mut self) {
        let mut v_i = self.v_cap + self.v_g2_old;
        let (v_g2, v_g3);
        if self.type2 {
            v_g3 = self.tf(v_i);
            v_g2 = self.tf(v_g3);
        } else {
            let v_g1 = self.tf(v_i);
            v_g2 = self.tf(v_g1);
            v_g3 = self.tf(v_g2);
        }

        let mut clamped = false;
        if v_i < -self.clamp {
            v_i = -self.clamp;
            clamped = true;
        } else if v_i > self.vb + self.clamp {
            v_i = self.vb + self.clamp;
            clamped = true;
        }

        let mut diff;
        if clamped {
            let ratio = self.rp / (self.rp + self.r1);
            diff = fma(v_i, 1.0 - ratio, fma(v_g3, ratio, -(self.v_cap + v_g2)));
            diff = fnma(diff, self.wc, diff);
        } else {
            diff = v_g3 - (self.v_cap + v_g2);
            diff = fnma(diff, self.w, diff);
        }

        self.v_cap += diff;
        self.v_g2_old = v_g2;
        self.out = v_g3;
    }
}

/// dkong_custom_mixer: the 555's control voltage from the effect's line
/// (through an open-collector inverter) and the inverter oscillator.
#[derive(Clone, Debug, PartialEq)]
struct CustomMixer {
    r3: f64,
    v: f64,
    i_in1: [f64; 2],
    r_total: [f64; 2],
    exp: [f64; 2],
    out_v: f64,
}

impl CustomMixer {
    fn new(r1: f64, r2: f64, r3: f64, r4: f64, c: f64, v: f64) -> Self {
        // NE555_CV_R
        let cv_r = res_2_parallel(res_k(5.0), res_k(10.0));
        let r_in = [res_2_parallel(r1 + r2, r3), res_2_parallel(r2, r3)];
        let r_total = [
            res_2_parallel(r_in[0] + r4, cv_r),
            res_2_parallel(r_in[1] + r4, cv_r),
        ];
        Self {
            r3,
            v,
            i_in1: [v / (r1 + r2), 0.0],
            r_total,
            exp: [rc_charge_exp(r_total[0] * c), rc_charge_exp(r_total[1] * c)],
            out_v: 0.0,
        }
    }

    fn step(&mut self, in1: f64, in2: f64) {
        let in_1 = usize::from(in1 as i32 != 0);
        let mut i_total = self.v / res_k(5.0);
        i_total += self.i_in1[in_1];
        i_total += in2 / self.r3;
        self.out_v = fma(
            fma(i_total, self.r_total[in_1], -self.out_v),
            self.exp[in_1],
            self.out_v,
        );
    }
}

/// dsd_555_astbl with a control voltage node and dkong_555_vco_desc: the
/// output is the energy of the sample (DISC_555_OUT_ENERGY), 4.5 V high.
#[derive(Clone, Debug, PartialEq)]
struct Astable555 {
    v_out_high: f64,
    v_charge: f64,
    exp_charge: f64,
    exp_discharge: f64,
    t_rc_charge: f64,
    t_rc_discharge: f64,
    flip_flop: bool,
    cap_voltage: f64,
    out: f64,
}

impl Astable555 {
    fn new(r1: f64, r2: f64, c: f64) -> Self {
        let t_rc_charge = (r1 + r2) * c;
        let t_rc_discharge = r2 * c;
        Self {
            v_out_high: DK_SUP_V - 0.5,
            v_charge: DK_SUP_V,
            exp_charge: rc_charge_exp(t_rc_charge),
            exp_discharge: rc_charge_exp(t_rc_discharge),
            t_rc_charge,
            t_rc_discharge,
            flip_flop: true,
            cap_voltage: 0.0,
            out: 0.0,
        }
    }

    fn step(&mut self, ctrlv: f64) {
        let mut x_time = 0.0;
        let mut v_cap = self.cap_voltage;
        let mut flip_flop = self.flip_flop;
        let mut update_exponent = false;

        // Under 0.25 V the circuit would oscillate out of range: ignored.
        if ctrlv < 0.25 {
            return;
        }
        let threshold = ctrlv;
        let trigger = ctrlv / 2.0;
        if v_cap >= threshold {
            flip_flop = false;
        } else if v_cap <= trigger {
            flip_flop = true;
        }
        let v_charge = self.v_charge;

        let mut dt = SAMPLE_TIME;
        loop {
            let v_cap_next = if flip_flop {
                // Charging.
                let exponent = if update_exponent {
                    1.0 - (-dt / self.t_rc_charge).exp()
                } else {
                    self.exp_charge
                };
                let mut next = fma(v_charge - v_cap, exponent, v_cap);
                dt = 0.0;
                if next >= threshold {
                    // The time it overshot by.
                    dt = self.t_rc_charge
                        * (1.0 / (1.0 - ((next - threshold) / (v_charge - v_cap)))).ln();
                    x_time = dt;
                    next = threshold;
                    flip_flop = false;
                    update_exponent = true;
                }
                next
            } else {
                // Discharging.
                let exponent = if update_exponent {
                    1.0 - (-dt / self.t_rc_discharge).exp()
                } else {
                    self.exp_discharge
                };
                let mut next = fnma(v_cap, exponent, v_cap);
                dt = 0.0;
                if next <= trigger {
                    if next < trigger {
                        dt = self.t_rc_discharge * (1.0 / (1.0 - ((trigger - next) / v_cap))).ln();
                    }
                    x_time = dt;
                    next = trigger;
                    flip_flop = true;
                    update_exponent = true;
                }
                next
            };
            v_cap = v_cap_next;
            // while (dt): a NaN goes round again, as in C.
            if dt == 0.0 {
                break;
            }
        }
        self.cap_voltage = v_cap;

        x_time /= SAMPLE_TIME;
        if x_time == 0.0 {
            x_time = 1.0;
        }
        self.out = self.v_out_high * (if flip_flop { x_time } else { 1.0 - x_time });
        self.flip_flop = flip_flop;
    }
}

/// dst_crfilter with a reference of 0 V.
#[derive(Clone, Debug, PartialEq)]
struct CrFilter {
    exponent: f64,
    v_cap: f64,
    out: f64,
}

impl CrFilter {
    fn new(r: f64, c: f64) -> Self {
        Self {
            exponent: rc_charge_exp(r * c),
            v_cap: 0.0,
            out: 0.0,
        }
    }

    fn step(&mut self, input: f64) {
        let v_out = input - self.v_cap;
        let v_diff = v_out - 0.0;
        self.out = v_out;
        self.v_cap = fma(v_diff, self.exponent, self.v_cap);
    }
}

/// dst_rcdisc: an exponential decay from 1 while enabled (Q7, R20, C32).
#[derive(Clone, Debug, PartialEq)]
struct RcDisc {
    exponent0: f64,
    state: u8,
    t: f64,
    out: f64,
}

impl RcDisc {
    fn new(r: f64, c: f64) -> Self {
        Self {
            exponent0: -r * c,
            state: 0,
            t: 0.0,
            out: 0.0,
        }
    }

    fn step(&mut self, enable: f64, input: f64) {
        match self.state {
            0 => {
                if enable != 0.0 {
                    self.state = 1;
                    self.t = 0.0;
                }
                self.out = 0.0;
            }
            _ => {
                if enable != 0.0 {
                    self.out = input * (self.t / self.exponent0).exp();
                    self.t += SAMPLE_TIME;
                } else {
                    self.state = 0;
                }
            }
        }
    }
}

/// dst_sallen_key, low pass, with dkong_sallen_key_info: a second-order
/// filter (calculate_filter2_coefficients).
#[derive(Clone, Debug, PartialEq)]
struct SallenKey {
    a1: f64,
    a2: f64,
    b0: f64,
    b1: f64,
    b2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
    out: f64,
}

impl SallenKey {
    fn new(r1: f64, r2: f64, c1: f64, c2: f64) -> Self {
        use std::f64::consts::PI;
        let fc = 1.0 / (2.0 * PI * (c1 * c2 * r1 * r2).sqrt());
        let q = (c1 * c2 * r1 * r2).sqrt() / (c2 * (r1 + r2));
        let d = 1.0 / q;
        let rate = f64::from(RATE);
        let two_over_t = f64::from(2 * RATE);
        let two_over_t_squared = two_over_t * two_over_t;
        let wc = rate * 2.0 * (PI * fc / rate).tan();
        let wc_squared = wc * wc;
        let den = fma(d * wc, two_over_t, two_over_t_squared) + wc_squared;
        let a1 = 2.0 * (-two_over_t_squared + wc_squared) / den;
        let a2 = (fnma(d * wc, two_over_t, two_over_t_squared) + wc_squared) / den;
        let b0 = wc_squared / den;
        Self {
            a1,
            a2,
            b0,
            b1: 2.0 * b0,
            b2: b0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
            out: 0.0,
        }
    }

    fn step(&mut self, input: f64) {
        let gain = 1.0;
        let t = fnma(self.a2, self.y2, -self.a1 * self.y1);
        let t = fma(self.b0 * gain, input, t);
        let t = fma(self.b1, self.x1, t);
        let v_out = fma(self.b2, self.x2, t);
        self.x2 = self.x1;
        self.x1 = gain * input;
        self.y2 = self.y1;
        self.y1 = v_out;
        self.out = v_out;
    }
}

/// dst_mixer with dkong_mixer_desc: four 47k resistors into 10k, a low
/// pass (C159) and the amplifier's coupling cap (C12).
#[derive(Clone, Debug, PartialEq)]
struct Mixer {
    r: [f64; 4],
    r_total: f64,
    exponent_c_f: f64,
    exponent_c_amp: f64,
    v_cap_f: f64,
    v_cap_amp: f64,
    out: f64,
}

impl Mixer {
    fn new() -> Self {
        // DK_R2, DK_R24, DK_R1, DK_R14
        let r = [res_k(47.0); 4];
        let r_f = res_k(10.0);
        let c_f = cap_n(100.0);
        let c_amp = cap_u(1.0);
        let mut r_total = 0.0;
        for r in r {
            r_total += 1.0 / r;
        }
        r_total += 1.0 / r_f;
        Self {
            r,
            r_total,
            exponent_c_f: rc_charge_exp((1.0 / r_total) * c_f),
            exponent_c_amp: rc_charge_exp(res_k(100.0) * c_amp),
            v_cap_f: 0.0,
            v_cap_amp: 0.0,
            out: 0.0,
        }
    }

    fn step(&mut self, inputs: [f64; 4]) {
        let mut i = 0.0;
        for (v, r) in inputs.iter().zip(self.r) {
            i += v / r;
        }
        let r_total = 1.0 / self.r_total;
        let mut v = i * r_total;
        self.v_cap_f = fma(v - 0.0 - self.v_cap_f, self.exponent_c_f, self.v_cap_f);
        v = self.v_cap_f;
        self.v_cap_amp = fma(v - self.v_cap_amp, self.exponent_c_amp, self.v_cap_amp);
        v -= self.v_cap_amp;
        self.out = v * 1.0;
    }
}

/// The node list of dkong2b_discrete, in its order.
#[derive(Clone, Debug, PartialEq)]
struct Nodes {
    // The inputs (DISCRETE_INPUT_NOT): 1 while the line is low.
    sound2_inv: f64,
    sound1_inv: f64,
    sound0_inv: f64,
    discharge_inv: f64,
    // Stomp.
    n11: Lfsr,
    n12: Counter,
    n15: RcDiscMod,
    n17: RcDisc2,
    n22: RcIntegrate,
    out_sound0_gain: f64,
    // Jump.
    n25: InverterOsc,
    n28: CustomMixer,
    n29: Astable555,
    n33: RcDiscMod,
    n35: RcDisc2,
    n39: RcIntegrate,
    out_sound1_gain: f64,
    // Walk.
    n51: InverterOsc,
    n54: CustomMixer,
    n55: Astable555,
    n60: RcDiscMod,
    n61: CrFilter,
    out_sound2_gain: f64,
    // The DAC.
    adj_dac: f64,
    n70: RcDisc,
    n73: SallenKey,
    // The amplifier.
    n288: Mixer,
    n294: RcIntegrate,
    n295: CrFilter,
    n296: CrFilter,
    out_gain: f64,
}

impl Nodes {
    /// The nodes as discrete_device::device_reset leaves them.
    fn new() -> Self {
        let dk_r3 = res_k(5.1);
        let dk_r4 = res_k(2.0);
        let dk_r5 = 750.0;
        let dk_r6 = res_k(4.7);
        let dk_r7 = res_k(10.0);
        let dk_r8 = res_k(100.0);
        let dk_r9 = res_k(10.0);
        let dk_r10 = res_k(10.0);
        let dk_r15 = res_k(5.6);
        let dk_r16 = res_k(5.6);
        let dk_r17 = res_k(10.0);
        let dk_r18 = res_k(4.7);
        let dk_r20 = res_k(10.0);
        let dk_r25 = res_k(5.1);
        let dk_r26 = res_k(2.0);
        let dk_r27 = 150.0;
        let dk_r28 = res_k(4.7);
        let dk_r29 = res_k(10.0);
        let dk_r30 = res_k(100.0);
        let dk_r31 = res_k(10.0);
        let dk_r32 = res_k(10.0);
        let dk_r35 = res_k(1.0);
        let dk_r36 = res_k(1.0);
        let dk_r38 = res_k(18.0);
        let dk_r39 = res_m(3.3);
        let dk_r49 = res_k(1.2);
        let dk_r44 = res_k(1.2);
        let dk_r45 = res_k(10.0);
        let dk_r46 = res_k(12.0);
        let dk_r47 = res_k(4.3);
        let dk_r48 = res_k(43.0);
        let dk_r50 = res_k(10.0);
        let dk_r51 = res_k(10.0);

        let dk_c13 = cap_u(33.0);
        let dk_c16 = cap_u(1.0);
        let dk_c17 = cap_u(4.7);
        let dk_c18 = cap_u(1.0);
        let dk_c19 = cap_u(1.0);
        let dk_c20 = cap_u(3.3);
        let dk_c21 = cap_u(1.0);
        let dk_c23 = cap_u(4.7);
        let dk_c24 = cap_u(10.0);
        let dk_c25 = cap_u(3.3);
        let dk_c26 = cap_u(3.3);
        let dk_c29 = cap_u(3.3);
        let dk_c30 = cap_u(10.0);
        let dk_c32 = cap_u(10.0);

        // DISCRETE_ADJUSTMENT(DS_ADJ_DAC, 0, 1, DISC_LINADJ, "VR2"): the
        // adjuster stands at its default, 90 of 0-100.
        let pscale = 1.0 / f64::from(100);
        let portval = f64::from(90) * pscale;
        let adj_dac = portval * (1.0 - 0.0) + 0.0;

        Self {
            sound2_inv: 1.0,
            sound1_inv: 1.0,
            sound0_inv: 1.0,
            discharge_inv: 1.0,

            n11: Lfsr::new(),
            n12: Counter::new(),
            n15: RcDiscMod::new(dk_r10, 0.0, 0.0, dk_r9, dk_c21, DK_SUP_V),
            n17: RcDisc2::new(DK_SUP_V, dk_r8 + dk_r7, 0.0, dk_r7, dk_c20),
            n22: RcIntegrate::new(
                dk_r5,
                res_2_parallel(dk_r4 + dk_r3, dk_r6),
                0.0,
                dk_c19,
                DK_SUP_V,
                0,
            ),
            out_sound0_gain: dk_r3 / (dk_r3 + dk_r4),

            n25: InverterOsc::new(dk_r38, dk_r39, dk_c26, false),
            n28: CustomMixer::new(dk_r32, dk_r50, dk_r51, dk_r49, dk_c24, DK_SUP_V),
            n29: Astable555::new(res_k(47.0), res_k(27.0), cap_n(47.0)),
            n33: RcDiscMod::new(dk_r32, 0.0, 0.0, dk_r31, dk_c18, DK_SUP_V),
            n35: RcDisc2::new(DK_SUP_V, dk_r30 + dk_r29, 0.0, dk_r29, dk_c17),
            n39: RcIntegrate::new(
                dk_r27,
                res_2_parallel(dk_r28, dk_r26 + dk_r25),
                0.0,
                dk_c16,
                DK_SUP_V,
                0,
            ),
            out_sound1_gain: dk_r25 / (dk_r26 + dk_r25),

            n51: InverterOsc::new(dk_r47, dk_r48, dk_c30, true),
            n54: CustomMixer::new(dk_r36, dk_r45, dk_r46, dk_r44, dk_c29, DK_SUP_V),
            n55: Astable555::new(res_k(47.0), res_k(27.0), cap_n(33.0)),
            n60: RcDiscMod::new(dk_r36, dk_r18, dk_r35, dk_r17, dk_c25, DK_SUP_V),
            n61: CrFilter::new(dk_r15 + dk_r16, dk_c23),
            out_sound2_gain: dk_r15 / (dk_r15 + dk_r16),

            adj_dac,
            n70: RcDisc::new(dk_r20, dk_c32),
            n73: SallenKey::new(res_k(5.6), res_k(5.6), cap_n(22.0), cap_n(10.0)),

            n288: Mixer::new(),
            n294: RcIntegrate::new(0.0, 150.0, 1000.0, cap_u(33.0), DK_SUP_V, 2),
            n295: CrFilter::new(res_k(50.0), dk_c13),
            n296: CrFilter::new(res_k(1.0), cap_u(4.7)),
            out_gain: 32767.0 / 5.0 * 3.41,
        }
    }

    /// One pass over the node list: one sample, as the output node hands
    /// it to its stream. `dac` is the buffered input's sample.
    fn step(&mut self, dac: f32) -> f32 {
        // Stomp: the noise's counter gates the envelope.
        self.n11.step();
        self.n12.step(self.n11.out);
        let n13 = f64::from(u8::from(self.n12.out > 3.0)) * DK_SUP_V;
        self.n15.step(self.sound2_inv, 0.0);
        let n16 = f64::from(u8::from(self.n15.out > 0.6));
        self.n17.step(n16);
        let n20 = diode_mix(self.n17.v_out, n13);
        self.n22.step(n20);
        let out_sound0 = self.n22.out * self.out_sound0_gain + 0.0;

        // Jump.
        self.n25.step();
        self.n28.step(self.sound1_inv, self.n25.out);
        self.n29.step(self.n28.out_v);
        self.n33.step(self.sound1_inv, 0.0);
        let n34 = f64::from(u8::from(self.n33.out > 0.6));
        self.n35.step(n34);
        let n38 = diode_mix(self.n35.v_out, self.n29.out);
        self.n39.step(n38);
        let out_sound1 = self.n39.out * self.out_sound1_gain + 0.0;

        // Walk.
        self.n51.step();
        self.n54.step(self.sound0_inv, self.n51.out);
        self.n55.step(self.n54.out_v);
        self.n60.step(self.sound0_inv, self.n55.out);
        self.n61.step(self.n60.out);
        let out_sound2 = self.n61.out * self.out_sound2_gain + 0.0;

        // The DAC: the byte as the buffered stream holds it, the decay
        // circuit, the Sallen-Key filter, VR2.
        let ds_dac = f64::from(dac) * 32768.0 * 1.0 + 0.0;
        self.n70.step(self.discharge_inv, 1.0);
        let not_discharge = f64::from(u8::from(self.discharge_inv == 0.0));
        let n71 = (ds_dac * (DK_SUP_V / 256.0)) * (not_discharge + self.n70.out);
        self.n73.step(n71);
        let out_dac = self.n73.out * self.adj_dac + 0.0;

        // The amplifier.
        self.n288
            .step([out_sound0, out_sound1, out_dac, out_sound2]);
        let n289 = self.n288.out + 5.0 * 43.0 / (100.0 + 43.0) + 0.0 + 0.0;
        self.n294.step(n289);
        self.n295.step(self.n294.out);
        self.n296.step(self.n295.out);
        let val = self.n296.out * self.out_gain;
        (val * (1.0 / 32768.0)) as f32
    }

    /// Every value that changes as the circuit runs, in a fixed order.
    fn state(&mut self) -> Vec<&mut f64> {
        let mut v: Vec<&mut f64> = vec![
            &mut self.sound2_inv,
            &mut self.sound1_inv,
            &mut self.sound0_inv,
            &mut self.discharge_inv,
            &mut self.n11.t_left,
            &mut self.n11.out,
            &mut self.n12.out,
        ];
        for n in [&mut self.n15, &mut self.n33, &mut self.n60] {
            v.push(&mut n.v_cap);
            v.push(&mut n.out);
        }
        for n in [&mut self.n17, &mut self.n35] {
            v.push(&mut n.v_out);
        }
        for n in [&mut self.n22, &mut self.n39, &mut self.n294] {
            v.push(&mut n.v_cap);
            v.push(&mut n.v_ce);
            v.push(&mut n.out);
        }
        for n in [&mut self.n25, &mut self.n51] {
            v.push(&mut n.v_cap);
            v.push(&mut n.v_g2_old);
            v.push(&mut n.out);
        }
        for n in [&mut self.n28, &mut self.n54] {
            v.push(&mut n.out_v);
        }
        for n in [&mut self.n29, &mut self.n55] {
            v.push(&mut n.cap_voltage);
            v.push(&mut n.out);
        }
        for n in [&mut self.n61, &mut self.n295, &mut self.n296] {
            v.push(&mut n.v_cap);
            v.push(&mut n.out);
        }
        v.push(&mut self.n70.t);
        v.push(&mut self.n70.out);
        let f = &mut self.n73;
        v.extend([&mut f.x1, &mut f.x2, &mut f.y1, &mut f.y2, &mut f.out]);
        let m = &mut self.n288;
        v.extend([&mut m.v_cap_f, &mut m.v_cap_amp, &mut m.out]);
        v
    }
}

/// The TKG-04 board's sound: the discrete circuit, its streams' positions, and
/// the way to the speaker.
#[derive(Clone, Debug, PartialEq)]
pub struct Sound {
    nodes: Nodes,
    /// Samples the device's stream has made (its end, counted from time 0).
    made: u64,
    /// The buffered DAC input's byte (its m_data) and its stream's end.
    dac_data: u8,
    dac_end: u64,
    /// DAC bytes the device hasn't reached yet: the sample each starts at.
    dac_pending: VecDeque<(u64, u8)>,
    /// The byte at the sample the device makes next.
    dac_now: u8,
    /// The speaker's mixer's latest samples; the first is sample
    /// `stream_base`.
    stream: VecDeque<f32>,
    stream_base: u64,
    /// sound_manager's m_last_update.
    last_update: Attotime,
    /// sound_manager's compressor.
    compressor_scale: f32,
    compressor_counter: i32,
    /// Speaker samples since the last `take`, when kept.
    out: Option<Vec<[f32; 2]>>,
}

impl Default for Sound {
    fn default() -> Self {
        Self::new()
    }
}

/// The first stream sample at or after `t`: a stream updated to `t` has
/// made every sample before it (time_to_buffer_index, rounding up).
fn index_up(t: Attotime) -> u64 {
    let within = (t.attoseconds + STREAM_ATTOS - 1) / STREAM_ATTOS;
    t.seconds.max(0) as u64 * u64::from(RATE) + within as u64
}

/// The stream sample `t` falls in (time_to_buffer_index, rounding down).
fn index_down(t: Attotime) -> u64 {
    t.seconds.max(0) as u64 * u64::from(RATE) + (t.attoseconds / STREAM_ATTOS) as u64
}

impl Sound {
    /// The circuit after the machine's reset at time 0, keeping its
    /// speaker samples.
    pub fn new() -> Self {
        Self {
            nodes: Nodes::new(),
            made: 0,
            dac_data: 0,
            dac_end: 0,
            dac_pending: VecDeque::new(),
            dac_now: 0,
            stream: VecDeque::new(),
            stream_base: 0,
            last_update: Attotime::ZERO,
            compressor_scale: 1.0,
            compressor_counter: 0,
            out: Some(Vec::new()),
        }
    }

    /// Whether to keep the speaker's samples for [`Sound::take`] (on at the
    /// start). Off, the circuit still runs.
    pub fn set_keep(&mut self, on: bool) {
        self.out = on.then(Vec::new);
    }

    /// The machine's reset at `now` (discrete_device::device_reset, from
    /// sound_manager::reset): the stream is brought up to now and every
    /// node starts over. The streams' positions and the compressor stay.
    pub fn reset(&mut self, now: Attotime) {
        self.run_to(index_up(now));
        self.nodes = Nodes::new();
        // dss_input_stream's reset clears the byte without updating its
        // stream: it is heard from the stream's end.
        self.dac_data = 0;
        self.dac_end = self.dac_end.max(self.made);
        self.dac_pending.push_back((self.dac_end, 0));
    }

    /// A write to one of the circuit's inputs at `at`, MAME's
    /// machine().time() at the write: `input` is [`SOUND0`], [`SOUND1`],
    /// [`SOUND2`], [`DISCHARGE`] (the line's bit) or [`DAC`] (the byte).
    /// It is first heard in the sample at or after `at`.
    pub fn write(&mut self, at: Attotime, input: u8, value: u8) {
        if input == DAC {
            // dss_input_stream::input_write, buffered: the DAC's own
            // stream comes up to now, then takes the byte.
            if self.dac_data != value {
                self.dac_end = self.dac_end.max(self.made).max(index_up(at));
                self.dac_data = value;
                self.dac_pending.push_back((self.dac_end, value));
            }
            return;
        }
        // dss_input_not::input_write: the device's stream comes up to now,
        // then the node changes.
        let new = if value != 0 { 0.0 } else { 1.0 };
        let old = match input {
            SOUND0 => self.nodes.sound0_inv,
            SOUND1 => self.nodes.sound1_inv,
            SOUND2 => self.nodes.sound2_inv,
            DISCHARGE => self.nodes.discharge_inv,
            _ => return,
        };
        if old == new {
            return;
        }
        self.run_to(index_up(at));
        match input {
            SOUND0 => self.nodes.sound0_inv = new,
            SOUND1 => self.nodes.sound1_inv = new,
            SOUND2 => self.nodes.sound2_inv = new,
            _ => self.nodes.discharge_inv = new,
        }
    }

    /// discrete_sound_device::sound_stream_update up to sample `end`.
    fn run_to(&mut self, end: u64) {
        while self.made < end {
            while let Some(&(from, value)) = self.dac_pending.front() {
                if from > self.made {
                    break;
                }
                self.dac_now = value;
                self.dac_pending.pop_front();
            }
            // stream_generate: the byte over 32768, as a float.
            let dac = (f64::from(self.dac_now) * (1.0 / 32768.0)) as f32;
            let sample = self.nodes.step(dac);
            // The speaker's mixer (device_mixer_interface): the device's
            // output copied at the route's gain, then the DAC's own stream
            // added at the same gain, the product and the sum fused.
            self.stream
                .push_back(dac.mul_add(ROUTE_GAIN, sample * ROUTE_GAIN));
            self.made += 1;
        }
        self.dac_end = self.dac_end.max(self.made);
        // MAME's buffer holds a second.
        while self.stream.len() > RATE as usize {
            self.stream.pop_front();
            self.stream_base += 1;
        }
    }

    /// sound_manager::update at `now`, its 50 Hz timer: the speaker takes
    /// the whole samples since the last update.
    pub fn update(&mut self, now: Attotime) {
        let period = (now - self.last_update).as_attoseconds();
        let n = (period / MIXER_ATTOS).max(0);
        let endtime = self.last_update + Attotime::new(0, n * MIXER_ATTOS);

        // speaker_device::mix: the view from the last update's time
        // (rounded down to a sample) to this one's (rounded up).
        let start = index_down(self.last_update);
        self.run_to(index_up(endtime));
        let mix: Vec<f32> = (0..n as u64)
            .map(|i| {
                (start + i)
                    .checked_sub(self.stream_base)
                    .and_then(|at| self.stream.get(at as usize))
                    .map_or(0.0, |s| *s)
            })
            .collect();

        // The compressor.
        let mut curmax = 0f32;
        for &s in &mix {
            let s = if s < 0.0 { -s } else { s };
            if s > curmax {
                curmax = s;
            }
        }
        let mut scale = self.compressor_scale;
        if f64::from(curmax * self.compressor_scale) > 1.0 {
            self.compressor_scale = (1.0 / f64::from(curmax)) as f32;
            self.compressor_counter = UPDATE_HZ / 5;
        } else if self.compressor_counter != 0 {
            self.compressor_counter -= 1;
        } else if f64::from(self.compressor_scale) < 1.0
            && f64::from(curmax) * 1.01 * f64::from(self.compressor_scale) < 1.0
        {
            self.compressor_scale *= 1.01;
            if f64::from(self.compressor_scale) > 1.0 {
                self.compressor_scale = 1.0;
            }
        }
        let mut prev = 0f32;
        let mut speakers = Vec::with_capacity(mix.len());
        for (i, &raw) in mix.iter().enumerate() {
            if scale != self.compressor_scale && i != 0 {
                scale = self.adjust_toward_compressor_scale(scale, prev, raw);
            }
            prev = raw * scale;
            speakers.push([prev, prev]);
        }

        self.last_update = endtime;
        // The next update starts at most a sample back.
        let keep_from = index_down(endtime).saturating_sub(1);
        while self.stream_base < keep_from && !self.stream.is_empty() {
            self.stream.pop_front();
            self.stream_base += 1;
        }
        if let Some(out) = &mut self.out {
            out.extend(speakers);
        }
    }

    /// sound_manager::adjust_toward_compressor_scale
    fn adjust_toward_compressor_scale(
        &self,
        curscale: f32,
        prevsample: f32,
        rawsample: f32,
    ) -> f32 {
        let goal = self.compressor_scale;
        let mut proposed = curscale;
        if curscale < goal {
            proposed += 0.01;
            if proposed > goal {
                proposed = goal;
            }
        } else {
            proposed -= 0.01;
            if proposed < goal {
                proposed = goal;
            }
        }
        let cursample = rawsample * curscale;
        let proposed_sample = rawsample * proposed;
        if (cursample < prevsample && proposed_sample < prevsample)
            || (cursample > prevsample && proposed_sample > prevsample)
        {
            proposed
        } else {
            curscale
        }
    }

    /// The speaker's samples (left and right alike) at [`RATE`] made since
    /// the last call: 960 for each update. MAME's WAV holds each as
    /// `(f64::from(s.clamp(-1.0, 1.0)) * 32767.0) as i16`.
    pub fn take(&mut self) -> Vec<[f32; 2]> {
        self.out.as_mut().map(std::mem::take).unwrap_or_default()
    }

    pub fn save(&self, w: &mut Writer) {
        let mut nodes = self.nodes.clone();
        w.u32(nodes.n11.reg);
        w.i32(nodes.n12.last_clock);
        w.u32(nodes.n12.count);
        w.bool(nodes.n29.flip_flop);
        w.bool(nodes.n55.flip_flop);
        w.u8(nodes.n70.state);
        for v in nodes.state() {
            w.u64(v.to_bits());
        }
        w.u64(self.made);
        w.u8(self.dac_data);
        w.u64(self.dac_end);
        w.u8(self.dac_now);
        w.u32(self.dac_pending.len() as u32);
        for &(from, value) in &self.dac_pending {
            w.u64(from);
            w.u8(value);
        }
        w.u64(self.stream_base);
        w.u32(self.stream.len() as u32);
        for s in &self.stream {
            w.u32(s.to_bits());
        }
        w.time(self.last_update);
        w.u32(self.compressor_scale.to_bits());
        w.i32(self.compressor_counter);
    }

    pub fn load(&mut self, r: &mut Reader) -> Result<(), String> {
        let mut nodes = Nodes::new();
        nodes.n11.reg = r.u32()?;
        nodes.n12.last_clock = r.i32()?;
        nodes.n12.count = r.u32()?;
        nodes.n29.flip_flop = r.bool()?;
        nodes.n55.flip_flop = r.bool()?;
        nodes.n70.state = r.u8()?;
        for v in nodes.state() {
            *v = f64::from_bits(r.u64()?);
        }
        self.nodes = nodes;
        self.made = r.u64()?;
        self.dac_data = r.u8()?;
        self.dac_end = r.u64()?;
        self.dac_now = r.u8()?;
        let n = r.u32()?;
        self.dac_pending.clear();
        for _ in 0..n {
            let from = r.u64()?;
            self.dac_pending.push_back((from, r.u8()?));
        }
        self.stream_base = r.u64()?;
        let n = r.u32()?;
        self.stream.clear();
        for _ in 0..n {
            self.stream.push_back(f32::from_bits(r.u32()?));
        }
        self.last_update = r.time()?;
        self.compressor_scale = f32::from_bits(r.u32()?);
        self.compressor_counter = r.i32()?;
        if let Some(out) = &mut self.out {
            out.clear();
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs the 50 Hz updates up to `seconds` and returns the left samples.
    fn run(s: &mut Sound, from: f64, seconds: f64) -> Vec<f32> {
        let first = (from * 50.0).round() as i64 + 1;
        let last = (seconds * 50.0).round() as i64;
        for k in first..=last {
            let t = Attotime::new((k / 50) as i32, (k % 50) * 20_000_000_000_000_000);
            s.update(t);
        }
        s.take().iter().map(|x| x[0]).collect()
    }

    fn at(seconds: f64) -> Attotime {
        let whole = seconds.floor();
        Attotime::new(whole as i32, ((seconds - whole) * 1e18) as i64)
    }

    fn peak(samples: &[f32]) -> f32 {
        samples.iter().fold(0.0, |a, b| a.max(b.abs()))
    }

    /// The circuit 20 s after power-on, the discharge line high as the
    /// game leaves it: the power-on thump has died away.
    fn settled() -> Sound {
        let mut s = Sound::new();
        s.write(Attotime::ZERO, DISCHARGE, 1);
        run(&mut s, 0.0, 20.0);
        s
    }

    #[test]
    fn an_update_makes_960_samples_and_the_second_starts_a_sample_back() {
        let mut s = Sound::new();
        let o = run(&mut s, 0.0, 0.04);
        assert_eq!(o.len(), 1920);
        // The power-on thump is moving here, so a repeat is the speaker's.
        assert_ne!(o[958], o[959]);
        assert_eq!(o[959], o[960]);
        assert_ne!(o[960], o[961]);
        // Nothing more until the next update.
        assert!(s.take().is_empty());
    }

    #[test]
    fn silence_settles_to_a_steady_level() {
        let mut s = settled();
        let o = run(&mut s, 20.0, 21.0);
        assert_eq!(o.len(), 48_000);
        assert!(o.iter().all(|x| x.is_finite()));
        // A fifth of a 16-bit step, and it stays put (the transistor
        // stage's approximation ripples by that much from sample to sample).
        assert!(peak(&o) < 1e-5, "{}", peak(&o));
        assert!(o.windows(3).all(|w| (w[0] - w[2]).abs() < 1e-9));
    }

    #[test]
    fn a_dac_step_goes_through_the_filter_and_out_inverted() {
        let mut s = settled();
        s.write(at(20.0), DAC, 128);
        // The Sallen-Key filter's output, sample by sample: up to a small
        // overshoot (its Q is 0.74) without turning back, then the DAC's
        // level, 128/256 of 5 V.
        let mut trace = Vec::new();
        for k in 0..2000u64 {
            s.run_to(960_000 + k + 1);
            trace.push(s.nodes.n73.out);
        }
        let top = trace.iter().cloned().fold(0.0, f64::max);
        let top_at = trace.iter().position(|&v| v == top).unwrap();
        assert!(trace[..=top_at].windows(2).all(|w| w[0] < w[1]));
        assert!(top > 2.5 && top < 2.5 * 1.1, "{top}");
        assert!((trace[1999] - 2.5).abs() < 2.5e-3, "{}", trace[1999]);
        // The amplifier inverts: the speaker swings down, then the
        // coupling capacitors bring it back.
        let o = run(&mut s, 20.0, 22.0);
        let low = o[..4800].iter().cloned().fold(0.0, f32::min);
        assert!(low < -0.05, "{low}");
        assert!(peak(&o[90_000..]) < 0.01, "{}", peak(&o[90_000..]));
    }

    #[test]
    fn the_dac_is_muted_while_the_discharge_line_stays_low() {
        // Q7 pulls the DAC's reference down through R20 and C32.
        let mut s = Sound::new();
        run(&mut s, 0.0, 20.0);
        s.write(at(20.0), DAC, 128);
        s.run_to(962_000);
        assert!(s.nodes.n73.out.abs() < 1e-6);
    }

    #[test]
    fn each_effect_line_makes_a_burst_that_dies_away() {
        let quiet = settled();
        for (name, input) in [("walk", SOUND0), ("jump", SOUND1), ("stomp", SOUND2)] {
            let mut s = quiet.clone();
            s.write(at(20.0), input, 1);
            s.write(at(20.05), input, 0);
            let o = run(&mut s, 20.0, 24.0);
            let burst = peak(&o[..9600]);
            let after = peak(&o[3 * 48_000..]);
            assert!(burst > 0.05, "{name}: {burst}");
            assert!(after < burst / 100.0, "{name}: {burst} then {after}");
            // And it is this line's doing.
            let mut idle = quiet.clone();
            let still = run(&mut idle, 20.0, 20.2);
            assert!(peak(&still) < 1e-4, "{name}");
        }
    }

    #[test]
    fn a_write_is_heard_from_the_sample_at_or_after_its_time() {
        let quiet = settled();
        let heard = |t: Attotime| {
            let mut s = quiet.clone();
            s.write(t, DAC, 200);
            let o = run(&mut s, 20.0, 20.02);
            // The DAC's own stream reaches the speaker unfiltered, one
            // sample after the stream makes it.
            o.iter().position(|&x| x > 0.004).unwrap()
        };
        let on = Attotime::new(20, 100 * STREAM_ATTOS);
        assert_eq!(heard(on), 101);
        assert_eq!(heard(on + Attotime::new(0, 1)), 102);
        assert_eq!(heard(Attotime::new(20, 99 * STREAM_ATTOS + 1)), 101);
    }

    #[test]
    fn a_dac_byte_written_ahead_of_an_effect_line_keeps_its_own_time() {
        // The sound CPU can be ahead of the timer that writes a latch bit.
        let mut a = settled();
        a.write(at(20.010), DAC, 90);
        a.write(at(20.005), SOUND1, 1);
        let mut b = settled();
        b.write(at(20.005), SOUND1, 1);
        b.write(at(20.010), DAC, 90);
        assert_eq!(run(&mut a, 20.0, 20.1), run(&mut b, 20.0, 20.1));
    }

    #[test]
    fn a_restored_circuit_sounds_the_same() {
        let mut s = settled();
        s.write(at(20.0), SOUND2, 1);
        s.write(at(20.001), DAC, 77);
        s.write(at(20.002), SOUND1, 1);
        s.write(at(20.003), DISCHARGE, 0);
        s.write(at(20.05), SOUND2, 0);
        s.write(at(20.05), SOUND0, 1);
        run(&mut s, 20.0, 20.1);
        // A DAC byte still ahead of the stream, and an effect mid-burst.
        s.write(at(20.1004), DAC, 150);
        s.write(at(20.1003), SOUND0, 0);

        let mut w = Writer::default();
        s.save(&mut w);
        let mut back = Sound::new();
        let mut r = Reader::new(&w.out);
        back.load(&mut r).unwrap();
        r.done().unwrap();
        assert_eq!(back, s);

        for t in [&mut s, &mut back] {
            t.write(at(20.12), DAC, 9);
            t.write(at(20.2), DISCHARGE, 1);
        }
        let a = run(&mut s, 20.1, 21.0);
        let b = run(&mut back, 20.1, 21.0);
        assert_eq!(a.len(), 43_200);
        assert!(peak(&a) > 0.01);
        assert_eq!(a, b);
    }

    #[test]
    fn a_reset_starts_the_circuit_over_where_the_stream_stands() {
        let mut s = settled();
        s.write(at(20.0), DAC, 100);
        s.reset(Attotime::new(20, 480 * STREAM_ATTOS));
        // The thump of power-on again, from the reset's sample on.
        let o = run(&mut s, 20.0, 20.1);
        let mut fresh = Sound::new();
        let first = run(&mut fresh, 0.0, 0.05);
        // The reset is at sample 480 of this update; the speaker is a
        // sample behind, and the DAC's byte is cleared with the nodes.
        assert_eq!(&o[481..481 + 900], &first[..900]);
    }

    #[test]
    fn samples_are_not_kept_when_told_not_to() {
        let mut s = Sound::new();
        s.set_keep(false);
        assert!(run(&mut s, 0.0, 0.1).is_empty());
        s.set_keep(true);
        assert_eq!(run(&mut s, 0.1, 0.12).len(), 960);
    }
}
