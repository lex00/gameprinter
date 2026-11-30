//! `gp theme look cut` (docs/theme-kit.md, "Cutting a returned picture"):
//! one picture an image model returned for a large-art theme, cut out of
//! its backdrop and shrunk to a picture's size, with its line in
//! theme/made-from.txt. Each theme maker had a script of their own for
//! this (Last Call's object16.py, build.py, objects.py and others); this
//! is the one they all were, on `gp theme fit`'s own code.
//!
//! | Step | What |
//! |---|---|
//! | Backdrop | Fit's ([`crate::theme_fit::clear_background`]): alpha, a flood from the edges over the key colors (magenta) with the key itself cleared wherever it is, or a flood from the edge over the edge's commonest color. With `--key`, every pixel near that color, inside the object too |
//! | Rim | An object pixel beside the cleared backdrop that is a mix of its neighbour and the backdrop's color is cleared too, three pixels deep |
//! | Objects | The opaque pixels' 8-connected parts; a part under a fiftieth of the largest is a speck and dropped. With `--each`, each part is an object, in reading order (rows, then left to right) |
//! | Mirror, lean | `--flip` mirrors it; `--lean K` moves each row K pixels a row right of the row below it (negative: left), the bottom row kept |
//! | Shrink | One scale both ways to fit the size, standing on the bottom, centered. Fit's area averaging ([`crate::theme_fit_large::footprint`]): a pixel is solid when half its area is the object and takes the mean of the object's pixels only. Lone pixels dropped |
//! | Record | `placed NAME...` in theme/made-from.txt of the theme OUT is in |
//! | Piece | With `--piece NAME`: the stage piece's file and its `stage_piece` line in art.txt, sized by `--size`, by `--class SCREEN:CLASS`'s largest group box of cells ([`group_size`]), or by the line (row cut-writes-stage-piece) |
//!
//! `--dry-run` says what it would write and writes nothing.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use gp_evidence::Paths;
use gp_present::art::ArtRules;
use gp_present::art::room::{self, Cells};
use gp_theme::pix::Rgba;
use serde_json::json;

use crate::Outcome;

/// The theme's rules, in its theme/ folder.
const ART_FILE: &str = "art.txt";
use crate::theme_fit::{clear_background, drop_lone, edge_color, near_color, opaque_box};
use crate::theme_fit_large::{MADE_FROM, MADE_FROM_FORMAT, footprint};

#[derive(Args)]
pub struct CutArgs {
    /// The returned picture (PNG).
    pub image: PathBuf,
    /// The picture to write (PNG). With --each, the N-th object goes to
    /// STEM-N.png beside it, or to NAME.png when --for names each object.
    /// With --piece it may be left out: the file the piece's `stage_piece`
    /// line names, else theme/pieces/NAME.png.
    pub out: Option<PathBuf>,
    /// The picture's size, WxH: the object is shrunk at one scale both
    /// ways to fit it, standing on its bottom, centered. With --piece it
    /// may be left out: --class's size, else the piece's line's W H.
    #[arg(long, value_name = "WxH")]
    pub size: Option<String>,
    /// The backdrop's color (RRGGBB, #RRGGBB, white or magenta): every
    /// pixel near it is cleared, inside the object too. Without it the
    /// backdrop is found as gp theme fit finds it (alpha, magenta, or a
    /// flood from the edge), and a color inside the object stays.
    #[arg(long, value_name = "COLOR")]
    pub key: Option<String>,
    /// Mirror the object left to right.
    #[arg(long)]
    pub flip: bool,
    /// Lean the object: each row K pixels right of the row below it
    /// (negative leans left), the bottom row kept. K may be a fraction.
    #[arg(
        long,
        value_name = "K",
        default_value_t = 0.0,
        allow_hyphen_values = true
    )]
    pub lean: f64,
    /// The picture is a sheet of several objects: cut each in turn, in
    /// reading order.
    #[arg(long)]
    pub each: bool,
    /// The game picture the cut stands for, for its `placed` line in
    /// made-from.txt (default: the written file's name without .png).
    /// With --each, one per object, in order. Repeatable.
    #[arg(long = "for", value_name = "NAME")]
    pub for_names: Vec<String>,
    /// The theme whose theme/made-from.txt takes the line (its folder or
    /// its theme/ folder; default: the nearest folder above OUT holding
    /// art.txt). Out of any theme, nothing is recorded.
    #[arg(long, value_name = "DIR")]
    pub theme: Option<PathBuf>,
    /// A stage piece of the theme, by name: the cut is that piece's
    /// picture, and its `stage_piece NAME FILE W H` line in theme/art.txt
    /// is set to the file and size (added after the last `stage_piece`
    /// line, else after the `stage` line). Nothing goes in made-from.txt:
    /// the line is the piece's record.
    #[arg(long, value_name = "NAME")]
    pub piece: Option<String>,
    /// SCREEN:CLASS, with --piece: the piece's size is the box of that
    /// class's largest group of cells on that screen, as the theme's `#+
    /// room` rules sort your own lift's cells (`gp theme look cells`
    /// shows them), in stage pixels: cells times a cell's board pixels
    /// times the `stage` line's scale. Needs --game.
    #[arg(long, value_name = "SCREEN:CLASS")]
    pub class: Option<String>,
    /// The game, for --class: its folder, or its name in the games
    /// checkout.
    #[arg(long)]
    pub game: Option<PathBuf>,
    /// Your ROM of the game, for --class (default: one under $GP_ROM_DIR
    /// the game accepts).
    #[arg(long)]
    pub rom: Option<PathBuf>,
    /// Say what would be written (each file, its size, the art.txt line)
    /// and write nothing.
    #[arg(long)]
    pub dry_run: bool,
}

