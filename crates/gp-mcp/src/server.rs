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

/// How every agent starts, in one sentence of numbered steps (GitHub
/// issue 183): the instructions, AGENTS.md, port.md and porter.md quote it
/// word for word, and a test holds each to it. Its first step is orient
/// since issue 381: an agent told only to call next and read the guide
/// planned a day's work without seeing what gp does.
#[macro_export]
macro_rules! agents_start {
    () => {
        "Start every session, before you plan or write anything: 1. call orient (in a shell, gp orient) with the game at hand: it says what gp can do and how to work on this kind of game, and plays it; 2. call next for where the work stands and its next step; 3. run gp loop health through gp_run and fix each PROBLEM it names; 4. read the guide orient names, or the skill for the work, before you start it."
    };
}

/// [`agents_start`] as a constant.
pub const START: &str = agents_start!();

/// The most words [`INSTRUCTIONS`] may have (GitHub issue 183): what gp
/// is, the start, the tools by name and the rules. The rest is in the
/// tools' descriptions, the prompts and the skills. 330 since issue 253
/// added [`PICTURE_ASK`]; 346 since issue 332 added the rule for tuning by
/// playing (change the copy only, commit on the person's keep); 520 since
/// issue 381 put orient first and the ways of working in.
pub const INSTRUCTIONS_WORDS: usize = 520;

/// Where an ask about a picture goes (GitHub issue 253): the person asks
/// in chat mid-session for a pose or sprite changed, and it goes on the
/// pending page before any other work. The instructions and the first
/// line `next` prints say it word for word, read again after a context
/// summary.
#[macro_export]
macro_rules! picture_ask {
    () => {
        "An ask about a picture that arrives in chat goes to the pending page first: name the cells, put a round on the pending page, and say the cost."
    };
}

/// [`picture_ask`] as a constant.
pub const PICTURE_ASK: &str = picture_ask!();

/// The rule at the head of the instructions (GitHub issue 344): agents said
/// gp couldn't do what it does, and filed issues for what it had, without
/// a search. A test holds its place, before the tools by occasion.
#[macro_export]
macro_rules! ask_gp_first {
    () => {
        "Before you say gp can't do a thing, and before you build or file one, call search: it answers with the tool and the passage."
    };
}

/// [`ask_gp_first`] as a constant.
pub const ASK_GP_FIRST: &str = ask_gp_first!();

/// What the server tells a client when it connects: the rule to ask gp
/// first, what gp is, the start, then every tool by the occasion to reach
/// for it.
pub const INSTRUCTIONS: &str = concat!(
    ask_gp_first!(),
    " Game Printer (gp) makes 2D games: originals with no ROM, template copies and ports of a ROM the person owns, read the way an emulator does. model.toml is a game's rules and numbers, a port's checked against clips of that ROM. No ROM bytes, art lifted from the ROM or built game go in any repo or release; a port plays only for someone who has the ROM, not recreating someone else's game. ",
    agents_start!(),
    " ",
    picture_ask!(),
    " What gp does, each job with its tools. Learn gp and see the game played: orient. Play a game on scripted input and read its state: run_preview. Compare two builds on one input: game_compare. Commands: gp_commands, gp_run. New original: gp_run game new with empty; registry_search, template_fork. Read a game: surface_describe. Tune a number: model_edit, contract_edit, run_preview, validate, model_refine, model_questions. See a frame: screen_show, moments, view_now. Pictures: actor_make, assets_generate, assets_place, assets_edit, assets_history, assets_export, picture_edit. Review them: actor_sheet, picture_show, pose_show, candidate_show, candidate_propose, candidate_review, picture_approve, pose_approve. Sound: sound_describe, sound_banks, sound_edit, sound_preview. Read a ROM's code: watch_start, watch_events, watch_watch, watch_hook, watch_detail, watch_explore, watch_point, scene_find, scene_check. Share: build_publish, host_your_own. How to work, by the kind of game. A game made here (no ROM) is judged by playing it: the person plays on its PLAY tab, you change the copy only, and commit on their keep: gp_run game keep (docs/originals.md, Tuning it by playing); the runner works its rows as any game's. A remake of a game that already plays: play the earlier build before you plan, offer the small repair before a rewrite, and compare the two on the same input. A port: the port prompt and next. Only a paid call and a publish ask first: wait with next (wait_s), then repeat with ask_id. Ask the person only what they judge by watching, with its clip. ",
    how_a_change_lands!(),
    " Prompts: port, porter; skills element-extraction, level-design, theme-generation, character-poses (gp://skills/NAME)."
);

