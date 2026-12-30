//! `build_publish` (docs/mcp.md): build a working copy for the browser into
//! a local directory with a manifest saying what's in it. The project has
//! no remote, so publishing is local: the directory is what a hosted
//! runtime would serve.
//!
//! It refuses before building when the model check fails, when any slot
//! still holds an original asset of a commercial source (docs/stubs.md),
//! or when a slot's files no longer match the digest `slots.toml` records.
//! The builds are the repo's scripts (docs/web.md), run as child
//! processes.
//!
//! With `share` it makes a page others can open instead (#159): after the
//! same checks, `gp game share` publishes the copy into the person's
//! registry folder, `gp page build OUT --registry REG --game NS/NAME` puts
//! the registry beside the page in one folder, and the page's check (`gp
//! page check`, which the build ends with) is the publish check. The reply
//! gives the link the page plays the game at once online and the one
//! publish step left, `gp page deploy` through gp_run, which asks the
//! person first. Nothing is uploaded here.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use gp_model::Model;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::catalog::{self, SlotState, State};
use crate::{Config, Reply, model_check};

/// The manifest's format version.
///
/// 0.2.0 adds `parent` (the template the copy was forked from, by its
/// files' hashes) and `changes` (the model facts, contract rules and slots
/// that differ from it), and `wasm` (whether the preview module was shrunk).
pub const FORMAT: &str = "0.2.0";

/// The manifest's name in the output directory.
pub const MANIFEST: &str = "manifest.json";

/// The targets a build makes.
pub const TARGETS: &[&str] = &["web-preview"];

