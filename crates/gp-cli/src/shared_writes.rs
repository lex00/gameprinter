//! The home's shared files are written whole (GitHub issue 215's
//! follow-up, in 276): a file under `$GP_HOME/work/` or
//! `$GP_HOME/mechanics/` that two processes can write (gp serve's runner
//! and page, a session's gp, a worker's gp) goes through a temp file in
//! its folder and a rename (gp_mcp::whole, or a writer's own temp and
//! rename), never a plain `fs::write` a reader could see half of.

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    /// The functions that name the shared files, by the file each is
    /// defined in. The list is kept by hand: each was found from
    /// claims.rs, the quest log's writer (mechanic/session.rs) and
    /// gp_mcp::asks, then from every other writer gp serve's runner, the
    /// page and a session's gp all reach under `work/` and `mechanics/`
    /// (issue 276). The test fails when a name is no longer defined there,
    /// so a rename can't drop a file from it.
    const SHARED: &[(&str, &str)] = &[
        // work/asks/ID.json, the cards.
        ("crates/gp-mcp/src/asks.rs", "file"),
        // work/serve/serve.json, gp serve's record.
        ("crates/gp-mcp/src/asks.rs", "serve_file"),
        // work/serve/[GAME/]changes and page-changes, counted by every gp_run.
        ("crates/gp-mcp/src/activity.rs", "changes_file"),
        ("crates/gp-mcp/src/activity.rs", "page_changes_file"),
        // mechanics/GAME/queue.json, the quest logs (and the tools log).
        ("crates/gp-cli/src/mechanic/session.rs", "queue_file"),
        // mechanics/GAME/archive.json.
        ("crates/gp-cli/src/mechanic/archive.rs", "archive_file"),
        // mechanics/GAME/triage.toml, which gp mechanic propose adds to.
        ("crates/gp-cli/src/mechanic/triage.rs", "home_file"),
        // work/loop/trouble-health.json, the runner's and a session's health.
        ("crates/gp-cli/src/trouble.rs", "health_file"),
        // work/loop/runs/GAME.json, a game's port run.
        ("crates/gp-cli/src/port_run.rs", "file"),
        // work/serve/last-game.
        ("crates/gp-cli/src/serve/pages.rs", "last_file"),
        // $GP_HOME/loop.toml, the loop's settings (gp loop set, gp
        // in-progress).
        ("crates/gp-mcp/src/steps.rs", "settings_file"),
        // mechanics/GAME/rom-set, the ROM set a game's page plays.
        ("crates/gp-cli/src/mechanic/server.rs", "choice_file"),
        // $GP_HOME/claims/, made whole by a hard link.
        ("crates/gp-cli/src/claims.rs", "file_of"),
        // mechanics/GAME/current, the mechanic the page has open.
        ("crates/gp-cli/src/mechanic/session.rs", "current_file"),
        // work/runs/*.json, the calls running now.
        ("crates/gp-mcp/src/activity.rs", "runs_dir"),
        // work/published/GAME.json, a game's published record.
        ("crates/gp-cli/src/registry.rs", "published_file"),
    ];

    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }

    fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                rust_files(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs") {
                out.push(p);
            }
        }
    }

    /// The text of a source file before its test module.
    fn code(text: &str) -> &str {
        let end = text
            .find("\n#[cfg(test)]\nmod tests")
            .or_else(|| text.find("\n#[cfg(test)]\nmod "))
            .unwrap_or(text.len());
        &text[..end]
    }

    /// The source's items, split where a line starts a fn.
    fn fns(code: &str) -> Vec<&str> {
        let mut starts: Vec<usize> = vec![0];
        let mut at = 0;
        for line in code.split_inclusive('\n') {
            let t = line.trim_start();
            if t.starts_with("fn ")
                || t.starts_with("pub fn ")
                || t.starts_with("pub(crate) fn ")
                || t.starts_with("pub(super) fn ")
            {
                starts.push(at);
            }
            at += line.len();
        }
        starts.push(code.len());
        starts.windows(2).map(|w| &code[w[0]..w[1]]).collect()
    }

    /// Whether `body` calls `name` as a call (`name(`), not as part of a
    /// longer word or its own definition.
    fn calls(body: &str, name: &str) -> bool {
        let pat = format!("{name}(");
        body.match_indices(&pat).any(|(i, _)| {
            let before = body[..i].chars().next_back();
            let word = before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
            !word && !body[..i].ends_with("fn ")
        })
    }

    /// The module path a file is called by from elsewhere: its stem
    /// (`asks`, `triage`, `pages`).
    fn module(file: &str) -> String {
        Path::new(file)
            .file_stem()
            .unwrap()
            .to_string_lossy()
            .into_owned()
    }

    /// The value a `let` passes a name on as, when it is that name itself:
    /// `f`, `&f`, `f.clone()`, `f.to_owned()` or `f.to_path_buf()`. A name
    /// made from it (`f.with_extension("tmp")`) is another file.
    fn alias_of(expr: &str) -> Option<&str> {
        let e = expr.trim().trim_start_matches('&');
        let e = [".clone()", ".to_owned()", ".to_path_buf()"]
            .iter()
            .find_map(|s| e.strip_suffix(s))
            .unwrap_or(e);
        (!e.is_empty() && e.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).then_some(e)
    }

    /// The names `body` passes any of `vars` on as, through `let x = f;`
    /// or a tuple, `let (a, x) = (g, f.clone());`, until no new one comes.
    fn aliases(body: &str, vars: &[String]) -> Vec<String> {
        let mut all: Vec<String> = vars.to_vec();
        loop {
            let mut more = Vec::new();
            // Each statement on one line: a tuple's `let` spans several.
            for st in body.split(';') {
                let l = st.split_whitespace().collect::<Vec<_>>().join(" ");
                // The statement's last `let` (one inside a closure follows
                // the closure's own start).
                let Some(at) = l
                    .match_indices("let ")
                    .map(|(i, _)| i)
                    .filter(|&i| {
                        i == 0 || !l[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                    })
                    .last()
                else {
                    continue;
                };
                let rest = &l[at + "let ".len()..];
                let Some((lhs, rhs)) = rest.split_once('=') else {
                    continue;
                };
                let rhs = rhs.trim();
                let lhs = lhs.trim().trim_start_matches("mut ").trim();
                let pairs: Vec<(&str, &str)> = match (
                    lhs.strip_prefix('(').and_then(|x| x.strip_suffix(')')),
                    rhs.strip_prefix('(').and_then(|x| x.strip_suffix(')')),
                ) {
                    (Some(a), Some(b)) => a.split(',').zip(b.split(',')).collect(),
                    _ => vec![(lhs, rhs)],
                };
                for (a, b) in pairs {
                    let a = a.trim().trim_start_matches("mut ").trim();
                    if alias_of(b).is_some_and(|b| all.iter().any(|v| v == b))
                        && !all.iter().any(|v| v == a)
                        && !more.iter().any(|v: &String| v == a)
                    {
                        more.push(a.to_owned());
                    }
                }
            }
            if more.is_empty() {
                return all.split_off(vars.len());
            }
            all.extend(more);
        }
    }

    /// The test's own reading of a path passed on through names.
    #[test]
    fn a_shared_path_passed_on_is_followed() {
        let body = "let record = runs_dir(home).join(x);\nlet (h, r) = (\n    home.to_owned(),\n    record.clone(),\n);\nlet t = spawn(move || {\n    let q = &r;\n    let tmp = q.with_extension(\"tmp\");\n});\n";
        let vars = vec!["record".to_owned()];
        assert_eq!(aliases(body, &vars), ["r", "q"]);
    }

    /// Issue 276: no fn writes a shared file with a plain `fs::write`: the
    /// path it writes is one of [`SHARED`]'s calls, or a name bound to
    /// one in the fn (a temp file beside it, then renamed, is another
    /// name, so the whole write passes).
    #[test]
    fn the_homes_shared_files_are_written_whole() {
        let root = root();
        for (file, name) in SHARED {
            let text = std::fs::read_to_string(root.join(file)).unwrap();
            assert!(
                text.contains(&format!("fn {name}(")),
                "{file} no longer defines {name}: update SHARED in shared_writes.rs"
            );
        }
        let mut files = Vec::new();
        for c in ["crates/gp-cli/src", "crates/gp-mcp/src"] {
            rust_files(&root.join(c), &mut files);
        }
        let mut bad = Vec::new();
        for f in &files {
            let rel = f
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if rel.ends_with("tests.rs")
                || rel.contains("/tests/")
                || rel.ends_with("shared_writes.rs")
            {
                continue;
            }
            let text = std::fs::read_to_string(f).unwrap();
            for body in fns(code(&text)) {
                // The calls of a shared file's fn this body makes, as
                // written here (`file(` in its own file, `asks::serve_file(`
                // from another).
                let named: Vec<String> = SHARED
                    .iter()
                    .map(|(file, name)| {
                        if *file == rel {
                            (*name).to_owned()
                        } else {
                            format!("{}::{name}", module(file))
                        }
                    })
                    .filter(|n| calls(body, n))
                    .collect();
                if named.is_empty() {
                    continue;
                }
                // The names bound to one: `let f = queue_file(..)`, and the
                // names those are passed on as (aliases).
                let mut vars: Vec<String> = body
                    .lines()
                    .filter(|l| named.iter().any(|n| calls(l, n)))
                    .filter_map(|l| l.trim().strip_prefix("let "))
                    .filter_map(|l| l.split(['=', ':']).next())
                    .map(|v| v.trim().trim_start_matches("mut ").trim().to_owned())
                    .collect();
                vars.extend(aliases(body, &vars));
                for (i, _) in body.match_indices("fs::write(") {
                    let arg = body[i + "fs::write(".len()..]
                        .split([',', ')'])
                        .next()
                        .unwrap_or("")
                        .trim()
                        .trim_start_matches('&');
                    let to_shared =
                        vars.iter().any(|v| v == arg) || named.iter().any(|n| calls(arg, n));
                    if to_shared {
                        let line = body[i..].lines().next().unwrap_or("");
                        bad.push(format!("{rel}: fs::write({arg} ... ({line})"));
                    }
                }
            }
        }
        assert!(
            bad.is_empty(),
            "a shared file of the home written with a plain fs::write; use gp_mcp::whole::write:\n{}",
            bad.join("\n")
        );
    }
}
