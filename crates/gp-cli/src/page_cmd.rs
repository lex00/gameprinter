//! `gp page`: a page of your own, from the page the released gp carries,
//! with no gameprinter or games checkout, no cargo and no ROM (GitHub
//! issues 161, 162 and 159).
//!
//! `gp page build OUT` copies the built public page (the one a release
//! carries, `crate::bundle::page`, else the newest that passed the release
//! check in `$GP_HOME/work/page-release/passed/`, else `--from DIR`) and
//! writes its page.json: the registry it installs games from (`--source`),
//! a second registry of themes (`--themes`), the theme it opens in
//! (`--content`), the page's own game (`--game`, with its facts from the
//! registry or `--facts`), and whether it takes a link's registry (`r=`,
//! on unless `--no-link-registry`: decision 13 of #170). With `--registry
//! DIR`, the registry folder goes in OUT beside the page and the page reads
//! it there (source `.`): one folder that hosts one game, with no registry
//! repo (#162). Analytics stay off unless the builder gives a PostHog key
//! (`--posthog-key` or GP_PAGE_POSTHOG_KEY, #173): a carried page's key,
//! its PostHog files and its About line are taken out.
//!
//! `gp page check DIR` is the publish check: what a page needs to play,
//! read from its files, and the registry beside it read as a page reads
//! it. `gp page deploy DIR --worker NAME` uploads it to the person's own
//! Cloudflare account with wrangler: a publish, asked first.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use serde_json::{Value, json};

use crate::Outcome;

/// The wrangler a deploy runs, pinned as the host road names it.
pub(crate) const WRANGLER: &str = "wrangler@4.157.0";

/// The Workers compatibility date a deploy gives.
const COMPAT_DATE: &str = "2026-11-01";

/// The analytics files a page built with a PostHog key holds.
const POSTHOG_FILES: &[&str] = &["posthog.js", "posthog-init.js"];

/// The About line saying what analytics send (scripts/web/public/index.html).
const ABOUT_ANALYTICS: &str = "<p id=\"about-analytics\"";

/// The two script lines a page with analytics loads them by.
const POSTHOG_SCRIPTS: &str =
    "<script src=\"posthog.js\"></script>\n<script src=\"posthog-init.js\"></script>\n";

