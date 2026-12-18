//! The pose editor's own reads and writes of a run folder: what each
//! pose's call sent, its colour bank, its pictures, references and parts,
//! its thumbnail and its original. Moved from the mechanic page's server
//! (gp-cli's mechanic/server.rs, which serves the editor's routes with
//! them), so the theme commands that share them need no server.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use gp_evidence::Paths;
use serde_json::{Value, json};

/// The references a pose's next call sends, by tag, as the run's options
/// and the pose's own settings say now: @orig always, @outline with
/// --silhouette, the run's pictures, its look, its face, its extra
/// pictures and each other pose it sends. `["orig"]` for a run with no
/// enhance options kept.
pub fn pose_sent(run: &Path, cell: &str) -> Vec<String> {
    pose_sent_set(run, cell, None)
}

/// [`pose_sent`] for the pose as it would be with its `@outline` and its
/// `@look` set as `set` says (whether the outline goes, and the pose whose
/// picked picture goes as the look) and all else as kept. Nothing is
/// written: `gp theme pose make` plans with it before it changes a pose.
pub fn pose_sent_set(run: &Path, cell: &str, set: Option<(bool, Option<&str>)>) -> Vec<String> {
    let mut refs = vec!["orig".to_owned()];
    let Ok(a) = enhance_args(run) else {
        return refs;
    };
    let mut mine = pose_settings(run, cell);
    if let Some((outline, look)) = set {
        mine.outline = Some(outline);
        mine.look = look.map(str::to_owned);
    }
    if mine.outline.unwrap_or(a.silhouette) {
        refs.push("outline".to_owned());
    }
    if mine.run_refs {
        refs.extend(run_ref_tags(&a));
    }
    if mine.look.is_some() {
        refs.push("look".to_owned());
    }
    if mine.face.is_some() {
        refs.push("face".to_owned());
    }
    if mine.own && gp_mcp::pose::own_picture(run, cell).is_some() {
        refs.push("own".to_owned());
    }
    for (tag, _) in mine.extra.iter().filter_map(|e| extra_file(run, e)) {
        refs.push(tag);
    }
    for p in pose_refs(run, cell) {
        refs.push(format!("pose_{p}"));
    }
    refs
}

