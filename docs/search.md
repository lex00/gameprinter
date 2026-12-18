# Search

`gp search` finds the command, the doc section, the quest-log row or issue, or the picture record for a task with one query (GitHub issue 216). The MCP tool `search` is the same search. Each hit is a record id and a path, never a copy of the text: read the file the path names.

```sh
gp search pose approve --kind command
gp search "host your own" --limit 5
gp --json search hop lands short --kind row --kind issue
```

`--kind` keeps one kind (give it again for more), `--limit` caps the hits (10 by default). The words may use the query syntax: `"exact words"`, `title:pose`, `+must -not`. Words are stemmed, so "rising" finds "rises".

## What it searches

| Kind | Id | From |
|---|---|---|
| `doc` | `doc:docs/web.md#analytics` | Each `##` and `###` section of the checkout's `docs/`, the site's pages, AGENTS.md and README.md |
| `guide` | `guide:docs/guides/NAME.md#section` | Each section of `docs/guides/`, when there are guides (the research report on skills moves the skills there) |
| `skill` | `skill:skills/NAME/SKILL.md#section` | Each section of `skills/*/SKILL.md`, else the skills this gp carries |
| `command` | `command:theme pose make` | Each gp command's help and arguments, from gp's own commands |
| `row` | `row:GAME/ROW` | Each row of every quest log and its archive (`$GP_HOME/mechanics/*/queue.json`, `archive.json`) |
| `issue` | `issue:216` | gameprinter's GitHub issues, from the cache `gp index rebuild --issues` fills |
| `picture` | `picture:GAME/THEME-src/poses/A01` | Each picture record's prompts (a pose's or element's TOML) in the games checkout's `GAME/themes/*-src/` and the home's `work/theme-runs/GAME/THEME/` |
| `verdict` | `verdict:LABEL/FILE#LINE` | Each line of a `.jsonl` record with words or a reason: a verdict's `words`, a refusal's `reason` |

The issues are read with `gh` only when asked (`gp index rebuild --issues`); a search and a test never call GitHub.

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

Measured on 2026-12-17 on the owner's machine (a debug build of gp, the gameprinter checkout, the games checkout and the home's quest logs and theme runs): 4205 entries, most of them doc sections (1479), rows (1057) and picture records (970). The counts move with the files and with gp's commands: `gp index rebuild` and `gp index status` print what an index holds, by kind. The index took 3.0 MB. Reading the files takes 1.0 s and building the index 2.4 s. Checking whether it is fresh reads the files again, about 1 s, which `gp search` and `gp loop health` pay on every run. Filling the issue cache with `gh` took 11 s more.
