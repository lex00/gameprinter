//! `gp move ends` (docs/moves.md, "The ends"): the pose each move starts
//! in and the pose it ends in, compared across moves, so the moves that
//! can follow each other are read off the library. On a plain
//! background, as in a render of the move on white, each end is the
//! figure of the move's first or last frame: what is not the
//! background's grey, placed by its own box in one small frame
//! ([`measure::Series::figures`]), so where the performer stands and how
//! far from the camera drop out. Two ends are as far apart as a point of
//! one figure is from the other, in times the usual step between two
//! frames. Ends that are alike are one group, a pose moves leave from
//! and come back to. The groups are kept beside the moves ([`Groups`]),
//! and `gp move trim --to-pose` cuts a move to one ([`to_pose`]). On any
//! other background the ends are small grey copies of the performer's
//! box, as the loop finder compares frames, and the groups are rough. It
//! is a measurement and names nothing on a character.

use std::collections::BTreeMap;

use super::*;

/// Two figures are alike under this many times the usual step between
/// two frames' figures, unless `--within` says. Read off one performer's
/// eight moves: the ends of one standing pose were up to 2.8 apart, and
/// an end with the arms held out 4.2 or more from them.
pub(crate) const ALIKE_FIGURE: f64 = 3.5;
/// The same for the small grey copies, on a background that is not
/// plain. It is
/// looser than a loop's seam ([`measure::SEAM`]): a group is a pose
/// moves come near, and each pair that can follow is printed with its
/// own seam.
pub(crate) const ALIKE: f64 = 3.0;
/// How far from an end a moment in a group's pose is looked for, in
/// seconds, unless `--reach` says.
pub(crate) const REACH: f64 = 1.0;
/// The kept groups' format line.
const GROUPS: &str = "gp-ends 1";
/// The shades a kept figure is written in, none to all of a cell.
const SHADES: &[u8] = b" .:-=+*#%@";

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

/// How a trimmed move was cut to a pose (`gp move trim --to-pose`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Posed {
    /// The kept group whose pose it starts and ends in.
    pub group: String,
    /// How far its first and its last frame's figure are from the
    /// group's, in times the usual step.
    pub start: f64,
    pub end: f64,
    /// How far from each end of the parent a moment was looked for, in
    /// seconds.
    pub reach: f64,
}

/// One kept group: a pose.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Group {
    pub name: String,
    /// Its ends, "NAME start" or "NAME end".
    pub ends: Vec<String>,
    /// The end the figure is of: the one nearest all the others.
    pub of: String,
    /// The figure as it was placed, a row a line, each cell from none
    /// (a space) to all of it (`@`).
    pub figure: Vec<String>,
}

impl Group {
    fn of(name: String, ends: Vec<String>, of: String, placed: &[f32]) -> Self {
        let figure = placed
            .chunks(measure::PLACED)
            .map(|row| {
                row.iter()
                    .map(|v| {
                        let k = (v.clamp(0.0, 1.0) * (SHADES.len() - 1) as f32).round();
                        char::from(SHADES[k as usize])
                    })
                    .collect()
            })
            .collect();
        Group {
            name,
            ends,
            of,
            figure,
        }
    }

    /// The figure as it is compared: what the file keeps of it.
    fn placed(&self) -> Vec<f32> {
        let mut out = vec![0.0; measure::PLACED * measure::PLACED];
        for (row, line) in out.chunks_mut(measure::PLACED).zip(&self.figure) {
            for (cell, c) in row.iter_mut().zip(line.bytes()) {
                let k = SHADES.iter().position(|s| *s == c).unwrap_or(0);
                *cell = k as f32 / (SHADES.len() - 1) as f32;
            }
        }
        out
    }
}

/// The groups of a style's last `gp move ends`, kept beside the moves
/// (`ends-STYLE.toml`, `ends.toml` for moves of no one style), so that
/// `--to-pose A` means what the sheet showed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Groups {
    pub format: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub style: String,
    /// What alike was: under this many times the usual step.
    pub within: f64,
    /// The usual step between two frames' figures over the moves that
    /// were compared, in hundredths of a figure's height.
    pub usual: f64,
    /// The moves that were compared.
    pub among: Vec<String>,
    #[serde(default, rename = "group")]
    pub groups: Vec<Group>,
}

