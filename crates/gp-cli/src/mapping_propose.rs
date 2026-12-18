//! `gp progress --propose-mapping FILE` (row mapping-proposal-from-a-playthrough;
//! issue 67, gap 1 of issue 65): the state mapping's rows for every
//! game-state RAM byte progress stage 2 counts that the mapping doesn't
//! name, proposed from the byte's values over a playthrough on the original
//! (docs/progress.md, "Proposing the rest of the mapping").
//!
//! Which bytes, how they group into numbers and what kind of number each
//! is are gp's, so the measure every score compares through isn't an
//! agent's to choose; the agent names each one (its model path). The rules,
//! in this order:
//!
//! | Rule | When |
//! |---|---|
//! | A number of several bytes | Each byte's change of its next more significant one happens on a frame it wraps (0xFx to 0x0x or back; 0x9x to 0x0x for decimal digits; or from the top eighth of the byte's own range to its bottom eighth or back, as a clock's seconds carry at 0x59), and it wraps at least once |
//! | `flag` | One byte holding 0 and one other value |
//! | `names` | One byte holding at most 8 values, each held 16 frames or more on average |
//! | `bcd` | Every value two decimal digits (both nibbles 9 or less), at least 10 values for one byte |
//! | `number` | The rest; `signed` when one byte crosses zero in steps of 32 or less and never holds 0x60 to 0xA0 |
//!
//! A byte that held one value over the whole playthrough (written and put
//! back inside a frame) gets no row: [`kept`] leaves it out and says how
//! many. The same histories give the same file.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{Context as _, Result, bail};

/// A byte's values over the frames in play, by its index in the 2 KB the
/// measure counts.
pub(crate) type Histories = BTreeMap<u16, Vec<u8>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Flag,
    Names,
    Bcd,
    Number,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Flag => "flag",
            Self::Names => "names",
            Self::Bcd => "bcd",
            Self::Number => "number",
        }
    }
}

/// One proposed field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Proposal {
    /// The bytes, least significant first.
    pub bytes: Vec<u16>,
    pub kind: Kind,
    pub signed: bool,
    /// How many values the number held.
    pub seen: usize,
    /// How many frames it changed on.
    pub changes: usize,
    /// The first frame in play it changed on.
    pub first: Option<usize>,
    /// Its values, when it held 8 or fewer.
    pub values: Vec<u64>,
}

fn bcd_byte(v: u8) -> bool {
    v >> 4 <= 9 && v & 0xF <= 9
}

/// The frames `lo` wraps on: from 0xFx to 0x0x or back, or for decimal
/// digits from 0x9x to 0x0x or back; or from the top eighth of the values
/// it holds to the bottom eighth or back, for a byte that carries before
/// it fills (a clock's seconds, 0x59 to 0x00).
fn wraps(lo: &[u8], decimal: bool) -> BTreeSet<usize> {
    let top = if decimal { 0x90 } else { 0xF0 };
    let bottom = if decimal { 0x09 } else { 0x0F };
    let (min, max) = (
        lo.iter().copied().min().unwrap_or(0),
        lo.iter().copied().max().unwrap_or(0),
    );
    let span = max - min;
    let near = span / 8;
    (1..lo.len())
        .filter(|&t| {
            let (a, b) = (lo[t - 1], lo[t]);
            let own = span >= 8
                && ((a >= max - near && b <= min + near) || (a <= min + near && b >= max - near));
            (a >= top && b <= bottom) || (a <= bottom && b >= top) || own
        })
        .collect()
}

fn changes_of(h: &[u8]) -> BTreeSet<usize> {
    (1..h.len()).filter(|&t| h[t] != h[t - 1]).collect()
}

/// Whether `lo` carries into `hi`: `hi` changes only on frames `lo` wraps,
/// and does change.
fn carries(lo: &[u8], hi: &[u8], decimal: bool) -> bool {
    let hc = changes_of(hi);
    let w = wraps(lo, decimal);
    !w.is_empty() && !hc.is_empty() && hc.is_subset(&w)
}

