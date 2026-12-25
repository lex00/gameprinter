//! The tool `next`: where the port of a game (or one of the person's
//! copies: a theme, a new game) stands, the one next step and who does it, from `gp --json progress --next` (the same answer as the
//! terminal and the page's status line, crates/gp-cli/src/next.rs). It
//! reads files only and starts nothing.
//!
//! With `wait_s` it asks again every [`POLL`] until the answer changes or
//! the time is up (at most [`MAX_WAIT`]), so an agent that works only over
//! MCP hears when the person hands it something or answers on the page.

use std::time::{Duration, Instant};

use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{Config, Reply, run_gp};

/// The longest `next` waits for a change.
pub const MAX_WAIT: Duration = Duration::from_secs(30);
/// How often it asks again while it waits.
pub const POLL: Duration = Duration::from_secs(2);

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NextArgs {
    /// The game, by its folder's name in the games checkout (rooftop).
    /// Default: the game whose page was opened last, or the only game.
    #[serde(default)]
    pub game: Option<String>,
    /// One of the person's copies instead of a port: a theme they are
    /// making (a folder under $GP_HOME/work/themes) or a new game (a copy
    /// under $GP_HOME/work/mcp), by its name, or theme/NAME or new/NAME.
    /// Every answer lists the copies in `copies`. Without game or copy, the
    /// copy opened last on the page answers when that was after the last
    /// game, and with no game in the games checkout the new game changed
    /// last.
    #[serde(default)]
    pub copy: Option<String>,
    /// A theme of a game in the games checkout instead, as GAME/THEME by
    /// their folders' names (rooftop/chalk): the first unfinished stage of
    /// the theme's ladder and its one next step, as `gp progress GAME/THEME
    /// --next` derives them from the theme's catalogue. Not with game or
    /// copy.
    #[serde(default)]
    pub theme: Option<String>,
    /// Seconds to wait for the answer to change (a hand-off or an answer
    /// from the page, a score), at most 30. 0 answers at once.
    #[serde(default)]
    pub wait_s: u64,
}

/// The ways in that are no port's (GitHub issue 344): what `next` says
/// beside its step for an original, a number to tune and a question about
/// gp, each with the call to make.
pub fn ways_in() -> Value {
    let run = |args: Value| json!({"tool": "gp_run", "arguments": args});
    json!([
        {"for": "Start an original, a game with no ROM",
         "call": run(json!({"command": "game new", "args": {"game": "NAME", "empty": true}})),
         "then": "next with copy NAME gives its next step; registry_search and template_fork start from a template instead"},
        {"for": "Tune a number of a game or a copy: how high a jump is, how fast a body walks",
         "call": {"tool": "surface_describe", "arguments": {"copy": "NAME"}},
         "then": "model_edit sets the number, run_preview plays it, validate says what it changed. While the person is tuning by playing, change the copy's files only: PLAY on its page builds and plays each change. Commit nothing until they say keep: gp_run game keep (one commit), game drop (the files put back), game changed (what isn't kept)"},
        {"for": "Whether gp has a thing and how to reach it",
         "call": {"tool": "search", "arguments": {"query": "WORDS"}},
         "then": "read its passage and use the tool or command it gives"},
    ])
}

