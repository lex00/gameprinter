//! The MCP server: the tools of [`crate::tools`] over stdio, with the
//! official Rust SDK (`rmcp`). Requests are newline-delimited JSON-RPC on
//! stdin and stdout; nothing else may write to stdout while it runs.
//!
//! The SDK's types are built from JSON where they're `non_exhaustive`, so
//! the tool list stays plain data and an SDK update that adds fields
//! doesn't touch this file.

use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, GetPromptRequestParams,
    GetPromptResponse, GetPromptResult, Implementation, InitializeRequestParams, InitializeResult,
    ListPromptsResult, ListResourcesResult, ListToolsResult, PaginatedRequestParams,
    ProgressNotificationParam, ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult,
    ServerCapabilities, ServerConfig, ServerRequest, Tool,
};
use rmcp::service::{PeerRequestOptions, RequestContext};
use rmcp::{ErrorData, RoleServer, ServerHandler, ServiceExt};
use serde_json::{Value, json};

use crate::{Config, Reply, elicit, prompts, tools};

/// The prompts' names, for a refusal.
fn prompt_names() -> String {
    prompts::SOURCES
        .iter()
        .map(|s| s.name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// How often a long tool call reports progress.
pub const PROGRESS_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// How a change lands, in one sentence: the rule of AGENTS.md. The
/// instructions, the plugin's hook, porter.md, port.md, the skills and
/// `next` quote it word for word, and a test holds each to it, so no
/// agent-facing place says a change lands any other way (#174).
#[macro_export]
macro_rules! how_a_change_lands {
    () => {
        "A commit lands a change (AGENTS.md): change a game through gp's tools or in a worktree of the games repo, commit it there and push it to main; change gameprinter with a commit, run the tests of the code it touches, publish the build with gp self publish and push it to main."
    };
}

/// [`how_a_change_lands`] as a constant.
pub const HOW_A_CHANGE_LANDS: &str = how_a_change_lands!();

/// What the server tells a client when it connects.
pub const INSTRUCTIONS: &str = concat!(
    "In Game Printer, a model is a game's rules and numbers as plain text (model.toml), read when the game loads and never compiled, and a template is a game's folder holding a model and nothing from any ROM, ready to copy. What a person makes here plays in a browser with nothing installed; it is never a new ROM. Porting a ROM the person owns is what gp is for, and you start it when they ask (roms add, roms scan, game new): gp reads their ROM on their own machine the way an emulator does, to play it, record clips and read its code; the model is the game's rules and numbers written as text and checked against clips of that ROM; no ROM bytes, art lifted from the ROM or built game go in any repo, commit or release; and the port reads its art and levels from the player's own ROM when it plays, so it plays only for someone who has the ROM. That is not recreating someone else's game. A new game or theme of the person's own is a copy of a template with new art. Some games also have custom code (Rust hooks) for what the model text can't say. Every ported game's folder in the games checkout is a template, and so is each folder under the repo's templates/ (Moss Hop and the games made here). Find a template with registry_search and copy it for the person with template_fork (its reply says whether the copy is ready and, if not, the next step), or start a game from nothing with gp_run running game new NAME with empty true (one stage, a player that walks and jumps, plain pictures, no sound, ready to build; every tool below then names it as a copy), read the copy with surface_describe, change it with model_edit and contract_edit (model paths, docs/formats/model-path.md), replace its art with assets_generate and assets_place, edit a sprite or a level tile with assets_edit (assets_history reads what the person decided on its card; assets_export hands a sprite to their pixel editor), change its music and effects with sound_edit after sound_describe (sound_banks lists what they can play through, sound_preview plays a run with them), try it with run_preview, hold it to its contract with validate, measure and correct a ported game's feel with model_refine (asking the person model_questions), and build it for the browser with build_publish. When the person wants their own registry and page (a theme maker hosting their theme, say), host_your_own walks the road step by step: their repo, the registry in it, their namespace, their theme, the check from outside, the public page with their registry as r= (games still come from the page's own registry; theirs adds themes), and optionally a page of their own; run each step through gp_run and ask before every one that writes to the outside world. When the person points at the screen on their page and says what's wrong, it comes as their turn in the talk of the mechanic open there, with point (the recording, the frame, the box and what is under it): gp mechanic wait GAME (through gp_run) waits for it and gp mechanic show GAME MECHANIC reads it; answer in plain words with gp mechanic say GAME MECHANIC. When the turn asks what something is (point.ask is explain), run the gp element explain call it names (point.explain) through gp_run and answer from its output, saying what it could not determine. Show them what you talk about with screen_show, and find the moment their words name in a recording (the second jump) with moments. For a theme whose figures gp theme generate --enhance makes, read one pose with its candidates with pose_show, and lock the one the person approved with pose_approve. To read a ROM's code as it runs, watch_start starts a watch session and watch_events follows it; watch_watch and watch_hook run it again watching addresses or hooking instructions, watch_detail gives a window's instructions, watch_explore searches again, watch_point says what is under a box of the screen and view_now what the person's watch page shows. Every edit is checked and written in canonical form; a refused edit writes nothing. When the loop's runner is on, the loop does the work, and your job is the setup, not the work: run gp loop health through gp_run at the start and after anything changes, and fix each PROBLEM it lists (a gp serve on an old build or down: restart it on the published gp; a stuck row or card: set it from its worker's report; a bug in the loop or the tools: fix it with a commit, publish that build so the person uses it at once, and push it to main, where GitHub runs the checks); put what the person reports into the quest log as a row (gp mechanic queue) instead of doing it yourself, tell them in one line what is on their page, and never do a row's work or raise a row's card yourself. Without a runner, call next at the start of every conversation and after each step you take, tell the person where things stand and offer its next step in plain words without being asked, and start what it marks for the tools yourself. While the person plays, call next with wait_s so you hear when they hand you something. The named tools are the short road for common steps; gp_commands lists every other gp command (porting steps such as roms scan, game new, corpus score and progress among them) and gp_run runs any of them. gp_run asks the person first only for a paid call, with its cost, and a publish, with the public address it goes to (gp_commands lists which commands); every other command runs at once, and gp from your own shell runs the same. template_fork asks for the path of the person's own ROM when a copy needs one that isn't in their ROM folder. Ask the person only about what they judge by watching, with the clip that shows it: gp mechanic queue GAME ROW --status \"asking you\" --note QUESTION --clip N --frames A-B --look THEME puts LOOK AT IT on the row and its card, which sets the original beside the model on their screen, and their yes on a look in the game's own pictures locks it (gp mechanic approve through gp_run when they say yes in other words). ",
    how_a_change_lands!(),
    " Every agent gets the same words from this server's prompts, also served as resources: port is what to do to start or go on with a port, one step at a time; porter is the brief for one step of it, to hand to a subagent or to follow yourself; element-extraction, level-design, theme-generation and character-poses are the skills (gp://skills/NAME): read the skill before the work it covers."
);

/// The tools a loop worker may call, and so the only ones its server
/// lists (issue 54): the runner allows it these three by name
/// (crates/gp-cli/src/serve/runner.rs, claude_args), and the definitions
/// of the thirty it may not call cost it tokens on every turn.
pub const WORKER_TOOLS: &[&str] = &["next", "gp_commands", "gp_run"];

/// What the server tells a loop worker's agent when it connects: its
/// brief has the rest, and the person's road (the named tools, the page,
/// the prompts) is not a worker's.
pub const WORKER_INSTRUCTIONS: &str = "You are a worker in Game Printer's loop: your brief on stdin is the work. This server gives you three tools. gp_run runs any gp command; gp_commands lists every gp command with its rule; next says where a game's port stands. Any gp command also runs from your shell. A refusal says what to run instead.";

/// Whether this server serves a loop worker: the runner started it with
/// the worker's step (`GP_STEP`).
pub fn serves_worker() -> bool {
    std::env::var_os(crate::steps::STEP_ENV).is_some_and(|v| !v.is_empty())
}

/// The tools as MCP tool definitions.
pub fn tool_list() -> Vec<Tool> {
    tools_for(false)
}

/// The tools this server lists: every one, or for a worker's server only
/// [`WORKER_TOOLS`].
pub fn tools_for(worker: bool) -> Vec<Tool> {
    tools::list()
        .into_iter()
        .filter(|t| !worker || WORKER_TOOLS.contains(&t.name))
        .map(|t| {
            serde_json::from_value(json!({
                "name": t.name,
                "title": t.title,
                "description": t.description,
                "inputSchema": t.input_schema,
                "annotations": {
                    "title": t.title,
                    "readOnlyHint": t.read_only,
                    "destructiveHint": t.destructive,
                    "idempotentHint": t.idempotent,
                    "openWorldHint": false,
                },
            }))
            .expect("a tool definition fits the SDK's type")
        })
        .collect()
}

/// A reply as an MCP tool result: the JSON as structured content and as
/// text, for clients that read only text; when the reply has a next step
/// (crate::next_step), a last text item gives it in one line.
pub fn tool_result(reply: &Reply) -> CallToolResult {
    let text = serde_json::to_string_pretty(&reply.json).expect("JSON serializes");
    let mut content = vec![json!({ "type": "text", "text": text })];
    if let Some(l) = crate::next_step::line(&reply.json) {
        content.push(json!({ "type": "text", "text": l }));
    }
    serde_json::from_value(json!({
        "content": content,
        "structuredContent": reply.json,
        "isError": reply.is_error,
    }))
    .expect("a tool result fits the SDK's type")
}

/// How often a session that stays connected records its client again, so
/// one open for longer than a week still counts (crate::clients::WEEK_MS).
pub const RECORD_EVERY_MS: u64 = 3600 * 1000;

#[derive(Clone)]
pub struct Server {
    config: Arc<Config>,
    /// The version it says it is: the gp serving it, not this crate.
    version: Arc<str>,
    /// When this session last recorded its client (crate::clients), 0
    /// before it has.
    recorded_ms: Arc<std::sync::atomic::AtomicU64>,
}

impl Server {
    pub fn new(config: Config, version: &str) -> Self {
        Self {
            config: Arc::new(config),
            version: version.into(),
            recorded_ms: Arc::default(),
        }
    }

    /// Records the client in the home (crate::clients), so gp knows an
    /// agent is connected: from its initialize (`start`, its params as
    /// JSON) when `force`, else at most every [`RECORD_EVERY_MS`]. A client
    /// on protocol 2026-07-28 sends no initialize: every request carries
    /// its clientInfo instead, so each request comes here.
    fn note_client(&self, start: &Value, force: bool) {
        use std::sync::atomic::Ordering;
        let now = crate::asks::now_ms();
        let last = self.recorded_ms.load(Ordering::Relaxed);
        if !force && last != 0 && now.saturating_sub(last) < RECORD_EVERY_MS {
            return;
        }
        self.recorded_ms.store(now.max(1), Ordering::Relaxed);
        if let Err(e) = crate::clients::record(&self.config.home, start, &self.version, now) {
            eprintln!("gp mcp: couldn't record the client: {e}");
        }
    }

    /// [`Server::note_client`] for any request but initialize: the
    /// client's name and version from the request (or the session's
    /// start).
    fn note_request(&self, context: &RequestContext<RoleServer>) {
        let info = context
            .client_info()
            .and_then(|i| serde_json::to_value(i).ok())
            .unwrap_or(Value::Null);
        self.note_client(&json!({ "clientInfo": info }), false);
    }
}

impl ServerHandler for Server {
    /// The default start, after recording the client in the home
    /// (crate::clients), so gp knows an agent is connected.
    async fn initialize(
        &self,
        request: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        if let Ok(start) = serde_json::to_value(&request) {
            self.note_client(&start, true);
        }
        context.peer.set_peer_info(request.clone());
        self.negotiate_initialize(&request)
    }

    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                // Said once the server moved onto a newer gp (crate::follow).
                .enable_tool_list_changed()
                .enable_prompts()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new("game-printer", &*self.version))
        .with_instructions(if serves_worker() {
            WORKER_INSTRUCTIONS
        } else {
            INSTRUCTIONS
        })
    }

    async fn list_prompts(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListPromptsResult, ErrorData> {
        self.note_request(&context);
        Ok(serde_json::from_value(prompts::list()).expect("a prompt list"))
    }

    async fn get_prompt(
        &self,
        request: GetPromptRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<GetPromptResponse, ErrorData> {
        self.note_request(&context);
        let args = request.arguments.unwrap_or_default();
        let Some(p) = prompts::get(&request.name, &args) else {
            return Err(ErrorData::invalid_params(
                format!(
                    "there's no prompt named `{}`; there are {}",
                    request.name,
                    prompt_names()
                ),
                None,
            ));
        };
        let r: GetPromptResult = serde_json::from_value(p).expect("a prompt fits the SDK's type");
        Ok(r.into())
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        self.note_request(&context);
        Ok(serde_json::from_value(prompts::resources()).expect("a resource list"))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        self.note_request(&context);
        let Some(r) = prompts::read(&request.uri) else {
            return Err(ErrorData::resource_not_found(
                format!("there's no resource `{}`", request.uri),
                None,
            ));
        };
        let r: ReadResourceResult =
            serde_json::from_value(r).expect("a resource fits the SDK's type");
        Ok(r.into())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        self.note_request(&context);
        Ok(
            serde_json::from_value(json!({ "tools": tools_for(serves_worker()) }))
                .expect("a tool list"),
        )
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        self.note_request(&context);
        let name = request.name.to_string();
        let args = Value::Object(request.arguments.unwrap_or_default());
        let config = self.config.clone();
        // A client that shows forms gets the tool's questions to the person
        // as forms (crate::elicit).
        let asker = form_asker(&context);
        // Tools block (child processes, the interpreter), so they run off
        // the runtime's thread.
        let tool = name.clone();
        // Every reply ends with the next step (crate::next_step).
        let mut handle = tokio::task::spawn_blocking(move || {
            elicit::with(asker, || {
                let mut r = tools::call(&config, &tool, args.clone())?;
                crate::next_step::attach(&config, &tool, &args, &mut r);
                Some(r)
            })
        });
        // While a tool runs, a client that sent a progress token hears from
        // it every PROGRESS_EVERY: how long it has run.
        let token = context.meta.get_progress_token();
        let started = std::time::Instant::now();
        let mut ticks = 0u32;
        let joined = loop {
            match tokio::time::timeout(PROGRESS_EVERY, &mut handle).await {
                Ok(done) => break done,
                Err(_) => {
                    let Some(token) = token.clone() else { continue };
                    ticks += 1;
                    let message = format!("{name} running, {} s", started.elapsed().as_secs());
                    let _ = context
                        .peer
                        .notify_progress(
                            ProgressNotificationParam::new(token, f64::from(ticks))
                                .with_message(message),
                        )
                        .await;
                }
            }
        };
        let reply = joined
            .map_err(|e| ErrorData::internal_error(format!("the tool panicked: {e}"), None))?;
        match reply {
            Some(r) => Ok(tool_result(&r).into()),
            None => Err(ErrorData::invalid_params(
                format!("there's no tool named `{}`", request.name),
                None,
            )),
        }
    }
}

/// How long a form waits for the person before the question goes back to
/// the agent as before.
pub const FORM_WAITS: std::time::Duration = std::time::Duration::from_secs(15 * 60);

/// Whether a client's start (its initialize params, as JSON) says it shows
/// forms: an `elicitation` capability, with form mode or no mode named, on
/// a protocol before 2026-07-28 (which forbids a server's own requests;
/// its forms come back in a tool's result, which this server doesn't send).
pub fn shows_forms(client: &Value) -> bool {
    let e = &client["capabilities"]["elicitation"];
    let before = client["protocolVersion"]
        .as_str()
        .is_some_and(|v| v < "2026-07-28");
    before && e.is_object() && (e["form"].is_object() || e["url"].is_null())
}

/// The way a tool call asks the person with a form (`elicitation/create`
/// to the client), when the client said it shows them: run on the tool's
/// blocking thread, it waits on the runtime for the answer.
fn form_asker(context: &RequestContext<RoleServer>) -> Option<Arc<elicit::Asker>> {
    let info = context.peer.peer_info()?;
    if !shows_forms(&serde_json::to_value(&*info).ok()?) {
        return None;
    }
    let peer = context.peer.clone();
    let rt = tokio::runtime::Handle::current();
    Some(Arc::new(move |message: &str, schema: Value| {
        let form = json!({
            "method": "elicitation/create",
            "params": {"mode": "form", "message": message, "requestedSchema": schema},
        });
        let req: ServerRequest = match serde_json::from_value(form) {
            Ok(r) => r,
            Err(e) => return elicit::Answer::NoForm(format!("the form isn't the SDK's: {e}")),
        };
        let mut opts = PeerRequestOptions::no_options();
        opts.timeout = Some(FORM_WAITS);
        let got = rt.block_on(async {
            peer.send_request_with_option(req, opts)
                .await?
                .await_response()
                .await
        });
        match got {
            Ok(r) => answer_of(&serde_json::to_value(r).unwrap_or(Value::Null)),
            Err(e) => elicit::Answer::NoForm(format!("the form didn't come back: {e}")),
        }
    }))
}

/// The person's answer from the client's reply to a form (an
/// `ElicitResult` as JSON).
pub fn answer_of(r: &Value) -> elicit::Answer {
    match r["action"].as_str() {
        Some("accept") => elicit::Answer::Sent(r["content"].clone()),
        Some("decline") => elicit::Answer::Declined,
        Some("cancel") => elicit::Answer::Closed,
        _ => elicit::Answer::NoForm(format!("the client's reply to the form isn't one: {r}")),
    }
}

/// Serves the tools on stdin and stdout until the client closes stdin,
/// saying it is `version` (the gp serving them). A person's server moves
/// onto a newly published gp between calls (crate::follow); started by
/// one that moved, it takes up that session.
pub fn serve_stdio(config: Config, version: &str) -> Result<(), String> {
    use crate::follow;
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("starting the runtime: {e}"))?;
    let resumed = follow::Handover::resumed();
    let now = crate::asks::now_ms();
    let started_ms = resumed.as_ref().map_or(now, |h| h.started_ms);
    let person = !serves_worker();
    let input = follow::stdin();
    let follows = person
        && input.is_some()
        && std::env::var_os(follow::NO_RELOAD_ENV).is_none_or(|v| v.is_empty() || v == "0");
    if person {
        follow::record(&config.home, started_ms, now, follows, None);
    }
    let mover = follows.then(|| follow::mover(config.home.clone(), started_ms, now));
    let stdout = std::io::stdout();
    let transport = match input {
        Some(f) => follow::Stdio::new(f, stdout, resumed.as_ref(), started_ms, mover),
        None => follow::Stdio::new(std::io::stdin(), stdout, resumed.as_ref(), started_ms, None),
    };
    let server = Server::new(config, version);
    rt.block_on(async {
        let running = match &resumed {
            Some(h) => {
                let peer = serde_json::from_value(h.peer.clone()).ok();
                let running = rmcp::service::serve_directly(server, transport, peer);
                // The tools are this build's now: the client lists them again.
                let _ = running.peer().notify_tool_list_changed().await;
                running
            }
            None => server
                .serve(transport)
                .await
                .map_err(|e| format!("starting the MCP session: {e}"))?,
        };
        running
            .waiting()
            .await
            .map_err(|e| format!("the MCP session: {e}"))?;
        Ok(())
    })
}

#[cfg(test)]
mod form_tests {
    use super::*;

    /// The prompts and resources fit the SDK's types, as the server sends
    /// them.
    #[test]
    fn the_prompts_and_resources_fit_the_sdk() {
        let l: ListPromptsResult = serde_json::from_value(prompts::list()).unwrap();
        assert_eq!(l.prompts.len(), prompts::SOURCES.len());
        let _: ListResourcesResult = serde_json::from_value(prompts::resources()).unwrap();
        for s in prompts::SOURCES {
            let p = prompts::get(s.name, &serde_json::Map::new()).unwrap();
            let _: GetPromptResult = serde_json::from_value(p).unwrap();
            let r = prompts::read(s.uri).unwrap();
            let _: ReadResourceResult = serde_json::from_value(r).unwrap();
        }
        let config = Config {
            gp: "gp".into(),
            repo: ".".into(),
            work: "work".into(),
            home: "home".into(),
            rom: None,
            assets: None,
            games: None,
            worker_games: None,
        };
        let caps = Server::new(config, "0").get_info();
        let caps = serde_json::to_value(caps).unwrap();
        assert!(caps["capabilities"]["prompts"].is_object(), "{caps}");
        assert!(caps["capabilities"]["resources"].is_object(), "{caps}");
    }

    /// Issue 54: a loop worker's server lists only the tools the worker
    /// may call, each one a tool the server has; any other agent's lists
    /// them all.
    #[test]
    fn a_workers_server_lists_only_the_tools_it_may_call() {
        let names = |worker: bool| -> Vec<String> {
            tools_for(worker)
                .iter()
                .map(|t| {
                    serde_json::to_value(t).unwrap()["name"]
                        .as_str()
                        .unwrap()
                        .to_owned()
                })
                .collect()
        };
        let mut got = names(true);
        got.sort();
        let mut want: Vec<&str> = WORKER_TOOLS.to_vec();
        want.sort_unstable();
        assert_eq!(got, want);
        let all = names(false);
        assert_eq!(all.len(), tools::list().len());
        assert!(all.len() > WORKER_TOOLS.len());
        for t in WORKER_TOOLS {
            assert!(all.iter().any(|n| n == t), "{t} is no tool of the server's");
        }
        // The words a worker gets name no tool it can't call.
        for t in tools::list() {
            if !WORKER_TOOLS.contains(&t.name) {
                assert!(
                    !WORKER_INSTRUCTIONS
                        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                        .any(|w| w == t.name),
                    "the worker's instructions name {}",
                    t.name
                );
            }
        }
        assert!(WORKER_INSTRUCTIONS.len() < INSTRUCTIONS.len() / 10);
    }

    /// #174: every agent-facing place says how a change lands in the same
    /// words, the sentence of AGENTS.md: the instructions, port.md,
    /// porter.md and every skill. (The plugin's hook and `next` are held in
    /// gp-cli.)
    #[test]
    fn every_agent_facing_place_says_how_a_change_lands_the_same_way() {
        assert!(INSTRUCTIONS.contains(HOW_A_CHANGE_LANDS));
        for s in prompts::SOURCES {
            assert!(
                s.text.contains(HOW_A_CHANGE_LANDS),
                "{} doesn't quote crate::server::HOW_A_CHANGE_LANDS word for word",
                s.path
            );
        }
        let agents = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../AGENTS.md"),
        )
        .unwrap();
        assert!(
            agents.contains("A commit lands a change"),
            "AGENTS.md is the rule the sentence names"
        );
    }

    /// #174: no agent-facing text promises a card, a refusal or a landing
    /// the code doesn't make. Only a paid call and a publish ask first
    /// (policy::Ask::guarded), so the words of the guards that went (a
    /// landing through a gate, a decision, a download, a theme's scripts,
    /// the net over the games checkout) are in none of them, and
    /// confirmed_by_person is named only beside the guard it belongs to.
    #[test]
    fn no_agent_facing_text_promises_a_guard_the_policy_has_not() {
        let mut texts: Vec<(String, String)> = vec![
            ("the instructions".into(), INSTRUCTIONS.into()),
            (
                "the worker's instructions".into(),
                WORKER_INSTRUCTIONS.into(),
            ),
            (
                "gp_commands' rules".into(),
                crate::policy::summary().to_string(),
            ),
        ];
        for t in tools::list() {
            texts.push((format!("the tool {}", t.name), t.description.into()));
        }
        for s in prompts::SOURCES {
            texts.push((s.path.into(), s.text.into()));
        }
        for r in crate::policy::TABLE {
            texts.push((format!("gp {}'s rule", r.path), r.rule.words()));
        }
        for a in [
            crate::policy::Ask::Publish,
            crate::policy::Ask::Spend,
            crate::policy::Ask::Replace,
        ] {
            texts.push((format!("the ask {}", a.name()), a.before().into()));
        }
        let gone = [
            "lands through",
            "landed with gp model gate",
            "land it with gp model gate",
            "through a gate",
            "through the gate",
            "through the tool gate",
            "LAND IT",
            "records a decision",
            "downloads a lot",
            "runs scripts",
            "with no card and no yes",
            "put back and held",
            "nothing waits on a gate",
        ];
        let mut bad = Vec::new();
        for (name, text) in &texts {
            for g in gone {
                if text.contains(g) {
                    bad.push(format!("{name} says {g:?}"));
                }
            }
            if text.contains("confirmed_by_person")
                && !text.contains("paid call")
                && name != "the tool sound_edit"
            {
                bad.push(format!(
                    "{name} names confirmed_by_person away from the paid call and publish it is for"
                ));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// A client shows forms when it says so, in form mode or no mode, on a
    /// protocol that lets the server ask; its answer reads as the person's.
    #[test]
    fn a_client_that_says_it_shows_forms_gets_them() {
        let shows = |e: Value, v: &str| {
            let start = json!({"protocolVersion": v, "capabilities": {"elicitation": e}});
            shows_forms(&start)
        };
        let old = "2025-11-25";
        assert!(shows(json!({}), old));
        assert!(shows(json!({"form": {}}), old));
        assert!(!shows(json!({"url": {}}), old));
        assert!(!shows(Value::Null, old));
        assert!(!shows(json!({}), "2026-07-28"));
        let sent = json!({"action": "accept", "content": {"yes": true}});
        let yes = elicit::Answer::Sent(json!({"yes": true}));
        assert_eq!(answer_of(&sent), yes);
        let no = json!({"action": "decline"});
        assert_eq!(answer_of(&no), elicit::Answer::Declined);
        let closed = json!({"action": "cancel"});
        assert_eq!(answer_of(&closed), elicit::Answer::Closed);
        assert!(matches!(answer_of(&json!({})), elicit::Answer::NoForm(_)));
    }
}
