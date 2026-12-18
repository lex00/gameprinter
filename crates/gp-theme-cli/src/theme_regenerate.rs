//! `gp theme picture regenerate`: one picture with a record made again
//! from what its record keeps (GitHub issue 179). It is a paid call, so
//! it asks first: a dry run prints the call it would make and its cost,
//! and the call is made only with `--yes` (or the person's yes on a
//! terminal). Nothing is approved here, and neither the record nor the
//! theme is written.
//!
//! - An element made by a prompt: one new call from the recorded prompt,
//!   references, model, ratio and quality, its words composed from the
//!   shared layers at the versions the record names (from the layers'
//!   history when they changed since; a version no longer there stops it,
//!   named), with the recorded seed on a model that takes one ([`crate::theme_element_item::generate`], the
//!   same call `gp theme element generate` makes). The record's steps run
//!   on the new picture as they ran on the approved one, and it is kept as
//!   a candidate. Each derived picture that takes from the element
//!   (`element:ID#FILE`, and those that take from them) is built again
//!   with the new outputs in place of the theme's, and each picture is
//!   written old beside new to `$GP_HOME/work/regenerate/GAME/THEME/ID/`
//!   for the person to look at before anything is kept. `gp theme element
//!   approve` takes the candidate, and `gp theme element build --write`
//!   then makes the derived pictures.
//! - A pose: the running gp serve's pose editor makes it again, on the
//!   recorded model, with the pose's words as its layers say them today
//!   (a pose's words are its layers; the recorded prompt is said beside
//!   them when they differ), with the seed its approved candidate's call
//!   sent on a model that takes one. An approved pose is unlocked first, and its
//!   approved picture stays in the theme until another is approved. The
//!   new candidate shows beside the approved picture in the pose editor.
//! - A picture with none yet (an element's record not approved and
//!   naming no model, a pose with no model, picture or candidate, a cell
//!   of the run's sheets with no record): its
//!   first, by the path GENERATE takes, on `--model` or the record's (an
//!   element) or the run's kept enhance model (a pose) (GitHub issue
//!   276).
//! - A drawn, derived or adopted picture is refused: gp makes the first
//!   two again with no call (`gp theme element build`), and gp cannot make
//!   an adopted one at all.
//!
//! The record's model version (the service, its API version and the
//! model) is held against today's, and a change is said before the call.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, bail};
use gp_evidence::Paths;
use gp_mcp::element::{self, Record, Source};
use gp_theme::pix::Rgba;
use serde_json::{Value, json};

use crate::Outcome;
use crate::theme_element::{Build, Folders};
use crate::theme_element_item::{Generate, generate, generate_pinned, model_version};
use crate::theme_generate::{Person, dollars, spend_gate};
use crate::theme_runway::{self as rw, Client};

/// What `gp theme picture regenerate` is asked.
pub(crate) struct Regen<'a> {
    pub game: &'a str,
    pub theme: &'a str,
    pub id: &'a str,
    pub dry_run: bool,
    pub yes: bool,
    pub run: Option<&'a Path>,
    pub api: &'a str,
    pub poll_ms: u64,
    /// Who is asked for the yes without `--yes`.
    pub person: Person,
    /// The model of a picture's first call, for one with no picture yet
    /// (`--model`).
    pub model: Option<&'a str>,
}

/// The pose editor of the running gp serve, as a regenerate asks it: a
/// test's stand-in in a test.
pub(crate) trait PoseServe {
    fn call(&self, method: &str, rest: &str, body: Option<&Value>) -> Result<Value, String>;
}

impl PoseServe for crate::theme_pose_make::Serve {
    fn call(&self, method: &str, rest: &str, body: Option<&Value>) -> Result<Value, String> {
        crate::theme_pose_make::Serve::call(self, method, rest, body)
    }
}

/// Where a regenerate writes its pictures old beside new: the home, never
/// the games checkout.
pub(crate) fn compare_dir(home: &Path, game: &str, theme: &str, id: &str) -> PathBuf {
    home.join("work")
        .join("regenerate")
        .join(game)
        .join(theme)
        .join(id)
}

