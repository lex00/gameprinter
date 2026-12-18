//! `gp theme generate --pieces FILE`: a theme's pieces, a room's
//! backgrounds and things (a painting, a lamp, a stretch of the bar), each
//! one call of its own, written down in a pieces file (`gp-pieces 1`,
//! docs/theme-kit.md, "Pieces") where the characters go through sheets
//! and cells. Each piece's result is RUN/samples/ID.png and each call is in
//! the run's ledger, so a run that stops continues and never pays twice.
//!
//! A piece may name the box of a board screen it stands for
//! (`screen = "SCREEN@X,Y,W,H"`, in the game's pixels): `--enhance` sends
//! that box, cut from the kit's board picture and enlarged, as `@orig`,
//! and `--shape TAG=SCREEN@X,Y,W,H` sends any box as a shape to take. A box
//! is a small piece of the original (at most SMALL_PIECE pixels a side),
//! and only a game played from the player's own ROM sends one. A piece
//! marked `approved` may be sent with others as a style to match
//! (`TAG=piece:ID`, in its refs or with --ref).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use gp_theme::pix::Rgba;
use serde::Deserialize;

use crate::theme_generate::{Call, SMALL_PIECE, Source};
use crate::theme_runway as rw;

/// The pieces file format this reads.
pub const PIECES_FORMAT: &str = "gp-pieces 1";

/// The words sent with a piece by --enhance, before its own.
pub const ENHANCE_WORDS: &str = "@orig is 8-bit art. Enhance it into 64-bit art, in the style of popular artwork on the SNES with smoother lines and shading. Keep its layout: every edge, shape and opening where @orig has it, filling the picture exactly as @orig does, at the same size.";

/// One piece of a pieces file.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Piece {
    pub id: String,
    /// The words sent, or the file (beside the pieces file) holding them.
    #[serde(default)]
    pub prompt: Option<String>,
    #[serde(default)]
    pub prompt_file: Option<String>,
    #[serde(default = "default_model")]
    pub model: String,
    /// The API's ratio; else the nearest to `size`, else to the screen
    /// box, else square.
    #[serde(default)]
    pub ratio: Option<String>,
    #[serde(default)]
    pub size: Option<[u32; 2]>,
    /// gpt_image_2's quality (else --quality).
    #[serde(default)]
    pub quality: Option<String>,
    /// `TAG=FILE` (beside the pieces file), `TAG=piece:ID` (an approved
    /// piece's result) or `TAG=SCREEN@X,Y,W,H` (a box of a board screen).
    #[serde(default)]
    pub refs: Vec<String>,
    /// The box of a board screen the piece stands for: `SCREEN@X,Y,W,H`.
    #[serde(default)]
    pub screen: Option<String>,
    /// The person took its result: other pieces may match it.
    #[serde(default)]
    pub approved: bool,
}

fn default_model() -> String {
    "gpt_image_2".into()
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDoc {
    format: String,
    #[serde(default)]
    piece: Vec<Piece>,
}

/// A box of a board screen picture, in the game's pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenBox {
    pub screen: String,
    pub at: [u32; 4],
}

/// `SCREEN@X,Y,W,H`, or None when it isn't one.
pub fn parse_box(s: &str) -> Option<ScreenBox> {
    let (screen, b) = s.split_once('@')?;
    let n: Vec<u32> = b
        .split(',')
        .map(|v| v.trim().parse().ok())
        .collect::<Option<_>>()?;
    let [x, y, w, h] = n[..] else {
        return None;
    };
    let plain = !screen.is_empty() && !screen.contains(['/', '\\', '.']);
    (plain && w > 0 && h > 0).then(|| ScreenBox {
        screen: screen.to_owned(),
        at: [x, y, w, h],
    })
}

