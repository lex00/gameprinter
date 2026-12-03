//! `gp template served`: a package's open version, and any folder to be
//! served, hold none of the original's game data. Every file is compared
//! with each ROM the package names: as a whole with its lifted files, line
//! by line with their data lines, and for runs of the ROM's bytes, raw or
//! written as numbers. Nothing of a ROM or a lifted file is printed.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use gp_assets::AssetMap;
use gp_assets::authored::Authored;
use gp_evidence::Paths;
use gp_evidence::source::looks_like_nes;
use serde_json::{Value, json};

use crate::Outcome;
use crate::package::Package;
use crate::template::{is_data_line, sha256_hex};

/// The shortest run of a ROM's bytes that counts: shorter runs turn up by
/// chance in text; 32 bytes of the same sequence don't.
const MATCH_BYTES: usize = 32;

/// A window must hold at least this many distinct byte values to count, so
/// fill never matches.
const MIN_DISTINCT: usize = 4;

/// The length of the windows that seed a match.
const SEED_BYTES: usize = 8;

/// Between two matched bytes, a file may hold up to this many others (a
/// line's offset column, a directive, a label) and the run goes on, as long
/// as the next `SYNC_BYTES` match again.
const MAX_SKIP: usize = 8;
const SYNC_BYTES: usize = 4;

/// Seeds kept per window, for windows a ROM holds more than once.
const SEEDS_PER_WINDOW: usize = 8;

/// A run of bytes shared with a ROM.
#[derive(Debug, PartialEq, Eq)]
struct Shared {
    /// How the bytes were read from the file: raw, numbers or hex.
    how: &'static str,
    /// Where the run starts in the file.
    at: usize,
    /// Where it starts in the ROM data, after the header.
    rom_offset: usize,
    len: usize,
}

/// A ROM's windows of `SEED_BYTES`, each with the offsets it's at, without
/// windows of fill and steady counts, of bytes or of 16-bit words.
fn rom_windows(rom: &[u8]) -> HashMap<&[u8], Vec<usize>> {
    let mut map: HashMap<&[u8], Vec<usize>> = HashMap::new();
    if rom.len() < SEED_BYTES {
        return map;
    }
    for i in 0..=rom.len() - SEED_BYTES {
        let w = &rom[i..i + SEED_BYTES];
        if distinct(w) >= MIN_DISTINCT && !counts(w) && !counts_by_two(w) {
            let v = map.entry(w).or_default();
            if v.len() < SEEDS_PER_WINDOW {
                v.push(i);
            }
        }
    }
    map
}

/// Where `data` holds a run of `rom`'s bytes, as (ROM offset, length).
pub fn runs_of_rom(data: &[u8], rom: &[u8]) -> Vec<(usize, usize)> {
    RomRuns::new(rom).runs(data)
}

/// A ROM made ready once to find its runs in many files: what
/// [`runs_of_rom`] makes again for every file. `gp package scan` compares
/// every file that isn't text with every ROM, and for a game with large
/// theme pictures that was 153 of a scan's 159 s (GitHub issue 103, its
/// point 3; 956 pictures of 520 MB in all against 5 romsets, measured on
/// 2026-12-03): the ROM's windows were put in a map again for each of the
/// 4780 pairs, and every byte of every file was then looked up in it.
pub(crate) struct RomRuns<'a> {
    rom: &'a [u8],
    windows: HashMap<&'a [u8], Vec<usize>>,
    /// One bit for each of [`MAYBE_BITS`] values of a window's hash, set
    /// when a window of `windows` has that hash. A window of a file whose
    /// bit is not set is in no ROM window, so the map is not asked; one
    /// whose bit is set is looked up as before. So the finds are the same.
    maybe: Vec<u64>,
}

/// The bits of [`RomRuns`]'s table: 2 MB a ROM.
const MAYBE_BITS: u32 = 24;