/// The file in a folder that gives any session opened there gp's server
/// (GitHub issue 389): Claude Code and other agents read it from the
/// project's folder, whatever account is signed in, with no plugin.
pub const PROJECT_FILE: &str = ".mcp.json";

/// How a project's file finds gp: agent apps don't read the shell's PATH,
/// so it looks where gp is installed, in the order of plugin/bin/gp.
pub const FIND_GP: &str = "for g in \"$GP_PLUGIN_GP\" \"$(command -v gp 2>/dev/null)\" \"$HOME/.gameprinter/bin/gp\" \"$HOME/.local/bin/gp\" /opt/homebrew/bin/gp /usr/local/bin/gp; do if [ -n \"$g\" ] && [ -x \"$g\" ]; then exec \"$g\" mcp; fi; done; echo \"no gp found: install it (https://github.com/lex00/gameprinter, the install page)\" >&2; exit 2";

/// The server gp as a project's file names it.
pub fn project_server() -> Value {
    json!({ "command": "sh", "args": ["-c", FIND_GP] })
}

/// A new project file's text.
pub fn project_file_text() -> String {
    let v = json!({ "mcpServers": { "gp": project_server() } });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&v).expect("JSON serializes")
    )
}

/// Gives the folder `dir` gp's server: writes its [`PROJECT_FILE`], or
/// adds gp to the one it has, keeping its other servers. False when the
/// file names a server gp already, which is left as it is.
pub fn write_project(dir: &std::path::Path) -> Result<bool, String> {
    let p = dir.join(PROJECT_FILE);
    let mut v = match std::fs::read_to_string(&p) {
        Ok(t) => serde_json::from_str::<Value>(&t)
            .map_err(|e| format!("{} isn't JSON ({e}); gp is not added to it", p.display()))?,
        Err(_) => json!({}),
    };
    if v["mcpServers"]["gp"].is_object() {
        return Ok(false);
    }
    if !v.is_object() {
        return Err(format!(
            "{} isn't a JSON object; gp is not added to it",
            p.display()
        ));
    }
    if !v["mcpServers"].is_object() {
        v["mcpServers"] = json!({});
    }
    v["mcpServers"]["gp"] = project_server();
    let text = format!(
        "{}\n",
        serde_json::to_string_pretty(&v).expect("JSON serializes")
    );
    std::fs::write(&p, text).map_err(|e| format!("writing {}: {e}", p.display()))?;
    Ok(true)
}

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
    tool_result_after(reply, None)
}

/// [`tool_result`] of a reply that carries what gp can do under its first
/// key, ahead of the tool's own answer (crate::orient).
pub fn tool_result_after(reply: &Reply, ahead: Option<&str>) -> CallToolResult {
    let text = serde_json::to_string_pretty(&reply.json).expect("JSON serializes");
    // The first text stays the reply's JSON, which clients parse; `ahead`
    // is in it already, under its first key (crate::orient::KEY).
    let _ = ahead;
    let content = vec![json!({ "type": "text", "text": text })];
    let mut content = content;
    // Each picture after a line that names it (GitHub issue 182), before
    // the next step, which stays the last item (docs/mcp.md).
    for i in &reply.images {
        use base64::Engine as _;
        content.push(json!({ "type": "text", "text": i.label }));
        content.push(json!({
            "type": "image",
            "data": base64::engine::general_purpose::STANDARD.encode(&i.png),
            "mimeType": "image/png",
        }));
    }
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
    /// What this session has been shown of what gp can do
    /// (crate::orient): all of it ahead of its first call's answer, the
    /// short form again later.
    shown: Arc<std::sync::Mutex<crate::orient::Shown>>,
}