/// What `--piece` writes: the piece's file and its `stage_piece` line.
struct PiecePlan {
    name: String,
    size: [u32; 2],
    /// The piece's file.
    file: PathBuf,
    /// Its `stage_piece` line, and art.txt with it set.
    line: String,
    art: PathBuf,
    text: String,
    /// Where the size came from, in words.
    from: String,
}

pub(crate) fn cut_cmd(a: &CutArgs, paths: &Paths) -> Result<Outcome> {
    let theme = match &a.theme {
        Some(t) if t.join("theme").is_dir() => Some(t.join("theme")),
        Some(t) => Some(t.clone()),
        None => a.out.as_deref().and_then(theme_above),
    };
    if a.class.is_some() && a.piece.is_none() {
        bail!("--class SCREEN:CLASS sizes a stage piece: give --piece NAME too");
    }
    let piece = match &a.piece {
        Some(name) => Some(piece_plan(a, name, theme.as_deref(), paths)?),
        None => None,
    };
    let size = match (&piece, &a.size) {
        (Some(p), _) => p.size,
        (None, Some(s)) => parse_size(s)?,
        (None, None) => bail!("give --size WxH, or --piece NAME (sized by its line or --class)"),
    };
    let out = match (&piece, &a.out) {
        (Some(p), _) => p.file.clone(),
        (None, Some(o)) => o.clone(),
        (None, None) => bail!("give the picture to write (OUT), or --piece NAME"),
    };
    let key = a.key.as_deref().map(parse_color).transpose()?;
    let img = Rgba::load(&a.image).map_err(anyhow::Error::msg)?;
    let parts = cut(&img, key, a.each);
    if parts.is_empty() {
        bail!(
            "{}: nothing is left once its backdrop is cleared",
            a.image.display()
        );
    }
    if !a.for_names.is_empty() && a.for_names.len() != parts.len() {
        bail!(
            "{} objects were cut and --for names {}: give one name per object",
            parts.len(),
            a.for_names.len()
        );
    }
    let dir = out.parent().map(Path::to_owned).unwrap_or_default();
    let stem = out
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "cut".into());
    let mut written = Vec::new();
    let mut names = Vec::new();
    for (i, part) in parts.into_iter().enumerate() {
        let mut part = part;
        if a.flip {
            part = flip(&part);
        }
        if a.lean != 0.0 {
            part = lean(&part, a.lean);
        }
        let small = shrink(&part, size);
        let file = match (a.each, a.for_names.get(i)) {
            (false, _) => out.clone(),
            (true, Some(n)) => dir.join(format!("{n}.png")),
            (true, None) => dir.join(format!("{stem}-{}.png", i + 1)),
        };
        if !a.dry_run {
            if !dir.as_os_str().is_empty() {
                fs::create_dir_all(&dir).with_context(|| format!("making {}", dir.display()))?;
            }
            fs::write(&file, small.png()).with_context(|| format!("writing {}", file.display()))?;
        }
        names.push(a.for_names.get(i).cloned().unwrap_or_else(|| {
            file.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        }));
        written.push(file);
    }
    let mut msg = format!(
        "{} {} to {}x{}: {}",
        if a.dry_run {
            "dry run, nothing written: would cut"
        } else {
            "cut"
        },
        a.image.display(),
        size[0],
        size[1],
        written
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(", ")
    );
    if let Some(p) = &piece {
        if !a.dry_run {
            fs::write(&p.art, &p.text).with_context(|| format!("writing {}", p.art.display()))?;
        }
        let _ = write!(
            msg,
            "\nits size from {}\n`{}` in {}",
            p.from,
            p.line,
            p.art.display()
        );
        return Ok(Outcome::ok(
            json!({
                "written": if a.dry_run { json!([]) } else { json!(written) },
                "would_write": if a.dry_run { json!(written) } else { json!([]) },
                "dry_run": a.dry_run,
                "size": size,
                "piece": {"name": p.name, "line": p.line, "art": p.art, "from": p.from},
                "made_from": null,
            }),
            msg,
        ));
    }
    let record = match &theme {
        Some(_) if a.dry_run => {
            let _ = write!(msg, "\nwould add `placed {}`", names.join(" "));
            None
        }
        Some(t) => {
            add_placed(t, &names)?;
            let _ = write!(
                msg,
                "\n`placed {}` in {}",
                names.join(" "),
                t.join(MADE_FROM).display()
            );
            Some(t.join(MADE_FROM))
        }
        None => {
            let _ = write!(
                msg,
                "\nnothing recorded: {} is in no theme folder (none above it holds art.txt; give --theme)",
                out.display()
            );
            None
        }
    };
    let (written, would): (Vec<PathBuf>, Vec<PathBuf>) = if a.dry_run {
        (Vec::new(), written)
    } else {
        (written, Vec::new())
    };
    Ok(Outcome::ok(
        json!({
            "written": written,
            "would_write": would,
            "dry_run": a.dry_run,
            "names": names,
            "size": size,
            "made_from": record,
        }),
        msg,
    ))
}

