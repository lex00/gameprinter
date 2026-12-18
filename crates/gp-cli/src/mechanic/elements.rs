//! The pose editor's routes for a theme's element records (GitHub issue
//! 139; docs/mechanic-page.md, "Room pieces and other pictures"): the
//! pictures of a theme that are no pose's, each with a record in
//! `GAME/themes/THEME-src/elements`. Each route is a thin caller of what
//! a `gp theme element` command runs, on the folders that command reads
//! (the games checkout's `GAME/themes/THEME/theme` and `THEME-src`).
//!
//! | Route (`?look=THEME`) | What |
//! |---|---|
//! | `GET api/elements` | Every record: id, class, kind, outputs, approved, kept, candidates |
//! | `GET api/elements/ID` | One record: its words, its plan, its candidates, each output |
//! | `GET api/elements/ID/shipped.png` | An output as the theme ships it (`&output=FILE`, default the first) |
//! | `GET api/elements/ID/SHA.png` | A candidate's picture as the model made it |
//! | `GET api/elements/ID/built/SHA.png` | A candidate's output as the record's steps built it (`&output=FILE`) |
//! | `GET api/elements/ID/ref/TAG` | A reference the record's call sends |
//! | `GET api/elements/ID/in-place.png` | An output in place, old beside new (`&candidate=SHA`, `&output=FILE`) |
//! | `GET api/elements/ID/original.png` | The game's own picture of an output (`&output=FILE`), from the run folder |
//! | `GET api/elements/ID/original-outline.png` | That picture's silhouette, black on white |
//! | `POST api/elements/ID/references` | One change to what the record's call sends: `{"remove": TAG}`, or `{"output", "orig": BOOL}` or `{"output", "outline": BOOL}` |
//! | `POST api/elements/ID/generate` | `{"words", "models", "count"}`: `gp theme element generate --yes` |
//! | `POST api/elements/ID/upload` | `{"png": BASE64, "name"}`: `gp theme picture upload --png FILE --write` |
//! | `POST api/elements/ID/nudge` | `{"sha256", "by": [DX, DY], "scale": PERCENT}`: `gp theme element nudge --candidate SHA --by DX,DY --scale PERCENT --write` |
//! | `POST api/elements/ID/grow` | `{"sha256"}`: `gp theme element grow --to-fit SHA --copy PAGECOPY --write` |
//! | `POST api/elements/ID/approve` | `{"sha256"}`: `gp theme element approve --candidate SHA --write`; the pending page adds `"by": "page"` and `seen_approved`, which refuse a stale press and keep the verdict |
//!
//! GENERATE is paid. It is the person's own press: the server refuses a
//! POST from another origin before any route is reached
//! (`server::handle`), which is the rule the pose editor's GENERATE holds
//! to. The words typed in the page are written to the record's own words
//! with `element::write` before the call. The call runs in a thread of
//! its own, and its state is `RUN/elements/ID.making.json` in the home's
//! run folder of the theme.
//!
//! APPROVE writes the theme's files and the record into the games
//! checkout, as the command does. It raises no card: the pose editor's
//! card (`approve_card.rs`) brings a fit of the page's copy of a theme
//! and a pose's run folder, and an element has neither.

use std::fs;
use std::path::{Path, PathBuf};

use gp_mcp::element::{self, Record, Source, Step};
use gp_mcp::layers;
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use super::http::{Request, Response};
use crate::theme_element::Folders;
use crate::theme_element_item as item;
use gp_evidence::Paths;

/// What the reply to an APPROVE says of where it landed.
pub(crate) const LANDED: &str = "written into the games checkout, as gp theme element approve --write writes them: the theme's files (an output nothing draws or reads goes under the source's elements/unshipped instead) and the record. No card was raised, so the change waits there to be committed";

/// A record's kind, as the page names it: `prompt` (an image model made
/// it), `adopted` (the theme ships it and gp cannot make it), `script` (a
/// kept script draws it), `drawn` (gp draws it from shapes) or `derived`
/// (gp makes it from other pictures by steps).
pub(crate) fn kind(r: &Record) -> &'static str {
    match &r.source {
        Source::Prompt(_) => "prompt",
        Source::Adopted(_) => "adopted",
        _ if r.steps.iter().any(|s| matches!(s, Step::Script { .. })) => "script",
        s => s.kind(),
    }
}

/// For a record no model made: why it cannot be made again from words.
/// None for a prompt record.
pub(crate) fn why_not(r: &Record) -> Option<&'static str> {
    match kind(r) {
        "prompt" => None,
        "adopted" => Some(
            "No model made this picture. The theme ships it as it is, and it cannot be made again from words.",
        ),
        "script" => Some(
            "No model made this picture. A script draws it, and it cannot be made again from words.",
        ),
        "drawn" => Some(
            "No model made this picture. gp draws it from the shapes in its record, and it cannot be made again from words.",
        ),
        _ => Some(
            "No model made this picture. gp makes it from other pictures by its record's steps, and it cannot be made again from words.",
        ),
    }
}

/// The key the server's list of what it is making now keeps an element
/// under, beside the poses' cells (`server::making_set`).
fn making_key(id: &str) -> String {
    format!("element:{id}")
}

/// `RUN/elements/ID.making.json`: the page's GENERATE for the element, as
/// it stands.
fn making_path(run: &Path, id: &str) -> PathBuf {
    run.join("elements").join(format!("{id}.making.json"))
}

fn now_ms() -> u64 {
    gp_mcp::asks::now_ms()
}

/// The words the page's box holds for a prompt record, and where they are
/// kept: the record's own words (`[source.own]`'s `element`), else its
/// whole prompt.
fn words_of(p: &element::Prompt) -> (String, &'static str) {
    match p.own.get(layers::ELEMENT) {
        Some(t) if !t.trim().is_empty() => (t.clone(), "own"),
        _ if p.prompt != element::UNKNOWN => (p.prompt.clone(), "prompt"),
        _ => (String::new(), "own"),
    }
}

/// What a call of `gp theme element generate` is asked from the page.
fn ask<'a>(
    game: &'a str,
    theme: &'a str,
    id: &'a str,
    models: &'a [String],
    count: u32,
    dry_run: bool,
) -> item::Generate<'a> {
    item::Generate {
        game,
        theme,
        id,
        models,
        count,
        dry_run,
        // The press on the page is the person's yes.
        yes: true,
        budget: None,
        run: None,
        api: crate::theme_runway::API,
        poll_ms: if cfg!(test) { 1 } else { 2000 },
        seed: None,
    }
}

/// How long an original that could not be cut is not tried again: each
/// try may lift the game.
const ORIGINAL_RETRY: std::time::Duration = std::time::Duration::from_secs(30);

/// The originals that could not be cut, by run folder and file, with why
/// and when. The lock is held while one is cut, so one lift runs at a
/// time.
#[allow(clippy::type_complexity)]
static NO_ORIGINAL: std::sync::Mutex<Vec<(PathBuf, String, String, std::time::Instant)>> =
    std::sync::Mutex::new(Vec::new());

/// An output's original for the page: the one the run folder keeps, cut
/// now when it keeps none or the room rules changed
/// ([`crate::theme_element_original::find_for`]), or why there is none.
/// A failure is remembered for [`ORIGINAL_RETRY`].
fn original_of(
    paths: &Paths,
    f: &Folders,
    game: &str,
    run: &Path,
    file: &str,
) -> Result<crate::theme_element_original::Kept, String> {
    let mut failed = NO_ORIGINAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    failed.retain(|(.., at)| at.elapsed() < ORIGINAL_RETRY);
    if let Some((_, _, why, _)) = failed.iter().find(|(r, x, ..)| r == run && x == file) {
        // One kept since (by `gp theme element original`) is read; no
        // lift is tried.
        let why = why.clone();
        return crate::theme_element_original::find(run, &f.theme, file, &mut |_: &[String]| {
            Err(why.clone())
        });
    }
    let found = crate::theme_element_original::find_for(paths, f, game, run, file, None);
    if let Err(why) = &found {
        failed.push((
            run.to_owned(),
            file.to_owned(),
            why.clone(),
            std::time::Instant::now(),
        ));
    }
    found
}

/// The tags of the record's references that send the original of `file`
/// and its silhouette: (`orig:FILE`, `outline:orig:FILE`).
fn original_refs(p: &element::Prompt, file: &str) -> (Option<String>, Option<String>) {
    let tag_of = |from: String| {
        p.references
            .iter()
            .find(|x| x.from == from)
            .map(|x| x.tag.clone())
    };
    (
        tag_of(format!("orig:{file}")),
        tag_of(format!("outline:orig:{file}")),
    )
}

