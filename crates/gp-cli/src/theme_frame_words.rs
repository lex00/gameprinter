//! `gp theme words frame`: one frame's pose and expression words, as the
//! enhance prompt (`gp theme generate --enhance`) would use them, and a
//! way to set or clear them without editing words.toml by hand
//! (enhance-frame-words-command).
//!
//! A frame's words are, first, its character's own (`[[art.cast]]`
//! `frames`, by code or `CODE@BANK`), then the code's (`[art.frames]`,
//! shared by every character drawn with that code, unless they start with
//! another character's name), then the kit's pose for it. Two characters
//! drawn with the same codes each keep their own words under their cast
//! entry.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use gp_evidence::Paths;
use serde_json::json;

use crate::Outcome;
use crate::theme_kit::{Cast, Kit, Local};
use crate::theme_words::{ArtWords, WORDS_FILE, Words};

#[derive(Subcommand)]
pub enum WordsCmd {
    /// One frame's pose and expression words, as `gp theme generate
    /// --enhance` sends them: the character's own (`[[art.cast]]` frames),
    /// else the code's (`[art.frames]`), else the kit's pose. With --set
    /// or --clear it writes them in the game's themes/kit/words.toml,
    /// under the character with --character (so two characters drawn with
    /// the same codes keep their own words), else as the code's. The file
    /// is written again in canonical form: its comments aren't kept, so
    /// say what a word is for in an entry's `note`.
    Frame {
        /// A game's folder, or a game in the games checkout.
        game: std::path::PathBuf,
        /// The frame's code (`4d`), or `4d@1` for the code in one colour
        /// bank (a character's own words only).
        code: String,
        /// The art slot (`entity.customer`): needed only when the code or
        /// the character is in more than one.
        #[arg(long)]
        slot: Option<String>,
        /// The character, by its `[[art.cast]]` name (case aside).
        #[arg(long)]
        character: Option<String>,
        /// The words to set: a plain phrase of the pose and expression.
        #[arg(long, value_name = "WORDS", conflicts_with = "clear")]
        set: Option<String>,
        /// Clear the words, so the next in line are used.
        #[arg(long)]
        clear: bool,
    },
}

/// Where a frame's words came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// The character's own, under its `[[art.cast]]` entry.
    Character,
    /// The code's, in `[art.frames]`.
    Code,
    /// The kit's pose for the frame (the model's).
    Kit,
    /// None: the prompt goes without pose words.
    Nothing,
}

impl Source {
    fn word(self) -> &'static str {
        match self {
            Source::Character => "character",
            Source::Code => "code",
            Source::Kit => "kit",
            Source::Nothing => "none",
        }
    }
}

/// A frame named on the command line: its code and its bank, if any.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Key {
    pub code: String,
    pub bank: Option<u8>,
}

impl Key {
    pub fn parse(s: &str) -> Result<Key> {
        let s = s.trim();
        let (code, bank) = match s.split_once('@') {
            Some((c, b)) => {
                let b: u8 = b.parse().ok().filter(|b| *b <= 3).with_context(|| {
                    format!("`{s}`: a bank is 0 to 3, the sprite flags' low two bits")
                })?;
                (c, Some(b))
            }
            None => (s, None),
        };
        if code.is_empty()
            || !code
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
        {
            bail!("`{s}` isn't a frame code (`4d`, or `4d@1` in bank 1)");
        }
        Ok(Key {
            code: code.to_ascii_lowercase(),
            bank,
        })
    }

    /// Its name as a cast entry's `frames` key.
    pub fn name(&self) -> String {
        match self.bank {
            Some(b) => format!("{}@{b}", self.code),
            None => self.code.clone(),
        }
    }
}

/// Words in canonical form: one space between words, no space or full
/// stop at the ends.
pub fn canonical(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_end_matches('.')
        .trim()
        .to_owned()
}

/// What a frame's words resolved to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub slot: String,
    pub character: Option<String>,
    pub key: String,
    pub words: String,
    pub source: Source,
}

fn cast_of<'a>(aw: &'a ArtWords, name: &str) -> Option<&'a Cast> {
    aw.cast
        .iter()
        .find(|c| c.name.eq_ignore_ascii_case(name.trim()))
}

/// A character's own words for a frame: by `CODE@BANK`, then by code.
pub fn character_words<'a>(cast: &'a Cast, key: &Key) -> Option<&'a str> {
    let banked = key.bank.and_then(|_| cast.frames.get(&key.name()));
    banked
        .or_else(|| cast.frames.get(&key.code))
        .map(String::as_str)
        .filter(|w| !w.trim().is_empty())
}