/// The piece `name`'s file, size and `stage_piece` line in the theme's
/// art.txt, from --out, --size, --class and the line it has.
fn piece_plan(a: &CutArgs, name: &str, theme: Option<&Path>, paths: &Paths) -> Result<PiecePlan> {
    if a.each {
        bail!("--piece {name} cuts one picture; --each is for a sheet of several");
    }
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
    {
        bail!("--piece {name}: a piece's name is lowercase letters, digits, - and _");
    }
    let theme = theme.ok_or_else(|| {
        anyhow!("--piece {name}: give --theme DIR, the theme whose art.txt has the stage")
    })?;
    let art = theme.join(ART_FILE);
    let text =
        fs::read_to_string(&art).with_context(|| format!("--piece {name}: {}", art.display()))?;
    let rules = ArtRules::read(&text).map_err(|e| anyhow!("{}: {e}", art.display()))?;
    let stage = rules.stage.as_ref().ok_or_else(|| {
        anyhow!(
            "{}: no `stage` line, and a stage piece is drawn at the stage's scale: add `stage SCALE R G B R G B` first",
            art.display()
        )
    })?;
    let had = stage.pieces.iter().find(|(n, ..)| n == name);
    let rel = match (&a.out, had) {
        (Some(o), _) => inside_theme(theme, o)?,
        (None, Some((_, f, _))) => f.clone(),
        (None, None) => format!("pieces/{name}.png"),
    };
    let (size, from) = match (&a.size, &a.class, had) {
        (Some(_), Some(_), _) => bail!("give --size or --class, not both"),
        (Some(s), None, _) => (parse_size(s)?, "--size".to_owned()),
        (None, Some(spec), _) => {
            let (screen, class) = spec
                .split_once(':')
                .filter(|(s, c)| !s.is_empty() && !c.is_empty())
                .ok_or_else(|| anyhow!("--class {spec}: give it as SCREEN:CLASS"))?;
            let game = a.game.as_deref().ok_or_else(|| {
                anyhow!("--class {spec}: give --game GAME, the game whose screen it is")
            })?;
            let (cells, set) =
                crate::theme_look::screen_cells(game, screen, a.rom.as_deref(), paths)?;
            group_size(&rules, &cells, set.as_deref(), screen, class, stage.scale)?
        }
        (None, None, Some((_, _, s))) => (
            [
                u32::try_from(s[0]).unwrap_or(1).max(1),
                u32::try_from(s[1]).unwrap_or(1).max(1),
            ],
            "its stage_piece line".to_owned(),
        ),
        (None, None, None) => bail!(
            "--piece {name}: {} has no `stage_piece {name}` line to take a size from; give --size WxH or --class SCREEN:CLASS",
            art.display()
        ),
    };
    let line = format!("stage_piece {name} {rel} {} {}", size[0], size[1]);
    let new = set_piece_line(&text, name, &line);
    ArtRules::read(&new).map_err(|e| anyhow!("{} with `{line}`: {e}", art.display()))?;
    Ok(PiecePlan {
        name: name.to_owned(),
        size,
        file: theme.join(&rel),
        line,
        art,
        text: new,
        from,
    })
}

/// The box of class `class`'s largest group of cells (the first of the
/// largest) on `screen`, by the theme's room rules for it, in stage
/// pixels at `scale`, and where it is in words.
fn group_size(
    rules: &ArtRules,
    cells: &Cells,
    set: Option<&str>,
    screen: &str,
    class: &str,
    scale: i64,
) -> Result<([u32; 2], String)> {
    let rr = rules
        .rooms
        .iter()
        .find(|r| r.holds_set(set) && r.screens.iter().any(|s| s == screen))
        .ok_or_else(|| {
            anyhow!("--class {screen}:{class}: no `#+ room` line of the theme names {screen} for this lift, so it has no classes")
        })?;
    let k = rr
        .classes
        .iter()
        .position(|c| c.name == class)
        .ok_or_else(|| {
            let names: Vec<&str> = rr.classes.iter().map(|c| c.name.as_str()).collect();
            anyhow!(
                "--class {screen}:{class}: the room of {screen} has no class {class}; its classes are {}",
                names.join(", ")
            )
        })?;
    let grid = &room::classify(rr, cells)[k];
    let boxes = room::groups(grid, cells.cols, cells.rows);
    let area = |b: &[usize; 4]| (b[2] - b[0]) * (b[3] - b[1]);
    let Some(b) = boxes
        .iter()
        .fold(None, |best: Option<&[usize; 4]>, b| match best {
            Some(x) if area(x) >= area(b) => Some(x),
            _ => Some(b),
        })
    else {
        bail!("--class {screen}:{class}: the class takes no cell of {screen}");
    };
    let side = cells.size * scale;
    let (cw, ch) = (b[2] - b[0], b[3] - b[1]);
    let px = |n: usize| u32::try_from(n as i64 * side).unwrap_or(u32::MAX).max(1);
    let mut from = format!(
        "the box of {class}'s largest group on {screen}: {cw} by {ch} cells from column {}, row {}, a cell {side} stage pixels",
        b[0], b[1]
    );
    if boxes.len() > 1 {
        let others: Vec<String> = boxes
            .iter()
            .filter(|x| !std::ptr::eq(*x, b))
            .map(|x| format!("{}x{}", x[2] - x[0], x[3] - x[1]))
            .collect();
        let _ = write!(from, "; its other groups are {} cells", others.join(", "));
    }
    Ok(([px(cw), px(ch)], from))
}

