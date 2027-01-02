//! MAME's input recordings (`.inp`, made with `mame -record`), read into
//! the controls of each frame, for `gp movie import`.
//!
//! The layout, as MAME 0.276 writes it (src/emu/ioport.cpp, `inp_header`
//! and `record_frame`/`record_port`), and as checked against a recording
//! of an MCR game made in the oracle's image:
//!
//! - A 64-byte header: `MAMEINP\0`, the base time (8 bytes), the format's
//!   major and minor version (3 and 0), 2 reserved bytes, the system's
//!   name (12 bytes, NUL padded) and the MAME that made it (32 bytes).
//! - Then a zlib stream holding one record per frame: the emulated time
//!   (a 4-byte second and an 8-byte attosecond count), the speed (4
//!   bytes), then for each input port in MAME's order (by tag) two 4-byte
//!   words, the port's default value and the bits pressed. The port reads
//!   as their exclusive or.
//!
//! Record N holds the ports the game reads during frame N+1, the frame an
//! input log's entry N runs ([`crate::Controls`]). The MCR board has six
//! ports in that order: one the game never reads, then the SSIO's IP0 to
//! IP4 (coins and starts, player 1, player 2, the DIP switches, unused).
//! Only what an arcade input log can say is taken: coin 1, start 1, tilt
//! and player 1's stick and tap. Anything else pressed (player 2, coin 2,
//! service) or DIP switches off their defaults are refused, in
//! words, rather than dropped.

use std::io::Read as _;

use crate::Controls;

/// What a recording holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inp {
    /// MAME's name for the system it was made on.
    pub system: String,
    /// The MAME that made it, as it names itself (`MAME 0.276 (...)`).
    pub made_by: String,
    /// Each frame's controls, frame 1 first.
    pub frames: Vec<Controls>,
    /// Each frame's ports as the board reads them ([`crate::Board::ports`]'s
    /// order), frame 1 first: what a recording holds that the controls
    /// can't say, such as player 2's buttons on a game that never reads
    /// them.
    pub ports: Vec<[u8; 5]>,
}

const HEADER: usize = 64;
/// Ports in a recording of an MCR set, and the bytes of one frame's record.
const PORTS: usize = 6;
const RECORD: usize = 16 + PORTS * 8;

/// A layout of the Donkey Kong board's ports in a format 3 recording:
/// where IN0, IN1, IN2 and the DIP switches are among its ports, and the
/// defaults the others record (which tell one layout from another: MAME
/// orders a record's ports by tag, and how it sorts them has changed).
struct DkongLayout {
    /// The MAME versions it was measured on, for the error's words.
    measured: &'static str,
    ports: usize,
    in0: usize,
    in1: usize,
    in2: usize,
    dsw0: usize,
    /// (port, its default): VIDHW reads 1 and VR2 0x5a.
    fixed: &'static [(usize, u32)],
}

/// The port table of the `dkong` driver's recordings, each row read off
/// real recordings of the versions it names.
const DKONG_LAYOUTS: [DkongLayout; 2] = [
    // DSW0, IN0, IN1, IN2, SERVICE1, VIDHW, VR2.
    DkongLayout {
        measured: "0.200, 0.217, 0.221, 0.241 and 0.260",
        ports: 7,
        in0: 1,
        in1: 2,
        in2: 3,
        dsw0: 0,
        fixed: &[(4, 0), (5, 1), (6, 0x5a)],
    },
    // IN0, IN1, IN2, DSW0, VR2, VIDHW: the order the driver declares.
    DkongLayout {
        measured: "0.153",
        ports: 6,
        in0: 0,
        in1: 1,
        in2: 2,
        dsw0: 3,
        fixed: &[(4, 0x5a), (5, 1)],
    },
];

/// The controls a frame of the Donkey Kong board's ports holds (active
/// high; [`crate::dkong::ports_of`] the other way).
fn dkong_controls(in0: u8, in2: u8) -> Controls {
    Controls {
        coin: in2 & 0x80 != 0,
        start: in2 & 0x04 != 0,
        right: in0 & 0x01 != 0,
        left: in0 & 0x02 != 0,
        up: in0 & 0x04 != 0,
        down: in0 & 0x08 != 0,
        tap: in0 & 0x10 != 0,
        tilt: false,
    }
}