#[derive(Subcommand, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum PageCmd {
    /// Build a page of your own from the page this gp carries: copy it to
    /// OUT and write its page.json. No checkout, cargo or ROM is needed.
    /// The page installs games from --source (or from --registry, put in
    /// OUT beside it) and takes a link's registry of themes (r=) unless
    /// --no-link-registry. Ends with gp page check's lines.
    ///
    /// Example: gp page build ~/my-page --source https://raw.githubusercontent.com/OWNER/REPO/main --game OWNER/GAME
    Build {
        /// The folder to write: new, empty, or a page built before.
        out: PathBuf,
        /// The https address of the registry the page installs games from
        /// (a raw GitHub address, say). Left out with no --registry, the
        /// carried page's own registry (the project's).
        #[arg(long, value_name = "URL")]
        source: Option<String>,
        /// A registry folder to put in OUT beside the page, which the page
        /// then reads where it is: one folder that hosts its games and
        /// themes, with no registry repo.
        #[arg(long, value_name = "DIR", conflicts_with = "source")]
        registry: Option<PathBuf>,
        /// The source's root key line (ssh-ed25519 ...), for a signed
        /// registry.
        #[arg(long, value_name = "LINE")]
        source_root: Option<String>,
        /// The https address of the list of the source's games, which the
        /// page's header links to.
        #[arg(long, value_name = "URL")]
        home: Option<String>,
        /// A second registry the page also takes themes from (games still
        /// come from the source), by its https address.
        #[arg(long, value_name = "URL")]
        themes: Option<String>,
        /// The themes registry's root key line.
        #[arg(long, value_name = "LINE", requires = "themes")]
        themes_root: Option<String>,
        /// The theme the page's own game opens in, NAMESPACE/NAME.
        #[arg(long, value_name = "NAME")]
        content: Option<String>,
        /// The page's own game, NAMESPACE/NAME: what it plays with no g= in
        /// its link. Its facts (title, player, ROM, help) come from its
        /// package's play/page.json in --registry, or --facts. Left out,
        /// the carried page's own game stays.
        #[arg(long, value_name = "NAME")]
        game: Option<String>,
        /// The page's own game's facts: its package's play/page.json.
        #[arg(long, value_name = "FILE", requires = "game")]
        facts: Option<PathBuf>,
        /// The page's title (default: its own game's).
        #[arg(long)]
        title: Option<String>,
        /// Play themes only from the page's own registries: a link's r= is
        /// not read.
        #[arg(long)]
        no_link_registry: bool,
        /// A PostHog project key (phc_...): the page counts visits and
        /// records sessions there, and its About box says so. Off without.
        #[arg(long, env = "GP_PAGE_POSTHOG_KEY", value_name = "KEY")]
        posthog_key: Option<String>,
        /// The https address PostHog events go to.
        #[arg(
            long,
            env = "GP_PAGE_POSTHOG_HOST",
            value_name = "URL",
            default_value = "https://us.i.posthog.com"
        )]
        posthog_host: String,
        /// The built page to start from (default: the one this gp carries).
        #[arg(long, value_name = "DIR")]
        from: Option<PathBuf>,
    },
    /// The publish check of a built page: its page.json, the files its
    /// index.html loads, its player, analytics only with a key, and the
    /// registry beside it (source .) read as a page reads it, with the
    /// page's own game in it. Exit 1 when one fails.
    ///
    /// Example: gp page check ~/my-page
    Check {
        /// The page's folder.
        dir: PathBuf,
    },
    /// Upload a built page to your own Cloudflare account as a Worker's
    /// static files, with wrangler (npx), after gp page check passes. The
    /// page is then public at https://WORKER.SUBDOMAIN.workers.dev. Log in
    /// once first with npx wrangler login. --dry-run checks and says the
    /// command, and uploads nothing.
    ///
    /// Example: gp page deploy ~/my-page --worker my-page --dry-run
    Deploy {
        /// The page's folder (gp page build's OUT).
        dir: PathBuf,
        /// The Worker's name: the first part of the page's address.
        #[arg(long)]
        worker: String,
        /// Check it and say what would run; upload nothing.
        #[arg(long)]
        dry_run: bool,
    },
}

pub fn run(cmd: &PageCmd, paths: &gp_evidence::Paths) -> Result<Outcome> {
    match cmd {
        PageCmd::Build {
            out,
            source,
            registry,
            source_root,
            home,
            themes,
            themes_root,
            content,
            game,
            facts,
            title,
            no_link_registry,
            posthog_key,
            posthog_host,
            from,
        } => {
            let from = match from {
                Some(f) => f.clone(),
                None => carried_page(&paths.home)?,
            };
            build(
                &from,
                out,
                &Spec {
                    source: source.as_deref(),
                    registry: registry.as_deref(),
                    source_root: source_root.as_deref(),
                    home: home.as_deref(),
                    themes: themes.as_deref(),
                    themes_root: themes_root.as_deref(),
                    content: content.as_deref(),
                    game: game.as_deref(),
                    facts: facts.as_deref(),
                    title: title.as_deref(),
                    link_registry: !no_link_registry,
                    posthog: posthog_key
                        .as_deref()
                        .filter(|k| !k.is_empty())
                        .map(|k| (k, posthog_host.as_str())),
                },
            )
        }
        PageCmd::Check { dir } => check(dir),
        PageCmd::Deploy {
            dir,
            worker,
            dry_run,
        } => deploy(dir, worker, *dry_run),
    }
}