/// A window of [`SEED_BYTES`] bytes as one number, its first byte lowest.
fn window_key(w: &[u8]) -> u64 {
    let mut k = 0u64;
    for (n, &b) in w.iter().take(8).enumerate() {
        k |= u64::from(b) << (8 * n);
    }
    k
}

/// Where a window's bit is in the table.
fn maybe_bit(key: u64) -> usize {
    (key.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> (64 - MAYBE_BITS)) as usize
}

// The window's number holds the whole window.
const _: () = assert!(SEED_BYTES == 8);

impl<'a> RomRuns<'a> {
    pub(crate) fn new(rom: &'a [u8]) -> Self {
        let windows = rom_windows(rom);
        let mut maybe = vec![0u64; 1 << (MAYBE_BITS - 6)];
        for w in windows.keys() {
            let bit = maybe_bit(window_key(w));
            maybe[bit >> 6] |= 1 << (bit & 63);
        }
        Self {
            rom,
            windows,
            maybe,
        }
    }

    /// Where `data` holds a run of the ROM's bytes, as (ROM offset,
    /// length): [`shared_runs`] over the raw bytes, find for find.
    pub(crate) fn runs(&self, data: &[u8]) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        if data.len() < SEED_BYTES {
            return out;
        }
        let last = data.len() - SEED_BYTES;
        let mut i = 0;
        // The window at `i`, kept as bytes come and go.
        let mut key = window_key(&data[..SEED_BYTES]);
        loop {
            let bit = maybe_bit(key);
            if self.maybe[bit >> 6] & (1 << (bit & 63)) != 0 {
                let best = self
                    .windows
                    .get(&data[i..i + SEED_BYTES])
                    .into_iter()
                    .flatten()
                    .map(|&r| (follow(data, i, self.rom, r), r))
                    .max_by_key(|((n, _), _)| *n);
                if let Some(((n, end), r)) = best
                    && n >= MATCH_BYTES
                {
                    out.push((r, n));
                    i = end;
                    if i > last {
                        break;
                    }
                    key = window_key(&data[i..i + SEED_BYTES]);
                    continue;
                }
            }
            if i == last {
                break;
            }
            key = (key >> 8) | (u64::from(data[i + SEED_BYTES]) << 56);
            i += 1;
        }
        out
    }
}

/// Whether every byte of `w` is the one before it plus the same step.
fn counts(w: &[u8]) -> bool {
    let step = w[1].wrapping_sub(w[0]);
    w.windows(2).all(|p| p[1].wrapping_sub(p[0]) == step)
}

/// Whether the even bytes of `w` and its odd bytes each count steadily: a
/// list of 16-bit numbers going up by the same step, such as a compiled
/// module's run of indices, which any ROM with a table of the same kind
/// shares by chance.
fn counts_by_two(w: &[u8]) -> bool {
    let even: Vec<u8> = w.iter().step_by(2).copied().collect();
    let odd: Vec<u8> = w.iter().skip(1).step_by(2).copied().collect();
    even.len() >= 2 && odd.len() >= 2 && counts(&even) && counts(&odd)
}

fn distinct(w: &[u8]) -> usize {
    let mut seen = [false; 256];
    let mut n = 0;
    for &b in w {
        if !seen[b as usize] {
            seen[b as usize] = true;
            n += 1;
        }
    }
    n
}

/// How far `seq` from `i` follows `rom` from `r`, letting the file skip up
/// to `MAX_SKIP` bytes between matched ones. Returns the ROM bytes matched
/// and where the match ends in `seq`.
fn follow(seq: &[u8], i: usize, rom: &[u8], r: usize) -> (usize, usize) {
    let (mut si, mut ri) = (i, r);
    loop {
        if si < seq.len() && ri < rom.len() && seq[si] == rom[ri] {
            si += 1;
            ri += 1;
            continue;
        }
        let resync = (1..=MAX_SKIP).find(|k| {
            let a = si + k;
            a + SYNC_BYTES <= seq.len()
                && ri + SYNC_BYTES <= rom.len()
                && seq[a..a + SYNC_BYTES] == rom[ri..ri + SYNC_BYTES]
        });
        match resync {
            Some(k) => si += k,
            None => return (ri - r, si),
        }
    }
}

