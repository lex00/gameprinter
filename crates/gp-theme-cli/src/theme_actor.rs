//! `gp theme actor` (GitHub issue 169): a theme's actors, each a thing of
//! its own the theme draws from sprites (gp-theme-records' `actor`).
//!
//! - `import GAME THEME`: makes the actors from what the theme keeps now:
//!   one for each character of its poses (the sprites its cells draw), one
//!   for each element that feeds a `pic` line of sprites no character
//!   draws, and each `#+ sprite` figure of art.txt on the actor that draws
//!   its anchor (a part on the one actor whose figures hold it, or on an
//!   actor of its own). Without `--write` it lists them and writes
//!   nothing.
//! - `check GAME THEME`: the actors' problems (a sprite in a bank two
//!   actors list, an anchor its actor does not draw, a slot holding no
//!   figure) and their behaviours'.
//! - `skin GAME THEME --actor ACTOR`: an actor that is a recolour of
//!   another (`like`, decision 5 of issue 170: no paid call) gets the
//!   other's pictures recoloured by its `recolour`, written into
//!   `theme/art/skins/ACTOR`, and a `pic` line each for its own sprites
//!   on its record. Without `--write` it lists them.
//! - `new GAME THEME --actor NAME --describe WORDS`: a new character
//!   started from words (crate::theme_actor_new).
//! - `moves status|add|drop|defaults|make GAME THEME --actor NAME`: a
//!   character's set of moves (crate::theme_pose_clip::set).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, anyhow, bail};
use clap::{Args, Subcommand};
use gp_theme_records::actor::{self, Actor, Figure};
use gp_theme_records::behaviour;
use serde_json::json;

use crate::Outcome;

#[derive(Subcommand)]
pub enum ActorCmd {
    /// Make the theme's actors from its poses, elements and art.txt's
    /// `#+ sprite` lines: one actor a character of the poses (the sprites
    /// its cells draw; a sprite two characters draw is in both one's
    /// shares), one an element whose `pic` lines draw sprites no
    /// character does, and each figure on the actor that draws its
    /// anchor. Without --write it lists them and writes nothing; with it,
    /// it writes GAME/themes/THEME-src/actors/NAME.toml, over any there.
    Import(Where),
    /// The theme's actors and their problems: a sprite in a bank two
    /// actors list as theirs, a figure's anchor its actor does not draw, a
    /// slot holding a figure no actor has, a behaviour of no actor or on a
    /// sprite its actor does not draw. Exit 1 when there is one.
    Check(Where),
    /// Recolour the pictures of the actor ACTOR is like (its `like`) by its
    /// `recolour` pairs, for each of its sprites with no picture of its
    /// own: the pictures go in theme/art/skins/ACTOR and a `pic` line each
    /// on its record (run gp theme build GAME THEME --write after). No
    /// paid call. Without --write it lists them and writes nothing.
    Skin {
        #[command(flatten)]
        at: Where,
        /// The actor to recolour.
        #[arg(long)]
        actor: String,
    },
    /// Start a new character from words, with one paid call: his first
    /// still, standing, made from his description alone, for a character
    /// with no original sprite (a game made here). It makes what is not
    /// there: the theme and its source folder, the game's data layer, the
    /// version 2 actor with the pose's box, the theme's prompt layers and
    /// his own. The picture's ground is cut, it is written at the box
    /// times the theme's scale, and it waits on the pending page as a
    /// candidate that keeps its recipe. --dry-run prints all of it and
    /// the cost. --redo alone sends the kept recipe again.
    ///
    /// Example: gp theme actor new mygame paper --actor fox --describe
    /// "He is a small red fox in a blue coat." --dry-run
    New(Box<crate::theme_actor_new::NewArgs>),
    /// Bring an actor of one theme into another, of the same game or
    /// another, with no paid call: his record, the pictures it draws (his
    /// still among them), his set of moves, every clip of his with its
    /// pictures, and each picture's record in the run (its candidates,
    /// their recipes and pictures, its approval and verdicts). Every
    /// picture is fitted to the new theme as a cut fits a clip: one foot
    /// and one height, those of the still the actor of that name has
    /// there, else his own from the body's top left, at the new theme's
    /// pixels to a game pixel. --dry-run says what it would write; an
    /// actor, set or clip there is left unless --replace is given.
    ///
    /// Example: gp theme actor copy trial stage fox mygame paper --dry-run
    Copy(Box<crate::theme_actor_copy::CopyArgs>),
    /// A character's set of moves: the clips he has, each driven by a
    /// move of the library (gp move), said once in
    /// THEME-src/moves/ACTOR.toml and made from there.
    Moves {
        #[command(subcommand)]
        cmd: Box<crate::theme_pose_clip::set::SetCmd>,
    },
}

