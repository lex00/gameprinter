//! Plays a MAME oracle capture's input log on the set's board and
//! compares every frame's RAM, input ports and picture hash with MAME's,
//! and the AY writes when the capture has them (`ay.tsv`).
//!
//!   cargo run --release -p gp-arcade --example compare -- \
//!       --rom $GP_ROM_DIR/arcade/SET.zip \
//!       --capture ~/.gameprinter/work/oracle/CAPTURE \
//!       --log GAME/inputs/oracle/LOG.input \
//!       [--mame 0.264] [--all] [--png DIR] [--at N] [--dump N]...
//!
//! `--mame VERSION` times the board as that MAME did (0.276 unless said;
//! Donkey Kong's board also has 0.264 and 0.221): the version the capture
//! or the recording was made with.
//!
//! With `--inp FILE.inp` in place of `--capture` and `--log` it plays a
//! MAME recording to its end on Donkey Kong's board, printing the game's
//! mode, lives, level and score as it goes. `--check DIR` compares it
//! with MAME's playback of the same recording: DIR/keys.bin holds 112
//! bytes of every frame (6000-603F, 6200-622F) and DIR/full.bin the whole
//! RAM record each 1000 frames and at the end.
//!
//! It prints the first frame that differs and how, or that every frame
//! matches. `--all` goes on to the end and counts the frames that differ in
//! each way. `--png DIR` writes our picture beside MAME's for the first
//! differing frame that has a MAME shot (or frame `--at N`): ours on the
//! left. The pictures show the game's art, so DIR must be outside any repo.
//! `--dump N` prints, for frame N, every 16-byte row of the RAM record
//! that differs, ours above MAME's, and both CPUs' registers. `--trace N`
//! prints every instruction both CPUs start during frame N. The set's chip
//! list comes from its game's roms.toml: $GP_GAMES_DIR names the games
//! checkout (gp_arcade::romset).

use std::path::PathBuf;
use std::process::ExitCode;

use gp_arcade::oracle::{Capture, FrameDiff, InputLog, compare};
use gp_arcade::{Board, Romset};

struct Args {
    rom: PathBuf,
    capture: PathBuf,
    log: PathBuf,
    all: bool,
    png: Option<PathBuf>,
    at: Option<usize>,
    dump: Vec<usize>,
    trace: Option<usize>,
    mame: String,
    inp: Option<PathBuf>,
    check: Option<PathBuf>,
}

fn args() -> Result<Args, String> {
    let mut a = Args {
        rom: PathBuf::new(),
        capture: PathBuf::new(),
        log: PathBuf::new(),
        all: false,
        png: None,
        at: None,
        dump: Vec::new(),
        trace: None,
        mame: "0.276".into(),
        inp: None,
        check: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--rom" => a.rom = value()?.into(),
            "--capture" => a.capture = value()?.into(),
            "--log" => a.log = value()?.into(),
            "--all" => a.all = true,
            "--mame" => a.mame = value()?,
            "--inp" => a.inp = Some(value()?.into()),
            "--check" => a.check = Some(value()?.into()),
            "--png" => a.png = Some(value()?.into()),
            "--at" => a.at = Some(value()?.parse().map_err(|e| format!("--at: {e}"))?),
            "--trace" => a.trace = Some(value()?.parse().map_err(|e| format!("--trace: {e}"))?),
            "--dump" => a
                .dump
                .push(value()?.parse().map_err(|e| format!("--dump: {e}"))?),
            _ => return Err(format!("unknown argument {arg}")),
        }
    }
    if a.rom.as_os_str().is_empty() {
        return Err("--rom is needed".into());
    }
    if a.inp.is_none() && (a.capture.as_os_str().is_empty() || a.log.as_os_str().is_empty()) {
        return Err("--capture and --log are needed, or --inp".into());
    }
    Ok(a)
}

/// A picture of the board's screen size (`size`: width, height).
fn read_png(path: &std::path::Path, size: (usize, usize)) -> Result<Vec<u32>, String> {
    #[allow(non_snake_case)]
    let (WIDTH, HEIGHT) = size;
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0; reader.output_buffer_size().ok_or("png too big")?];
    let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    let ch = info.color_type.samples();
    if info.width as usize != WIDTH || info.height as usize != HEIGHT || ch < 3 {
        return Err(format!(
            "{}: not a {WIDTH}x{HEIGHT} RGB picture",
            path.display()
        ));
    }
    Ok(buf[..info.buffer_size()]
        .chunks(ch)
        .map(|p| (u32::from(p[0]) << 16) | (u32::from(p[1]) << 8) | u32::from(p[2]))
        .collect())
}