/// The poses this server is making now, by run folder and cell.
pub static MAKING: std::sync::Mutex<Vec<(PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

pub fn making_now(run: &Path, cell: &str) -> bool {
    MAKING
        .lock()
        .is_ok_and(|m| m.iter().any(|(r, c)| r == run && c == cell))
}

/// The colour bank a pose is fitted under, or none for a plain fit. This
/// one function decides it for APPROVE and for the fit `gp theme pose
/// make` prints, so both fit a pose the same way.
///
/// The theme may draw a pose's character in one bank (`pic NAME@N` for
/// the cell's first game picture): the fit goes into that bank, so one
/// character of several drawn with the same codes keeps its own pictures
/// (owner 2026-11-29: the cowboy's approved poses went under the plain
/// names, drawn for the other guests, and his own bank-3 pictures stayed
/// old).
///
/// The board says first (row approve-bank-from-the-board: a mistaken bank-3
/// approval left the bartender's NAME@3 lines, and every later APPROVE
/// fitted him under them): `banks` is each sprite picture's colour banks
/// as the game showed them ([`board_banks`]). A picture shown in one bank
/// is one figure's, fitted plain for every bank. With no word from the
/// board on the picture, the theme's line alone, as before.
///
/// A picture shown in several banks is drawn for more than this figure,
/// and a plain fit of it would replace them all (GitHub issue 137: seven
/// poses of a new guest fitted plain broke a later room's pictures). Its
/// bank is, in this order: the character's own ([`pose_bank_for`]'s
/// `said`, kept by `gp theme pose make --bank K`), the theme's `pic
/// NAME@K` line, or the bank another pose of the same character is
/// fitted under by the theme's record. A pose the record says is fitted
/// plain already stays plain. Any other is refused, with the banks the
/// board shows and how to say one.
pub fn pose_bank(
    run: &Path,
    theme: &Path,
    cell: &str,
    banks: Option<&BTreeMap<String, BTreeSet<u8>>>,
) -> Result<Option<u8>, String> {
    let character = pose_character(run, cell);
    let said =
        gp_mcp::layers::read(run).and_then(|l| l.characters.get(&character).and_then(|c| c.bank));
    pose_bank_for(run, theme, cell, banks, &character, said)
}

/// The character a pose's record says it draws, or no name.
pub fn pose_character(run: &Path, cell: &str) -> String {
    gp_mcp::pose::read(run, cell)
        .map(|r| match r.layers {
            Some(p) if !p.character.is_empty() => p.character,
            _ => r.character,
        })
        .unwrap_or_default()
}

/// The cells of the run's sheets, in their order.
pub fn sheet_cells(run: &Path) -> Vec<String> {
    gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|v| {
            v["sheets"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|s| s["cells"].as_array().into_iter().flatten())
                .filter_map(|c| c["cell"].as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

/// [`pose_bank`] for a pose of `character` whose bank is `said`: the
/// words a call is about to keep, which the run folder doesn't hold yet
/// (`gp theme pose make --dry-run`).
pub fn pose_bank_for(
    run: &Path,
    theme: &Path,
    cell: &str,
    banks: Option<&BTreeMap<String, BTreeSet<u8>>>,
    character: &str,
    said: Option<u8>,
) -> Result<Option<u8>, String> {
    // The pose's own figure decides, its first picture (the body; the
    // cowboy's sprite-customer-1a): a part it shares with a figure drawn in
    // another bank (the bartender's tap and legs, owner 2026-11-29: his
    // pour got a second, garbled bank-3 set on the get-ready screen) doesn't.
    let Some(n) = pose_pictures(run, cell).into_iter().next() else {
        return Ok(None);
    };
    // A cell of one colour bank (its figure's picture is `NAME@K`, a cell
    // of the sheets for each bank the board shows the code in) says its
    // bank itself: its fit writes `pic NAME@K` with no bank given, and a
    // character's other bank contradicts it.
    if let Some((base, own)) = gp_look::board::split_banked(&n) {
        return match said {
            Some(k) if k != own => Err(format!(
                "{cell} is the figure the game draws with {base} in colour bank {own}, and {}'s colour bank is {k}: a character is one bank's cells. `gp theme pose banks GAME THEME` lists each bank's cells",
                if character.is_empty() {
                    "the character"
                } else {
                    character
                }
            )),
            _ => Ok(None),
        };
    }
    let shown = banks.and_then(|b| b.get(&n));
    let list = |k: &BTreeSet<u8>| k.iter().map(u8::to_string).collect::<Vec<_>>().join(", ");
    // A bank the board never shows the figure in is no bank of his: a fit
    // under it is drawn nowhere, and the next plain fit puts the picture
    // where the game does draw it (GitHub issue 145: AD05's c2, drawn in
    // bank 1 only, made as a bank-3 character's).
    if let (Some(k), Some(s)) = (said, shown)
        && !s.is_empty()
        && !s.contains(&k)
    {
        return Err(format!(
            "{}'s colour bank is {k}, and the board shows {n} in bank{} {} only: this pose is not his. Make it as the character of bank {}",
            if character.is_empty() {
                "the character"
            } else {
                character
            },
            if s.len() == 1 { "" } else { "s" },
            list(s),
            list(s)
        ));
    }
    if shown.is_some_and(|k| k.len() <= 1) {
        return Ok(None);
    }
    if let Some(k) = said {
        return match shown {
            Some(s) if !s.contains(&k) => Err(format!(
                "{character}'s colour bank is {k}, and the board shows {n} in banks {} only. Say the bank the game draws him in",
                list(s)
            )),
            _ => Ok(Some(k)),
        };
    }
    let dir = art_dir(theme);
    let art = fs::read_to_string(dir.join("art.txt")).unwrap_or_default();
    let line = art.lines().find_map(|l| {
        let w = l.strip_prefix("pic ")?.split_whitespace().next()?;
        let (base, bank) = w.split_once('@')?;
        let bank: u8 = bank.parse().ok()?;
        (base == n && shown.is_none_or(|k| k.contains(&bank))).then_some(bank)
    });
    let Some(shown) = shown else {
        return Ok(line);
    };
    if line.is_some() {
        return Ok(line);
    }
    // The theme's record of its fits: the game pictures each cell gave.
    let made =
        crate::theme_build::side_text(dir, crate::theme_fit_large::MADE_FROM).unwrap_or_default();
    let gave = |c: &str| -> Vec<&str> {
        made.lines()
            .map(|l| l.split_whitespace().collect::<Vec<_>>())
            .filter(|w| w.first() == Some(&"cell") && w.get(2) == Some(&c))
            .flat_map(|w| w.into_iter().skip(3))
            .collect()
    };
    // Another pose of the same character, fitted under a bank.
    if !character.is_empty() {
        for other in sheet_cells(run) {
            if other == cell || pose_character(run, &other) != character {
                continue;
            }
            let Some(m) = pose_pictures(run, &other).into_iter().next() else {
                continue;
            };
            let k = gave(&other).into_iter().find_map(|name| {
                let (base, k) = name.split_once('@')?;
                (base == m).then(|| k.parse::<u8>().ok()).flatten()
            });
            if let Some(k) = k.filter(|k| shown.contains(k)) {
                return Ok(Some(k));
            }
        }
    }
    // A pose fitted plain before this rule stays as it is.
    if gave(cell).contains(&n.as_str()) {
        return Ok(None);
    }
    let whose = if character.is_empty() {
        "this figure's".to_owned()
    } else {
        format!("{character}'s")
    };
    Err(format!(
        "the board shows {n} in colour banks {}, so the game draws more than this figure with its codes, and a plain fit would put the new picture in every one. Nothing says which bank is {whose}: the theme has no `pic {n}@K` line and no other pose of the character is fitted under a bank. Say it with `gp theme pose make GAME THEME --character NAME --bank K ...`, which keeps it for the character, or fit this one pose with `gp theme fit GAMEPATH --sheets RUN/sheets --large -o THEME --only {cell} --bank K`, and the character's other poses take its bank",
        list(shown)
    ))
}

/// Where APPROVE fits a pose of `theme`, and the board's word on colour
/// banks: the folder of the theme the page shows (none when the screen
/// offers no theme of that id, and the fit goes into the theme the run
/// names), and each sprite picture's banks from the sheet `gp theme look
/// sheet` wrote for the game (row approve-bank-from-the-board).
pub fn approve_target(
    paths: &Paths,
    game: &str,
    theme: &str,
) -> (Option<PathBuf>, Option<BTreeMap<String, BTreeSet<u8>>>) {
    let into = crate::cli::cli()
        .own_themes(paths, game)
        .into_iter()
        .find(|(id, _)| id == theme)
        .and_then(|(_, d)| d.parent().map(Path::to_path_buf));
    let banks = board_banks(&crate::theme_board::sheet_dir(&paths.home, game));
    (into, banks)
}

/// The folder of a theme's art.txt: THEME/theme, or THEME itself.
pub fn art_dir(theme: &Path) -> PathBuf {
    let t = theme.join("theme");
    if t.join("art.txt").is_file() {
        t
    } else {
        theme.to_owned()
    }
}

/// Whether a cell of the run's sheets is a part of its picture (its
/// `only` boxes, written by `gp theme pose part`).
pub fn is_part(run: &Path, cell: &str) -> bool {
    gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .is_some_and(|v| {
            v["sheets"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|s| s["cells"].as_array().into_iter().flatten())
                .any(|c| {
                    c["cell"].as_str() == Some(cell)
                        && c["only"].as_array().is_some_and(|b| !b.is_empty())
                })
        })
}

/// A pose's game pictures, as the run's sheets name them: its figure's
/// parts (the first its body), then its grid's pictures.
pub fn pose_pictures(run: &Path, cell: &str) -> Vec<String> {
    let Some(sheets) =
        gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return Vec::new();
    };
    let Some(c) = sheets["sheets"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|s| s["cells"].as_array().into_iter().flatten())
        .find(|c| c["cell"].as_str() == Some(cell))
    else {
        return Vec::new();
    };
    let mut names: Vec<String> = c["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["picture"].as_str().map(str::to_owned))
        .collect();
    for row in c["pictures"].as_array().into_iter().flatten() {
        for n in row.as_array().into_iter().flatten() {
            if let Some(n) = n.as_str() {
                names.push(n.to_owned());
            }
        }
    }
    names
}

/// The colour banks the game showed each sprite picture in, from `gp theme
/// look sheet`'s names.toml in `sheet`: its `[banks]` table, and any
/// `NAME@K` it counted. None when it says nothing of banks (a sheet made
/// before either).
pub fn board_banks(sheet: &Path) -> Option<BTreeMap<String, BTreeSet<u8>>> {
    let t: toml::Table = fs::read_to_string(sheet.join(crate::theme_board::SEEN_FILE))
        .ok()?
        .parse()
        .ok()?;
    let mut out: BTreeMap<String, BTreeSet<u8>> = BTreeMap::new();
    for (n, v) in t
        .get("banks")
        .and_then(|b| b.as_table())
        .into_iter()
        .flatten()
    {
        for k in v.as_array().into_iter().flatten() {
            if let Some(k) = k.as_integer().and_then(|k| u8::try_from(k).ok()) {
                out.entry(n.clone()).or_default().insert(k);
            }
        }
    }
    for n in t
        .get("seen")
        .and_then(|s| s.as_table())
        .into_iter()
        .flatten()
        .map(|(n, _)| n)
    {
        if let Some((base, k)) = n.split_once('@')
            && let Ok(k) = k.parse()
        {
            out.entry(base.to_owned()).or_default().insert(k);
        }
    }
    (!out.is_empty()).then_some(out)
}

/// After a plain fit, the banked pictures it no longer writes: each
/// `NAME@K` of the pose's pictures the board shows in one bank only, its
/// `pic` and `also` lines in art.txt, its file where no other line names
/// it, and its names in made-from.txt (row approve-bank-from-the-board).
/// The names dropped.
pub fn drop_stale_banks(
    run: &Path,
    theme: &Path,
    cell: &str,
    banks: &BTreeMap<String, BTreeSet<u8>>,
) -> Result<Vec<String>, String> {
    let dir = art_dir(theme);
    let art_path = dir.join("art.txt");
    let Ok(art) = fs::read_to_string(&art_path) else {
        return Ok(Vec::new());
    };
    let plain: BTreeSet<String> = pose_pictures(run, cell)
        .into_iter()
        .filter(|n| banks.get(n).is_some_and(|k| k.len() <= 1))
        .collect();
    let stale = |w: &str| {
        w.split_once('@')
            .is_some_and(|(base, k)| plain.contains(base) && k.parse::<u8>().is_ok())
    };
    let mut dropped: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();
    let mut text = String::new();
    for l in art.lines() {
        let t = l.trim_start();
        let words: Vec<&str> = t.split_whitespace().collect();
        if matches!(words.first(), Some(&("pic" | "also")))
            && words.get(1).is_some_and(|w| stale(w))
        {
            if words[0] == "pic" {
                dropped.push(words[1].to_owned());
                if let Some(f) = words.get(2) {
                    files.push((*f).to_owned());
                }
            }
            continue;
        }
        text.push_str(l);
        text.push('\n');
    }
    if dropped.is_empty() {
        return Ok(dropped);
    }
    fs::write(&art_path, &text).map_err(|e| format!("{}: {e}", art_path.display()))?;
    for f in files {
        if !text.split_whitespace().any(|w| w == f) {
            let _ = fs::remove_file(dir.join(&f));
        }
    }
    let rec = dir.join(crate::theme_fit_large::MADE_FROM);
    if let Ok(t) = crate::theme_build::side_text(dir, crate::theme_fit_large::MADE_FROM) {
        let mut out = String::new();
        for l in t.lines() {
            let w: Vec<&str> = l.split_whitespace().collect();
            let at = match w.first() {
                Some(&"cell") => 3,
                Some(&"picture" | &"fit") => 2,
                Some(&"placed" | &"hand") => 1,
                _ => {
                    out.push_str(l);
                    out.push('\n');
                    continue;
                }
            };
            let rest: Vec<&str> = w
                .iter()
                .skip(at)
                .copied()
                .filter(|n| !dropped.iter().any(|d| d == n))
                .collect();
            if !rest.is_empty() {
                out.push_str(&format!(
                    "{} {}\n",
                    w[..at.min(w.len())].join(" "),
                    rest.join(" ")
                ));
            }
        }
        fs::write(&rec, out).map_err(|e| format!("{}: {e}", rec.display()))?;
    }
    Ok(dropped)
}

/// `poses/CELL.refs.json`: the other poses whose originals the pose's
/// calls send as references (`@pose_R01`).
pub fn pose_refs_path(run: &Path, cell: &str) -> PathBuf {
    gp_mcp::pose::refs_path(run, cell)
}

/// The pose's references as kept (`poses/CELL.refs.json`), a table; the
/// first form, a bare list of poses, is its `poses`.
pub fn pose_refs_stored(run: &Path, cell: &str) -> serde_json::Map<String, Value> {
    match fs::read_to_string(pose_refs_path(run, cell))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
    {
        Some(Value::Object(m)) => m,
        Some(Value::Array(a)) => [("poses".to_owned(), Value::Array(a))]
            .into_iter()
            .collect(),
        _ => serde_json::Map::new(),
    }
}

/// One change to a pose's references (`POST api/poses/CELL/refs`). Only
/// the fields the body names change; every other is left as kept, so a
/// page opened before another change can't put back what that change took
/// off (GitHub issue 91: a look cleared on a pose was set again by a page
/// still open from before, which sent it with another change).
///
/// - `outline`, `run_refs`: true or false.
/// - `look`: a pose with a picked result, or null to take it off (kept as
///   `false`, so a character's look anchor doesn't come back in its place).
/// - `hint`: the form of the hint sheet this pose's `@look` is, `figure`,
///   `head` or `colours`, in place of its character's and the theme's; or
///   null for theirs.
/// - `face`: a PNG in the run's `refs` folder, or null.
/// - `own`: true to send the pose's own picked picture as `@own` (a look
///   anchor can't name itself as `@look`; GitHub issue 110), false to stop.
/// - `add_pose`, `remove_pose`: one other pose's original (`@pose_CELL`);
///   `poses`: the whole list.
/// - `remove_extra`: one extra picture by its tag; `extra`: the whole list.
/// - `sentence: true`: each sentence of the pose's kept words that names a
///   reference this call takes off goes too
///   ([`gp_mcp::pose::remove_tag_sentences`]).
///
/// What it says besides the pose: `removed_sentences`, or `sentence_kept`
/// with why none could be taken out.
pub fn pose_refs_change(run: &Path, cell: &str, v: &Value) -> Result<Value, String> {
    let mut kept = pose_refs_stored(run, cell);
    let names = |x: &Value| -> Vec<String> {
        x.as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str().map(str::to_owned))
            .collect()
    };
    let pose_ok = |p: &str| p != cell && pose_thumb(run, p).is_some();
    // The tags this call takes off, for their sentences.
    let mut off: Vec<String> = Vec::new();
    let mut poses = names(kept.get("poses").unwrap_or(&Value::Null));
    if v["poses"].is_array() {
        let now: Vec<String> = names(&v["poses"])
            .into_iter()
            .filter(|p| pose_ok(p))
            .collect();
        off.extend(
            poses
                .iter()
                .filter(|p| !now.contains(p))
                .map(|p| format!("pose_{p}")),
        );
        poses = now;
    }
    if let Some(p) = v["add_pose"].as_str()
        && pose_ok(p)
        && !poses.iter().any(|x| x == p)
    {
        poses.push(p.to_owned());
    }
    if let Some(p) = v["remove_pose"].as_str() {
        poses.retain(|x| x != p);
        off.push(format!("pose_{p}"));
    }
    kept.insert("poses".into(), json!(poses));
    if let Some(on) = v["outline"].as_bool() {
        kept.insert("outline".into(), json!(on));
        if !on {
            off.push("outline".into());
        }
    }
    if let Some(on) = v["run_refs"].as_bool() {
        kept.insert("run_refs".into(), json!(on));
        if !on && let Ok(a) = enhance_args(run) {
            off.extend(
                a.face
                    .iter()
                    .chain(&a.character)
                    .chain(&a.shape)
                    .chain(&a.with)
                    .filter_map(|kv| kv.split_once('=').map(|(t, _)| t.to_owned())),
            );
        }
    }
    if v.get("look").is_some() {
        match v["look"]
            .as_str()
            .filter(|l| *l != cell && picked_picture(run, l).is_some())
        {
            Some(l) => kept.insert("look".into(), json!(l)),
            None => {
                off.push("look".into());
                kept.insert("look".into(), json!(false))
            }
        };
    }
    if v.get("hint").is_some() {
        match v["hint"]
            .as_str()
            .filter(|h| gp_mcp::pose::HINT_FORMS.contains(h))
        {
            Some(h) => kept.insert("hint".into(), json!(h)),
            None => kept.remove("hint"),
        };
    }
    if v.get("face").is_some() {
        let face = v["face"].as_str().filter(|f| face_file(run, f).is_some());
        if face.is_none() {
            off.push("face".into());
        }
        kept.insert("face".into(), json!(face));
    }
    if let Some(on) = v["own"].as_bool() {
        kept.insert("own".into(), json!(on));
        if !on {
            off.push("own".into());
        }
    }
    let mut extra = names(kept.get("extra").unwrap_or(&Value::Null));
    let tag_of = |e: &str| e.split_once('=').map_or(e, |x| x.0).to_owned();
    if v["extra"].is_array() {
        let now: Vec<String> = names(&v["extra"])
            .into_iter()
            .filter(|p| extra_file(run, p).is_some())
            .collect();
        off.extend(extra.iter().filter(|e| !now.contains(e)).map(|e| tag_of(e)));
        extra = now;
    }
    if let Some(t) = v["remove_extra"].as_str() {
        extra.retain(|e| tag_of(e) != t);
        off.push(t.to_owned());
    }
    kept.insert("extra".into(), json!(extra));
    let f = pose_refs_path(run, cell);
    if let Some(d) = f.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::write(&f, Value::Object(kept).to_string()).map_err(|e| format!("{}: {e}", f.display()))?;
    if v["sentence"] != true || off.is_empty() {
        return Ok(json!({}));
    }
    Ok(match gp_mcp::pose::remove_tag_sentences(run, cell, &off) {
        Ok(gone) => json!({"removed_sentences": gone}),
        Err(e) => json!({"sentence_kept": e}),
    })
}

/// A pose's figure as the run's sheets list it: its parts (each `picture`,
/// its `at` in the figure in game pixels, and `flip` where the board draws
/// it flipped) and a part's size, the board's sprite. Null parts for a
/// pose of one picture or none.
pub fn pose_parts(run: &Path, cell: &str) -> (Value, Value) {
    let parts =
        gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|sheets| {
                sheets["sheets"]
                    .as_array()?
                    .iter()
                    .flat_map(|s| s["cells"].as_array().into_iter().flatten())
                    .find(|c| c["cell"].as_str() == Some(cell))
                    .map(|c| c["parts"].clone())
            })
            .filter(|p| p.as_array().is_some_and(|a| !a.is_empty()))
            .unwrap_or(Value::Null);
    (parts, json!(gp_look::board::SPRITE_SIZE))
}

/// A pose's own references (owner 2026-11-29: the references sent should
/// be individualized per pose): whether its @outline goes, whether the
/// run's own pictures (--face, --character, --shape, --ref) go, and the
/// other poses whose originals go. Unset, the outline follows the run and
/// the run's pictures stay home.
#[derive(Default)]
pub struct PoseRefs {
    pub poses: Vec<String>,
    pub outline: Option<bool>,
    pub run_refs: bool,
    /// Another pose whose picked result goes as `@look`, for one rendering
    /// and lighting across a character's poses (owner 2026-11-29: the
    /// cowboy's poses had inconsistent lighting).
    pub look: Option<String>,
    /// A picture of the character's face kept in the run's `refs` folder
    /// (its file name), sent as `@face` (owner 2026-11-30: a close-up of
    /// the bartender, made with only his small whole-figure pose as
    /// `@look`, "doesn't look like the other sprites").
    pub face: Option<String>,
    /// Other pictures of the run's own sent with this pose's calls, each
    /// `TAG=NAME.png` from the run's `refs` folder, as `@TAG` (owner
    /// 2026-11-30: four rounds of a hand described in words never held a
    /// can the model was not shown; "ok try that approach", of sending the
    /// frame's own close look at the hand on the can).
    pub extra: Vec<String>,
    /// Whether the pose's own picked picture goes as `@own`: what a look
    /// anchor, which can't name itself as `@look`, holds its style with
    /// when it is made again (GitHub issue 110).
    pub own: bool,
}

pub fn pose_settings(run: &Path, cell: &str) -> PoseRefs {
    let v: Value = fs::read_to_string(pose_refs_path(run, cell))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(Value::Null);
    let list = |x: &Value| -> Vec<String> {
        x.as_array()
            .into_iter()
            .flatten()
            .filter_map(|p| p.as_str().map(str::to_owned))
            .collect()
    };
    let mut out = if v.is_array() {
        PoseRefs {
            poses: list(&v),
            ..PoseRefs::default()
        }
    } else {
        PoseRefs {
            poses: list(&v["poses"]),
            outline: v["outline"].as_bool(),
            run_refs: v["run_refs"].as_bool().unwrap_or(false),
            look: v["look"].as_str().map(str::to_owned),
            face: v["face"].as_str().map(str::to_owned),
            extra: list(&v["extra"]),
            own: v["own"] == true,
        }
    };
    // A look taken off this pose (`false`) stays off, its character's
    // anchor or not: a look removed in the editor came back.
    out.look = gp_mcp::pose::look_of(run, cell);
    out
}

/// A pose's picked result (its record's picked candidate, else its last).
/// A face picture of the run's own: `RUN/refs/NAME`, a PNG's plain file
/// name (no folder in it), when the file is there.
pub fn face_file(run: &Path, name: &str) -> Option<PathBuf> {
    let plain = !name.is_empty()
        && name.ends_with(".png")
        && !name.contains(['/', '\\'])
        && !name.starts_with('.');
    let f = run.join("refs").join(name);
    (plain && f.is_file()).then_some(f)
}

/// A pose's extra picture `TAG=NAME.png`: its tag (lower-case letters, and
/// none of the tags the editor sends itself) and its file in the run's
/// `refs` folder, when both are sound.
pub fn extra_file(run: &Path, setting: &str) -> Option<(String, PathBuf)> {
    let (tag, name) = setting.split_once('=')?;
    let word = !tag.is_empty()
        && tag.chars().all(|c| c.is_ascii_lowercase())
        && !["orig", "outline", "look", "face", "own"].contains(&tag);
    let f = face_file(run, name)?;
    word.then(|| (tag.to_owned(), f))
}

pub fn picked_picture(run: &Path, cell: &str) -> Option<PathBuf> {
    let sha = gp_mcp::pose::read(run, cell)
        .map(|r| r.picked)
        .filter(|p| !p.is_empty())
        .or_else(|| gp_mcp::pose::candidates(run, cell).pop().map(|c| c.sha256))?;
    let f = gp_mcp::pose::picture(run, cell, &sha);
    f.is_file().then_some(f)
}

pub fn pose_refs(run: &Path, cell: &str) -> Vec<String> {
    pose_settings(run, cell).poses
}

/// A pose's picture for the editor's lists (owner 2026-11-29: a sprite
/// editor shows its sprites as pictures): the original kept at 4x
/// (`poses/CELL/original.png`), else the piece an enhance run cut for it
/// (`RUN/pieces/CELL.png`), else the cell's own place on its sheet
/// (`RUN/sheets/sheets.json`'s rect on the sheet's image).
pub fn pose_thumb(run: &Path, cell: &str) -> Option<Vec<u8>> {
    let safe = gp_mcp::pose::safe(cell);
    for f in [
        gp_mcp::pose::original_path(run, cell),
        run.join("pieces").join(format!("{safe}.png")),
    ] {
        if let Ok(b) = fs::read(&f) {
            return Some(b);
        }
    }
    let sheets: Value = serde_json::from_str(
        &gp_theme_records::sheets::read_text(&gp_mcp::pose::real(&run.join("sheets/sheets.json")))
            .ok()?,
    )
    .ok()?;
    for s in sheets["sheets"].as_array()? {
        for c in s["cells"].as_array().into_iter().flatten() {
            if c["cell"].as_str() != Some(cell) {
                continue;
            }
            let r: Vec<u32> = c["rect"]
                .as_array()?
                .iter()
                .filter_map(|n| n.as_u64().map(|n| n as u32))
                .collect();
            let [x, y, w, h] = r[..] else { return None };
            let img =
                gp_theme::pix::Rgba::load(&run.join("sheets").join(s["image"].as_str()?)).ok()?;
            let mut out = gp_theme::pix::Rgba::new(w, h);
            for j in 0..h.min(img.height.saturating_sub(y)) {
                for i in 0..w.min(img.width.saturating_sub(x)) {
                    out.set(i, j, img.get(x + i, y + j));
                }
            }
            return Some(out.png());
        }
    }
    None
}

/// What makes a pose's original with no call, in a colour bank or in
/// none: gp theme generate's [`crate::theme_generate::keep_original`],
/// but in the tests, which have no ROM to cut a piece from.
pub type Keeper = Arc<dyn Fn(&Path, &str, Option<u8>) -> Result<(), String> + Send + Sync>;

/// The tests' keepers, by run folder.
#[cfg(any(test, feature = "test-support"))]
pub static ORIGINAL_KEEPERS: Mutex<Vec<(PathBuf, Keeper)>> = Mutex::new(Vec::new());

pub fn original_keeper(run: &Path) -> Keeper {
    #[cfg(any(test, feature = "test-support"))]
    if let Some((_, k)) = ORIGINAL_KEEPERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(r, _)| r == run)
    {
        return k.clone();
    }
    let _ = run;
    Arc::new(crate::theme_generate::keep_original)
}

/// What makes the originals of `run`'s poses in a test.
#[cfg(any(test, feature = "test-support"))]
pub fn keeper_in_test(run: &Path, keeper: Keeper) {
    let mut all = ORIGINAL_KEEPERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    all.retain(|(r, _)| r != run);
    all.push((run.to_owned(), keeper));
}

/// What a pose's colour bank is decided from: the theme folder APPROVE
/// fits it into, and the banks the board shows each sprite picture in.
pub struct BankCtx {
    pub theme: PathBuf,
    pub banks: Option<BTreeMap<String, BTreeSet<u8>>>,
}

/// [`BankCtx`] of a game's theme, read as APPROVE's route reads it
/// ([`approve_target`]): the theme the screen offers, else the theme the
/// run's enhance options name, else no theme's lines at all.
pub fn bank_ctx(paths: &Paths, game: &str, theme: &str, run: &Path) -> BankCtx {
    let (into, banks) = approve_target(paths, game, theme);
    BankCtx {
        theme: into
            .or_else(|| enhance_args(run).ok().and_then(|a| a.theme))
            .unwrap_or_else(|| run.to_owned()),
        banks,
    }
}

/// The colour bank a pose's piece is cut in: its original, its outline
/// and what its call sends (GitHub issue 137). It is the bank of its fit
/// ([`pose_bank`]), so a pose is one character from its original to its
/// `pic` line. None is the colours the game showed the picture in most,
/// as before: a picture of one bank, and every approved pose, whose kept
/// original and record stay as they are. An error is a pose of several
/// banks with none said: no call is made for it.
///
/// A cell of one colour bank (its figure's picture is `NAME@K`) is cut in
/// that bank, approved or not: `gp theme pose sheet --banks` marks it OWN
/// (GitHub issue 217: M01 and AF01 to AF05 had no column marked).
pub fn piece_bank(run: &Path, ctx: &BankCtx, cell: &str) -> Result<Option<u8>, String> {
    let own = pose_pictures(run, cell)
        .into_iter()
        .next()
        .and_then(|n| gp_look::board::split_banked(&n).map(|(_, k)| k));
    if gp_mcp::pose::approved(run, cell) {
        return Ok(own);
    }
    pose_bank(run, &ctx.theme, cell, ctx.banks.as_ref()).map(|b| b.or(own))
}

/// The banks the board shows a pose's first picture in, lowest first;
/// none when the board says nothing of it.
pub fn pose_banks_shown(run: &Path, ctx: &BankCtx, cell: &str) -> Vec<u8> {
    pose_pictures(run, cell)
        .first()
        .map(|n| gp_look::board::split_banked(n).map_or(n.as_str(), |(base, _)| base))
        .and_then(|n| ctx.banks.as_ref()?.get(n))
        .map(|k| k.iter().copied().collect())
        .unwrap_or_default()
}

/// What cuts a pose's piece in one colour bank for `gp theme pose sheet
/// --banks`: [`crate::theme_generate::cut_in_bank`], but in the tests.
pub type Cutter = Arc<dyn Fn(&Path, &str, u8, &Path) -> Result<(), String> + Send + Sync>;

#[cfg(any(test, feature = "test-support"))]
pub static BANK_CUTTERS: Mutex<Vec<(PathBuf, Cutter)>> = Mutex::new(Vec::new());

/// What cuts the pieces of `run`'s poses in a test.
#[cfg(any(test, feature = "test-support"))]
pub fn cutter_in_test(run: &Path, cutter: Cutter) {
    let mut all = BANK_CUTTERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    all.retain(|(r, _)| r != run);
    all.push((run.to_owned(), cutter));
}

/// A pose's original in the colour bank `bank`, as a picture: cut now
/// into `RUN/pieces/CELL.bankK.png`, outside any repo, with no call. It
/// is no pose's kept original.
pub fn pose_in_bank(run: &Path, cell: &str, bank: u8) -> Result<gp_theme::pix::Rgba, String> {
    let out = run
        .join("pieces")
        .join(format!("{}.bank{bank}.png", gp_mcp::pose::safe(cell)));
    if let Some(d) = out.parent() {
        fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    #[cfg(any(test, feature = "test-support"))]
    let hook = BANK_CUTTERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .iter()
        .find(|(r, _)| r == run)
        .map(|(_, c)| c.clone());
    #[cfg(not(any(test, feature = "test-support")))]
    let hook: Option<Cutter> = None;
    match hook {
        Some(cut) => cut(run, cell, bank, &out)?,
        None => crate::theme_generate::cut_in_bank(run, cell, Some(bank), &out)?,
    }
    gp_theme::pix::Rgba::load(&out).map_err(|e| format!("{}: {e}", out.display()))
}

/// How long a pose whose original could not be made is not tried again:
/// a list of hundreds of poses asks for each one's picture at once, and
/// with no ROM every try starts a process that fails.
pub const ORIGINAL_RETRY: std::time::Duration = std::time::Duration::from_secs(30);

/// The originals being made, one at a time, and the poses whose original
/// could not be made, with why and when.
#[allow(clippy::type_complexity)]
pub static ORIGINALS: Mutex<Vec<(PathBuf, String, String, std::time::Instant)>> =
    Mutex::new(Vec::new());

/// Whether a kept original was cut in other colours than the pose's bank
/// `bank` and may be cut again: only a pose that is not approved and has
/// no candidate, since a candidate is compared with the original it was
/// made from. What cut it is the last line of `poses/CELL.origs.jsonl`.
pub fn original_stale(run: &Path, cell: &str, bank: Option<u8>) -> bool {
    let Some(k) = bank else {
        return false;
    };
    !gp_mcp::pose::approved(run, cell)
        && gp_mcp::pose::candidates(run, cell).is_empty()
        && crate::theme_pose_refs::read_made(run, cell)
            .last()
            .is_some_and(|m| !m.parts.iter().any(|p| p.contains(&format!("@{k}@"))))
}

/// A pose's original (`poses/CELL/original.png`), made now when the run
/// keeps none (GitHub issue 140): cut from the pose's cell of the sheets
/// by the code GENERATE uses and kept where GENERATE keeps it, with no
/// call and no line of the ledger. With `ctx` it is cut in the pose's
/// colour bank ([`piece_bank`]; a pose of several banks with none said
/// is cut in the colours the game showed it in most, so the page is not
/// empty), and one kept in other colours is cut again when no candidate
/// was made from it ([`original_stale`]). Any other kept original is
/// never made again. The error says in words why none can be made. The
/// pose editor's routes and `gp theme pose sheet` ask this one function.
/// `gp theme pose make --dry-run` does not, since it writes nothing.
pub fn pose_original(run: &Path, cell: &str, ctx: Option<&BankCtx>) -> Result<PathBuf, String> {
    let f = gp_mcp::pose::original_path(run, cell);
    let bank = ctx.and_then(|c| piece_bank(run, c, cell).ok().flatten());
    let kept = |f: &Path| f.is_file() && !original_stale(run, cell, bank);
    if kept(&f) {
        return Ok(f);
    }
    if cell.is_empty() || gp_mcp::pose::safe(cell) != cell {
        return Err(format!("{cell:?} is no pose's name"));
    }
    // One at a time: each is a process that draws the game.
    let mut failed = ORIGINALS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if kept(&f) {
        return Ok(f);
    }
    failed.retain(|(.., at)| at.elapsed() < ORIGINAL_RETRY);
    if let Some((_, _, why, _)) = failed.iter().find(|(r, c, ..)| r == run && c == cell) {
        // One kept in other colours is still an original to show.
        return if f.is_file() { Ok(f) } else { Err(why.clone()) };
    }
    // A pose being made keeps its original itself, in a moment.
    let made = if making_now(run, cell) {
        Err(format!(
            "{cell} is being made now, and that call keeps its original"
        ))
    } else {
        original_keeper(run)(run, cell, bank)
    };
    match made {
        Ok(()) if f.is_file() => Ok(f),
        Ok(()) => Err(format!("{cell}: no original was made")),
        Err(e) => {
            failed.push((
                run.to_owned(),
                cell.to_owned(),
                e.clone(),
                std::time::Instant::now(),
            ));
            if f.is_file() { Ok(f) } else { Err(e) }
        }
    }
}

/// The options the run's last enhance run kept (`RUN/poses/enhance.json`).
pub fn enhance_args(run: &Path) -> Result<crate::theme_generate::GenerateArgs, String> {
    let home = gp_evidence::Paths::from_env().ok().map(|p| p.home);
    enhance_args_in(run, home.as_deref())
}

/// [`enhance_args`] with `home` the folder a source's `$GP_HOME` names.
pub(crate) fn enhance_args_in(
    run: &Path,
    home: Option<&Path>,
) -> Result<crate::theme_generate::GenerateArgs, String> {
    let f = crate::theme_generate::enhance_args_path(run);
    let t = fs::read_to_string(&f).map_err(|_| {
        format!(
            "{} isn't there: make a first round of this theme with gp theme generate --enhance --run {}",
            f.display(),
            run.display()
        )
    })?;
    let a: crate::theme_generate::GenerateArgs =
        serde_json::from_str(&t).map_err(|e| format!("{}: {e}", f.display()))?;
    // A theme source's options name their paths from the source (GitHub
    // issue 276) and the home's as `$GP_HOME/REST`; one written before
    // names them whole, and is read as is.
    let a = match crate::theme_generate::args_source(&f) {
        Some(src) => crate::theme_generate::source_args_read(a, &src, home),
        None => a,
    };
    Ok(crate::theme_generate::in_linked_folders(run, a))
}

/// Every record of the run folder `run`, by its file's name.
pub fn records(run: &Path) -> Vec<gp_mcp::pose::Record> {
    let mut names: Vec<String> = fs::read_dir(gp_mcp::pose::real_dir(&run.join("poses")))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".toml").map(str::to_owned))
        .collect();
    names.sort();
    names
        .iter()
        .filter_map(|n| gp_mcp::pose::read(run, n))
        .collect()
}

