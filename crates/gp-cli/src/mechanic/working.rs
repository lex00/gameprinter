//! The game's folder as a working copy on the screen page (GitHub issue
//! 352): what differs from the game as last kept ([`crate::game_keep`]),
//! and the person's KEEP and DROP, as PLAY for a new game has them
//! (crate::serve::journeys). A keep replays the game's baselines, so each
//! runs in a thread of its own and the page asks how it ended.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use gp_evidence::Paths;
use serde_json::{Value, json};

/// The two buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Press {
    Keep,
    Drop,
}

impl Press {
    const ALL: [Self; 2] = [Self::Keep, Self::Drop];

    /// The button a route's path ends with.
    pub(super) fn of(path: &str) -> Self {
        if path.ends_with("/drop") {
            Self::Drop
        } else {
            Self::Keep
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Drop => "drop",
        }
    }
}

/// Each game's last runs of the buttons since this server started, by the
/// game's name: `{state: running | done | failed, started_ms, ended_ms,
/// error, json}`, as a journey's jobs are.
static RUNS: Mutex<BTreeMap<(String, Press), Value>> = Mutex::new(BTreeMap::new());

fn runs() -> std::sync::MutexGuard<'static, BTreeMap<(String, Press), Value>> {
    RUNS.lock().unwrap_or_else(|e| e.into_inner())
}

/// `{working, jobs}`: what of the game in `dir` isn't kept (`gp game
/// changed`), and the buttons' last runs.
pub(super) fn state(paths: &Paths, game: &str, dir: &Path) -> Value {
    let jobs: serde_json::Map<String, Value> = {
        let runs = runs();
        Press::ALL
            .iter()
            .map(|p| {
                let last = runs.get(&(game.to_owned(), *p)).cloned();
                let never = || json!({"state": "never"});
                (p.word().to_owned(), last.unwrap_or_else(never))
            })
            .collect()
    };
    let working =
        crate::game_keep::status(dir, paths).unwrap_or_else(|e| json!({"error": format!("{e:#}")}));
    json!({"working": working, "jobs": jobs})
}

/// Starts `which` on the game in `dir`; refused while either button runs.
pub(super) fn press(paths: &Paths, game: &str, dir: &Path, which: Press) -> Result<(), String> {
    let started = gp_mcp::asks::now_ms();
    {
        let mut runs = runs();
        for p in Press::ALL {
            if runs
                .get(&(game.to_owned(), p))
                .is_some_and(|r| r["state"] == json!("running"))
            {
                return Err(format!("{} is running already", p.word()));
            }
        }
        runs.insert(
            (game.to_owned(), which),
            json!({"state": "running", "started_ms": started}),
        );
    }
    let (paths, game, dir) = (paths.clone(), game.to_owned(), dir.to_owned());
    std::thread::spawn(move || {
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match which {
            Press::Keep => crate::game_keep::keep(&dir, None, &paths),
            Press::Drop => crate::game_keep::drop(&dir, &paths),
        }));
        let mut v = match done {
            Ok(Ok(o)) => json!({"state": "done", "json": o.json}),
            Ok(Err(e)) => json!({"state": "failed", "error": format!("{e:#}")}),
            Err(_) => json!({"state": "failed", "error": "gp stopped while it ran"}),
        };
        v["started_ms"] = json!(started);
        v["ended_ms"] = json!(gp_mcp::asks::now_ms());
        runs().insert((game, which), v);
    });
    Ok(())
}