/// Ours on the left, MAME's on the right, and a third panel marking the
/// pixels that differ in red.
fn write_side_by_side(
    path: &std::path::Path,
    ours: &[u32],
    theirs: &[u32],
    size: (usize, usize),
) -> Result<usize, String> {
    #[allow(non_snake_case)]
    let (WIDTH, HEIGHT) = size;
    let w = WIDTH * 3;
    let mut rgb = vec![0u8; w * HEIGHT * 3];
    let mut differ = 0;
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let a = ours[y * WIDTH + x];
            let b = theirs[y * WIDTH + x];
            let diff = if a == b {
                (a >> 2) & 0x3f3f3f
            } else {
                differ += 1;
                0xff0000
            };
            for (panel, c) in [a, b, diff].into_iter().enumerate() {
                let at = (y * w + panel * WIDTH + x) * 3;
                rgb[at] = (c >> 16) as u8;
                rgb[at + 1] = (c >> 8) as u8;
                rgb[at + 2] = c as u8;
            }
        }
    }
    let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, HEIGHT as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut wr = enc.write_header().map_err(|e| e.to_string())?;
    wr.write_image_data(&rgb).map_err(|e| e.to_string())?;
    Ok(differ)
}

/// Plays a MAME recording to its end on Donkey Kong's board. Whether it
/// agreed with MAME's playback, when there is one to check against.
fn play_recording(rom: &Romset, inp: &std::path::Path, a: &Args) -> Result<bool, String> {
    use gp_arcade::dkong::{Dkong, RAM_RECORD, Timing};
    if !rom.dkong {
        return Err("--inp plays a recording on Donkey Kong's board only".into());
    }
    let timing = match a.mame.as_str() {
        "0.276" => Timing::Mame276,
        "0.264" => Timing::Mame264,
        "0.221" => Timing::Mame221,
        v => {
            return Err(format!(
                "no board is timed as MAME {v}: 0.276, 0.264 or 0.221"
            ));
        }
    };
    let bytes = std::fs::read(inp).map_err(|e| format!("{}: {e}", inp.display()))?;
    let rec = gp_arcade::inp::parse(&bytes, 2_000_000)?;
    println!(
        "{} frames of {} made by {}",
        rec.ports.len(),
        rec.system,
        rec.made_by
    );
    let mut t = Dkong::power_on_as(rom, timing);
    let read = |name: &str| -> Result<Vec<u8>, String> {
        match &a.check {
            Some(d) => std::fs::read(d.join(name)).map_err(|e| format!("{name}: {e}")),
            None => Ok(Vec::new()),
        }
    };
    let (keys, full) = (read("keys.bin")?, read("full.bin")?);
    let (mut bad_keys, mut bad_full, mut fulls) = (0usize, 0usize, 0usize);
    let total = rec.ports.len();
    for (n, p) in rec.ports.iter().enumerate() {
        t.step_ports([p[0], p[1], p[2], p[3]]);
        let f = n + 1;
        if let Some(theirs) = keys.get(n * 112..(n + 1) * 112) {
            let r = t.ram_record();
            if r[..0x40] != theirs[..0x40] || r[0x200..0x230] != theirs[0x40..] {
                bad_keys += 1;
                if bad_keys <= 3 {
                    println!("frame {f}: the key bytes differ from MAME's");
                }
            }
        }
        if (f % 1000 == 0 || f == total) && !full.is_empty() {
            if full.get(fulls * RAM_RECORD..(fulls + 1) * RAM_RECORD) != Some(&t.ram_record()[..]) {
                bad_full += 1;
                if bad_full <= 3 {
                    println!("frame {f}: the RAM record differs from MAME's");
                }
            }
            fulls += 1;
        }
        if f % 60000 == 0 || f + 600 >= total && f % 120 == 0 || f == total {
            println!(
                "{f}\tmode {:02x} lives {:02x} level {:02x} score {:02x}{:02x}{:02x}",
                t.peek(0x6005),
                t.peek(0x6228),
                t.peek(0x6229),
                t.peek(0x60b4),
                t.peek(0x60b3),
                t.peek(0x60b2)
            );
        }
    }
    if a.check.is_some() {
        println!(
            "against MAME: key bytes differ on {bad_keys} of {} frames, whole RAM on {bad_full} of {fulls} samples",
            keys.len() / 112
        );
    }
    Ok(bad_keys == 0 && bad_full == 0)
}