/// The words for a record's model version against today's.
fn version_words(recorded: &str, model: &str) -> String {
    let now = model_version(model);
    if recorded.is_empty() {
        format!("model version: the record keeps none (made before gp kept one); today's is {now}")
    } else if recorded == now {
        format!("model version: {now}, the same as the record's")
    } else {
        format!(
            "model version CHANGED: the record's is {recorded}, today's is {now}; the new picture may differ for that alone"
        )
    }
}

/// `gp theme picture regenerate`. `service` stands in for the image
/// service and `serve` for the running gp serve, in a test.
pub(crate) fn regenerate(
    f: &Folders,
    g: &Regen,
    paths: &Paths,
    service: Option<&Client>,
    serve: Option<&dyn PoseServe>,
) -> Result<Outcome> {
    let (records, _) = element::read_all(&f.src);
    if let Some(r) = records.iter().find(|r| r.id == g.id) {
        // No picture yet: its first, as gp theme element generate makes
        // it (GitHub issue 276).
        if let Source::Prompt(p) = &r.source
            && r.approved.is_none()
            && (p.model.is_empty() || p.model == element::UNKNOWN)
        {
            return element_first(f, g, paths, service, r);
        }
        if g.model.is_some() {
            bail!(
                "{} has a picture made on its record's model, and a regenerate makes it on that model: --model is for a picture with none yet",
                r.id
            );
        }
        return element_again(f, g, paths, service, r, &records);
    }
    let runs = [
        g.run.map_or_else(
            || gp_mcp::pose::run_dir(&paths.home, g.game, g.theme),
            Path::to_owned,
        ),
        gp_mcp::pose::source_run(&f.src),
    ];
    if let Some((run, p)) = runs
        .iter()
        .find_map(|run| gp_mcp::pose::read(run, g.id).map(|p| (run, p)))
    {
        if !has_picture(run, &p) {
            return pose_first(g, paths, run, serve);
        }
        if g.model.is_some() {
            bail!(
                "pose {} has a picture, and a regenerate makes it on its recorded model: --model is for a pose with none yet",
                p.cell
            );
        }
        return pose_again(g, paths, run, &p, serve);
    }
    // A cell of the run's sheets with no record: no picture yet.
    if !crate::theme_pose_editor::pose_pictures(&runs[0], g.id).is_empty() {
        return pose_first(g, paths, &runs[0], serve);
    }
    bail!(
        "{} has no element or pose record named {}: gp theme catalogue {} {} lists the pictures and their records",
        g.theme,
        g.id,
        g.game,
        g.theme
    )
}

/// Every record that takes a picture from `id`, and those that take from
/// them, in an order that builds each after what it takes from.
pub(crate) fn derived_from<'a>(id: &str, records: &'a [Record]) -> Vec<&'a Record> {
    let mut want: BTreeSet<&str> = BTreeSet::from([id]);
    let mut out: Vec<&Record> = Vec::new();
    loop {
        let more: Vec<&Record> = records
            .iter()
            .filter(|r| !want.contains(r.id.as_str()))
            .filter(|r| {
                crate::theme_element::takes_from(r)
                    .iter()
                    .any(|t| want.contains(t))
            })
            .collect();
        if more.is_empty() {
            return out;
        }
        for r in more {
            want.insert(&r.id);
            out.push(r);
        }
    }
}