/// Cuts a box of a board screen (BOARD/SCREEN.png, the game's own pixels,
/// as `gp theme look sheet` writes it) into `out`, each pixel grown to a
/// square so the longer side is about 1024. Refused for a box over
/// SMALL_PIECE a side or off the picture.
pub fn cut(board: &Path, b: &ScreenBox, out: &Path) -> Result<()> {
    let [x, y, w, h] = b.at;
    if w > SMALL_PIECE || h > SMALL_PIECE {
        bail!(
            "{}@{x},{y},{w},{h}: a box of the original is at most {SMALL_PIECE} pixels a side, never a screen",
            b.screen
        );
    }
    let f = board.join(format!("{}.png", b.screen));
    let img = Rgba::load(&f).map_err(|e| {
        anyhow!(
            "{}: {e} (gp theme look sheet draws the board's screens there)",
            f.display()
        )
    })?;
    if x + w > img.width || y + h > img.height {
        bail!(
            "{}@{x},{y},{w},{h} is off the screen, which is {} by {}",
            b.screen,
            img.width,
            img.height
        );
    }
    let k = (1024 / w.max(h)).max(1);
    let mut o = Rgba::new(w * k, h * k);
    for yy in 0..h * k {
        for xx in 0..w * k {
            o.set(xx, yy, img.get(x + xx / k, y + yy / k));
        }
    }
    if let Some(d) = out.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(out, o.png()).with_context(|| format!("writing {}", out.display()))
}

/// A pieces file, read.
#[derive(Debug, Clone)]
pub struct Pieces {
    /// The folder the file is in: its prompt files and refs are beside it.
    pub dir: PathBuf,
    pub pieces: Vec<Piece>,
}

/// Where the cuts and results go, and what may be sent.
pub struct Plan<'a> {
    pub run: &'a Path,
    /// The kit's board folder, holding the board's screens.
    pub board: Option<&'a Path>,
    pub rom_game: bool,
}

impl Plan<'_> {
    /// A piece's result.
    pub fn result(&self, id: &str) -> PathBuf {
        self.run.join("samples").join(format!("{}.png", safe(id)))
    }

    fn cut(&self, b: &ScreenBox, name: &str) -> Result<PathBuf> {
        if !self.rom_game {
            bail!(
                "{}: a box of the original's screen goes to a service only for a game played from the player's own ROM (one with a roms.toml)",
                b.screen
            );
        }
        let board = self.board.ok_or_else(|| {
            anyhow!(
                "{}: no board folder to cut it from; give it with --sheet",
                b.screen
            )
        })?;
        let out = self.run.join("pieces").join(format!("{}.png", safe(name)));
        cut(board, b, &out)?;
        Ok(out)
    }
}