#[derive(Args)]
pub struct Where {
    /// The game, by its folder's name in the games checkout.
    pub game: String,
    /// The theme: GAME/themes/THEME and its source GAME/themes/THEME-src.
    pub theme: String,
    /// The games checkout (default: $GP_GAMES_DIR, else one found at,
    /// above or beside the working folder).
    #[arg(long, value_name = "DIR")]
    pub games: Option<PathBuf>,
    /// Write (import only).
    #[arg(long)]
    pub write: bool,
}

struct Places {
    src: PathBuf,
    art: PathBuf,
}

fn places(w: &Where) -> Result<Places> {
    let games = gp_cli_kit::games::games_of(w.games.as_deref(), &w.game).ok_or_else(|| {
        anyhow!(
            "no games checkout found: give it with --games ({})",
            gp_cli_kit::games::games_looked(w.games.as_deref())
        )
    })?;
    let themes = games.join(&w.game).join("themes");
    let src = themes.join(format!("{}-src", w.theme));
    if !src.is_dir() {
        bail!("{} is not there", src.display());
    }
    Ok(Places {
        src,
        art: themes.join(&w.theme).join("theme").join("art.txt"),
    })
}

/// The actors of the theme whose pose run is `run` (a home's run folder
/// linked to its source, or the source's own `pose-run`), from the
/// source's `actors` folder.
pub fn actors_of_run(run: &Path) -> Vec<Actor> {
    let source = gp_mcp::pose::linked_source(run).unwrap_or_else(|| run.to_owned());
    match source.parent() {
        Some(src) => actor::read_resolved(src).0,
        None => Vec::new(),
    }
}