/// The built page to start from: the one this gp carries, else the newest
/// that passed the release check in this home.
fn carried_page(home: &Path) -> Result<PathBuf> {
    if let Some(p) = crate::bundle::page() {
        return Ok(p);
    }
    let passed = home.join("work").join("page-release").join("passed");
    let newest = fs::read_dir(&passed)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.join("index.html").is_file() && p.join("page.json").is_file())
        .max_by_key(|p| {
            fs::metadata(p)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::UNIX_EPOCH)
        });
    newest.ok_or_else(|| {
        anyhow::anyhow!(
            "this gp carries no page (a released gp does: brew upgrade gp), and {} holds none that passed the release check: give a built page with --from DIR",
            passed.display()
        )
    })
}

/// What page.json says, from the build's arguments.
pub(crate) struct Spec<'a> {
    pub source: Option<&'a str>,
    pub registry: Option<&'a Path>,
    pub source_root: Option<&'a str>,
    pub home: Option<&'a str>,
    pub themes: Option<&'a str>,
    pub themes_root: Option<&'a str>,
    pub content: Option<&'a str>,
    pub game: Option<&'a str>,
    pub facts: Option<&'a Path>,
    pub title: Option<&'a str>,
    pub link_registry: bool,
    pub posthog: Option<(&'a str, &'a str)>,
}

/// An https address with no query or fragment.
fn https(s: &str) -> bool {
    s.strip_prefix("https://").is_some_and(|r| {
        !r.is_empty() && !r.contains(['?', '#']) && !r.chars().any(char::is_whitespace)
    })
}

/// A registry a page reads on this computer only (gp registry serve).
fn local_http(s: &str) -> bool {
    ["http://127.0.0.1:", "http://localhost:"]
        .iter()
        .any(|p| s.starts_with(p))
}

fn root_line_ok(s: &str) -> bool {
    let mut parts = s.split_whitespace();
    parts.next() == Some("ssh-ed25519")
        && parts.next().is_some_and(|k| {
            k.len() == 68
                && k.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
        })
}

fn package_name_ok(s: &str) -> bool {
    let (n, v) = s.split_once('@').unwrap_or((s, ""));
    gp_package::registry::name_ok(n)
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-' || b == b'+')
}

/// Text for HTML.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `html` with the text between `open` and `close` replaced.
fn replace_between(html: &str, open: &str, close: &str, with: &str) -> String {
    let Some(a) = html.find(open).map(|i| i + open.len()) else {
        return html.to_owned();
    };
    let Some(b) = html[a..].find(close).map(|i| a + i) else {
        return html.to_owned();
    };
    format!("{}{with}{}", &html[..a], &html[b..])
}

/// Copies every file under `from` into `to`.
fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from).with_context(|| format!("reading {}", from.display()))? {
        let e = e?;
        let dst = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &dst)?;
        } else {
            fs::copy(e.path(), &dst).with_context(|| format!("copying {}", e.path().display()))?;
        }
    }
    Ok(())
}

/// The registry folder's name (registry.toml's).
fn registry_name(reg: &Path) -> Option<String> {
    fs::read_to_string(reg.join("registry.toml"))
        .ok()?
        .parse::<toml::Table>()
        .ok()?
        .get("name")?
        .as_str()
        .map(str::to_owned)
}