/// The character's own words `gp theme generate --enhance` sends for a
/// sheet cell's frame, in place of the cell's pose: the cell's character
/// is the one whose name starts its pose, else the first `--character`
/// tag that is a character's name. `None` when it has none of its own.
pub fn enhance_pose(
    words: Option<&Words>,
    slot: &str,
    frame: &str,
    pose: &str,
    tags: &[String],
) -> Option<String> {
    let aw = words?.art.iter().find(|aw| aw.id == slot)?;
    let key = Key::parse(frame).ok()?;
    let c = aw
        .cast
        .iter()
        .find(|c| !c.name.is_empty() && pose.starts_with(c.name.as_str()))
        .or_else(|| tags.iter().find_map(|t| cast_of(aw, t)))?;
    character_words(c, &key).map(str::to_owned)
}

/// The code's words as they read for one character: `None` when they
/// start with another character's name (they are that one's), and
/// without the character's own name when they start with it.
fn code_words_for<'a>(
    aw: &'a ArtWords,
    words: &'a str,
    character: Option<&str>,
) -> Option<&'a str> {
    let owner = aw
        .cast
        .iter()
        .find(|c| !c.name.is_empty() && words.starts_with(c.name.as_str()));
    match (owner, character) {
        (Some(o), Some(me)) if !o.name.eq_ignore_ascii_case(me.trim()) => None,
        (Some(o), _) => Some(words[o.name.len()..].trim_start_matches(':').trim_start()),
        (None, _) => Some(words),
    }
}

/// The slot a frame is in: the one named, else the one whose cast has the
/// character, else the one whose words or kit frames name the code.
fn find_slot(
    words: &Words,
    kit: Option<&Kit>,
    slot: Option<&str>,
    key: &Key,
    character: Option<&str>,
) -> Result<String> {
    if let Some(s) = slot {
        return Ok(s.to_owned());
    }
    let mut found: Vec<String> = Vec::new();
    let mut add = |s: &str| {
        if !found.iter().any(|f| f == s) {
            found.push(s.to_owned());
        }
    };
    if let Some(ch) = character {
        for aw in words.art.iter().filter(|aw| cast_of(aw, ch).is_some()) {
            add(&aw.id);
        }
        if found.is_empty() {
            let names: Vec<String> = words
                .art
                .iter()
                .flat_map(|aw| aw.cast.iter().map(|c| format!("`{}` ({})", c.name, aw.id)))
                .collect();
            bail!(
                "no character `{ch}` in words.toml's [[art.cast]]{}",
                if names.is_empty() {
                    String::new()
                } else {
                    format!(" (its characters: {})", names.join(", "))
                }
            );
        }
    } else {
        for aw in words
            .art
            .iter()
            .filter(|aw| aw.frames.contains_key(&key.code))
        {
            add(&aw.id);
        }
        for a in kit.into_iter().flat_map(|k| &k.art) {
            if a.frame_names.contains(&key.code) {
                add(&a.id);
            }
        }
    }
    match found.len() {
        1 => Ok(found.remove(0)),
        0 => bail!("no slot names frame `{}`: give --slot", key.code),
        _ => bail!(
            "frame `{}` is in more than one slot ({}): give --slot",
            key.code,
            found.join(", ")
        ),
    }
}

/// A frame's words, as the enhance prompt would use them.
pub fn resolve(
    words: &Words,
    kit: Option<&Kit>,
    slot: Option<&str>,
    key: &Key,
    character: Option<&str>,
) -> Result<Resolved> {
    let slot = find_slot(words, kit, slot, key, character)?;
    let aw = words.art.iter().find(|aw| aw.id == slot);
    let mut r = Resolved {
        slot: slot.clone(),
        character: None,
        key: key.name(),
        words: String::new(),
        source: Source::Nothing,
    };
    if let Some(ch) = character {
        let Some(c) = aw.and_then(|aw| cast_of(aw, ch)) else {
            bail!("`{slot}` has no character `{ch}` in words.toml's [[art.cast]]");
        };
        r.character = Some(c.name.clone());
        if let Some(w) = character_words(c, key) {
            r.words = w.to_owned();
            r.source = Source::Character;
            return Ok(r);
        }
    }
    if let Some(w) = aw
        .and_then(|aw| aw.frames.get(&key.code).map(|w| (aw, w)))
        .and_then(|(aw, w)| code_words_for(aw, w, character))
        .filter(|w| !w.trim().is_empty())
    {
        r.words = w.to_owned();
        r.source = Source::Code;
        return Ok(r);
    }
    if let Some(p) = kit
        .and_then(|k| k.art.iter().find(|a| a.id == slot))
        .and_then(|a| {
            let i = a.frame_names.iter().position(|f| *f == key.code)?;
            a.poses.get(i)
        })
        .filter(|p| !p.trim().is_empty())
    {
        r.words = p.clone();
        r.source = Source::Kit;
    }
    Ok(r)
}