/// Runs of `MATCH_BYTES` or more of the ROM's bytes, in order, in `seq`.
/// `pos` maps an index into `seq` to an offset in the file.
fn shared_runs(
    seq: &[u8],
    pos: &[usize],
    rom: &[u8],
    windows: &HashMap<&[u8], Vec<usize>>,
    how: &'static str,
    out: &mut Vec<Shared>,
) {
    let mut i = 0;
    while i + SEED_BYTES <= seq.len() {
        let best = windows
            .get(&seq[i..i + SEED_BYTES])
            .into_iter()
            .flatten()
            .map(|&r| (follow(seq, i, rom, r), r))
            .max_by_key(|((n, _), _)| *n);
        match best {
            Some(((n, end), r)) if n >= MATCH_BYTES => {
                out.push(Shared {
                    how,
                    at: pos[i],
                    rom_offset: r,
                    len: n,
                });
                i = end;
            }
            _ => i += 1,
        }
    }
}

fn hex_pair(a: u8, b: u8) -> u8 {
    let d = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
    d(a) << 4 | d(b)
}

/// A byte-sized integer literal: decimal, 0x or $ hex, or 0b binary.
fn parse_byte(w: &str) -> Option<u8> {
    let v = if let Some(h) = w.strip_prefix("0x").or_else(|| w.strip_prefix('$')) {
        u32::from_str_radix(&h.replace('_', ""), 16).ok()?
    } else if let Some(bits) = w.strip_prefix("0b") {
        u32::from_str_radix(&bits.replace('_', ""), 2).ok()?
    } else if w.bytes().all(|c| c.is_ascii_digit()) {
        w.parse::<u32>().ok()?
    } else {
        return None;
    };
    u8::try_from(v).ok()
}

/// Two byte streams read from a text with everything between byte tokens
/// ignored, so a table split over lines, quoted, or written with directives
/// between its rows still reads as one run. `numbers` reads a word as a
/// byte-sized literal where it can and otherwise as hex digit pairs; `hex`
/// reads every word of hex digits as pairs, as in a hex dump. Each byte comes
/// with its offset in the file.
fn loose_streams(text: &str) -> [(&'static str, Vec<u8>, Vec<usize>); 2] {
    let b = text.as_bytes();
    let mut nums = (Vec::new(), Vec::new());
    let mut hex = (Vec::new(), Vec::new());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if !(c.is_ascii_alphanumeric() || c == b'$' || c == b'_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'$' || b[i] == b'_') {
            i += 1;
        }
        let word = &text[start..i];
        let bare = word
            .strip_suffix("_u8")
            .or_else(|| word.strip_suffix("u8"))
            .or_else(|| word.strip_suffix("_i8"))
            .or_else(|| word.strip_suffix("i8"))
            .unwrap_or(word);
        let digits_at = if bare.starts_with("0x") || bare.starts_with("0X") {
            2
        } else {
            usize::from(bare.starts_with('$'))
        };
        let digits = &bare[digits_at..];
        let pairs = !digits.is_empty()
            && digits.len().is_multiple_of(2)
            && digits.bytes().all(|d| d.is_ascii_hexdigit());
        let push_pairs = |out: &mut (Vec<u8>, Vec<usize>)| {
            let d = digits.as_bytes();
            for k in (0..d.len()).step_by(2) {
                out.0.push(hex_pair(d[k], d[k + 1]));
                out.1.push(start + digits_at + k);
            }
        };
        if pairs {
            push_pairs(&mut hex);
        }
        match parse_byte(bare) {
            Some(v) => {
                nums.0.push(v);
                nums.1.push(start);
            }
            None if pairs => push_pairs(&mut nums),
            None => {}
        }
    }
    [("numbers", nums.0, nums.1), ("hex", hex.0, hex.1)]
}

