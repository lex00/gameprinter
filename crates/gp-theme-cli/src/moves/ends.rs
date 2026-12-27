//! `gp move ends` (docs/moves.md, "The ends"): the pose each move starts
//! in and the pose it ends in, compared across moves, so the moves that
//! can follow each other are read off the library. Each end is a small
//! grey copy of the performer's box at the move's first or last frame,
//! one size for every move ([`measure::END`]), and two ends are as far
//! apart as the loop finder says two frames are, in times the usual step
//! between two frames. Ends that are alike are one group, a pose moves
//! leave from and come back to. It is a measurement and names nothing
//! on a character.

use std::collections::BTreeMap;

use super::*;

/// Two ends are alike under this many times the usual step between two
/// frames, unless `--within` says. It is looser than a loop's seam
/// ([`measure::SEAM`]): a group is a pose moves come near, and each pair
/// that can follow is printed with its own seam.
pub(crate) const ALIKE: f64 = 3.0;

/// A move's ends as its record keeps them (`[ends]`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Kept {
    /// The group its first frame is in and the one its last frame is in,
    /// as the last `gp move ends` named them. Empty for an end in none.
    pub start: String,
    pub end: String,
    /// The moves it was compared among: the groups' names mean something
    /// only among them.
    pub among: Vec<String>,
}

impl Kept {
    /// "starts in A, ends in no group".
    pub fn said(&self) -> String {
        let of = |g: &str| {
            if g.is_empty() {
                "no group".to_owned()
            } else {
                g.to_owned()
            }
        };
        format!("starts in {}, ends in {}", of(&self.start), of(&self.end))
    }
}

/// One end of one move.
struct End {
    /// Its move, by its place in the list, and whether it is the last
    /// frame.
    of: usize,
    last: bool,
    thumb: Vec<f32>,
    usual: f64,
    /// Its time in the move's video, in seconds.
    at: f64,
}

/// A source video: its sha256 and its frame's width and height.
type Source = (String, u32, u32);

/// The source video a move is of: its parent's when it was trimmed, with
/// the frame's size. Moves of one source share their pixels.
fn source(m: &Move) -> Source {
    let sha = m.from.as_ref().map_or(&m.sha256, |p| &p.sha256);
    (sha.clone(), m.measures.width, m.measures.height)
}

fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// A group's name: A to Z, then A2 and on.
fn letter(k: usize) -> String {
    let c = char::from(b'A' + (k % 26) as u8);
    match k / 26 {
        0 => c.to_string(),
        n => format!("{c}{}", n + 1),
    }
}

