//! What `gp_run` may run, as one table: every gp command by its path, the
//! road it belongs to and the rule that governs running it from a tool.
//! gp-cli's tests walk the whole command tree and fail when a command has
//! no row here or a row names no command, so a new command can't reach an
//! agent unclassified. Each row was set by reading what the command writes
//! (the audit's slice files have one entry per command), not by its name.
//!
//! The rules (decision 12 of #170, the owner on 2026-12-05):
//! - read: writes nothing outside the home's work and cache areas.
//! - write: writes the person's games, working copies or home, and runs at
//!   once. A decision recorded as the person's (an approval, a pick kept)
//!   is a verdict whose judge is the person, written as a plain write.
//! - ask: a paid call ([`Ask::Spend`]) or a publish ([`Ask::Publish`]), and
//!   nothing else. It runs only with the person's yes, asked first with the
//!   cost or the public address in the question, unless one of its dry-run
//!   flags is given: their YES on the page's card (crate::asks) while gp
//!   serve runs for the home, else the call's `confirmed_by_person`.
//!   Starting paid agents (`capture background --agents N` above 0) is a
//!   paid call.
//! - refuse: serves until stopped, waits with no bound, opens another
//!   program for the person, or runs any program it is given.
//!
//! A command missing from the table (only possible with a gp other than
//! the one the tests ran on) gets a rule from its words: anything that
//! sounds like publishing or a paid call asks first, and anything that
//! sounds like a server is refused.

use serde_json::{Value, json};

/// Where a command sits, from PRODUCT-REVIEW.md section 3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Road {
    /// On a person's road: porting, a theme, a new game.
    Journey,
    /// A stage of the port the tools run without a person.
    Stage,
    /// Developer and maintenance tools: kept, not for a person's road.
    Developer,
    /// Off the target: kept for now, likely to go.
    OffTarget,
}

impl Road {
    pub fn name(self) -> &'static str {
        match self {
            Road::Journey => "journey",
            Road::Stage => "port stage",
            Road::Developer => "developer",
            Road::OffTarget => "off target",
        }
    }

    /// The words an agent sees beside a command it shouldn't steer a
    /// person to.
    pub fn mark(self) -> Option<&'static str> {
        match self {
            Road::Developer => Some("developer tool: not for a person's journey"),
            Road::OffTarget => Some("off the target: kept for now, not for a person's journey"),
            _ => None,
        }
    }
}

/// Why a command needs the person's yes. Only [`Ask::Publish`] and
/// [`Ask::Spend`] are rules of the table ([`Ask::guarded`]); [`Ask::Replace`]
/// names the cards gp's own flows raise for a change to the person's games
/// (a theme's hand steps), and [`Ask::Approve`] the card that lands what
/// the person approved in the pose editor; neither is a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Makes something public: publishes, uploads or pushes.
    Publish,
    /// A paid call: spends money on a paid service, or starts paid agents.
    Spend,
    /// Changes or removes data already in the person's games.
    Replace,
    /// Lands what the person approved on the page (a pose editor's
    /// approval card), which the loop answers as it makes it.
    Approve,
}

impl Ask {
    pub fn name(self) -> &'static str {
        match self {
            Ask::Publish => "publishes",
            Ask::Spend => "spends",
            Ask::Replace => "replaces",
            Ask::Approve => "approves",
        }
    }

    /// Whether the table's rules ask the person first for this kind: a paid
    /// call and a publish, and nothing else (decision 12 of #170).
    pub fn guarded(self) -> bool {
        matches!(self, Ask::Publish | Ask::Spend)
    }

    /// What the agent says to the person before asking again.
    pub fn before(self) -> &'static str {
        match self {
            Ask::Publish => {
                "it makes something public. Tell the person exactly what it publishes and the public address it goes to (public_address in this reply, when the call names one), and ask them"
            }
            Ask::Spend => {
                "it is a paid call. Give the person the cost first (cost in this reply; the call with its dry-run flag prints one where it has one) and ask them"
            }
            Ask::Replace => {
                "it changes or removes data already in the person's games. Tell the person exactly what it changes (the plan in this reply lists it) and ask them"
            }
            Ask::Approve => {
                "it lands what the person approved on the page. Tell them what it lands"
            }
        }
    }
}

/// What a rule falls back to when its condition isn't met.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    Read,
    Write,
}

/// The rule for one command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    /// Writes nothing outside the home's work and cache areas.
    Read,
    /// Writes the person's games, working copies or home.
    Write,
    /// Needs the person's yes, unless one of the flags (a dry run) is given.
    Ask(Ask, &'static [&'static str]),
    /// Needs the person's yes when one of the arguments is given; else
    /// the base.
    AskWith(Ask, &'static [&'static str], Base),
    /// Refused; the text says what to use instead.
    Refuse(&'static str),
    /// Refused when the argument is given; else the base.
    RefuseWith(&'static str, &'static str, Base),
    /// Refused unless one of the flags is given; else the base.
    RefuseUnless(&'static [&'static str], &'static str, Base),
}

impl Rule {
    /// The rule's short name, as `gp_commands` lists it.
    pub fn name(self) -> &'static str {
        match self {
            Rule::Read => "read",
            Rule::Write => "write",
            Rule::Ask(..) => "ask",
            Rule::AskWith(_, _, Base::Read) => "read; ask with an argument",
            Rule::AskWith(_, _, Base::Write) => "write; ask with an argument",
            Rule::Refuse(_) => "refused",
            Rule::RefuseWith(_, _, Base::Read) => "read; refused with an argument",
            Rule::RefuseWith(_, _, Base::Write) => "write; refused with an argument",
            Rule::RefuseUnless(_, _, Base::Read) => "read; refused without an argument",
            Rule::RefuseUnless(_, _, Base::Write) => "write; refused without an argument",
        }
    }

    /// Its row in docs/mcp.md's table of rules ("Every command"): `ask` and
    /// `refused` take the rules that ask or refuse only with an argument.
    pub fn kind(self) -> &'static str {
        match self {
            Rule::Read => "read",
            Rule::Write => "write",
            Rule::Ask(..) | Rule::AskWith(..) => "ask",
            Rule::Refuse(_) | Rule::RefuseWith(..) | Rule::RefuseUnless(..) => "refused",
        }
    }

    /// The rule in a sentence, for one command's page.
    pub fn words(self) -> String {
        match self {
            Rule::Read => "Reads: writes nothing outside the home's work and cache areas. Runs at once.".into(),
            Rule::Write => "Writes the person's games, copies or home. Runs at once; the reply says what it wrote when the command reports it.".into(),
            Rule::Ask(a, []) if a.guarded() => format!(
                "Asks the person first: it {}. Runs only on their yes to this exact call.",
                a.name()
            ),
            Rule::Ask(a, free) if a.guarded() => format!(
                "Asks the person first: it {}. Runs only on their yes to this exact call, except as a dry run ({}), which runs at once.",
                a.name(),
                flags(free)
            ),
            Rule::AskWith(a, args, _) if a.guarded() => format!(
                "Runs at once, but with {} {} it {} and asks the person first.",
                args.iter()
                    .map(|x| format!("`{x}`"))
                    .collect::<Vec<_>>()
                    .join(" or "),
                if args.iter().all(|x| COUNTS.contains(x)) {
                    "above 0"
                } else {
                    "given"
                },
                a.name()
            ),
            Rule::Ask(..) | Rule::AskWith(..) => {
                "Writes the person's games, copies or home. Runs at once.".into()
            }
            Rule::Refuse(instead) => format!("Refused from a tool: {instead}"),
            Rule::RefuseWith(arg, instead, _) => {
                format!("Runs at once, but refused with `{arg}`: {instead}")
            }
            Rule::RefuseUnless(free, instead, _) => {
                format!("Runs at once with {}; refused without: {instead}", flags(free))
            }
        }
    }
}

fn flags(free: &[&str]) -> String {
    free.iter()
        .map(|f| format!("--{f}"))
        .collect::<Vec<_>>()
        .join(" or ")
}