fn element_again(
    f: &Folders,
    g: &Regen,
    paths: &Paths,
    service: Option<&Client>,
    r: &Record,
    records: &[Record],
) -> Result<Outcome> {
    let p = match &r.source {
        Source::Prompt(p) => p,
        Source::Drawn(_) => bail!(
            "{} is drawn by gp from its shapes, with no call: gp theme element build {} {} {} makes it again",
            r.id,
            g.game,
            g.theme,
            r.id
        ),
        Source::Derived(_) => bail!(
            "{} is derived from other pictures, with no call: gp theme element build {} {} {} makes it again",
            r.id,
            g.game,
            g.theme,
            r.id
        ),
        Source::Adopted(_) => bail!(
            "{} is adopted: nothing kept says how it was made, so gp cannot make it again. Give it a record gp can run first (gp theme element new)",
            r.id
        ),
    };
    if p.model == element::UNKNOWN || p.model.is_empty() {
        bail!(
            "{}'s record names no model, so there is nothing to make again: gp theme element generate {} {} {} --models MODEL makes a first",
            r.id,
            g.game,
            g.theme,
            r.id
        );
    }
    let mut head = format!(
        "regenerate {}: one new call from its record (model {}{})\n{}\n",
        r.id,
        p.model,
        match p.seed {
            Some(s) if crate::theme_generate::seeded(&p.model) => format!(", seed {s}"),
            Some(s) => format!(", seed {s} kept but not sent: {} takes no seed", p.model),
            None => ", no seed kept: the service picks one".to_owned(),
        },
        version_words(&p.model_version, &p.model)
    );
    if !p.layers.is_empty() {
        head.push_str(&format!(
            "its words: the shared layers at the versions its record names ({}), not today's\n",
            p.layers
                .iter()
                .map(|v| format!("{} {}", v.layer, crate::theme_element::short(&v.sha256)))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let derived = derived_from(&r.id, records);
    head.push_str(&match derived.len() {
        0 => "derived pictures: none takes from it\n".to_owned(),
        _ => format!(
            "derived pictures built again after the call and shown old against new: {}\n",
            derived
                .iter()
                .map(|d| d.id.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    });
    let models = [p.model.clone()];
    let o = generate_pinned(
        f,
        &Generate {
            game: g.game,
            theme: g.theme,
            id: &r.id,
            models: &models,
            count: 1,
            dry_run: g.dry_run,
            yes: g.yes,
            budget: None,
            run: g.run,
            api: g.api,
            poll_ms: g.poll_ms,
            seed: p.seed,
        },
        paths,
        service,
        Some(&p.layers),
    )?;
    let mut json = o.json;
    json["regenerate"] = json!({
        "id": r.id,
        "model": p.model,
        "model_version": p.model_version,
        "model_version_now": model_version(&p.model),
        "seed": p.seed,
        "derived": derived.iter().map(|d| &d.id).collect::<Vec<_>>(),
    });
    let mut text = head + &o.text;
    if g.dry_run {
        return Ok(Outcome {
            json,
            text,
            exit: o.exit,
        });
    }
    let Some(sha) = json["candidates"][0]["sha256"].as_str().map(str::to_owned) else {
        return Ok(Outcome {
            json,
            text,
            exit: o.exit.max(1),
        });
    };
    let to = compare_dir(&paths.home, g.game, g.theme, &r.id);
    let shown = compare(f, r, &sha, &derived, &to)?;
    for s in &shown {
        text.push_str(&format!(
            "{}: {} ({})\n",
            s["file"].as_str().unwrap_or(""),
            s["says"].as_str().unwrap_or(""),
            s["compare"].as_str().unwrap_or("")
        ));
    }
    text.push_str(&format!(
        "old beside new: {}\nnothing is kept until it is approved: gp theme element approve {} {} {} --candidate {}, then gp theme element build {} {} {} --write for the derived pictures\n",
        to.display(),
        g.game,
        g.theme,
        r.id,
        &sha[..12],
        g.game,
        g.theme,
        derived
            .iter()
            .map(|d| d.id.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    ));
    json["compare"] = json!({"dir": to, "pictures": shown});
    Ok(Outcome {
        json,
        text,
        exit: o.exit,
    })
}

/// Two pictures side by side, old on the left, with a gap of 4 clear
/// pixels; one that is not there is drawn as nothing.
pub(crate) fn side_by_side(old: Option<&Rgba>, new: &Rgba) -> Rgba {
    let (ow, oh) = old.map_or((0, 0), |o| (o.width, o.height));
    let gap = 4;
    let mut out = Rgba::new(ow + gap + new.width, oh.max(new.height));
    if let Some(o) = old {
        for y in 0..o.height {
            for x in 0..o.width {
                out.set(x, y, o.get(x, y));
            }
        }
    }
    for y in 0..new.height {
        for x in 0..new.width {
            out.set(ow + gap + x, y, new.get(x, y));
        }
    }
    out
}

/// Copies a folder's files under another, for the shadow theme the derived
/// pictures are built against.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).with_context(|| to.display().to_string())?;
    for e in fs::read_dir(from).with_context(|| from.display().to_string())? {
        let e = e?;
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_type()?.is_dir() {
            copy_tree(&src, &dst)?;
        } else if e.file_type()?.is_file() {
            fs::copy(&src, &dst).with_context(|| dst.display().to_string())?;
        }
    }
    Ok(())
}

/// The new candidate's outputs and each derived picture built from them,
/// each written old beside new under `to`: the theme's file as it is on
/// the left. The derived records are built against a copy of the theme
/// with the new outputs in place, under `to`, removed after; neither the
/// theme nor the source folder is written.
fn compare(
    f: &Folders,
    r: &Record,
    sha: &str,
    derived: &[&Record],
    to: &Path,
) -> Result<Vec<Value>> {
    let shadow = to.join(".theme");
    let _ = fs::remove_dir_all(&shadow);
    if !derived.is_empty() {
        copy_tree(&f.theme, &shadow)?;
    }
    let mut shown = Vec::new();
    let put = |file: &str, new: &Rgba, from: &str| -> Result<Value> {
        let was = crate::theme_element::output_file(f, file);
        let old = fs::read(&was).ok().and_then(|b| Rgba::from_png(&b).ok());
        let says = match &old {
            None => "new: the theme has no such file".to_owned(),
            Some(o) if o == new => "the same pixels".to_owned(),
            Some(o) if (o.width, o.height) != (new.width, new.height) => format!(
                "changed, and its size too: {}x{} to {}x{}",
                o.width, o.height, new.width, new.height
            ),
            Some(o) => {
                let n = (0..o.height)
                    .flat_map(|y| (0..o.width).map(move |x| (x, y)))
                    .filter(|&(x, y)| o.get(x, y) != new.get(x, y))
                    .count();
                format!("{n} pixels changed")
            }
        };
        let c = to.join("compare").join(file);
        let n = to.join("new").join(file);
        for (path, pic) in [(&c, side_by_side(old.as_ref(), new)), (&n, new.clone())] {
            if let Some(d) = path.parent() {
                fs::create_dir_all(d).with_context(|| d.display().to_string())?;
            }
            fs::write(path, pic.png()).with_context(|| path.display().to_string())?;
        }
        if !derived.is_empty() {
            let s = shadow.join(file);
            if let Some(d) = s.parent() {
                fs::create_dir_all(d).with_context(|| d.display().to_string())?;
            }
            fs::write(&s, new.png()).with_context(|| s.display().to_string())?;
        }
        Ok(json!({
            "file": file,
            "from": from,
            "says": says,
            "compare": c,
        }))
    };
    for o in &r.outputs {
        let built = element::built_dir(&f.src, &r.id, sha).join(&o.file);
        let pic = fs::read(&built)
            .ok()
            .and_then(|b| Rgba::from_png(&b).ok())
            .ok_or_else(|| {
                anyhow!(
                    "{}: the new candidate's output {} was not built (its line says why: gp theme element candidates)",
                    r.id,
                    o.file
                )
            })?;
        shown.push(put(&o.file, &pic, &r.id)?);
    }
    let sf = Folders {
        theme: shadow.clone(),
        src: f.src.clone(),
    };
    for d in derived {
        match crate::theme_element::build_record(&sf, d, false) {
            Build::Built(b) => {
                for o in &d.outputs {
                    if let Some(pic) = b.pictures.get(&o.from) {
                        shown.push(put(&o.file, pic, &d.id)?);
                    }
                }
            }
            Build::Failed(why) | Build::Skipped(why) => {
                shown.push(json!({"file": d.id, "from": d.id, "says": format!("not built: {why}"), "compare": ""}));
            }
            Build::NotRun(_) => {
                shown.push(json!({"file": d.id, "from": d.id, "says": "not built: it has a script step, and a regenerate runs none", "compare": ""}));
            }
        }
    }
    let _ = fs::remove_dir_all(&shadow);
    Ok(shown)
}

/// Whether a pose's record has a picture to make again: a model it was
/// made on, a picture picked, or a candidate.
fn has_picture(run: &Path, p: &gp_mcp::pose::Record) -> bool {
    let model = p
        .approved_recipe
        .as_ref()
        .map_or(p.model.as_str(), |a| a.model.as_str());
    (!model.is_empty() && model != element::UNKNOWN)
        || !p.picked.is_empty()
        || !gp_mcp::pose::candidates(run, &p.cell).is_empty()
}

/// An element with no picture yet (not approved, its record naming no
/// model): its first call, the one `gp theme
/// element generate` makes, on `--model` or its record's model, with
/// today's words (no version is recorded yet). Nothing is approved.
fn element_first(
    f: &Folders,
    g: &Regen,
    paths: &Paths,
    service: Option<&Client>,
    r: &Record,
) -> Result<Outcome> {
    let Source::Prompt(p) = &r.source else {
        unreachable!("a prompt record, checked by the caller")
    };
    let model = match g.model {
        Some(m) => m.to_owned(),
        None if p.model.is_empty() || p.model == element::UNKNOWN => bail!(
            "{} has no picture yet and its record names no model: give the first call's with --model MODEL",
            r.id
        ),
        None => p.model.clone(),
    };
    let models = [model.clone()];
    let o = generate(
        f,
        &Generate {
            game: g.game,
            theme: g.theme,
            id: &r.id,
            models: &models,
            count: 1,
            dry_run: g.dry_run,
            yes: g.yes,
            budget: None,
            run: g.run,
            api: g.api,
            poll_ms: g.poll_ms,
            seed: None,
        },
        paths,
        service,
    )?;
    let mut json = o.json;
    json["regenerate"] = json!({"id": r.id, "first": true, "model": model});
    Ok(Outcome {
        json,
        text: format!(
            "regenerate {}: it has no picture yet, so this is its first, the call gp theme element generate makes (model {model})\n{}",
            r.id, o.text
        ),
        exit: o.exit,
    })
}

/// A pose with no picture yet: its first call through the pose editor's
/// GENERATE, on `--model` or the run's kept enhance model. Nothing is
/// approved.
fn pose_first(
    g: &Regen,
    paths: &Paths,
    run: &Path,
    serve: Option<&dyn PoseServe>,
) -> Result<Outcome> {
    // The run's kept options name the model its GENERATE sends.
    let model = match g.model {
        Some(m) => m.to_owned(),
        None => crate::theme_pose_editor::enhance_args(run)
            .map(|a| a.enhance_model)
            .map_err(|e| {
                anyhow!(
                    "pose {} has no picture yet, and the run keeps no model for it ({e}): give the first call's with --model MODEL",
                    g.id
                )
            })?,
    };
    let ratio = rw::nearest_ratio(&model, 1, 1);
    let credits =
        rw::credits(&model, &ratio, None, 1).map_err(|e| anyhow!("pose {}: {e}", g.id))?;
    let mut text = format!(
        "regenerate pose {}: it has no picture yet, so this is its first, the pose editor's GENERATE: one call on {model}, about {credits} credits and its references'\n",
        g.id
    );
    let mut json = json!({
        "dry_run": g.dry_run,
        "pose": g.id,
        "first": true,
        "model": model,
        "credits": credits,
    });
    if g.dry_run {
        text.push_str("dry run: no call was made\n");
        return Ok(Outcome {
            json,
            text,
            exit: 0,
        });
    }
    spend_gate(g.yes, g.person)?.confirm(
        &text,
        &format!("Spend about {credits} credits ({})?", dollars(credits)),
    )?;
    let own;
    let serve: &dyn PoseServe = match serve {
        Some(s) => s,
        None => {
            let port = crate::theme_pose_make::serve_port(&paths.home).ok_or_else(|| {
                anyhow!("no gp serve is running for this home: a pose is made through the pose editor of the running gp serve")
            })?;
            own = crate::theme_pose_make::Serve {
                port,
                game: g.game.to_owned(),
                theme: g.theme.to_owned(),
            };
            &own
        }
    };
    let v = serve
        .call(
            "POST",
            &format!("{}/generate", urlencode(g.id)),
            Some(&json!({"models": [model], "origin": "generate"})),
        )
        .map_err(|e| anyhow!("{}: {e}", g.id))?;
    text.push_str(
        "the pose editor is making it: its first candidate shows there. APPROVE keeps it\n",
    );
    json["editor"] = v;
    Ok(Outcome {
        json,
        text,
        exit: 0,
    })
}

fn pose_again(
    g: &Regen,
    paths: &Paths,
    run: &Path,
    p: &gp_mcp::pose::Record,
    serve: Option<&dyn PoseServe>,
) -> Result<Outcome> {
    let recipe = p.approved_recipe.as_ref();
    let model = recipe.map_or(p.model.as_str(), |a| a.model.as_str());
    if model.is_empty() || model == element::UNKNOWN {
        bail!(
            "pose {}'s record names no model: the pose editor's GENERATE makes a first",
            p.cell
        );
    }
    let ratio = recipe
        .and_then(|a| a.settings.get())
        .and_then(|s| s.get("ratio").cloned())
        .unwrap_or_else(|| rw::nearest_ratio(model, 1, 1));
    let quality = recipe
        .and_then(|a| a.settings.get())
        .and_then(|s| s.get("quality").cloned());
    let refs = recipe
        .and_then(|a| a.references.get())
        .map_or(p.refs.len(), Vec::len);
    let credits = rw::credits(model, &ratio, quality.as_deref(), 1)
        .map_err(|e| anyhow!("pose {}: {e}", p.cell))?
        + rw::reference_credits(model, refs);
    let recorded = recipe.map_or(p.prompt.as_str(), |a| a.prompt.as_str());
    let now = gp_mcp::layers::prompt(
        run,
        &p.cell,
        &crate::theme_pose_editor::pose_sent(run, &p.cell),
    )
    .map(|c| c.text);
    // The seed the approved candidate's call sent, sent again on a model
    // that takes one (GitHub issue 287).
    let seed = recipe.and_then(|a| a.seed);
    let mut text = format!(
        "regenerate pose {}: one call on {model} through the pose editor, {} reference{}, {credits} credits{}\n{}\n",
        p.cell,
        refs,
        if refs == 1 { "" } else { "s" },
        match seed {
            Some(s) if crate::theme_generate::seeded(model) => format!(", seed {s}"),
            Some(s) => format!(", seed {s} kept but not sent: {model} takes no seed"),
            None => String::new(),
        },
        version_words(recipe.map_or("", |a| a.model_version.as_str()), model),
    );
    match &now {
        Some(n) if gp_mcp::layers::plain(n) != gp_mcp::layers::plain(recorded) => text.push_str(
            "its words today differ from the recorded prompt: a pose's words are its layers, and the call sends today's\n",
        ),
        _ => text.push_str("its words today are the recorded prompt's\n"),
    }
    if p.approved {
        text.push_str("it is approved: it is unlocked first, and its approved picture stays in the theme until another is approved\n");
    }
    let mut json = json!({
        "dry_run": g.dry_run,
        "pose": p.cell,
        "model": model,
        "model_version": recipe.map(|a| &a.model_version),
        "model_version_now": model_version(model),
        "credits": credits,
        "approved": p.approved,
        "seed": seed,
    });
    if g.dry_run {
        text.push_str("dry run: no call was made\n");
        return Ok(Outcome {
            json,
            text,
            exit: 0,
        });
    }
    // Without --yes the person at the terminal is asked, after the plan
    // and its cost; nothing is unlocked or sent before their yes.
    spend_gate(g.yes, g.person)?.confirm(
        &text,
        &format!("Spend about {credits} credits ({})?", dollars(credits)),
    )?;
    let own;
    let serve: &dyn PoseServe = match serve {
        Some(s) => s,
        None => {
            let port = crate::theme_pose_make::serve_port(&paths.home).ok_or_else(|| {
                anyhow!("no gp serve is running for this home: a pose is made again through the pose editor of the running gp serve")
            })?;
            own = crate::theme_pose_make::Serve {
                port,
                game: g.game.to_owned(),
                theme: g.theme.to_owned(),
            };
            &own
        }
    };
    let cell = urlencode(&p.cell);
    if p.approved {
        serve
            .call("POST", &format!("{cell}/unlock"), Some(&json!({})))
            .map_err(|e| anyhow!("unlocking {}: {e}", p.cell))?;
    }
    let v = serve
        .call(
            "POST",
            &format!("{cell}/generate"),
            Some(&json!({
                "models": [model],
                "origin": "generate",
                "seed": seed.filter(|_| crate::theme_generate::seeded(model)),
            })),
        )
        .map_err(|e| anyhow!("{}: {e}", p.cell))?;
    text.push_str(
        "the pose editor is making it: its new candidate shows beside the approved picture there, and in the remake panel's compare. APPROVE keeps it\n",
    );
    json["editor"] = v;
    Ok(Outcome {
        json,
        text,
        exit: 0,
    })
}

/// A cell's name as a path part.
fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[cfg(test)]
#[path = "theme_regenerate/tests.rs"]
mod tests;