/// `text` (an art.txt) with `line` in place of piece `name`'s
/// `stage_piece` line, or after the last `stage_piece` line, or after the
/// `stage` line.
fn set_piece_line(text: &str, name: &str, line: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let first = |l: &str| l.split_whitespace().next().map(str::to_owned);
    let own = lines.iter().position(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        w.first() == Some(&"stage_piece") && w.get(1) == Some(&name)
    });
    match own {
        Some(i) => lines[i] = line.to_owned(),
        None => {
            let after = lines
                .iter()
                .rposition(|l| first(l).as_deref() == Some("stage_piece"))
                .or_else(|| {
                    lines
                        .iter()
                        .position(|l| first(l).as_deref() == Some("stage"))
                });
            let at = after.map_or(lines.len(), |i| i + 1);
            lines.insert(at, line.to_owned());
        }
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

/// `out`'s path inside the theme/ folder `theme`, with `/` between its
/// parts; refused outside it.
fn inside_theme(theme: &Path, out: &Path) -> Result<String> {
    let t = whole(theme);
    let o = whole(out);
    let rel = o.strip_prefix(&t).map_err(|_| {
        anyhow!(
            "{} isn't inside the theme's {}: a stage piece's file is under theme/",
            out.display(),
            theme.display()
        )
    })?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.is_empty() {
        bail!(
            "{}: name the piece's file, as pieces/NAME.png",
            out.display()
        );
    }
    Ok(parts.join("/"))
}

/// A path made whole: its longest existing part canonical, the rest
/// joined on.
fn whole(p: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = p;
    loop {
        if let Ok(c) = fs::canonicalize(at) {
            return rest.iter().rev().fold(c, |acc: PathBuf, n| acc.join(n));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(n)) => {
                rest.push(n.to_owned());
                at = if parent.as_os_str().is_empty() {
                    Path::new(".")
                } else {
                    parent
                };
            }
            _ => return p.to_owned(),
        }
    }
}

/// `WxH`.
fn parse_size(s: &str) -> Result<[u32; 2]> {
    let (w, h) = s
        .split_once(['x', 'X'])
        .with_context(|| format!("--size {s}: give it as WxH, such as 32x48"))?;
    let (w, h): (u32, u32) = (
        w.trim().parse().with_context(|| format!("--size {s}"))?,
        h.trim().parse().with_context(|| format!("--size {s}"))?,
    );
    if w == 0 || h == 0 {
        bail!("--size {s}: both sides are at least 1");
    }
    Ok([w, h])
}

/// `RRGGBB`, `#RRGGBB`, `white` or `magenta`.
fn parse_color(s: &str) -> Result<[u8; 3]> {
    match s.to_ascii_lowercase().as_str() {
        "white" => return Ok([255, 255, 255]),
        "magenta" => return Ok([255, 0, 255]),
        _ => {}
    }
    let h = s.trim_start_matches('#');
    if h.len() != 6 || !h.chars().all(|c| c.is_ascii_hexdigit()) {
        bail!("--key {s}: give it as RRGGBB, #RRGGBB, white or magenta");
    }
    let b = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    Ok([b(0), b(2), b(4)])
}

/// The picture's objects, each cropped to its outline, with the backdrop
/// and its rim cleared: one, or with `each` every part in reading order.
fn cut(img: &Rgba, key: Option<[u8; 3]>, each: bool) -> Vec<Rgba> {
    let (mut clear, bg) = match key {
        Some(k) => {
            let mut out = img.clone();
            for p in &mut out.pixels {
                if near_color(*p, k, 48) {
                    *p = [0; 4];
                } else {
                    p[3] = 255;
                }
            }
            (out, Some(k))
        }
        None => {
            let alpha = img.pixels.iter().any(|p| p[3] < 128);
            (
                clear_background(img),
                if alpha { None } else { edge_color(img) },
            )
        }
    };
    if let Some(bg) = bg {
        strip_rim(&mut clear, bg);
    }
    let parts = parts(&clear);
    let Some(largest) = parts.iter().map(Vec::len).max() else {
        return Vec::new();
    };
    let kept: Vec<Vec<(u32, u32)>> = parts
        .into_iter()
        .filter(|p| p.len() * 50 >= largest)
        .collect();
    let groups: Vec<Vec<(u32, u32)>> = if each {
        reading_order(kept)
    } else {
        vec![kept.into_iter().flatten().collect()]
    };
    groups.iter().map(|g| crop(&clear, g)).collect()
}

/// Clears the object pixels beside the backdrop that are a mix of their
/// own neighbour's color and the backdrop's (the soft edge a model paints
/// over a flat backdrop), up to three pixels deep.
pub(crate) fn strip_rim(img: &mut Rgba, bg: [u8; 3]) {
    let solid =
        |img: &Rgba, x: i64, y: i64| x >= 0 && y >= 0 && img.get(x as u32, y as u32)[3] >= 128;
    for _ in 0..3 {
        let mut gone = Vec::new();
        for y in 0..img.height {
            for x in 0..img.width {
                let p = img.get(x, y);
                let (xi, yi) = (i64::from(x), i64::from(y));
                if p[3] < 128 {
                    continue;
                }
                let beside_clear = [(-1, 0), (1, 0), (0, -1), (0, 1)]
                    .iter()
                    .any(|(dx, dy)| !solid(img, xi + dx, yi + dy));
                if !beside_clear {
                    continue;
                }
                // The neighbour least like the backdrop: the object's own
                // color this pixel would be a mix of.
                let mut q = p;
                let mut far = dist2(p, bg);
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if solid(img, xi + dx, yi + dy) {
                            let n = img.get((xi + dx) as u32, (yi + dy) as u32);
                            if dist2(n, bg) > far {
                                far = dist2(n, bg);
                                q = n;
                            }
                        }
                    }
                }
                if near_color(p, bg, 64) || mixed(p, q, bg) {
                    gone.push((x, y));
                }
            }
        }
        if gone.is_empty() {
            break;
        }
        for (x, y) in gone {
            img.set(x, y, [0; 4]);
        }
    }
}

fn dist2(p: [u8; 4], c: [u8; 3]) -> i32 {
    (0..3)
        .map(|k| (i32::from(p[k]) - i32::from(c[k])).pow(2))
        .sum()
}