/// When a command may start Laya, the decision server, on port 7720,
/// which a tool may not do: it then runs only while Laya already answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Laya {
    No,
    Always,
    /// Only with this flag.
    With(&'static str),
    /// Unless this flag is given.
    Unless(&'static str),
}

/// One row of the table.
#[derive(Debug, Clone, Copy)]
pub struct Row {
    pub path: &'static str,
    pub road: Road,
    pub rule: Rule,
    pub laya: Laya,
}

const fn r(path: &'static str, road: Road, rule: Rule) -> Row {
    Row {
        path,
        road,
        rule,
        laya: Laya::No,
    }
}

const fn laya(path: &'static str, road: Road, rule: Rule, laya: Laya) -> Row {
    Row {
        path,
        road,
        rule,
        laya,
    }
}

use Road::{Developer as D, Journey as J, OffTarget as O, Stage as S};
use Rule::{Read, Write};

const PUBLISH: Rule = Rule::Ask(Ask::Publish, &[]);
const DRY_RUN: &[&str] = &["dry-run"];
/// The flag that lets gp theme element check and build run the scripts a
/// theme's element records name.
const RUN_SCRIPTS: &[&str] = &["run-scripts"];
/// The writes a call makes a read with a flag (read-only-flags-are-decided-
/// as-reads): given one of its flags, the command writes nothing, as the
/// flag's help says (gp-cli's tests hold each help to it). Such a call is
/// decided as a read, by gp_run and in an agent's or a worker's shell
/// alike; without the flag the command's row holds. Each command here has
/// the plain `write` rule.
pub const READS_WITH: &[(&str, &[&str])] = &[
    ("assets hash", &["check"]),
    ("level edit", DRY_RUN),
    ("loop clean", DRY_RUN),
    ("loop set-aside", DRY_RUN),
    ("mechanic triage", DRY_RUN),
    ("model fmt", &["check"]),
    ("move add", DRY_RUN),
    // gp progress SUBJECT (a game, or GAME/THEME for a theme's ladder)
    // takes none of the command's writing flags: clap refuses it with
    // --measure, --write-ignore and --propose-mapping.
    ("progress", &["subject"]),
    ("self docs", &["check"]),
    ("self schemas", &["check"]),
    ("self shell", &["check"]),
    ("theme fit", DRY_RUN),
    ("theme look cut", DRY_RUN),
    ("theme look item", DRY_RUN),
    ("theme pose approve", DRY_RUN),
    ("theme pose unapprove", DRY_RUN),
    ("theme refit", DRY_RUN),
];

/// The writes that write only with a flag: without any of its flags the
/// command writes nothing, as its help says, and the call is decided as a
/// read, by gp_run and in an agent's or a worker's shell alike. With one,
/// the command's row holds. Each command here has the plain `write` rule.
pub const WRITES_WITH: &[(&str, &[&str])] = &[
    // Without --write it draws each picture in a folder of the system's
    // own for the length of the call and compares hashes.
    ("theme pose refs", &["write"]),
    // Without --write it reads both run folders and lists what it would
    // copy.
    ("theme pose move", &["write"]),
    // Without --write it reads the ledger and the candidates' lines and
    // lists the lines it would write.
    ("theme pose backfill", &["write"]),
    // Without --write it reads the run's sheets and the board's banks and
    // lists the cells it would rename and add.
    ("theme pose banks", &["write"]),
    ("theme pose codes", &["write"]),
    // Without --write it reads the run's sheets and the theme's cut rules
    // and says the cell it would add.
    ("theme pose part", &["write"]),
    // Without --run-scripts it starts no process and writes nothing.
    ("theme element check", RUN_SCRIPTS),
    // Without --write each lists what it would write (a verdict the person
    // gave, or a record's new hashes) and writes nothing.
    ("theme element keep", &["write"]),
    ("theme element repoint", &["write"]),
    ("theme pose keep", &["write"]),
    // Without --write each says what it would keep and writes nothing.
    ("theme picture edited", &["write"]),
    ("theme picture mark", &["write"]),
    ("theme picture nudge", &["write"]),
    ("theme picture snap", &["write"]),
    ("theme picture upload", &["write"]),
    // Without --yes it lists the move's files and removes nothing.
    ("move drop", &["yes"]),
    // Without --write it names the copies that disagree and writes nothing.
    ("package check-sources", &["write"]),
];

/// Whether a call of `path` writes nothing by its flags: it gives a flag
/// that makes it write nothing ([`READS_WITH`]), or none of the flags it
/// writes with ([`WRITES_WITH`]).
pub fn reads_with(path: &str, given: &dyn Fn(&str) -> bool) -> bool {
    // gp progress GAME/THEME --keep adds a line to the theme's source
    // folder: the one write a subject makes.
    if path == "progress" && given("keep") {
        return false;
    }
    READS_WITH
        .iter()
        .any(|(p, flags)| *p == path && flags.iter().any(|f| given(f)))
        || WRITES_WITH
            .iter()
            .any(|(p, flags)| *p == path && !flags.iter().any(|f| given(f)))
}

/// Whether a call of `row`'s command writes nothing: its rule is `read`, or
/// it is a write given a flag of [`READS_WITH`].
pub fn reads(row: &Row, given: &dyn Fn(&str) -> bool) -> bool {
    match row.rule {
        Rule::Read => true,
        Rule::Write => reads_with(row.path, given),
        _ => false,
    }
}
/// Arguments that count something: given as 0 they are not given.
const COUNTS: &[&str] = &["agents"];

/// Only the person decides a sound change the agent proposes for their copy.
const PERSON_DECIDES_SOUND: &str = "only the person decides a proposed sound change, with ACCEPT, REJECT or PUT THE OLD ONE BACK on their page. Propose with sound_edit (or theme sound propose), wait with next (wait_s) until waits_for_yes shows it answered, and read their answer with theme sound list.";
/// Only the person decides a sprite edit the agent proposes for their copy.
const PERSON_DECIDES_SPRITE: &str = crate::sprite_proposal::PERSON_DECIDES;
/// Only the person changes the loop's rules (docs/loop.md).
const PERSON_SETS_LOOP: &str = "only the person changes the loop's settings (gp loop set), marks a step wrong (gp loop wrong, or WRONG on their page) or resumes a halted loop (gp loop resume), in their own terminal. Work as the open steps say: next and gp loop steps list them.";
/// gp loop replay starts paid workers.
const REPLAY: &str = "it starts paid workers to score them (docs/worker-evals.md), so only the person runs it, in their own terminal: gp loop replay ROW --label NAME, and gp loop replay --report for the scores.";
/// gp worker confined runs a program, which gp_run never does.
const CONFINED: &str = "it runs a program it is given (python3 or cp). Run it from your shell, in your worktree: gp worker confined -- python3 SCRIPT ARGS.";
const SERVE: &str = "it serves a page until stopped, and a home has one gp serve: the one running records its port and games checkout in $GP_HOME/work/serve/serve.json (next and the session-start hook name its address), so never start a second. When none runs, the person starts `gp serve` themselves; for a local preview use build_publish.";

/// Every gp command, with its road and rule. Sorted by path.
pub const TABLE: &[Row] = &[
    // Making and playing games.
    r("assets find", J, Write),
    r("assets hash", S, Write),
    r("assets lift", J, Write),
    r(
        "assets open",
        O,
        Rule::Refuse(
            "it opens a pixel editor on the person's screen and waits for its saves. Use assets_export and assets_edit (import) instead.",
        ),
    ),
    r("assets pack", J, Read),
    r(
        "assets proposal accept",
        J,
        Rule::Refuse(PERSON_DECIDES_SPRITE),
    ),
    r("assets proposal list", J, Read),
    r(
        "assets proposal reject",
        J,
        Rule::Refuse(PERSON_DECIDES_SPRITE),
    ),
    r(
        "assets proposal undo",
        J,
        Rule::Refuse(PERSON_DECIDES_SPRITE),
    ),
    r("assets stub", J, Write),
    r("corpus bump", J, Write),
    r("corpus diff", J, Read),
    // Changes a clip already in the corpus only with --replace, removes
    // one only with --remove (it holds the others and says so); adding
    // clips needs neither.
    r("corpus import", J, Write),
    r("corpus init", J, Write),
    r("corpus reduce", S, Write),
    r("corpus score", J, Write),
    r("corpus show", J, Read),
    r("corpus verify", J, Write),
    r("game attest", J, PUBLISH),
    r("game build", J, Write),
    r("game fetch", J, Write),
    r("game changed", J, Read),
    // Builds a module only as every tool that opens a game does.
    r("game compare", J, Read),
    r("game drop", J, Write),
    r("game hooks", J, Write),
    r("game keep", J, Write),
    r("game kit", J, Write),
    r("game new", J, Write),
    r("game score", J, Write),
    r("game share", J, Write),
    r("game test", J, Read),
    // The search index (crates/gp-cli/src/index_cmd.rs) is derived and
    // kept in the home's work area; --issues reads GitHub with gh and
    // writes nothing there.
    r("index rebuild", J, Read),
    r("index status", J, Read),
    r("model blind", S, Write),
    r("model check", J, Read),
    r("model derive", S, Write),
    r("model diff", J, Read),
    r("model fmt", J, Write),
    // Rewrite the model's files between one model.toml and its parts.
    r("model join", J, Write),
    r("model mechanics", S, Read),
    r("model mutants", D, Write),
    r("model propose", S, Write),
    r("model questions", J, Write),
    r("model refine", J, Write),
    r("model schema", D, Read),
    r("model split", J, Write),
    r("model static", S, Write),
    r("package changed", D, Read),
    // Writes only its own pass record under $GP_HOME/work, from a games
    // repo's just check-all, which runs outside the loop.
    r("package passed", D, Read),
    r("package scan", J, Read),
    // Rewrites a package folder's copies from their sources with --write
    // (WRITES_WITH); without it a read.
    r("package check-sources", J, Write),
    // A page of one's own (crates/gp-cli/src/page_cmd.rs): build writes
    // the folder it is given; deploy uploads it to the person's Cloudflare
    // account, public at once.
    r("page build", J, Write),
    r("page check", J, Read),
    r("page deploy", J, Rule::Ask(Ask::Publish, DRY_RUN)),
    r("registry check", J, Read),
    r("registry grant", J, Rule::Ask(Ask::Publish, DRY_RUN)),
    r("registry grants", J, Read),
    // Reads the checkout and asks git what origin holds; writes nothing.
    r("registry host", J, Read),
    r("registry init", J, Write),
    r("registry publish", J, Rule::Ask(Ask::Publish, DRY_RUN)),
    r("registry reindex", J, Rule::Ask(Ask::Publish, DRY_RUN)),
    // Opens an issue with the change on the package's repo: others see
    // it. --dry-run prints the issue and sends nothing.
    r("registry send", J, Rule::Ask(Ask::Publish, DRY_RUN)),
    r("registry serve", J, Rule::Refuse(SERVE)),
    // Pushes to the person's fork on GitHub and opens a pull request on
    // the registry's repo: others see it. --dry-run makes the commits in a
    // clone under the work area and sends nothing.
    r("registry submit", J, Rule::Ask(Ask::Publish, DRY_RUN)),
    r("registry yank", J, Rule::Ask(Ask::Publish, DRY_RUN)),
    r("roms add", J, Write),
    r("roms clean", J, Write),
    r("roms diff", J, Read),
    r("roms scan", J, Read),
    r("roms sets", J, Read),
    // Plays the game: its assets and its own code's module are built in
    // the home's work area when they are missing.
    r("orient", J, Write),
    // Reads the search index, rebuilding it in the home's work area when
    // stale.
    r("search", J, Read),
    r("serve", J, Rule::Refuse(SERVE)),
    r("template build", J, Write),
    r("template check", J, Read),
    r("template derive", J, Write),
    r("template extract", J, Write),
    r("template served", J, Read),
    // An actor's records in THEME-src/actors (#169): import and skin
    // write them, and skin its pictures, only with --write; check reads
    // the theme and writes nothing.
    r("theme actor check", J, Read),
    r("theme actor import", J, Write),
    r("theme actor skin", J, Write),
    // No call: copies an actor's records and pictures into another theme,
    // fitted there, with --write; --dry-run says what it would write.
    r("theme actor copy", J, Write),
    // One paid call for a new character's first still, through an item's
    // paid path, key and ledger: the rule theme element generate has.
    // --dry-run prints what it would write, the prompt and the credits.
    r("theme actor new", J, Rule::Ask(Ask::Spend, DRY_RUN)),
    // A character's set of moves (GitHub issue 379): status reads the
    // set, the theme and the library and prints each clip's state and
    // cost; add, drop and defaults write THEME-src/moves/ACTOR.toml; make
    // is one paid video-to-video call a missing or stale clip, asked
    // once for the lot, and --dry-run prints each call and the total.
    r("theme actor moves add", J, Write),
    r("theme actor moves defaults", J, Write),
    r("theme actor moves drop", J, Write),
    r("theme actor moves make", J, Rule::Ask(Ask::Spend, DRY_RUN)),
    // No call: cuts made clips again from their kept videos, and writes
    // the theme's pictures unless --dry-run.
    r("theme actor moves recut", J, Write),
    r("theme actor moves status", J, Read),
    r("theme actor moves joins", J, Read),
    // Writes a video of a clip beside its move, outside any repo: free.
    r("theme actor moves beside", J, Write),
    // Reads a routine and the actor's clips; with --out writes a video outside any repo: free.
    r("theme actor moves routine", J, Write),
    // One paid video-to-video call a clip the actor lacks for a routine,
    // asked once for the lot; --dry-run prints each and the total.
    r(
        "theme actor moves routine-make",
        J,
        Rule::Ask(Ask::Spend, DRY_RUN),
    ),
    // Writes the theme's art.txt and look.txt from its records only with
    // --write (and the records with --take --write); else says what
    // would change.
    r("theme build", J, Write),
    r("theme data", J, Write),
    r("theme view check", J, Read),
    // Reads what theme element check and theme pose recipe-check read
    // (the theme's art.txt, made-from.txt, pictures and element records,
    // and the poses' records in the run folder) and runs the records'
    // closed steps as check does. It has no --run-scripts, so it starts
    // no process, and writes nothing. A script record's proof
    // (elements/proved) is read and its files hashed, which runs nothing.
    r("theme catalogue", J, Read),
    r("theme check", J, Read),
    // With --write adds adopted records (new files only, never over one
    // that is there) to the theme's source folder in the games checkout,
    // GAME/themes/NAME-src/elements, a plain write like theme fit and theme
    // look cut; without it, a list only.
    r("theme element adopt", J, Write),
    // With --write writes one candidate's built outputs into the theme
    // (GAME/themes/NAME/theme) and the candidate's call into the record
    // (GAME/themes/NAME-src/elements), in the games checkout: the write
    // theme element build makes: a plain write. It makes no call and
    // runs no script. Without --write, a list only.
    r("theme element approve", J, Write),
    // With --write writes the theme's pictures a record's rebuild gives
    // (GAME/themes/NAME/theme) and the hashes into the record
    // (GAME/themes/NAME-src/elements), in the games checkout: the rule
    // theme element adopt has: a plain write. Without it, a list only.
    // It starts no process unless --run-scripts is given, which runs the
    // scripts the records' script steps name (files kept in the theme's
    // source folder, each named with its sha256 and checked against it).
    r("theme element build", J, Write),
    // Without --rebuild --write it reads an element's candidates and
    // whether each picture is kept, a list only. With them it replaces
    // the built outputs beside each candidate and the outputs, not_built
    // and fit of its line (GAME/themes/NAME-src/elements, in the games
    // checkout), from the kept pictures by the record's steps: the rule
    // theme element approve has: a plain write. It makes no call,
    // runs no script and writes neither the record nor the theme.
    // With --in-place FILE it writes one picture to FILE, an output drawn
    // in place, and nothing else: a plain write.
    r("theme element candidates", J, Write),
    // Reads the theme's art.txt, made-from.txt, pictures and element
    // records, and runs each record's closed steps again to hold its
    // result against the file; writes nothing to the theme or its source
    // folder and starts no process. With --run-scripts it runs the
    // records' scripts too, as build does; that run adds lines to a script
    // record's proof in the source folder (elements/proved/ID.jsonl, a new
    // file or added lines only): a write (WRITES_WITH).
    r("theme element check", J, Write),
    // Paid calls for an item's picture, through theme generate's own paid
    // path, key and ledger: the rule theme generate has. --dry-run prints
    // the prompt, the references and the credits and makes no call.
    r("theme element generate", J, Rule::Ask(Ask::Spend, DRY_RUN)),
    // With --write pads the theme's file of a room piece
    // (GAME/themes/NAME/theme), changes its record's pad step and output
    // size (GAME/themes/NAME-src/elements) and its stage_piece size and
    // room_at offsets in art.txt, in the games checkout, and builds each
    // candidate again: the rule theme element approve has (whose --write
    // grows a nudged candidate's border the same way): a plain write.
    // It makes no call and runs no script. Without --write, a list only.
    r("theme element grow", J, Write),
    // With --write adds a [kept] table to adopted records that are there
    // (GAME/themes/NAME-src/elements, in the games checkout): the
    // decision that their pictures are kept as shipped, with who decided
    // and why: a verdict whose judge is the person, which the agent writes
    // as they gave it. Without --write it writes nothing and lists, a read
    // (WRITES_WITH). It makes no call, runs no script and writes neither a
    // picture nor a new file.
    r("theme element keep", J, Write),
    // With --write adds one new record to the theme's source folder,
    // never over one that is there; without it, prints it.
    r("theme element new", J, Write),
    // With --write keeps a move and scale on one candidate's line and
    // writes its built pictures beside it (GAME/themes/NAME-src/elements,
    // in the games checkout), and grows the piece's border as theme
    // element grow does when the nudge cuts the picture at its edge: the
    // rule theme element candidates has: a plain write. It makes no
    // call and runs no script. Without --write, a list only.
    r("theme element nudge", J, Write),
    // Reads the theme's art.txt and one record, lifts the person's own
    // romset when the run folder keeps no original cut by the room rules
    // as they are, and writes the game's own picture of one output into
    // the home's theme run (element-originals), outside any repo; with
    // -o also one picture to the file named, refused inside a
    // repository. It writes nothing to the theme or its source folder,
    // makes no call and runs no script.
    r("theme element original", J, Write),
    // With --write puts the hash of a pose's picked picture in place of
    // an earlier one in the `from` of records' pose inputs
    // (GAME/themes/NAME-src/elements, in the games checkout) and changes
    // no other byte. The same call without --write lists each input's old
    // and new hash under `replaces` and writes nothing, a read
    // (WRITES_WITH). It builds no picture, makes no call and runs no
    // script.
    r("theme element repoint", J, Write),
    // Reads one element's record.
    r("theme element show", J, Read),
    r("theme fit", J, Write),
    r("theme generate", J, Rule::Ask(Ask::Spend, DRY_RUN)),
    r("theme kit", J, Write),
    r("theme look check", J, Read),
    r("theme look fonts", J, Read),
    // Two paintings of the theme in a browser, compared; nothing is kept.
    r("theme look painters", J, Read),
    r("theme look cells", J, Read),
    // With --look it writes the board's frames beside the theme's, outside
    // any repo.
    r("theme look coverage", J, Write),
    r("theme look cut", J, Write),
    // With --item it writes the theme's art.txt and the item's holed copies.
    r("theme look item", J, Write),
    r("theme look new", J, Write),
    // Writes the piece's picture (-o), outside any repo.
    r("theme look piece", J, Write),
    r(
        "theme look play",
        J,
        Rule::RefuseUnless(
            &["background", "shots"],
            "without --background or --shots it serves until stopped. Give --background (it serves from a process of its own for --minutes, 60 by default, and returns the link and the PID) or --shots DIR (pictures in a folder the person named).",
            Base::Write,
        ),
    ),
    // Writes a scene's frames into a folder, the theme's own pictures.
    r("theme look scene", J, Write),
    r("theme look sheet", J, Write),
    r("theme look stage", J, Write),
    r("theme look starts", J, Read),
    r("theme look take", J, Write),
    r("theme look where", J, Write),
    // With --write rewrites a theme's record files in the games checkout
    // (GAME/themes/THEME and THEME-src), adding the format line to each
    // record with none and changing no other byte; without it, a list only.
    r("theme migrate", J, Write),
    r("theme paint", J, Write),
    // Reads the poses' records and candidates in the home's theme run and
    // the element records in the theme's source folder, and lists what
    // waits for the owner's verdict; writes nothing.
    r("theme models", J, Read),
    r("theme pending", J, Read),
    // Keeps a verdict the owner gave in chat as a line of verdicts.jsonl
    // in the home's theme run, outside any repo; approves nothing and
    // makes no call. With --keep-approved it records the owner's decision
    // to keep what is approved over the rounds made since: a
    // [[turned_down]] table added at the end of the pose's record (and the
    // source's copy in the games checkout) or of the element's record in
    // the games checkout: a verdict whose judge is the person, written as
    // they gave it.
    r("theme pending say", J, Write),
    // Writes a candidate's picture and gp-edit.json into the home's work
    // area (picture-edits/); with --open it starts the person's pixel
    // editor on it, when installed. No call, nothing in the theme.
    r("theme picture edit", J, Write),
    // With --write keeps a picture saved in a pixel editor as a new
    // candidate (the pose's run, or the element's candidates in the
    // theme's source folder) with no call; nothing is approved.
    r("theme picture edited", J, Write),
    // With --write adds a request for changes to the pose's marks file in
    // its run; the next call's words take it in. No call.
    r("theme picture mark", J, Write),
    // With --write keeps a moved and scaled candidate (a pose's new line,
    // an element's nudge) with no call; nothing is approved.
    r("theme picture nudge", J, Write),
    // A picture made again from its record is a paid call (GitHub issue
    // 179): asked first, after its dry run's cost.
    r(
        "theme picture regenerate",
        J,
        Rule::Ask(Ask::Spend, DRY_RUN),
    ),
    // With --write keeps a candidate snapped again from its kept raw
    // output as a new candidate with no call; nothing is approved.
    r("theme picture snap", J, Write),
    // With --write keeps a PNG given as a new candidate with no call;
    // nothing is approved.
    r("theme picture upload", J, Write),
    // Enters approvals the owner gave for poses they were shown, each
    // through the running gp serve's approve route: the pick is a verdict
    // whose judge is the person, written as they gave it. With --land it
    // applies the approvals' patch in the games checkout and with --commit
    // commits there; it never pushes. --dry-run lists the candidates it
    // would approve and writes nothing (READS_WITH).
    r("theme pose approve", J, Write),
    // With --write gives the sheets of the home's theme run, outside any
    // repo, a cell for each colour bank of a figure's codes; without it, a
    // list only (WRITES_WITH). No call.
    r("theme pose banks", J, Write),
    r("theme pose codes", J, Write),
    // With --write gives the sheets of the home's theme run, outside any
    // repo, one cell for a part of a sprite; without it, words only
    // (WRITES_WITH). No call.
    r("theme pose part", J, Write),
    // Reads the theme run's ledger and its poses' candidates' lines and
    // counts them; writes nothing.
    r("theme pose calls", J, Read),
    // With --write writes the candidates' lines the theme run's ledger
    // says are owed (in the games checkout for a linked run); no line is
    // taken away. Without it, a list only (WRITES_WITH). No call.
    r("theme pose backfill", J, Write),
    // With --write adds a [kept] table to approved poses' records in the
    // theme's source folder in the games checkout (pose-run) and in the
    // home's theme run alike, or in the home's alone for a theme with no
    // pose run in its source (or with --remove takes it out): the decision that
    // each pose's approved picture stays as it is, with who decided and
    // why: a verdict whose judge is the person, as taking it back is.
    // Without --write it writes nothing and lists, a read (WRITES_WITH).
    // No call, no picture.
    r("theme pose keep", J, Write),
    // With --write copies the home's theme run's text and the pictures a
    // person ruled on into the theme's source folder in the games
    // checkout and links the run to it; the home's files are left. A
    // commit lands it. Without it, a list only (WRITES_WITH). No call.
    r("theme pose move", J, Write),
    // One paid call for each pose of the spec, made by the running gp
    // serve through the pose editor's GENERATE, sending the original,
    // its outline and with --look another pose's picture: the rule theme
    // generate has. --dry-run plans in memory, prints each pose's references,
    // prompt length and credits, and writes and sends nothing.
    r("theme pose make", J, Rule::Ask(Ask::Spend, DRY_RUN)),
    // One paid call that changes a region of a pose's picture: the
    // candidate, a mask and words go to a model that draws inside a mask,
    // and each result, pasted back through the mask, is a new candidate
    // in the home's theme run. --dry-run prints the region and the
    // credits and sends nothing. --result takes in a picture already
    // made, with no call.
    r("theme pose edit", J, Rule::Ask(Ask::Spend, DRY_RUN)),
    // No call: a sum over a region of a candidate's picture, kept as a new
    // candidate of the pose in the home's run. Nothing is approved.
    r("theme pose tint", J, Write),
    // Writes a pose's clip into the theme here and proposes it, from a
    // video already on this machine: a write. With --words the video is
    // one paid image-to-video call, which asks first as the still-image
    // calls do; --dry-run prints its model, length and cost and sends
    // nothing (GitHub issue 379). --redo with no video sends the clip's
    // kept recipe again, a paid call too, so --redo asks as --words does.
    // --move is one paid video-to-video call a move drives, and asks too.
    r(
        "theme pose clip",
        J,
        Rule::AskWith(Ask::Spend, &["words", "move", "redo"], Base::Write),
    ),
    // Writes the hint sheet's picture to the file named, and with --keep
    // or --drop the character's look in the home's theme run (and takes
    // "look": false off his poses' own references). No call.
    r("theme pose hint", J, Write),
    // With --write removes old candidates' pictures and marks their lines
    // in the home's theme run, outside any repo; without it, a list only.
    // Never the ledger.
    r("theme pose prune", J, Write),
    // Reads the approved poses' records and looks for the pictures their
    // recipes name; writes nothing.
    r("theme pose recipe-check", J, Read),
    // With --write fills approved poses' recipes in their records, in the
    // theme's source folder in the games checkout (pose-run) and in the
    // home's theme run alike, or in the home's alone for a theme with no
    // pose run in its source; without it, a list only. It lands nothing:
    // it writes a patch below the home and prints the commands. No call.
    r("theme pose recipe-fill", J, Write),
    // With --write puts the pictures of the original the records name,
    // made again from the person's ROM and equal by sha256, in the kept
    // folder of the home's theme run, outside any repo; without it, a list
    // only (WRITES_WITH). No call.
    // Reads a pose's original in the home's run and writes its two guide
    // pictures (GitHub issue 203): a dry run to the pose's folder there or
    // -o; with --write into the run's refs folder, onto the pose's
    // references and words. Outside any repo; no call.
    r("theme pose guide", J, Write),
    r("theme pose refs", J, Write),
    // Reads the home's theme run and writes the one picture named (-o),
    // outside any repo, and in the run folder a pose's original or its
    // pieces by colour bank when it has none. No call.
    r("theme pose sheet", J, Write),
    // Reads one pose's record and its recipe.
    r("theme pose show", J, Read),
    // Takes the approval off poses as the owner said: a verdict whose judge
    // is the person, as approve's. It writes the home's records and
    // verdicts.jsonl,
    // with --land the source's records in the games checkout and with
    // --commit a commit there; it never pushes and changes no picture of
    // the theme. --dry-run says what it would change and writes nothing
    // (READS_WITH).
    r("theme pose unapprove", J, Write),
    // Writes the run's prompts/ folder and each layered pose's own parts
    // in its record, in the home's theme run, outside any repo.
    r("theme prompts migrate", J, Write),
    r("theme prompts plan", J, Read),
    r("theme prompts show", J, Read),
    r("theme recheck", O, Rule::Ask(Ask::Publish, DRY_RUN)),
    // Reads the run folder and the theme, and writes only the folder it
    // is given: a copy of the theme with its approved poses fitted at
    // another scale (GitHub issue 228).
    r("theme refit", J, Write),
    r("theme room draft", J, Write),
    r("theme sheet", J, Write),
    r("theme sound accept", J, Rule::Refuse(PERSON_DECIDES_SOUND)),
    r("theme sound list", J, Read),
    r("theme sound propose", J, Read),
    r("theme sound reject", J, Rule::Refuse(PERSON_DECIDES_SOUND)),
    r("theme sound undo", J, Rule::Refuse(PERSON_DECIDES_SOUND)),
    // A step's YES on the page runs it (theme-enhance-hand-steps-cards);
    // one called by an agent asks the same yes, and refuses a step whose
    // own card has none.
    r("theme style new", J, Write),
    // Adds one verdict line to THEME-src/verdicts.jsonl in the games
    // checkout: the person's word as they gave it, or an agent's. No call,
    // no picture.
    r("theme verdict give", J, Write),
    // With --write adds the verdicts the older stores hold to
    // THEME-src/verdicts.jsonl, each once; without it, a list only.
    r("theme verdict migrate", J, Write),
    r("theme video", J, Write),
    r("theme words frame", J, Write),
    // Research, tests and the workflow's own tools.
    r("agent attempt", S, Write),
    r("agent bench", D, Write),
    r("agent brief", S, Read),
    r("agent clips", S, Read),
    r("agent done", S, Write),
    r("agent integrate", D, Rule::Ask(Ask::Publish, DRY_RUN)),
    r("agent note", S, Write),
    r("agent score", S, Write),
    r("agent state", S, Read),
    r("agent tell", S, Write),
    r("agent tells", S, Read),
    r("baseline check", D, Read),
    r("bench", D, Read),
    r("bench clips", D, Write),
    r("bench report", D, Read),
    r("bench scratch", D, Write),
    r(
        "capture background",
        S,
        Rule::AskWith(Ask::Spend, &["agents"], Base::Write),
    ),
    r("capture carry", S, Read),
    r("capture dense", S, Write),
    r("capture events", S, Read),
    r("capture fidelity", S, Write),
    // Grid, generate and steer write a clip set and prune its scores in
    // the run's folder under $GP_HOME/work/capture; the game's own folder
    // is unchanged.
    r("capture generate", S, Read),
    r("capture grid", S, Read),
    r("capture list", S, Read),
    r("capture prune", S, Read),
    r("capture regenerate", S, Write),
    // Turns the run's background queue on in the running gp serve, as
    // capture background --start does, with no agents.
    r("capture start", S, Write),
    r("capture steer", S, Read),
    r("capture verify", S, Write),
    r(
        "capture watch",
        S,
        Rule::RefuseUnless(
            &["seconds"],
            "without --seconds it follows the run's events until stopped. Give --seconds N, and call it again with --after the last event's sequence number.",
            Base::Read,
        ),
    ),
    r("chunks", J, Write),
    // Keeps each clip's measure that held or rose as the board's (a fall
    // too with --accept), in the game's scoreboard.
    r("clip check", S, Write),
    r("clip feasible", S, Read),
    r("clip log", S, Write),
    // Writes the log in its --out folder; with --write ID saves it as a
    // corpus clip of the game, as clip presses does.
    r("clip play", S, Write),
    r("clip presses", J, Write),
    r("clip score", S, Read),
    r("clip screen", S, Read),
    r("code listing", S, Write),
    r("code tables", S, Read),
    r("coverage", D, Read),
    r("coverage check", D, Read),
    r("cycles chain", S, Write),
    r("cycles check", S, Read),
    r("cycles slice", S, Read),
    r("cycles split", S, Write),
    // With --key it reads a test set's answer key: still a read, and no
    // paid call.
    r("dataset grade", D, Read),
    r("dataset rom", S, Write),
    r("element dossier", S, Read),
    r("element explain", S, Read),
    r("element inputs", S, Read),
    r("env", D, Read),
    r("events", S, Read),
    r("explore", S, Write),
    r("farm", S, Write),
    r("farm-topdown", S, Write),
    r("findings cut", S, Write),
    r("findings ingest", S, Write),
    r("gaps all", S, Write),
    r("gaps changes", S, Write),
    r("gaps drawn", S, Write),
    r("gaps interactive", S, Write),
    r("host record", J, Write),
    r("host scenarios", J, Read),
    r("host search", J, Read),
    // With --background and --play it serves builds from a process of its
    // own that stops by itself, and returns their addresses.
    r(
        "host serve",
        J,
        Rule::RefuseUnless(
            &["background"],
            "without --background it serves until stopped. To play a build build_publish wrote, give --port 0 --background --play DIR: it serves from a process of its own for --minutes, 60 by default, and returns the address and the PID.",
            Base::Write,
        ),
    ),
    r("input-log check", S, Read),
    r("input-log generate", S, Write),
    r("interp baselines", J, Write),
    r("interp compare", S, Read),
    r("interp draws", S, Write),
    r("interp moments", S, Read),
    r("interp reach", J, Write),
    r("interp run", J, Write),
    r("interp scenarios", S, Write),
    r("interp slots", S, Write),
    r("interp translate", S, Write),
    r("labels check", S, Read),
    r("labels lookup", S, Read),
    r("labels propose", S, Write),
    r("labels show", S, Read),
    r("level difficulty", J, Read),
    // A level edit writes only a copy in the home's work area: the command
    // itself refuses a games checkout's original, a folder in a git work
    // tree and a published package, so the refusal holds by hand too.
    r("level edit", J, Write),
    r("level kit", J, Write),
    r("level list", J, Read),
    r("level measure", J, Read),
    r("level render", J, Read),
    r("level show", J, Read),
    r("level undo", J, Write),
    r("level verify", J, Read),
    r("localize", S, Write),
    r(
        "mcp",
        J,
        Rule::Refuse("it is this server; it is already running."),
    ),
    // With --write it writes an agent's config in the person's home.
    r("mcp setup", J, Write),
    r("mechanic approve", J, Write),
    r("mechanic autoplay", S, Write),
    r("mechanic busy", J, Write),
    r("mechanic contacts", S, Write),
    laya("mechanic demo", S, Write, Laya::Always),
    r("mechanic harvest", S, Write),
    r("mechanic leads", S, Write),
    r("mechanic log", J, Write),
    r("mechanic pin", J, Write),
    r("mechanic probe", S, Write),
    r("mechanic problem", J, Write),
    r("mechanic propose", J, Write),
    r("mechanic queue", J, Write),
    r("mechanic screen", J, Write),
    laya("mechanic say", J, Write, Laya::With("judge")),
    r("mechanic show", J, Read),
    r(
        "mechanic start",
        J,
        Rule::Refuse(
            "it serves the game's page until stopped. Ask the person to open the page (`gp serve`, then the game's CLIPS tab), and use next with wait_s to hear what they hand you. A loop worker on a quest-log row doesn't need it: mechanic busy or mechanic log makes the row's session.",
        ),
    ),
    r("mechanic sweep", S, Write),
    laya("mechanic triage", S, Write, Laya::Unless("dry-run")),
    r("mechanic video", S, Write),
    r(
        "mechanic wait",
        J,
        Rule::Refuse(
            "it waits with no time limit. Use next with wait_s (at most 30 s), or mechanic show to read the session now.",
        ),
    ),
    r(
        "mechanic watch",
        J,
        Rule::Refuse(
            "it serves the watch panel until stopped. Use mechanic log, pin and problem; the person sees them on the page they already have open.",
        ),
    ),
    r("metrics check", D, Read),
    r("metrics record", D, Write),
    r("metrics report", D, Write),
    r(
        "metrics time",
        D,
        Rule::Refuse("it runs any program it is given. Run the gp command itself with gp_run."),
    ),
    // The moves library is in the home, outside any repo. A link is
    // fetched with yt-dlp: a download is a write, as roms fetch is, and
    // --dry-run fetches nothing (READS_WITH). drop removes a folder of
    // the home only with --yes (WRITES_WITH).
    r("move add", J, Write),
    // Reads a song and writes a beats file where the person says: free.
    r("move beats", J, Write),
    // Reads a song and its beats; with --out writes a bars file where the
    // person says: free.
    r("move bars", J, Write),
    // Reads a song and its beats and writes an onsets file where the
    // person says: free.
    r("move onsets", J, Write),
    // Reads a song and the files measured from it and writes a chart
    // where the person says: free.
    r("move chart", J, Write),
    r("move drop", J, Write),
    // Compares the moves' first and last frames and keeps each move's
    // groups in its record in the library: free, and nothing of a game.
    r("move ends", J, Write),
    // Keeps a picture in the library as the figure every rig is
    // rendered on: free.
    r("move figure", J, Write),
    r("move list", J, Read),
    r("move measure", J, Write),
    // One paid call to Viggle, which the move's video is sent to; the
    // render is kept in the move's folder. --dry-run makes no call.
    r("move rig", J, Rule::Ask(Ask::Spend, DRY_RUN)),
    r("move set", J, Write),
    r("move sheet", J, Write),
    r("move show", J, Read),
    // Reads a motion-capture file with Blender and scores its takes;
    // --out writes a table. Free, and nothing of the library changes.
    r("move takes", J, Write),
    // Writes a page and a copy of the song where the person says: free.
    r("move tap", J, Write),
    r("move trim", J, Write),
    // Writes a video of moves over a song, outside any repo: free.
    r("move watch", J, Write),
    // Reads a routine; with --out writes its video outside any repo: free.
    r("move routine", J, Write),
    r("movie diagnose", J, Read),
    r("movie hashes", D, Read),
    r("movie import", J, Write),
    r("noop", D, Read),
    r("oracle board", D, Read),
    r("oracle check", D, Read),
    r("oracle diff", D, Read),
    r("oracle golden", D, Write),
    r("oracle record", D, Write),
    r("oracle triage", D, Write),
    r("picture", S, Write),
    r("progress", J, Write),
    r("query", S, Read),
    r("reach", S, Write),
    r("record", S, Write),
    r("recordings list", S, Read),
    // A retired or unretired mark in the home's recordings log.
    r("recordings retire", S, Write),
    r("recordings show", S, Read),
    r("recordings unretire", S, Write),
    r("replay", S, Read),
    r("rule jump", S, Write),
    r("rule lane", S, Write),
    r("run-until", S, Read),
    r("runs list", D, Read),
    r("scene find", S, Read),
    r("scene check", S, Read),
    r("scorecard", D, Read),
    r("sealed score", J, Write),
    r("self check", J, Read),
    r("self commands", D, Read),
    r("self docs", D, Write),
    r("self features", D, Read),
    // Installs this build in the person's own home (bin/gp); nothing
    // leaves the machine. The owner, 2026-12-03: never asked for a yes on it.
    r("self publish", D, Write),
    r("self schemas", D, Write),
    r("self shell", D, Write),
    r("solve", S, Read),
    r("sound banks", J, Read),
    r("sound capture", S, Write),
    r("sound compare", S, Read),
    r("sound drivers", S, Read),
    r("sound fidelity", S, Write),
    r("sprites capture", S, Write),
    r("sprites schema", D, Read),
    r("store gc", D, Write),
    r("store get", D, Write),
    r("store put", D, Write),
    r("store reindex", D, Read),
    r("store stats", D, Read),
    r("store unreferenced", D, Read),
    r("store verify", D, Read),
    r("testroms built", D, Read),
    r("testroms fetch", D, Write),
    r("testroms run", D, Write),
    // The checks before a release or a push: it runs just check and just
    // check-web in the checkout and lands, pushes and publishes nothing.
    r("tool preflight", D, Read),
    // A release of gp (release-ask-has-no-card): the card the person says
    // yes to, which scripts/release/person-only.sh takes.
    r("tool release", D, Rule::Ask(Ask::Publish, DRY_RUN)),
    r("trace diff", D, Read),
    r("trace fields", D, Read),
    r("trace frame", D, Read),
    r("trace instructions", D, Write),
    r("trace verify", D, Read),
    r("track", S, Read),
    r("validate", J, Read),
    r("video", D, Write),
    r("watch detail", S, Read),
    r(
        "watch events",
        S,
        Rule::RefuseWith(
            "follow",
            "it follows the session until stopped. Use the watch_events tool, whose wait_ms waits for new events.",
            Base::Read,
        ),
    ),
    r("watch explore", S, Write),
    r("watch list", S, Read),
    r("watch point", S, Read),
    r("watch rerun", S, Write),
    r("watch start", S, Write),
    // It runs a program (python3 or cp) it is given: from a shell only.
    r("worker confined", D, Rule::Refuse(CONFINED)),
    r("worker env", D, Read),
    r("loop replay", S, Rule::Refuse(REPLAY)),
    r("loop resume", S, Rule::Refuse(PERSON_SETS_LOOP)),
    r("loop set", S, Rule::Refuse(PERSON_SETS_LOOP)),
    r("loop stats", S, Read),
    r("loop steps", S, Read),
    r("loop health", S, Read),
    r("loop hook", S, Read),
    r("loop clean", S, Write),
    // Without --write it lists, with sizes, the cargo target folders of
    // worktrees nothing uses (the gameprinter checkout's
    // .claude/worktrees and the loop's trees) and removes nothing; with
    // it, it removes those folders and never a tree. Nothing of the games
    // checkout is touched, and a removed build is made again by the next.
    r("loop trees clean", S, Write),
    // Puts the games checkout's local changes under a game in a git stash
    // of the person's checkout, which keeps them; --dry-run lists them
    // (READS_WITH).
    r("loop set-aside", S, Write),
    r("loop wrong", S, Rule::Refuse(PERSON_SETS_LOOP)),
];

/// The commands known to run longer than gp_run's usual limit
/// (`run::DEFAULT_TIMEOUT`, 300 s), with the seconds a call that gives no
/// `timeout_s` gets instead. Measured on 2026-11-14: `corpus score` on
/// an arcade game took 444 s in a debug build; a preflight runs a whole check,
/// 30 to 60 minutes. Every path is a row of [`TABLE`] (a test
/// holds it), and none is past `run::MAX_TIMEOUT`.
pub const LONG: &[(&str, u64)] = &[
    // Whole corpora: every clip through the module, or the ROM again.
    ("baseline check", 1800),
    ("capture verify", 1800),
    ("corpus score", 1800),
    ("corpus verify", 1800),
    ("game score", 1800),
    ("interp baselines", 1800),
    ("sealed score", 1800),
    ("agent score", 1800),
    // An image service's video, waited for up to 20 minutes, then cut.
    ("theme pose clip", 1800),
    // A clip's call for each missing clip of a set, one after another.
    ("theme actor moves make", 3600),
    ("theme actor moves routine-make", 3600),
    // The model's stages, clip by clip against the original.
    ("model refine", 1800),
    ("model static", 1800),
    ("mechanic triage", 1800),
    // Every clip of a corpus run on the original, from power-on.
    ("code listing", 1800),
    // Builds: a module in the sandbox, a worktree's gp and preview.
    ("game build", 900),
    // Two modules may be built first.
    ("game compare", 1800),
    ("game share", 1800),
    ("game test", 900),
    // Every baseline played, frames of each painted twice.
    ("theme look painters", 900),
    ("agent attempt", 1800),
    // just check with the slow tests, then just check-web.
    ("tool preflight", 3600),
    // A release waits for its run on GitHub.
    ("tool release", 3600),
];

/// The seconds a call of `path` runs when it gives no `timeout_s`: its
/// [`LONG`] entry, or None for gp_run's usual limit.
pub fn long_timeout_s(path: &str) -> Option<u64> {
    LONG.iter().find(|(p, _)| *p == path).map(|(_, s)| *s)
}

/// A command's row in the table.
pub fn row(path: &str) -> Option<&'static Row> {
    TABLE.iter().find(|r| r.path == path)
}