/// One change to what a prompt record's call sends, written to the
/// record: `{"remove": TAG}` takes that reference off;
/// `{"output": FILE, "orig": BOOL}` sends or stops sending the game's own
/// picture of the output as `@orig` (`from = "orig:FILE"`); and
/// `{"output": FILE, "outline": BOOL}` its silhouette as `@outline`
/// (`from = "outline:orig:FILE"`), in place of a silhouette of another
/// picture under that tag. What it did, in words.
fn change_references(f: &Folders, id: &str, body: &Value) -> Result<String, String> {
    let mut r = element::read(&f.src, id)?;
    let outputs: Vec<String> = r.outputs.iter().map(|o| o.file.clone()).collect();
    let Source::Prompt(p) = &mut r.source else {
        return Err(format!(
            "{id} is a {} record: only a prompt record's call sends references",
            kind(&r)
        ));
    };
    let said = if let Some(tag) = body["remove"].as_str() {
        let Some(i) = p.references.iter().position(|x| x.tag == tag) else {
            return Err(format!("{id} sends no reference @{tag}"));
        };
        let gone = p.references.remove(i);
        let named = gp_mcp::pose::dangling(&words_of(p).0, &[]).contains(&gone.tag);
        format!(
            "@{} ({}) is not sent any more{}",
            gone.tag,
            gone.from,
            if named {
                format!(
                    ". The words still name @{}: take its sentence out, or GENERATE is refused",
                    gone.tag
                )
            } else {
                String::new()
            }
        )
    } else {
        let (what, on) = match (body["orig"].as_bool(), body["outline"].as_bool()) {
            (Some(on), None) => ("orig", on),
            (None, Some(on)) => ("outline", on),
            _ => {
                return Err(
                    "say one change: {\"remove\": TAG}, {\"output\": FILE, \"orig\": true or false} or {\"output\": FILE, \"outline\": true or false}"
                        .to_owned(),
                );
            }
        };
        let file = match body["output"].as_str() {
            Some(o) if outputs.iter().any(|x| x == o) => o.to_owned(),
            Some(o) => return Err(format!("{id} writes no output {o}")),
            None => outputs
                .first()
                .cloned()
                .ok_or_else(|| format!("{id} has no output"))?,
        };
        let (tag, from) = if what == "orig" {
            (item::ORIG_TAG, format!("orig:{file}"))
        } else {
            (item::OUTLINE_TAG, format!("outline:orig:{file}"))
        };
        let at = p.references.iter().position(|x| x.from == from);
        match (on, at) {
            (true, Some(_)) => format!("@{tag} ({from}) is sent already"),
            (false, None) => format!("{from} is not sent"),
            (false, Some(i)) => {
                let gone = p.references.remove(i);
                format!("@{} ({from}) is not sent any more", gone.tag)
            }
            (true, None) => {
                let new = element::Reference {
                    tag: tag.to_owned(),
                    sha256: element::UNKNOWN.to_owned(),
                    from: from.clone(),
                    source_sha256: String::new(),
                };
                match p.references.iter().position(|x| x.tag == tag) {
                    // A silhouette of another picture under the same tag
                    // gives way to the original's.
                    Some(i)
                        if what == "outline" && p.references[i].from.starts_with("outline:") =>
                    {
                        let was = std::mem::replace(&mut p.references[i], new);
                        format!(
                            "@{tag} is now the silhouette of the original ({from}), in place of {}",
                            was.from
                        )
                    }
                    Some(i) => {
                        return Err(format!(
                            "{id} sends another picture as @{tag} already ({}): REMOVE it first",
                            p.references[i].from
                        ));
                    }
                    None => {
                        p.references.push(new);
                        format!("@{tag} ({from}) is sent from the next call on")
                    }
                }
            }
        }
    };
    let wrong = element::problems(&r);
    if !wrong.is_empty() {
        return Err(format!(
            "{id}'s record would have something wrong: {}",
            wrong.join("; ")
        ));
    }
    element::write(&f.src, &r)?;
    Ok(said)
}

/// The element's line in the list.
fn line(f: &Folders, run: &Path, r: &Record) -> Value {
    json!({
        "id": r.id,
        "class": crate::theme_catalogue::element_class(r).0.key(),
        "kind": kind(r),
        "regenerable": why_not(r).is_none(),
        "outputs": r.outputs.iter().map(|o| json!({
            "file": o.file,
            "size": o.size,
            "there": crate::theme_element::output_file(f, &o.file).is_file(),
            "room_piece": o.feeds.iter().any(|x| x.starts_with("stage_piece ")),
        })).collect::<Vec<_>>(),
        "approved": r.approved.is_some(),
        "kept": r.kept.is_some(),
        "candidates": element::candidates(&f.src, &r.id).len(),
        "making": super::server::making_now(run, &making_key(&r.id)),
    })
}

/// One element, for the page: its record's words, what its next call
/// would send, its candidates oldest first and each output.
fn show(paths: &Paths, f: &Folders, game: &str, theme: &str, r: &Record) -> Value {
    let run = gp_mcp::pose::run_dir(&paths.home, game, theme);
    let mut v = line(f, &run, r);
    v["note"] = json!(r.note);
    v["scene"] = json!(r.scene);
    v["why_not"] = json!(why_not(r));
    v["problems"] = json!(element::problems(r));
    v["kept_says"] = json!(r.kept.as_ref().map(element::Kept::words));
    v["approved_at_ms"] = json!(r.approved.as_ref().map(|a| a.at_ms));
    v["steps"] = json!(r.steps.iter().map(Step::op).collect::<Vec<_>>());
    v["outputs"] = r
        .outputs
        .iter()
        .map(|o| {
            let (with, missing) = crate::theme_element_place::companions(&f.theme, r, &o.file);
            let placed = crate::theme_element_place::placed(&f.theme, &o.file);
            // The game's own picture of it and its silhouette, or why gp
            // finds none: never asked for while the element is being
            // made, when the page reads this every second.
            let original = if super::server::making_now(&run, &making_key(&r.id)) {
                Value::Null
            } else {
                let (orig_tag, outline_tag) = match &r.source {
                    Source::Prompt(p) => original_refs(p, &o.file),
                    _ => (None, None),
                };
                match original_of(paths, f, game, &run, &o.file) {
                    Ok(k) => json!({
                        "there": true,
                        "size": k.made.size,
                        "sha256": k.made.sha256,
                        "says": k.made.says,
                        "stale": k.stale,
                        "sent_as": orig_tag,
                        "outline_sent_as": outline_tag,
                    }),
                    Err(why) => json!({
                        "there": false,
                        "why": why,
                        "sent_as": orig_tag,
                        "outline_sent_as": outline_tag,
                    }),
                }
            };
            json!({
                "file": o.file,
                "size": o.size,
                "sha256": o.sha256,
                "feeds": o.feeds,
                "there": crate::theme_element::output_file(f, &o.file).is_file(),
                "shown_with": with.iter().map(|c| json!({"picture": c.picture, "at": c.at, "over": c.over})).collect::<Vec<_>>(),
                "missing": missing,
                "placed": placed.map(|p| json!({"piece": p.piece, "size": p.size, "rules": p.rules})),
                "original": original,
            })
        })
        .collect();
    // A call this server is not running any more: gp serve restarted
    // under it.
    v["making"] = super::server::making_state(
        &making_path(&run, &r.id),
        || super::server::making_now(&run, &making_key(&r.id)),
        "gp serve restarted while it was being made: its call may have finished at the image service. GENERATE again, and a call the ledger holds is not paid again",
    );
    let now = v["making"]["state"] == "making";
    let Source::Prompt(p) = &r.source else {
        v["candidates"] = json!([]);
        return v;
    };
    let (words, from) = words_of(p);
    v["prompt"] = json!({
        "words": words,
        "words_from": from,
        "own": p.own,
        "whole": p.prompt,
        "model": p.model,
        "ratio": p.ratio,
        "quality": p.quality,
        "references": p.references.iter().map(|x| {
            let of = x.from.strip_prefix("outline:");
            let plain = of.unwrap_or(&x.from);
            let orig = plain.strip_prefix(crate::theme_element_original::ORIG_FROM);
            json!({
                "tag": x.tag,
                "from": x.from,
                "sha256": x.sha256,
                "outline": of.is_some(),
                "original": orig.is_some(),
                "there": match orig {
                    Some(file) => crate::theme_element_original::kept_path(&run, file).is_file(),
                    None => crate::theme_element::from_file(f, plain).is_ok_and(|p| p.is_file()),
                },
            })
        }).collect::<Vec<_>>(),
        // The references the words name and the call does not send, by
        // the words as the record keeps them; the dry run below says it
        // of the whole composed prompt.
        "dangling": gp_mcp::pose::dangling(
            &words,
            &p.references.iter().map(|x| x.tag.clone()).collect::<Vec<_>>(),
        ),
    });
    // What its next call would send, by the command's own dry run: the
    // composed prompt, its parts, the calls and their credits. Left out
    // while the element is being made, when the page asks every second.
    if !now {
        match item::generate(f, &ask(game, theme, &r.id, &[], 1, true), paths, None) {
            Ok(o) => {
                v["prompt"]["composed"] = o.json["prompt"].clone();
                v["prompt"]["parts"] = o.json["parts"].clone();
                v["prompt"]["credits"] = o.json["credits"].clone();
                v["prompt"]["plan_problems"] = o.json["problems"].clone();
                v["prompt"]["dangling"] = o.json["dangling"].clone();
            }
            Err(e) => v["prompt"]["plan_problems"] = json!([format!("{e:#}")]),
        }
    }
    match item::candidates(f, &r.id, false, false) {
        Ok(o) => {
            v["candidates"] = o.json["candidates"].clone();
            v["approved_candidate"] = o.json["approved"].clone();
        }
        Err(e) => {
            v["candidates"] = json!([]);
            v["problems"]
                .as_array_mut()
                .expect("a list")
                .push(json!(format!("{e:#}")));
        }
    }
    v
}

/// The image service a test stands in for the real one, by the source
/// folder its theme is in.
#[cfg(test)]
static SERVICES: std::sync::Mutex<Vec<(PathBuf, String)>> = std::sync::Mutex::new(Vec::new());

/// The client a call goes through in place of one made from the home's
/// key: a test's stand-in, and none outside a test.
fn stand_in(src: &Path) -> Option<crate::theme_runway::Client> {
    #[cfg(test)]
    {
        let api = SERVICES
            .lock()
            .unwrap()
            .iter()
            .find(|(s, _)| s == src)
            .map(|(_, a)| a.clone())?;
        let key = crate::theme_runway::Key::new("test-key-12345", "the test").ok()?;
        Some(crate::theme_runway::Client::new(&api, key))
    }
    #[cfg(not(test))]
    {
        let _ = src;
        None
    }
}

