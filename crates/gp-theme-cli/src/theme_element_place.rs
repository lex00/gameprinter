//! An element's picture shown in place, for a person who judges it
//! (GitHub issue 139; docs/formats/element.md, "Shown with").
//!
//! A record's `[[shown_with]]` tables name the pictures an output is seen
//! with in the game: a handle on a barrel, a plate behind it. [`in_place`]
//! draws one picture of an output: the theme's file with those pictures on
//! the left and a candidate with the same pictures on the right, once at
//! the game's size and once enlarged, on a flat backdrop. The pose
//! editor's page shows it (`mechanic/elements.rs`) and `gp theme element
//! candidates --in-place FILE` writes the same picture, so an agent and a
//! person look at the same pixels. No script is run and no room is drawn:
//! the offsets are the record's, where a person can correct them.

use std::fs;
use std::path::Path;

use anyhow::{Result, anyhow, bail};
use gp_mcp::element::{self, Filter, Record, Source};
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::theme_element::Folders;
use crate::theme_ops;

/// The flat colour behind the pictures: a mid grey no theme's key colour
/// is.
pub(crate) const BACKDROP: [u8; 4] = [96, 96, 96, 255];
/// How many times the enlarged pair is larger than the game's size.
pub(crate) const ENLARGED: u32 = 4;
/// The space between the pictures and at the sheet's edge, in pixels.
const GAP: u32 = 4;

/// One picture an output is shown with, read from the theme.
pub struct Companion {
    pub picture: String,
    pub at: [i32; 2],
    pub over: bool,
    pub flip: bool,
    pub img: Rgba,
}

/// Where art.txt places an output that is a room piece: its
/// `stage_piece NAME FILE W H` line and the room rules that name the
/// piece.
#[derive(Debug, PartialEq, Eq)]
pub struct Placed {
    pub piece: String,
    pub size: [u32; 2],
    pub rules: Vec<String>,
}

/// The room piece `file` is, when a `stage_piece` line of the theme's
/// art.txt names it.
pub fn placed(theme: &Path, file: &str) -> Option<Placed> {
    let text = fs::read_to_string(theme.join("art.txt")).ok()?;
    let lines: Vec<Vec<&str>> = text
        .lines()
        .map(|l| l.split_whitespace().collect())
        .collect();
    let (piece, size) = lines.iter().find_map(|w| match w[..] {
        ["stage_piece", name, f, sw, sh, ..] if f == file => {
            Some((name.to_owned(), [sw.parse().ok()?, sh.parse().ok()?]))
        }
        _ => None,
    })?;
    // A rule names a piece alone, in a list (`a|b`) or with its frames
    // (`a:8`).
    let names = |w: &str| {
        w.split('|')
            .any(|x| x.split(':').next() == Some(piece.as_str()))
    };
    let rules = lines
        .iter()
        .filter(|w| {
            w.first() == Some(&"#+")
                && w.get(1)
                    .is_some_and(|k| k.starts_with("room_") || *k == "under")
                && w[2..].iter().any(|x| names(x))
        })
        .map(|w| w.join(" "))
        .collect();
    Some(Placed { piece, size, rules })
}

/// The pictures output `file` of `r` is shown with, each read from the
/// theme, and a line for each that could not be read: the rest is drawn
/// without it.
pub fn companions(theme: &Path, r: &Record, file: &str) -> (Vec<Companion>, Vec<String>) {
    let first = r.outputs.first().map_or("", |o| o.file.as_str());
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for w in &r.shown_with {
        let of = if w.output.is_empty() {
            first
        } else {
            &w.output
        };
        if of != file {
            continue;
        }
        if !crate::theme_element::inside(&w.picture) {
            missing.push(format!(
                "{} is not a file of the theme's folder, so it is not drawn",
                w.picture
            ));
            continue;
        }
        match Rgba::load(&theme.join(&w.picture)) {
            Ok(img) => found.push(Companion {
                picture: w.picture.clone(),
                at: w.at,
                over: w.over,
                flip: w.flip,
                img: if w.flip {
                    crate::theme_ops::flip(&img)
                } else {
                    img
                },
            }),
            Err(_) => missing.push(format!(
                "{} is not in the theme, so {file} is shown without it",
                w.picture
            )),
        }
    }
    (found, missing)
}

/// The flat backdrop, of a size.
fn ground(size: [u32; 2]) -> Rgba {
    let mut img = Rgba::new(size[0], size[1]);
    img.pixels.fill(BACKDROP);
    img
}

