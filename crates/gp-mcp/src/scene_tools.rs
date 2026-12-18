//! `scene_find` and `scene_check` (docs/scripted-scenes.md, "The MCP
//! tool"): a game's scripted scene drafted from the code a clip ran, and
//! a model's scene held to a clip. Both run the server's own gp (`gp
//! scene find --json`, `gp scene check --json`) over the game's folder in
//! the games checkout and its corpus, and write nothing. The agent puts a
//! draft into the model with `model_edit` or by hand, then runs `gp model
//! check`. A reply never holds a value of the ROM: each value is the
//! address it is read from.

use std::ffi::OsString;
use std::path::PathBuf;

use schemars::JsonSchema;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::tools::ToolDef;
use crate::{Config, Reply};

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FindArgs {
    /// The game: its folder's name in the games checkout.
    pub game: String,
    /// The clip of the game's corpus that shows the scene, by its ID.
    pub clip: String,
    /// The frames the scene runs in, numbered from power-on (`A..B`
    /// without B, `A..=B` with it). Without it the whole clip is read.
    #[serde(default)]
    pub frames: Option<String>,
    /// The scene's routine, by address (`$C400`), instead of the one
    /// found. Without it the reply's `candidates` are the others weighed.
    #[serde(default)]
    pub routine: Option<String>,
    /// The scene's name in the draft; `scene` without it.
    #[serde(default)]
    pub name: Option<String>,
    /// The rule state the scene plays in, MACHINE.STATE, for the draft's
    /// `while`.
    #[serde(default, rename = "while")]
    pub while_state: Option<String>,
    /// The person's own ROM of the game (default: the one the server was
    /// started with, `gp mcp --rom`).
    #[serde(default)]
    pub rom: Option<String>,
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckArgs {
    /// The game: its folder's name in the games checkout.
    pub game: String,
    /// The clip of the game's corpus that shows the scene, by its ID.
    pub clip: String,
    /// The frames the scene runs in, numbered from power-on.
    pub frames: String,
    /// The scene, by its name in the game's model (`scenes.NAME`).
    pub scene: String,
    /// The person's own ROM of the game (default: the one the server was
    /// started with, `gp mcp --rom`).
    #[serde(default)]
    pub rom: Option<String>,
}

/// The tools, as [`crate::tools::list`] lists them.
pub fn list() -> Vec<ToolDef> {
    vec![
        ToolDef {
            name: "scene_find",
            title: "Draft a scripted scene from the code a clip ran",
            description: "A scripted scene of a ported game (an attract demo, an intermission) drafted from the code one clip of the game's corpus ran (docs/scripted-scenes.md): the scene's routine (with the candidates weighed), its actors by the state mapping's object slots, and its steps in order, each a set of an actor's field or a wait, with the instruction it models (pc), the frame it first ran on and where each value comes from, by address. toml is the draft as scenes.NAME for model.toml, unexplained the writes the mapping names no field for, todo what is left. It writes nothing: put the draft in with model_edit or by hand, then gp model check, then scene_check over the same clip. Runs gp scene find on the person's own ROM.",
            input_schema: schema::<FindArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
        ToolDef {
            name: "scene_check",
            title: "Hold a model's scene to a clip",
            description: "A scene of the game's model held to one clip of its corpus, step by step (docs/scripted-scenes.md, \"Checking a scene\"): for each step, the frame its instruction (pc) first ran on in the original beside the frame the model's scene player ran it on, both from the scene's first step. ok is true when every step agrees; first_off names the first that doesn't by its pc, so a wait a frame long or short shows as the step after it. It writes nothing. Runs gp scene check on the person's own ROM.",
            input_schema: schema::<CheckArgs>(),
            read_only: true,
            destructive: false,
            idempotent: true,
        },
    ]
}

fn schema<T: JsonSchema>() -> Value {
    let mut v = serde_json::to_value(schemars::schema_for!(T)).expect("a schema serializes");
    if let Some(o) = v.as_object_mut() {
        o.remove("$schema");
        o.remove("title");
    }
    v
}

/// Calls one of the tools; `None` for a name that isn't one.
pub fn call(config: &Config, name: &str, args: Value) -> Option<Reply> {
    fn with<T: DeserializeOwned>(args: Value, f: impl FnOnce(T) -> Result<Reply, String>) -> Reply {
        match serde_json::from_value::<T>(args) {
            Ok(a) => f(a).unwrap_or_else(Reply::error),
            Err(e) => Reply::error(format!("arguments: {e}")),
        }
    }
    Some(match name {
        "scene_find" => with(args, |a| find(config, a)),
        "scene_check" => with(args, |a| check(config, a)),
        _ => return None,
    })
}

/// The game's folder, its corpus and the ROM.
fn game_and_rom(
    config: &Config,
    game: &str,
    rom: Option<&str>,
) -> Result<(PathBuf, PathBuf), String> {
    if !crate::asks::game_ok(game) {
        return Err(format!("`{game}` isn't a game's folder name"));
    }
    let games = config
        .games
        .as_ref()
        .ok_or("no games checkout: set GP_GAMES_DIR, or start gp mcp in or beside it")?;
    let dir = games.join(game);
    if !dir.join(gp_model::MODEL_FILE).is_file() {
        return Err(format!("{} holds no game", dir.display()));
    }
    let rom = rom
        .map(PathBuf::from)
        .or_else(|| config.rom.clone())
        .ok_or(
            "give rom, the path of the person's own ROM of the game (or start gp mcp with --rom)",
        )?;
    Ok((dir, rom))
}

fn run(config: &Config, args: Vec<OsString>, what: &str) -> Result<Reply, String> {
    let refs: Vec<&std::ffi::OsStr> = args.iter().map(OsString::as_os_str).collect();
    let (code, j) = crate::run_gp(config, &refs)?;
    match code {
        0 | 1 => Ok(Reply::ok(j)),
        c => Err(format!("gp scene {what} exited {c}: {j}")),
    }
}

fn find(config: &Config, a: FindArgs) -> Result<Reply, String> {
    let (dir, rom) = game_and_rom(config, &a.game, a.rom.as_deref())?;
    let mut args: Vec<OsString> = vec![
        "scene".into(),
        "find".into(),
        rom.into(),
        "--clips".into(),
        dir.join("corpus.toml").into(),
        "--only".into(),
        a.clip.into(),
        "--frames".into(),
        a.frames.unwrap_or_else(|| "1..".into()).into(),
    ];
    for (k, v) in [
        ("--routine", a.routine),
        ("--name", a.name),
        ("--while", a.while_state),
    ] {
        if let Some(v) = v {
            args.push(k.into());
            args.push(v.into());
        }
    }
    run(config, args, "find")
}

fn check(config: &Config, a: CheckArgs) -> Result<Reply, String> {
    let (dir, rom) = game_and_rom(config, &a.game, a.rom.as_deref())?;
    let args: Vec<OsString> = vec![
        "scene".into(),
        "check".into(),
        rom.into(),
        "--clips".into(),
        dir.join("corpus.toml").into(),
        "--only".into(),
        a.clip.into(),
        "--frames".into(),
        a.frames.into(),
        "--scene".into(),
        a.scene.into(),
    ];
    run(config, args, "check")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::*;

    fn config(work: &Path, gp: PathBuf) -> Config {
        Config {
            gp,
            repo: work.to_owned(),
            work: work.to_owned(),
            home: work.join("home"),
            rom: None,
            assets: None,
            games: Some(work.join("games")),
            worker_games: None,
        }
    }

    #[test]
    fn scene_find_and_check_are_listed_with_their_schemas_and_read_only() {
        let all = crate::tools::list();
        for name in ["scene_find", "scene_check"] {
            let t = all.iter().find(|t| t.name == name).expect(name);
            assert_eq!(t.input_schema["type"], "object");
            assert!(t.read_only && !t.destructive, "{name}");
        }
        let c = config(Path::new("/nonexistent"), PathBuf::from("/nonexistent/gp"));
        assert!(crate::tools::call(&c, "scene_find", json!([])).is_some());
        let r = crate::tools::call(
            &c,
            "scene_check",
            json!({ "game": "../x", "clip": "a", "frames": "1..2", "scene": "demo" }),
        )
        .unwrap();
        assert!(r.is_error);
    }

    /// The tool runs the server's gp with the game's corpus and the ROM,
    /// and gives its reply as it is: steps whose values are addresses.
    #[cfg(unix)]
    #[test]
    fn scene_find_runs_gp_scene_find_over_the_games_corpus() {
        use std::os::unix::fs::PermissionsExt as _;
        let work = tempfile::tempdir().unwrap();
        let game = work.path().join("games/rooftop");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("model.toml"), "").unwrap();
        let args_file = work.path().join("args");
        let gp = work.path().join("gp");
        std::fs::write(
            &gp,
            format!(
                "#!/bin/sh\necho \"$@\" > {}\necho '{{\"routine\": \"$C400\", \"steps\": [{{\"pc\": \"$C40C\", \"kind\": \"set\", \"from\": {{\"imm\": \"$C40B\"}}}}]}}'\n",
                args_file.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&gp, std::fs::Permissions::from_mode(0o755)).unwrap();
        let c = config(work.path(), gp);
        let r = call(
            &c,
            "scene_find",
            json!({ "game": "rooftop", "clip": "title.003", "frames": "600..961", "name": "demo", "rom": "/roms/rooftop.zip" }),
        )
        .unwrap();
        assert!(!r.is_error, "{}", r.json);
        assert_eq!(r.json["steps"][0]["from"]["imm"], "$C40B");
        let args = std::fs::read_to_string(&args_file).unwrap();
        assert!(
            args.starts_with("--json scene find /roms/rooftop.zip --clips "),
            "{args}"
        );
        assert!(
            args.contains(
                "games/rooftop/corpus.toml --only title.003 --frames 600..961 --name demo"
            ),
            "{args}"
        );
    }
}
