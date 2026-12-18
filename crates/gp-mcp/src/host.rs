//! The tool `host_your_own`: the road to a registry and a page of the
//! person's own (docs/host-your-own.md), step by step, from `gp --json
//! registry host` (crates/gp-cli/src/registry_host.rs): a repo for the
//! registry, the registry in it, their namespace, their theme, the check
//! from outside, the link on the public page (which takes a link's
//! registry, r=), and a page of their own (gp page build and deploy).
//! Like `next` it reads and starts
//! nothing: every step's commands run through `gp_run`, where each publish
//! (grant, publish and reindex, which commit and push) asks the person
//! first ([`policy::publish_words`]).

use std::sync::LazyLock;

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::json;

use crate::{Config, Reply, ladders, policy, run_gp};

/// How each rung of the host road ([`ladders::HOST`]) is done, by its
/// key: the commands and who runs them. The rungs' order and names are
/// the ladder's.
fn how(key: &str) -> &'static str {
    match key {
        "repo" => {
            "a public GitHub repo for the registry, cloned: the person, or you with gh and their yes"
        }
        "registry" => "registry init git:DIR",
        "namespace" => "registry grant",
        "publish" => "registry publish and reindex, which list it",
        "check" => "registry check on the raw address, as a browser reads it",
        "share" => "link: the public page with g=, c= and r=, their registry, which holds no game",
        "page" => {
            "gp page build PAGE_DIR --themes RAW --content THEME (from the page this gp carries, no checkout, no ROM), then gp page deploy PAGE_DIR --worker NAME to their Cloudflare account; a game they made goes in one folder with its registry (gp game share, then gp page build PAGE_DIR --registry DIR --game NAME)"
        }
        _ => "",
    }
}

/// host_your_own's description: the host road's rungs from
/// [`ladders::HOST`], and the publishes gp_run asks for from the policy
/// table.
pub fn host_description() -> &'static str {
    static D: LazyLock<String> = LazyLock::new(|| {
        let steps: Vec<String> = ladders::HOST
            .rungs
            .iter()
            .enumerate()
            .map(|(i, r)| match how(r.key) {
                "" => format!("{} {}", i + 1, r.name),
                h => format!("{} {} ({h})", i + 1, r.name),
            })
            .collect();
        format!(
            "The road to a registry and a page of the person's own, the way the owner hosts lex00/gp-registry and the public page (docs/host-your-own.md), step by step from gp registry host. A theme is shared from a registry of your own: the public page plays it from a link that names your registry (r=), and installs the game from its own registry as always. The steps: {}. Gives stage (which step is now), stands (one sentence), next, steps (each with done, who, says, the commands in cli, and asks_first), raw (the registry's raw address, for r= and for gp page build --themes) and link. Reads only: run each step's commands through gp_run and call this again after each. Every step with asks_first writes to the outside world (a public repo, a commit pushed, an upload): tell the person exactly what and where and ask first; {}. registry is the checkout's folder; leave it out before there is one.",
            steps.join(", "),
            policy::publish_words()
        )
    });
    D.as_str()
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HostArgs {
    /// The registry's checkout on this computer: a clone of the person's
    /// public GitHub repo for it. Left out before there is one: the answer
    /// is then the first step, making that repo.
    #[serde(default)]
    pub registry: Option<String>,
    /// The person's theme as a package name, NAMESPACE/NAME
    /// (acme/harbor-lights); its namespace is the one to grant.
    #[serde(default)]
    pub theme: Option<String>,
    /// The theme's folder, for the publish command in the steps.
    #[serde(default)]
    pub theme_dir: Option<String>,
    /// The game the theme is for, NAMESPACE/NAME (acme/rooftop).
    #[serde(default)]
    pub game: Option<String>,
    /// The GitHub repo, OWNER/REPO, when the checkout's origin isn't a
    /// GitHub address.
    #[serde(default)]
    pub github: Option<String>,
}

/// A package name or OWNER/REPO: two plain parts.
fn two_parts(s: &str) -> bool {
    let ok = |p: &str| {
        !p.is_empty()
            && p.len() <= 100
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_' || b == b'.')
            && !p.starts_with('.')
    };
    s.split_once('/').is_some_and(|(a, b)| ok(a) && ok(b))
}