/// GENERATE: the words kept as the record's own, then `gp theme element
/// generate --yes` in a thread of its own. Refused, with nothing paid: a
/// record that is no prompt record, empty words, an element being made
/// already, and a plan the command's dry run finds a problem in.
fn generate(
    paths: &Paths,
    f: &Folders,
    game: &str,
    theme: &str,
    id: &str,
    body: &Value,
) -> Result<(), String> {
    let mut r = element::read(&f.src, id)?;
    let Source::Prompt(p) = &mut r.source else {
        return Err(format!(
            "{id} is a {} record. {}",
            kind(&r),
            why_not(&r).unwrap_or_default()
        ));
    };
    let run = gp_mcp::pose::run_dir(&paths.home, game, theme);
    // The check and the mark in one step, as a pose's GENERATE takes them,
    // so two GENERATEs that come together can't both pay; the mark comes
    // before the `making` file, as [`super::server::making_state`] reads
    // them. A refusal below lets it go (GitHub issue 280).
    let key = making_key(id);
    let claim = super::server::MakingClaim::take(&run, std::slice::from_ref(&key))
        .map_err(|_| format!("{id} is being made already"))?;
    // As a pose's GENERATE: not in the moment the server moves onto a
    // newly published gp, when the call's thread would be cut off.
    if crate::serve::reload::sealed() {
        return Err(
            "gp serve is moving onto a newly published gp this moment: GENERATE again in a few seconds, so the call isn't cut off"
                .into(),
        );
    }
    if let Some(words) = body["words"].as_str() {
        if words.trim().is_empty() {
            return Err(format!("{id}: empty words send nothing to draw"));
        }
        if layers::plain(words) != layers::plain(&words_of(p).0) {
            p.own.insert(layers::ELEMENT.to_owned(), words.to_owned());
            element::write(&f.src, &r)?;
        }
    }
    let models: Vec<String> = body["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|m| m.as_str().map(str::to_owned))
        .collect();
    let count = match body.get("count") {
        None | Some(Value::Null) => 1,
        Some(n) => match n.as_u64() {
            Some(n @ 1..=8) => n as u32,
            _ => return Err("count is how many pictures of each model, 1 to 8".to_owned()),
        },
    };
    // The command's own dry run first: what it would refuse is said
    // before anything is paid.
    let plan = item::generate(f, &ask(game, theme, id, &models, count, true), paths, None)
        .map_err(|e| format!("{e:#}"))?;
    if plan.exit != 0 {
        let problems: Vec<&str> = plan.json["problems"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        return Err(format!("{id}: nothing was sent: {}", problems.join("; ")));
    }
    let said = making_path(&run, id);
    if let Some(d) = said.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let _ = fs::write(
        &said,
        json!({"state": "making", "at_ms": now_ms()}).to_string(),
    );
    claim.hand_over();
    let (paths, f) = (
        paths.clone(),
        Folders {
            theme: f.theme.clone(),
            src: f.src.clone(),
        },
    );
    let (game, theme, id) = (game.to_owned(), theme.to_owned(), id.to_owned());
    std::thread::spawn(move || {
        let service = stand_in(&f.src);
        let o = item::generate(
            &f,
            &ask(&game, &theme, &id, &models, count, false),
            &paths,
            service.as_ref(),
        );
        let v = match o {
            Ok(o) if o.exit == 0 => json!({
                "state": "done",
                "at_ms": now_ms(),
                "credits_spent": o.json["credits_spent"],
            }),
            Ok(o) => json!({
                "state": "failed",
                "at_ms": now_ms(),
                "credits_spent": o.json["credits_spent"],
                "why": format!(
                    "{}{}",
                    o.json["failed"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|x| format!("{}: {}", x[0].as_str().unwrap_or(""), x[1].as_str().unwrap_or("")))
                        .collect::<Vec<_>>()
                        .join("; "),
                    o.json["stopped"].as_str().map(|s| format!(" stopped: {s}")).unwrap_or_default()
                ),
            }),
            Err(e) => json!({"state": "failed", "at_ms": now_ms(), "why": format!("{e:#}")}),
        };
        let _ = fs::write(&said, v.to_string());
        super::server::making_set(&run, &key, false);
    });
    Ok(())
}

/// A PNG's reply, or 404 in words.
fn png(file: &Path, none: &str) -> Response {
    match fs::read(file) {
        Ok(b) => Response::bytes("image/png", b),
        Err(_) => Response::error(404, none),
    }
}

/// The routes on the folders `f`. `rest` is the path after
/// `/api/elements`.
pub(crate) fn route_in(
    paths: &Paths,
    f: &Folders,
    game: &str,
    theme: &str,
    req: &Request,
    rest: &str,
) -> Response {
    let get = matches!(req.method.as_str(), "GET" | "HEAD");
    let post = req.method == "POST";
    let parts: Vec<&str> = rest
        .trim_start_matches('/')
        .split('/')
        .filter(|p| !p.is_empty())
        .collect();
    if parts.is_empty() {
        if !get {
            return Response::error(404, "no such element route");
        }
        let run = gp_mcp::pose::run_dir(&paths.home, game, theme);
        let (records, unread) = element::read_all(&f.src);
        return Response::json(&json!({
            "theme": theme,
            "src": f.src,
            "elements": records.iter().map(|r| line(f, &run, r)).collect::<Vec<_>>(),
            "unread": unread,
        }));
    }
    let id = parts[0];
    if !element::id_ok(id) || !element::record_path(&f.src, id).is_file() {
        return Response::error(404, &format!("{theme} has no element {id}"));
    }
    let r = match element::read(&f.src, id) {
        Ok(r) => r,
        Err(e) => return Response::error(409, &e),
    };
    // An output named in the address, else the record's first.
    let output = || -> Result<String, Response> {
        match req.param("output") {
            Some(o) if r.outputs.iter().any(|x| x.file == o) => Ok(o.to_owned()),
            Some(o) => Err(Response::error(404, &format!("{id} writes no output {o}"))),
            None => r
                .outputs
                .first()
                .map(|o| o.file.clone())
                .ok_or_else(|| Response::error(404, &format!("{id} has no output"))),
        }
    };
    let sha_ok = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    let body = || serde_json::from_slice::<Value>(&req.body).unwrap_or(Value::Null);
    match parts[1..] {
        [] if get => Response::json(&show(paths, f, game, theme, &r)),
        ["shipped.png"] if get => match output() {
            Ok(o) => png(
                &crate::theme_element::output_file(f, &o),
                &format!("the theme has no {o} yet"),
            ),
            Err(e) => e,
        },
        ["in-place.png"] if get => {
            let o = match output() {
                Ok(o) => o,
                Err(e) => return e,
            };
            // The game's own picture first, its ground cleared, when gp
            // has one: kept in the run folder alone.
            let run = gp_mcp::pose::run_dir(&paths.home, game, theme);
            let original = original_of(paths, f, game, &run, &o).ok().and_then(|k| {
                Rgba::load(&k.file)
                    .ok()
                    .map(|img| crate::theme_element_original::keyed(&img, &k.made.ground).0)
            });
            match crate::theme_element_place::in_place_with(
                f,
                id,
                Some(&o),
                req.param("candidate"),
                original,
            ) {
                Ok(v) => Response::bytes("image/png", v.picture.png()),
                Err(e) => Response::error(404, &format!("{e:#}")),
            }
        }
        ["original.png" | "original-outline.png"] if get => {
            let o = match output() {
                Ok(o) => o,
                Err(e) => return e,
            };
            let run = gp_mcp::pose::run_dir(&paths.home, game, theme);
            let k = match original_of(paths, f, game, &run, &o) {
                Ok(k) => k,
                Err(why) => return Response::error(404, &format!("{o} has no original: {why}")),
            };
            if parts[1] == "original.png" {
                return png(&k.file, &format!("{o}'s original is gone"));
            }
            match Rgba::load(&k.file) {
                Ok(img) => Response::bytes(
                    "image/png",
                    crate::theme_element_original::silhouette(&img, &k.made.ground)
                        .0
                        .png(),
                ),
                Err(e) => Response::error(404, &e),
            }
        }
        ["references"] if post => match change_references(f, id, &body()) {
            Ok(said) => match element::read(&f.src, id) {
                Ok(r) => {
                    let mut v = show(paths, f, game, theme, &r);
                    v["references_now"] = json!(said);
                    Response::json(&v)
                }
                Err(e) => Response::error(409, &e),
            },
            Err(e) => Response::error(409, &e),
        },
        ["ref", tag] if get => {
            let Source::Prompt(p) = &r.source else {
                return Response::error(404, &format!("{id} sends no picture @{tag}"));
            };
            let file = p.references.iter().find(|x| x.tag == tag).and_then(|x| {
                let from = x.from.strip_prefix("outline:").unwrap_or(&x.from);
                match from.strip_prefix(crate::theme_element_original::ORIG_FROM) {
                    Some(file) => Some(crate::theme_element_original::kept_path(
                        &gp_mcp::pose::run_dir(&paths.home, game, theme),
                        file,
                    )),
                    None => crate::theme_element::from_file(f, from).ok(),
                }
            });
            match file {
                Some(file) => png(&file, &format!("{id}'s @{tag} is not there")),
                None => Response::error(404, &format!("{id} sends no picture @{tag}")),
            }
        }
        ["built", file] if get && file.ends_with(".png") => {
            let sha = file.trim_end_matches(".png");
            if !sha_ok(sha) {
                return Response::error(404, &format!("{id} has no candidate {sha}"));
            }
            match output() {
                Ok(o) => png(
                    &element::built_dir(&f.src, id, sha).join(&o),
                    &format!("{id}'s candidate {sha} has no built {o}"),
                ),
                Err(e) => e,
            }
        }
        [file] if get && file.ends_with(".png") => {
            let sha = file.trim_end_matches(".png");
            if !sha_ok(sha) {
                return Response::error(404, &format!("{id} has no candidate {sha}"));
            }
            png(
                &element::kept_path(&f.src, sha),
                &format!("{id} has no candidate {sha}, or its picture is gone"),
            )
        }
        ["generate"] if post => match generate(paths, f, game, theme, id, &body()) {
            Ok(()) => match element::read(&f.src, id) {
                Ok(r) => Response::json(&show(paths, f, game, theme, &r)),
                Err(e) => Response::error(409, &e),
            },
            Err(e) => Response::error(409, &e),
        },
        // A PNG of the person's as a candidate, with no call (GitHub issues
        // 142 and 157): `gp theme picture upload --write`.
        ["upload"] if post => {
            use base64::Engine as _;
            let b = body();
            let data = b["png"].as_str().unwrap_or_default();
            let data = data.split_once(";base64,").map_or(data, |(_, d)| d);
            let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data.trim()) else {
                return Response::error(400, "say the picture as {\"png\": BASE64, \"name\"}");
            };
            let name = b["name"].as_str().unwrap_or("");
            match item::add_by_hand(f, id, &bytes, "uploaded", "", name, true) {
                Ok(o) => match element::read(&f.src, id) {
                    Ok(r) => {
                        let mut v = show(paths, f, game, theme, &r);
                        v["uploaded_now"] =
                            json!({"candidate": o.json["candidate"], "says": o.text});
                        Response::json(&v)
                    }
                    Err(e) => Response::error(409, &e),
                },
                Err(e) => Response::error(409, &format!("{e:#}")),
            }
        }
        ["nudge"] if post => {
            let b = body();
            let Some(sha) = b["sha256"].as_str() else {
                return Response::error(
                    400,
                    "a nudge names its candidate: {\"sha256\", \"by\": [DX, DY], \"scale\": PERCENT}",
                );
            };
            let by = |i: usize| {
                b["by"][i]
                    .as_i64()
                    .and_then(|v| i32::try_from(v).ok())
                    .unwrap_or(0)
            };
            let scale = b["scale"]
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(100);
            let n = element::Nudge {
                by: [by(0), by(1)],
                scale,
            };
            // A nudge past the edge grows the border to keep it.
            let copies: Vec<PathBuf> = page_theme(paths, f, game, theme).into_iter().collect();
            let done = item::nudge(f, id, sha, n, true).and_then(|o| {
                let g = crate::theme_element_grow::grow_to_keep(f, id, sha, &copies)?;
                Ok((o, g))
            });
            match done {
                Ok((o, g)) => match element::read(&f.src, id) {
                    Ok(r) => {
                        let mut v = show(paths, f, game, theme, &r);
                        let says = match &g {
                            Some(g) => format!("{}{}", o.text, g.text),
                            None => o.text.clone(),
                        };
                        v["nudged_now"] = json!({"candidate": o.json["candidate"], "nudge": o.json["nudge"], "grown": g.map(|g| g.json), "says": says});
                        Response::json(&v)
                    }
                    Err(e) => Response::error(409, &e),
                },
                Err(e) => Response::error(409, &format!("{e:#}")),
            }
        }
        ["grow"] if post => {
            let b = body();
            let Some(sha) = b["sha256"].as_str() else {
                return Response::error(
                    400,
                    "EXTEND THE BORDER names the nudged candidate: {\"sha256\"}",
                );
            };
            let copies: Vec<PathBuf> = page_theme(paths, f, game, theme).into_iter().collect();
            let grown = crate::theme_element_grow::fit_sides(f, id, sha, None)
                .and_then(|g| crate::theme_element_grow::grow(f, id, None, g, &copies, true));
            match grown {
                Ok(o) => match element::read(&f.src, id) {
                    Ok(r) => {
                        let mut v = show(paths, f, game, theme, &r);
                        v["grown_now"] =
                            json!({"grow": o.json["grow"], "size": o.json["size"], "says": o.text});
                        Response::json(&v)
                    }
                    Err(e) => Response::error(409, &e),
                },
                Err(e) => Response::error(409, &format!("{e:#}")),
            }
        }
        ["approve"] if post => {
            let b = body();
            // A press on the pending page (`"by": "page"`) names its
            // picture and the picture it saw approved (`seen_approved`,
            // null for none), is refused when the record or its candidates
            // moved on since, or when the record's steps can't build the
            // picture, and is kept as the owner's verdict, as the pose
            // route does (crate::theme_verdicts; GitHub issue 240).
            // The elements panel's APPROVE (`"by": "editor"`) is kept as a
            // verdict too, as the pose editor's is (GitHub issue 244).
            let by = b["by"].as_str().filter(|x| *x == "page" || *x == "editor");
            let round = match (by, b["sha256"].as_str()) {
                (Some("editor"), Some(sha)) => element::candidates(&f.src, id)
                    .iter()
                    .find(|c| c.sha256 == sha)
                    .map(|c| c.round),
                (Some(_), Some(sha)) => match crate::theme_verdicts::may_approve_element(
                    &f.src,
                    id,
                    sha,
                    b["seen_approved"].as_str(),
                ) {
                    Ok(r) => Some(r),
                    Err(e) => return Response::error(409, &e),
                },
                (Some("page"), None) => {
                    return Response::error(400, "a press names its picture: {\"sha256\"}");
                }
                _ => None,
            };
            // A candidate nudged past its edge grows the border first, so
            // what is approved is the whole picture.
            if let Some(sha) = b["sha256"].as_str() {
                let copies: Vec<PathBuf> = page_theme(paths, f, game, theme).into_iter().collect();
                if let Err(e) = crate::theme_element_grow::grow_to_keep(f, id, sha, &copies) {
                    return Response::error(409, &format!("{e:#}"));
                }
            }
            match item::approve(f, id, b["sha256"].as_str(), true) {
                Ok(o) => {
                    let mut v = match element::read(&f.src, id) {
                        Ok(r) => show(paths, f, game, theme, &r),
                        Err(e) => return Response::error(409, &e),
                    };
                    v["approved_now"] = json!({
                        "candidate": o.json["candidate"],
                        "round": o.json["round"],
                        "outputs": o.json["outputs"],
                        "record": o.json["path"],
                        "says": o.text,
                    });
                    v["landed"] = json!(LANDED);
                    v["card"] = Value::Null;
                    v["page_copy"] = json!(to_page_copy(paths, f, game, theme, &o.json["outputs"]));
                    if let (Some(by), Some(round), Some(sha)) = (by, round, b["sha256"].as_str()) {
                        let line = crate::theme_verdicts::approved(
                            "",
                            id,
                            sha,
                            round,
                            b["words"].as_str().unwrap_or_default(),
                            by,
                            Vec::new(),
                        );
                        let run = gp_mcp::pose::run_dir(&paths.home, game, theme);
                        match crate::theme_verdicts::append(&run, &line) {
                            Ok(()) => v["verdict"] = json!(line),
                            Err(e) => v["verdict_error"] = json!(format!("{e:#}")),
                        }
                    }
                    Response::json(&v)
                }
                Err(e) => Response::error(409, &format!("{e:#}")),
            }
        }
        _ => Response::error(404, "no such element route"),
    }
}

/// The files an approval wrote, copied into the theme the game page plays
/// when that is another folder than the games checkout's (the staged copy
/// under `$GP_HOME/work/themes`), so the game shows the approved picture
/// on its next load. Returns the files copied.
/// The theme folder the game page plays, when it is another folder than
/// the games checkout's (the staged copy under `$GP_HOME/work/themes`).
fn page_theme(paths: &Paths, f: &Folders, game: &str, theme: &str) -> Option<PathBuf> {
    let page = super::live::own_themes(paths, game)
        .into_iter()
        .find(|(id, _)| id == theme)
        .map(|(_, dir)| dir)?;
    let same = page
        .canonicalize()
        .ok()
        .is_some_and(|x| f.theme.canonicalize().ok() == Some(x));
    (!same).then_some(page)
}

fn to_page_copy(
    paths: &Paths,
    f: &Folders,
    game: &str,
    theme: &str,
    outputs: &Value,
) -> Vec<String> {
    let Some(page) = super::live::own_themes(paths, game)
        .into_iter()
        .find(|(id, _)| id == theme)
        .map(|(_, dir)| dir)
    else {
        return Vec::new();
    };
    let same = |a: &std::path::Path, b: &std::path::Path| {
        a.canonicalize()
            .ok()
            .is_some_and(|x| b.canonicalize().ok() == Some(x))
    };
    if same(&page, &f.theme) {
        return Vec::new();
    }
    let mut copied = Vec::new();
    for o in outputs.as_array().into_iter().flatten() {
        let Some(file) = o["file"].as_str() else {
            continue;
        };
        // An output kept under the source is no file of the theme's.
        if !crate::theme_element::inside(file) || o["unshipped"] == true {
            continue;
        }
        let to = page.join(file);
        if let Some(dir) = to.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if std::fs::copy(f.theme.join(file), &to).is_ok() {
            copied.push(file.to_owned());
        }
    }
    copied
}

/// The routes under `/api/elements` (`?look=THEME`), on the folders the
/// `gp theme element` commands read for the page's game and that theme.
pub(crate) fn route(paths: &Paths, game: &str, req: &Request) -> Response {
    let Some(theme) = req.param("look").filter(|t| !t.is_empty()) else {
        return Response::error(400, "say which theme's elements (?look=THEME)");
    };
    if !super::name_ok(theme) || !super::name_ok(game) {
        return Response::error(400, "that is no theme's name");
    }
    let f = match crate::theme_element::folders(game, theme, None, None) {
        Ok(f) => f,
        Err(e) => return Response::error(404, &format!("{e:#}")),
    };
    let rest = &req.path["/api/elements".len()..];
    // A theme with no source folder has no element records: an empty
    // list, and no element to open.
    if !f.src.is_dir() && rest.trim_matches('/').is_empty() {
        return Response::json(&json!({
            "theme": theme, "src": f.src, "elements": [], "unread": [],
            "none": format!("{theme} keeps no element records: {} is not there", f.src.display()),
        }));
    }
    route_in(paths, &f, game, theme, req, rest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_element::{ElementCmd, KindArg};

    const MAGENTA: [u8; 4] = [255, 0, 255, 255];
    const BROWN: [u8; 4] = [120, 70, 30, 255];
    const WORDS: &str =
        "A barrel on a wall plate, whole and alone, on a flat pure magenta background.";

    fn paths(d: &Path) -> Paths {
        let home = d.join("home");
        Paths {
            store: home.join("store"),
            roms: home.join("roms"),
            home,
        }
    }

    /// A picture `w` by `h` of one colour with a box of another.
    fn boxed(w: u32, h: u32, ground: [u8; 4], b: [u32; 4], c: [u8; 4]) -> Rgba {
        let mut img = Rgba::new(w, h);
        img.pixels.fill(ground);
        for y in b[1]..b[1] + b[3] {
            for x in b[0]..b[0] + b[2] {
                img.set(x, y, c);
            }
        }
        img
    }

    fn new(f: &Folders, id: &str, kind: KindArg, out: &str, like: bool, shown_with: &[&str]) {
        crate::theme_element::run(
            &ElementCmd::New {
                game: "agame".into(),
                theme: "alook".into(),
                id: id.into(),
                kind,
                out: if like { Vec::new() } else { vec![out.into()] },
                like: like.then(|| out.into()),
                outline: false,
                shown_with: shown_with.iter().map(|s| (*s).to_owned()).collect(),
                write: true,
                src: Some(f.src.clone()),
                theme_dir: Some(f.theme.clone()),
            },
            &paths(Path::new("/nowhere")),
        )
        .unwrap();
    }

    /// A made-up theme of a made-up game under `d`: a barrel on a wall, a
    /// room piece 32 by 32 with a prompt record that shows it with a
    /// handle; a sign a derived record flips from the barrel; a crank a
    /// script record names; and a plaque adopted as it ships.
    fn made_up(d: &Path) -> Folders {
        let f = Folders {
            theme: d.join("games/agame/themes/alook/theme"),
            src: d.join("games/agame/themes/alook-src"),
        };
        fs::create_dir_all(f.theme.join("pieces")).unwrap();
        fs::create_dir_all(f.theme.join("art")).unwrap();
        fs::write(
            f.theme.join("art.txt"),
            "gp-art 1\nscale 2\nstage 2 40 30 60 20 16 30\nstage_piece barrel pieces/wall-barrel.png 32 32\nstage_piece handle pieces/handle.png 8 8\n#+ room 0\n#+ room_at tap barrel -6 2\npic frame-0-0.png art/sign.png 32 32 0 0\npic frame-1-0.png art/crank.png 8 8 0 0\npic frame-2-0.png art/plaque.png 8 8 0 0\n",
        )
        .unwrap();
        fs::write(
            f.theme.join("pieces/wall-barrel.png"),
            boxed(32, 32, [0; 4], [8, 8, 16, 24], [90, 90, 90, 255]).png(),
        )
        .unwrap();
        fs::write(
            f.theme.join("pieces/handle.png"),
            boxed(8, 8, [0; 4], [0, 0, 8, 8], [220, 180, 0, 255]).png(),
        )
        .unwrap();
        fs::write(
            f.theme.join("art/plaque.png"),
            boxed(8, 8, [0; 4], [1, 1, 6, 6], [10, 20, 30, 255]).png(),
        )
        .unwrap();
        new(
            &f,
            "wall-barrel",
            KindArg::Prompt,
            "pieces/wall-barrel.png",
            true,
            &["pieces/handle.png@-6,10"],
        );
        let mut r = element::read(&f.src, "wall-barrel").unwrap();
        let Source::Prompt(p) = &mut r.source else {
            panic!("a prompt record")
        };
        p.own.insert(layers::ELEMENT.into(), WORDS.into());
        p.references.push(element::Reference {
            tag: "style".into(),
            sha256: element::UNKNOWN.into(),
            from: "theme:pieces/handle.png".into(),
            source_sha256: String::new(),
        });
        assert_eq!(element::problems(&r), Vec::<String>::new());
        element::write(&f.src, &r).unwrap();
        new(&f, "sign", KindArg::Derived, "art/sign.png", false, &[]);
        new(&f, "crank", KindArg::Script, "art/crank.png", false, &[]);
        crate::theme_element::run(
            &ElementCmd::Adopt {
                game: "agame".into(),
                theme: "alook".into(),
                files: vec!["art/plaque.png".into()],
                id: Some("plaque".into()),
                why: Some(crate::theme_element::WhyArg::Hand),
                made_by: None,
                class: None,
                note: None,
                all_unrecorded: false,
                plan: None,
                write: true,
                src: Some(f.src.clone()),
                theme_dir: Some(f.theme.clone()),
            },
            &paths(Path::new("/nowhere")),
        )
        .unwrap();
        f
    }

    fn call(d: &Path, f: &Folders, method: &str, target: &str, body: Option<Value>) -> Response {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let req = Request {
            method: method.into(),
            path: format!("/api/elements{path}"),
            query: query
                .split('&')
                .filter_map(|kv| kv.split_once('='))
                .map(|(k, v)| (k.to_owned(), v.to_owned()))
                .collect(),
            headers: Default::default(),
            body: body.map(|b| b.to_string().into_bytes()).unwrap_or_default(),
        };
        route_in(&paths(d), f, "agame", "alook", &req, path)
    }

    fn get(d: &Path, f: &Folders, target: &str) -> (u16, Value) {
        let r = call(d, f, "GET", target, None);
        (
            r.status,
            serde_json::from_slice(&r.body).unwrap_or(Value::Null),
        )
    }

    fn post(d: &Path, f: &Folders, target: &str, body: Value) -> (u16, Value) {
        let r = call(d, f, "POST", target, Some(body));
        (
            r.status,
            serde_json::from_slice(&r.body).unwrap_or(Value::Null),
        )
    }

    /// The element as the page reads it, once its GENERATE has ended.
    fn made(d: &Path, f: &Folders, id: &str) -> Value {
        for _ in 0..3000 {
            let (st, v) = get(d, f, &format!("/{id}"));
            assert_eq!(st, 200, "{v}");
            if v["making"]["state"] != "making" {
                return v;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the GENERATE did not end");
    }

    /// GitHub issue 139: the list gives each element's id, class, kind,
    /// outputs with the theme's file for each, whether it is approved or
    /// kept, and how many candidates it has.
    #[test]
    fn the_list_gives_each_element_with_its_kind_and_its_outputs() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let (st, v) = get(d.path(), &f, "");
        assert_eq!(st, 200, "{v}");
        let of = |id: &str| {
            v["elements"]
                .as_array()
                .unwrap()
                .iter()
                .find(|e| e["id"] == id)
                .unwrap_or_else(|| panic!("{id} in {v}"))
                .clone()
        };
        let ids: Vec<&str> = v["elements"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["id"].as_str())
            .collect();
        assert_eq!(ids, ["crank", "plaque", "sign", "wall-barrel"]);
        assert_eq!(
            of("wall-barrel"),
            json!({
                "id": "wall-barrel", "class": "item", "kind": "prompt", "regenerable": true,
                "outputs": [{"file": "pieces/wall-barrel.png", "size": [32, 32], "there": true, "room_piece": true}],
                "approved": false, "kept": false, "candidates": 0, "making": false,
            })
        );
        for (id, kind, class, there) in [
            ("sign", "derived", "block", false),
            ("crank", "script", "block", false),
            ("plaque", "adopted", "unknown", true),
        ] {
            let e = of(id);
            assert_eq!(e["kind"], kind, "{e}");
            assert_eq!(e["class"], class, "{e}");
            assert_eq!(e["regenerable"], false, "{e}");
            assert_eq!(e["outputs"][0]["there"], there, "{e}");
            assert_eq!(e["outputs"][0]["room_piece"], false, "{e}");
        }
        // A record that can't be read is named, and the rest is listed.
        fs::write(
            element::record_path(&f.src, "torn"),
            "format = \"gp-element 1\"\n",
        )
        .unwrap();
        let (_, v) = get(d.path(), &f, "");
        assert_eq!(v["elements"].as_array().unwrap().len(), 4);
        assert!(
            v["unread"][0].as_str().unwrap().contains("torn.toml"),
            "{v}"
        );
    }

    /// One element's reply: a prompt record's own words, the prompt its
    /// next call composes, its model, ratio and quality, its references,
    /// each output with what it is shown with and where art.txt places
    /// it; and for a record no model made, the kind and the line that
    /// says so. Each picture has a route.
    #[test]
    fn one_elements_reply_gives_its_words_its_outputs_and_its_pictures() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let (st, v) = get(d.path(), &f, "/wall-barrel");
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["kind"], "prompt");
        assert_eq!(v["why_not"], Value::Null);
        let p = &v["prompt"];
        assert_eq!(p["words"], WORDS);
        assert_eq!(p["words_from"], "own");
        assert_eq!(p["composed"], WORDS, "{p}");
        assert_eq!(p["model"], "seedream5.5");
        assert!(p["ratio"].is_string() && p["quality"].is_string(), "{p}");
        assert!(p["credits"].as_u64().unwrap() > 0, "{p}");
        assert_eq!(p["plan_problems"], json!([]));
        assert_eq!(
            p["references"],
            json!([{"tag": "style", "from": "theme:pieces/handle.png", "sha256": "unknown", "outline": false, "original": false, "there": true}])
        );
        assert_eq!(v["candidates"], json!([]));
        assert_eq!(v["steps"], json!(["key", "cut", "fit_box", "pad"]));
        let o = &v["outputs"][0];
        assert_eq!(o["file"], "pieces/wall-barrel.png");
        assert_eq!(o["there"], true);
        assert_eq!(
            o["shown_with"],
            json!([{"picture": "pieces/handle.png", "at": [-6, 10], "over": true}])
        );
        assert_eq!(
            o["placed"],
            json!({"piece": "barrel", "size": [32, 32], "rules": ["#+ room_at tap barrel -6 2"]})
        );
        // Its pictures: the shipped output, a reference, and the output in
        // place with the handle, 38 wide from 6 left of the barrel.
        let shipped = call(d.path(), &f, "GET", "/wall-barrel/shipped.png", None);
        assert_eq!(shipped.status, 200);
        assert_eq!(shipped.content_type, "image/png");
        assert_eq!(
            shipped.body,
            fs::read(f.theme.join("pieces/wall-barrel.png")).unwrap()
        );
        let style = call(d.path(), &f, "GET", "/wall-barrel/ref/style", None);
        assert_eq!(
            style.body,
            fs::read(f.theme.join("pieces/handle.png")).unwrap()
        );
        assert_eq!(get(d.path(), &f, "/wall-barrel/ref/none").0, 404);
        let place = call(d.path(), &f, "GET", "/wall-barrel/in-place.png", None);
        assert_eq!(place.status, 200);
        let pic = Rgba::from_png(&place.body).unwrap();
        assert_eq!(
            [pic.width, pic.height],
            [4 + 38 * 4 + 4, 4 + 32 + 4 + 32 * 4 + 4]
        );

        // A record no model made: its kind and the line that says so.
        for (id, kind, word) in [
            ("sign", "derived", "gp makes it from other pictures"),
            ("crank", "script", "A script draws it"),
            ("plaque", "adopted", "The theme ships it as it is"),
        ] {
            let (st, v) = get(d.path(), &f, &format!("/{id}"));
            assert_eq!(st, 200, "{v}");
            assert_eq!(v["kind"], kind);
            let why = v["why_not"].as_str().unwrap();
            assert!(
                why.starts_with("No model made this picture.")
                    && why.contains(word)
                    && why.ends_with("it cannot be made again from words."),
                "{why}"
            );
            assert!(v.get("prompt").is_none(), "{v}");
            assert_eq!(v["candidates"], json!([]));
        }
        assert_eq!(
            call(d.path(), &f, "GET", "/plaque/shipped.png", None).body,
            fs::read(f.theme.join("art/plaque.png")).unwrap()
        );
        // The sign's file is not in the theme yet.
        assert_eq!(get(d.path(), &f, "/sign/shipped.png").0, 404);
    }

    /// GENERATE keeps the words typed as the record's own, makes one
    /// candidate on the stand-in image service through the command's paid
    /// path, and the reply then lists it; APPROVE writes its output to
    /// the theme and its call to the record, in the folders the command
    /// writes, and says no card was raised.
    #[test]
    fn generate_makes_a_candidate_and_approve_writes_the_theme_and_the_record() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let (client, said) =
            item::tests::service(vec![boxed(64, 64, MAGENTA, [16, 8, 32, 48], BROWN).png()]);
        SERVICES
            .lock()
            .unwrap()
            .push((f.src.clone(), client.api.clone()));
        let posts = || said.try_iter().filter(|r| r.starts_with("POST")).count();
        let typed = format!("{WORDS} Three iron hoops.");
        let (st, v) = post(
            d.path(),
            &f,
            "/wall-barrel/generate",
            json!({"words": typed}),
        );
        assert_eq!(st, 200, "{v}");
        // The words are the record's own before the call.
        let r = element::read(&f.src, "wall-barrel").unwrap();
        let Source::Prompt(p) = &r.source else {
            panic!("a prompt record")
        };
        assert_eq!(p.own[layers::ELEMENT], typed);
        let v = made(d.path(), &f, "wall-barrel");
        assert_eq!(v["making"]["state"], "done", "{v}");
        assert!(v["making"]["credits_spent"].as_u64().unwrap() > 0, "{v}");
        assert_eq!(posts(), 1, "one paid call");
        let c = &v["candidates"][0];
        assert_eq!(v["candidates"].as_array().unwrap().len(), 1);
        assert_eq!(c["round"], 1);
        assert_eq!(c["model"], "seedream5.5");
        assert!(c["credits"].as_u64().unwrap() > 0, "{c}");
        assert_eq!(c["kept"], true);
        assert_eq!(c["approved"], false);
        assert_eq!(c["prompt"], typed);
        let sha = c["sha256"].as_str().unwrap().to_owned();
        assert_eq!(sha.len(), 64);
        // The ledger of the theme's run folder in the home has the call.
        let run = gp_mcp::pose::run_dir(&paths(d.path()).home, "agame", "alook");
        assert!(run.join("ledger.jsonl").is_file());
        // Its pictures: as the model made it, as the steps built it, and
        // in place beside the shipped one.
        let raw = call(
            d.path(),
            &f,
            "GET",
            &format!("/wall-barrel/{sha}.png"),
            None,
        );
        assert_eq!(raw.status, 200);
        assert_eq!(element::sha_of(&raw.body), sha);
        let built = call(
            d.path(),
            &f,
            "GET",
            &format!("/wall-barrel/built/{sha}.png"),
            None,
        );
        assert_eq!(built.status, 200);
        let built_pic = Rgba::from_png(&built.body).unwrap();
        assert_eq!([built_pic.width, built_pic.height], [32, 32]);
        let place = call(
            d.path(),
            &f,
            "GET",
            &format!("/wall-barrel/in-place.png?candidate={sha}"),
            None,
        );
        assert_eq!(place.status, 200);
        let pic = Rgba::from_png(&place.body).unwrap();
        assert_eq!(pic.width, 4 + 2 * (38 * 4 + 4));
        // The shipped barrel's grey on the left, the candidate's brown on
        // the right, at the same place of each scene.
        assert_eq!(pic.get(4 + 6 + 16, 4 + 16), [90, 90, 90, 255]);
        assert_eq!(pic.get(4 + (38 * 4 + 4) + 6 + 16, 4 + 16), BROWN);
        assert_eq!(
            get(d.path(), &f, "/wall-barrel/in-place.png?candidate=r7").0,
            404
        );

        // APPROVE: the theme's file and the record are written.
        let was = fs::read(f.theme.join("pieces/wall-barrel.png")).unwrap();
        let (st, v) = post(d.path(), &f, "/wall-barrel/approve", json!({"sha256": sha}));
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["approved"], true);
        assert_eq!(v["approved_candidate"], json!(sha));
        assert_eq!(v["candidates"][0]["approved"], true);
        assert_eq!(v["landed"], LANDED);
        assert_eq!(v["card"], Value::Null);
        assert_eq!(v["approved_now"]["candidate"], json!(sha));
        assert_eq!(v["approved_now"]["outputs"][0]["wrote"], true);
        let now = fs::read(f.theme.join("pieces/wall-barrel.png")).unwrap();
        assert_ne!(now, was);
        assert_eq!(now, built.body);
        let r = element::read(&f.src, "wall-barrel").unwrap();
        assert!(r.approved.is_some());
        assert_eq!(r.outputs[0].sha256, element::sha_of(&now));
        let Source::Prompt(p) = &r.source else {
            panic!("a prompt record")
        };
        assert_eq!(p.result, sha);
        assert_eq!(p.prompt, typed);
        // What it is shown with is still in the record.
        assert_eq!(r.shown_with.len(), 1);
        assert_eq!(posts(), 0, "an approval makes no call");
        assert!(
            crate::theme_verdicts::read(&run).is_empty(),
            "the panel's own press keeps no verdict"
        );
        SERVICES.lock().unwrap().retain(|(s, _)| s != &f.src);
    }

    /// APPROVE on the pending page (GitHub issue 240) posts to the same
    /// route with `"by": "page"` and the picture it saw approved: a picture
    /// that is no candidate, one its record's steps can't build, and one
    /// approved already or meanwhile with another are refused with nothing
    /// changed; a press that goes through approves as the panel's does and
    /// keeps the verdict, which the pending list reads as judged.
    #[test]
    fn approve_from_the_pending_page_refuses_a_stale_picture_and_keeps_the_verdict() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let (client, _said) =
            item::tests::service(vec![boxed(64, 64, MAGENTA, [16, 8, 32, 48], BROWN).png()]);
        SERVICES
            .lock()
            .unwrap()
            .push((f.src.clone(), client.api.clone()));
        let (st, v) = post(
            d.path(),
            &f,
            "/wall-barrel/generate",
            json!({"words": WORDS}),
        );
        assert_eq!(st, 200, "{v}");
        let v = made(d.path(), &f, "wall-barrel");
        let sha = v["candidates"][0]["sha256"].as_str().unwrap().to_owned();
        let run = gp_mcp::pose::run_dir(&paths(d.path()).home, "agame", "alook");
        let record = fs::read(element::record_path(&f.src, "wall-barrel")).unwrap();
        let press = |sha: &str, seen: Value| {
            post(
                d.path(),
                &f,
                "/wall-barrel/approve",
                json!({"sha256": sha, "by": "page", "seen_approved": seen}),
            )
        };
        let unchanged = || {
            assert_eq!(
                fs::read(element::record_path(&f.src, "wall-barrel")).unwrap(),
                record
            );
            assert!(crate::theme_verdicts::read(&run).is_empty());
        };
        // No such candidate.
        let (st, v) = press(&"f".repeat(64), Value::Null);
        assert_eq!(st, 409, "{v}");
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("is no longer one of its candidates"),
            "{v}"
        );
        unchanged();
        // A candidate its steps can't build.
        let cands = element::candidates_path(&f.src, "wall-barrel");
        let lines = fs::read_to_string(&cands).unwrap();
        let mut c: Value = serde_json::from_str(lines.lines().next().unwrap()).unwrap();
        c["not_built"] = json!("step 2 (cut): no object");
        fs::write(&cands, format!("{c}\n")).unwrap();
        let (st, v) = press(&sha, Value::Null);
        assert_eq!(st, 409, "{v}");
        assert!(
            v["error"]
                .as_str()
                .unwrap()
                .contains("its record's steps can't build it (step 2 (cut): no object)"),
            "{v}"
        );
        unchanged();
        fs::write(&cands, &lines).unwrap();
        // The press goes through and keeps the verdict.
        let (st, v) = press(&sha, Value::Null);
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["approved_candidate"], json!(sha));
        assert_eq!(v["verdict"]["kind"], "approved");
        assert_eq!(v["verdict"]["element"], "wall-barrel");
        assert_eq!(v["verdict"]["by"], "page");
        let kept = crate::theme_verdicts::read(&run);
        assert_eq!(kept.len(), 1);
        assert_eq!(
            (kept[0].of(), kept[0].pictures[0].round),
            ("wall-barrel", 1)
        );
        let pending = crate::theme_pending::list(&run, Some(&f.src));
        let j = pending.judged().find(|j| j.of == "wall-barrel").unwrap();
        assert!(j.entered && j.what == "element", "{j:?}");
        // Pressed again, or with the picture it saw approved not the
        // approved one: refused, nothing more kept.
        let (st, v) = press(&sha, json!(sha));
        assert_eq!(st, 409, "{v}");
        assert!(
            v["error"].as_str().unwrap().contains("is approved already"),
            "{v}"
        );
        assert_eq!(crate::theme_verdicts::read(&run).len(), 1);
        let (st, v) = post(d.path(), &f, "/wall-barrel/approve", json!({"by": "page"}));
        assert_eq!(st, 400, "{v}");
        SERVICES.lock().unwrap().retain(|(s, _)| s != &f.src);
    }

    /// NUDGE (GitHub issue 142): a candidate moved and scaled by hand keeps
    /// the nudge on its line and its built picture is built with it, in
    /// place too; APPROVE carries the nudge to the record's source, whose
    /// build then gives the theme's file as approved; a nudge after that
    /// is a change APPROVE takes, and RESET takes it away. No call is made.
    #[test]
    fn a_nudged_candidate_is_built_moved_and_approved_with_its_nudge() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let (client, said) =
            item::tests::service(vec![boxed(64, 64, MAGENTA, [16, 8, 32, 48], BROWN).png()]);
        SERVICES
            .lock()
            .unwrap()
            .push((f.src.clone(), client.api.clone()));
        let (st, v) = post(
            d.path(),
            &f,
            "/wall-barrel/generate",
            json!({"words": WORDS}),
        );
        assert_eq!(st, 200, "{v}");
        let v = made(d.path(), &f, "wall-barrel");
        let sha = v["candidates"][0]["sha256"].as_str().unwrap().to_owned();
        let posts = || said.try_iter().filter(|r| r.starts_with("POST")).count();
        assert_eq!(posts(), 1);
        let built = |d: &Path| {
            Rgba::from_png(&call(d, &f, "GET", &format!("/wall-barrel/built/{sha}.png"), None).body)
                .unwrap()
        };
        let was = built(d.path());

        let (st, v) = post(
            d.path(),
            &f,
            "/wall-barrel/nudge",
            json!({"sha256": sha, "by": [-3, 2], "scale": 100}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(
            v["candidates"][0]["nudge"],
            json!({"by": [-3, 2], "scale": 100})
        );
        let now = built(d.path());
        let solid = |p: &Rgba| {
            (0..p.height)
                .flat_map(|y| (0..p.width).map(move |x| (x, y)))
                .filter(|&(x, y)| p.get(x, y)[3] >= 128)
                .count()
        };
        // Past the edge, the border grows to keep it: nothing is cut.
        if v["nudged_now"]["grown"].is_null() {
            assert_eq!(now, crate::theme_ops::nudge(&was, [-3, 2], 100));
        } else {
            assert!(now.width > was.width || now.height > was.height, "{v}");
            let r = element::read(&f.src, "wall-barrel").unwrap();
            assert_eq!(r.outputs[0].size, [now.width, now.height]);
        }
        assert_eq!(
            solid(&now),
            solid(&was),
            "the nudged picture keeps every pixel"
        );
        assert_ne!(now, was);
        // In place, the candidate is drawn as nudged.
        let place = call(
            d.path(),
            &f,
            "GET",
            &format!("/wall-barrel/in-place.png?candidate={sha}"),
            None,
        );
        assert_eq!(place.status, 200);

        let (st, v) = post(d.path(), &f, "/wall-barrel/approve", json!({"sha256": sha}));
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["candidates"][0]["approved"], true);
        let r = element::read(&f.src, "wall-barrel").unwrap();
        let Source::Prompt(p) = &r.source else {
            panic!("a prompt record")
        };
        assert_eq!(
            p.nudge,
            Some(element::Nudge {
                by: [-3, 2],
                scale: 100
            })
        );
        assert_eq!(
            Rgba::load(&f.theme.join("pieces/wall-barrel.png")).unwrap(),
            now
        );
        // The record's own build gives the approved file again.
        let b = crate::theme_element::run(
            &crate::theme_element::ElementCmd::Build {
                game: "agame".into(),
                theme: "alook".into(),
                ids: vec!["wall-barrel".into()],
                write: false,
                run_scripts: false,
                src: Some(f.src.clone()),
                theme_dir: Some(f.theme.clone()),
            },
            &paths(d.path()),
        )
        .unwrap();
        assert_eq!(b.json["equal"], 1, "{}", b.text);
        assert_eq!(b.json["differ"], 0, "{}", b.text);

        // Nudged again after approval: a change APPROVE can take.
        let (st, v) = post(
            d.path(),
            &f,
            "/wall-barrel/nudge",
            json!({"sha256": sha, "by": [-3, 2], "scale": 110}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["candidates"][0]["approved"], false);
        // RESET: no nudge, the steps' own picture.
        let (st, v) = post(
            d.path(),
            &f,
            "/wall-barrel/nudge",
            json!({"sha256": sha, "by": [0, 0], "scale": 100}),
        );
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["candidates"][0]["nudge"], Value::Null);
        assert_eq!(solid(&built(d.path())), solid(&was));
        // Out of range, and no candidate named: refused.
        let (st, _) = post(
            d.path(),
            &f,
            "/wall-barrel/nudge",
            json!({"sha256": sha, "scale": 1000}),
        );
        assert_eq!(st, 409);
        let (st, _) = post(d.path(), &f, "/wall-barrel/nudge", json!({"by": [1, 0]}));
        assert_eq!(st, 400);
        assert_eq!(posts(), 0, "a nudge makes no call");
        SERVICES.lock().unwrap().retain(|(s, _)| s != &f.src);
    }

    /// The refusals, each with nothing paid and nothing written: an
    /// element the theme does not have, a record no model made on
    /// GENERATE, empty words, a count out of range, an approval with no
    /// candidate, and a route that is none.
    #[test]
    fn what_is_refused_is_said_and_writes_nothing() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let before = crate::theme_look::files_under(d.path());
        let record = fs::read(element::record_path(&f.src, "wall-barrel")).unwrap();
        for target in ["/no-such", "/no-such/shipped.png", "/Bad..Name"] {
            let (st, v) = get(d.path(), &f, target);
            assert_eq!(st, 404, "{target}: {v}");
        }
        for what in ["generate", "approve"] {
            let (st, v) = post(d.path(), &f, &format!("/no-such/{what}"), json!({}));
            assert_eq!(st, 404, "{v}");
            assert_eq!(v["error"], "alook has no element no-such");
        }
        for (id, word) in [
            (
                "sign",
                "sign is a derived record. No model made this picture.",
            ),
            (
                "crank",
                "crank is a script record. No model made this picture.",
            ),
            (
                "plaque",
                "plaque is a adopted record. No model made this picture.",
            ),
        ] {
            let (st, v) = post(
                d.path(),
                &f,
                &format!("/{id}/generate"),
                json!({"words": "A sign."}),
            );
            assert_eq!(st, 409, "{v}");
            assert!(v["error"].as_str().unwrap().starts_with(word), "{v}");
            let (st, v) = post(d.path(), &f, &format!("/{id}/approve"), json!({}));
            assert_eq!(st, 409, "{v}");
            assert!(
                v["error"]
                    .as_str()
                    .unwrap()
                    .contains("only a prompt record"),
                "{v}"
            );
        }
        let (st, v) = post(
            d.path(),
            &f,
            "/wall-barrel/generate",
            json!({"words": "  "}),
        );
        assert_eq!(st, 409, "{v}");
        assert_eq!(v["error"], "wall-barrel: empty words send nothing to draw");
        let (st, v) = post(d.path(), &f, "/wall-barrel/generate", json!({"count": 9}));
        assert_eq!(st, 409, "{v}");
        let (st, v) = post(d.path(), &f, "/wall-barrel/approve", json!({}));
        assert_eq!(st, 409, "{v}");
        assert!(
            v["error"].as_str().unwrap().contains("has no candidate"),
            "{v}"
        );
        assert_eq!(get(d.path(), &f, "/wall-barrel/nothing/here").0, 404);
        assert_eq!(post(d.path(), &f, "", json!({})).0, 404);
        assert_eq!(get(d.path(), &f, "/wall-barrel/generate").0, 404);
        assert_eq!(
            get(
                d.path(),
                &f,
                &format!("/wall-barrel/{}.png", "a".repeat(64))
            )
            .0,
            404
        );
        assert_eq!(
            get(d.path(), &f, "/wall-barrel/shipped.png?output=art/none.png").0,
            404
        );
        assert_eq!(
            fs::read(element::record_path(&f.src, "wall-barrel")).unwrap(),
            record
        );
        // Nothing new but in the home, where a plan's dry run opens the
        // run folder.
        let after: Vec<String> = crate::theme_look::files_under(d.path())
            .into_iter()
            .filter(|p| !before.contains(p) && !p.starts_with("home/"))
            .collect();
        assert_eq!(after, Vec::<String>::new());
    }

    /// The made-up theme with a room rule that reads: the barrel, 16 by
    /// 16 of the screen's pixels, at each cell of tile 3 of the screen
    /// `0`, and its original kept in the home's run folder as a lift of
    /// a made-up screen gives it. The kept picture's bytes.
    fn with_original(d: &Path, f: &Folders) -> Vec<u8> {
        let art = fs::read_to_string(f.theme.join("art.txt")).unwrap();
        fs::write(
            f.theme.join("art.txt"),
            art.replace("#+ room 0\n", "#+ room 0\n#+ room_cells tap tile=3\n"),
        )
        .unwrap();
        let run = gp_mcp::pose::run_dir(&paths(d).home, "agame", "alook");
        let k = crate::theme_element_original::find(
            &run,
            &f.theme,
            "pieces/wall-barrel.png",
            &mut |screens: &[String]| {
                assert_eq!(screens, ["0"]);
                Ok((
                    [(
                        "0".to_owned(),
                        crate::theme_element_original::tests::screen(false),
                    )]
                    .into(),
                    None,
                ))
            },
        )
        .unwrap();
        assert_eq!(k.made.at, [10, 18, 16, 16]);
        fs::read(&k.file).unwrap()
    }

    /// An element's panel has the game's own picture of its output and
    /// that picture's silhouette, each with a route, or why gp finds
    /// none; and each control that changes what the record's call sends
    /// is one change saved to the record: the original and its outline
    /// on and off, and REMOVE for any reference. Words that still name a
    /// removed reference are said, and GENERATE is refused for them.
    #[test]
    fn the_original_its_silhouette_and_each_references_control() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        // No original yet: the game is not on this machine, and the reply
        // says why in words.
        let (st, v) = get(d.path(), &f, "/wall-barrel");
        assert_eq!(st, 200, "{v}");
        let o = &v["outputs"][0]["original"];
        assert_eq!(o["there"], false, "{o}");
        assert!(!o["why"].as_str().unwrap().is_empty(), "{o}");
        let (st, e) = get(d.path(), &f, "/wall-barrel/original.png");
        assert_eq!(st, 404);
        assert!(
            e["error"]
                .as_str()
                .unwrap()
                .starts_with("pieces/wall-barrel.png has no original: "),
            "{e}"
        );
        // A picture that is no room piece says so.
        let (_, v) = get(d.path(), &f, "/plaque");
        assert!(
            v["outputs"][0]["original"]["why"]
                .as_str()
                .unwrap()
                .starts_with("art/plaque.png is no room piece"),
            "{v}"
        );

        // With the original kept in the run folder, the reply has it.
        let record = fs::read(element::record_path(&f.src, "wall-barrel")).unwrap();
        let kept = with_original(d.path(), &f);
        let (_, v) = get(d.path(), &f, "/wall-barrel");
        let o = &v["outputs"][0]["original"];
        assert_eq!(o["there"], true, "{o}");
        assert_eq!(o["size"], json!([16, 16]));
        assert_eq!(o["sha256"], json!(element::sha_of(&kept)));
        assert_eq!(
            o["says"],
            "16 by 16 pixels of 0 at 10,18, where `#+ room_at tap barrel -6 2` first draws the piece barrel"
        );
        assert_eq!(o["sent_as"], Value::Null);
        assert_eq!(o["outline_sent_as"], Value::Null);
        let pic = call(d.path(), &f, "GET", "/wall-barrel/original.png", None);
        assert_eq!((pic.status, pic.content_type), (200, "image/png"));
        assert_eq!(pic.body, kept);
        let sil = call(
            d.path(),
            &f,
            "GET",
            "/wall-barrel/original-outline.png",
            None,
        );
        assert_eq!(sil.status, 200);
        let sil = Rgba::from_png(&sil.body).unwrap();
        assert_eq!([sil.width, sil.height], [16, 16]);
        assert!(
            sil.pixels
                .iter()
                .all(|p| *p == [0, 0, 0, 255] || *p == [255, 255, 255, 255])
        );
        assert!(sil.pixels.contains(&[0, 0, 0, 255]) && sil.pixels.contains(&[255; 4]));

        // SEND THE ORIGINAL and SEND ITS OUTLINE, each saved to the record.
        let refs = |d: &Path| {
            let r = element::read(&f.src, "wall-barrel").unwrap();
            let Source::Prompt(p) = r.source else {
                panic!("a prompt record")
            };
            let _ = d;
            p.references
                .iter()
                .map(|x| format!("{}={}", x.tag, x.from))
                .collect::<Vec<_>>()
        };
        let change = |body: Value| post(d.path(), &f, "/wall-barrel/references", body);
        let (st, v) = change(json!({"orig": true}));
        assert_eq!(st, 200, "{v}");
        assert_eq!(
            v["references_now"],
            "@orig (orig:pieces/wall-barrel.png) is sent from the next call on"
        );
        assert_eq!(v["outputs"][0]["original"]["sent_as"], "orig");
        assert_eq!(
            v["prompt"]["references"][1],
            json!({"tag": "orig", "from": "orig:pieces/wall-barrel.png", "sha256": "unknown", "outline": false, "original": true, "there": true})
        );
        assert_eq!(v["prompt"]["plan_problems"], json!([]), "{v}");
        let (st, v) = change(json!({"output": "pieces/wall-barrel.png", "outline": true}));
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["outputs"][0]["original"]["outline_sent_as"], "outline");
        assert_eq!(
            refs(d.path()),
            [
                "style=theme:pieces/handle.png",
                "orig=orig:pieces/wall-barrel.png",
                "outline=outline:orig:pieces/wall-barrel.png"
            ]
        );
        assert_eq!(v["prompt"]["plan_problems"], json!([]), "{v}");
        // The reference's picture is the kept original.
        assert_eq!(
            call(d.path(), &f, "GET", "/wall-barrel/ref/orig", None).body,
            kept
        );
        let (_, v) = change(json!({"orig": true}));
        assert_eq!(
            v["references_now"],
            "@orig (orig:pieces/wall-barrel.png) is sent already"
        );
        // Off again, and the record is the bytes it was.
        let (st, _) = change(json!({"outline": false}));
        assert_eq!(st, 200);
        let (st, v) = change(json!({"orig": false}));
        assert_eq!(st, 200, "{v}");
        assert_eq!(v["outputs"][0]["original"]["sent_as"], Value::Null);
        assert_eq!(
            fs::read(element::record_path(&f.src, "wall-barrel")).unwrap(),
            record,
            "a record without them writes back byte for byte"
        );
        // The original is in no file of the games checkout.
        for p in crate::theme_look::files_under(&d.path().join("games")) {
            assert_ne!(
                fs::read(d.path().join("games").join(&p)).unwrap(),
                kept,
                "{p}"
            );
        }

        // REMOVE takes any reference off. Words that still name it are
        // said, flagged in the reply, and GENERATE is refused for them.
        let mut r = element::read(&f.src, "wall-barrel").unwrap();
        let Source::Prompt(p) = &mut r.source else {
            panic!("a prompt record")
        };
        p.own.insert(
            layers::ELEMENT.into(),
            format!("{WORDS} Its wood as @style has it."),
        );
        element::write(&f.src, &r).unwrap();
        let (_, v) = get(d.path(), &f, "/wall-barrel");
        assert_eq!(v["prompt"]["dangling"], json!([]));
        let (st, v) = change(json!({"remove": "style"}));
        assert_eq!(st, 200, "{v}");
        assert_eq!(
            v["references_now"],
            "@style (theme:pieces/handle.png) is not sent any more. The words still name @style: take its sentence out, or GENERATE is refused"
        );
        assert_eq!(refs(d.path()), Vec::<String>::new());
        assert_eq!(v["prompt"]["references"], json!([]));
        assert_eq!(v["prompt"]["dangling"], json!(["style"]));
        let problem = "its prompt names @style and the call does not send it: take its sentence out of the record's words, or send it";
        assert_eq!(v["prompt"]["plan_problems"], json!([problem]));
        let (st, e) = post(d.path(), &f, "/wall-barrel/generate", json!({}));
        assert_eq!(st, 409, "{e}");
        assert_eq!(
            e["error"],
            json!(format!("wall-barrel: nothing was sent: {problem}"))
        );

        // What is refused, with the record as it is.
        let before = fs::read(element::record_path(&f.src, "wall-barrel")).unwrap();
        for (id, body, word) in [
            (
                "wall-barrel",
                json!({"remove": "style"}),
                "wall-barrel sends no reference @style",
            ),
            ("wall-barrel", json!({}), "say one change: "),
            (
                "wall-barrel",
                json!({"orig": true, "outline": true}),
                "say one change: ",
            ),
            (
                "wall-barrel",
                json!({"output": "art/none.png", "orig": true}),
                "wall-barrel writes no output art/none.png",
            ),
            (
                "sign",
                json!({"orig": true}),
                "sign is a derived record: only a prompt record's call sends references",
            ),
        ] {
            let (st, e) = post(d.path(), &f, &format!("/{id}/references"), body);
            assert_eq!(st, 409, "{e}");
            assert!(e["error"].as_str().unwrap().starts_with(word), "{e}");
        }
        assert_eq!(get(d.path(), &f, "/wall-barrel/references").0, 404);
        // A picture sent under the tag already is not replaced by the
        // original; a silhouette of another picture is.
        let mut r = element::read(&f.src, "wall-barrel").unwrap();
        let Source::Prompt(p) = &mut r.source else {
            panic!("a prompt record")
        };
        for (tag, from) in [
            ("orig", "theme:pieces/handle.png"),
            ("outline", "outline:theme:pieces/wall-barrel.png"),
        ] {
            p.references.push(element::Reference {
                tag: tag.into(),
                sha256: element::UNKNOWN.into(),
                from: from.into(),
                source_sha256: String::new(),
            });
        }
        element::write(&f.src, &r).unwrap();
        let (st, e) = change(json!({"orig": true}));
        assert_eq!(st, 409);
        assert_eq!(
            e["error"],
            "wall-barrel sends another picture as @orig already (theme:pieces/handle.png): REMOVE it first"
        );
        let (st, v) = change(json!({"outline": true}));
        assert_eq!(st, 200, "{v}");
        assert_eq!(
            v["references_now"],
            "@outline is now the silhouette of the original (outline:orig:pieces/wall-barrel.png), in place of outline:theme:pieces/wall-barrel.png"
        );
        assert_ne!(
            fs::read(element::record_path(&f.src, "wall-barrel")).unwrap(),
            before
        );
    }

    /// `gp theme element original` gives the picture the page shows: it
    /// says where the original was cut and where it is kept, writes it or
    /// its silhouette to a file outside every repository, and exits 1
    /// with why for an output that has none.
    #[test]
    fn the_command_writes_the_original_the_page_shows() {
        let d = tempfile::tempdir().unwrap();
        let f = made_up(d.path());
        let kept = with_original(d.path(), &f);
        let p = paths(d.path());
        let run = gp_mcp::pose::run_dir(&p.home, "agame", "alook");
        let cmd = |id: &str, out: Option<PathBuf>, outline: bool| {
            crate::theme_element::run(
                &ElementCmd::Original {
                    game: "agame".into(),
                    theme: "alook".into(),
                    id: id.into(),
                    out,
                    outline,
                    output: None,
                    rom: None,
                    run: Some(run.clone()),
                    src: Some(f.src.clone()),
                    theme_dir: Some(f.theme.clone()),
                },
                &p,
            )
        };
        let o = cmd("wall-barrel", None, false).unwrap();
        assert_eq!(o.exit, 0, "{}", o.text);
        assert!(
            o.text.starts_with(&format!(
                "wall-barrel: the original of pieces/wall-barrel.png, 16 by 16, sha256 {}\n  16 by 16 pixels of 0 at 10,18, where `#+ room_at tap barrel -6 2` first draws the piece barrel\n  kept at {} (the game's own art: in the run folder alone, never in the theme, its source folder or a repository)\n",
                &element::sha_of(&kept)[..12],
                run.join("element-originals/pieces/orig-wall-barrel.png").display()
            )),
            "{}",
            o.text
        );
        assert_eq!(o.json["sha256"], json!(element::sha_of(&kept)));
        assert_eq!(o.json["box"], json!([10, 18, 16, 16]));
        assert!(o.json.get("wrote").is_none());
        let to = d.path().join("out/original.png");
        let o = cmd("wall-barrel", Some(to.clone()), false).unwrap();
        assert_eq!(fs::read(&to).unwrap(), kept);
        assert_eq!(o.json["wrote"], json!(to));
        let line = d.path().join("out/outline.png");
        cmd("wall-barrel", Some(line.clone()), true).unwrap();
        let page = call(
            d.path(),
            &f,
            "GET",
            "/wall-barrel/original-outline.png",
            None,
        );
        assert_eq!(fs::read(&line).unwrap(), page.body);
        // Never into a repository.
        let repo = d.path().join("repo");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let e = cmd("wall-barrel", Some(repo.join("art/original.png")), false)
            .err()
            .unwrap();
        assert!(
            format!("{e:#}").contains("which never goes in a repository"),
            "{e:#}"
        );
        assert!(!repo.join("art").exists());
        // An output with no original: why, and exit 1.
        let o = cmd("plaque", None, false).unwrap();
        assert_eq!(o.exit, 1);
        assert!(
            o.text.starts_with(
                "plaque: gp has no original of art/plaque.png: art/plaque.png is no room piece"
            ),
            "{}",
            o.text
        );
        assert_eq!(o.json["original"], Value::Null);
    }

    /// The route asks for a theme by name and reads no path from it.
    #[test]
    fn the_route_takes_a_themes_name_only() {
        let d = tempfile::tempdir().unwrap();
        let req = |look: Option<&str>| Request {
            method: "GET".into(),
            path: "/api/elements".into(),
            query: look
                .map(|l| ("look".to_owned(), l.to_owned()))
                .into_iter()
                .collect(),
            ..Request::default()
        };
        assert_eq!(route(&paths(d.path()), "agame", &req(None)).status, 400);
        assert_eq!(
            route(&paths(d.path()), "agame", &req(Some("../alook"))).status,
            400
        );
    }
}
