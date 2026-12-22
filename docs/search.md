# Search

`gp search` says in one call whether gp has a thing and how to reach it (GitHub issues 216 and 344). The MCP tool `search` is the same search. Ask it before you say gp can't do something, and before you build or file one.

```sh
gp search turn a sprite
```

Each hit gives:

| Field | What it is |
|---|---|
| `id`, `kind`, `path`, `title` | The record and where it is |
| `passage` | The part of its text that holds the words, whole sentences up to about 360 characters |
| `covers` | How much of what was asked the title and passage hold, 0 to 1. A low one shares a word and is about something else |
| `use` | How to reach it: the `command`, `tool` or `skill`, with `when` it is used (its own first sentence), and `written`, the command as the page writes it with its arguments. A doc section gives the commands and tools it names, up to three; a row or an issue, the command that reads it. Empty when the section names none |

```sh
gp search pose approve --kind command
gp search "host your own" --limit 5
gp --json search hop lands short --kind row --kind issue
```

`--kind` keeps one kind (give it again for more), `--limit` caps the hits (10 by default). The words may use the query syntax: `"exact words"`, `title:pose`, `+must -not`. Words are stemmed, so "rising" finds "rises".

Plain words are weighed by meaning. A rare word counts more than a common one, words that name nothing ("can", "please", "the") count nothing, and "no ROM" is read as the two words together. A record that holds more of what was asked, best in one sentence and better still in its first, comes before one that repeats a word of it. With no `--kind`, what gp has (docs, guides, skills, commands, tools) comes before the rows, issues and pictures that share its words, and research reports after the docs. So a section is found when its heading and first sentence say what it does in the words a person would ask with.

## What it searches

| Kind | Id | From |
|---|---|---|
| `doc` | `doc:docs/web.md#analytics` | Each `##`, `###` and `####` section of the checkout's `docs/`, the site's pages, AGENTS.md and README.md |
| `guide` | `guide:docs/guides/NAME.md#section` | Each section of `docs/guides/`, when there are guides (the research report on skills moves the skills there) |
| `skill` | `skill:skills/NAME/SKILL.md#section` | Each section of `skills/*/SKILL.md`, else the skills this gp carries |
| `command` | `command:theme pose make` | Each gp command's help and arguments, from gp's own commands |
| `tool` | `tool:model_edit` | Each named tool of gp's MCP server: its description and its arguments |
| `row` | `row:GAME/ROW` | Each row of every quest log and its archive (`$GP_HOME/mechanics/*/queue.json`, `archive.json`) |
| `issue` | `issue:216` | gameprinter's GitHub issues, from the cache `gp index rebuild --issues` fills |
| `picture` | `picture:GAME/THEME-src/poses/A01` | Each picture record's prompts (a pose's or element's TOML) in the games checkout's `GAME/themes/*-src/` and the home's `work/theme-runs/GAME/THEME/` |
| `verdict` | `verdict:LABEL/FILE#LINE` | Each line of a `.jsonl` record with words or a reason: a verdict's `words`, a refusal's `reason` |

The issues are read with `gh` only when asked (`gp index rebuild --issues`), and by the hook before an issue is filed on gp's repo when the cache is over an hour old; a search and a test never call GitHub.

## The hooks that ask it

An agent forgets to search, so two hooks of `gp loop hook` do it for the agent (`crates/gp-cli/src/ask_first.rs`; [the plugin](plugin.md#the-hooks), and [the other agents](mcp.md#hooks-for-the-other-agents)).

- On each of the person's prompts, each of its first eight sentences is searched among what gp has. The best three hits that are about it go to the agent with the prompt. A hit is about a sentence when its title and passage hold half of it with two of its words, a third with three, or all of a question that names gp. Otherwise the hook says nothing. It reads the index as it is; the session's start brings it up to date.
- Before an issue is filed on gp's repo, the title is searched among what gp has and among the open and closed issues. The first try is refused with what was found, and the same call again goes through.

Measured on 2026-12-22 on the owner's machine in Moss Hop's checkout (`templates/mosshop`), with a build of the published profile, through the plugin's launcher, 20 runs each: a one-line prompt took 28 ms at the median (32 ms at most), one that matches nothing 35 ms, and one of a dozen sentences 82 ms. The hook before an issue took 5.2 s the first time, most of it `gh` reading the issues, and 0.05 s when the same call was made again.

## The index is derived

The search reads a Tantivy index (crate `gp-search`). Every index gp keeps follows one rule:

1. It is built only from files. `gp_search::rebuild` is the only code that writes one: `gp index rebuild`, and `gp search` when the index is missing or stale.
2. It lives under the home, at `$GP_HOME/work/index/search/`, never in a repo.
3. It is keyed by the hash of what it was built from (its `derived.json` holds the key). An index whose key isn't the files' key now is stale and is built again.
4. It is never the only copy of anything. Deleting its folder loses nothing: a rebuild from the same files gives the same answers (a test holds it).

No SQLite (decision 14 of #170). `gp index status` says whether the index is fresh, stale or missing, and `gp loop health` has a line on it (a NOTE when stale, no problem).

## Rows filed through gp

`gp mechanic propose` checks a new row against the index first. The rows and issues it finds for the row's words come back as `likely_duplicates`, and the printed line names them. It is a note, never a refusal. The check reads the index as it is and rebuilds nothing, so a row filed since the last build is found by the quest log's own check of rows that name the same code (`near`).

## Size and time

Measured on 2026-12-17 on the owner's machine (a debug build of gp, the gameprinter checkout, the games checkout and the home's quest logs and theme runs): 4205 entries before the tools were added, most of them doc sections (1479), rows (1057) and picture records (970). The counts move with the files and with gp's commands: `gp index rebuild` and `gp index status` print what an index holds, by kind. The index took 3.0 MB (5.9 MB since it keeps the text the passages are cut from). Reading the files takes 1.0 s and building the index 2.4 s. Checking whether it is fresh reads the files again, about 1 s, which `gp search` and `gp loop health` pay on every run. Filling the issue cache with `gh` took 11 s more.