/// Runs shared with the ROM in a text's loose streams, each reported once.
fn shared_in_text(text: &str, rom: &[u8], windows: &HashMap<&[u8], Vec<usize>>) -> Vec<Shared> {
    let mut out: Vec<Shared> = Vec::new();
    for (how, seq, pos) in loose_streams(text) {
        let mut found = Vec::new();
        shared_runs(&seq, &pos, rom, windows, how, &mut found);
        for f in found {
            if !out
                .iter()
                .any(|o| o.rom_offset == f.rom_offset && o.len == f.len)
            {
                out.push(f);
            }
        }
    }
    out
}

/// Every file of a folder, by its path relative to the folder's parent, with
/// symlinks and anything under a `sealed` folder left out.
fn folder_files(dir: &Path) -> Result<Vec<(String, Vec<u8>)>> {
    let base = dir.parent().unwrap_or(dir);
    let mut out = Vec::new();
    let mut stack = vec![dir.to_owned()];
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).with_context(|| format!("reading {}", d.display()))? {
            let e = e?;
            let path = e.path();
            let ft = e.file_type()?;
            if ft.is_dir() {
                if !e.file_name().eq_ignore_ascii_case("sealed") {
                    stack.push(path);
                }
            } else if ft.is_file() {
                let rel = path
                    .strip_prefix(base)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let bytes =
                    fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
                out.push((rel, bytes));
            }
        }
    }
    out.sort();
    Ok(out)
}

/// The open version's built files, by `built NAME`.
fn built_open(pkg: &Package) -> Result<Vec<(String, Vec<u8>)>> {
    let Some(open) = &pkg.open else {
        return Ok(Vec::new());
    };
    let built = Authored::load(&open.dir)
        .map_err(|e| anyhow::anyhow!("{}: {e}", open.dir.display()))?
        .build()
        .map_err(|e| anyhow::anyhow!("{}: {e}", open.dir.display()))?;
    let map = AssetMap::parse(&built.map_text).context("the built asset map")?;
    let (files, _) = gp_assets::lift(&built.image, &map, &built.map_text)?;
    Ok(files
        .into_iter()
        .map(|f| (format!("built {}", f.name), f.bytes))
        .collect())
}

fn problem(file: &str, message: impl Into<String>) -> Value {
    json!({ "file": file, "message": message.into() })
}

/// One ROM's lifted files and what a copy of them is found by.
struct Original {
    id: String,
    lifted: usize,
    made: BTreeMap<String, String>,
    lines: HashMap<String, String>,
}

impl Original {
    fn check(
        &self,
        rel: &str,
        bytes: &[u8],
        data: &[u8],
        windows: &HashMap<&[u8], Vec<usize>>,
        problems: &mut Vec<Value>,
    ) {
        if bytes.len() >= 4 && looks_like_nes(&bytes[..4]) {
            problems.push(problem(rel, "starts with an iNES header: a game image"));
        }
        if let Some(what) = self.made.get(&sha256_hex(bytes)) {
            problems.push(problem(rel, format!("identical to {what} of {}", self.id)));
        }
        let mut shared = Vec::new();
        let pos: Vec<usize> = (0..bytes.len()).collect();
        shared_runs(bytes, &pos, data, windows, "raw", &mut shared);
        if let Ok(t) = std::str::from_utf8(bytes) {
            shared.extend(shared_in_text(t, data, windows));
            let mut held: BTreeSet<&str> = BTreeSet::new();
            let mut count = 0usize;
            for line in t.lines().map(str::trim) {
                if let Some(n) = self.lines.get(line) {
                    held.insert(n);
                    count += 1;
                }
            }
            if !held.is_empty() {
                problems.push(problem(
                    rel,
                    format!(
                        "holds {count} lines of {}'s lifted files {}",
                        self.id,
                        held.into_iter().collect::<Vec<_>>().join(", ")
                    ),
                ));
            }
        }
        for s in shared {
            problems.push(problem(
                rel,
                format!(
                    "{} bytes of {} from offset {:#x} are here in order ({}), from byte {}",
                    s.len, self.id, s.rom_offset, s.how, s.at
                ),
            ));
        }
    }
}