/// Whether `p` lies on the way from `q` to the backdrop `bg`, a fifth of
/// the way or more.
fn mixed(p: [u8; 4], q: [u8; 4], bg: [u8; 3]) -> bool {
    let v: [f64; 3] = [0, 1, 2].map(|k| f64::from(bg[k]) - f64::from(q[k]));
    let d: [f64; 3] = [0, 1, 2].map(|k| f64::from(p[k]) - f64::from(q[k]));
    let l2: f64 = v.iter().map(|c| c * c).sum();
    if l2 < 40.0 * 40.0 {
        return false;
    }
    let t = (0..3).map(|k| v[k] * d[k]).sum::<f64>() / l2;
    let off: f64 = (0..3)
        .map(|k| (d[k] - t * v[k]).powi(2))
        .sum::<f64>()
        .sqrt();
    (0.2..=1.1).contains(&t) && off < 24.0
}

/// The opaque pixels' 8-connected parts.
fn parts(img: &Rgba) -> Vec<Vec<(u32, u32)>> {
    let (w, h) = (img.width, img.height);
    let mut seen = vec![false; (w * h) as usize];
    let mut out = Vec::new();
    for y0 in 0..h {
        for x0 in 0..w {
            let i0 = (y0 * w + x0) as usize;
            if seen[i0] || img.get(x0, y0)[3] < 128 {
                continue;
            }
            seen[i0] = true;
            let mut part = Vec::new();
            let mut stack = vec![(x0, y0)];
            while let Some((x, y)) = stack.pop() {
                part.push((x, y));
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (nx, ny) = (i64::from(x) + dx, i64::from(y) + dy);
                        if nx < 0 || ny < 0 || nx >= i64::from(w) || ny >= i64::from(h) {
                            continue;
                        }
                        let (nx, ny) = (nx as u32, ny as u32);
                        let i = (ny * w + nx) as usize;
                        if !seen[i] && img.get(nx, ny)[3] >= 128 {
                            seen[i] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }
            out.push(part);
        }
    }
    out
}

/// A part's box, `[x0, y0, x1, y1)`.
fn box_of(part: &[(u32, u32)]) -> [u32; 4] {
    part.iter().fold([u32::MAX, u32::MAX, 0, 0], |b, &(x, y)| {
        [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)]
    })
}

/// An object's pixels, by place.
type Part = Vec<(u32, u32)>;

/// Parts in reading order: a row is the parts whose rows overlap the
/// first one's, top to bottom, each row left to right.
fn reading_order(parts: Vec<Part>) -> Vec<Part> {
    let mut left: Vec<([u32; 4], Part)> = parts.into_iter().map(|p| (box_of(&p), p)).collect();
    left.sort_by_key(|(b, _)| (b[1], b[0]));
    let mut out = Vec::new();
    while !left.is_empty() {
        let top = left[0].0;
        let (mut row, rest): (Vec<_>, Vec<_>) = left.into_iter().partition(|(b, _)| b[1] < top[3]);
        row.sort_by_key(|(b, _)| b[0]);
        out.extend(row.into_iter().map(|(_, p)| p));
        left = rest;
    }
    out
}

/// The pixels of a part, alone, cropped to their box.
fn crop(img: &Rgba, part: &[(u32, u32)]) -> Rgba {
    let b = box_of(part);
    let mut out = Rgba::new(b[2] - b[0], b[3] - b[1]);
    for &(x, y) in part {
        out.set(x - b[0], y - b[1], img.get(x, y));
    }
    out
}

/// Mirrored left to right.
fn flip(img: &Rgba) -> Rgba {
    let mut out = Rgba::new(img.width, img.height);
    for y in 0..img.height {
        for x in 0..img.width {
            out.set(img.width - 1 - x, y, img.get(x, y));
        }
    }
    out
}

/// Each row moved `k` pixels a row right of the row below it, the bottom
/// row kept, on a canvas wide enough for all of it.
fn lean(img: &Rgba, k: f64) -> Rgba {
    let h = img.height;
    if h == 0 {
        return img.clone();
    }
    let reach = k * f64::from(h - 1);
    let extra = reach.abs().ceil() as u32;
    let base = if k < 0.0 { reach.abs() } else { 0.0 };
    let mut out = Rgba::new(img.width + extra, h);
    for y in 0..h {
        let shift = (base + k * f64::from(h - 1 - y)).round() as u32;
        for x in 0..img.width {
            out.set(x + shift, y, img.get(x, y));
        }
    }
    let Some(b) = opaque_box(&out) else {
        return out;
    };
    let whole: Vec<(u32, u32)> = (b[1]..b[3])
        .flat_map(|y| (b[0]..b[2]).map(move |x| (x, y)))
        .collect();
    crop(&out, &whole)
}

/// The object shrunk at one scale both ways to fit `size`, standing on
/// the bottom, centered, by fit's area averaging; lone pixels dropped.
fn shrink(obj: &Rgba, size: [u32; 2]) -> Rgba {
    let [w, h] = size;
    let mut out = Rgba::new(w, h);
    if obj.width == 0 || obj.height == 0 {
        return out;
    }
    // Object pixels per output pixel.
    let f = (f64::from(obj.width) / f64::from(w)).max(f64::from(obj.height) / f64::from(h));
    let (ow, oh) = (f64::from(obj.width) / f, f64::from(obj.height) / f);
    let (ox, oy) = ((f64::from(w) - ow) / 2.0, f64::from(h) - oh);
    for y in 0..h {
        for x in 0..w {
            let (sx, sy) = ((f64::from(x) - ox) * f, (f64::from(y) - oy) * f);
            if let Some(p) = footprint(obj, sx, sy, f) {
                out.set(x, y, p);
            }
        }
    }
    drop_lone(&mut out);
    out
}