/// The tags of the run's own reference pictures (`--face`, `--character`,
/// `--shape`, `--with`), as its last enhance run named them.
pub fn run_ref_tags(a: &crate::theme_generate::GenerateArgs) -> Vec<String> {
    a.face
        .iter()
        .chain(&a.character)
        .chain(&a.shape)
        .chain(&a.with)
        .filter_map(|kv| kv.split_once('=').map(|(t, _)| t.to_owned()))
        .collect()
}

/// The form of the hint sheet a pose's `@look` is, by name: the pose's
/// own, else its character's, else the theme's, and `figure` where none
/// says.
pub fn hint_form(run: &Path, cell: &str) -> String {
    let f = gp_mcp::layers::look_form_of(run, cell);
    match f.trim() {
        "head" => "head",
        "colours" | "colors" => "colours",
        _ => "figure",
    }
    .to_owned()
}

/// Test helpers the pose editor's tests share, here and in gp-cli's
/// mechanic page server's.
#[cfg(any(test, feature = "test-support"))]
pub mod tests {
    use std::net::TcpListener;

    use serde_json::json;

    /// A made-up figure: a box of one colour on the key colour.
    pub fn figure(colour: [u8; 4]) -> gp_theme::pix::Rgba {
        let mut p = gp_theme::pix::Rgba::new(32, 32);
        p.pixels.fill([255, 0, 255, 255]);
        for y in 4..28 {
            for x in 4..28 {
                p.set(x, y, colour);
            }
        }
        p
    }