/// A command's rule: its row, or for a command the table doesn't hold, one
/// read from its path and help, failing safe.
pub fn row_or_guess(path: &str, help: &str) -> Row {
    if let Some(r) = row(path) {
        return *r;
    }
    let words = format!("{path} {help}").to_lowercase();
    let has = |w: &[&str]| w.iter().any(|w| words.contains(w));
    let rule = if has(&["serve", "until stopped", "follow"]) {
        Rule::Refuse(
            "gp_run doesn't know this command, and its words say it may run until stopped.",
        )
    } else if has(&[
        "publish", "push", "upload", "attest", "registry", "git:", "s3://",
    ]) {
        Rule::Ask(Ask::Publish, DRY_RUN)
    } else if has(&["generate", "runway", "paid", "credits"]) {
        Rule::Ask(Ask::Spend, DRY_RUN)
    } else {
        Rule::Write
    };
    Row {
        path: "",
        road: Road::Developer,
        rule,
        laya: Laya::No,
    }
}

/// What gp_run does with a call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Run it; `writes` when it may write the person's things.
    Run { writes: bool },
    /// Run it only with the person's yes.
    NeedsYes(Ask),
    /// Never from a tool.
    Refused(String),
}

/// The decision for a call of `row`'s command: `given` says whether a
/// flag or argument (by its name, `dry-run`) is in the call, and `values`
/// are every value the call passes.
pub fn decide(row: &Row, given: &dyn Fn(&str) -> bool, values: &[(String, String)]) -> Decision {
    // Ports 7710 (gp serve) and 7720 (Laya) belong to the person's own
    // servers.
    for (name, v) in values {
        if (name == "port" || name.ends_with("-port")) && (v == "7710" || v == "7720") {
            return Decision::Refused(format!(
                "port {v} belongs to the person's own server (7710 is gp serve's, 7720 is Laya's); a tool never binds it"
            ));
        }
    }
    // The check that the call is a step `next` gave (issue #43) is one more
    // input to the decision, applied to what this returns: decide_step.
    let base = |b: Base| match b {
        Base::Read => Decision::Run { writes: false },
        Base::Write => Decision::Run { writes: true },
    };
    let decision = match row.rule {
        Rule::Read => base(Base::Read),
        Rule::Write if reads_with(row.path, given) => base(Base::Read),
        Rule::Write => base(Base::Write),
        Rule::Ask(_, free) if free.iter().any(|f| given(f)) => base(Base::Read),
        // A paid call and a publish ask the person first (decision 12 of
        // #170); nothing else waits on a yes.
        Rule::Ask(a, _) if a.guarded() => Decision::NeedsYes(a),
        Rule::Ask(_, _) => base(Base::Write),
        // As with Rule::Ask, a dry run pays for nothing.
        Rule::AskWith(..) if DRY_RUN.iter().any(|f| given(f)) => base(Base::Read),
        Rule::AskWith(a, args, _)
            if args.iter().any(|arg| {
                given(arg)
                    && !(COUNTS.contains(arg)
                        && values
                            .iter()
                            .filter(|(n, _)| n == arg)
                            .all(|(_, v)| v == "0"))
            }) =>
        {
            if a.guarded() {
                Decision::NeedsYes(a)
            } else {
                base(Base::Write)
            }
        }
        Rule::AskWith(_, _, b) => base(b),
        Rule::Refuse(why) => Decision::Refused(why.to_owned()),
        Rule::RefuseWith(arg, why, _) if given(arg) => Decision::Refused(why.to_owned()),
        Rule::RefuseWith(_, _, b) => base(b),
        Rule::RefuseUnless(free, _, b) if free.iter().any(|f| given(f)) => base(b),
        Rule::RefuseUnless(_, why, _) => Decision::Refused(why.to_owned()),
    };
    // A target in git or a bucket writes outside, and runs as a write.
    if matches!(decision, Decision::Run { .. })
        && values
            .iter()
            .any(|(_, v)| v.starts_with("git:") || v.starts_with("s3://"))
    {
        return Decision::Run { writes: true };
    }
    decision
}