/// Sets (`Some`) or clears (`None`) a frame's words: under the character
/// when one is given, else as the code's. Returns whether the file
/// changes. Refuses words holding a denied word.
pub fn set(
    words: &mut Words,
    kit: Option<&Kit>,
    slot: Option<&str>,
    key: &Key,
    character: Option<&str>,
    to: Option<&str>,
) -> Result<bool> {
    let slot = find_slot(words, kit, slot, key, character)?;
    let to = to.map(canonical);
    if let Some(t) = &to {
        if t.is_empty() {
            bail!("--set takes words; to drop them give --clear");
        }
        let d = crate::theme_words::denied(t, &words.deny);
        if !d.is_empty() {
            bail!("\"{t}\" holds {}, which words.toml denies", d.join(", "));
        }
    }
    if character.is_none() && key.bank.is_some() {
        bail!(
            "a code's words in [art.frames] go by code alone; a bank's words are a character's own: give --character"
        );
    }
    let i = match words.art.iter().position(|aw| aw.id == slot) {
        Some(i) => i,
        None if to.is_none() => return Ok(false),
        None if character.is_some() => {
            bail!(
                "`{slot}` has no character `{}` in words.toml's [[art.cast]]",
                character.unwrap_or_default()
            )
        }
        None => {
            words.art.push(ArtWords {
                id: slot.clone(),
                ..ArtWords::default()
            });
            words.art.len() - 1
        }
    };
    let aw = &mut words.art[i];
    let map: &mut BTreeMap<String, String> = match character {
        Some(ch) => {
            let Some(c) = aw
                .cast
                .iter_mut()
                .find(|c| c.name.eq_ignore_ascii_case(ch.trim()))
            else {
                bail!("`{slot}` has no character `{ch}` in words.toml's [[art.cast]]");
            };
            &mut c.frames
        }
        None => &mut aw.frames,
    };
    let name = if character.is_some() {
        key.name()
    } else {
        key.code.clone()
    };
    let before = match &to {
        Some(t) => map.insert(name, t.clone()),
        None => map.remove(&name),
    };
    Ok(before != to)
}

/// The game's kit with its local part, when it can be had: the kit's
/// poses are the last of a frame's words.
fn kit_of(tdir: &Path, paths: &Paths) -> Option<Kit> {
    let (m, _) = crate::theme::read_model(tdir).ok()?;
    let (id, _, _) = crate::theme_kit::manifest(tdir);
    let local: Option<Local> =
        fs::read_to_string(crate::theme_kit::local_dir(paths, &id).join("local.json"))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok());
    crate::theme_kit::kit_with_local(&m, &id, tdir, local.as_ref())
        .ok()
        .map(|(k, _)| k)
}

pub fn run(cmd: &WordsCmd, paths: &Paths) -> Result<Outcome> {
    let WordsCmd::Frame {
        game,
        code,
        slot,
        character,
        set: to,
        clear,
    } = cmd;
    let tdir = crate::theme_kit::template_dir(game)?;
    let key = Key::parse(code)?;
    let file = tdir.join("themes").join("kit").join(WORDS_FILE);
    let mut words = crate::theme_words::load(&tdir)?.unwrap_or_else(|| Words {
        format: "0.1.0".into(),
        ..Words::default()
    });
    let kit = kit_of(&tdir, paths);
    let changed = if to.is_some() || *clear {
        let changed = set(
            &mut words,
            kit.as_ref(),
            slot.as_deref(),
            &key,
            character.as_deref(),
            to.as_deref(),
        )?;
        if changed {
            if let Some(d) = file.parent() {
                fs::create_dir_all(d)?;
            }
            fs::write(&file, to_text(&words)?)
                .with_context(|| format!("writing {}", file.display()))?;
        }
        Some(changed)
    } else {
        None
    };
    let r = resolve(
        &words,
        kit.as_ref(),
        slot.as_deref(),
        &key,
        character.as_deref(),
    )?;
    let who = r
        .character
        .as_deref()
        .map(|c| format!(" for {c}"))
        .unwrap_or_default();
    let mut text = format!(
        "{} {}{who}: {} ({})",
        r.slot,
        r.key,
        if r.words.is_empty() {
            "no words"
        } else {
            &r.words
        },
        match r.source {
            Source::Character => "the character's own",
            Source::Code => "the code's, in [art.frames]",
            Source::Kit => "the kit's pose",
            Source::Nothing => "none: the prompt has no pose words",
        }
    );
    match changed {
        Some(true) => text.push_str(&format!("\nwrote {}", file.display())),
        Some(false) => text.push_str("\nunchanged"),
        None => {}
    }
    Ok(Outcome::ok(
        json!({
            "slot": r.slot,
            "frame": r.key,
            "character": r.character,
            "words": r.words,
            "from": r.source.word(),
            "written": changed.map(|c| c.then(|| file.display().to_string())),
        }),
        text,
    ))
}