/// The frames of a format 3 recording of a Donkey Kong board set.
fn dkong_frames(body: &[u8], made_by: &str) -> Result<(Vec<Controls>, Vec<[u8; 5]>), String> {
    let word = |o: usize| u32::from_le_bytes(body[o..o + 4].try_into().expect("4 bytes"));
    let fits = |l: &DkongLayout| {
        let rec = 16 + l.ports * 8;
        !body.is_empty()
            && body.len().is_multiple_of(rec)
            && l.fixed.iter().all(|&(p, def)| word(16 + p * 8) == def)
    };
    let Some(l) = DKONG_LAYOUTS.iter().find(|l| fits(l)) else {
        return Err(format!(
            "the recording ({made_by}) has its input ports in an order this doesn't know: the Donkey Kong layouts known are those of MAME {}",
            DKONG_LAYOUTS.map(|l| l.measured).join("; and ")
        ));
    };
    let rec = 16 + l.ports * 8;
    let mut frames = Vec::with_capacity(body.len() / rec);
    let mut ports = Vec::with_capacity(body.len() / rec);
    for r in body.chunks_exact(rec) {
        let port = |i: usize| {
            let w = |o: usize| u32::from_le_bytes(r[o..o + 4].try_into().expect("4 bytes"));
            (w(16 + i * 8) ^ w(20 + i * 8)) as u8
        };
        let p = [port(l.in0), port(l.in1), port(l.in2), port(l.dsw0), 0];
        frames.push(dkong_controls(p[0], p[2]));
        ports.push(p);
    }
    Ok((frames, ports))
}

/// The header of the recordings MAME wrote up to 0.106 (and WolfMAME
/// 0.106 still does): the set's name in 9 bytes, 3 of version, 20 unused.
const OLD_HEADER: usize = 32;
/// A frame of those: 30 ports of 4 bytes each, the high byte first, and
/// 4 bytes WolfMAME adds (the speed).
const OLD_RECORD: usize = 30 * 4 + 4;

/// Reads a recording of the old layout (MAME 0.106): no magic, no
/// compression, every frame the value of each of 30 ports. Only the
/// Donkey Kong board's sets are known: their ports are IN0, IN1, IN2 and
/// the DIP switches, in the order the driver declares them.
fn parse_old(bytes: &[u8], max_frames: usize) -> Result<Inp, String> {
    let not = || "not a MAME input recording (no MAMEINP header)".to_string();
    if bytes.len() < OLD_HEADER {
        return Err(not());
    }
    let end = bytes[..9].iter().position(|&c| c == 0).ok_or_else(not)?;
    let system = std::str::from_utf8(&bytes[..end]).map_err(|_| not())?;
    if system.is_empty()
        || !system
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err(not());
    }
    let Some(set) = crate::romset::set(system) else {
        return Err(unknown_system(system));
    };
    if !set.is_dkong() {
        return Err(format!(
            "a recording of {system} in the layout MAME wrote up to 0.106: only the Donkey Kong board's ports are known in that layout"
        ));
    }
    let body = &bytes[OLD_HEADER..];
    let (records, rest) = body.as_chunks::<OLD_RECORD>();
    if !rest.is_empty() {
        return Err(format!(
            "{} bytes of frames isn't a whole number of {OLD_RECORD}-byte records: not a WolfMAME 0.106 recording",
            body.len()
        ));
    }
    if body.len() / OLD_RECORD > max_frames {
        return Err(format!("the recording is longer than {max_frames} frames"));
    }
    let mut frames = Vec::with_capacity(body.len() / OLD_RECORD);
    let mut ports = Vec::with_capacity(body.len() / OLD_RECORD);
    for r in records {
        let port = |i: usize| u32::from_be_bytes(r[i * 4..i * 4 + 4].try_into().expect("4")) as u8;
        let p = [port(0), port(1), port(2), port(3), 0];
        frames.push(dkong_controls(p[0], p[2]));
        ports.push(p);
    }
    Ok(Inp {
        system: system.to_owned(),
        made_by: format!(
            "MAME of the 0.106 layout (version bytes {} {} {})",
            bytes[9], bytes[10], bytes[11]
        ),
        frames,
        ports,
    })
}

fn unknown_system(system: &str) -> String {
    let known = crate::romset::known();
    if known.is_empty() {
        format!(
            "the recording was made on {system}, and {}",
            crate::romset::NO_SETS
        )
    } else {
        format!(
            "the recording was made on {system}, which isn't a set gp-arcade knows ({})",
            known.iter().map(|s| s.name).collect::<Vec<_>>().join(", ")
        )
    }
}