/// `host_your_own`.
pub fn host(config: &Config, a: HostArgs) -> Result<Reply, String> {
    let mut args: Vec<String> = vec!["registry".into(), "host".into()];
    if let Some(r) = &a.registry {
        if r.starts_with('-') || r.contains("://") {
            return Err(format!(
                "registry is the checkout's folder on this computer, not {r:?}"
            ));
        }
        args.push(r.strip_prefix("git:").unwrap_or(r).to_owned());
    }
    for (flag, v) in [
        ("--theme", &a.theme),
        ("--game", &a.game),
        ("--github", &a.github),
    ] {
        if let Some(v) = v {
            if !two_parts(v) {
                return Err(format!(
                    "{} is two parts, like acme/harbor-lights (got {v:?})",
                    &flag[2..]
                ));
            }
            args.push(flag.into());
            args.push(v.clone());
        }
    }
    if let Some(d) = &a.theme_dir {
        if d.starts_with('-') {
            return Err(format!("theme_dir is a folder, not {d:?}"));
        }
        args.push("--theme-dir".into());
        args.push(d.clone());
    }
    let os: Vec<&std::ffi::OsStr> = args.iter().map(|s| s.as_ref()).collect();
    let (code, mut v) = run_gp(config, &os)?;
    if code != 0 {
        return Err(v["error"]
            .as_str()
            .map_or_else(|| v.to_string(), str::to_owned));
    }
    v["how"] = json!(format!(
        "Run each step's cli through gp_run, one at a time, and call host_your_own again after each to see the next. A step with asks_first writes to the outside world (a public repo, a push, an upload): tell the person exactly what it does and where, and ask first; {}. Making the GitHub repo and deploying a page are done by the person, or by you with their yes.",
        policy::publish_words()
    ));
    Ok(Reply::ok(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn config(dir: &Path, body: &str) -> Config {
        let gp = dir.join("gp");
        std::fs::write(&gp, format!("#!/bin/sh\n{body}\n")).unwrap();
        crate::proc::make_executable(&gp).unwrap();
        Config {
            gp,
            repo: dir.to_owned(),
            work: dir.join("work"),
            home: dir.join("home"),
            rom: None,
            assets: None,
            games: None,
            worker_games: None,
        }
    }

    #[test]
    fn it_asks_gp_registry_host_and_passes_the_steps_on() {
        let dir = tempfile::tempdir().unwrap();
        let log = dir.path().join("args");
        let c = config(
            dir.path(),
            &format!(
                "echo \"$@\" > {}\necho '{{\"stage\": {{\"n\": 4}}, \"steps\": []}}'",
                log.display()
            ),
        );
        let r = host(
            &c,
            HostArgs {
                registry: Some("git:/tmp/acme-registry".into()),
                theme: Some("acme/harbor-lights".into()),
                theme_dir: None,
                game: Some("acme/rooftop".into()),
                github: None,
            },
        )
        .unwrap();
        assert!(!r.is_error);
        assert_eq!(r.json["stage"]["n"], 4);
        assert!(r.json["how"].as_str().unwrap().contains("ask first"));
        assert_eq!(
            std::fs::read_to_string(&log).unwrap().trim(),
            "--json registry host /tmp/acme-registry --theme acme/harbor-lights --game acme/rooftop"
        );
    }

    /// GitHub issue 276: the description's steps are the host ladder's
    /// rungs, in its order, each with how it is done.
    #[test]
    fn the_description_lists_the_host_ladders_rungs() {
        let d = host_description();
        let mut at = 0;
        for (i, r) in ladders::HOST.rungs.iter().enumerate() {
            let step = format!("{} {} (", i + 1, r.name);
            let found = d[at..].find(&step).map(|p| p + at);
            assert!(found.is_some(), "no {step:?} after {at} in {d}");
            at = found.unwrap();
            assert!(!how(r.key).is_empty(), "no how for {}", r.key);
        }
    }

    #[test]
    fn names_and_folders_are_held_to_their_shape() {
        let dir = tempfile::tempdir().unwrap();
        let c = config(dir.path(), "echo '{}'");
        let bad = |a: HostArgs| host(&c, a).unwrap_err();
        let none = || HostArgs {
            registry: None,
            theme: None,
            theme_dir: None,
            game: None,
            github: None,
        };
        assert!(
            bad(HostArgs {
                theme: Some("harbor".into()),
                ..none()
            })
            .contains("two parts")
        );
        assert!(
            bad(HostArgs {
                game: Some("a/b/c".into()),
                ..none()
            })
            .contains("two parts")
        );
        assert!(
            bad(HostArgs {
                registry: Some("--exec".into()),
                ..none()
            })
            .contains("folder")
        );
        assert!(
            bad(HostArgs {
                registry: Some("https://raw.githubusercontent.com/a/b/main".into()),
                ..none()
            })
            .contains("folder")
        );
    }
}