pub(super) fn ends(
    root: &Path,
    names: &[String],
    style: Option<&str>,
    within: f64,
    sheet: Option<&Path>,
) -> Result<Outcome> {
    if let Some(f) = sheet {
        outside_git(f, "the ends' sheet")?;
    }
    if !(within.is_finite() && within > 0.0) {
        bail!("--within {within}: above 0");
    }
    let mut moves: Vec<(Move, PathBuf)> = if names.is_empty() {
        all(root)?
    } else {
        names
            .iter()
            .map(|n| {
                let dir = folder(root, n)?;
                Ok((Move::read(&dir)?, dir))
            })
            .collect::<Result<_>>()?
    };
    moves.retain(|(m, _)| style.is_none_or(|s| m.style.eq_ignore_ascii_case(s.trim())));
    if moves.is_empty() {
        bail!("no move to compare in {}", root.display());
    }
    // Moves of one source video are compared over one box, the one that
    // holds all of theirs: the same pose is then at the same place.
    let mut boxes: BTreeMap<Source, (usize, Option<[u32; 4]>)> = BTreeMap::new();
    for (m, _) in &moves {
        let e = boxes.entry(source(m)).or_default();
        e.0 += 1;
        e.1 = match (e.1, m.measures.performer) {
            (Some([ax, ay, aw, ah]), Some([bx, by, bw, bh])) => {
                let (x, y) = (ax.min(bx), ay.min(by));
                let (x1, y1) = ((ax + aw).max(bx + bw), (ay + ah).max(by + bh));
                Some([x, y, x1 - x, y1 - y])
            }
            (a, b) => a.or(b),
        };
    }
    let mut every: Vec<End> = Vec::new();
    let mut areas = Vec::new();
    for (k, (m, dir)) in moves.iter().enumerate() {
        let area = boxes[&source(m)].1;
        let size = [m.measures.width, m.measures.height];
        let (e, at) = measure::frames(&dir.join(&m.file))?
            .ends(area, size)
            .ok_or_else(|| anyhow!("the move {} has no frame", m.name))?;
        for (last, thumb, at) in [(false, e.first, 0.0), (true, e.last, at)] {
            every.push(End {
                of: k,
                last,
                thumb,
                usual: e.usual,
                at,
            });
        }
        areas.push(area);
    }
    let n = every.len();
    // How far each end is from each other, in the usual step of the two
    // moves.
    let far = |a: usize, b: usize| {
        measure::apart(&every[a].thumb, &every[b].thumb) / ((every[a].usual + every[b].usual) / 2.0)
    };
    // Single link: an end joins a group when it is alike to any one of
    // its members.
    let mut group: Vec<usize> = (0..n).collect();
    for a in 0..n {
        for b in a + 1..n {
            if far(a, b) < within {
                let (from, to) = (group[b], group[a]);
                for g in &mut group {
                    if *g == from {
                        *g = to;
                    }
                }
            }
        }
    }
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for g in 0..n {
        let members: Vec<usize> = (0..n).filter(|e| group[*e] == g).collect();
        if members.len() > 1 {
            groups.push(members);
        }
    }
    // The largest first, then the one whose first member comes first.
    groups.sort_by(|a, b| b.len().cmp(&a.len()).then(a[0].cmp(&b[0])));
    let named = |e: usize| {
        groups
            .iter()
            .position(|g| g.contains(&e))
            .map(letter)
            .unwrap_or_default()
    };
    let end_of = |e: usize| {
        format!(
            "{} {}",
            moves[every[e].of].0.name,
            if every[e].last { "end" } else { "start" }
        )
    };

    let sources = boxes.len();
    let mut text = format!(
        "The ends of {} moves: each move's first and last frame, small and grey over the performer's box, compared with every other. Two ends are alike under {within} times the usual step between two frames (--within). The copy is of the box, not of the body: a performer who stands in another place in it reads as another pose.\n",
        moves.len()
    );
    for ((sha, _, _), (count, area)) in &boxes {
        let over = match area {
            Some(b) => format!("the box {}", b.map(|v| v.to_string()).join(",")),
            None => "the whole frame, as none has a performer's box".to_owned(),
        };
        let _ = writeln!(
            text,
            "  {count} of source video {}: compared over {over}",
            gp_mcp::pose::sha12(sha)
        );
    }
    if sources > 1 {
        let _ = writeln!(
            text,
            "  Across source videos another performer, framing or light reads as another pose: an end of one video is seldom alike to an end of another, and a number between two videos is rough."
        );
    }
    let mut rows = Vec::new();
    let mut kept = Vec::new();
    for (k, (m, _)) in moves.iter().enumerate() {
        let k = Kept {
            start: named(2 * k),
            end: named(2 * k + 1),
            among: moves.iter().map(|(m, _)| m.name.clone()).collect(),
        };
        let _ = writeln!(text, "  {}: {}", m.name, k.said());
        rows.push(json!({"name": m.name, "start": k.start, "end": k.end}));
        kept.push(k);
    }
    let mut told = Vec::new();
    for (g, members) in groups.iter().enumerate() {
        let mut apart: Vec<f64> = Vec::new();
        for (i, a) in members.iter().enumerate() {
            apart.extend(members[i + 1..].iter().map(|b| far(*a, *b)));
        }
        apart.sort_by(f64::total_cmp);
        let (least, most) = (apart[0], apart[apart.len() - 1]);
        let middle = apart[apart.len() / 2];
        let of: Vec<String> = members.iter().map(|e| end_of(*e)).collect();
        let _ = writeln!(
            text,
            "group {}: {} ends, {least:.1} to {most:.1} usual steps apart, {middle:.1} at the median: {}",
            letter(g),
            members.len(),
            of.join(", ")
        );
        if most >= within {
            let _ = writeln!(
                text,
                "  Its farthest two are {most:.1} apart, over {within}: they are joined through ends between them, so the group may be more than one pose. The sheet shows it."
            );
        }
        told.push(json!({
            "name": letter(g), "ends": of, "least": round2(least),
            "median": round2(middle), "most": round2(most),
        }));
    }
    if groups.is_empty() {
        let _ = writeln!(text, "No two ends are alike: no group.");
    }
    let mut alone = Vec::new();
    for e in (0..n).filter(|e| named(*e).is_empty()) {
        let near = (0..n)
            .filter(|o| *o != e)
            .min_by(|a, b| far(e, *a).total_cmp(&far(e, *b)));
        let said = near.map_or(String::new(), |o| {
            format!(" (nearest: {}, {:.1})", end_of(o), far(e, o))
        });
        alone.push(format!("{}{said}", end_of(e)));
    }
    if !alone.is_empty() {
        let _ = writeln!(text, "in no group: {}", alone.join("; "));
    }
    // X can go before Y when X ends in the group Y starts in.
    let mut follows = Vec::new();
    let mut lines = String::new();
    for x in 0..moves.len() {
        for y in 0..moves.len() {
            let (a, b) = (2 * x + 1, 2 * y);
            if named(a).is_empty() || named(a) != named(b) {
                continue;
            }
            let seam = far(a, b);
            let _ = writeln!(
                lines,
                "  {} then {}: in {}, seam {seam:.1}{}{}",
                moves[x].0.name,
                moves[y].0.name,
                named(a),
                if seam < within {
                    ""
                } else {
                    ", not alike themselves: joined through other ends"
                },
                if x == y { " (itself: it loops)" } else { "" }
            );
            follows.push(json!({
                "from": moves[x].0.name, "to": moves[y].0.name,
                "group": named(a), "seam": round2(seam),
            }));
        }
    }
    if follows.is_empty() {
        let _ = writeln!(text, "No move ends in a group another starts in.");
    } else {
        let _ = write!(
            text,
            "can follow, the first move's end and the second's start in one group, with the seam between the two frames:\n{lines}"
        );
    }
    for ((m, dir), k) in moves.iter_mut().zip(kept) {
        m.ends = Some(k);
        m.write(dir)?;
    }
    let _ = writeln!(
        text,
        "Kept each move's ends in its record: gp move show NAME prints them."
    );
    if let Some(f) = sheet {
        let row = |members: &[usize]| -> Vec<Tile> {
            members
                .iter()
                .map(|e| Tile {
                    of: every[*e].of,
                    last: every[*e].last,
                    at: every[*e].at,
                })
                .collect()
        };
        let mut drawn: Vec<(String, Vec<Tile>)> = groups
            .iter()
            .zip(&told)
            .map(|(members, t)| {
                let head = format!(
                    "{}: {} ENDS, {} TO {} STEPS APART",
                    t["name"].as_str().unwrap_or_default(),
                    members.len(),
                    t["least"],
                    t["most"]
                );
                (head, row(members))
            })
            .collect();
        let rest: Vec<usize> = (0..n).filter(|e| named(*e).is_empty()).collect();
        if !rest.is_empty() {
            drawn.push(("IN NO GROUP".to_owned(), row(&rest)));
        }
        draw(&moves, &areas, &drawn, f)?;
        let _ = writeln!(
            text,
            "Wrote {}: one row a group, each end's frame from its video.",
            f.display()
        );
    }
    Ok(Outcome::ok(
        json!({
            "library": root, "within": within, "sources": sources, "moves": rows,
            "groups": told, "alone": alone, "follows": follows, "sheet": sheet,
        }),
        text,
    ))
}