/// Reads a recording of a known set: format 3 (MAME 0.146 on) of an MCR
/// or a Donkey Kong board set, or the old layout (0.106) of a Donkey Kong
/// board set. `max_frames` bounds what a crafted file can make it
/// decompress.
pub fn parse(bytes: &[u8], max_frames: usize) -> Result<Inp, String> {
    if bytes.len() < HEADER || &bytes[..8] != b"MAMEINP\0" {
        return parse_old(bytes, max_frames);
    }
    let (major, minor) = (bytes[16], bytes[17]);
    if major != 3 {
        return Err(format!(
            "a MAME input recording of format {major}.{minor}; this reads format 3 (MAME 0.146 on)"
        ));
    }
    let text = |b: &[u8]| {
        let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
        String::from_utf8_lossy(&b[..end]).into_owned()
    };
    let system = text(&bytes[20..32]);
    let made_by = text(&bytes[32..64]);
    let Some(set) = crate::romset::set(&system) else {
        return Err(unknown_system(&system));
    };
    let dkong = set.is_dkong();
    // The widest record of the layouts known, so the bound holds for all.
    let widest = if dkong { 16 + 7 * 8 } else { RECORD };
    let limit = (max_frames * widest) as u64 + 1;
    let mut body = Vec::new();
    flate2::read::ZlibDecoder::new(&bytes[HEADER..])
        .take(limit)
        .read_to_end(&mut body)
        .map_err(|e| format!("the recording's frames don't decompress: {e}"))?;
    if body.len() as u64 >= limit {
        return Err(format!("the recording is longer than {max_frames} frames"));
    }
    if dkong {
        let (frames, ports) = dkong_frames(&body, &made_by)?;
        if frames.len() > max_frames {
            return Err(format!("the recording is longer than {max_frames} frames"));
        }
        return Ok(Inp {
            system,
            made_by,
            frames,
            ports,
        });
    }
    if body.len() % RECORD != 0 {
        return Err(format!(
            "{} bytes of frames isn't a whole number of {RECORD}-byte records: not an MCR recording of MAME 0.276's layout ({PORTS} input ports)",
            body.len()
        ));
    }
    let mut frames = Vec::with_capacity(body.len() / RECORD);
    for (n, rec) in body.as_chunks::<RECORD>().0.iter().enumerate() {
        let port = |i: usize| {
            let at = 16 + i * 8;
            let word = |o: usize| u32::from_le_bytes(rec[o..o + 4].try_into().expect("4 bytes"));
            (word(at) ^ word(at + 4)) as u8
        };
        let frame = n + 1;
        let (ip0, ip1, ip2, ip3) = (port(1), port(2), port(3), port(4));
        let held = |v: u8, mask: u8| v & mask == 0;
        if ip0 | 0x25 != 0xff {
            return Err(format!(
                "frame {frame} presses something on IP0 besides coin 1, start 1 and tilt (it reads {ip0:02x}): coin 2, start 2 and service aren't in gp-arcade-input 0"
            ));
        }
        if ip1 | 0x1f != 0xff || ip2 != 0xff {
            return Err(format!(
                "frame {frame} presses player 2's controls or an unknown bit (IP1 {ip1:02x}, IP2 {ip2:02x}): gp-arcade-input 0 has player 1's only"
            ));
        }
        if ip3 != Controls::default().ports()[3] {
            return Err(format!(
                "frame {frame} has the DIP switches at {ip3:02x}, not the defaults gp-arcade runs (fb)"
            ));
        }
        frames.push(Controls {
            coin: held(ip0, 0x01),
            start: held(ip0, 0x04),
            right: held(ip1, 0x01),
            left: held(ip1, 0x02),
            down: held(ip1, 0x04),
            up: held(ip1, 0x08),
            tap: held(ip1, 0x10),
            tilt: held(ip0, 0x20),
        });
    }
    let ports = frames.iter().map(|c| c.ports()).collect();
    Ok(Inp {
        system,
        made_by,
        frames,
        ports,
    })
}