/// What the loop knows when gp_run checks a call against its steps
/// (docs/loop.md, crate::steps): the step the call cites, the steps open
/// now and those the runner's live workers hold (`{id, who, subject, says,
/// commands}` each), why the loop is halted, and the step a worker's gp
/// was started for (`GP_STEP`).
#[derive(Debug, Default)]
pub struct Steps<'a> {
    pub cited: Option<&'a str>,
    pub open: &'a [Value],
    pub held: &'a [Value],
    pub halted: Option<&'a str>,
    pub bound: Option<&'a str>,
}

/// A step in a sentence: its id, who, subject, words and commands.
pub fn step_words(s: &Value) -> String {
    let cmds: Vec<&str> = s["commands"]
        .as_array()
        .map(|c| c.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    format!(
        "{} ({}, {}): {}{}",
        s["id"].as_str().unwrap_or("?"),
        s["who"].as_str().unwrap_or("?"),
        s["subject"].as_str().unwrap_or("the home"),
        s["says"].as_str().unwrap_or("").trim_end_matches('.'),
        if cmds.is_empty() {
            ", runs no gp command".to_owned()
        } else {
            format!(", runs {}", cmds.join(", "))
        }
    )
}

fn steps_named(list: &[&Value]) -> String {
    if list.is_empty() {
        return "none".into();
    }
    let mut w: Vec<String> = list.iter().take(8).map(|s| step_words(s)).collect();
    if list.len() > 8 {
        w.push(format!("and {} more (gp loop steps)", list.len() - 8));
    }
    w.join("; ")
}

/// The loop's check on a decision (issue #43): a call that writes, spends
/// or publishes runs only as a step the loop gave, cited by its id, whose
/// commands include the call's. Reads, and refusals already made, pass as
/// they are. While the loop is halted nothing is a step, but a worker
/// holding one may still write (not spend or publish) to finish it.
pub fn decide_step(decision: Decision, path: &str, st: &Steps) -> Decision {
    if !matches!(
        decision,
        Decision::Run { writes: true } | Decision::NeedsYes(_)
    ) {
        return decision;
    }
    let lands = matches!(decision, Decision::NeedsYes(_));
    let open: Vec<&Value> = st.open.iter().collect();
    // "*" in a step's commands: any plain write (a check's files, the
    // item's record); a publish or a spend still has to be
    // named.
    let runs_it = |s: &&Value| {
        s["commands"]
            .as_array()
            .is_some_and(|c| c.iter().any(|x| x == path) || (!lands && c.iter().any(|x| x == "*")))
    };
    let these: Vec<&Value> = open.iter().copied().filter(runs_it).collect();
    let cited = st.cited.or(st.bound);
    if let (Some(b), Some(c)) = (st.bound, st.cited)
        && b != c
    {
        return Decision::Refused(format!(
            "this worker was started for step {b}, and a call may cite no other (it cited {c})"
        ));
    }
    let found = cited.and_then(|id| {
        open.iter()
            .copied()
            .chain(st.held.iter())
            .find(|s| s["id"] == json!(id))
    });
    if let Some(why) = st.halted {
        let held = cited.is_some_and(|id| st.held.iter().any(|s| s["id"] == json!(id)));
        if lands || !held {
            return Decision::Refused(format!(
                "the loop is halted: {why}. Nothing {} until the halt clears (docs/loop.md, \"Wrong\")",
                if lands {
                    "spends or publishes"
                } else {
                    "writes as a step"
                }
            ));
        }
    }
    let Some(id) = cited else {
        return Decision::Refused(format!(
            "gp {path} writes, spends or publishes, so gp_run runs it only as a step the loop gave: call again with step set to the id of an open step whose commands include {path}. Open steps that run it: {}. All open steps: {}",
            steps_named(&these),
            steps_named(&open)
        ));
    };
    let Some(s) = found else {
        return Decision::Refused(format!(
            "step {id} isn't open now: the facts it was decided from changed, or it was never a step (next and gp loop steps give the open ones). Open steps that run gp {path}: {}. All open steps: {}",
            steps_named(&these),
            steps_named(&open)
        ));
    };
    if !runs_it(&s) {
        return Decision::Refused(format!(
            "step {} doesn't run gp {path}. Open steps that run it: {}",
            step_words(s),
            steps_named(&these)
        ));
    }
    decision
}

/// The rule for the `sound_edit` tool's direct changes (`write` or
/// `undo`), which change the person's sound without a proposal: their
/// yes. While their page is open the yes is their ACCEPT on a proposal's
/// card, so a direct change is refused there and the agent proposes; with
/// no page open it runs on the agent's confirmed_by_person, as gp_run's
/// asks do. A proposal (the tool's default) is free, as
/// `theme sound propose` is.
pub fn direct_sound_edit(page_open: bool, confirmed_by_person: bool) -> Decision {
    if page_open {
        Decision::Refused("a direct change to the person's sound needs their yes, and with their page open that is their ACCEPT on a proposal's card. Leave write and undo out: sound_edit then proposes the change, the page shows it with the sound now and the new one, ACCEPT and REJECT, and next (wait_s) tells you their answer. To put back a change they accepted, they press PUT THE OLD ONE BACK; or propose the change back.".into())
    } else if confirmed_by_person {
        Decision::Run { writes: true }
    } else {
        Decision::Refused("a direct change to the person's sound needs their yes. Leave write and undo out to propose it instead (it waits on their page, gp serve, with ACCEPT and REJECT). No page is open for this home, so if they say yes to this exact change here, call again with confirmed_by_person: true.".into())
    }
}

/// Whether a call of `row`'s command may start Laya.
pub fn may_start_laya(row: &Row, given: &dyn Fn(&str) -> bool) -> bool {
    match row.laya {
        Laya::No => false,
        Laya::Always => true,
        Laya::With(f) => given(f),
        Laya::Unless(f) => !given(f),
    }
}

/// The commands whose rule asks the person first for `kind`, by path, in
/// the table's order: every run of an `ask` row (not its dry run), and an
/// `ask with an argument` row given that argument.
pub fn asking(kind: Ask) -> Vec<&'static str> {
    TABLE
        .iter()
        .filter(|r| matches!(r.rule, Rule::Ask(a, _) | Rule::AskWith(a, _, _) if a == kind))
        .map(|r| r.path)
        .collect()
}