/// A name an actor can have, made from `s`.
fn actor_name(s: &str) -> String {
    let n: String = s
        .chars()
        .map(|c| {
            let c = c.to_ascii_lowercase();
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    if n.is_empty() { "actor".to_owned() } else { n }
}

/// The actors made from the theme as it is: see [`ActorCmd::Import`].
pub(crate) fn import(src: &Path, art: &str) -> Result<Vec<Actor>> {
    // The characters of the poses, by the sprites their cells draw.
    let poses = src.join("pose-run").join("poses");
    let mut by_char: BTreeMap<String, (BTreeSet<String>, Vec<String>)> = BTreeMap::new();
    let mut files: Vec<PathBuf> = fs::read_dir(&poses)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    for f in files {
        let Ok(text) = fs::read_to_string(&f) else {
            continue;
        };
        let Ok(p) = gp_theme_records::picture::read_pose_text(&text) else {
            continue;
        };
        let Some(draws) = &p.draws else {
            continue;
        };
        let who = p.next.as_ref().and_then(|n| {
            n.layers
                .as_ref()
                .map(|l| l.character.clone())
                .filter(|c| !c.is_empty())
                .or_else(|| (!n.character.is_empty()).then(|| n.character.clone()))
        });
        let Some(who) = who else {
            continue;
        };
        let e = by_char.entry(actor_name(&who)).or_default();
        e.0.extend(draws.sprites().into_iter().map(str::to_owned));
        e.1.push(p.id.clone());
    }
    let mut actors: Vec<Actor> = Vec::new();
    let mut drawn_by: BTreeMap<String, usize> = BTreeMap::new();
    for (sprites, _) in by_char.values() {
        for s in sprites {
            *drawn_by.entry(s.clone()).or_default() += 1;
        }
    }
    for (name, (sprites, cells)) in &by_char {
        let (shared, own): (Vec<String>, Vec<String>) =
            sprites.iter().cloned().partition(|s| drawn_by[s] > 1);
        actors.push(Actor {
            name: name.clone(),
            identity: Some(name.clone()),
            sprites: own,
            shares: shared,
            pictures: cells.clone(),
            ..Actor::default()
        });
    }
    // The elements whose `pic` lines draw sprites no character does.
    let (elements, _) = gp_theme_records::element::read_all(src);
    let mut fed: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    // A sprite a character draws is the character's, and the element
    // shares it.
    let mut fed_shared: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for e in &elements {
        for o in &e.outputs {
            for f in &o.feeds {
                if let Some(s) = f.strip_prefix("pic ") {
                    let to = if drawn_by.contains_key(s) {
                        &mut fed_shared
                    } else {
                        &mut fed
                    };
                    to.entry(e.id.clone()).or_default().insert(s.to_owned());
                }
            }
        }
    }
    let mut fed_by: BTreeMap<&str, usize> = BTreeMap::new();
    for v in fed.values() {
        for s in v {
            *fed_by.entry(s).or_default() += 1;
        }
    }
    for (id, sprites) in &fed {
        let mut name = actor_name(id);
        while actors.iter().any(|a| a.name == name) {
            name.push_str("-item");
        }
        let (mut shared, own): (Vec<String>, Vec<String>) = sprites
            .iter()
            .cloned()
            .partition(|s| fed_by[s.as_str()] > 1);
        shared.extend(fed_shared.remove(id).into_iter().flatten());
        actors.push(Actor {
            name,
            sprites: own,
            shares: shared,
            pictures: vec![id.clone()],
            ..Actor::default()
        });
    }
    // art.txt's figures, each on the actor that draws its anchor.
    let figures = actor::figures_from_art(art).map_err(|e| anyhow!("art.txt {e}"))?;
    let mut parts: Vec<Figure> = Vec::new();
    for f in figures {
        if f.anchors.is_empty() {
            parts.push(f);
            continue;
        }
        let first = f.anchors[0].clone();
        match actors.iter_mut().find(|a| a.draws(&first)) {
            Some(a) => a.figures.push(f),
            None => {
                let name = actor_name(&f.name);
                actors.push(Actor {
                    name,
                    sprites: f.anchors.clone(),
                    figures: vec![f],
                    ..Actor::default()
                });
            }
        }
    }
    // A part on the one actor whose figures hold it, else an actor of its
    // own.
    for p in parts {
        let holders: Vec<usize> = actors
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                a.figures
                    .iter()
                    .any(|f| f.slots.iter().any(|s| s.child == p.name))
            })
            .map(|(i, _)| i)
            .collect();
        match holders.as_slice() {
            [one] => actors[*one].figures.insert(0, p),
            _ => {
                let mut name = actor_name(&p.name);
                while actors.iter().any(|a| a.name == name) {
                    name.push_str("-part");
                }
                actors.push(Actor {
                    name,
                    figures: vec![p],
                    ..Actor::default()
                });
            }
        }
    }
    actors.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(actors)
}