/// A recording in MAME's layout, from each frame's controls: what MAME
/// would write for them. For tests, and to hand a scripted run to MAME's
/// `-playback`.
pub fn write(system: &str, frames: &[Controls]) -> Vec<u8> {
    use std::io::Write as _;
    let mut out = Vec::with_capacity(HEADER + 64);
    out.extend_from_slice(b"MAMEINP\0");
    out.extend_from_slice(&[0; 8]);
    out.extend_from_slice(&[3, 0, 0, 0]);
    let mut name = [0u8; 12];
    name[..system.len().min(12)].copy_from_slice(&system.as_bytes()[..system.len().min(12)]);
    out.extend_from_slice(&name);
    let mut app = [0u8; 32];
    app[..10].copy_from_slice(b"gp-arcade ");
    out.extend_from_slice(&app);
    let period = crate::attotime::ATTOSECONDS_PER_SECOND / 30;
    let mut body = Vec::with_capacity(frames.len() * RECORD);
    for (n, c) in frames.iter().enumerate() {
        let atto = n as i64 * period;
        let sec = atto / crate::attotime::ATTOSECONDS_PER_SECOND;
        body.extend_from_slice(&(sec as i32).to_le_bytes());
        body.extend_from_slice(&(atto % crate::attotime::ATTOSECONDS_PER_SECOND).to_le_bytes());
        body.extend_from_slice(&(1u32 << 20).to_le_bytes());
        let ports = c.ports();
        let defaults = Controls::default().ports();
        let mut word = |def: u8, now: u8| {
            body.extend_from_slice(&u32::from(def).to_le_bytes());
            body.extend_from_slice(&u32::from(def ^ now).to_le_bytes());
        };
        word(0xff, 0xff);
        for i in 0..5 {
            word(defaults[i], ports[i]);
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
    z.write_all(&body).expect("writing to memory");
    out.extend_from_slice(&z.finish().expect("writing to memory"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frames() -> Vec<Controls> {
        let mut f = vec![Controls::default(); 40];
        f[5].coin = true;
        f[9].start = true;
        f[20].tap = true;
        f[21].left = true;
        f[22].up = true;
        f[23].down = true;
        f[24].right = true;
        f
    }

    #[test]
    fn a_written_recording_reads_back() {
        crate::testrom::known_made_up_set("madeupinp");
        let bytes = write("madeupinp", &frames());
        let inp = parse(&bytes, 1000).unwrap();
        assert_eq!(inp.system, "madeupinp");
        assert_eq!(inp.frames, frames());
    }

    #[test]
    fn refusals() {
        assert!(parse(b"not an inp", 10).is_err());
        crate::testrom::known_made_up_set("madeupinp");
        let good = write("madeupinp", &frames());
        let mut bad = good.clone();
        bad[16] = 2;
        assert!(parse(&bad, 10_000).unwrap_err().contains("format 2"));
        let other = write("madeupnot", &frames());
        assert!(parse(&other, 10_000).unwrap_err().contains("madeupnot"));
        assert!(parse(&good, 10).unwrap_err().contains("longer than 10"));
        // Player 2's start (IP0 bit 3) can't be said in the log.
        let mut body = Vec::new();
        flate2::read::ZlibDecoder::new(&good[HEADER..])
            .read_to_end(&mut body)
            .unwrap();
        body[16 + 8 + 4] ^= 0x08;
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        std::io::Write::write_all(&mut z, &body).unwrap();
        let mut p2 = good[..HEADER].to_vec();
        p2.extend(z.finish().unwrap());
        assert!(parse(&p2, 10_000).unwrap_err().contains("frame 1"));
    }

    /// A record of a Donkey Kong recording: the time and speed, then each
    /// port's default and what is pressed.
    fn dk_record(ports: &[(u32, u32)]) -> Vec<u8> {
        let mut r = vec![0u8; 16];
        for &(def, pressed) in ports {
            r.extend_from_slice(&def.to_le_bytes());
            r.extend_from_slice(&pressed.to_le_bytes());
        }
        r
    }

    #[test]
    fn a_donkey_kong_recording_is_read_by_the_layout_its_defaults_show() {
        // 0.200 on: DSW0, IN0, IN1, IN2, SERVICE1, VIDHW, VR2.
        let mut body = dk_record(&[
            (0x80, 0),
            (0, 0x11),
            (0, 0x10),
            (0, 0x84),
            (0, 0),
            (1, 0),
            (0x5a, 0),
        ]);
        body.extend(dk_record(&[
            (0x80, 0),
            (0, 0x02),
            (0, 0),
            (0, 0),
            (0, 0),
            (1, 0),
            (0x5a, 0),
        ]));
        let (frames, ports) = dkong_frames(&body, "0.260W").unwrap();
        assert_eq!(ports, [[0x11, 0x10, 0x84, 0x80, 0], [0x02, 0, 0, 0x80, 0]]);
        assert!(frames[0].right && frames[0].tap && frames[0].coin && frames[0].start);
        assert!(frames[1].left && !frames[1].coin);
        // 0.153: IN0, IN1, IN2, DSW0, VR2, VIDHW.
        let body = dk_record(&[(0, 0x04), (0, 0), (0, 0x04), (0x80, 0), (0x5a, 0), (1, 0)]);
        let (frames, ports) = dkong_frames(&body, "0.153").unwrap();
        assert_eq!(ports, [[0x04, 0, 0x04, 0x80, 0]]);
        assert!(frames[0].up && frames[0].start);
        // An order no row knows is refused in words.
        let body = dk_record(&[(0x5a, 0), (0, 0), (0, 0), (0x80, 0), (0, 0), (1, 0)]);
        let e = dkong_frames(&body, "0.999").unwrap_err();
        assert!(e.contains("an order this doesn't know"), "{e}");
    }

    #[test]
    fn a_file_with_no_header_of_either_kind_is_refused() {
        let e = parse(&[0xff; 200], 1000).unwrap_err();
        assert!(e.contains("not a MAME input recording"), "{e}");
    }
}