    /// A stand-in for the image service on this machine, as
    /// theme_generate's tests have one: each text_to_image is a task that
    /// has succeeded at once, its output a small picture of a figure, of
    /// another colour each task. A request whose words hold `refuse-this`
    /// is answered HTTP 400 with the service's too-long reply. Every
    /// request is said on the channel.
    pub fn stand_in_service() -> (String, std::sync::mpsc::Receiver<String>) {
        use std::io::{Read as _, Write as _};
        const REFUSAL: &str = r#"{"error":"Validation of body failed","issues":[{"code":"too_big","maximum":4000,"path":["promptText"],"message":"Too big: expected string to have <=4000 characters"}]}"#;
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let me = base.clone();
        std::thread::spawn(move || {
            let mut tasks = 0u32;
            for s in l.incoming() {
                let Ok(mut s) = s else { continue };
                let mut req = Vec::new();
                let mut buf = [0u8; 4096];
                let head_end = loop {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break None;
                    }
                    req.extend_from_slice(&buf[..n]);
                    if let Some(i) = req.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(i + 4);
                    }
                };
                let Some(head_end) = head_end else { continue };
                let head = String::from_utf8_lossy(&req[..head_end]).to_string();
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                while req.len() < head_end + len {
                    let n = s.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    req.extend_from_slice(&buf[..n]);
                }
                let mut words = head.split_whitespace();
                let (method, path) = (
                    words.next().unwrap_or("").to_owned(),
                    words.next().unwrap_or("").to_owned(),
                );
                let _ = tx.send(format!("{method} {path}"));
                let said = String::from_utf8_lossy(&req[head_end..]).to_string();
                let (status, kind, body): (&str, &str, Vec<u8>) =
                    if method == "POST" && said.contains("refuse-this") {
                        ("400 Bad Request", "application/json", REFUSAL.into())
                    } else if method == "POST" {
                        tasks += 1;
                        (
                            "200 OK",
                            "application/json",
                            json!({"id": format!("t{tasks}")}).to_string().into(),
                        )
                    } else if path == "/v1/organization" {
                        (
                            "200 OK",
                            "application/json",
                            json!({"creditBalance": 100_000}).to_string().into(),
                        )
                    } else if let Some(t) = path.strip_prefix("/v1/tasks/") {
                        let out = format!("{me}/out/{t}.png");
                        (
                            "200 OK",
                            "application/json",
                            json!({"status": "SUCCEEDED", "output": [out]})
                                .to_string()
                                .into(),
                        )
                    } else {
                        let n: u8 = path
                            .trim_start_matches("/out/t")
                            .trim_end_matches(".png")
                            .parse()
                            .unwrap_or(0);
                        ("200 OK", "image/png", figure([20 * n, 60, 200, 255]).png())
                    };
                let _ = write!(
                    s,
                    "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = s.write_all(&body);
            }
        });
        (base, rx)
    }
}