pub fn run(cmd: &ActorCmd, paths: &gp_evidence::Paths) -> Result<Outcome> {
    match cmd {
        ActorCmd::New(a) => crate::theme_actor_new::run(a, paths),
        ActorCmd::Copy(a) => crate::theme_actor_copy::run(a, paths),
        ActorCmd::Moves { cmd } => crate::theme_pose_clip::set::run(cmd, paths),
        ActorCmd::Import(w) => {
            let p = places(w)?;
            let art = fs::read_to_string(&p.art)
                .map_err(|e| anyhow!("reading {}: {e}", p.art.display()))?;
            let actors = import(&p.src, &art)?;
            let problems = actor::problems(&actors);
            let differs = actor::differs(&actors, &art);
            let mut text = format!(
                "{} actors of {}/{} ({} with an identity, {} figures){}",
                actors.len(),
                w.game,
                w.theme,
                actors.iter().filter(|a| a.identity.is_some()).count(),
                actors.iter().map(|a| a.figures.len()).sum::<usize>(),
                if w.write {
                    ", written"
                } else {
                    ", not written (give --write)"
                }
            );
            for a in &actors {
                let _ = write!(
                    text,
                    "\n  {}: {} sprites, {} shared, {} pictures, {} figures",
                    a.name,
                    a.sprites.len(),
                    a.shares.len(),
                    a.pictures.len(),
                    a.figures.len()
                );
            }
            for x in problems.iter().chain(&differs) {
                let _ = write!(text, "\n  problem: {x}");
            }
            if w.write {
                // Each fact once: a sprite its pictures or figures name is
                // not listed again in the record.
                for a in &actors {
                    let mut bare = a.clone();
                    bare.sprites.clear();
                    let mut one = [bare.clone()];
                    actor::resolve(&mut one, &p.src);
                    bare.sprites = a
                        .sprites
                        .iter()
                        .filter(|s| !one[0].sprites.contains(s))
                        .cloned()
                        .collect();
                    // The lines of the built files it holds stay (gp theme
                    // build; GitHub issue 208).
                    if let Ok(old) = fs::read_to_string(actor::path(&p.src, &bare.name))
                        .map_err(|e| e.to_string())
                        .and_then(|t| actor::from_text(&t))
                    {
                        bare.art = old.art;
                        bare.made_from = old.made_from;
                        bare.frame_checks = old.frame_checks;
                    }
                    actor::write(&p.src, &bare).map_err(anyhow::Error::msg)?;
                }
            }
            let ok = problems.is_empty() && differs.is_empty();
            Ok(Outcome {
                json: json!({"actors": actors.len(), "written": w.write, "problems": problems, "differs": differs}),
                text,
                exit: u8::from(!ok),
            })
        }
        ActorCmd::Skin { at, actor: name } => skin(at, name),
        ActorCmd::Check(w) => {
            let p = places(w)?;
            let (raw, bad) = actor::read_all(&p.src);
            let mut actors = raw.clone();
            actor::resolve(&mut actors, &p.src);
            let mut problems = bad;
            problems.extend(actor::problems(&actors));
            problems.extend(actor::anchor_problems(&raw, &p.src));
            // A version 2 actor or room names nothing of the board's: the
            // game's data layer does (GitHub issue 296).
            let (rooms, bad_rooms) = gp_theme_records::room::read_all(&p.src);
            problems.extend(bad_rooms);
            problems.extend(gp_theme_records::data::board_names(&raw, &rooms));
            // The figures in the order art.txt gives them: the plan's.
            let plan = gp_theme_records::theme::read(&p.src)
                .map(|t| t.build)
                .unwrap_or_default();
            problems.extend(actor::slot_order_problems(
                &actors,
                &gp_theme_records::build::figure_order(&plan, &actors),
            ));
            let (bs, bad) = behaviour::read_all(&p.src);
            problems.extend(bad);
            problems.extend(behaviour::problems(&bs, &actors));
            let mut text = if problems.is_empty() {
                format!("{} actors, no problem", actors.len())
            } else {
                format!("{} actors:\n  {}", actors.len(), problems.join("\n  "))
            };
            // Each character's ground against the hues of its pictures,
            // before any video is paid for (GitHub issue 379).
            let run = gp_mcp::pose::run_dir(&paths.home, &w.game, &w.theme);
            let grounds = grounds(&raw, &p, &run);
            if !grounds.is_empty() {
                text.push_str("\ngrounds, by the hues of each actor's pictures:");
                for g in &grounds {
                    let _ = write!(text, "\n  {}", g["said"].as_str().unwrap_or_default());
                }
            }
            // Each character's set of moves: how much of it is made.
            let moves = crate::theme_pose_clip::set::summaries(
                paths,
                &w.game,
                &w.theme,
                w.games.as_deref(),
            );
            if !moves.is_empty() {
                text.push_str("\nmoves, by each character's set:");
                for m in &moves {
                    let _ = write!(text, "\n  {}", m["said"].as_str().unwrap_or_default());
                }
            }
            Ok(Outcome {
                json: json!({"actors": actors.len(), "problems": problems, "grounds": grounds, "moves": moves}),
                text,
                exit: u8::from(!problems.is_empty()),
            })
        }
    }
}