fn dump(t: &dyn Board, cap: &Capture, n: usize) {
    let ours = t.ram_record();
    let theirs = cap.ram(n);
    println!("frame {n} dump (ours, then MAME's):");
    for row in (0..ours.len()).step_by(16) {
        if ours[row..row + 16] != theirs[row..row + 16] {
            let hex = |b: &[u8]| {
                b.iter()
                    .map(|x| format!("{x:02x}"))
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            println!(
                "  {:<28} {}",
                gp_arcade::oracle::ram_address_of(ours.len(), row),
                hex(&ours[row..row + 16])
            );
            println!("  {:<28} {}", "", hex(&theirs[row..row + 16]));
        }
    }
    for cpu in 0..2 {
        match t.z80(cpu) {
            Some(z) => println!("  cpu {cpu} {z:?}"),
            None => println!("  cpu {cpu} pc {:04x}", t.cpu_pc(cpu)),
        }
    }
    println!(
        "  MAME pcs: main {:04x} ssio {:04x}",
        cap.rows[n].main_pc, cap.rows[n].ssio_pc
    );
}

fn run() -> Result<bool, String> {
    let a = args()?;
    let rom = Romset::load_zip(&a.rom).map_err(|e| e.to_string())?;
    for extra in &rom.extras {
        println!("romset: {extra}");
    }
    if let Some(inp) = &a.inp {
        return play_recording(&rom, inp, &a);
    }
    let cap = Capture::load(&a.capture)?;
    let log = InputLog::parse(
        &std::fs::read_to_string(&a.log).map_err(|e| format!("{}: {e}", a.log.display()))?,
    )?;
    if log.system != rom.name {
        return Err(format!(
            "the log is for {}, the romset is {}",
            log.system, rom.name
        ));
    }
    let frames = cap.rows.len();
    println!("capture {}: {} frames", a.capture.display(), frames);

    let mut t = gp_arcade::board::power_on_as(&rom, &a.mame)?;
    if t.ram_record().len() != cap.record {
        return Err(format!(
            "the capture's frames hold {} bytes of RAM and the set's board ({}) {}: the capture is of another board",
            cap.record,
            t.spec().id,
            t.ram_record().len()
        ));
    }
    let mut first: Option<(usize, FrameDiff)> = None;
    let (mut ram_frames, mut port_frames, mut pic_frames, mut ay_frames) = (0, 0, 0, 0);
    let mut ay_writes = 0usize;
    let mut watchdog_seen = false;
    let mut png_written = false;
    for n in 0..frames {
        if n > 0 {
            if a.trace == Some(n) {
                t.set_trace(true);
            }
            t.step(log.controls(n));
            if a.trace == Some(n) {
                let tr = t.take_trace();
                t.set_trace(false);
                for e in tr {
                    println!(
                        "trace {} {} pc {:04x} af {:04x} bc {:04x} de {:04x} hl {:04x}",
                        if e.cpu == 0 { "main" } else { "ssio" },
                        e.time,
                        e.pc,
                        e.af,
                        e.bc,
                        e.de,
                        e.hl
                    );
                }
            }
        }
        if t.watchdog_fired() && !watchdog_seen {
            watchdog_seen = true;
            println!("frame {n}: the watchdog ran out; the board resets as the next frame starts");
        }
        let d = compare(&*t, &cap, n);
        ay_writes += t.ay_writes().len();
        if a.dump.contains(&n) {
            dump(&*t, &cap, n);
        }
        let wanted_png = a.at.map_or(!d.is_empty() && !png_written, |at| at == n);
        if let (Some(dir), true, Some(shot)) = (&a.png, wanted_png, &cap.rows[n].shot) {
            let (sw, sh, _) = t.spec().screen;
            let size = (sw as usize, sh as usize);
            let theirs = read_png(&cap.dir.join(shot), size)?;
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let path = dir.join(format!("frame-{n:06}-ours-mame-diff.png"));
            let differ = write_side_by_side(&path, &t.picture(), &theirs, size)?;
            println!(
                "frame {n}: wrote {} ({differ} pixels differ)",
                path.display()
            );
            png_written = true;
        }
        if !d.is_empty() {
            ram_frames += usize::from(!d.ram.is_empty());
            port_frames += usize::from(d.ports.is_some());
            pic_frames += usize::from(d.picture.is_some());
            ay_frames += usize::from(d.ay.is_some());
            if first.is_none() {
                println!(
                    "first difference at frame {n} (time {}):\n{}",
                    cap.rows[n].time,
                    d.describe(24)
                );
                println!(
                    "  pcs at the frame end: ours main {:04x} ssio {:04x}, MAME's main {:04x} ssio {:04x}",
                    t.cpu_pc(0),
                    t.cpu_pc(1),
                    cap.rows[n].main_pc,
                    cap.rows[n].ssio_pc
                );
                first = Some((n, d));
                if !a.all && (a.png.is_none() || png_written) {
                    break;
                }
            }
        }
    }
    match first {
        None => {
            if cap.ay.is_some() {
                println!(
                    "all {frames} frames match MAME: RAM, input ports, picture hash and AY writes ({ay_writes} writes)"
                );
            } else {
                println!(
                    "all {frames} frames match MAME: RAM, input ports and picture hash (the capture has no AY writes)"
                );
            }
            Ok(true)
        }
        Some((n, _)) => {
            if a.all {
                println!(
                    "{frames} frames from frame 0; first difference at frame {n}; frames differing: \
                     RAM {ram_frames}, ports {port_frames}, picture {pic_frames}, AY writes {ay_frames}"
                );
            }
            Ok(false)
        }
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("compare: {e}");
            ExitCode::from(2)
        }
    }
}