/// One end on the sheet: its move, which end, and its time.
struct Tile {
    of: usize,
    last: bool,
    at: f64,
}

/// The sheet: a row for each of `rows`, its heading and then each end's
/// frame in colour from the move's video, cut to the area it was
/// compared over, with the move's name and which end under it.
fn draw(
    moves: &[(Move, PathBuf)],
    areas: &[Option<[u32; 4]>],
    rows: &[(String, Vec<Tile>)],
    out: &Path,
) -> Result<()> {
    const WIDE: u32 = 150;
    const HIGH: u32 = 225;
    const COLS: usize = 8;
    const PAD: u32 = 4;
    const LINE: u32 = 10;
    let lines = |tiles: usize| tiles.div_ceil(COLS).max(1) as u32;
    let most = rows.iter().map(|r| r.1.len()).max().unwrap_or(1);
    let high: u32 = rows
        .iter()
        .map(|r| PAD + LINE + lines(r.1.len()) * (HIGH + 2 * LINE + PAD))
        .sum();
    let mut img = Rgba::new(PAD + most.clamp(4, COLS) as u32 * (WIDE + PAD), high + PAD);
    img.pixels.fill([24, 24, 28, 255]);
    let mut y0 = PAD;
    for (head, tiles) in rows {
        letters(&mut img, PAD, y0, head);
        y0 += LINE;
        for (k, t) in tiles.iter().enumerate() {
            let (m, dir) = &moves[t.of];
            let x0 = PAD + (k % COLS) as u32 * (WIDE + PAD);
            let y = y0 + (k / COLS) as u32 * (HIGH + 2 * LINE + PAD);
            let crop = areas[t.of].map_or(String::new(), |[x, y, w, h]| {
                format!("crop={w}:{h}:{x}:{y},")
            });
            let vf = format!(
                "{crop}scale={WIDE}:{HIGH}:force_original_aspect_ratio=decrease,pad={WIDE}:{HIGH}:(ow-iw)/2:(oh-ih)/2"
            );
            // A time rounded up may pass the last frame.
            let ss = format!("{:.3}", (t.at * 1000.0).floor() / 1000.0);
            let source = dir.join(&m.file);
            let png = ffmpeg(
                &[
                    "-ss".as_ref(),
                    ss.as_ref(),
                    "-i".as_ref(),
                    source.as_os_str(),
                    "-frames:v".as_ref(),
                    "1".as_ref(),
                    "-vf".as_ref(),
                    vf.as_ref(),
                    "-c:v".as_ref(),
                    "png".as_ref(),
                    "-f".as_ref(),
                    "image2pipe".as_ref(),
                    "-".as_ref(),
                ],
                "read a frame",
            )?;
            let tile = Rgba::from_png(&png)
                .map_err(|e| anyhow!("{} gave no frame at {ss} s: {e}", source.display()))?;
            for ty in 0..tile.height.min(HIGH) {
                for tx in 0..tile.width.min(WIDE) {
                    img.set(x0 + tx, y + ty, tile.get(tx, ty));
                }
            }
            let name: String = m
                .name
                .to_uppercase()
                .chars()
                .take(WIDE as usize / 6)
                .collect();
            letters(&mut img, x0, y + HIGH + 2, &name);
            let which = if t.last { "END" } else { "START" };
            letters(&mut img, x0, y + HIGH + 2 + LINE, which);
        }
        y0 += lines(tiles.len()) * (HIGH + 2 * LINE + PAD);
    }
    fs::write(out, img.png()).with_context(|| format!("writing {}", out.display()))
}