/// For each actor with a picture of a pose: the ground its character
/// keeps in the theme's prompt layers (magenta when it keeps none),
/// whether its pictures have pixels near that ground's hue and how many,
/// and which grounds are safe for it (`gp_mcp::layers::ground_fits`, the
/// rule the stills and the clips choose a ground by). It is no problem of
/// the theme's records: a clash says what a cut of a video would meet.
fn grounds(raw: &[Actor], p: &Places, run: &Path) -> Vec<serde_json::Value> {
    use gp_mcp::layers;
    let l = layers::read(run).or_else(|| layers::read(&gp_mcp::pose::source_run(&p.src)));
    let Some(theme) = p.art.parent() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for a in raw {
        let mut pixels: Vec<[u8; 4]> = Vec::new();
        let mut seen: Vec<&str> = Vec::new();
        // A clip's pictures are frames of a video, cut already: the
        // stills say what the figure is.
        for pose in a.poses.iter().filter(|x| !x.art.is_empty()) {
            if seen.contains(&pose.art.as_str()) || pose.art.starts_with("art/clips/") {
                continue;
            }
            seen.push(&pose.art);
            if let Ok(img) = gp_theme::pix::Rgba::load(&theme.join(&pose.art)) {
                pixels.extend(img.pixels);
            }
        }
        if pixels.is_empty() {
            continue;
        }
        let who = a.identity.as_deref().unwrap_or(&a.name);
        let kept = l
            .as_ref()
            .and_then(|l| l.characters.get(who))
            .map(|c| c.ground.trim().to_owned())
            .filter(|g| !g.is_empty());
        let on = kept.as_deref().unwrap_or(layers::GROUNDS[0].0);
        let fits = layers::ground_fits_of(&pixels);
        let said = format!(
            "{}: {}{}",
            a.name,
            if kept.is_some() { "" } else { "keeps none; " },
            layers::ground_check(&fits, on)
        );
        out.push(json!({"actor": a.name, "ground": on, "kept": kept.is_some(), "said": said, "grounds": fits}));
    }
    out
}

/// Whether a chunk of an actor's art lines is its skin's: every rule line
/// a `pic` line drawing a picture in its skin folder.
fn is_skin_chunk(c: &gp_theme_records::build::Chunk, dir: &str) -> bool {
    let mut rules = c
        .lines
        .split('\n')
        .filter(|l| !gp_theme_records::build::is_note(l))
        .peekable();
    rules.peek().is_some()
        && rules.all(|l| l.starts_with("pic ") && l.contains(&format!(" {dir}/")))
}