/// The theme/ folder above `out`: the nearest folder holding art.txt.
fn theme_above(out: &Path) -> Option<PathBuf> {
    let start = out.parent()?;
    let start = fs::canonicalize(start).unwrap_or_else(|_| start.to_owned());
    start
        .ancestors()
        .find(|d| d.join("art.txt").is_file())
        .map(Path::to_owned)
}

/// `placed NAME...` in `theme`/made-from.txt, each name taken off any
/// line that named it before (a game picture has one source).
fn add_placed(theme: &Path, names: &[String]) -> Result<()> {
    let path = theme.join(MADE_FROM);
    let new: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    let mut text = format!("{MADE_FROM_FORMAT}\n");
    if let Ok(t) = fs::read_to_string(&path) {
        let mut lines = t.lines();
        if lines.next().map(str::trim) != Some(MADE_FROM_FORMAT) {
            bail!(
                "{}: its first line isn't `{MADE_FROM_FORMAT}`, so it isn't changed",
                path.display()
            );
        }
        for l in lines {
            let w: Vec<&str> = l.split_whitespace().collect();
            let at = match w.first() {
                Some(&"cell") => 3,
                Some(&"picture" | &"fit") => 2,
                Some(&"placed" | &"hand") => 1,
                _ => {
                    let _ = writeln!(text, "{l}");
                    continue;
                }
            };
            let rest: Vec<&str> = w
                .iter()
                .skip(at)
                .copied()
                .filter(|n| !new.contains(n))
                .collect();
            if rest.len() == w.len().saturating_sub(at) {
                let _ = writeln!(text, "{l}");
            } else if !rest.is_empty() {
                let _ = writeln!(text, "{} {}", w[..at].join(" "), rest.join(" "));
            }
        }
    }
    let _ = writeln!(text, "placed {}", names.join(" "));
    fs::write(&path, text).with_context(|| format!("writing {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: [u8; 4] = [30, 140, 60, 255];

    /// A 200 by 130 picture on a flat `bg`, a 100 by 60 green object at
    /// (50, 40) with a soft edge two pixels deep (two thirds and one third
    /// of the way to the backdrop), and a 10 by 10 square of backdrop in
    /// its middle.
    fn returned(bg: [u8; 3]) -> Rgba {
        let mix = |t: f64| {
            let c = [0, 1, 2].map(|k| {
                (f64::from(GREEN[k]) + t * (f64::from(bg[k]) - f64::from(GREEN[k]))).round() as u8
            });
            [c[0], c[1], c[2], 255]
        };
        let mut img = Rgba::new(200, 130);
        img.pixels.fill([bg[0], bg[1], bg[2], 255]);
        for (d, t) in [(2u32, 2.0 / 3.0), (1, 1.0 / 3.0)] {
            for y in 40 - d..100 + d {
                for x in 50 - d..150 + d {
                    img.set(x, y, mix(t));
                }
            }
        }
        for y in 40..100 {
            for x in 50..150 {
                img.set(x, y, GREEN);
            }
        }
        for y in 65..75 {
            for x in 95..105 {
                img.set(x, y, [bg[0], bg[1], bg[2], 255]);
            }
        }
        img
    }

    #[test]
    fn a_flat_backdrop_cut_comes_out_at_its_size_clear_and_rimless() {
        let d = tempfile::tempdir().unwrap();
        let theme = d.path().join("theme");
        fs::create_dir_all(theme.join("art")).unwrap();
        fs::write(theme.join("art.txt"), "gp-art 1\n").unwrap();
        let paths = no_paths(d.path());
        // White, found by the flood from the edge; magenta, as fit's key
        // color; and a tan backdrop named with --key.
        for (bg, key, pocket_clear) in [
            ([255, 255, 255], None, false),
            ([255, 0, 255], None, true),
            ([200, 170, 120], Some("c8aa78"), true),
        ] {
            let src = d.path().join("returned.png");
            fs::write(&src, returned(bg).png()).unwrap();
            let out = theme.join("art/sprite-mug-4d.png");
            let a = CutArgs {
                image: src,
                out: Some(out.clone()),
                size: Some("20x12".into()),
                key: key.map(str::to_owned),
                flip: false,
                lean: 0.0,
                each: false,
                for_names: Vec::new(),
                theme: None,
                piece: None,
                class: None,
                game: None,
                rom: None,
                dry_run: false,
            };
            cut_cmd(&a, &paths).unwrap();
            let img = Rgba::load(&out).unwrap();
            assert_eq!((img.width, img.height), (20, 12), "{bg:?}");
            // The object at the asked size: the soft edge gone, so the
            // 100 by 60 object fills 20 by 12 at a fifth.
            assert_eq!(opaque_box(&img), Some([0, 0, 20, 12]), "{bg:?}");
            for y in 0..12 {
                for x in 0..20 {
                    let p = img.get(x, y);
                    let pocket = (9..11).contains(&x) && (5..7).contains(&y);
                    if pocket && pocket_clear {
                        assert_eq!(p[3], 0, "{bg:?} at {x},{y}");
                    } else if !pocket {
                        // Only the object's own color, none of the
                        // backdrop's mixed into a rim.
                        assert_eq!(p, GREEN, "{bg:?} at {x},{y}");
                    }
                }
            }
            let rec = fs::read_to_string(theme.join(MADE_FROM)).unwrap();
            assert_eq!(rec, "gp-made-from 1\nplaced sprite-mug-4d\n", "{bg:?}");
        }
        // Outside a theme the picture is written and nothing recorded.
        let src = d.path().join("returned.png");
        let a = CutArgs {
            image: src,
            out: Some(d.path().join("loose/cut.png")),
            size: Some("10x6".into()),
            key: None,
            flip: false,
            lean: 0.0,
            each: false,
            for_names: Vec::new(),
            theme: None,
            piece: None,
            class: None,
            game: None,
            rom: None,
            dry_run: false,
        };
        let o = cut_cmd(&a, &paths).unwrap();
        assert!(o.json["made_from"].is_null(), "{}", o.json);
        assert!(d.path().join("loose/cut.png").is_file());
    }

    #[test]
    fn a_sheet_cuts_each_object_in_reading_order_and_records_its_names() {
        let d = tempfile::tempdir().unwrap();
        let theme = d.path().join("theme");
        fs::create_dir_all(theme.join("art")).unwrap();
        fs::write(theme.join("art.txt"), "gp-art 1\n").unwrap();
        fs::write(
            theme.join(MADE_FROM),
            "gp-made-from 1\n# mine\nplaced sprite-glass sprite-old\n",
        )
        .unwrap();
        // Two objects on white, the right one higher (one row), and a
        // speck that is dropped.
        let mut img = Rgba::new(120, 60);
        img.pixels.fill([255, 255, 255, 255]);
        for y in 20..50 {
            for x in 10..40 {
                img.set(x, y, [200, 0, 0, 255]);
            }
        }
        for y in 10..40 {
            for x in 70..100 {
                img.set(x, y, [0, 0, 200, 255]);
            }
        }
        img.set(60, 55, [0, 0, 0, 255]);
        let src = d.path().join("sheet.png");
        fs::write(&src, img.png()).unwrap();
        let paths = no_paths(d.path());
        let a = CutArgs {
            image: src,
            out: Some(theme.join("art/x.png")),
            size: Some("6x6".into()),
            key: None,
            flip: false,
            lean: 0.0,
            each: true,
            for_names: vec!["sprite-mug".into(), "sprite-glass".into()],
            theme: None,
            piece: None,
            class: None,
            game: None,
            rom: None,
            dry_run: false,
        };
        cut_cmd(&a, &paths).unwrap();
        let mug = Rgba::load(&theme.join("art/sprite-mug.png")).unwrap();
        let glass = Rgba::load(&theme.join("art/sprite-glass.png")).unwrap();
        assert_eq!(mug.get(3, 3), [200, 0, 0, 255]);
        assert_eq!(glass.get(3, 3), [0, 0, 200, 255]);
        let rec = fs::read_to_string(theme.join(MADE_FROM)).unwrap();
        assert_eq!(
            rec,
            "gp-made-from 1\n# mine\nplaced sprite-old\nplaced sprite-mug sprite-glass\n"
        );
        // A name count that isn't the object count is refused.
        let a = CutArgs {
            for_names: vec!["one".into()],
            ..a
        };
        assert!(cut_cmd(&a, &paths).is_err());
    }

    /// A theme folder whose art.txt has a stage at scale 2, a `plank`
    /// piece and a room of `screen_bar` with a `shelf` class (tile 5).
    fn stage_theme(d: &Path) -> PathBuf {
        let theme = d.join("theme");
        fs::create_dir_all(&theme).unwrap();
        fs::write(
            theme.join(ART_FILE),
            "gp-art 1\nscale 2\nstage 2 40 30 60 20 16 30\nstage_piece plank pieces/plank.png 64 32\n#+ room screen_bar\n#+ room_cells shelf tile=5\n#+ room_box shelf plank\n",
        )
        .unwrap();
        theme
    }

    fn no_paths(d: &Path) -> Paths {
        Paths {
            home: d.join("home"),
            roms: d.join("roms"),
            ..Paths::from_env().unwrap()
        }
    }

    fn piece_args(src: PathBuf, theme: &Path, piece: &str) -> CutArgs {
        CutArgs {
            image: src,
            out: None,
            size: None,
            key: None,
            flip: false,
            lean: 0.0,
            each: false,
            for_names: Vec::new(),
            theme: Some(theme.to_owned()),
            piece: Some(piece.into()),
            class: None,
            game: None,
            rom: None,
            dry_run: false,
        }
    }

    #[test]
    fn a_class_sizes_its_piece_by_its_largest_group_box_in_stage_pixels() {
        let d = tempfile::tempdir().unwrap();
        let theme = stage_theme(d.path());
        let text = fs::read_to_string(theme.join(ART_FILE)).unwrap();
        let rules = ArtRules::read(&text).unwrap();
        // 8 by 4 cells of 16 board pixels: tile 5 in a group 3 wide and
        // 2 tall at column 1, row 1, and a lone cell at column 6, row 0.
        let mut cells = Cells {
            cols: 8,
            rows: 4,
            size: 16,
            cells: vec![gp_present::art::room::Cell::default(); 32],
        };
        for (c, r) in [(1, 1), (2, 1), (3, 1), (1, 2), (2, 2), (3, 2), (6, 0)] {
            cells.cells[r * 8 + c].tile = 5;
        }
        let (size, from) = group_size(&rules, &cells, None, "screen_bar", "shelf", 2).unwrap();
        // 3 by 2 cells of 16 board pixels at the stage's scale 2.
        assert_eq!(size, [96, 64], "{from}");
        assert!(from.contains("1x1"), "{from}");
        // A class the room hasn't got, and a screen no room names.
        let e = group_size(&rules, &cells, None, "screen_bar", "door", 2).unwrap_err();
        assert!(e.to_string().contains("its classes are shelf"), "{e}");
        assert!(group_size(&rules, &cells, None, "screen_yard", "shelf", 2).is_err());
        // A class that takes no cell.
        for c in &mut cells.cells {
            c.tile = 0;
        }
        assert!(group_size(&rules, &cells, None, "screen_bar", "shelf", 2).is_err());
    }

    #[test]
    fn a_piece_cut_says_what_it_would_write_then_writes_the_piece_and_its_line() {
        let d = tempfile::tempdir().unwrap();
        let theme = stage_theme(d.path());
        let paths = no_paths(d.path());
        let src = d.path().join("returned.png");
        fs::write(&src, returned([255, 255, 255]).png()).unwrap();
        let before = fs::read_to_string(theme.join(ART_FILE)).unwrap();
        // A new piece, sized by --size, in a dry run: nothing written.
        let a = CutArgs {
            size: Some("40x24".into()),
            dry_run: true,
            ..piece_args(src.clone(), &theme, "shelf")
        };
        let o = cut_cmd(&a, &paths).unwrap();
        assert!(!theme.join("pieces/shelf.png").exists());
        assert_eq!(fs::read_to_string(theme.join(ART_FILE)).unwrap(), before);
        assert_eq!(
            o.json["piece"]["line"],
            "stage_piece shelf pieces/shelf.png 40 24"
        );
        assert_eq!(o.json["written"], json!([]));
        assert_eq!(
            o.json["would_write"][0],
            json!(theme.join("pieces/shelf.png"))
        );
        // Then for real: the piece's file at that size, its line after
        // the last stage_piece line, and nothing in made-from.txt.
        let a = CutArgs {
            dry_run: false,
            ..a
        };
        cut_cmd(&a, &paths).unwrap();
        let img = Rgba::load(&theme.join("pieces/shelf.png")).unwrap();
        assert_eq!((img.width, img.height), (40, 24));
        let art = fs::read_to_string(theme.join(ART_FILE)).unwrap();
        assert!(
            art.contains(
                "stage_piece plank pieces/plank.png 64 32\nstage_piece shelf pieces/shelf.png 40 24\n#+ room screen_bar\n"
            ),
            "{art}"
        );
        assert!(!theme.join(MADE_FROM).exists());
        // A piece with a line and no size keeps its line's size and file.
        cut_cmd(&piece_args(src.clone(), &theme, "plank"), &paths).unwrap();
        let img = Rgba::load(&theme.join("pieces/plank.png")).unwrap();
        assert_eq!((img.width, img.height), (64, 32));
        assert_eq!(fs::read_to_string(theme.join(ART_FILE)).unwrap(), art);
        // A new size for it is set on its own line, its file kept.
        let a = CutArgs {
            size: Some("32x16".into()),
            ..piece_args(src.clone(), &theme, "plank")
        };
        cut_cmd(&a, &paths).unwrap();
        let art = fs::read_to_string(theme.join(ART_FILE)).unwrap();
        assert!(
            art.contains("stage_piece plank pieces/plank.png 32 16\n"),
            "{art}"
        );
        assert_eq!(art.matches("stage_piece plank").count(), 1, "{art}");
        // Refused: a new piece with nothing to size it; --class with no
        // --piece or no --game; --size and --class both; an OUT outside
        // the theme.
        assert!(cut_cmd(&piece_args(src.clone(), &theme, "sign"), &paths).is_err());
        let a = CutArgs {
            piece: None,
            out: Some(theme.join("art/x.png")),
            class: Some("screen_bar:shelf".into()),
            ..piece_args(src.clone(), &theme, "x")
        };
        assert!(cut_cmd(&a, &paths).is_err());
        let a = CutArgs {
            class: Some("screen_bar:shelf".into()),
            ..piece_args(src.clone(), &theme, "shelf")
        };
        let Err(e) = cut_cmd(&a, &paths) else {
            panic!("--class with no --game was cut");
        };
        assert!(e.to_string().contains("--game"), "{e}");
        let a = CutArgs {
            size: Some("8x8".into()),
            class: Some("screen_bar:shelf".into()),
            ..piece_args(src.clone(), &theme, "shelf")
        };
        assert!(cut_cmd(&a, &paths).is_err());
        let a = CutArgs {
            out: Some(d.path().join("elsewhere/shelf.png")),
            size: Some("8x8".into()),
            ..piece_args(src, &theme, "shelf")
        };
        assert!(cut_cmd(&a, &paths).is_err());
    }

    #[test]
    fn flip_mirrors_and_lean_moves_each_row_off_the_bottom() {
        // A column 1 wide, 5 tall, with a mark on its top left.
        let mut img = Rgba::new(2, 5);
        for y in 0..5 {
            img.set(0, y, GREEN);
        }
        img.set(1, 0, [9, 9, 9, 255]);
        let f = flip(&img);
        assert_eq!(f.get(1, 4), GREEN);
        assert_eq!(f.get(0, 0), [9, 9, 9, 255]);
        // Half a pixel a row: the top row (4 rows up) 2 pixels right.
        let l = lean(&img, 0.5);
        assert_eq!((l.width, l.height), (4, 5));
        assert_eq!(l.get(0, 4), GREEN);
        assert_eq!(l.get(2, 0), GREEN);
        assert_eq!(l.get(3, 0), [9, 9, 9, 255]);
        let l = lean(&img, -0.5);
        assert_eq!(l.get(2, 4), GREEN);
        assert_eq!(l.get(0, 0), GREEN);
        assert_eq!(parse_size("32x48").unwrap(), [32, 48]);
        assert!(parse_size("32").is_err());
        assert_eq!(parse_color("#FF00ff").unwrap(), [255, 0, 255]);
    }
}