fn safe(id: &str) -> String {
    id.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

impl Pieces {
    pub fn read(file: &Path) -> Result<Self> {
        let text =
            fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        let doc: FileDoc = toml::from_str(&text).with_context(|| format!("{}", file.display()))?;
        if doc.format != PIECES_FORMAT {
            bail!(
                "{}: format `{}`, and this gp reads `{PIECES_FORMAT}`",
                file.display(),
                doc.format
            );
        }
        let mut seen = BTreeSet::new();
        for p in &doc.piece {
            if p.id.is_empty() || !seen.insert(p.id.clone()) {
                bail!(
                    "{}: a piece's id `{}` is empty or given twice",
                    file.display(),
                    p.id
                );
            }
            if let Some(s) = &p.screen
                && parse_box(s).is_none()
            {
                bail!(
                    "{}: {}'s screen `{s}` isn't SCREEN@X,Y,W,H",
                    file.display(),
                    p.id
                );
            }
        }
        Ok(Pieces {
            dir: file.parent().map(Path::to_path_buf).unwrap_or_default(),
            pieces: doc.piece,
        })
    }

    /// The pieces `only` names (an id, or `PREFIX*`), in the file's order;
    /// every piece when it names none.
    pub fn select(&self, only: &[String]) -> Result<Vec<&Piece>> {
        if only.is_empty() {
            return Ok(self.pieces.iter().collect());
        }
        let mut picked = BTreeSet::new();
        for o in only {
            let bare = o.strip_prefix("piece:").unwrap_or(o);
            let mut hit = false;
            for p in &self.pieces {
                if match bare.strip_suffix('*') {
                    Some(pre) => p.id.starts_with(pre),
                    None => p.id == bare,
                } {
                    picked.insert(p.id.clone());
                    hit = true;
                }
            }
            if !hit {
                bail!("--only {o}: no piece of that name in the pieces file");
            }
        }
        Ok(self
            .pieces
            .iter()
            .filter(|p| picked.contains(&p.id))
            .collect())
    }

    /// A reference: `TAG=FILE` (relative to `base` when given),
    /// `TAG=piece:ID` (an approved piece: its result, or its call when this
    /// run makes it) or `TAG=SCREEN@X,Y,W,H` (a box of a board screen, cut
    /// into the run folder).
    pub fn source(
        &self,
        w: &str,
        base: Option<&Path>,
        plan: &Plan,
        making: &BTreeSet<String>,
    ) -> Result<(String, Source)> {
        let Some((tag, what)) = w.split_once('=') else {
            bail!("a reference is TAG=FILE, TAG=piece:ID or TAG=SCREEN@X,Y,W,H, not `{w}`");
        };
        if let Some(id) = what.strip_prefix("piece:") {
            let p = self
                .pieces
                .iter()
                .find(|p| p.id == id)
                .ok_or_else(|| anyhow!("{w}: no piece `{id}` in the pieces file"))?;
            if !p.approved {
                bail!(
                    "{w}: the piece `{id}` isn't approved (approved = true in the pieces file once the person takes it)"
                );
            }
            if making.contains(id) {
                return Ok((tag.to_owned(), Source::Call(format!("piece:{id}"))));
            }
            let f = plan.result(id);
            if !f.is_file() {
                bail!("{w}: the piece `{id}` has no result yet ({})", f.display());
            }
            return Ok((tag.to_owned(), Source::File(f)));
        }
        let file = match base {
            Some(b) => b.join(what),
            None => PathBuf::from(what),
        };
        if !file.is_file()
            && let Some(b) = parse_box(what)
        {
            let out = plan.cut(&b, &format!("{}.{tag}", b.screen))?;
            return Ok((tag.to_owned(), Source::File(out)));
        }
        Ok((tag.to_owned(), Source::File(file)))
    }

    /// The calls of the pieces `only` names: each with its own refs, and
    /// with `enhance` (the words, or None for none) its screen box first as
    /// `@orig` and the words before its prompt.
    pub fn calls(
        &self,
        only: &[String],
        plan: &Plan,
        quality: &str,
        enhance: Option<&str>,
    ) -> Result<Vec<Call>> {
        let picked = self.select(only)?;
        let making: BTreeSet<String> = picked.iter().map(|p| p.id.clone()).collect();
        let mut calls = Vec::new();
        for p in picked {
            let mut prompt = match (&p.prompt, &p.prompt_file) {
                (Some(t), _) => t.trim().to_owned(),
                (None, Some(f)) => {
                    let f = self.dir.join(f);
                    fs::read_to_string(&f)
                        .with_context(|| format!("{}: reading {}", p.id, f.display()))?
                        .trim()
                        .to_owned()
                }
                (None, None) => String::new(),
            };
            let screen = p.screen.as_deref().and_then(parse_box);
            let mut refs = Vec::new();
            if let Some(words) = enhance {
                let b = screen.as_ref().ok_or_else(|| {
                    anyhow!("--enhance: the piece `{}` names no screen box (screen = \"SCREEN@X,Y,W,H\")", p.id)
                })?;
                refs.push((
                    "orig".to_owned(),
                    Source::File(plan.cut(b, &format!("{}.orig", p.id))?),
                ));
                prompt = if prompt.is_empty() {
                    words.to_owned()
                } else {
                    format!("{words}\n{prompt}")
                };
            }
            for r in &p.refs {
                let (tag, s) = self.source(r, Some(&self.dir), plan, &making)?;
                if matches!(&s, Source::Call(c) if c == &format!("piece:{}", p.id)) {
                    bail!("{}: refers to itself", p.id);
                }
                refs.push((tag, s));
            }
            let ratio = match (&p.ratio, p.size, &screen) {
                (Some(r), _, _) => r.clone(),
                (None, Some([w, h]), _) => rw::nearest_ratio(&p.model, w, h),
                (None, None, Some(b)) => rw::nearest_ratio(&p.model, b.at[2], b.at[3]),
                (None, None, None) => rw::nearest_ratio(&p.model, 1, 1),
            };
            let gpt = p.model == "gpt_image_2";
            let quality = gpt.then(|| p.quality.clone().unwrap_or_else(|| quality.to_owned()));
            let credits = rw::credits(&p.model, &ratio, quality.as_deref(), 1)
                .with_context(|| format!("the piece `{}`", p.id))?;
            calls.push(Call {
                id: format!("piece:{}", p.id),
                kind: "piece".into(),
                model: p.model.clone(),
                ratio,
                quality,
                background: gpt.then(|| "opaque".into()),
                prompt,
                seed: None,
                refs,
                out: plan.result(&p.id),
                paste: None,
                credits,
                slots: Vec::new(),
                cells: Vec::new(),
            });
        }
        Ok(calls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up game's board screen and pieces file: two paintings, a bar
    /// stretch the person approved, a sign they haven't.
    fn setup() -> (tempfile::TempDir, Pieces) {
        let t = tempfile::tempdir().unwrap();
        let board = t.path().join("board");
        let src = t.path().join("src");
        for d in [&board, &src.join("refs"), &src.join("prompts")] {
            fs::create_dir_all(d).unwrap();
        }
        let mut screen = Rgba::new(64, 48);
        for y in 0..48 {
            for x in 0..64 {
                screen.set(x, y, [x as u8 * 4, y as u8 * 5, 7, 255]);
            }
        }
        fs::write(board.join("screen_roof.png"), screen.png()).unwrap();
        fs::write(src.join("refs/style.png"), Rgba::new(8, 8).png()).unwrap();
        fs::write(
            src.join("prompts/paint-lake.txt"),
            "  A painting of a lake.\n",
        )
        .unwrap();
        fs::write(
            src.join("pieces.toml"),
            r#"format = "gp-pieces 1"

[[piece]]
id = "paint-desert"
prompt = "A painting of a desert, matching @counter."
ratio = "1920:1280"
quality = "medium"
refs = ["counter=refs/style.png"]

[[piece]]
id = "paint-lake"
prompt_file = "prompts/paint-lake.txt"
size = [96, 64]
refs = ["counter=refs/style.png", "bar=piece:bar"]

[[piece]]
id = "bar"
prompt = "A stretch of a rooftop bar."
screen = "screen_roof@8,4,32,16"
approved = true

[[piece]]
id = "sign"
prompt = "A sign."
model = "gen4_image"
"#,
        )
        .unwrap();
        let p = Pieces::read(&src.join("pieces.toml")).unwrap();
        (t, p)
    }

    #[test]
    fn a_piece_job_file_plans_its_calls() {
        let (t, pieces) = setup();
        let run = t.path().join("run");
        let board = t.path().join("board");
        let plan = Plan {
            run: &run,
            board: Some(&board),
            rom_game: true,
        };

        // --only takes an id or a prefix, in the file's order.
        let ids = |only: &[&str]| -> Vec<String> {
            let o: Vec<String> = only.iter().map(|s| (*s).to_owned()).collect();
            pieces
                .select(&o)
                .unwrap()
                .iter()
                .map(|p| p.id.clone())
                .collect()
        };
        assert_eq!(ids(&["paint-*"]), ["paint-desert", "paint-lake"]);
        assert_eq!(ids(&["sign", "paint-desert"]), ["paint-desert", "sign"]);
        assert_eq!(ids(&[]).len(), 4);
        assert!(pieces.select(&["nothing".into()]).is_err());

        // A painting: its prompt, its ratio and quality, its refs beside the file.
        let c = pieces
            .calls(&["paint-desert".into()], &plan, "high", None)
            .unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(
            (c[0].id.as_str(), c[0].kind.as_str()),
            ("piece:paint-desert", "piece")
        );
        assert_eq!(
            (c[0].ratio.as_str(), c[0].quality.as_deref(), c[0].credits),
            ("1920:1280", Some("medium"), 5)
        );
        assert_eq!(c[0].background.as_deref(), Some("opaque"));
        assert_eq!(
            c[0].refs,
            [(
                "counter".to_owned(),
                Source::File(pieces.dir.join("refs/style.png"))
            )]
        );
        assert_eq!(c[0].out, run.join("samples/paint-desert.png"));

        // An approved piece made in the same run is its call; else its result.
        let c = pieces
            .calls(&["paint-*".into(), "bar".into()], &plan, "high", None)
            .unwrap();
        let lake = c.iter().find(|c| c.id == "piece:paint-lake").unwrap();
        assert_eq!(lake.prompt, "A painting of a lake.");
        assert_eq!(
            lake.refs[1],
            ("bar".to_owned(), Source::Call("piece:bar".into()))
        );
        assert_eq!((lake.quality.as_deref(), lake.credits), (Some("high"), 20));
        assert!(
            pieces
                .calls(&["paint-lake".into()], &plan, "high", None)
                .is_err(),
            "bar has no result yet"
        );
        fs::create_dir_all(run.join("samples")).unwrap();
        fs::write(run.join("samples/bar.png"), Rgba::new(4, 4).png()).unwrap();
        let c = pieces
            .calls(&["paint-lake".into()], &plan, "high", None)
            .unwrap();
        assert_eq!(
            c[0].refs[1],
            ("bar".to_owned(), Source::File(run.join("samples/bar.png")))
        );
        let none = BTreeSet::new();
        let e = pieces
            .source("look=piece:sign", None, &plan, &none)
            .unwrap_err();
        assert!(e.to_string().contains("isn't approved"), "{e}");
        assert_eq!(
            pieces
                .source("look=piece:bar", None, &plan, &none)
                .unwrap()
                .1,
            Source::File(run.join("samples/bar.png"))
        );

        // --enhance sends the piece's own box of the screen, enlarged, first.
        let words = Some(ENHANCE_WORDS);
        let c = pieces.calls(&["bar".into()], &plan, "low", words).unwrap();
        assert_eq!(c[0].refs[0].0, "orig");
        assert!(
            c[0].prompt.starts_with("@orig is 8-bit art")
                && c[0].prompt.ends_with("A stretch of a rooftop bar.")
        );
        let Source::File(f) = &c[0].refs[0].1 else {
            panic!()
        };
        let cut = Rgba::load(f).unwrap();
        assert_eq!((cut.width, cut.height), (1024, 512));
        assert_eq!(cut.get(0, 0), [8 * 4, 4 * 5, 7, 255]);
        assert_eq!(cut.get(1023, 511), [39 * 4, 19 * 5, 7, 255]);
        assert_eq!(c[0].ratio, rw::nearest_ratio("gpt_image_2", 32, 16));
        let e = pieces
            .calls(&["sign".into()], &plan, "low", words)
            .unwrap_err();
        assert!(e.to_string().contains("names no screen box"), "{e}");

        // --shape TAG=SCREEN@X,Y,W,H: a small box, from a ROM game only.
        let (tag, s) = pieces
            .source("frame=screen_roof@0,0,16,16", None, &plan, &none)
            .unwrap();
        assert_eq!(tag, "frame");
        let Source::File(f) = s else { panic!() };
        assert!(f.starts_with(run.join("pieces")) && f.is_file());
        assert!(
            pieces
                .source("frame=screen_roof@0,0,200,16", None, &plan, &none)
                .is_err()
        );
        assert!(
            pieces
                .source("frame=screen_roof@60,0,16,16", None, &plan, &none)
                .is_err()
        );
        let not_rom = Plan {
            run: &run,
            board: Some(&board),
            rom_game: false,
        };
        assert!(
            pieces
                .source("frame=screen_roof@0,0,16,16", None, &not_rom, &none)
                .is_err()
        );
        assert_eq!(parse_box("sprite-hero-1f@1.png"), None);

        // A file in another format, or two pieces of one id, is refused.
        let bad = t.path().join("bad.toml");
        fs::write(&bad, "format = \"gp-pieces 9\"\n").unwrap();
        assert!(Pieces::read(&bad).is_err());
        fs::write(
            &bad,
            "format = \"gp-pieces 1\"\n[[piece]]\nid = \"a\"\n[[piece]]\nid = \"a\"\n",
        )
        .unwrap();
        assert!(Pieces::read(&bad).is_err());
    }
}