/// The words file's text in canonical form.
pub fn to_text(words: &Words) -> Result<String> {
    Ok(toml::to_string(words)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up game, rooftop: one slot of guests, two of them drawn
    /// with the same codes.
    fn rooftop() -> Words {
        toml::from_str(
            r#"
format = "0.1.0"
deny = ["chimney sweep"]

[[art]]
id = "entity.guest"
label = "guest"
note = "the roof's visitors"

[art.frames]
"4d" = "walking left"
"4e" = "the tall one: tipping his hat"

[[art.cast]]
name = "the tall one"
look = "a tall figure in a long coat"

[[art.cast]]
name = "the short one"
look = "a short figure in a cap"
"#,
        )
        .unwrap()
    }

    fn kit() -> Kit {
        let k: Kit = toml::from_str(
            r#"
format = "0.1.0"
game = "rooftop"
model = "rooftop"
screen = [256, 224]
pixel_aspect = "1:1"
[[art]]
id = "entity.guest"
kind = "board-sprite"
role = "guest"
size = [16, 32]
frames = 3
frame_names = ["4d", "4e", "4f"]
timing = ""
colors = ""
anchor = ""
description = "a guest"
poses = ["walking left", "tipping a hat", "standing still"]
"#,
        )
        .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(k.art[0].kind, crate::theme_board_kit::SPRITE);
        k
    }

    fn key(s: &str) -> Key {
        Key::parse(s).unwrap()
    }

    /// enhance-frame-words-command: a frame's words are the character's
    /// own, else the code's (unless another character's name starts
    /// them), else the kit's; set and clear write them under the
    /// character, so two characters drawn with the same code keep their
    /// own, and the file reads back as written.
    #[test]
    fn a_frames_words_are_the_characters_then_the_codes_then_the_kits() {
        let k = kit();
        let mut w = rooftop();
        let r = |w: &Words, code: &str, ch: Option<&str>| {
            resolve(w, Some(&k), None, &key(code), ch).unwrap()
        };

        assert_eq!(r(&w, "4d", None).source, Source::Code);
        assert_eq!(r(&w, "4d", Some("the short one")).words, "walking left");
        // The code's words name the tall one: his, without his name.
        let tall = r(&w, "4E", Some("The Tall One"));
        assert_eq!(
            (tall.source, tall.words.as_str()),
            (Source::Code, "tipping his hat")
        );
        assert_eq!(tall.character.as_deref(), Some("the tall one"));
        // ... and not the short one's: she gets the kit's pose.
        let short = r(&w, "4e", Some("the short one"));
        assert_eq!(
            (short.source, short.words.as_str()),
            (Source::Kit, "tipping a hat")
        );
        assert_eq!(r(&w, "4f", None).source, Source::Kit);
        assert_eq!(r(&w, "4f", None).slot, "entity.guest");

        // Each character's own words for the same code.
        assert!(
            set(
                &mut w,
                Some(&k),
                None,
                &key("4d"),
                Some("the tall one"),
                Some("  wincing,   a drunk flush. ")
            )
            .unwrap()
        );
        assert!(
            set(
                &mut w,
                Some(&k),
                None,
                &key("4d@1"),
                Some("the short one"),
                Some("empty glass, no glasses")
            )
            .unwrap()
        );
        let tall = r(&w, "4d", Some("the tall one"));
        assert_eq!(
            (tall.source, tall.words.as_str()),
            (Source::Character, "wincing, a drunk flush")
        );
        // The short one's are in bank 1 only; in bank 0 she has the code's.
        assert_eq!(
            r(&w, "4d@1", Some("the short one")).words,
            "empty glass, no glasses"
        );
        assert_eq!(r(&w, "4d@0", Some("the short one")).words, "walking left");
        // The tall one's code words in any bank are his code's.
        assert_eq!(
            r(&w, "4d@2", Some("the tall one")).words,
            "wincing, a drunk flush"
        );

        // Written and read back, in canonical form, the note kept.
        let text = to_text(&w).unwrap();
        let back: Words = toml::from_str(&text).unwrap();
        assert_eq!(to_text(&back).unwrap(), text);
        assert_eq!(
            back.art[0].cast[1].frames["4d@1"],
            "empty glass, no glasses"
        );
        assert_eq!(back.art[0].note.as_deref(), Some("the roof's visitors"));
        assert!(!text.contains("poses"), "{text}");

        // Clearing gives the next in line again; a second clear changes nothing.
        assert!(
            set(
                &mut w,
                Some(&k),
                None,
                &key("4d"),
                Some("the tall one"),
                None
            )
            .unwrap()
        );
        assert!(
            !set(
                &mut w,
                Some(&k),
                None,
                &key("4d"),
                Some("the tall one"),
                None
            )
            .unwrap()
        );
        assert_eq!(r(&w, "4d", Some("the tall one")).source, Source::Code);
        assert!(
            set(
                &mut w,
                Some(&k),
                None,
                &key("4f"),
                None,
                Some("standing, arms folded")
            )
            .unwrap()
        );
        assert_eq!(w.art[0].frames["4f"], "standing, arms folded");

        // Refused: a denied word, a bank with no character, no such character.
        let e = set(
            &mut w,
            Some(&k),
            None,
            &key("4d"),
            None,
            Some("a Chimney Sweeps' grin"),
        )
        .unwrap_err();
        assert!(e.to_string().contains("chimney sweep"), "{e}");
        assert!(set(&mut w, Some(&k), None, &key("4d@1"), None, Some("waving")).is_err());
        let e = resolve(&w, Some(&k), None, &key("4d"), Some("the cook")).unwrap_err();
        assert!(e.to_string().contains("the tall one"), "{e}");
        assert!(Key::parse("4d@7").is_err());
    }

    /// enhance-frame-words-command: `--enhance` takes the cell's
    /// character's own words first, the character the one whose name
    /// starts the cell's pose, else a `--character` tag naming one.
    #[test]
    fn the_enhance_prompt_takes_the_characters_own_words_first() {
        let mut w = rooftop();
        set(
            &mut w,
            None,
            None,
            &key("4e"),
            Some("the tall one"),
            Some("winking"),
        )
        .unwrap();
        set(
            &mut w,
            None,
            None,
            &key("4e"),
            Some("the short one"),
            Some("frowning"),
        )
        .unwrap();
        let p = |frame: &str, pose: &str, tags: &[&str]| {
            let tags: Vec<String> = tags.iter().map(|t| (*t).to_owned()).collect();
            enhance_pose(Some(&w), "entity.guest", frame, pose, &tags)
        };
        assert_eq!(
            p("4e", "the tall one: tipping his hat", &[]).as_deref(),
            Some("winking")
        );
        assert_eq!(
            p("4e", "tipping a hat", &["The Short One"]).as_deref(),
            Some("frowning")
        );
        // The pose's name wins over a tag.
        assert_eq!(
            p("4e", "the tall one: tipping his hat", &["the short one"]).as_deref(),
            Some("winking")
        );
        // No character, or none of its own for the frame: the cell's pose.
        assert_eq!(p("4e", "tipping a hat", &[]), None);
        assert_eq!(p("4d", "the tall one: walking", &[]), None);
        assert_eq!(enhance_pose(None, "entity.guest", "4e", "", &[]), None);
    }

    /// enhance-frame-words-command: the command reads its words; --set
    /// and --clear don't go together.
    #[test]
    fn the_frame_command_takes_set_or_clear() {
        use clap::Parser as _;
        let base = ["gp", "theme", "words", "frame", "rooftop", "4d@1"];
        let with = |more: &[&str]| crate::Cli::try_parse_from(base.iter().chain(more));
        assert!(with(&["--character", "the tall one", "--set", "wincing"]).is_ok());
        assert!(with(&["--clear", "--slot", "entity.guest"]).is_ok());
        assert!(with(&[]).is_ok());
        assert!(with(&["--set", "wincing", "--clear"]).is_err());
    }
}