/// The proposals for `h`'s bytes, in address order of their first byte.
pub(crate) fn propose(h: &Histories) -> Vec<Proposal> {
    let all_bcd = |a: u16| h[&a].iter().all(|&v| bcd_byte(v));
    let mut used = BTreeSet::new();
    let mut out = Vec::new();
    for &a in h.keys() {
        if used.contains(&a) {
            continue;
        }
        // The chains up from a: a less significant than a+1 (ascending),
        // or a more significant than a+1 (descending).
        let chain = |up: bool| -> Vec<u16> {
            let mut c = vec![a];
            loop {
                let last = *c.last().expect("a chain has a byte");
                let Some(next) = last.checked_add(1) else {
                    break;
                };
                if used.contains(&next) || !h.contains_key(&next) {
                    break;
                }
                let decimal = all_bcd(last) && all_bcd(next);
                let ok = if up {
                    carries(&h[&last], &h[&next], decimal)
                } else {
                    carries(&h[&next], &h[&last], decimal)
                };
                if !ok {
                    break;
                }
                c.push(next);
            }
            c
        };
        let (asc, desc) = (chain(true), chain(false));
        let bytes: Vec<u16> = if desc.len() > asc.len() {
            desc.into_iter().rev().collect()
        } else {
            asc
        };
        used.extend(bytes.iter().copied());
        out.push(classify(h, bytes));
    }
    out.sort_by_key(|p| p.bytes.iter().min().copied());
    out
}

/// The proposals worth a row: those whose value changed in play. A byte
/// that held one value over the whole playthrough is left out, and the
/// count of them returned.
pub(crate) fn kept(ps: Vec<Proposal>) -> (Vec<Proposal>, usize) {
    let (keep, constant): (Vec<Proposal>, Vec<Proposal>) =
        ps.into_iter().partition(|p| p.changes > 0);
    (keep, constant.len())
}

/// How many of the mapping's fields read from RAM a proposal has the same
/// bytes as (by their index in the 2 KB the measure counts), of how many
/// such fields: the agreement of proposals made against an empty mapping
/// with the hand-written one.
pub(crate) fn agreement(ps: &[Proposal], m: &gp_interp::mapping::Mapping) -> (usize, usize) {
    let proposed: BTreeSet<BTreeSet<u16>> = ps
        .iter()
        .map(|p| p.bytes.iter().copied().collect())
        .collect();
    let fields: Vec<BTreeSet<u16>> = m
        .fields
        .iter()
        .filter(|f| !f.ram.is_empty())
        .map(|f| f.ram.iter().map(|a| a & 0x7FF).collect())
        .collect();
    let same = fields.iter().filter(|f| proposed.contains(*f)).count();
    (same, fields.len())
}

fn classify(h: &Histories, bytes: Vec<u16>) -> Proposal {
    let n = h[&bytes[0]].len();
    let value = |t: usize| -> u64 {
        bytes
            .iter()
            .enumerate()
            .map(|(i, a)| u64::from(h[a][t]) << (8 * i))
            .sum()
    };
    let series: Vec<u64> = (0..n).map(value).collect();
    let seen: BTreeSet<u64> = series.iter().copied().collect();
    let changes: Vec<usize> = (1..n).filter(|&t| series[t] != series[t - 1]).collect();
    let all_bcd = bytes.iter().all(|a| h[a].iter().all(|&v| bcd_byte(v)));
    let one = bytes.len() == 1;
    let kind = if one && seen.len() == 2 && seen.contains(&0) {
        Kind::Flag
    } else if one && seen.len() <= 8 && changes.len() * 16 <= n {
        Kind::Names
    } else if all_bcd && (!one || seen.len() >= 10) {
        Kind::Bcd
    } else {
        Kind::Number
    };
    let signed = kind == Kind::Number && one && {
        let v = &h[&bytes[0]];
        let low = v.iter().any(|&x| x <= 0x20);
        let high = v.iter().any(|&x| x >= 0xE0);
        let middle = v.iter().any(|&x| (0x60..=0xA0).contains(&x));
        let small =
            (1..v.len()).all(|t| (i16::from(v[t] as i8) - i16::from(v[t - 1] as i8)).abs() <= 32);
        low && high && !middle && small
    };
    Proposal {
        values: if seen.len() <= 8 {
            seen.iter().copied().collect()
        } else {
            Vec::new()
        },
        seen: seen.len(),
        changes: changes.len(),
        first: changes.first().copied(),
        bytes,
        kind,
        signed,
    }
}