impl Server {
    /// The server; this process is a gp mcp server from now on, whose
    /// writes the build guard never refuses (crate::build_guard).
    pub fn new(config: Config, version: &str) -> Self {
        crate::build_guard::long_lived();
        Self {
            config: Arc::new(config),
            version: version.into(),
            recorded_ms: Arc::default(),
            shown: Arc::default(),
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
        // What gp can do comes ahead of the session's first answer, and a
        // short form again later (crate::orient); a loop worker has its
        // brief.
        let carry = if serves_worker() {
            crate::orient::Carry::Nothing
        } else {
            self.shown
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .carry(&name, crate::asks::now_ms())
        };
        // Every reply ends with the next step (crate::next_step).
        let mut handle = tokio::task::spawn_blocking(move || {
            elicit::with(asker, || {
                let mut r = tools::call(&config, &tool, args.clone())?;
                crate::next_step::attach(&config, &tool, &args, &mut r);
                let ahead = crate::orient::put_ahead(&config, carry, &mut r);
                Some((r, ahead))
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
            Some((r, ahead)) => Ok(tool_result_after(&r, ahead.as_deref()).into()),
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
        // A gp mcp server is never refused by the build guard (issue 276).
        assert!(crate::build_guard::is_long_lived());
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
        let words = |t: &str| t.split_whitespace().count();
        assert!(words(WORKER_INSTRUCTIONS) * 3 < words(INSTRUCTIONS));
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

    /// GitHub issue 183: the instructions stay under
    /// [`INSTRUCTIONS_WORDS`] words and start with a numbered start.
    #[test]
    fn the_instructions_are_short_and_give_a_numbered_start() {
        let n = INSTRUCTIONS.split_whitespace().count();
        assert!(
            n < INSTRUCTIONS_WORDS,
            "the instructions are {n} words, at most {} under the limit: say the rest in a tool's description, a prompt or a skill",
            INSTRUCTIONS_WORDS - 1
        );
        for step in [
            "before you plan or write anything",
            "1. call orient",
            "2. call next",
            "3. run gp loop health",
            "4. read the guide",
        ] {
            assert!(START.contains(step), "the start lacks {step:?}");
        }
        assert!(INSTRUCTIONS.contains(START));
    }

    /// GitHub issue 344: the rule to ask gp first is the first thing the
    /// instructions say, and originals and tuning are named among the
    /// occasions, each with the tool to reach for.
    #[test]
    fn the_instructions_begin_with_asking_gp_and_name_originals_and_tuning() {
        assert!(INSTRUCTIONS.starts_with(ASK_GP_FIRST), "{INSTRUCTIONS}");
        for w in ["can't do", "build or file", "call search"] {
            assert!(ASK_GP_FIRST.contains(w), "{ASK_GP_FIRST}");
        }
        for (occasion, tool) in [
            ("Learn gp and see the game played: ", "orient"),
            (
                "Play a game on scripted input and read its state: ",
                "run_preview",
            ),
            ("New original: ", "gp_run"),
            ("Tune a number: ", "model_edit"),
            ("See a frame: ", "screen_show"),
            ("Pictures: ", "actor_make"),
            ("Read a ROM's code: ", "watch_start"),
        ] {
            assert!(
                INSTRUCTIONS.contains(&format!("{occasion}{tool}")),
                "{occasion}{tool}"
            );
        }
        // What next says of the ways in names them too.
        let ways = crate::next::ways_in().to_string();
        for w in ["original", "Tune", "search", "game new"] {
            assert!(ways.contains(w), "{ways}");
        }
    }

    /// GitHub issue 253: the instructions say where an ask about a
    /// picture goes, word for word (gp-cli's next holds its first line
    /// to the same words).
    #[test]
    fn the_instructions_send_a_picture_ask_to_the_pending_page() {
        assert!(INSTRUCTIONS.contains(PICTURE_ASK));
        for w in [
            "pending page first",
            "name the cells",
            "a round",
            "the cost",
        ] {
            assert!(PICTURE_ASK.contains(w), "{PICTURE_ASK}");
        }
    }

    /// GitHub issue 276: the instructions name the scene tools, which the
    /// port ladder's Mechanics stage sends a scripted scene to
    /// (crate::ladders::SCENES).
    #[test]
    fn the_instructions_name_the_scene_tools() {
        for tool in ["scene_find", "scene_check"] {
            assert!(INSTRUCTIONS.contains(tool), "the instructions lack {tool}");
            assert!(crate::ladders::SCENES.contains(tool));
        }
    }

    /// GitHub issue 183: every agent entry gives the same first three
    /// steps, word for word: the instructions, port.md, porter.md and
    /// AGENTS.md (which CLAUDE.md includes).
    #[test]
    fn every_agent_entry_gives_the_same_start() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut texts = vec![("the instructions".to_owned(), INSTRUCTIONS.to_owned())];
        for name in ["port", "porter"] {
            let s = prompts::find(name).unwrap();
            texts.push((s.path.to_owned(), s.text.to_owned()));
        }
        texts.push((
            "AGENTS.md".to_owned(),
            std::fs::read_to_string(repo.join("AGENTS.md")).unwrap(),
        ));
        for (name, text) in &texts {
            assert!(
                text.contains(START),
                "{name} doesn't quote crate::server::START word for word"
            );
        }
    }

    /// The gp commands a text names that gp_run refuses (a rule
    /// `Rule::Refuse`): each `gp` followed by the words of a command of
    /// the policy's table, the longest that is one.
    fn refused_calls(text: &str) -> Vec<String> {
        let words: Vec<&str> = text
            .split_whitespace()
            .map(|w| w.trim_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '-')))
            .collect();
        let mut out = Vec::new();
        for (i, w) in words.iter().enumerate() {
            if *w != "gp" {
                continue;
            }
            for n in (1..=3).rev() {
                let Some(path) = words.get(i + 1..i + 1 + n) else {
                    continue;
                };
                let path = path.join(" ");
                if let Some(r) = crate::policy::row(&path) {
                    if matches!(r.rule, crate::policy::Rule::Refuse(_)) {
                        out.push(format!("gp {path}"));
                    }
                    break;
                }
            }
        }
        out
    }

    /// GitHub issue 183: no instruction names a call gp_run refuses (the
    /// instructions sent agents to `gp mechanic wait` through gp_run, which
    /// the policy refuses): the instructions, the worker's, port.md and
    /// porter.md.
    #[test]
    fn no_instruction_names_a_call_the_policy_refuses() {
        assert_eq!(
            refused_calls("then gp mechanic wait GAME, and `gp mechanic show` it"),
            ["gp mechanic wait"]
        );
        let mut texts = vec![
            ("the instructions", INSTRUCTIONS),
            ("the worker's instructions", WORKER_INSTRUCTIONS),
        ];
        for name in ["port", "porter"] {
            let s = prompts::find(name).unwrap();
            texts.push((s.path, s.text));
        }
        let mut bad = Vec::new();
        for (name, text) in texts {
            for c in refused_calls(text) {
                bad.push(format!("{name} names {c}, which gp_run refuses"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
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
            crate::policy::Ask::Approve,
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

    /// GitHub issue 389: a folder is given gp's server by its project
    /// file, which keeps the servers it had and is written once.
    #[test]
    fn a_folder_is_given_gps_server_once_and_keeps_its_others() {
        let t = std::env::temp_dir().join(format!("gp-project-{}", std::process::id()));
        std::fs::create_dir_all(&t).unwrap();
        assert!(write_project(&t).unwrap());
        let read = || -> Value {
            serde_json::from_str(&std::fs::read_to_string(t.join(PROJECT_FILE)).unwrap()).unwrap()
        };
        assert_eq!(read()["mcpServers"]["gp"]["command"], "sh");
        assert!(
            read()["mcpServers"]["gp"]["args"][1]
                .as_str()
                .unwrap()
                .contains("exec \"$g\" mcp")
        );
        assert_eq!(
            std::fs::read_to_string(t.join(PROJECT_FILE)).unwrap(),
            project_file_text()
        );
        assert!(!write_project(&t).unwrap());
        std::fs::write(
            t.join(PROJECT_FILE),
            r#"{"mcpServers": {"other": {"command": "x"}}}"#,
        )
        .unwrap();
        assert!(write_project(&t).unwrap());
        assert_eq!(read()["mcpServers"]["other"]["command"], "x");
        assert!(read()["mcpServers"]["gp"].is_object());
        std::fs::write(t.join(PROJECT_FILE), "not json").unwrap();
        assert!(write_project(&t).is_err());
        std::fs::remove_dir_all(&t).unwrap();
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