/// The box `[x, y, w, h]` that holds a piece of `size` at 0,0 and every
/// companion.
fn bounds(size: [u32; 2], with: &[Companion]) -> [i64; 4] {
    let (mut x0, mut y0) = (0i64, 0i64);
    let (mut x1, mut y1) = (i64::from(size[0]), i64::from(size[1]));
    for c in with {
        x0 = x0.min(i64::from(c.at[0]));
        y0 = y0.min(i64::from(c.at[1]));
        x1 = x1.max(i64::from(c.at[0]) + i64::from(c.img.width));
        y1 = y1.max(i64::from(c.at[1]) + i64::from(c.img.height));
    }
    [x0, y0, x1 - x0, y1 - y0]
}

/// A piece with its companions on the flat backdrop, in the box `b`: the
/// ones drawn under it, the piece, then the ones drawn over it, each in
/// the record's order.
fn scene(piece: &Rgba, with: &[Companion], b: [i64; 4]) -> Rgba {
    let size = [b[2] as u32, b[3] as u32];
    let back = ground(size);
    let off = |at: [i32; 2]| [at[0] - b[0] as i32, at[1] - b[1] as i32];
    let mut layers: Vec<(&Rgba, [i32; 2], bool)> = vec![(&back, [0, 0], false)];
    layers.extend(
        with.iter()
            .filter(|c| !c.over)
            .map(|c| (&c.img, off(c.at), false)),
    );
    layers.push((piece, off([0, 0]), false));
    layers.extend(
        with.iter()
            .filter(|c| c.over)
            .map(|c| (&c.img, off(c.at), false)),
    );
    theme_ops::compose(size, &layers)
}

/// The sheet: the pieces given, each with the same companions, side by
/// side at the game's size, and under them the same pair [`ENLARGED`]
/// times larger, on the flat backdrop. Every piece is drawn in one box, so
/// the old and the new stand at the same place. At least one piece.
pub(crate) fn sheet(pieces: &[&Rgba], with: &[Companion]) -> Rgba {
    let widest = [
        pieces.iter().map(|p| p.width).max().unwrap_or(1),
        pieces.iter().map(|p| p.height).max().unwrap_or(1),
    ];
    let b = bounds(widest, with);
    let (w, h) = (b[2] as u32, b[3] as u32);
    let n = pieces.len().max(1) as u32;
    let size = [
        GAP + n * (w * ENLARGED + GAP),
        GAP + h + GAP + h * ENLARGED + GAP,
    ];
    let back = ground(size);
    let scenes: Vec<Rgba> = pieces.iter().map(|p| scene(p, with, b)).collect();
    let large: Vec<Rgba> = scenes
        .iter()
        .map(|s| theme_ops::scale(s, [w * ENLARGED, h * ENLARGED], Filter::Nearest))
        .collect();
    let mut layers: Vec<(&Rgba, [i32; 2], bool)> = vec![(&back, [0, 0], false)];
    for (i, (s, l)) in scenes.iter().zip(&large).enumerate() {
        let x = (GAP + i as u32 * (w * ENLARGED + GAP)) as i32;
        layers.push((s, [x, GAP as i32], false));
        layers.push((l, [x, (GAP + h + GAP) as i32], false));
    }
    theme_ops::compose(size, &layers)
}

/// What [`in_place`] drew.
pub struct InPlace {
    pub picture: Rgba,
    /// `{element, output, shipped, candidate, shown_with, missing, placed,
    /// enlarged}`.
    pub json: Value,
    /// The same in lines.
    pub text: String,
}

/// One output of element `id` in place: the theme's file with the
/// pictures its record shows it with, and beside it `candidate` (a
/// sha256's start or `rN`, of a prompt record) built by the record's
/// steps as they are, with the same pictures. `output` is the file, the
/// record's first when not given. A room piece is drawn at the size its
/// `stage_piece` line gives. A picture that is not there is said in
/// `missing` and the rest is drawn. Nothing is written.
pub(crate) fn in_place(
    f: &Folders,
    id: &str,
    output: Option<&str>,
    candidate: Option<&str>,
) -> Result<InPlace> {
    in_place_with(f, id, output, candidate, None)
}