/// A game's facts (its package's play/page.json) from a registry folder:
/// the catalog's latest version of it.
fn facts_in_registry(reg: &Path, game: &str) -> Result<Value> {
    use gp_package::registry::{Folder, Reader};
    let t = Folder(reg.to_owned());
    let r = Reader::unsigned(&t).map_err(anyhow::Error::msg)?;
    let now = crate::registry::utc(0)?;
    let c = r.catalog(&now).map_err(anyhow::Error::msg)?;
    let Some(p) = c.package.iter().find(|p| p.name == game) else {
        bail!(
            "the registry {} lists no {game} (its catalog has {}): publish it there first",
            reg.display(),
            c.package
                .iter()
                .map(|p| p.name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
    };
    if p.kind != "game" {
        bail!("{game} is a {} in {}, not a game", p.kind, reg.display());
    }
    let (_, files) = r
        .fetch(&p.name, &p.latest, &p.id)
        .map_err(anyhow::Error::msg)?;
    let b = files.get("play/page.json").ok_or_else(|| {
        anyhow::anyhow!(
            "{game}@{} has no play/page.json: it holds nothing a page can play",
            p.latest
        )
    })?;
    serde_json::from_slice(b).context("its play/page.json")
}

/// page.json's own-game fields from a game's facts.
fn take_facts(page: &mut Value, game: &str, facts: &Value) -> Result<()> {
    let rom = facts
        .get("rom")
        .filter(|r| r.is_object())
        .ok_or_else(|| anyhow::anyhow!("the facts of {game} have no rom"))?;
    let o = page.as_object_mut().expect("page.json is an object");
    for k in ["rom", "howto", "trademark", "made_by", "about", "content"] {
        o.remove(k);
    }
    o.insert("game".into(), json!(game));
    o.insert("rom".into(), rom.clone());
    for k in ["title", "player", "howto", "trademark", "made_by", "about"] {
        if let Some(v) = facts.get(k) {
            o.insert(k.into(), v.clone());
        }
    }
    Ok(())
}

/// Builds the page in `out` from the built page `from`.
pub(crate) fn build(from: &Path, out: &Path, s: &Spec) -> Result<Outcome> {
    if !from.join("index.html").is_file() || !from.join("page.json").is_file() {
        bail!(
            "{} isn't a built page (it has no index.html and page.json)",
            from.display()
        );
    }
    // Every argument held to its shape before anything is written.
    let source = match (s.source, s.registry) {
        (_, Some(reg)) => {
            if !reg.join("registry.toml").is_file() {
                bail!("--registry {}: no registry.toml there", reg.display());
            }
            ".".to_owned()
        }
        (Some(u), None) if https(u) || local_http(u) => u.trim_end_matches('/').to_owned(),
        (Some(u), None) => bail!(
            "--source {u}: the page reads a registry on another address only over https (or on this computer), so give its https address, such as https://raw.githubusercontent.com/OWNER/REPO/main"
        ),
        // The carried page's own registry, as it is.
        (None, None) => {
            let carried: Value = serde_json::from_str(&fs::read_to_string(from.join("page.json"))?)
                .context("the carried page.json")?;
            let u = carried["source"]["url"].as_str().unwrap_or_default();
            if !https(u) {
                bail!(
                    "the carried page reads its registry at {u:?}, not an https address: give the registry the page installs games from with --source URL, or --registry DIR"
                );
            }
            u.trim_end_matches('/').to_owned()
        }
    };
    let keep_source = s.source.is_none() && s.registry.is_none();
    for (flag, v) in [("--home", s.home), ("--themes", s.themes)] {
        if let Some(u) = v
            && !https(u)
        {
            bail!("{flag} {u}: an https address with no query");
        }
    }
    for (flag, v) in [
        ("--source-root", s.source_root),
        ("--themes-root", s.themes_root),
    ] {
        if let Some(r) = v
            && !root_line_ok(r)
        {
            bail!("{flag}: an ssh-ed25519 public key line");
        }
    }
    for (flag, v) in [("--content", s.content), ("--game", s.game)] {
        if let Some(n) = v
            && !package_name_ok(n)
        {
            bail!("{flag} {n}: a package name, NAMESPACE/NAME[@VERSION]");
        }
    }
    if let Some((key, host)) = s.posthog {
        let key_ok = key
            .strip_prefix("phc_")
            .is_some_and(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric()));
        if !key_ok {
            bail!("the PostHog key must be a project key: phc_ and letters and digits");
        }
        let h = host.trim_end_matches('/');
        if !https(h) || h["https://".len()..].contains('/') {
            bail!("the PostHog host must be an https address with no path, not {host}");
        }
        if POSTHOG_FILES.iter().any(|f| !from.join(f).is_file()) {
            bail!(
                "the page {} was built without analytics, so it holds no PostHog library to turn on: build one without a key, or build the page with scripts/web/build-page.sh and GP_PAGE_POSTHOG_KEY",
                from.display()
            );
        }
    }
    let facts = match (s.game, s.facts, s.registry) {
        (None, _, _) => None,
        (Some(g), Some(f), _) => Some(
            serde_json::from_str::<Value>(
                &fs::read_to_string(f).with_context(|| f.display().to_string())?,
            )
            .with_context(|| format!("{} doesn't parse as JSON", f.display()))?,
        )
        .map(|v| (g, v)),
        (Some(g), None, Some(reg)) => Some((g, facts_in_registry(reg, g)?)),
        (Some(g), None, None) => bail!(
            "--game {g}: give its facts with --facts FILE (its package's play/page.json), or the registry folder holding it with --registry DIR"
        ),
    };
    let out = std::path::absolute(out)?;
    // OUT is cleared before the copy: never the source or the registry.
    for (flag, p) in [("--from", Some(from)), ("--registry", s.registry)] {
        if let Some(p) = p
            && overlaps(&out, p)
        {
            bail!(
                "{} is, holds or is inside {flag} {}: building there would clear it; give a folder of its own",
                out.display(),
                p.display()
            );
        }
    }
    if out.exists() {
        let empty = fs::read_dir(&out)?.next().is_none();
        if !empty && !out.join("page.json").is_file() {
            bail!(
                "{} holds files and no page.json, so it isn't a page built before: give an empty or new folder",
                out.display()
            );
        }
        fs::remove_dir_all(&out).with_context(|| format!("clearing {}", out.display()))?;
    }
    copy_tree(from, &out)?;
    let mut page: Value = serde_json::from_str(&fs::read_to_string(out.join("page.json"))?)
        .context("the carried page.json")?;
    if !page.is_object() {
        bail!("the carried page.json isn't an object");
    }
    let carried_game = page["game"].as_str().unwrap_or_default().to_owned();
    if let Some((g, f)) = &facts {
        take_facts(&mut page, g, f)?;
    }
    let name = match s.registry {
        Some(reg) => registry_name(reg).unwrap_or_else(|| "my-registry".into()),
        None => registry_name_of_url(&source).unwrap_or_else(|| source.clone()),
    };
    let mut src = if keep_source {
        page["source"].clone()
    } else {
        json!({"name": name, "url": source})
    };
    if let Some(r) = s.source_root {
        src["root"] = json!(r);
    }
    if let Some(h) = s.home {
        src["home"] = json!(h);
    }
    let o = page.as_object_mut().expect("an object");
    o.insert("source".into(), src);
    match s.themes {
        Some(u) => {
            let mut t = json!({"name": u.trim_end_matches('/'), "url": u.trim_end_matches('/')});
            if let Some(r) = s.themes_root {
                t["root"] = json!(r);
            }
            o.insert("themes".into(), t);
        }
        None => {
            o.remove("themes");
        }
    }
    match s.content {
        Some(c) => {
            o.insert("content".into(), json!(c));
        }
        // A carried theme is the carried game's: it stays only with it.
        None if facts.is_some() => {
            o.insert("content".into(), Value::Null);
        }
        None => {}
    }
    if let Some(t) = s.title {
        o.insert("title".into(), json!(t));
    }
    if s.link_registry {
        o.insert("link_registry".into(), json!(true));
    } else {
        o.remove("link_registry");
    }
    o.insert(
        "made_with".into(),
        json!({"version": env!("CARGO_PKG_VERSION")}),
    );
    match s.posthog {
        Some((key, host)) => {
            o.insert(
                "analytics".into(),
                json!({"posthog": {"key": key, "host": host.trim_end_matches('/')}}),
            );
        }
        None => {
            o.remove("analytics");
        }
    }
    let title = page["title"].as_str().unwrap_or("Game Printer").to_owned();
    fs::write(
        out.join("page.json"),
        serde_json::to_string_pretty(&page)? + "\n",
    )?;
    // index.html: the page's title, and analytics only with a key.
    let mut html = fs::read_to_string(out.join("index.html"))?;
    html = replace_between(&html, "<title>", "</title>", &escape(&title));
    html = replace_between(
        &html,
        "<h1 id=\"title\" class=\"sign\">",
        "</h1>",
        &escape(&title),
    );
    if s.posthog.is_none() {
        html = html.replace(POSTHOG_SCRIPTS, "");
        html = html
            .split_inclusive('\n')
            .filter(|l| !l.contains(ABOUT_ANALYTICS) && !l.contains("src=\"posthog"))
            .collect();
        for f in POSTHOG_FILES {
            let _ = fs::remove_file(out.join(f));
        }
    }
    fs::write(out.join("index.html"), html)?;
    // The registry beside the page, when it hosts its own.
    if let Some(reg) = s.registry {
        for e in fs::read_dir(reg).with_context(|| reg.display().to_string())? {
            let e = e?;
            let name = e.file_name();
            let n = name.to_string_lossy();
            if n.starts_with('.') {
                continue;
            }
            if out.join(&name).exists() {
                bail!(
                    "the registry's {n} has the name of one of the page's own files, so the two can't share a folder"
                );
            }
            if e.file_type()?.is_dir() {
                copy_tree(&e.path(), &out.join(&name))?;
            } else {
                fs::copy(e.path(), out.join(&name))?;
            }
        }
    }
    let mut o = check(&out)?;
    let own = page["game"].as_str().unwrap_or_default().to_owned();
    let mut lines = vec![format!(
        "built a page in {} from {}: games from {}{}{}{}",
        out.display(),
        from.display(),
        if source == "." {
            "the registry in the same folder".to_owned()
        } else {
            source.clone()
        },
        s.themes
            .map_or(String::new(), |t| format!(", themes also from {t}")),
        if s.link_registry {
            ", and from a link's registry (r=)"
        } else {
            ""
        },
        if s.posthog.is_some() {
            "; analytics on (PostHog)"
        } else {
            "; no analytics"
        }
    )];
    lines.push(format!(
        "its own game: {own}{}",
        if facts.is_none() && own == carried_game {
            " (the carried page's; --game names another)"
        } else {
            ""
        }
    ));
    lines.push(o.text.clone());
    o.text = lines.join("\n");
    o.json["out"] = json!(out);
    o.json["from"] = json!(from);
    o.json["page"] = page;
    Ok(o)
}

/// A path with its links resolved, so far as it exists.
pub(crate) fn resolved(p: &Path) -> PathBuf {
    let p = std::path::absolute(p).unwrap_or_else(|_| p.to_owned());
    let mut rest = Vec::new();
    let mut at = p.as_path();
    loop {
        if let Ok(real) = fs::canonicalize(at) {
            return rest.iter().rev().fold(real, |acc, n| acc.join(n));
        }
        match (at.parent(), at.file_name()) {
            (Some(up), Some(n)) => {
                rest.push(n.to_owned());
                at = up;
            }
            _ => return p,
        }
    }
}

/// Whether one of two folders is, holds or is inside the other.
pub(crate) fn overlaps(a: &Path, b: &Path) -> bool {
    let (a, b) = (resolved(a), resolved(b));
    a.starts_with(&b) || b.starts_with(&a)
}

/// A raw GitHub address's repo name, for page.json's source name.
fn registry_name_of_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://raw.githubusercontent.com/")?;
    rest.split('/').nth(1).map(str::to_owned)
}