/// The proposals' file: a `[[proposal]]` each, its `[proposal.field]` a
/// mapping field but for its path. `base` is added to each index (an
/// arcade board's E000); `labels` names a byte by its index.
pub(crate) fn text(
    ps: &[Proposal],
    base: u16,
    labels: &BTreeMap<u16, String>,
    header: &str,
) -> String {
    let addr = |a: u16| format!("0x{:04X}", base + a);
    let list = |v: &[u16]| v.iter().map(|&a| addr(a)).collect::<Vec<_>>().join(", ");
    let mut s = String::new();
    for l in header.lines() {
        let _ = writeln!(s, "# {l}");
    }
    for p in ps {
        s.push('\n');
        s.push_str("[[proposal]]\n");
        let _ = writeln!(s, "ram = [{}]", list(&p.bytes));
        let _ = writeln!(s, "kind = \"{}\"", p.kind.name());
        if p.signed {
            s.push_str("signed = true\n");
        }
        let _ = writeln!(s, "values_seen = {}", p.seen);
        let _ = writeln!(s, "changes = {}", p.changes);
        if let Some(f) = p.first {
            let _ = writeln!(s, "first_change = {f}");
        }
        if !p.values.is_empty() {
            let v: Vec<String> = p.values.iter().map(|x| format!("0x{x:X}")).collect();
            let _ = writeln!(s, "values = [{}]", v.join(", "));
        }
        let named: Vec<&String> = p.bytes.iter().filter_map(|a| labels.get(a)).collect();
        if !named.is_empty() {
            let n: Vec<String> = named.iter().map(|l| format!("{l:?}")).collect();
            let _ = writeln!(s, "labels = [{}]", n.join(", "));
        }
        s.push_str("[proposal.field]\npath = \"\"\n");
        // A field's bcd bytes are most significant first; a number's low
        // byte first.
        let mut ram = p.bytes.clone();
        if p.kind == Kind::Bcd {
            ram.reverse();
        }
        let _ = writeln!(s, "ram = [{}]", list(&ram));
        match p.kind {
            Kind::Flag => s.push_str("flag = true\n"),
            Kind::Bcd => s.push_str("bcd = true\n"),
            Kind::Names | Kind::Number => {}
        }
        if p.signed {
            s.push_str("signed = true\n");
        }
    }
    s
}

/// Refuses `file` when it is the game's state mapping (in the game's
/// folder or the run's model): the proposal never writes the mapping.
fn refuse_the_mapping(file: &Path, game: &Path, mdir: &Path) -> Result<()> {
    for m in [game.join("mapping.toml"), mdir.join("mapping.toml")] {
        if let (Ok(a), Ok(b)) = (std::fs::canonicalize(file), std::fs::canonicalize(&m))
            && a == b
        {
            bail!(
                "{} is the game's state mapping: the proposal goes in a file of its own, and an agent names each row into the mapping",
                file.display()
            );
        }
    }
    Ok(())
}

/// What `write` proposed.
pub(crate) struct Written {
    pub proposals: Vec<Proposal>,
    /// The bytes replayed.
    pub bytes: usize,
    /// Proposals left out: a value held over the whole playthrough.
    pub constant: usize,
}