/// What a package that plays from its own pictures holds of its own: the
/// ROM images its template builds from source (`[source] how = "build"`,
/// their headerless SHA-256s in `accepts`), which aren't anyone else's
/// game, and the model's source id, whose lifted folder under
/// `$GP_HOME/work/assets/` is that build's. Empty for any other template.
pub(crate) fn own_builds(dir: &Path) -> (Vec<String>, Option<String>) {
    let read = |f: &str| {
        fs::read_to_string(dir.join(f))
            .ok()
            .and_then(|t| t.parse::<toml::Table>().ok())
    };
    let Some(t) = read("template.toml") else {
        return (Vec::new(), None);
    };
    let src = t.get("source");
    let how = src.and_then(|s| s.get("how")).and_then(toml::Value::as_str);
    if !matches!(how, Some("build" | "authored")) {
        return (Vec::new(), None);
    }
    let accepts = src
        .and_then(|s| s.get("accepts"))
        .and_then(toml::Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let source = read(gp_model::MODEL_FILE)
        .and_then(|m| m.get("model")?.get("source")?.as_str().map(str::to_owned))
        .or_else(|| src.and_then(|s| s.get("id")?.as_str().map(str::to_owned)));
    (
        if how == Some("build") {
            accepts
        } else {
            Vec::new()
        },
        source,
    )
}

/// Whether a package claims to play from its own pictures: its template
/// builds its assets (`how = "build"` or `"authored"`) and it names no
/// ROM, or a page facts file among `files` (`page.json`) says its ROM kind
/// is `none`.
pub(crate) fn claims_own_pictures(dir: &Path, pkg: &Package, files: &[(String, Vec<u8>)]) -> bool {
    let facts = files.iter().any(|(rel, b)| {
        rel.rsplit('/').next() == Some("page.json")
            && serde_json::from_slice::<Value>(b).is_ok_and(|v| v["rom"]["kind"] == "none")
    });
    facts || (pkg.entries.is_empty() && own_builds(dir).1.is_some())
}

/// A package that plays from its own pictures names no ROM, so nothing
/// above compares it with one. It is compared instead with every ROM in
/// `roms` (the person's ROM folder) but its own builds (`own`), for an iNES
/// header and for runs of a ROM's bytes, raw or written as numbers, and
/// with every file lifted into `home`'s work/assets/ but its own source's
/// folder (`own_source`), whole. Returns the problems and the ROMs and
/// lifted folders it was compared with, by name.
pub(crate) fn own_pictures(
    files: &[(String, Vec<u8>)],
    (own, own_source): (&[String], Option<&str>),
    roms: &Path,
    home: &Path,
) -> Result<(Vec<Value>, Vec<String>)> {
    let mut problems = Vec::new();
    let mut compared = Vec::new();
    for (rel, bytes) in files {
        if bytes.len() >= 4 && looks_like_nes(&bytes[..4]) {
            problems.push(problem(rel, "starts with an iNES header: a game image"));
        }
    }
    let mut paths = Vec::new();
    if roms.is_dir() {
        crate::files::walk_unsealed(roms, &mut paths)?;
    }
    paths.sort();
    let mut seen = BTreeSet::new();
    for path in paths {
        if !crate::roms::is_rom_file(&path) {
            continue;
        }
        let Ok(rom) = crate::roms::Rom::read(&path) else {
            continue;
        };
        if own.contains(&rom.sha256) || !seen.insert(rom.sha256.clone()) {
            continue;
        }
        let name = path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let id = rom.label(&name);
        let data = rom.data();
        let windows = rom_windows(data);
        for (rel, bytes) in files {
            let mut shared = Vec::new();
            let pos: Vec<usize> = (0..bytes.len()).collect();
            shared_runs(bytes, &pos, data, &windows, "raw", &mut shared);
            if let Ok(t) = std::str::from_utf8(bytes) {
                shared.extend(shared_in_text(t, data, &windows));
            }
            for sh in shared {
                problems.push(problem(
                    rel,
                    format!(
                        "{} bytes of {id} from offset {:#x} are here in order ({}), from byte {}",
                        sh.len, sh.rom_offset, sh.how, sh.at
                    ),
                ));
            }
        }
        compared.push(id);
    }
    // Whole files lifted from a ROM on this machine (its pictures among
    // them), by hash: a picture lifted from another game holds no run of
    // its ROM's bytes (it is compressed), but it is the same file.
    let lifted = home.join("work").join("assets");
    let mut made: HashMap<String, String> = HashMap::new();
    for e in fs::read_dir(&lifted).into_iter().flatten().flatten() {
        let src = e.file_name().to_string_lossy().into_owned();
        if Some(src.as_str()) == own_source
            || src.split('@').next() == own_source
            || !e.path().is_dir()
        {
            continue;
        }
        let mut found = Vec::new();
        crate::files::walk_unsealed(&e.path(), &mut found)?;
        for f in found {
            if f.file_name().is_some_and(|n| n == gp_assets::MAP_FILE) {
                continue;
            }
            if let Ok(b) = fs::read(&f) {
                let rel = f.strip_prefix(e.path()).unwrap_or(&f).display().to_string();
                made.entry(sha256_hex(&b))
                    .or_insert(format!("the lifted file {rel} of {src}"));
            }
        }
        compared.push(format!("the files lifted into work/assets/{src}"));
    }
    for (rel, bytes) in files {
        if let Some(what) = made.get(&sha256_hex(bytes)) {
            problems.push(problem(rel, format!("identical to {what}")));
        }
    }
    Ok((problems, compared))
}

pub fn served(
    dir: &Path,
    folders: &[PathBuf],
    given: &[PathBuf],
    paths: &Paths,
) -> Result<Outcome> {
    let pkg = Package::load(dir)?;
    let mut files = built_open(&pkg)?;
    for f in folders {
        files.extend(folder_files(f)?);
    }
    if files.is_empty() {
        bail!(
            "{} has no open version and no --folder was given, so there is nothing to check",
            dir.display()
        );
    }
    let bytes_total: u64 = files.iter().map(|(_, b)| b.len() as u64).sum();
    let found = crate::roms::find(&pkg.rom_hashes(), given, &paths.roms)?;

    let mut problems = Vec::new();
    let mut text = String::new();
    let mut missing = Vec::new();
    for e in &pkg.entries {
        let Some(rom) = found.get(&e.sha256) else {
            missing.push(e.id.clone());
            continue;
        };
        let map_text = fs::read_to_string(pkg.dir.join(&e.asset_map))
            .with_context(|| format!("{}: reading its asset map", e.id))?;
        // An NES image's map or an arcade romset's, lifted as gp assets
        // lift lifts it.
        let (lifted, _) = crate::assets::lift_files(&rom.bytes, &map_text)
            .with_context(|| format!("{}: lifting with its asset map", e.id))?;
        let mut original = Original {
            id: e.id.clone(),
            lifted: lifted.len(),
            made: BTreeMap::new(),
            lines: HashMap::new(),
        };
        for f in &lifted {
            // The map's copy is the recipe, which a page may carry.
            if f.name == gp_assets::MAP_FILE {
                continue;
            }
            original
                .made
                .insert(sha256_hex(&f.bytes), format!("the lifted file {}", f.name));
            if let Ok(t) = std::str::from_utf8(&f.bytes) {
                for line in t.lines().map(str::trim).filter(|l| is_data_line(l)) {
                    original
                        .lines
                        .entry(line.to_owned())
                        .or_insert_with(|| f.name.clone());
                }
            }
        }
        let data = rom.data();
        let windows = rom_windows(data);
        for (rel, bytes) in &files {
            original.check(rel, bytes, data, &windows, &mut problems);
        }
        let _ = writeln!(
            text,
            "{}: {} files, {bytes_total} bytes, against {} ({} lifted files)",
            e.id,
            files.len(),
            rom.label(&e.id),
            original.lifted
        );
    }
    if !missing.is_empty() {
        let _ = writeln!(
            text,
            "NOT COMPARED with {}: no ROM with its hash under $GP_ROM_DIR, so nothing here says these files are free of its data",
            missing.join(", ")
        );
    }
    // A game that plays from its own pictures names no ROM to compare
    // with, so it is compared with every ROM here instead.
    let own = pkg.entries.is_empty() && claims_own_pictures(dir, &pkg, &files);
    if own {
        let (builds, source) = own_builds(dir);
        let (found, compared) = own_pictures(
            &files,
            (&builds, source.as_deref()),
            &paths.roms,
            &paths.home,
        )?;
        problems.extend(found);
        let _ = writeln!(
            text,
            "plays from its own pictures: {} files, {bytes_total} bytes, against every ROM in $GP_ROM_DIR but its own build{} and every lifted folder but its own: {}",
            files.len(),
            if builds.is_empty() { "s (none)" } else { "" },
            if compared.is_empty() {
                "nothing here to compare with".to_owned()
            } else {
                compared.join(", ")
            }
        );
    }
    let mut out = String::new();
    for p in &problems {
        let _ = writeln!(
            out,
            "{}: {}",
            p["file"].as_str().unwrap_or(""),
            p["message"].as_str().unwrap_or("")
        );
    }
    out.push_str(&text);
    let verdict = if !problems.is_empty() {
        "holds game data"
    } else if !missing.is_empty() {
        "not checked against every ROM"
    } else {
        "holds no game data"
    };
    let _ = write!(out, "{}: {verdict}", dir.display());
    let exit = if !problems.is_empty() {
        1
    } else {
        u8::from(!missing.is_empty()) * 2
    };
    Ok(Outcome {
        json: json!({
            "ok": exit == 0,
            "files": files.len(),
            "problems": problems,
            "not_compared": missing,
        }),
        text: out,
        exit,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Made-up ROM data with no repeated windows.
    fn rom() -> Vec<u8> {
        let mut x: u32 = 0x1234_5678;
        (0..8192)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x >> 24) as u8
            })
            .collect()
    }

    #[test]
    fn a_run_of_rom_bytes_is_found_raw_and_as_numbers() {
        let data = rom();
        let windows = rom_windows(&data);
        let mut shared = Vec::new();
        let run: Vec<u8> = data[100..140].to_vec();
        let pos: Vec<usize> = (0..run.len()).collect();
        shared_runs(&run, &pos, &data, &windows, "raw", &mut shared);
        assert_eq!(shared.len(), 1);
        assert_eq!(shared[0].rom_offset, 100);
        let text: Vec<String> = run.iter().map(|b| format!("0x{b:02X}")).collect();
        let found = shared_in_text(&text.join(", "), &data, &windows);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].rom_offset, 100);
    }

    /// [`RomRuns`] finds what [`shared_runs`] over the raw bytes finds, in
    /// the same order: in files of noise, files that hold runs of the ROM
    /// (whole, cut short of a match, one after another, at the very end,
    /// with bytes between that a run steps over, and of a stretch the ROM
    /// holds twice), a file shorter than a window and the ROM itself; and
    /// the same from one made once as from one made for each file.
    #[test]
    fn a_rom_made_ready_once_finds_the_runs_the_plain_search_finds() {
        let mut data = rom();
        // A stretch the ROM holds twice.
        let twice: Vec<u8> = data[300..364].to_vec();
        data[5000..5064].copy_from_slice(&twice);
        let windows = rom_windows(&data);
        let ready = RomRuns::new(&data);
        let plain = |file: &[u8]| -> Vec<(usize, usize)> {
            let pos: Vec<usize> = (0..file.len()).collect();
            let mut shared = Vec::new();
            shared_runs(file, &pos, &data, &windows, "raw", &mut shared);
            shared.into_iter().map(|s| (s.rom_offset, s.len)).collect()
        };
        let mut x: u32 = 0x9e37_79b9;
        let mut noise = |n: usize| -> Vec<u8> {
            (0..n)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    (x >> 16) as u8
                })
                .collect()
        };
        let mut files: Vec<Vec<u8>> = vec![
            Vec::new(),
            data[..7].to_vec(),
            data[..8].to_vec(),
            data.clone(),
            noise(4096),
        ];
        // A run in noise, at each of several lengths around the least that
        // counts, at the start, in the middle and at the very end.
        for len in [8, 31, 32, 33, 40, 200] {
            let run = data[1000..1000 + len].to_vec();
            files.push([noise(64), run.clone(), noise(64)].concat());
            files.push([run.clone(), noise(50)].concat());
            files.push([noise(50), run].concat());
        }
        // Two runs with nothing between, and with a few bytes between.
        files.push([&data[2000..2040], &data[100..160]].concat());
        files.push([&data[2000..2040], &noise(3)[..], &data[2040..2100]].concat());
        files.push([&data[2000..2040], &noise(9)[..], &data[2040..2100]].concat());
        // The stretch held twice, and a file that is the ROM with a byte
        // changed here and there.
        files.push([noise(10), twice.clone(), noise(10)].concat());
        let mut near = data.clone();
        for at in (0..near.len()).step_by(97) {
            near[at] ^= 0x55;
        }
        files.push(near);
        let mut any = 0;
        for f in &files {
            let found = ready.runs(f);
            assert_eq!(found, plain(f), "a file of {} bytes", f.len());
            assert_eq!(found, runs_of_rom(f, &data));
            any += found.len();
        }
        assert!(any > 20, "the files hold runs: {any}");
        assert!(ready.runs(&noise(4096)).is_empty());
        // A window whose bit is set and that is no window of the ROM is
        // looked up and not found: every bit set changes nothing.
        let all = RomRuns {
            rom: &data,
            windows: rom_windows(&data),
            maybe: vec![u64::MAX; 1 << (MAYBE_BITS - 6)],
        };
        for f in &files {
            assert_eq!(all.runs(f), ready.runs(f));
        }
    }

    #[test]
    fn a_run_of_counting_words_counts_for_nothing() {
        // A ROM with 16-bit numbers counting up by one, and a file with the
        // same count (a compiled module's indices, two bytes each).
        let mut data = rom();
        let words: Vec<u8> = (0x02ac_u16..0x02c0).flat_map(|n| n.to_le_bytes()).collect();
        data[200..200 + words.len()].copy_from_slice(&words);
        let windows = rom_windows(&data);
        let pos: Vec<usize> = (0..words.len()).collect();
        let mut shared = Vec::new();
        shared_runs(&words, &pos, &data, &windows, "raw", &mut shared);
        assert!(shared.is_empty(), "{shared:?}");
    }

    #[test]
    fn a_short_run_counts_for_nothing() {
        let data = rom();
        let windows = rom_windows(&data);
        let text: Vec<String> = data[100..131]
            .iter()
            .map(|b| format!("0x{b:02X}"))
            .collect();
        assert!(shared_in_text(&text.join(", "), &data, &windows).is_empty());
    }
}