/// The local files index.html loads: its scripts' and styles' paths.
fn loaded_files(html: &str) -> Vec<String> {
    let mut out = Vec::new();
    for attr in ["src=\"", "href=\""] {
        let mut rest = html;
        while let Some(i) = rest.find(attr) {
            rest = &rest[i + attr.len()..];
            let Some(end) = rest.find('"') else { break };
            let v = &rest[..end];
            let local =
                !v.contains(':') && !v.starts_with('#') && !v.starts_with('/') && !v.is_empty();
            if local && (v.ends_with(".js") || v.ends_with(".css")) {
                out.push(v.to_owned());
            }
        }
    }
    out
}

/// The publish check of a built page in `dir`.
pub fn check(dir: &Path) -> Result<Outcome> {
    let mut lines = Vec::new();
    let mut failed = false;
    let mut step = |name: &str, r: std::result::Result<String, String>| match r {
        Ok(s) => lines.push(format!("ok      {name}: {s}")),
        Err(e) => {
            failed = true;
            lines.push(format!("FAILED  {name}: {e}"));
        }
    };
    let page: Option<Value> = fs::read_to_string(dir.join("page.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok());
    step(
        "page.json",
        match &page {
            None => Err("missing, or not JSON".into()),
            Some(p) => {
                let mut bad = Vec::new();
                for k in ["title", "game", "source", "rom"] {
                    if p.get(k).is_none_or(Value::is_null) {
                        bad.push(format!("no {k}"));
                    }
                }
                let url = p["source"]["url"].as_str().unwrap_or_default();
                if url != "." && !https(url) && !local_http(url) {
                    bad.push(format!(
                        "its source {url:?} isn't an https address or the folder itself (.)"
                    ));
                }
                if bad.is_empty() {
                    Ok(format!(
                        "{}, its own game {}, games from {url}",
                        p["title"].as_str().unwrap_or("?"),
                        p["game"].as_str().unwrap_or("?")
                    ))
                } else {
                    Err(bad.join("; "))
                }
            }
        },
    );
    let html = fs::read_to_string(dir.join("index.html")).unwrap_or_default();
    step(
        "index.html",
        if html.is_empty() {
            Err("missing".into())
        } else {
            let missing: Vec<String> = loaded_files(&html)
                .into_iter()
                .filter(|f| !dir.join(f).is_file())
                .collect();
            if missing.is_empty() {
                Ok(format!(
                    "{} files it loads, all here",
                    loaded_files(&html).len()
                ))
            } else {
                Err(format!(
                    "loads files that aren't here: {}",
                    missing.join(", ")
                ))
            }
        },
    );
    let player = [
        "game/index.html",
        "game/install.js",
        "game/gp-registry.wasm",
    ];
    let gone: Vec<&str> = player
        .iter()
        .copied()
        .filter(|f| !dir.join(f).is_file())
        .collect();
    step(
        "player",
        if gone.is_empty() {
            Ok("game/ holds the player and the installer".into())
        } else {
            Err(format!("game/ lacks {}", gone.join(", ")))
        },
    );
    let keyed = page
        .as_ref()
        .and_then(|p| p["analytics"]["posthog"]["key"].as_str())
        .is_some();
    let files = POSTHOG_FILES.iter().any(|f| dir.join(f).is_file());
    let loads = html.contains("src=\"posthog");
    step(
        "analytics",
        match (keyed, files, loads) {
            (false, false, false) => Ok("off: the page asks PostHog for nothing".into()),
            (true, true, true) => Ok("on, with the builder's PostHog key".into()),
            (false, _, _) => Err("PostHog's files or script lines are in the page with no key in page.json: it would send to someone else's project or fail".into()),
            (true, _, _) => Err("page.json has a PostHog key, and the page lacks posthog.js, posthog-init.js or the lines loading them".into()),
        },
    );
    let mut registry = Value::Null;
    if let Some(p) = &page
        && p["source"]["url"] == "."
    {
        let spec = dir.display().to_string();
        let r = crate::registry::check_cmd(&spec, None)?;
        let ok = r.json["ok"] == json!(true);
        let game = p["game"].as_str().unwrap_or_default();
        let listed = r
            .text
            .lines()
            .any(|l| l.starts_with(&format!("ok      {game}:")));
        step(
            "registry",
            if !ok {
                Err(format!(
                    "the registry in the folder doesn't read as a page reads it:\n{}",
                    r.text
                ))
            } else if !listed {
                Err(format!(
                    "the registry in the folder doesn't list the page's own game {game}"
                ))
            } else {
                Ok(format!(
                    "in the folder, listing {game}, every file by its hash"
                ))
            },
        );
        registry = r.json;
    }
    let _ = &mut step;
    Ok(Outcome {
        json: json!({"ok": !failed, "dir": dir, "lines": lines, "registry": registry}),
        text: lines.join("\n"),
        exit: u8::from(failed),
    })
}

/// The program that answers for npx: $GP_NPX, else npx.
fn npx() -> String {
    std::env::var("GP_NPX")
        .ok()
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "npx".into())
}

fn worker_ok(w: &str) -> bool {
    !w.is_empty()
        && w.len() <= 63
        && w.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !w.starts_with('-')
        && !w.ends_with('-')
}

/// The wrangler command a deploy of `dir` as `worker` runs.
pub(crate) fn deploy_args(dir: &Path, worker: &str) -> Vec<String> {
    vec![
        "--yes".into(),
        WRANGLER.into(),
        "deploy".into(),
        "--assets".into(),
        dir.display().to_string(),
        "--name".into(),
        worker.into(),
        "--compatibility-date".into(),
        COMPAT_DATE.into(),
    ]
}

/// `gp page deploy`: the check, then wrangler.
fn deploy(dir: &Path, worker: &str, dry_run: bool) -> Result<Outcome> {
    deploy_with(dir, worker, dry_run, &npx())
}

/// [`deploy`] with the program that answers for npx given.
pub(crate) fn deploy_with(dir: &Path, worker: &str, dry_run: bool, npx: &str) -> Result<Outcome> {
    if !worker_ok(worker) {
        bail!("--worker {worker}: a Worker's name is lower-case letters, digits and -");
    }
    let dir = std::path::absolute(dir)?;
    let c = check(&dir)?;
    if c.exit != 0 {
        return Ok(Outcome {
            json: json!({"ok": false, "uploaded": false, "check": c.json}),
            text: format!(
                "the page doesn't pass its check, so nothing is uploaded:\n{}",
                c.text
            ),
            exit: 1,
        });
    }
    let args = deploy_args(&dir, worker);
    let said = format!("{npx} {}", args.join(" "));
    if dry_run {
        return Ok(Outcome::ok(
            json!({"ok": true, "uploaded": false, "dry_run": true, "command": said, "check": c.json}),
            format!("{}\nwould run: {said}", c.text),
        ));
    }
    let o = Command::new(npx)
        .args(&args)
        .output()
        .with_context(|| format!("running {npx} (Node's npx)"))?;
    let out = String::from_utf8_lossy(&o.stdout).into_owned();
    if !o.status.success() {
        bail!(
            "{said} failed: {}",
            String::from_utf8_lossy(&o.stderr).trim()
        );
    }
    // wrangler prints the Worker's address.
    let address = out
        .split_whitespace()
        .find(|w| w.starts_with("https://") && w.contains(".workers.dev"))
        .map(str::to_owned);
    Ok(Outcome::ok(
        json!({"ok": true, "uploaded": true, "command": said, "address": address, "check": c.json}),
        format!(
            "{}\nuploaded: {said}\n{}",
            c.text,
            address.as_deref().map_or_else(
                || "wrangler named no address; Cloudflare's dashboard shows it under Workers"
                    .to_owned(),
                |a| format!("the page is public at {a}")
            )
        ),
    ))
}

#[cfg(test)]
mod tests;