/// A game's folder name: letters, digits, `-` and `_`.
fn game_ok(g: &str) -> bool {
    !g.is_empty()
        && g.len() <= 64
        && g.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Asks `ask` until its answer differs from `first` or `wait` is over,
/// every `poll`. Returns the last answer and whether it changed.
pub fn until_changed(
    first: Value,
    wait: Duration,
    poll: Duration,
    mut ask: impl FnMut() -> Result<Value, String>,
) -> Result<(Value, bool), String> {
    let until = Instant::now() + wait.min(MAX_WAIT);
    let mut last = first.clone();
    while Instant::now() + poll <= until {
        std::thread::sleep(poll);
        last = ask()?;
        if last != first {
            return Ok((last, true));
        }
    }
    Ok((last, false))
}

/// `next`.
pub fn next(config: &Config, a: NextArgs) -> Result<Reply, String> {
    let mut args: Vec<&std::ffi::OsStr> = vec!["progress".as_ref(), "--next".as_ref()];
    if let Some(g) = &a.game {
        if !game_ok(g) {
            return Err(format!(
                "a game is its folder's name in the games checkout: letters, digits, - and _ (got {g:?})"
            ));
        }
        args.push("--template".as_ref());
        args.push(g.as_ref());
    }
    if let Some(c) = &a.copy {
        let name = c
            .strip_prefix("theme/")
            .or_else(|| c.strip_prefix("new/"))
            .unwrap_or(c);
        if !game_ok(name) {
            return Err(format!(
                "a copy is its name (letters, digits, - and _), or theme/NAME or new/NAME (got {c:?})"
            ));
        }
        if a.game.is_some() {
            return Err("give game or copy, not both".into());
        }
        args.push("--copy".as_ref());
        args.push(c.as_ref());
    }
    if let Some(t) = &a.theme {
        if !t
            .split_once('/')
            .is_some_and(|(g, n)| game_ok(g) && game_ok(n))
        {
            return Err(format!(
                "a theme is GAME/THEME, the two folders' names: letters, digits, - and _ (got {t:?})"
            ));
        }
        if a.game.is_some() || a.copy.is_some() {
            return Err("give theme alone, without game or copy".into());
        }
        // gp progress GAME/THEME --next: the subject, then the flag.
        args.insert(1, t.as_ref());
    }
    let ask = || -> Result<Value, String> {
        let (code, v) = run_gp(config, &args)?;
        if code != 0 {
            return Err(v["error"]
                .as_str()
                .map_or_else(|| v.to_string(), str::to_owned));
        }
        Ok(v)
    };
    let started = Instant::now();
    let first = ask()?;
    let (mut v, changed) = if a.wait_s == 0 {
        (first, false)
    } else {
        until_changed(first, Duration::from_secs(a.wait_s), POLL, ask)?
    };
    v["changed"] = json!(changed);
    v["waited_s"] = json!(started.elapsed().as_secs());
    v["ways_in"] = ways_in();
    Ok(Reply::ok(v))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_returns_when_the_answer_changes() {
        let mut n = 0;
        let (v, changed) = until_changed(
            json!({"next": "a"}),
            Duration::from_secs(5),
            Duration::from_millis(5),
            || {
                n += 1;
                Ok(json!({"next": if n < 3 { "a" } else { "b" }}))
            },
        )
        .unwrap();
        assert!(changed);
        assert_eq!(v["next"], "b");
        assert_eq!(n, 3);
    }

    #[test]
    fn it_stops_at_the_wait_and_never_past_the_bound() {
        let t = Instant::now();
        let (_, changed) = until_changed(
            json!(1),
            Duration::from_millis(60),
            Duration::from_millis(10),
            || Ok(json!(1)),
        )
        .unwrap();
        assert!(!changed);
        assert!(t.elapsed() < Duration::from_secs(1));
        // A wait past the bound is cut to it: with a poll longer than the
        // bound, nothing is asked again.
        let t = Instant::now();
        let (_, changed) = until_changed(
            json!(1),
            Duration::from_secs(3600),
            MAX_WAIT + Duration::from_secs(1),
            || panic!("asked past the bound"),
        )
        .unwrap();
        assert!(!changed);
        assert!(t.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn a_game_name_is_a_folder_name() {
        assert!(game_ok("harbor-lights") && game_ok("t_1"));
        assert!(!game_ok("../x") && !game_ok("") && !game_ok("a b"));
    }

    /// The tool runs `gp --json progress --next [--template GAME]` and
    /// passes its answer through, with `changed` and `waited_s`.
    #[test]
    fn the_tool_passes_gps_answer_through() {
        let d = tempfile::tempdir().unwrap();
        let gp = d.path().join("gp");
        std::fs::write(
            &gp,
            "#!/bin/sh\necho \"$@\" > \"$(dirname \"$0\")/args\"\necho '{\"version\": \"next 2\", \"stands\": \"No game file is on this computer yet.\", \"next\": {\"who\": \"person\"}}'\n",
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&gp, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let config = Config {
            gp: gp.clone(),
            repo: d.path().into(),
            work: d.path().join("work"),
            home: d.path().join("home"),
            rom: None,
            assets: None,
            games: None,
            worker_games: None,
        };
        let r = next(
            &config,
            NextArgs {
                game: Some("rooftop".into()),
                copy: None,
                theme: None,
                wait_s: 0,
            },
        )
        .unwrap();
        assert!(!r.is_error);
        assert_eq!(r.json["next"]["who"], "person");
        assert_eq!(r.json["changed"], false);
        // And the ways in that are no port's.
        assert_eq!(r.json["ways_in"], ways_in());
        let args = std::fs::read_to_string(d.path().join("args")).unwrap();
        assert_eq!(args.trim(), "--json progress --next --template rooftop");
        assert!(
            next(
                &config,
                NextArgs {
                    game: Some("../x".into()),
                    copy: None,
                    theme: None,
                    wait_s: 0
                }
            )
            .is_err()
        );
        // A copy: a theme or a new game, by name or KIND/NAME.
        let r = next(
            &config,
            NextArgs {
                game: None,
                copy: Some("theme/clay".into()),
                theme: None,
                wait_s: 0,
            },
        )
        .unwrap();
        assert!(!r.is_error);
        let args = std::fs::read_to_string(d.path().join("args")).unwrap();
        assert_eq!(args.trim(), "--json progress --next --copy theme/clay");
        for bad in ["../x", "theme/../x", "a b"] {
            let r = next(
                &config,
                NextArgs {
                    game: None,
                    copy: Some(bad.into()),
                    theme: None,
                    wait_s: 0,
                },
            );
            assert!(r.is_err(), "{bad}");
        }
        // A theme of a game: gp progress GAME/THEME --next (GitHub issue
        // 116, landing 2), alone and by two folder names.
        let theme = |t: &str, game: Option<&str>| {
            next(
                &config,
                NextArgs {
                    game: game.map(str::to_owned),
                    copy: None,
                    theme: Some(t.into()),
                    wait_s: 0,
                },
            )
        };
        assert!(!theme("rooftop/chalk", None).unwrap().is_error);
        let args = std::fs::read_to_string(d.path().join("args")).unwrap();
        assert_eq!(args.trim(), "--json progress rooftop/chalk --next");
        for bad in ["chalk", "rooftop/../x", "a/b/c", "/chalk", "rooftop/"] {
            assert!(theme(bad, None).is_err(), "{bad}");
        }
        assert!(theme("rooftop/chalk", Some("rooftop")).is_err());
    }
}