/// [`in_place`] with the game's own picture of the output drawn first,
/// at the piece's size and with the same companions: where the game's
/// art has the thing a companion meets (a tap's mark on a barrel's end)
/// is seen against the theme's and the candidate's. The page gives it
/// from the run folder; it is never read from or written to a repo.
pub fn in_place_with(
    f: &Folders,
    id: &str,
    output: Option<&str>,
    candidate: Option<&str>,
    original: Option<Rgba>,
) -> Result<InPlace> {
    let r = element::read(&f.src, id).map_err(|e| anyhow!("{e}"))?;
    let file = match output {
        Some(o) if r.outputs.iter().any(|x| x.file == o) => o.to_owned(),
        Some(o) => bail!("element {id} writes no output {o}"),
        None => r
            .outputs
            .first()
            .map(|o| o.file.clone())
            .ok_or_else(|| anyhow!("element {id} has no output to show"))?,
    };
    let (with, mut missing) = companions(&f.theme, &r, &file);
    let place = placed(&f.theme, &file);
    // A room piece is seen at its line's size, whatever its file's is.
    let sized = |p: Rgba| match &place {
        Some(pl) if pl.size != [p.width, p.height] && pl.size[0] > 0 && pl.size[1] > 0 => {
            theme_ops::scale(&p, pl.size, Filter::Nearest)
        }
        _ => p,
    };
    let shipped = Rgba::load(&crate::theme_element::output_file(f, &file))
        .ok()
        .map(sized);
    if shipped.is_none() {
        missing.push(format!("the theme has no {file} yet"));
    }
    let mut new = None;
    if let Some(want) = candidate {
        if !matches!(r.source, Source::Prompt(_)) {
            bail!(
                "element {id} is a {} record: only a prompt record has candidates",
                r.source.kind()
            );
        }
        let all = element::candidates(&f.src, id);
        let c = crate::theme_element_item::candidate_named(&all, id, want)?;
        let kept = element::kept_path(&f.src, &c.sha256);
        let img = Rgba::load(&kept).map_err(|_| {
            anyhow!(
                "candidate r{}'s picture is gone: {} is not there",
                c.round,
                kept.display()
            )
        })?;
        let built = crate::theme_element_item::build_from(&r, &img, c.nudge.as_ref())
            .map_err(|e| anyhow!("candidate r{}: {e}", c.round))?;
        let pic = built
            .into_iter()
            .find(|(name, _)| *name == file)
            .map(|(_, p)| sized(p))
            .ok_or_else(|| anyhow!("candidate r{}: its steps made no {file}", c.round))?;
        new = Some((c.sha256.clone(), c.round, pic));
    }
    let original = original.map(sized);
    let pieces: Vec<&Rgba> = original
        .iter()
        .chain(shipped.iter())
        .chain(new.as_ref().map(|(_, _, p)| p))
        .collect();
    if pieces.is_empty() {
        bail!(
            "element {id}: the theme has no {file} and no candidate was named, so there is nothing to draw"
        );
    }
    let picture = sheet(&pieces, &with);
    let drawn: Vec<Value> = with
        .iter()
        .map(|c| json!({"picture": c.picture, "at": c.at, "over": c.over, "flip": c.flip}))
        .collect();
    let mut text = format!(
        "{id}: {file} in place, {}x{}: {}{}, at the game's size and {ENLARGED} times larger\n",
        picture.width,
        picture.height,
        match (&shipped, &new) {
            (Some(_), Some((sha, round, _))) => format!(
                "the theme's file on the left, candidate r{round} {} on the right",
                crate::theme_element::short(sha)
            ),
            (Some(_), None) => "the theme's file".to_owned(),
            (None, Some((sha, round, _))) =>
                format!("candidate r{round} {}", crate::theme_element::short(sha)),
            (None, None) => String::new(),
        },
        if with.is_empty() {
            String::new()
        } else {
            format!(
                ", each with {}",
                with.iter()
                    .map(|c| c.picture.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        }
    );
    if let Some(p) = &place {
        text.push_str(&format!(
            "  it is the room piece {}, {}x{} in the stage's pixels{}\n",
            p.piece,
            p.size[0],
            p.size[1],
            if p.rules.is_empty() {
                String::new()
            } else {
                format!(": {}", p.rules.join("; "))
            }
        ));
    }
    for m in &missing {
        text.push_str(&format!("  {m}\n"));
    }
    Ok(InPlace {
        json: json!({
            "element": id,
            "output": file,
            "shipped": shipped.is_some(),
            "candidate": new.as_ref().map(|(sha, _, _)| sha),
            "shown_with": drawn,
            "missing": missing,
            "placed": place.as_ref().map(|p| json!({"piece": p.piece, "size": p.size, "rules": p.rules})),
            "size": [picture.width, picture.height],
            "enlarged": ENLARGED,
        }),
        picture,
        text,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_mcp::element::{Candidate, Output, Prompt, ShownWith};

    const RED: [u8; 4] = [200, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 200, 255];
    const GREEN: [u8; 4] = [0, 160, 0, 255];
    const GOLD: [u8; 4] = [220, 180, 0, 255];

    fn flat(w: u32, h: u32, c: [u8; 4]) -> Rgba {
        let mut img = Rgba::new(w, h);
        img.pixels.fill(c);
        img
    }

    /// A made-up theme under `d`: a wall barrel 4 by 4 in red, a handle 2
    /// by 2 in gold drawn over it from 2 left and 1 down of its top left,
    /// and a plate 2 by 6 in green drawn under it. The barrel's prompt
    /// record has no step, so a candidate's output is its picture.
    fn made_up(d: &Path) -> Folders {
        let f = Folders {
            theme: d.join("theme"),
            src: d.join("src"),
        };
        fs::create_dir_all(f.theme.join("pieces")).unwrap();
        fs::write(
            f.theme.join("art.txt"),
            "gp-art 1\nstage 2 40 30 60 20 16 30\nstage_piece barrel pieces/wall-barrel.png 4 4\n#+ room 0\n#+ room_at tap barrel -6 2\n#+ room_fill wall plank\n",
        )
        .unwrap();
        fs::write(
            f.theme.join("pieces/wall-barrel.png"),
            flat(4, 4, RED).png(),
        )
        .unwrap();
        fs::write(f.theme.join("pieces/handle.png"), flat(2, 2, GOLD).png()).unwrap();
        fs::write(f.theme.join("pieces/plate.png"), flat(2, 6, GREEN).png()).unwrap();
        let r = Record {
            id: "wall-barrel".into(),
            scene: String::new(),
            note: String::new(),
            class: None,
            source: Source::Prompt(Prompt {
                model_version: String::new(),
                seed: None,
                model: "seedream5.5".into(),
                ratio: "1:1".into(),
                quality: "none".into(),
                prompt: "A barrel on a wall.".into(),
                call: element::UNKNOWN.into(),
                result: element::UNKNOWN.into(),
                own: Default::default(),
                layers: Vec::new(),
                references: Vec::new(),
                nudge: None,
            }),
            steps: Vec::new(),
            outputs: vec![Output {
                file: "pieces/wall-barrel.png".into(),
                from: element::SOURCE.into(),
                size: [4, 4],
                sha256: "0".repeat(64),
                feeds: vec!["stage_piece barrel".into()],
            }],
            shown_with: vec![
                ShownWith {
                    output: String::new(),
                    picture: "pieces/handle.png".into(),
                    at: [-2, 1],
                    over: true,
                    flip: false,
                },
                ShownWith {
                    output: "pieces/wall-barrel.png".into(),
                    picture: "pieces/plate.png".into(),
                    at: [3, -1],
                    over: false,
                    flip: false,
                },
            ],
            fit: None,
            approved: None,
            kept: None,
            turned_down: Vec::new(),
            hand: Vec::new(),
            optional: Default::default(),
        };
        assert_eq!(element::problems(&r), Vec::<String>::new());
        element::write(&f.src, &r).unwrap();
        f
    }

    /// One candidate of the barrel: a blue picture 4 by 4.
    fn candidate(f: &Folders) -> Candidate {
        element::add_candidate(
            &f.src,
            "wall-barrel",
            &flat(4, 4, BLUE).png(),
            Candidate {
                model: "seedream5.5".into(),
                credits: 2,
                prompt: "A barrel on a wall.".into(),
                ..Candidate::default()
            },
        )
        .unwrap()
    }

    /// The colour at a pixel of the game-size scene `n` (0 the left one),
    /// given from the scene's own top left.
    fn at(sheet: &Rgba, n: u32, w: u32, x: u32, y: u32) -> [u8; 4] {
        sheet.get(GAP + n * (w * ENLARGED + GAP) + x, GAP + y)
    }

    /// GitHub issue 139: a record with two companions, one over and one
    /// under, composes to the expected pixels for the shipped picture and
    /// for a candidate, at the game's size and enlarged.
    #[test]
    fn a_piece_is_drawn_with_its_companions_old_beside_new() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let c = candidate(&f);
        let v = in_place(&f, "wall-barrel", None, Some(&c.sha256[..8])).unwrap();
        // The box holds the barrel at 0,0 to 4,4, the handle at -2,1 and
        // the plate at 3,-1 to 5,5: 7 wide from -2 and 6 high from -1.
        let (w, h) = (7, 6);
        assert_eq!(
            [v.picture.width, v.picture.height],
            [
                GAP + 2 * (w * ENLARGED + GAP),
                GAP + h + GAP + h * ENLARGED + GAP
            ]
        );
        for (n, piece) in [(0, RED), (1, BLUE)] {
            let px = |x, y| at(&v.picture, n, w, x, y);
            // The backdrop, where nothing is.
            assert_eq!(px(0, 0), BACKDROP, "scene {n}");
            assert_eq!(px(3, 5), BACKDROP, "scene {n}");
            // The handle, left of the piece and over its first two columns.
            assert_eq!(px(0, 2), GOLD, "scene {n}");
            assert_eq!(px(1, 3), GOLD, "scene {n}");
            // The piece, at 2,1 of the box.
            assert_eq!(px(2, 1), piece, "scene {n}");
            assert_eq!(px(4, 4), piece, "scene {n}");
            // The plate is under the piece where they share a column, and
            // shows above, below and right of it.
            assert_eq!(px(5, 2), piece, "scene {n}");
            assert_eq!(px(5, 0), GREEN, "scene {n}");
            assert_eq!(px(5, 5), GREEN, "scene {n}");
            assert_eq!(px(6, 3), GREEN, "scene {n}");
            // The same scene enlarged, under it.
            let large = |x: u32, y: u32| {
                v.picture.get(
                    GAP + n * (w * ENLARGED + GAP) + x * ENLARGED + 1,
                    GAP + h + GAP + y * ENLARGED + 1,
                )
            };
            assert_eq!(large(0, 2), GOLD, "scene {n}");
            assert_eq!(large(3, 3), piece, "scene {n}");
            assert_eq!(large(6, 3), GREEN, "scene {n}");
            assert_eq!(large(0, 0), BACKDROP, "scene {n}");
        }
        assert_eq!(v.json["candidate"], json!(c.sha256));
        assert_eq!(v.json["missing"], json!([]));
        assert_eq!(
            v.json["placed"],
            json!({"piece": "barrel", "size": [4, 4], "rules": ["#+ room_at tap barrel -6 2"]})
        );
        assert!(
            v.text
                .contains("the theme's file on the left, candidate r1 ")
                && v.text
                    .contains("each with pieces/handle.png, pieces/plate.png"),
            "{}",
            v.text
        );
        // With no candidate, the shipped picture alone.
        let alone = in_place(&f, "wall-barrel", None, None).unwrap();
        assert_eq!(alone.picture.width, GAP + w * ENLARGED + GAP);
        assert_eq!(at(&alone.picture, 0, w, 2, 1), RED);
    }

    /// A companion whose file is not in the theme is said in words and
    /// the rest is drawn; so is a theme with no file for the output yet.
    #[test]
    fn a_missing_companion_is_said_and_the_rest_is_drawn() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let c = candidate(&f);
        fs::remove_file(f.theme.join("pieces/handle.png")).unwrap();
        let v = in_place(&f, "wall-barrel", None, Some("r1")).unwrap();
        assert_eq!(
            v.json["missing"],
            json!([
                "pieces/handle.png is not in the theme, so pieces/wall-barrel.png is shown without it"
            ])
        );
        assert!(
            v.text.contains("pieces/handle.png is not in the theme"),
            "{}",
            v.text
        );
        // The box is the barrel and the plate: 5 wide from 0, 6 high from
        // -1. The plate is still drawn.
        assert_eq!(v.picture.width, GAP + 2 * (5 * ENLARGED + GAP));
        assert_eq!(at(&v.picture, 0, 5, 0, 1), RED);
        assert_eq!(at(&v.picture, 1, 5, 0, 1), BLUE);
        assert_eq!(at(&v.picture, 1, 5, 4, 0), GREEN);
        // No shipped file: the candidate alone, and a line that says so.
        fs::remove_file(f.theme.join("pieces/wall-barrel.png")).unwrap();
        let v = in_place(&f, "wall-barrel", None, Some(&c.sha256)).unwrap();
        assert_eq!(v.json["shipped"], json!(false));
        assert_eq!(v.picture.width, GAP + 5 * ENLARGED + GAP);
        assert!(
            v.text
                .contains("the theme has no pieces/wall-barrel.png yet"),
            "{}",
            v.text
        );
        // Neither: nothing to draw, in words.
        let e = in_place(&f, "wall-barrel", None, None).err().unwrap();
        assert!(format!("{e}").contains("nothing to draw"), "{e}");
        // An output the record does not write, and a candidate it does
        // not have.
        let e = in_place(&f, "wall-barrel", Some("pieces/none.png"), None)
            .err()
            .unwrap();
        assert!(
            format!("{e}").contains("writes no output pieces/none.png"),
            "{e}"
        );
        let e = in_place(&f, "wall-barrel", None, Some("r9")).err().unwrap();
        assert!(format!("{e}").contains("no candidate r9"), "{e}");
    }

    /// A room piece whose line gives another size than its file is drawn
    /// at the line's size, and a picture no `stage_piece` line names is
    /// placed nowhere.
    #[test]
    fn a_room_piece_is_drawn_at_its_lines_size() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let art = fs::read_to_string(f.theme.join("art.txt")).unwrap();
        fs::write(
            f.theme.join("art.txt"),
            art.replace("wall-barrel.png 4 4", "wall-barrel.png 8 8"),
        )
        .unwrap();
        let mut r = element::read(&f.src, "wall-barrel").unwrap();
        r.shown_with.clear();
        element::write(&f.src, &r).unwrap();
        let v = in_place(&f, "wall-barrel", None, None).unwrap();
        assert_eq!(v.json["placed"]["size"], json!([8, 8]));
        assert_eq!(v.picture.width, GAP + 8 * ENLARGED + GAP);
        assert_eq!(at(&v.picture, 0, 8, 7, 7), RED);
        assert_eq!(placed(&f.theme, "pieces/handle.png"), None);
    }

    /// `gp theme element candidates --in-place FILE` writes the picture
    /// the page's route gives, and nothing else; `new --shown-with` writes
    /// the table, and refuses words that are no place.
    #[test]
    fn the_command_writes_the_same_picture_and_new_writes_the_table() {
        use crate::theme_element::{ElementCmd, KindArg, run};
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let c = candidate(&f);
        let paths = gp_evidence::Paths {
            store: d.path().join("home/store"),
            roms: d.path().join("home/roms"),
            home: d.path().join("home"),
        };
        let before = crate::theme_look::files_under(d.path());
        let to = d.path().join("seen.png");
        let o = run(
            &ElementCmd::Candidates {
                game: "agame".into(),
                theme: "alook".into(),
                id: "wall-barrel".into(),
                rebuild: false,
                write: false,
                in_place: Some(to.clone()),
                candidate: Some("r1".into()),
                output: None,
                src: Some(f.src.clone()),
                theme_dir: Some(f.theme.clone()),
            },
            &paths,
        )
        .unwrap();
        assert_eq!(o.exit, 0);
        assert!(
            o.text.ends_with(&format!("wrote {}\n", to.display())),
            "{}",
            o.text
        );
        assert_eq!(o.json["candidate"], json!(c.sha256));
        let want = in_place(&f, "wall-barrel", None, Some("r1")).unwrap();
        assert_eq!(fs::read(&to).unwrap(), want.picture.png());
        let after: Vec<String> = crate::theme_look::files_under(d.path())
            .into_iter()
            .filter(|p| !before.contains(p))
            .collect();
        assert_eq!(after, ["seen.png"]);

        let new = |shown: &str| {
            run(
                &ElementCmd::New {
                    game: "agame".into(),
                    theme: "alook".into(),
                    id: "lamp".into(),
                    kind: KindArg::Derived,
                    out: vec!["pieces/lamp.png".into()],
                    like: None,
                    outline: false,
                    shown_with: vec![shown.to_owned()],
                    write: false,
                    src: Some(f.src.clone()),
                    theme_dir: Some(f.theme.clone()),
                },
                &paths,
            )
        };
        let o = new("pieces/handle.png@-42,15").unwrap();
        assert!(
            o.text
                .contains("\n[[shown_with]]\npicture = \"pieces/handle.png\"\nat = [-42, 15]\n"),
            "{}",
            o.text
        );
        let e = new("pieces/handle.png").err().unwrap();
        assert!(format!("{e}").contains("is not PICTURE@DX,DY"), "{e}");
    }
}