fn listed(paths: &[&str]) -> String {
    match paths {
        [] => "none".into(),
        [one] => format!("gp {one}"),
        [rest @ .., last] => format!(
            "{} and gp {last}",
            rest.iter()
                .map(|p| format!("gp {p}"))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// The guard in words, from the table: which commands ask the person
/// first, and how the agent goes on. gp_run's and gp_commands' descriptions
/// and gp_commands' rules quote it, so none of them says more than
/// [`decide`] does (decision 12 of #170).
pub fn guard_words() -> String {
    format!(
        "Only a paid call and a publish ask the person first; every other command runs at once. A paid call: {}. A publish: {}. Such a call is refused with ask_id and the question, which gives the cost (cost, from its dry run) or where it goes public (public_address). While the person's page is open (gp serve runs for the home) the question is a card there with YES and NO: wait with next (wait_s) until waits_for_yes shows it answered, then call again with ask_id, and a yes runs that exact call once. With no page open, ask them here and call again with confirmed_by_person: true, only after they said yes to that exact call. Its dry-run flag, where it has one, runs at once.",
        listed(&asking(Ask::Spend)),
        listed(&asking(Ask::Publish)),
    )
}

/// Where a publish goes public, from the values a call passes: a value
/// that is an address (`git:`, `s3://`, `http://`, `https://`), else the
/// value of an argument that names where it goes (`target`, `registry`,
/// `to`, `url`, `repo`, `remote`). None when the call names none; the
/// question then says what it publishes and the agent names where.
pub fn public_address(values: &[(String, String)]) -> Option<String> {
    let addr = |v: &str| {
        ["git:", "s3://", "http://", "https://"]
            .iter()
            .any(|p| v.starts_with(p))
    };
    values
        .iter()
        .find(|(_, v)| addr(v))
        .or_else(|| {
            values.iter().find(|(n, _)| {
                matches!(
                    n.as_str(),
                    "target" | "registry" | "to" | "url" | "repo" | "remote"
                )
            })
        })
        .map(|(_, v)| v.clone())
}

/// The publishes in words, from the table, for `host_your_own`'s
/// description: the registry commands of its road that ask first.
pub fn publish_words() -> String {
    format!(
        "gp_run asks the person first for each publish ({}), with the public address in the question",
        listed(
            &asking(Ask::Publish)
                .into_iter()
                .filter(|p| p.starts_with("registry "))
                .collect::<Vec<_>>()
        )
    )
}

/// The rules in words, as `gp_commands` prints them, with how many
/// commands each holds.
pub fn summary() -> Value {
    // A rule with a condition counts where the condition takes it: a
    // command that asks only with one argument is under ask.
    let count = |f: &dyn Fn(&Rule) -> bool| TABLE.iter().filter(|r| f(&r.rule)).count();
    json!({
        "read": {
            "commands": count(&|r| matches!(r, Rule::Read)),
            "means": "writes nothing outside the home's work and cache areas; runs at once",
        },
        "write": {
            "commands": count(&|r| matches!(r, Rule::Write)),
            "means": "writes the person's games, working copies or home; runs at once, and the reply says what it wrote when the command reports it. A decision written as the person's (an approval, a pick kept) is a verdict whose judge is the person: write only what they said",
        },
        "ask": {
            "commands": count(&|r| matches!(r, Rule::Ask(..) | Rule::AskWith(..))),
            "means": guard_words(),
        },
        "refused": {
            "commands": count(&|r| matches!(r, Rule::Refuse(_) | Rule::RefuseWith(..) | Rule::RefuseUnless(..))),
            "means": "serves until stopped, waits with no bound, opens a program on the person's screen, or runs any program: refused from a tool, and the refusal names what to use instead. Some are refused only with one argument: their rule says which. Ports 7710 and 7720 are never bound from a tool",
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pending list is a read; keeping the owner's chat verdict with
    /// `theme pending say` writes the home's run, so it is a write, and
    /// its --keep-approved writes a verdict whose judge is the person: a
    /// write too, which asks nothing.
    #[test]
    fn the_pending_list_reads_and_its_say_writes() {
        assert_eq!(row("theme pending").unwrap().rule, Read);
        let say = row("theme pending say").unwrap();
        assert_eq!(say.rule, Rule::Write);
        assert_eq!(
            decide(say, &given(&[]), &[]),
            Decision::Run { writes: true }
        );
        assert_eq!(
            decide(say, &given(&["keep-approved"]), &[]),
            Decision::Run { writes: true }
        );
    }

    /// docs/mcp.md's table of rules gives how many commands each rule has,
    /// counted from this table, so it can't go stale.
    #[test]
    fn the_docs_count_the_commands_of_each_rule() {
        let doc = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/mcp.md"),
        )
        .unwrap();
        let mut wrong = Vec::new();
        for kind in ["read", "write", "ask", "refused"] {
            let rows: Vec<&str> = TABLE
                .iter()
                .filter(|r| r.rule.kind() == kind)
                .map(|r| r.path)
                .collect();
            let line = format!("| {kind} | {} |", rows.len());
            if !doc.lines().any(|l| l.starts_with(&line)) {
                wrong.push(format!("`{line}` ({})", rows.join(", ")));
            }
        }
        assert!(
            wrong.is_empty(),
            "docs/mcp.md's table under \"Every command\" should have rows starting:\n{}",
            wrong.join("\n")
        );
    }

    fn given<'a>(names: &'a [&'a str]) -> impl Fn(&str) -> bool + 'a {
        move |n| names.contains(&n)
    }

    /// A write that writes only with a flag is a read without it, and its
    /// row's write with it (WRITES_WITH; GitHub issue 129).
    #[test]
    fn a_write_that_writes_only_with_a_flag_is_a_read_without_it() {
        for (path, flags) in WRITES_WITH {
            let row = row(path).unwrap_or_else(|| panic!("{path} has no row"));
            assert!(
                matches!(row.rule, Rule::Write),
                "{path} is not a plain write"
            );
            assert_eq!(
                decide(row, &given(&[]), &[]),
                Decision::Run { writes: false },
                "{path}"
            );
            assert!(reads(row, &given(&[])), "{path}");
            for f in *flags {
                assert_eq!(
                    decide(row, &given(&[f]), &[]),
                    Decision::Run { writes: true },
                    "{path} --{f}"
                );
                assert!(!reads(row, &given(&[f])), "{path} --{f}");
            }
        }
        assert!(WRITES_WITH.iter().any(|(p, _)| *p == "theme pose refs"));
    }

    #[test]
    fn the_table_is_sorted_with_no_repeats() {
        // Sorted within each set, so a row is easy to find; no path twice.
        let mut seen = std::collections::BTreeSet::new();
        for r in TABLE {
            assert!(seen.insert(r.path), "{} is in the table twice", r.path);
        }
    }

    /// Decision 12 of #170: a paid call and a publish ask the person
    /// first, and nothing else does. A dry run of either runs at once.
    #[test]
    fn only_a_paid_call_and_a_publish_ask_first() {
        for p in [
            "registry publish",
            "registry submit",
            "registry send",
            "page deploy",
            "registry grant",
            "registry yank",
            "game attest",
            "theme recheck",
        ] {
            assert_eq!(
                decide(row(p).unwrap(), &given(&[]), &[]),
                Decision::NeedsYes(Ask::Publish),
                "{p}"
            );
        }
        for p in [
            "theme generate",
            "theme element generate",
            "theme actor new",
            "theme pose make",
            "theme pose edit",
        ] {
            assert_eq!(
                decide(row(p).unwrap(), &given(&[]), &[]),
                Decision::NeedsYes(Ask::Spend),
                "{p}"
            );
        }
        for p in [
            "registry publish",
            "theme generate",
            "theme actor new",
            "theme pose make",
        ] {
            assert_eq!(
                decide(row(p).unwrap(), &given(&["dry-run"]), &[]),
                Decision::Run { writes: false },
                "{p} --dry-run"
            );
        }
        // A pose's clip asks when it is made by a call, not when it is cut
        // from a video that is here (GitHub issue 379).
        let clip = row("theme pose clip").unwrap();
        for (flags, want) in [
            (&["words"][..], Decision::NeedsYes(Ask::Spend)),
            (&["words", "dry-run"], Decision::Run { writes: false }),
            (&["move"], Decision::NeedsYes(Ask::Spend)),
            (&["move", "dry-run"], Decision::Run { writes: false }),
            (&["redo"], Decision::NeedsYes(Ask::Spend)),
            (&["redo", "dry-run"], Decision::Run { writes: false }),
            (&["video"], Decision::Run { writes: true }),
            (&["video", "dry-run"], Decision::Run { writes: false }),
        ] {
            assert_eq!(decide(clip, &given(flags), &[]), want, "{flags:?}");
        }
        // Every rule that asks is one of the two kinds, and each kind has
        // commands.
        for r in TABLE {
            if let Rule::Ask(a, _) | Rule::AskWith(a, _, _) = r.rule {
                assert!(a.guarded(), "{} asks for {}", r.path, a.name());
            }
        }
        assert!(!asking(Ask::Spend).is_empty() && !asking(Ask::Publish).is_empty());
        assert!(asking(Ask::Replace).is_empty());
        // The model gate is gone: a game's change lands as a commit
        // (GitHub issue 195).
        assert!(row("model gate").is_none());
        assert_eq!(
            decide(row("self publish").unwrap(), &given(&[]), &[]),
            Decision::Run { writes: true }
        );
        // Downloads, changes to what is there, a theme's scripts and a
        // decision written as the person's are writes now.
        for p in [
            "testroms fetch",
            "game fetch",
            "testroms run",
            "corpus import",
            "loop set-aside",
            "theme element build",
            "theme pose approve",
            "theme pose unapprove",
            "theme pending say",
        ] {
            assert_eq!(row(p).unwrap().rule, Rule::Write, "{p}");
            assert_eq!(
                decide(row(p).unwrap(), &given(&[]), &[]),
                Decision::Run { writes: true },
                "{p}"
            );
        }
    }

    /// gp_commands' rules and the tools' descriptions say what decide
    /// does: the words name every command that asks, by kind, and no kind
    /// the table no longer has.
    #[test]
    fn the_guard_s_words_come_from_the_table() {
        let words = guard_words();
        for p in asking(Ask::Spend).into_iter().chain(asking(Ask::Publish)) {
            assert!(words.contains(&format!("gp {p}")), "{p}: {words}");
        }
        assert_eq!(summary()["ask"]["means"], json!(words));
        for gone in [
            "downloads a lot",
            "records a decision",
            "runs scripts",
            "a gate",
        ] {
            assert!(!words.contains(gone), "{gone}");
        }
        let host = publish_words();
        assert!(host.contains("gp registry publish"), "{host}");
        assert!(!host.contains("theme generate"), "{host}");
    }

    #[test]
    fn a_theme_plays_in_the_background_or_as_pictures_and_never_publishes() {
        let play = row("theme look play").unwrap();
        assert_eq!(play.road, Road::Journey);
        // In the foreground it serves until stopped.
        assert!(matches!(
            decide(play, &given(&[]), &[]),
            Decision::Refused(why) if why.contains("--background")
        ));
        // Serving on a local port for a while, or pictures in a folder the
        // person named: runs at once, with no yes, as a write.
        for f in ["background", "shots"] {
            assert_eq!(
                decide(play, &given(&[f]), &[]),
                Decision::Run { writes: true },
                "{f}"
            );
        }
        // The person's own ports stay theirs.
        let port = [("port".to_owned(), "7710".to_owned())];
        assert!(matches!(
            decide(play, &given(&["background", "port"]), &port),
            Decision::Refused(_)
        ));
    }

    #[test]
    fn a_proposed_sound_is_proposed_freely_and_decided_only_by_the_person() {
        // Proposing writes only a pending file in the home's work area,
        // and listing reads the answers: both run at once.
        for p in ["theme sound propose", "theme sound list"] {
            assert_eq!(
                decide(row(p).unwrap(), &given(&[]), &[]),
                Decision::Run { writes: false },
                "{p}"
            );
        }
        // Applying is the person's ACCEPT on the page, never the agent's.
        for p in [
            "theme sound accept",
            "theme sound reject",
            "theme sound undo",
        ] {
            match decide(row(p).unwrap(), &given(&[]), &[]) {
                Decision::Refused(why) => {
                    assert!(why.contains("only the person decides"), "{p}: {why}")
                }
                d => panic!("{p} isn't refused: {d:?}"),
            }
            assert!(matches!(
                decide(row(p).unwrap(), &given(&["words"]), &[]),
                Decision::Refused(_)
            ));
        }
        // sound_edit's direct write (and undo) stays for callers that
        // had it, with the person's yes: never while their page is open,
        // where the card is the yes, and with no page only on their word.
        for confirmed in [false, true] {
            assert!(matches!(
                direct_sound_edit(true, confirmed),
                Decision::Refused(why) if why.contains("ACCEPT")
            ));
        }
        assert!(matches!(
            direct_sound_edit(false, false),
            Decision::Refused(why) if why.contains("confirmed_by_person")
        ));
        assert_eq!(
            direct_sound_edit(false, true),
            Decision::Run { writes: true }
        );
    }

    /// A write given the flag that makes it write nothing is decided as a
    /// read; without it, or with another flag, it is the write it was
    /// (read-only-flags-are-decided-as-reads).
    #[test]
    fn a_writes_check_or_dry_run_flag_is_decided_as_a_read() {
        let read = Decision::Run { writes: false };
        let fmt = row("model fmt").unwrap();
        assert_eq!(decide(fmt, &given(&["check"]), &[]), read);
        assert_eq!(
            decide(fmt, &given(&[]), &[]),
            Decision::Run { writes: true }
        );
        assert!(reads(fmt, &given(&["check"])) && !reads(fmt, &given(&[])));
        let docs = row("self docs").unwrap();
        assert_eq!(decide(docs, &given(&["check", "file"]), &[]), read);
        assert_eq!(
            decide(docs, &given(&["file"]), &[]),
            Decision::Run { writes: true }
        );
        // The flag counts only on its own command.
        let fit = row("theme fit").unwrap();
        assert_eq!(decide(fit, &given(&["dry-run"]), &[]), read);
        assert_eq!(
            decide(fit, &given(&["check"]), &[]),
            Decision::Run { writes: true }
        );
        // A target in git still publishes.
        assert_eq!(
            decide(fit, &given(&["dry-run"]), &[("out".into(), "git:x".into())]),
            Decision::Run { writes: true }
        );
        // Every command listed is a plain write gp knows; a read is read.
        for (p, flags) in READS_WITH {
            let r = row(p).unwrap_or_else(|| panic!("{p} has no row"));
            assert_eq!(r.rule, Rule::Write, "{p}");
            assert!(!flags.is_empty(), "{p}");
        }
        assert!(reads(row("mechanic show").unwrap(), &given(&[])));
        assert!(!reads(row("tool release").unwrap(), &given(&["dry-run"])));
    }

    /// Reading an answer key is no paid call: a read, with or without it.
    #[test]
    fn an_answer_key_is_a_read() {
        let grade = row("dataset grade").unwrap();
        for flags in [&[][..], &["key"]] {
            assert_eq!(
                decide(grade, &given(flags), &[]),
                Decision::Run { writes: false },
                "{flags:?}"
            );
        }
    }

    /// A write runs at once, and so does one that changes a clip already
    /// in the corpus: only a paid call and a publish ask.
    #[test]
    fn a_write_runs_at_once_and_so_does_corpus_import_changing_a_clip() {
        assert_eq!(
            decide(row("model fmt").unwrap(), &given(&[]), &[]),
            Decision::Run { writes: true }
        );
        let import = row("corpus import").unwrap();
        assert_eq!(
            decide(import, &given(&["write"]), &[]),
            Decision::Run { writes: true }
        );
        for f in ["replace", "remove"] {
            assert_eq!(
                decide(import, &given(&["write", f]), &[]),
                Decision::Run { writes: true },
                "{f}"
            );
        }
    }

    /// GitHub issue 101: a command that would run a theme's kept scripts
    /// runs none without --run-scripts (check a read, build a write), and
    /// with the flag is a write (decision 12 of #170: no yes). No element
    /// command is ruled a read that runs a program.
    #[test]
    fn an_elements_scripts_run_as_a_write() {
        let check = row("theme element check").unwrap();
        let build = row("theme element build").unwrap();
        assert_eq!(check.rule, Rule::Write);
        assert_eq!(build.rule, Rule::Write);
        for flags in [&[][..], &["strict"], &["no-build"], &["only"]] {
            assert_eq!(
                decide(check, &given(flags), &[]),
                Decision::Run { writes: false },
                "{flags:?}"
            );
            assert!(!check.rule.words().is_empty());
        }
        for flags in [&[][..], &["write"]] {
            assert_eq!(
                decide(build, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        for flags in [&["run-scripts"][..], &["run-scripts", "strict"]] {
            assert_eq!(
                decide(check, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        for flags in [&["run-scripts"][..], &["run-scripts", "write"]] {
            assert_eq!(
                decide(build, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        assert_eq!(check.rule.kind(), "write");
        // An item's paid calls are ruled as a pose's: a yes to spend,
        // none for a dry run.
        let generate = row("theme element generate").unwrap();
        assert_eq!(generate.rule, row("theme generate").unwrap().rule);
        assert_eq!(generate.rule, Rule::Ask(Ask::Spend, DRY_RUN));
        for flags in [&[][..], &["yes"], &["models"], &["count"]] {
            assert_eq!(
                decide(generate, &given(flags), &[]),
                Decision::NeedsYes(Ask::Spend),
                "{flags:?}"
            );
        }
        assert_eq!(
            decide(generate, &given(&["dry-run"]), &[]),
            Decision::Run { writes: false }
        );
        // An approval is a plain write, as a build's is.
        let approve = row("theme element approve").unwrap();
        for flags in [&[][..], &["write"], &["candidate"]] {
            assert_eq!(
                decide(approve, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        // The candidates' rebuild writes beside the candidates in the
        // games checkout, so the command is a plain write as an
        // approval is, whatever its flags; it never asks.
        let candidates = row("theme element candidates").unwrap();
        assert_eq!(candidates.rule, approve.rule);
        for flags in [&[][..], &["rebuild"], &["rebuild", "write"]] {
            assert_eq!(
                decide(candidates, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        // An adopt from a plan file is the write the plain form is, with
        // and without --write: its row has no rule by flag.
        let adopt = row("theme element adopt").unwrap();
        for flags in [&[][..], &["write"], &["plan"], &["plan", "write"]] {
            assert_eq!(
                decide(adopt, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        // Keeping a picture as shipped writes a verdict whose judge is
        // the person: with --write a write, by ids and by a plan; without
        // it the call writes nothing and runs at once as a read.
        let keep = row("theme element keep").unwrap();
        assert_eq!(keep.rule, Rule::Write);
        for flags in [
            &["write"][..],
            &["why", "write"],
            &["plan", "why", "by", "at", "write"],
        ] {
            assert_eq!(
                decide(keep, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        for flags in [&[][..], &["why"], &["plan"], &["plan", "why", "by", "at"]] {
            assert_eq!(
                decide(keep, &given(flags), &[]),
                Decision::Run { writes: false },
                "{flags:?}"
            );
        }
        // Naming a pose's new pick in records changes a line of a file
        // that is there: with --write a write, and without it the call
        // lists and runs at once as a read.
        let repoint = row("theme element repoint").unwrap();
        for flags in [&["write"][..], &["src", "write"]] {
            assert_eq!(
                decide(repoint, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        for flags in [&[][..], &["src", "theme-dir"]] {
            assert_eq!(
                decide(repoint, &given(flags), &[]),
                Decision::Run { writes: false },
                "{flags:?}"
            );
        }
        // Moving the home's run into the source: a list without --write,
        // which runs at once as a read, and with it a write.
        let land = row("theme pose move").unwrap();
        assert_eq!(land.rule, Rule::Write);
        assert!(WRITES_WITH.contains(&("theme pose move", &["write"][..])));
        assert_eq!(
            decide(land, &given(&[]), &[]),
            Decision::Run { writes: false }
        );
        assert_eq!(
            decide(land, &given(&["src"]), &[]),
            Decision::Run { writes: false }
        );
        assert!(matches!(
            decide(land, &given(&["write"]), &[]),
            Decision::Run { writes: true }
        ));
        // The same for the decision that a pose's approved picture
        // stays, written or taken back.
        let pose_keep = row("theme pose keep").unwrap();
        assert_eq!(pose_keep.rule, Rule::Write);
        for flags in [
            &["why", "write"][..],
            &["why", "by", "date", "write"],
            &["remove", "write"],
        ] {
            assert_eq!(
                decide(pose_keep, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        for flags in [&[][..], &["why"], &["why", "by", "date"], &["remove"]] {
            assert_eq!(
                decide(pose_keep, &given(flags), &[]),
                Decision::Run { writes: false },
                "{flags:?}"
            );
        }
        // Entering the owner's approvals of poses is the same kind of
        // verdict, a write with --land and --commit or without; its dry
        // run is a read.
        let pose_approve = row("theme pose approve").unwrap();
        assert_eq!(pose_approve.rule, Rule::Write);
        for flags in [&[][..], &["land"], &["land", "commit"]] {
            assert_eq!(
                decide(pose_approve, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        assert_eq!(
            decide(pose_approve, &given(&["land", "dry-run"]), &[]),
            Decision::Run { writes: false }
        );
        // Taking an approval off is the same kind of decision.
        let pose_unapprove = row("theme pose unapprove").unwrap();
        assert_eq!(pose_unapprove.rule, Rule::Write);
        for flags in [&[][..], &["land"], &["land", "commit"]] {
            assert_eq!(
                decide(pose_unapprove, &given(flags), &[]),
                Decision::Run { writes: true },
                "{flags:?}"
            );
        }
        assert_eq!(
            decide(pose_unapprove, &given(&["dry-run"]), &[]),
            Decision::Run { writes: false }
        );
        // The other element commands start no process.
        for (p, rule) in [
            ("theme element approve", Rule::Write),
            ("theme element candidates", Rule::Write),
            ("theme element adopt", Rule::Write),
            ("theme element new", Rule::Write),
            ("theme element grow", Rule::Write),
            ("theme element nudge", Rule::Write),
            ("theme element show", Rule::Read),
        ] {
            assert_eq!(row(p).unwrap().rule, rule, "{p}");
        }
    }

    /// GitHub issue 116: the catalogue reads, whatever filters it is
    /// given, and no argument of its own makes it anything else.
    #[test]
    fn the_catalogue_is_a_read() {
        let c = row("theme catalogue").unwrap();
        assert_eq!(c.rule, Rule::Read);
        for flags in [&[][..], &["stale"], &["class", "state", "group-by", "run"]] {
            assert_eq!(
                decide(c, &given(flags), &[]),
                Decision::Run { writes: false },
                "{flags:?}"
            );
        }
    }

    #[test]
    fn paid_clip_agents_need_a_yes() {
        let bg = row("capture background").unwrap();
        let vals = |n: &str| vec![("agents".to_owned(), n.to_owned())];
        assert_eq!(decide(bg, &given(&[]), &[]), Decision::Run { writes: true });
        assert_eq!(
            decide(bg, &given(&["agents"]), &vals("0")),
            Decision::Run { writes: true }
        );
        assert_eq!(
            decide(bg, &given(&["agents"]), &vals("2")),
            Decision::NeedsYes(Ask::Spend)
        );
    }

    #[test]
    fn servers_are_refused_and_name_what_to_use() {
        for p in [
            "serve",
            "mcp",
            "host serve",
            "registry serve",
            "mechanic start",
            "mechanic watch",
            "mechanic wait",
        ] {
            assert!(
                matches!(
                    decide(row(p).unwrap(), &given(&[]), &[]),
                    Decision::Refused(_)
                ),
                "{p}"
            );
        }
        let events = row("watch events").unwrap();
        assert_eq!(
            decide(events, &given(&[]), &[]),
            Decision::Run { writes: false }
        );
        let Decision::Refused(why) = decide(events, &given(&["follow"]), &[]) else {
            panic!("--follow runs until stopped")
        };
        assert!(why.contains("watch_events"), "{why}");
    }

    #[test]
    fn hosting_your_own_asks_before_each_write_to_the_outside_world() {
        // host_your_own's road (docs/host-your-own.md): host reads, and every
        // command that publishes to the person's registry asks first; a dry
        // run on a git: target writes the checkout and asks nothing.
        let host = row("registry host").unwrap();
        assert_eq!(host.rule, Rule::Read);
        let dir = [("dir".to_owned(), "/home/acme/acme-registry".to_owned())];
        assert_eq!(
            decide(host, &given(&["dir", "theme"]), &dir),
            Decision::Run { writes: false }
        );
        let git = [(
            "target".to_owned(),
            "git:/home/acme/acme-registry".to_owned(),
        )];
        for p in [
            "registry init",
            "registry grant",
            "registry publish",
            "registry reindex",
        ] {
            assert_eq!(
                decide(row(p).unwrap(), &given(&["dry-run"]), &git),
                Decision::Run { writes: true },
                "{p} on a git: target"
            );
        }
    }

    #[test]
    fn the_person_s_ports_and_published_targets() {
        let read = row("env").unwrap();
        let port = [("port".to_owned(), "7720".to_owned())];
        assert!(matches!(
            decide(read, &given(&["port"]), &port),
            Decision::Refused(_)
        ));
        let git = [("target".to_owned(), "git:../registry".to_owned())];
        assert_eq!(
            decide(row("registry init").unwrap(), &given(&["target"]), &git),
            Decision::Run { writes: true }
        );
    }

    #[test]
    fn laya_is_only_for_the_calls_that_may_start_it() {
        let say = row("mechanic say").unwrap();
        assert!(!may_start_laya(say, &given(&[])));
        assert!(may_start_laya(say, &given(&["judge"])));
        let triage = row("mechanic triage").unwrap();
        assert!(may_start_laya(triage, &given(&[])));
        assert!(!may_start_laya(triage, &given(&["dry-run"])));
        assert!(!may_start_laya(row("farm").unwrap(), &given(&[])));
    }

    #[test]
    fn explaining_a_spot_runs_freely() {
        // A person's "what is this?" on the page: the agent answers it at
        // once, with nothing written but the home's caches.
        let r = row("element explain").unwrap();
        assert_eq!(r.rule, Rule::Read);
        assert_eq!(
            decide(r, &given(&["run", "clip", "frame", "at"]), &[]),
            Decision::Run { writes: false }
        );
    }

    #[test]
    fn an_unknown_command_fails_safe() {
        for (path, help) in [
            ("theme push", "Push a theme"),
            ("model upload", "Upload it"),
            ("art generate", "Make art"),
            ("page serve", "Serve the page"),
        ] {
            let row = row_or_guess(path, help);
            assert!(
                !matches!(row.rule, Rule::Read | Rule::Write),
                "{path} must need a yes or be refused, got {:?}",
                row.rule
            );
            assert_eq!(row.road, Road::Developer);
        }
        assert_eq!(row_or_guess("model look", "Show it").rule, Rule::Write);
        // Only a paid call and a publish ask: a download or a landing is a
        // write.
        assert_eq!(
            row_or_guess("roms fetch-all", "Download every ROM").rule,
            Rule::Write
        );
        assert_eq!(row_or_guess("tool land", "Land a patch").rule, Rule::Write);
    }

    #[test]
    fn a_level_is_read_freely_and_edited_as_a_write_to_the_copy() {
        for p in ["level list", "level show", "level render", "level verify"] {
            let r = row(p).unwrap();
            assert_eq!(r.road, Road::Journey, "{p}");
            assert_eq!(
                decide(r, &given(&[]), &[]),
                Decision::Run { writes: false },
                "{p}"
            );
        }
        for p in ["level edit", "level undo"] {
            let r = row(p).unwrap();
            assert_eq!(r.road, Road::Journey, "{p}");
            assert_eq!(
                decide(r, &given(&[]), &[]),
                Decision::Run { writes: true },
                "{p}"
            );
        }
        // A copy in git or a bucket would publish: that needs a yes.
        let git = [("game".to_owned(), "git:../games".to_owned())];
        assert_eq!(
            decide(row("level edit").unwrap(), &given(&["game"]), &git),
            Decision::Run { writes: true }
        );
        // The person's own ports stay theirs, even for a read.
        let port = [("port".to_owned(), "7710".to_owned())];
        assert!(matches!(
            decide(row("level render").unwrap(), &given(&["port"]), &port),
            Decision::Refused(_)
        ));
    }

    #[test]
    fn a_star_step_runs_any_plain_write_but_no_landing() {
        let open = [
            json!({"id": "s444444444444", "who": "agent", "subject": "g", "says": "Work on a row.", "commands": ["registry publish", "*"]}),
        ];
        let st = Steps {
            cited: Some("s444444444444"),
            open: &open,
            ..Steps::default()
        };
        let w = Decision::Run { writes: true };
        assert_eq!(decide_step(w.clone(), "picture", &st), w);
        let land = Decision::NeedsYes(Ask::Publish);
        assert_eq!(decide_step(land.clone(), "registry publish", &st), land);
        assert!(matches!(
            decide_step(land, "tool release", &st),
            Decision::Refused(_)
        ));
    }

    #[test]
    fn a_write_runs_only_as_an_open_step_that_runs_its_command() {
        let open = [
            json!({"id": "s111111111111", "who": "agent", "subject": "g", "says": "Add the clips.", "commands": ["corpus import"]}),
            json!({"id": "s222222222222", "who": "person", "subject": "g", "says": "Press YES.", "commands": []}),
        ];
        let held = [
            json!({"id": "s333333333333", "who": "agent", "subject": "h", "says": "Fix it.", "commands": ["mechanic say"]}),
        ];
        let w = Decision::Run { writes: true };
        let st = |cited| Steps {
            cited,
            open: &open,
            held: &held,
            ..Steps::default()
        };
        // Reads are free, with or without a step.
        let read = Decision::Run { writes: false };
        assert_eq!(decide_step(read.clone(), "progress", &st(None)), read);
        // No step: refused, naming the open steps and the one that runs it.
        let Decision::Refused(why) = decide_step(w.clone(), "corpus import", &st(None)) else {
            panic!("a write with no step runs")
        };
        assert!(why.contains("call again with step set to"), "{why}");
        assert!(
            why.contains("s111111111111 (agent, g): Add the clips, runs corpus import"),
            "{why}"
        );
        // The step that runs it: as decided.
        assert_eq!(
            decide_step(w.clone(), "corpus import", &st(Some("s111111111111"))),
            w
        );
        assert_eq!(
            decide_step(
                Decision::Run { writes: true },
                "corpus import",
                &st(Some("s111111111111"))
            ),
            Decision::Run { writes: true }
        );
        // A step that runs something else, or one not open.
        assert!(matches!(
            decide_step(w.clone(), "corpus import", &st(Some("s222222222222"))),
            Decision::Refused(r) if r.contains("doesn't run gp corpus import")
        ));
        assert!(matches!(
            decide_step(w.clone(), "corpus import", &st(Some("s999999999999"))),
            Decision::Refused(r) if r.contains("isn't open now")
        ));
        // A publish needs its step too; a live worker's step still counts.
        assert!(matches!(
            decide_step(
                Decision::NeedsYes(Ask::Publish),
                "registry publish",
                &st(None)
            ),
            Decision::Refused(_)
        ));
        assert_eq!(
            decide_step(w.clone(), "mechanic say", &st(Some("s333333333333"))),
            w
        );
        // A worker's gp may cite no step but its own, and cites it unasked.
        let bound = Steps {
            bound: Some("s111111111111"),
            ..st(None)
        };
        assert_eq!(decide_step(w.clone(), "corpus import", &bound), w);
        let other = Steps {
            cited: Some("s333333333333"),
            ..bound
        };
        assert!(matches!(
            decide_step(w.clone(), "mechanic say", &other),
            Decision::Refused(r) if r.contains("started for step s111111111111")
        ));
    }

    #[test]
    fn a_halted_loop_runs_no_step_but_lets_a_worker_finish_its_writes() {
        let open = [
            json!({"id": "s111111111111", "who": "agent", "subject": "g", "says": "Add.", "commands": ["corpus import"]}),
        ];
        let held = [
            json!({"id": "s333333333333", "who": "agent", "subject": "h", "says": "Fix.", "commands": ["mechanic say", "registry publish"]}),
        ];
        let st = |cited| Steps {
            cited,
            open: &open,
            held: &held,
            halted: Some("step s111111111111 was marked wrong: it adds the wrong clips"),
            bound: None,
        };
        let w = Decision::Run { writes: true };
        assert!(matches!(
            decide_step(w.clone(), "corpus import", &st(Some("s111111111111"))),
            Decision::Refused(r) if r.starts_with("the loop is halted: step s111111111111 was marked wrong")
        ));
        assert_eq!(
            decide_step(w.clone(), "mechanic say", &st(Some("s333333333333"))),
            w
        );
        assert!(matches!(
            decide_step(Decision::NeedsYes(Ask::Publish), "registry publish", &st(Some("s333333333333"))),
            Decision::Refused(r) if r.contains("Nothing spends or publishes")
        ));
    }
}