/// `gp progress --propose-mapping FILE`: replays the measure's playthrough
/// on the original for `bytes` (the game-state bytes stage 2 counts that
/// the mapping doesn't name, or every one for a proposal against an empty
/// mapping) and writes their proposals to `file`.
pub(crate) fn write(
    paths: &gp_evidence::Paths,
    game: &Path,
    mdir: &Path,
    file: &Path,
    playthrough: &str,
    bytes: &BTreeSet<u16>,
    labels: &BTreeMap<u16, String>,
) -> Result<Written> {
    refuse_the_mapping(file, game, mdir)?;
    if playthrough.starts_with("baseline:") {
        bail!(
            "the measure's playthrough is a baseline ({playthrough}): give its file with --playthrough"
        );
    }
    let rom = crate::clip_score::rom_of(paths, game, None)?;
    let mapping = gp_interp::mapping::Mapping::parse(
        &std::fs::read_to_string(mdir.join("mapping.toml"))
            .with_context(|| format!("reading {}/mapping.toml", mdir.display()))?,
    )
    .map_err(anyhow::Error::msg)?;
    let play = crate::progress_measure::play_condition(mdir, &mapping)?;
    let (pid, pname, log) =
        crate::progress_measure::pick_playthrough(paths, game, Some(playthrough))?;
    let inputs = crate::run::frames(&log);
    let addrs: Vec<u16> = bytes.iter().copied().collect();
    let h = crate::progress_measure::histories(&rom, play.as_ref(), &inputs, &addrs)?;
    let frames = h.values().next().map_or(0, Vec::len);
    let (ps, constant) = kept(propose(&h));
    let base = if mapping.platform.as_deref() == Some("arcade") {
        0xE000
    } else {
        0
    };
    let header = format!(
        "Proposed state mapping rows (gp progress --propose-mapping, docs/progress.md,\n\"Proposing the rest of the mapping\"): one for each run of the game-state\nbytes progress stage 2 counts that the mapping doesn't name, by the\nbytes' values over {frames} frames in play of the playthrough {pname} ({pid}).\nWritten by gp, not by hand: give each field its model path and put it in\nmapping.toml. {} proposals for {} bytes; {constant} more held one value\nover the whole playthrough and have none.",
        ps.len(),
        addrs.len()
    );
    if let Some(p) = file.parent() {
        std::fs::create_dir_all(p)?;
    }
    std::fs::write(file, text(&ps, base, labels, &header))
        .with_context(|| format!("writing {}", file.display()))?;
    Ok(Written {
        proposals: ps,
        bytes: addrs.len(),
        constant,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hist(rows: &[(u16, Vec<u8>)]) -> Histories {
        rows.iter().cloned().collect()
    }

    fn kinds(ps: &[Proposal]) -> Vec<(Vec<u16>, Kind, bool)> {
        ps.iter()
            .map(|p| (p.bytes.clone(), p.kind, p.signed))
            .collect()
    }

    #[test]
    fn each_byte_s_kind_comes_from_its_values() {
        let n = 200;
        // A flag set on frame 50; a mode byte held long; a timer counting
        // down by one; a signed speed around zero.
        let flag: Vec<u8> = (0..n).map(|t| if t >= 50 { 0x80 } else { 0 }).collect();
        let mode: Vec<u8> = (0..n).map(|t| [1, 2, 4][(t / 70) % 3]).collect();
        let timer: Vec<u8> = (0..n).map(|t| (230 - t) as u8).collect();
        let speed: Vec<u8> = (0..n).map(|t| ((t % 9) as i8 - 4) as u8).collect();
        let h = hist(&[(0x10, flag), (0x20, mode), (0x30, timer), (0x40, speed)]);
        let ps = propose(&h);
        assert_eq!(
            kinds(&ps),
            [
                (vec![0x10], Kind::Flag, false),
                (vec![0x20], Kind::Names, false),
                (vec![0x30], Kind::Number, false),
                (vec![0x40], Kind::Number, true),
            ]
        );
        assert_eq!(ps[0].first, Some(50));
        assert_eq!(ps[0].values, [0, 0x80]);
        assert_eq!(ps[1].values, [1, 2, 4]);
        assert_eq!(ps[2].seen, n);
        let t = text(&ps, 0, &BTreeMap::new(), "made up");
        assert!(
            t.contains("ram = [0x0010]\nflag = true\n"),
            "the flag's field is a flag: {t}"
        );
        assert!(
            t.contains("ram = [0x0040]\nsigned = true\n"),
            "the speed's field is signed: {t}"
        );
    }

    #[test]
    fn bytes_that_carry_into_the_next_are_one_number() {
        // A 16-bit count at $50 (low) and $51, stepping 3 a frame.
        let n = 300usize;
        let count: Vec<u16> = (0..n).map(|t| (t * 3) as u16).collect();
        let lo: Vec<u8> = count.iter().map(|v| (v & 0xFF) as u8).collect();
        let hi: Vec<u8> = count.iter().map(|v| (v >> 8) as u8).collect();
        // A decimal score at $60 (hundreds and thousands) and $61 (tens and
        // ones), most significant first, 10 points every other frame.
        let score: Vec<u32> = (0..n).map(|t| (t as u32 / 2) * 10).collect();
        let bcd = |v: u32| (((v / 10) % 10) << 4 | (v % 10)) as u8;
        let high: Vec<u8> = score.iter().map(|v| bcd(v / 100)).collect();
        let low: Vec<u8> = score.iter().map(|v| bcd(v % 100)).collect();
        // A byte beside them that changes on its own frames.
        let other: Vec<u8> = (0..n).map(|t| (t / 7) as u8).collect();
        let h = hist(&[
            (0x50, lo),
            (0x51, hi),
            (0x52, other.clone()),
            (0x60, high),
            (0x61, low),
            (0x70, other),
        ]);
        let ps = propose(&h);
        let got: Vec<(Vec<u16>, Kind)> = ps.iter().map(|p| (p.bytes.clone(), p.kind)).collect();
        assert_eq!(
            got,
            [
                (vec![0x50, 0x51], Kind::Number),
                (vec![0x52], Kind::Number),
                (vec![0x61, 0x60], Kind::Bcd),
                (vec![0x70], Kind::Number),
            ]
        );
        // The count's values are the 16-bit ones.
        assert_eq!(ps[0].seen, n);
        let t = text(
            &ps,
            0xE000,
            &BTreeMap::from([(0x61, "SCORE_LO".to_owned())]),
            "made up",
        );
        // The score's field names its bytes most significant first.
        assert!(
            t.contains("[proposal.field]\npath = \"\"\nram = [0xE060, 0xE061]\nbcd = true\n"),
            "{t}"
        );
        assert!(t.contains("ram = [0xE050, 0xE051]\n"), "{t}");
        assert!(t.contains("labels = [\"SCORE_LO\"]"), "{t}");
        assert!(t.starts_with("# made up\n"));
        // Every proposal's field reads as a mapping field once it has a path
        // (a NES mapping's addresses, so with no base).
        let doc: toml::Value = toml::from_str(&text(&ps, 0, &BTreeMap::new(), "made up")).unwrap();
        for p in doc["proposal"].as_array().unwrap() {
            let mut field = p["field"].as_table().unwrap().clone();
            field.insert(
                "path".into(),
                toml::Value::String("entities.made_up[0].x".into()),
            );
            let mapping = format!(
                "schema = {}\nmodel = \"m\"\nsource = \"s\"\nalign = \"polled\"\nfeatures = [\"field.bcd\"]\n\n[[field]]\n{}",
                gp_interp::mapping::SCHEMA,
                toml::to_string(&field).unwrap()
            );
            gp_interp::mapping::Mapping::parse(&mapping)
                .unwrap_or_else(|e| panic!("{mapping}: {e}"));
        }
        // The same histories, the same text.
        assert_eq!(
            text(&propose(&h), 0xE000, &BTreeMap::new(), "x"),
            text(&ps, 0xE000, &BTreeMap::new(), "x")
        );
    }

    #[test]
    fn a_byte_that_moves_with_no_carry_stays_alone() {
        // Two bytes that change on the same frames, neither wrapping.
        let n = 100;
        let a: Vec<u8> = (0..n).map(|t| (t / 3) as u8).collect();
        let b: Vec<u8> = (0..n).map(|t| (t / 3 + 1) as u8).collect();
        let ps = propose(&hist(&[(0x10, a), (0x11, b)]));
        let bytes: Vec<Vec<u16>> = ps.iter().map(|p| p.bytes.clone()).collect();
        assert_eq!(bytes, [vec![0x10], vec![0x11]]);
    }

    #[test]
    fn a_low_byte_that_never_wraps_leaves_its_high_byte_alone() {
        // A 16-bit count whose low byte steps from 0x10 to 0x80 and back,
        // with its high byte set once on a frame the low byte doesn't wrap:
        // no carry is seen, so they are two (the limit docs/progress.md
        // names).
        let n = 120;
        let lo: Vec<u8> = (0..n).map(|t| 0x10 + (t % 0x70) as u8).collect();
        let hi: Vec<u8> = (0..n).map(|t| u8::from(t >= 60)).collect();
        let ps = propose(&hist(&[(0x20, lo), (0x21, hi)]));
        assert_eq!(
            kinds(&ps),
            [
                (vec![0x20], Kind::Number, false),
                (vec![0x21], Kind::Flag, false)
            ]
        );
    }

    /// GitHub issue 102: a clock whose seconds carry at 0x59 (decimal
    /// digits that never reach 0x9x) and a byte that carries at 0x29 are
    /// one number with the byte they carry into.
    #[test]
    fn a_clock_that_carries_before_it_fills_is_one_number() {
        let n = 400usize;
        let bcd = |v: usize| ((v / 10) << 4 | (v % 10)) as u8;
        // Seconds 0 to 59 a frame each, minutes up at each wrap.
        let secs: Vec<u8> = (0..n).map(|t| bcd(t % 60)).collect();
        let mins: Vec<u8> = (0..n).map(|t| bcd(t / 60)).collect();
        // A counter 0 to 0x29 that carries into the next byte.
        let lo: Vec<u8> = (0..n).map(|t| (t % 0x2A) as u8).collect();
        let hi: Vec<u8> = (0..n).map(|t| (t / 0x2A) as u8).collect();
        let ps = propose(&hist(&[(0x80, secs), (0x81, mins), (0x90, lo), (0x91, hi)]));
        let bytes: Vec<Vec<u16>> = ps.iter().map(|p| p.bytes.clone()).collect();
        assert_eq!(bytes, [vec![0x80, 0x81], vec![0x90, 0x91]]);
        assert_eq!(ps[0].kind, Kind::Bcd);
    }

    /// A byte that held one value all through gets no row, and the
    /// proposals made against an empty mapping are counted against the
    /// mapping's own fields.
    #[test]
    fn constant_bytes_get_no_row_and_proposals_agree_with_fields() {
        let n = 100;
        let flag: Vec<u8> = (0..n).map(|t| if t >= 50 { 1 } else { 0 }).collect();
        let still: Vec<u8> = vec![7; n];
        let count: Vec<u16> = (0..n).map(|t| (t * 5) as u16).collect();
        let lo: Vec<u8> = count.iter().map(|v| (v & 0xFF) as u8).collect();
        let hi: Vec<u8> = count.iter().map(|v| (v >> 8) as u8).collect();
        let (ps, constant) = kept(propose(&hist(&[
            (0x10, flag),
            (0x20, still),
            (0x30, lo),
            (0x31, hi),
        ])));
        assert_eq!(constant, 1);
        let bytes: Vec<Vec<u16>> = ps.iter().map(|p| p.bytes.clone()).collect();
        assert_eq!(bytes, [vec![0x10], vec![0x30, 0x31]]);
        let m = gp_interp::mapping::Mapping::parse(
            "schema = 9\nmodel = \"m\"\nsource = \"s\"\nalign = \"polled\"\n\n[[field]]\npath = \"counters.a\"\nram = [0x10]\n\n[[field]]\npath = \"counters.b\"\nram = [0x30]\n\n[[field]]\npath = \"counters.c\"\nram = [0x30, 0x31]\n",
        )
        .unwrap();
        assert_eq!(agreement(&ps, &m), (2, 3), "a and c, not b");
    }
}