impl Groups {
    /// The file a style's groups are kept in.
    pub fn file(root: &Path, style: &str) -> PathBuf {
        let s: String = (style.trim().to_lowercase().chars())
            .map(|c| {
                if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        root.join(if s.is_empty() {
            "ends.toml".to_owned()
        } else {
            format!("ends-{s}.toml")
        })
    }

    fn read(file: &Path) -> Result<Option<Self>> {
        let Ok(text) = fs::read_to_string(file) else {
            return Ok(None);
        };
        let g: Self = toml::from_str(&text)
            .with_context(|| format!("{} is no kept groups' file", file.display()))?;
        if g.format != GROUPS {
            bail!("{} is {:?}, not {GROUPS}", file.display(), g.format);
        }
        Ok(Some(g))
    }

    /// Whether the groups were kept before a move's record was last
    /// written, by a measure say.
    pub fn older(file: &Path, record: &Path) -> bool {
        let at = |f: &Path| fs::metadata(f).and_then(|m| m.modified()).ok();
        at(file).zip(at(record)).is_some_and(|(g, r)| g < r)
    }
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

/// Each frame's placed figure, none where no figure is found, and the
/// move's usual step between two.
type Figures = (Vec<Option<Vec<f32>>>, f64);

/// A move as it is compared.
struct Seen {
    series: measure::Series,
    /// The box it is looked at in with no figure: the one that holds
    /// the performer's box of every compared move of its source video.
    area: Option<[u32; 4]>,
    /// The size of the video it is looked at in, and whether that is
    /// its rig, a plain render of it.
    size: [u32; 2],
    rigged: bool,
    /// Its figures, or why it has none.
    figures: Result<Figures, String>,
}

/// The moves as they are compared: a move on a plain background with
/// each frame's figure.
fn look(moves: &[(Move, PathBuf)]) -> Result<Vec<Seen>> {
    // Moves of one source video are compared over one box, the one that
    // holds all of theirs: the same pose is then at the same place.
    let mut boxes: BTreeMap<Source, Option<[u32; 4]>> = BTreeMap::new();
    for (m, _) in moves {
        let e = boxes.entry(source(m)).or_default();
        *e = match (*e, m.measures.performer) {
            (Some([ax, ay, aw, ah]), Some([bx, by, bw, bh])) => {
                let (x, y) = (ax.min(bx), ay.min(by));
                let (x1, y1) = ((ax + aw).max(bx + bw), (ay + ah).max(by + bh));
                Some([x, y, x1 - x, y1 - y])
            }
            (a, b) => a.or(b),
        };
    }
    moves
        .iter()
        .map(|(m, dir)| {
            // A move with a current rig is looked at in it.
            let rig = m.rigged(dir);
            let series = measure::frames(&dir.join(rig.map_or(&m.file, |r| &r.file)))?;
            let figures = match series.plain() {
                Some(ground) => Ok(series.figures(ground)),
                None => Err("its background is not plain".to_owned()),
            };
            Ok(Seen {
                series,
                area: match rig {
                    Some(r) => r.performer,
                    None => boxes[&source(m)],
                },
                size: rig.map_or([m.measures.width, m.measures.height], |r| r.size),
                rigged: rig.is_some(),
                figures,
            })
        })
        .collect()
}

/// A moment of a move where its figure is in a pose: the frame, counted
/// from the end it was looked for from, and how far its figure is from
/// the pose's, in times the usual step of the moves the pose was found
/// among.
#[derive(Debug, Clone, Copy)]
struct Moment {
    back: usize,
    far: f64,
}

/// The moment nearest one end of a move, `frames` from it at most, where
/// its figure is alike to `pose`: the first one walking in from the end,
/// and on from there while the figure comes nearer still. With none, the
/// moment that came nearest, if any frame has a figure.
fn moment(
    figures: &[Option<Vec<f32>>],
    pose: &[f32],
    usual: f64,
    last: bool,
    frames: usize,
    within: f64,
) -> Result<Moment, Option<Moment>> {
    let n = figures.len();
    let far: Vec<f64> = (0..n.min(frames + 1))
        .map(|j| {
            let f = &figures[if last { n - 1 - j } else { j }];
            f.as_ref()
                .map_or(f64::INFINITY, |f| measure::unlike(f, pose) / usual)
        })
        .collect();
    let Some(mut j) = far.iter().position(|d| *d < within) else {
        return Err((0..far.len())
            .min_by(|a, b| far[*a].total_cmp(&far[*b]))
            .filter(|j| far[*j].is_finite())
            .map(|j| Moment {
                back: j,
                far: far[j],
            }));
    };
    while far.get(j + 1).is_some_and(|d| *d < far[j]) {
        j += 1;
    }
    Ok(Moment {
        back: j,
        far: far[j],
    })
}

/// "0.42 s earlier" for a moment before a move's end, "later" for one
/// after its start.
fn when(m: Moment, last: bool, rate: f64) -> String {
    format!(
        "{:.2} s {}",
        m.back as f64 / rate,
        if last { "earlier" } else { "later" }
    )
}

/// The span of a move that starts and ends in a kept group's pose
/// (`gp move trim --to-pose`): from the moment nearest its start to the
/// one nearest its end where its figure is alike to the group's, each
/// within `reach` seconds. Its start and end in seconds, what to say,
/// and what the new move keeps.
pub(super) fn to_pose(
    root: &Path,
    m: &Move,
    dir: &Path,
    group: &str,
    reach: f64,
) -> Result<(f64, f64, String, Posed)> {
    if !(reach.is_finite() && reach >= 0.0) {
        bail!("--reach {reach}: 0 or more seconds");
    }
    let file = Groups::file(root, &m.style);
    let again = format!(
        "gp move ends{} finds them",
        if m.style.is_empty() {
            String::new()
        } else {
            format!(" --style {}", m.style)
        }
    );
    let Some(kept) = Groups::read(&file)? else {
        bail!(
            "no groups are kept for {}'s style ({}): {again}",
            m.name,
            file.display()
        );
    };
    let Some(g) = (kept.groups.iter()).find(|g| g.name.eq_ignore_ascii_case(group)) else {
        let names: Vec<&str> = kept.groups.iter().map(|g| g.name.as_str()).collect();
        bail!(
            "no group {group} in {}: it keeps {}",
            file.display(),
            if names.is_empty() {
                "none".to_owned()
            } else {
                names.join(", ")
            }
        );
    };
    let mut said = String::new();
    if Groups::older(&file, &dir.join(RECORD)) {
        let _ = writeln!(
            said,
            "The kept groups ({}) are older than {}'s record: {again} anew.",
            file.display(),
            m.name
        );
    }
    let seen = look(&[(m.clone(), dir.to_owned())])?.remove(0);
    if seen.rigged {
        let _ = writeln!(
            said,
            "{} is measured on its rig, a plain render of it.",
            m.name
        );
    }
    let (figures, _) = (seen.figures).map_err(|why| {
        anyhow!(
            "{} can't be cut to a pose: {why}, and a figure is told only from a plain one",
            m.name
        )
    })?;
    let rate = seen.series.rate;
    let frames = (reach * rate).round() as usize;
    let pose = g.placed();
    let find = |last: bool| {
        moment(&figures, &pose, kept.usual, last, frames, kept.within).map_err(|near| {
            let which = if last { "end" } else { "start" };
            let nearest = near.map_or("no frame there has a figure".to_owned(), |n| {
                format!(
                    "the nearest is {:.1} times the usual step from it, {}",
                    n.far,
                    when(n, last, rate)
                )
            });
            anyhow!(
                "no moment within {reach} s of {}'s {which} is in {} (alike is under {}): {nearest}. Nothing was cut. --reach looks further",
                m.name,
                g.name,
                kept.within
            )
        })
    };
    let (start, end) = (find(false)?, find(true)?);
    let (first, last) = (start.back, figures.len() - 1 - end.back);
    if last <= first + 1 {
        bail!(
            "{} is in {} at one moment within {reach} s of its ends ({:.2} s): no span to cut",
            m.name,
            g.name,
            first as f64 / rate
        );
    }
    let (from, to) = (
        round2(first as f64 / rate),
        round2((last + 1) as f64 / rate),
    );
    let _ = writeln!(
        said,
        "Chose {from} s to {to} s: {} the start is in {} ({:.1}), {} the end is ({:.1}), in times the usual step from the pose of {}.",
        when(start, false, rate),
        g.name,
        start.far,
        when(end, true, rate),
        end.far,
        g.of
    );
    let posed = Posed {
        group: g.name.clone(),
        start: round2(start.far),
        end: round2(end.far),
        reach,
    };
    Ok((from, to, said, posed))
}

pub(super) fn ends(
    root: &Path,
    names: &[String],
    style: Option<&str>,
    within: Option<f64>,
    reach: f64,
    sheet: Option<&Path>,
) -> Result<Outcome> {
    if let Some(f) = sheet {
        outside_git(f, "the ends' sheet")?;
    }
    if let Some(within) = within.filter(|w| !(w.is_finite() && *w > 0.0)) {
        bail!("--within {within}: above 0");
    }
    if !(reach.is_finite() && reach >= 0.0) {
        bail!("--reach {reach}: 0 or more seconds");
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
    let seen = look(&moves)?;
    // Every end has a figure, or none is compared by its figure.
    let no_figure = moves
        .iter()
        .zip(&seen)
        .find_map(|((m, _), s)| match &s.figures {
            Err(why) => Some(format!("{}: {why}", m.name)),
            Ok((f, _)) => [(0, "first"), (f.len().saturating_sub(1), "last")]
                .iter()
                .find(|(k, _)| f.get(*k).is_none_or(Option::is_none))
                .map(|(_, which)| {
                    format!(
                        "{}: its background is plain, and its {which} frame has no figure on it",
                        m.name
                    )
                }),
        });
    let by_figure = no_figure.is_none();
    let within = within.unwrap_or(if by_figure { ALIKE_FIGURE } else { ALIKE });
    // Figures are measured by one step, the median of the moves': a move
    // that stands a while has a small step of its own, and its ends
    // would read as far from each other.
    let mut steps: Vec<f64> = (seen.iter())
        .filter_map(|s| s.figures.as_ref().ok().map(|f| f.1))
        .collect();
    steps.sort_by(f64::total_cmp);
    let step = steps.get(steps.len() / 2).copied().unwrap_or(1.0);
    let mut every: Vec<End> = Vec::new();
    for (k, ((m, _), s)) in moves.iter().zip(&seen).enumerate() {
        let (e, at) = (s.series.ends(s.area, s.size))
            .ok_or_else(|| anyhow!("the move {} has no frame", m.name))?;
        let (first, last, usual) = match &s.figures {
            Ok((f, _)) if by_figure => (
                f[0].clone().unwrap_or_default(),
                f[f.len() - 1].clone().unwrap_or_default(),
                step,
            ),
            _ => (e.first, e.last, e.usual),
        };
        for (last, thumb, at) in [(false, first, 0.0), (true, last, at)] {
            every.push(End {
                of: k,
                last,
                thumb,
                usual,
                at,
            });
        }
    }
    let n = every.len();
    // How far each end is from each other, in the usual step of the two
    // moves.
    let far = |a: usize, b: usize| {
        let apart = if by_figure {
            measure::unlike(&every[a].thumb, &every[b].thumb)
        } else {
            measure::apart(&every[a].thumb, &every[b].thumb)
        };
        apart / ((every[a].usual + every[b].usual) / 2.0)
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

    let mut sources: BTreeMap<Source, (usize, Option<[u32; 4]>)> = BTreeMap::new();
    for ((m, _), s) in moves.iter().zip(&seen) {
        let e = sources.entry(source(m)).or_default();
        *e = (e.0 + 1, s.area);
    }
    let plain: Vec<String> = (moves.iter().zip(&seen))
        .filter(|(_, s)| s.figures.is_ok())
        .map(|((m, _), _)| m.name.clone())
        .collect();
    let mut text = if by_figure {
        format!(
            "The ends of {} moves, each on a plain background: the figure in each move's first and last frame, what is not the background's grey, placed by its own box in a frame {side} by {side}, compared with every other. Two figures are as far apart as a point of one is from the other, on average. Two ends are alike under {within} times the usual step between two frames' figures (--within): the step is {step:.2} hundredths of a figure's height, the median of the moves'. Where the performer stands in the picture and how large drop out. Left and right do not.\n",
            moves.len(),
            side = measure::PLACED
        )
    } else {
        format!(
            "The ends of {} moves: each move's first and last frame, small and grey over the performer's box, compared with every other. No figure is compared ({}): a figure is told only from a plain background, as in a render of the move on white. These groups are rough: the copy is of the box, not of the body, so a performer who stands in another place in it reads as another pose, and what is behind is compared too. Two ends are alike under {within} times the usual step between two frames (--within).\n  plain background: {}\n",
            moves.len(),
            no_figure.as_deref().unwrap_or_default(),
            if plain.is_empty() {
                "none".to_owned()
            } else {
                format!(
                    "{}. gp move ends with those alone compares their figures",
                    plain.join(", ")
                )
            }
        )
    };
    let rigs: Vec<&str> = (moves.iter().zip(&seen))
        .filter(|(_, s)| s.rigged)
        .map(|((m, _), _)| m.name.as_str())
        .collect();
    if !rigs.is_empty() {
        let _ = writeln!(
            text,
            "Measured on its rig, a plain render of it: {}.",
            rigs.join(", ")
        );
    }
    for ((sha, _, _), (count, area)) in &sources {
        if by_figure {
            break;
        }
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
    let sources = sources.len();
    if sources > 1 {
        let _ = writeln!(
            text,
            "  {}",
            if by_figure {
                "Across source videos another performer's build and clothes are another figure: a number between two videos is rough."
            } else {
                "Across source videos another performer, framing or light reads as another pose: an end of one video is seldom alike to an end of another, and a number between two videos is rough."
            }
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
    let mut poses: Vec<Group> = Vec::new();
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
        // The end nearest all the others is the group's figure.
        let total = |e: &usize| members.iter().map(|o| far(*e, *o)).sum::<f64>();
        let middle_end = members
            .iter()
            .copied()
            .min_by(|a, b| total(a).total_cmp(&total(b)))
            .unwrap_or(members[0]);
        poses.push(Group::of(
            letter(g),
            of.clone(),
            end_of(middle_end),
            &every[middle_end].thumb,
        ));
        told.push(json!({
            "name": letter(g), "ends": of, "least": round2(least),
            "median": round2(middle), "most": round2(most), "of": end_of(middle_end),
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
    // Each end in no group: the moment nearest it, in the same move,
    // where the figure is in a group's pose.
    let mut moments = Vec::new();
    for e in (0..n).filter(|e| by_figure && !poses.is_empty() && named(*e).is_empty()) {
        let s = &seen[every[e].of];
        let (Ok((figures, _)), last, rate) = (&s.figures, every[e].last, s.series.rate) else {
            continue;
        };
        let frames = (reach * rate).round() as usize;
        let found: Vec<(&Group, Result<Moment, Option<Moment>>)> = poses
            .iter()
            .map(|g| (g, moment(figures, &g.placed(), step, last, frames, within)))
            .collect();
        let best = found
            .iter()
            .filter_map(|(g, m)| m.as_ref().ok().map(|m| (*g, *m)))
            .min_by(|a, b| a.1.back.cmp(&b.1.back).then(a.1.far.total_cmp(&b.1.far)));
        let near = found
            .iter()
            .filter_map(|(g, m)| m.as_ref().err().copied().flatten().map(|m| (*g, m)))
            .min_by(|a, b| a.1.far.total_cmp(&b.1.far));
        match (best, near) {
            (Some((g, m)), _) => {
                let _ = writeln!(
                    text,
                    "  {}: {} it is in {} ({:.1})",
                    end_of(e),
                    when(m, last, rate),
                    g.name,
                    m.far
                );
                moments.push(json!({
                    "end": end_of(e), "group": g.name, "far": round2(m.far),
                    "seconds": round2(m.back as f64 / rate),
                }));
            }
            (None, Some((g, m))) => {
                let _ = writeln!(
                    text,
                    "  {}: within {reach} s it is in no group (nearest: {}, {:.1}, {})",
                    end_of(e),
                    g.name,
                    m.far,
                    when(m, last, rate)
                );
            }
            (None, None) => {}
        }
    }
    if !moments.is_empty() {
        let _ = writeln!(
            text,
            "  gp move trim NAME --to-pose GROUP --as NEW cuts a move from and to those moments (--reach, {reach} s here)."
        );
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
    // The groups are kept after the records, so they are no older.
    let one_style = moves
        .iter()
        .all(|(m, _)| m.style.eq_ignore_ascii_case(&moves[0].0.style));
    let file = Groups::file(root, if one_style { &moves[0].0.style } else { "" });
    if by_figure {
        let groups = Groups {
            format: GROUPS.to_owned(),
            style: if one_style {
                moves[0].0.style.clone()
            } else {
                String::new()
            },
            within,
            usual: step,
            among: moves.iter().map(|(m, _)| m.name.clone()).collect(),
            groups: poses,
        };
        fs::write(&file, toml::to_string(&groups)?)
            .with_context(|| format!("writing {}", file.display()))?;
        let _ = writeln!(
            text,
            "Kept the groups, each with its figure, in {}: gp move trim NAME --to-pose A cuts a move to one.",
            file.display()
        );
    } else {
        let _ = writeln!(
            text,
            "No groups are kept: gp move trim --to-pose cuts to a figure's pose, and these ends have no figure."
        );
    }
    if let Some(f) = sheet {
        let row = |members: &[usize]| -> Vec<Tile> {
            members
                .iter()
                .map(|e| Tile {
                    of: every[*e].of,
                    last: every[*e].last,
                    at: every[*e].at,
                    figure: by_figure.then(|| every[*e].thumb.clone()),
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
        let areas: Vec<Option<[u32; 4]>> = seen.iter().map(|s| s.area).collect();
        draw(&moves, &areas, &drawn, f)?;
        let _ = writeln!(
            text,
            "Wrote {}: one row a group, each end's frame from its video{}.",
            f.display(),
            if by_figure {
                " and under it the figure that was compared"
            } else {
                ""
            }
        );
    }
    Ok(Outcome::ok(
        json!({
            "library": root, "within": within, "sources": sources, "moves": rows,
            "measure": if by_figure { "figure" } else { "box" }, "no_figure": no_figure,
            "plain": plain,
            "step": by_figure.then_some(round2(step)),
            "groups": told, "alone": alone, "moments": moments, "reach": reach,
            "follows": follows, "sheet": sheet, "kept": by_figure.then_some(file),
        }),
        text,
    ))
}

/// One end on the sheet: its move, which end, and its time.
struct Tile {
    of: usize,
    last: bool,
    at: f64,
    /// The figure it was compared by, placed.
    figure: Option<Vec<f32>>,
}

/// The sheet: a row for each of `rows`, its heading and then each end's
/// frame in colour from the move's video, cut to the area it was
/// compared over, the figure it was compared by when there is one, and
/// the move's name and which end under them.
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
    // A figure is drawn twice its size.
    let figure = if rows.iter().any(|r| r.1.iter().any(|t| t.figure.is_some())) {
        2 * measure::PLACED as u32 + PAD
    } else {
        0
    };
    let high_tile = HIGH + figure;
    let lines = |tiles: usize| tiles.div_ceil(COLS).max(1) as u32;
    let most = rows.iter().map(|r| r.1.len()).max().unwrap_or(1);
    let high: u32 = rows
        .iter()
        .map(|r| PAD + LINE + lines(r.1.len()) * (high_tile + 2 * LINE + PAD))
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
            let y = y0 + (k / COLS) as u32 * (high_tile + 2 * LINE + PAD);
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
                .take(WIDE as usize / 6 - 1)
                .collect();
            if let Some(placed) = &t.figure {
                let (side, fx) = (
                    measure::PLACED as u32,
                    x0 + (WIDE - 2 * measure::PLACED as u32) / 2,
                );
                for py in 0..2 * side {
                    for px in 0..2 * side {
                        let v = placed[(py / 2 * side + px / 2) as usize].clamp(0.0, 1.0);
                        let c = (40.0 + 215.0 * v) as u8;
                        img.set(fx + px, y + HIGH + PAD + py, [c, c, c, 255]);
                    }
                }
            }
            letters(&mut img, x0, y + high_tile + 2, &name);
            let which = if t.last { "END" } else { "START" };
            letters(&mut img, x0, y + high_tile + 2 + LINE, which);
        }
        y0 += lines(tiles.len()) * (high_tile + 2 * LINE + PAD);
    }
    fs::write(out, img.png()).with_context(|| format!("writing {}", out.display()))
}