/// Refuses a target this build doesn't make, naming the ones it does.
pub fn check_target(target: &str) -> Result<(), String> {
    if TARGETS.contains(&target) {
        return Ok(());
    }
    Err(format!(
        "there is no target `{target}`; the targets are: {}",
        TARGETS.join(", ")
    ))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PublishArgs {
    pub copy: String,
    /// `web-preview` (default), the only target: the interpreter preview,
    /// which plays any model with one prebuilt module.
    #[serde(default)]
    pub target: Option<String>,
    /// The output directory, outside any git work tree, new, empty or an
    /// earlier build's. Default: `<work>/.publish/<copy>/<target>`.
    #[serde(default)]
    pub out: Option<PathBuf>,
    /// Run every check and return the manifest without building.
    #[serde(default)]
    pub dry_run: bool,
    /// Fetch the web tools (binaryen's wasm-opt and wasm-bindgen) if they
    /// aren't there, so the preview module is shrunk.
    /// Without it the preview uses them when `$WEB_TOOLS` names them or an
    /// earlier fetch left them, and else ships the unshrunk module (1.4 MB
    /// against 1.2 MB), saying so in `wasm`. The fetch is pinned and hash
    /// checked (docs/web.md) and builds wasm-bindgen-cli, so it can take
    /// minutes the first time.
    #[serde(default)]
    pub fetch_tools: bool,
    /// Compile the page's module and gp-web-prep from the gameprinter
    /// checkout's sources, for a change to gp's own crates. Without it a
    /// published gp uses the ones published with it, so a game's build never
    /// waits on gp's sources or fails on a half-made edit there. A gp run
    /// from a checkout's target/ always compiles them. A game's own code is
    /// built by the running gp's kit either way.
    #[serde(default)]
    pub from_source: bool,
    /// Build a game's own code (its hook crate) the quick way, for tuning by
    /// playing (`gp game build --tuning`): the same game, its module made in
    /// seconds after a change and larger. The manifest's `module.make` says
    /// `tuning`. PLAY on the game's page builds this way; leave it out for
    /// a build to host. Not with `share`.
    #[serde(default)]
    pub tuning: bool,
    /// The theme the page opens in, by its folder's name under the copy's
    /// `themes/`, in place of the one the game names (`theme` in the
    /// `[package]` of its package.toml). The address's `?theme=` and the
    /// player's own choice in Settings still come first. Not with `share`,
    /// whose link names its look.
    #[serde(default)]
    pub theme: Option<String>,
    /// Make a page others can open instead of the preview: the copy
    /// published into a registry folder (gp game share) and put beside
    /// the page in `out` (gp page build --registry), checked (gp page
    /// check). Uploads nothing: the reply's `publish` is the step that
    /// does, which asks the person first.
    #[serde(default)]
    pub share: bool,
    /// With `share`: the namespace the game is published under (default
    /// `local`).
    #[serde(default)]
    pub namespace: Option<String>,
    /// With `share`: the registry folder to publish into (default
    /// `$GP_HOME/work/share/registry`).
    #[serde(default)]
    pub registry: Option<PathBuf>,
    /// With `share`: the https address the page will be at, such as
    /// https://hop.acme.workers.dev, for the link.
    #[serde(default)]
    pub address: Option<String>,
    /// With `share`: the Cloudflare worker's name for the publish step.
    #[serde(default)]
    pub worker: Option<String>,
}

/// The link a page at `address` (else the placeholder YOUR_PAGE) plays
/// the game `name` by.
pub fn share_link(address: Option<&str>, name: &str) -> String {
    format!(
        "{}/p?g={name}",
        address.unwrap_or("YOUR_PAGE").trim_end_matches('/')
    )
}

/// Why `out` can't take a shared page: it is, holds or is inside the
/// share folder (gp game share's page and registry) or the registry given,
/// which the page build would clear.
fn share_clash(out: &Path, share_dir: &Path, registry: Option<&Path>) -> Option<String> {
    let resolved = |p: &Path| {
        let p = std::path::absolute(p).unwrap_or_else(|_| p.to_owned());
        let mut rest = Vec::new();
        let mut at = p.as_path();
        loop {
            if let Ok(real) = fs::canonicalize(at) {
                return rest.iter().rev().fold(real, |acc: PathBuf, n| acc.join(n));
            }
            match (at.parent(), at.file_name()) {
                (Some(up), Some(n)) => {
                    rest.push(n.to_owned());
                    at = up;
                }
                _ => return p,
            }
        }
    };
    let o = resolved(out);
    [Some(share_dir), registry]
        .into_iter()
        .flatten()
        .find_map(|p| {
            let r = resolved(p);
            (o.starts_with(&r) || r.starts_with(&o)).then(|| {
            format!(
                "{} is, holds or is inside {}, which the share writes: give a folder of its own",
                out.display(),
                p.display()
            )
        })
        })
}

/// `share`'s road, after the checks: the copy into a registry, the
/// registry beside the page in `out`, the page's check.
fn share(
    config: &Config,
    dir: &Path,
    a: &PublishArgs,
    out: &Path,
    manifest: Value,
) -> Result<Reply, String> {
    if let Some(addr) = &a.address
        && (!addr.starts_with("https://") || addr.contains(['?', '#']))
    {
        return Err(format!(
            "address {addr}: the page's address, an https address with no query, such as https://hop.acme.workers.dev"
        ));
    }
    let worker = a.worker.clone().unwrap_or_else(|| "NAME".into());
    let mut share_cmd: Vec<std::ffi::OsString> =
        vec!["game".into(), "share".into(), dir.as_os_str().into()];
    if let Some(ns) = &a.namespace {
        share_cmd.extend(["--namespace".into(), ns.into()]);
    }
    if let Some(r) = &a.registry {
        share_cmd.extend(["--registry".into(), r.as_os_str().into()]);
    }
    let publish = json!({
        "tool": "gp_run",
        "command": "page deploy",
        "args": {"dir": out, "worker": worker},
        "asks_first": true,
        "says": "uploads the page folder to the person's own Cloudflare account with wrangler (npx wrangler login once first); dry_run shows the command without uploading",
    });
    if a.dry_run {
        return Ok(Reply::ok(json!({
            "ok": true,
            "written": false,
            "dry_run": true,
            "share": true,
            "out": out,
            "manifest": manifest,
            "steps": [
                format!("gp {}", share_cmd.iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join(" ")),
                format!("gp page build {} --registry REGISTRY --game NAMESPACE/NAME", out.display()),
            ],
            "publish": publish,
        })));
    }
    let args: Vec<&std::ffi::OsStr> = share_cmd.iter().map(|s| s.as_os_str()).collect();
    let (code, shared) = crate::run_gp(config, &args)?;
    if code != 0 {
        return Ok(refused("share", shared));
    }
    let (Some(name), Some(reg), Some(page)) = (
        shared["name"].as_str(),
        shared["registry"].as_str(),
        shared["page"].as_str(),
    ) else {
        return Err(format!(
            "gp game share answered with no name, registry or page: {shared}"
        ));
    };
    // The page gp game share built for this game, with the registry it
    // published into beside it in one folder.
    let build: Vec<&std::ffi::OsStr> = vec![
        "page".as_ref(),
        "build".as_ref(),
        out.as_os_str(),
        "--from".as_ref(),
        page.as_ref(),
        "--registry".as_ref(),
        reg.as_ref(),
        "--game".as_ref(),
        name.as_ref(),
    ];
    let (code, built) = crate::run_gp(config, &build)?;
    if code != 0 {
        let mut r = refused("publish check", built["lines"].clone());
        r.json["page"] = built;
        r.json["shared"] = shared;
        return Ok(r);
    }
    Ok(Reply::ok(json!({
        "ok": true,
        "written": true,
        "share": true,
        "out": out,
        "name": name,
        "version": shared["version"],
        "registry": reg,
        "link": share_link(a.address.as_deref(), name),
        "check": built["lines"],
        "manifest": manifest,
        "serve": format!("gp host serve --port 0 --play {}", out.display()),
        "publish": publish,
        "says": format!(
            "The page and its registry are in {}, checked. Others can open the link once the folder is online: publish it with gp_run page deploy, which asks the person first.",
            out.display()
        ),
    })))
}

/// The web tools this machine has: `$WEB_TOOLS`, else an earlier fetch's
/// under `home`.
pub fn web_tools_here(home: &Path) -> Option<PathBuf> {
    if let Some(t) = std::env::var_os("WEB_TOOLS") {
        return Some(PathBuf::from(t));
    }
    let have = home.join("work").join("web-tools").join("bin");
    (have.join("wasm-opt").exists() && have.join("wasm-bindgen").exists()).then_some(have)
}

/// The folder of the play build's pieces in a published gp's `.pages`:
/// [`PREP`], and [`WEB`] with the page's modules and scripts as
/// scripts/web/build-preview.sh leaves them. `gp self publish` puts them
/// there (GitHub issue 353).
pub const PLAY_BUILD: &str = "play-build";
/// gp-web-prep in [`PLAY_BUILD`].
pub const PREP: &str = "gp-web-prep";
/// The page's modules and scripts in [`PLAY_BUILD`].
pub const WEB: &str = "web";
/// A file in [`PLAY_BUILD`] when wasm-opt shrank its modules.
pub const SHRUNK: &str = "shrunk";

/// The [`PLAY_BUILD`] published with the gp at `gp` (`bin/gp-COMMIT`, or
/// the link to it): None for a gp that isn't a published build, or one
/// published without it.
fn published_play_build(gp: &Path) -> Option<PathBuf> {
    let exe = fs::canonicalize(gp).ok()?;
    let name = exe.file_name()?.to_str()?;
    if !name.starts_with("gp-") {
        return None;
    }
    let dir = exe.with_file_name(format!("{name}.pages")).join(PLAY_BUILD);
    (dir.join(PREP).is_file() && dir.join(WEB).join("gp_web.wasm").is_file()).then_some(dir)
}

/// The preview in `made` from the pieces in `ready`
/// ([`published_play_build`]): gp-web-prep's files of the game, and the
/// page's modules and scripts. What it said.
fn preview_from(
    config: &Config,
    ready: &Path,
    [game, assets, made]: [&Path; 3],
    baselines: &[PathBuf],
) -> Result<Vec<String>, String> {
    let mut prep = Command::new(ready.join(PREP));
    prep.arg(game).arg(assets).arg(made).args(baselines);
    let mut said = run_step(config, &mut prep, PREP)?;
    let web = ready.join(WEB);
    let mut names = Vec::new();
    walk(&web, &web, &mut names)?;
    for n in names {
        let to = made.join(&n);
        if let Some(d) = to.parent() {
            fs::create_dir_all(d).map_err(|e| format!("creating {}: {e}", d.display()))?;
        }
        fs::copy(web.join(&n), &to).map_err(|e| format!("copying {n}: {e}"))?;
    }
    said.push(format!(
        "the page's modules and scripts are this gp's own, published with it ({}); from_source compiles the checkout's",
        web.display()
    ));
    Ok(said)
}

/// The directory of the web tools: `$WEB_TOOLS`, or what an earlier fetch
/// left in `$GP_HOME`, or (with `fetch`) a fetch.
fn web_tools(config: &Config, fetch: bool) -> Result<Option<PathBuf>, String> {
    if let Some(t) = web_tools_here(&config.home) {
        return Ok(Some(t));
    }
    if !fetch {
        return Ok(None);
    }
    let mut cmd = Command::new("bash");
    cmd.arg(config.repo.join("scripts/web/fetch-tools.sh"))
        .arg(&config.home);
    let lines = run_step(config, &mut cmd, "scripts/web/fetch-tools.sh")?;
    lines
        .last()
        .map(|l| Some(PathBuf::from(l)))
        .ok_or_else(|| "fetch-tools.sh printed no directory".to_owned())
}

/// What differs between the copy and the template it came from.
fn parent_and_changes(
    config: &Config,
    dir: &Path,
    model: &Model,
    state: &BTreeMap<String, Value>,
) -> (Value, Value) {
    let table = |p: &Path| {
        fs::read_to_string(p)
            .ok()
            .and_then(|t| t.parse::<toml::Table>().ok())
    };
    let id = table(&dir.join("template.toml"))
        .and_then(|t| t.get("template")?.get("id")?.as_str().map(str::to_owned));
    let recorded = table(&dir.join("template.toml")).and_then(|t| {
        t.get("parent")?
            .get("content_sha256")?
            .as_str()
            .map(str::to_owned)
    });
    let slot_changes: Vec<Value> = state
        .iter()
        .filter(|(_, v)| v["status"] != "original")
        .map(|(k, v)| json!({ "slot": k, "status": v["status"], "origin": v["origin"] }))
        .collect();
    let Some(id) = id.filter(|i| gp_model::path::is_name(&i.replace('-', "_"))) else {
        return (
            Value::Null,
            json!({ "against": null, "slots": slot_changes }),
        );
    };
    let pdir = config.repo.join("templates").join(&id);
    let ptext = gp_model::parts::read_text(&pdir).ok();
    let Some(pmodel) = ptext.as_deref().and_then(|t| Model::parse(t).ok()) else {
        return (
            json!({ "template": id, "found": false, "content_sha256": recorded }),
            json!({ "against": null, "slots": slot_changes }),
        );
    };
    let model_changes: Vec<Value> = gp_model::diff::diff(&pmodel.to_tree(), &model.to_tree())
        .iter()
        .filter(|c| !c.path().starts_with("evidence"))
        .map(|c| serde_json::to_value(c).expect("a change serializes"))
        .collect();
    let rules = |p: &Path| -> Vec<(String, Option<String>, String, Value)> {
        fs::read_to_string(p)
            .ok()
            .and_then(|t| gp_contract::Contract::parse(&t).ok())
            .map(|c| {
                c.rules
                    .iter()
                    .map(|r| {
                        let v = serde_json::to_value(r).expect("a rule serializes");
                        (
                            r.path.clone(),
                            r.aspect.clone(),
                            format!("{:?}", r.level),
                            v,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    let (old, new) = (
        rules(&pdir.join(gp_contract::CONTRACT_FILE)),
        rules(&dir.join(gp_contract::CONTRACT_FILE)),
    );
    let mut contract = Vec::new();
    let mut free = Vec::new();
    for (path, aspect, level, v) in &new {
        match old.iter().find(|(p, a, _, _)| p == path && a == aspect) {
            None => contract.push(json!({ "change": "added", "path": path, "aspect": aspect, "level": level.to_lowercase() })),
            Some((_, _, l, ov)) if l != level || ov != v => {
                contract.push(json!({ "change": "changed", "path": path, "aspect": aspect, "from": l.to_lowercase(), "to": level.to_lowercase() }));
            }
            _ => {}
        }
        if level == "Free"
            && !old
                .iter()
                .any(|(p, a, l, _)| p == path && a == aspect && l == "Free")
        {
            free.push(json!(path));
        }
    }
    for (path, aspect, level, _) in &old {
        if !new.iter().any(|(p, a, _, _)| p == path && a == aspect) {
            contract.push(json!({ "change": "removed", "path": path, "aspect": aspect, "level": level.to_lowercase() }));
        }
    }
    let sha = |p: PathBuf| fs::read(p).ok().map(|b| catalog::sha256_hex(&b));
    (
        json!({
            "template": id,
            "found": true,
            "content_sha256": recorded,
            "model_sha256": ptext.as_deref().map(|t| catalog::sha256_hex(t.as_bytes())),
            "contract_sha256": sha(pdir.join(gp_contract::CONTRACT_FILE)),
        }),
        json!({
            "against": id,
            "model": model_changes,
            "contract_rules": contract,
            "contract_set_free": free,
            "slots": slot_changes,
        }),
    )
}

/// The command that serves a build under the page's own headers and
/// prints its address (docs/web.md, "Serving a game on this machine"):
/// from a process of its own, so gp_run runs it too.
fn serve_words(out: &Path) -> String {
    format!(
        "gp host serve --port 0 --background --play {}",
        out.display()
    )
}

fn refused(stage: &str, problems: Value) -> Reply {
    Reply::refused(json!({ "ok": false, "written": false, "stage": stage, "problems": problems }))
}

fn sha256_file(path: &Path) -> Result<String, String> {
    fs::read(path)
        .map(|b| catalog::sha256_hex(&b))
        .map_err(|e| format!("reading {}: {e}", path.display()))
}

/// Every file under `dir`, by path with `/`, sorted.
fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("reading {}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .collect();
    entries.sort_by_key(fs::DirEntry::file_name);
    for e in entries {
        let p = e.path();
        let t = e.file_type().map_err(|e| e.to_string())?;
        if t.is_dir() {
            walk(&p, base, out)?;
        } else if t.is_file() {
            let rel = p.strip_prefix(base).map_err(|e| e.to_string())?;
            out.push(
                rel.components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/"),
            );
        }
    }
    Ok(())
}

/// Runs a build step in the repo with stdin closed, and returns its
/// output's lines. A step that fails is an error carrying the end of what
/// it printed.
fn run_step(config: &Config, cmd: &mut Command, what: &str) -> Result<Vec<String>, String> {
    let out = cmd
        .current_dir(&config.repo)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("{what}: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let tail: Vec<&str> = stderr.lines().rev().take(15).collect();
        let tail: Vec<&str> = tail.into_iter().rev().collect();
        return Err(format!(
            "{what} failed ({}):\n{}",
            out.status,
            tail.join("\n")
        ));
    }
    Ok(stdout.lines().map(str::to_owned).collect())
}

pub fn publish(config: &Config, a: PublishArgs) -> Result<Reply, String> {
    let target = a.target.as_deref().unwrap_or("web-preview");
    check_target(target)?;
    let dir = config.existing_copy(&a.copy)?;
    let (model_text, model) = gp_model::parts::read_both(&dir).map_err(|e| e.to_string())?;
    let source = model.model.source.as_deref();

    let (ok, report) = model_check(config, &dir, source)?;
    if !ok {
        return Ok(refused("model check", report["problems"].clone()));
    }

    let assets = crate::fork::ready_assets(config, &dir, source)?;
    let map_text = fs::read_to_string(assets.join(gp_assets::MAP_FILE))
        .map_err(|e| format!("reading {}: {e}", gp_assets::MAP_FILE))?;
    let map = gp_assets::AssetMap::parse(&map_text).map_err(|e| e.to_string())?;
    let open = catalog::is_open_tier(&dir);
    let state = match State::read(&assets)? {
        Some(s) => s,
        None => crate::place::original_state(&model, &map, &assets, &dir)?,
    };
    let by_slot = catalog::slot_assets(&model, &map)?;

    let mut problems = Vec::new();
    let mut slots = BTreeMap::new();
    for name in model.assets.keys() {
        let Some(asset) = by_slot.get(name.as_str()) else {
            problems.push(json!({
                "slot": name,
                "message": "the slot has no `from`, so there's nothing to build it from",
            }));
            continue;
        };
        let now = catalog::asset_digest(&assets, asset)?;
        let s: SlotState = match state.slots.get(name) {
            Some(s) => s.clone(),
            None => {
                problems.push(json!({
                    "slot": name,
                    "message": format!("{} has no entry for the slot, so its provenance is unknown", catalog::STATE_FILE),
                }));
                continue;
            }
        };
        if s.sha256 != now {
            problems.push(json!({
                "slot": name,
                "message": format!("the slot's files changed since {} recorded them (sha256 {} now, {} recorded); place them with assets_place so their provenance is known", catalog::STATE_FILE, now, s.sha256),
            }));
        }
        if catalog::holds_commercial_original(&s, open) {
            problems.push(json!({
                "slot": name,
                "status": s.status.name(),
                "license": s.license,
                "message": "the slot still holds an original asset of a commercial source, which comes from the person's own copy and is never shared; replace all of it (assets_generate or assets_place without `entity`, or a new level through model_edit)",
            }));
        }
        let mut v = serde_json::to_value(&s).expect("a slot state serializes");
        v["reads"] = json!(
            if gp_interp::lifted::simulation_slots(&model).contains(&name) {
                "simulation"
            } else {
                "presentation"
            }
        );
        slots.insert(name.clone(), v);
    }

    let manifest_template = fs::read_to_string(dir.join("template.toml"))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .and_then(|t| t.get("template").and_then(toml::Value::as_table).cloned())
        .map(|t| {
            json!({
                "id": t.get("id").and_then(toml::Value::as_str),
                "title": t.get("title").and_then(toml::Value::as_str),
                "tier": t.get("tier").and_then(toml::Value::as_str),
            })
        });
    let contract_sha = fs::read(dir.join(gp_contract::CONTRACT_FILE))
        .ok()
        .map(|b| catalog::sha256_hex(&b));
    let asset_licenses: BTreeSet<String> = slots
        .values()
        .filter_map(|v| v["license"].as_str().map(str::to_owned))
        .collect();
    // The template's baselines, replayed as the page is written so its check
    // can compare. They are replayed with no hook code but gp's own, so a
    // game with its own has none (GitHub issue 368).
    let replayed = source.filter(|s| crate::is_source_name(s) && !has_hooks(&dir));
    let baselines: Vec<PathBuf> = match replayed {
        Some(s) => {
            let mut v: Vec<PathBuf> = fs::read_dir(config.repo.join("baselines").join(s))
                .map(|d| {
                    d.filter_map(Result::ok)
                        .map(|e| e.path())
                        .filter(|p| p.extension().is_some_and(|e| e == "toml"))
                        .collect()
                })
                .unwrap_or_default();
            v.sort();
            v
        }
        None => Vec::new(),
    };
    let (parent, changes) = parent_and_changes(config, &dir, &model, &slots);
    let mut manifest = json!({
        "format": FORMAT,
        "parent": parent,
        "changes": changes,
        "copy": a.copy,
        "target": target,
        "template": manifest_template,
        "model": {
            "name": model.model.name,
            "title": model.model.title,
            "source": model.model.source,
            "sha256": catalog::sha256_hex(model_text.as_bytes()),
            "canonical_sha256": catalog::sha256_hex(model.to_toml().as_bytes()),
            "contract_sha256": contract_sha,
        },
        "assets": {
            "map_sha256": catalog::sha256_hex(map_text.as_bytes()),
            "slots": slots,
        },
        "licenses": {
            "runtime": env!("CARGO_PKG_LICENSE"),
            "template": catalog::TEMPLATE_LICENSE,
            "assets": asset_licenses,
        },
        "baselines": baselines.iter().filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).collect::<Vec<_>>(),
    });
    if !problems.is_empty() {
        let mut r = refused("slots", json!(problems));
        r.json["manifest"] = manifest;
        return Ok(r);
    }

    let out = match &a.out {
        Some(o) => std::path::absolute(o).map_err(|e| format!("{}: {e}", o.display()))?,
        None if a.share => config.work.join(".publish").join(&a.copy).join("share"),
        None => config.work.join(".publish").join(&a.copy).join(target),
    };
    let existing = out
        .ancestors()
        .find(|p| p.exists())
        .unwrap_or(Path::new("/"));
    if let Some(tree) = gp_evidence::paths::enclosing_git_work_tree(existing) {
        return Err(format!(
            "{} is inside the git work tree {}; a build goes outside it",
            out.display(),
            tree.display()
        ));
    }
    // Each road clears OUT only when it is an earlier build of its own.
    let earlier = if a.share { "page.json" } else { MANIFEST };
    if out.is_dir()
        && !out.join(earlier).is_file()
        && fs::read_dir(&out)
            .map_err(|e| e.to_string())?
            .next()
            .is_some()
    {
        return Err(format!(
            "{} holds files and no {earlier}, so it isn't an earlier build; give an empty or new directory",
            out.display()
        ));
    }
    if a.share && a.theme.is_some() {
        return Err("theme is for the preview; a shared page's link names its look".to_owned());
    }
    if a.share && a.tuning {
        return Err("tuning is for playing here; a page others open is built whole".to_owned());
    }
    if a.share {
        let share_dir = config.home.join("work").join("share");
        if let Some(e) = share_clash(&out, &share_dir, a.registry.as_deref()) {
            return Err(e);
        }
        return share(config, &dir, &a, &out, manifest);
    }
    if a.dry_run {
        return Ok(Reply::ok(json!({
            "ok": true,
            "written": false,
            "dry_run": true,
            "out": out,
            "manifest": manifest,
        })));
    }

    // The folder may be served while this runs, so nothing of it changes
    // until the whole build is made (GitHub issue 377).
    let staged = Staged::beside(&out)?;
    let made = staged.made();
    let mut steps = Vec::new();
    let ready = published_play_build(&config.gp).filter(|_| !a.from_source);
    let (output, shrunk, note) = if let Some(ready) = &ready {
        let shrunk = ready.join(SHRUNK).is_file();
        let note = if shrunk {
            "shrunk with wasm-opt when this gp was published"
        } else {
            "unshrunk: this gp was published on a machine without the web tools; from_source with fetch_tools builds it shrunk"
        };
        let said = preview_from(config, ready, [&dir, &assets, &made], &baselines)?;
        (said, shrunk, note.to_owned())
    } else {
        let (tools, tools_note) = match web_tools(config, a.fetch_tools) {
            Ok(t) => (t, None),
            Err(e) => (None, Some(e)),
        };
        let mut preview = Command::new("bash");
        if let Some(t) = &tools {
            preview.env("WEB_TOOLS", t);
        }
        preview
            .arg(config.repo.join("scripts/web/build-preview.sh"))
            .arg(&made)
            .arg(&dir)
            .arg(&assets)
            .args(&baselines);
        let said = run_step(config, &mut preview, "scripts/web/build-preview.sh")?;
        let note = match (&tools, tools_note) {
            (Some(_), _) => "shrunk with wasm-opt".to_owned(),
            (None, Some(e)) => format!("unshrunk: fetching the web tools failed: {e}"),
            (None, None) => {
                "unshrunk: no web tools found; set WEB_TOOLS, or pass fetch_tools to fetch them"
                    .to_owned()
            }
        };
        (said, tools.is_some(), note)
    };
    steps.push(json!({"step": "preview", "output": output}));

    // A game with its own code plays through its module, beside the page
    // (GitHub issue 332: until then a copy with a hook crate was built to
    // play without it, and the page's own interpreter refused its model).
    if let Some(m) = module_beside(&config.gp, &dir, &made, a.tuning)? {
        steps.push(json!({"step": "module", "output": [m["said"]]}));
        manifest["module"] = json!({"make": m["make"], "seconds": m["seconds"]});
    }

    // The theme the page opens in: the one asked for, else the game's own
    // (a published gp-web-prep older than the line leaves it out).
    let opens = a.theme.clone().or_else(|| gp_web_lift::default_theme(&dir));
    if let Some(t) = &opens {
        gp_web_lift::open_in(&made, t)?;
    }

    let mut names = Vec::new();
    walk(&made, &made, &mut names)?;
    let mut files = BTreeMap::new();
    for n in names.iter().filter(|n| n.as_str() != MANIFEST) {
        files.insert(n.clone(), sha256_file(&made.join(n))?);
    }
    manifest["wasm"] = json!({
        "bytes": fs::metadata(made.join("gp_web.wasm")).map(|m| m.len()).ok(),
        "optimized": shrunk,
        "from": if ready.is_some() { "published" } else { "source" },
        "note": note,
    });
    manifest["files"] = json!(files);
    manifest["build"] = json!(steps);
    let text = serde_json::to_string_pretty(&manifest).expect("JSON serializes") + "\n";
    fs::write(made.join(MANIFEST), &text).map_err(|e| format!("writing {MANIFEST}: {e}"))?;
    staged.land()?;
    Ok(Reply::ok(json!({
        "ok": true,
        "written": true,
        "out": out,
        "index": out.join("index.html"),
        // The theme the page opens in, when the game or the call names one.
        "opens": opens,
        "manifest": manifest,
        // A plain file server (python's http.server, say) sends none of the
        // public page's headers, and the page then refuses to run the game
        // (module-host.js needs the isolation headers for its shared
        // buffer), so the build is named to the host, which serves it as
        // the public page is served (crate::page_headers).
        "serve": serve_words(&out),
    })))
}

/// A build made beside the folder it is for and moved into its place whole,
/// so whoever reads that folder gets the build before or this one, never
/// one's model beside the other's module. Dropped before it lands, as when a
/// step fails, it leaves the folder as it was.
struct Staged {
    out: PathBuf,
    holder: PathBuf,
}

impl Staged {
    fn beside(out: &Path) -> Result<Self, String> {
        // The folder itself, when `out` is a link to it.
        let out = fs::canonicalize(out).unwrap_or_else(|_| out.to_owned());
        let (Some(parent), Some(name)) = (out.parent(), out.file_name()) else {
            return Err(format!("{} can't be a build's folder", out.display()));
        };
        let holder = parent.join(format!(
            ".{}.building-{}",
            name.to_string_lossy(),
            std::process::id()
        ));
        let s = Self { out, holder };
        // What a process of this number left when it was stopped.
        let _ = fs::remove_dir_all(&s.holder);
        fs::create_dir_all(s.made())
            .map_err(|e| format!("creating {}: {e}", s.made().display()))?;
        Ok(s)
    }

    /// Where the build is made: a folder of `out`'s own name, which
    /// build-preview.sh keeps its work by.
    fn made(&self) -> PathBuf {
        self.holder.join(self.out.file_name().unwrap_or_default())
    }

    fn land(self) -> Result<(), String> {
        let before = self.holder.join(".before");
        let had = self.out.exists();
        let moved = |e: std::io::Error| format!("moving the build to {}: {e}", self.out.display());
        if had {
            fs::rename(&self.out, &before).map_err(moved)?;
        }
        fs::rename(self.made(), &self.out).map_err(|e| {
            if had {
                let _ = fs::rename(&before, &self.out);
            }
            moved(e)
        })
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.holder);
    }
}

/// Whether the game in `dir` has code of its own: its package.toml names a
/// hook crate.
fn has_hooks(dir: &Path) -> bool {
    fs::read_to_string(dir.join("package.toml"))
        .ok()
        .and_then(|t| t.parse::<toml::Table>().ok())
        .is_some_and(|t| t.contains_key("hooks"))
}

/// The module of a game with hook code as `out/module.wasm`, built by the gp
/// at `gp` (`gp game build DIR`: from its kit, once for the hook code as it is,
/// and reused after), or with `tuning` the quick one (`--tuning`): what gp
/// said of it, how it was made (`make`) and the seconds it took. A game with
/// none has none there.
pub fn module_beside(
    gp: &Path,
    dir: &Path,
    out: &Path,
    tuning: bool,
) -> Result<Option<Value>, String> {
    let module = out.join("module.wasm");
    if !has_hooks(dir) {
        return Ok(None);
    }
    let started = std::time::Instant::now();
    let make = if tuning { "tuning" } else { "release" };
    let o = Command::new(gp)
        .args(["--json", "game", "build"])
        .args(tuning.then_some("--tuning"))
        .arg(dir)
        .env("GP_NO_HINTS", "1")
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("running gp game build: {e}"))?;
    if !o.status.success() {
        let err = String::from_utf8_lossy(&o.stderr);
        let last: Vec<&str> = err.lines().rev().take(12).collect();
        return Err(format!(
            "the game's own code didn't build (gp game build {}): {}",
            dir.display(),
            last.into_iter().rev().collect::<Vec<_>>().join("\n")
        ));
    }
    let v: Value =
        serde_json::from_slice(&o.stdout).map_err(|e| format!("gp game build's answer: {e}"))?;
    // Never the slow build in the quick one's place, or the other way,
    // without a word.
    if v["make"] != json!(make) {
        return Err(format!(
            "gp game build was asked for the {make} module and answered {}",
            v["make"]
        ));
    }
    let built = v["module"]
        .as_str()
        .ok_or("gp game build named no module")?;
    fs::copy(built, &module).map_err(|e| format!("copying {built}: {e}"))?;
    Ok(Some(json!({
        "said": v["said"].as_str().unwrap_or("built"),
        "make": make,
        "seconds": (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
    })))
}

#[cfg(test)]
mod share_tests {
    use super::{share_clash, share_link};

    /// #285: a shared page's folder is never the share folder or the
    /// registry, which the page build would clear.
    #[test]
    fn a_shared_page_never_lands_on_what_the_share_writes() {
        let d = tempfile::tempdir().unwrap();
        let share = d.path().join("home/work/share");
        let reg = d.path().join("reg");
        std::fs::create_dir_all(share.join("page")).unwrap();
        std::fs::create_dir_all(&reg).unwrap();
        for out in [
            share.clone(),
            share.join("page"),
            share.join("registry/x"),
            d.path().join("home"),
            reg.clone(),
            reg.join("page"),
            d.path().to_owned(),
        ] {
            assert!(
                share_clash(&out, &share, Some(&reg)).is_some(),
                "{}",
                out.display()
            );
        }
        assert_eq!(share_clash(&d.path().join("out"), &share, Some(&reg)), None);
        assert_eq!(share_clash(&reg, &share, None), None);
    }

    #[test]
    fn the_link_plays_the_game_by_name_at_the_pages_address() {
        assert_eq!(
            share_link(Some("https://hop.acme.workers.dev/"), "acme/my-hop"),
            "https://hop.acme.workers.dev/p?g=acme/my-hop"
        );
        assert_eq!(
            share_link(None, "local/my-hop"),
            "YOUR_PAGE/p?g=local/my-hop"
        );
    }
}