/// `gp theme actor skin`: see [`ActorCmd::Skin`].
fn skin(at: &Where, name: &str) -> Result<Outcome> {
    let p = places(at)?;
    let (actors, bad) = actor::read_resolved(&p.src);
    if let Some(b) = bad.first() {
        bail!("{b}");
    }
    let a = actors
        .iter()
        .find(|a| a.name == name)
        .ok_or_else(|| anyhow!("{} has no actor {name}", p.src.display()))?;
    let liked_name = a
        .like
        .as_deref()
        .ok_or_else(|| anyhow!("actor {name} is like no actor: give it `like` on its record"))?;
    let liked = actors
        .iter()
        .find(|x| x.name == liked_name)
        .ok_or_else(|| {
            anyhow!("actor {name} is like {liked_name}, and there is no actor {liked_name}")
        })?;
    if a.recolour.is_empty() {
        bail!(
            "actor {name} has no recolour: give its pairs on its record, `recolour = [[\"#rrggbb\", \"#rrggbb\"]]`, a colour of {liked_name}'s pictures and its own in its place"
        );
    }
    let map: Vec<([u8; 3], [u8; 3])> = a
        .recolour
        .iter()
        .map(|[f, t]| Ok((actor::colour(f)?, actor::colour(t)?)))
        .collect::<Result<_, String>>()
        .map_err(anyhow::Error::msg)?;
    let art =
        fs::read_to_string(&p.art).map_err(|e| anyhow!("reading {}: {e}", p.art.display()))?;
    let skins = actor::skins(a, liked, &art);
    let theme_dir = p.art.parent().map(Path::to_path_buf).unwrap_or_default();
    let mut text = format!(
        "actor {name}, a recolour of {liked_name}: {} pictures{}",
        skins.len(),
        if at.write {
            ", written"
        } else {
            ", not written (give --write)"
        }
    );
    for sk in &skins {
        let _ = write!(text, "\n  {} (from {})", sk.line, sk.from);
    }
    if at.write {
        for sk in &skins {
            let from = theme_dir.join(&sk.from);
            let mut img = gp_theme::pix::Rgba::load(&from).map_err(anyhow::Error::msg)?;
            for y in 0..img.height {
                for x in 0..img.width {
                    let c = actor::recolour_pixel(img.get(x, y), &map);
                    img.set(x, y, c);
                }
            }
            let to = theme_dir.join(&sk.to);
            if let Some(d) = to.parent() {
                fs::create_dir_all(d).map_err(|e| anyhow!("creating {}: {e}", d.display()))?;
            }
            fs::write(&to, img.png()).map_err(|e| anyhow!("writing {}: {e}", to.display()))?;
        }
        // Its record as its file holds it: the skin's chunk replaced.
        let mut rec = fs::read_to_string(actor::path(&p.src, name))
            .map_err(|e| e.to_string())
            .and_then(|t| actor::from_text(&t))
            .map_err(anyhow::Error::msg)?;
        let dir = actor::skin_dir(name);
        rec.art.retain(|c| !is_skin_chunk(c, &dir));
        if !skins.is_empty() {
            rec.art.push(gp_theme_records::build::Chunk {
                lines: skins
                    .iter()
                    .map(|s| s.line.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"),
            });
        }
        actor::write(&p.src, &rec).map_err(anyhow::Error::msg)?;
        let _ = write!(
            text,
            "\nIts record has the lines: run gp theme build {} {} --write to build art.txt with them.",
            at.game, at.theme
        );
    }
    Ok(Outcome::ok(
        json!({
            "actor": name,
            "like": liked_name,
            "written": at.write,
            "pictures": skins.iter().map(|s| json!({"line": s.line, "from": s.from, "to": s.to})).collect::<Vec<_>>(),
        }),
        text,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gp_theme::record_format::Kind;
    use gp_theme_records::picture::{Draws, Picture};

    /// A made-up theme source: two characters' poses, a shared cell, and
    /// an art.txt with one figure and its part.
    fn source() -> (tempfile::TempDir, String) {
        let d = tempfile::tempdir().unwrap();
        let poses = d.path().join("pose-run/poses");
        fs::create_dir_all(&poses).unwrap();
        let pose = |id: &str, who: &str, sprites: &[&str]| {
            let r = gp_theme_records::pose::Record {
                cell: id.into(),
                layers: Some(gp_theme_records::pose::PoseLayers {
                    character: who.into(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let cell = json!({"cell": id, "pictures": sprites});
            let p = Picture::from_pose(&r, Draws::from_cell("sheet-01", &cell)).unwrap();
            fs::write(
                poses.join(format!("{id}.toml")),
                gp_theme_records::picture::text(Kind::Pose, &p).unwrap(),
            )
            .unwrap();
        };
        pose("R01", "frog", &["sprite-frog-1f@0", "sprite-arm-24@0"]);
        pose("R02", "toad", &["sprite-frog-1f@1", "sprite-arm-24@0"]);
        let art = "gp-art 1\n#+ sprite cup\n#+ sprite_frame cup 1 art/cup.png 16 16 0 0\n#+ sprite frog-sip depth 1\n#+ sprite_anchor frog-sip sprite-frog-1f@0\n#+ sprite_slot frog-sip mug cup at 16 0\n".to_owned();
        (d, art)
    }

    /// A made-up theme's actors in a games checkout below `d`: the frog,
    /// whose figure frog-sip is anchored on its own sprite and holds the
    /// cup, its part; and the toad. Returns the source folder.
    fn actors_in(d: &Path) -> PathBuf {
        let src = d.join("agame/themes/alook-src");
        let frog = Actor {
            name: "frog".into(),
            sprites: vec!["sprite-frog-1f@0".into()],
            figures: vec![
                actor::Figure {
                    name: "cup".into(),
                    frames: vec![actor::Frame {
                        k: 1,
                        art: "art/cup.png".into(),
                        size: [16, 16],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                actor::Figure {
                    name: "frog-sip".into(),
                    anchors: vec!["sprite-frog-1f@0".into()],
                    slots: vec![actor::Slot {
                        name: "mug".into(),
                        child: "cup".into(),
                        at: Some([16, 0]),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Actor::default()
        };
        let toad = Actor {
            name: "toad".into(),
            sprites: vec!["sprite-frog-1f@1".into()],
            ..Actor::default()
        };
        for a in [&frog, &toad] {
            actor::write(&src, a).unwrap();
        }
        src
    }

    fn check(d: &Path) -> Outcome {
        run(
            &ActorCmd::Check(Where {
                game: "agame".into(),
                theme: "alook".into(),
                games: Some(d.to_owned()),
                write: false,
            }),
            &gp_evidence::Paths {
                home: d.join("home"),
                store: d.join("home/store"),
                roms: d.join("home/roms"),
            },
        )
        .unwrap()
    }

    /// GitHub issue 276: records with none of the checks' faults pass.
    #[test]
    fn actor_check_passes_actors_with_no_fault() {
        let d = tempfile::tempdir().unwrap();
        actors_in(d.path());
        let o = check(d.path());
        assert_eq!((o.exit, o.text.as_str()), (0, "2 actors, no problem"));
    }

    /// GitHub issue 296: a version 2 actor that names a sprite of the
    /// board's is refused, and so is a version 2 room that keeps copied
    /// lines; the same actor without the name passes.
    #[test]
    fn actor_check_refuses_a_version_2_record_that_names_the_board() {
        let d = tempfile::tempdir().unwrap();
        let src = actors_in(d.path());
        let hopper = "format = \"gp-actor 2\"\nname = \"hopper\"\nbody = \"player\"\n\n\
            [place]\nlane = 0\ndistance = \"x\"\n\n\
            [[pose]]\nname = \"stand\"\nart = \"art/hopper.png\"\nsize = [16, 16]\n";
        let file = actor::path(&src, "hopper");
        std::fs::write(&file, hopper).unwrap();
        let o = check(d.path());
        assert_eq!((o.exit, o.text.as_str()), (0, "3 actors, no problem"));
        std::fs::write(
            &file,
            hopper.replace("body = ", "sprites = [\"sprite-hero-04@0\"]\nbody = "),
        )
        .unwrap();
        let o = check(d.path());
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text
                .contains("actor hopper: `sprites` names the board's sprite sprite-hero-04@0"),
            "{}",
            o.text
        );
        std::fs::write(&file, hopper).unwrap();
        std::fs::create_dir_all(gp_theme_records::room::dir(&src)).unwrap();
        std::fs::write(
            gp_theme_records::room::dir(&src).join("start.toml"),
            "format = \"gp-room 2\"\nname = \"start\"\n\n[[art]]\nlines = \"#+ room_mask 3 4\"\n",
        )
        .unwrap();
        let o = check(d.path());
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text.contains("room start: 1 `[[art]]` block(s)"),
            "{}",
            o.text
        );
    }

    /// GitHub issue 276: a figure anchored on another actor's sprite is
    /// named, though its actor shares the sprite (so no other check sees
    /// it), and so are two figures of two actors on one anchor.
    #[test]
    fn actor_check_flags_a_figure_anchored_on_another_actors_sprite() {
        let d = tempfile::tempdir().unwrap();
        let src = actors_in(d.path());
        let mut frog = actor::read_all(&src).0.remove(0);
        assert_eq!(frog.name, "frog");
        frog.figures[1].anchors = vec!["sprite-frog-1f@1".into()];
        frog.shares = vec!["sprite-frog-1f@1".into()];
        actor::write(&src, &frog).unwrap();
        let o = check(d.path());
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text.contains("figure frog-sip of actor frog is anchored on sprite-frog-1f@1, which is actor toad's sprite (sprite-frog-1f@1)"),
            "{}",
            o.text
        );
        // The same sprite as the anchor of a figure of each.
        let d = tempfile::tempdir().unwrap();
        let src = actors_in(d.path());
        let mut toad = actor::read_all(&src).0.remove(1);
        toad.figures.push(actor::Figure {
            name: "toad-sip".into(),
            anchors: vec!["sprite-frog-1f@0".into()],
            ..Default::default()
        });
        toad.shares = vec!["sprite-frog-1f@0".into()];
        actor::write(&src, &toad).unwrap();
        let o = check(d.path());
        assert!(
            o.text.contains("figure toad-sip of actor toad is anchored on sprite-frog-1f@0, which is actor frog's sprite")
                && o.text.contains("figure frog-sip of actor frog and figure toad-sip of actor toad are both anchored on sprite-frog-1f@0"),
            "{}",
            o.text
        );
    }

    /// GitHub issue 276: a slot that holds a figure the plan gives after
    /// the figure the slot is on is named; with the part first it passes.
    #[test]
    fn actor_check_flags_a_slot_holding_a_figure_given_later_in_the_plan() {
        let d = tempfile::tempdir().unwrap();
        let src = actors_in(d.path());
        let plan = |order: &str| {
            let mut t = gp_theme_records::theme::read(&src).unwrap();
            t.build.art_order = order.to_owned();
            fs::write(
                gp_theme_records::theme::path(&src),
                gp_theme::record_format::toml_text(Kind::Theme, &t).unwrap(),
            )
            .unwrap();
        };
        plan("figure frog-sip\nfigure cup\n");
        let o = check(d.path());
        assert_eq!(o.exit, 1, "{}", o.text);
        assert!(
            o.text
                .contains("figure frog-sip's slot mug holds cup, which art.txt gives after it"),
            "{}",
            o.text
        );
        plan("figure cup\nfigure frog-sip\n");
        let o = check(d.path());
        assert_eq!(o.exit, 0, "{}", o.text);
        // A figure the plan leaves out goes after the last it names.
        plan("figure frog-sip\n");
        assert_eq!(check(d.path()).exit, 1);
    }

    #[test]
    fn import_makes_an_actor_a_character_and_its_lines_are_art_txts() {
        let (d, art) = source();
        let actors = import(d.path(), &art).unwrap();
        let names: Vec<&str> = actors.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["frog", "toad"]);
        let frog = &actors[0];
        assert_eq!(frog.sprites, ["sprite-frog-1f@0"]);
        // Both draw the arm: each shares it.
        assert_eq!(frog.shares, ["sprite-arm-24@0"]);
        assert_eq!(actors[1].shares, ["sprite-arm-24@0"]);
        // The figure and its part are the frog's.
        assert_eq!(frog.figures.len(), 2);
        assert!(actor::problems(&actors).is_empty());
        assert!(actor::differs(&actors, &art).is_empty());
        // A pose for the frog can't land in the toad's bank.
        assert!(frog.holds(&["sprite-frog-1f@1"], &actors).is_err());
        // gp theme pose make --actor holds each cell to it.
        let run = d.path().join("pose-run");
        let spec: BTreeMap<String, crate::theme_pose_make::CellSpec> = ["R01", "R02"]
            .into_iter()
            .map(|c| (c.to_owned(), crate::theme_pose_make::CellSpec::default()))
            .collect();
        let p = crate::theme_pose_make::actor_problems(&run, &spec, frog, &actors);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].starts_with("R02: it draws sprite-frog-1f@1, which is actor toad's"),
            "{p:?}"
        );
    }

    #[test]
    fn skin_recolours_the_liked_actors_pictures_onto_the_record_once() {
        let d = tempfile::tempdir().unwrap();
        let themes = d.path().join("frogs/themes");
        let src = themes.join("pond-src");
        let theme = themes.join("pond/theme");
        fs::create_dir_all(theme.join("art")).unwrap();
        let frog = Actor {
            name: "frog".into(),
            sprites: vec!["sprite-frog-1f@0".into()],
            ..Actor::default()
        };
        let toad = Actor {
            name: "toad".into(),
            like: Some("frog".into()),
            recolour: vec![["#20a020".into(), "#a08020".into()]],
            sprites: vec!["sprite-frog-1f@1".into()],
            ..Actor::default()
        };
        actor::write(&src, &frog).unwrap();
        actor::write(&src, &toad).unwrap();
        fs::write(
            theme.join("art.txt"),
            "gp-art 1\npic sprite-frog-1f@0 art/frog-1f.png 32 32 0 0\n",
        )
        .unwrap();
        let mut img = gp_theme::pix::Rgba::new(2, 1);
        img.set(0, 0, [0x20, 0xa0, 0x20, 255]);
        img.set(1, 0, [0xff, 0xff, 0xff, 255]);
        fs::write(theme.join("art/frog-1f.png"), img.png()).unwrap();
        let at = Where {
            game: "frogs".into(),
            theme: "pond".into(),
            games: Some(d.path().to_path_buf()),
            write: true,
        };
        for _ in 0..2 {
            let out = skin(&at, "toad").unwrap();
            assert!(out.text.contains("1 pictures"), "{}", out.text);
        }
        let made = gp_theme::pix::Rgba::load(&theme.join("art/skins/toad/frog-1f.png")).unwrap();
        assert_eq!(made.get(0, 0), [0xa0, 0x80, 0x20, 255]);
        assert_eq!(made.get(1, 0), [0xff, 0xff, 0xff, 255]);
        let rec =
            actor::from_text(&fs::read_to_string(actor::path(&src, "toad")).unwrap()).unwrap();
        assert_eq!(
            rec.art,
            [gp_theme_records::build::Chunk {
                lines: "pic sprite-frog-1f@1 art/skins/toad/frog-1f.png 32 32 0 0".into()
            }]
        );
    }
}
