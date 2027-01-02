# Stores

Every place gp keeps a file to read again later is a store. Each one here has a writer and a reader. A store nothing reads is deleted with the code that writes it (GitHub issue 213, phase 5 of issue 170), and a test holds the deleted ones out of the code (`repo_checks::no_code_names_a_deleted_store`).

Paths: GAME is a game's folder in the games checkout, THEME a theme's name, RUN a theme's pose run, `$GP_HOME` gp's home (`~/.gameprinter`). A command named as a writer or reader is the gp command; a module is under `crates/`.

## A theme's records, in the games repo

| Store | Writer | Reader |
|---|---|---|
| `GAME/themes/THEME-src/pose-run/` (`poses/CELL.toml`, `CELL.candidates.jsonl`, `CELL.refs.json`, `prompts/`, `style/`, `sheets/`, the ledgers): the pose run | `gp theme generate`, `gp theme pose` (make, approve, unapprove, edit), the pose editor (gp serve's `/api/poses`), `gp_mcp::pose` and `gp_mcp::layers` | The same, `gp theme catalogue`, the theme ladder (`gp progress GAME/THEME`), `gp theme pending`, `gp theme fit` |
| `GAME/themes/THEME-src/verdicts.jsonl`: every approval-like fact (issue 209) | `gp theme verdict give`, `gp theme pose approve` and `unapprove`, `gp theme pending say`, the pending page | `gp theme pending`, the theme ladder, the pending page (`mechanic/pending.rs`) |
| `GAME/themes/THEME-src/elements/ID.toml` and `ID.candidates.jsonl`: a picture that is no pose's | `gp theme element` (new, adopt, keep, generate) | `gp theme element check`, `gp theme catalogue`, `gp theme pending`, `gp theme picture regenerate` |
| `GAME/themes/THEME-src/elements/proved/ID.jsonl`: a script record's proof | `gp theme element check --run-scripts` | `gp theme catalogue`, `gp progress GAME/THEME` |
| `GAME/themes/THEME-src/moves/ACTOR.toml`: the moves one character does, and what each clip is shown for (issue 444) | `gp theme actor moves` (add, drop, defaults, routine-make) | `gp theme actor moves` (status, make, recut, joins, beside, routine) |
| `GAME/themes/THEME-src/actors/NAME.toml`: a theme's actors (issue 169) | `gp theme actor import --write` | `gp theme actor check`, `gp theme build` |
| `GAME/themes/THEME-src/rooms/NAME.toml`: a theme's rooms | `gp theme build` | `gp theme build` |
| `GAME/themes/THEME/`: the built package (`theme/look.txt`, `art.txt`, its pictures) | `gp theme build`, `gp theme fit`, `gp theme look stage` | The page's lift, `gp theme look check`, `gp theme look play`, `gp registry publish` |

## The home

| Store | Writer | Reader |
|---|---|---|
| `$GP_HOME/work/theme-runs/GAME/THEME/`: a pose run's pictures, and the whole run for a theme with no source folder | `gp theme generate`, `gp theme pose`, the pose editor | The same, `gp theme picture` |
| `$GP_HOME/work/theme-runs/GAME/THEME/poses/CELL/raw/SHA.png`: a picture as the model returned it, before gp's snap, and each whole result of a region edit (issues 181, 493) | `gp theme generate`, `gp theme pose edit` | The pose workspace's raw toggle, `candidate_show`, `gp theme pose edit --result` |
| `$GP_HOME/moves/NAME/`: the move library, one folder a move, and its ledger (issue 379) | `gp move` (add, trim, rig, measure, set) | `gp move` (list, show, sheet, routine), `gp theme pose clip --move`, `gp theme actor moves` |
| `$GP_HOME/work/picture-edits/GAME/THEME/ID-SHA/`: a candidate edited by hand | `gp theme picture edit` | `gp theme picture edited`, the pose editor |
| `$GP_HOME/work/regenerate/GAME/THEME/ID/`: a picture made again, old beside new | `gp theme picture regenerate` | The person, before anything is kept |
| `$GP_HOME/work/proposals/sounds/ID/`: a sound change the agent proposes | `sound_edit`, `gp theme sound propose` | The page's sound card (`/api/sounds`), `gp theme sound list`, `next` |
| `$GP_HOME/work/proposals/sprites/COPY-SEQ.json`: the person's answer to a sprite edit | The page's sprite card (`/api/sprites`), `gp assets proposal` | `assets_history`, `next` |
| `$GP_HOME/work/journeys/`: a copy's journey | `gp game new --empty`, the first screen (`/start/`, `serve/journeys.rs`) | The first screen (`mechanic/journeys/`), `next`, `gp loop steps` |
| `$GP_HOME/work/asks/ID.json`: a call that waits for the person's yes | `gp_run` | The page's ask cards (`/api/asks`), `next`, gp serve's runner |
| `$GP_HOME/claims/`: a writer's claim on an asset (issue 215) | `crate::claims`: a loop worker, a session working a row by hand | The same, `gp loop health` |
| `$GP_HOME/work/index/search/`: the search index (issue 216) | `gp index` | `gp search` |
| `$GP_HOME/bin/published.jsonl`: each published build | `gp self publish` | `gp loop health`, gp serve's move onto a new build |
| `$GP_HOME/work/serve/serve.json`: the running gp serve | gp serve | `gp_run`, `gp loop health`, the agent's tools |
| `$GP_HOME/mechanics/tools/queue.json`: the tools quest log | `gp mechanic` (`mechanic/session.rs`, `update_queue`), the loop's trouble rows (`trouble.rs`) | `gp loop`, `next`, the loop's page |
| `$GP_HOME/mechanics/GAME/queue.json`: a game's quest log | The same | `gp loop`, `next`, the loop's page, `gp_mcp::iterating` |
| `$GP_HOME/sealed/GAME/`: a game's sealed clips | `gp corpus import` | `gp corpus score`, `gp clip check` |
| `$GP_HOME/work/assets/SOURCE/`: assets lifted from a ROM | `gp assets lift` | Every command that draws a game |

## Deleted

| Store | What wrote it | Deleted |
|---|---|---|
| `$GP_HOME/work/proposals/pictures/ID/`: a picture proposed for the person's own theme copy | `gp theme picture propose`, `list`, `accept`, `reject`, `undo`, the page's picture card (`/api/pictures`) | Issue 213, decision 11 of issue 170: `gp theme picture` is now the picture record's group (`regenerate`, `nudge`, `upload`, `edit`, `edited`, `mark`) |
| `$GP_HOME/work/theme-steps/ID.json`: the hand steps of enhancing a sprite | `gp theme steps start`, `run` | Issue 213 |
| `RUN/characters/NAME/state.json`: a character's flow | `gp theme character`, `gp theme cast` | Issue 213 |
| `RUN/scenery/`: the scenery flow's plan and state | `gp theme scenery` | Issue 213 |
| `cast.toml`: a cast plan | read by `gp theme cast --plan` and `gp theme character --plan` | Issue 213 |
| `RUN/poses/characters/NAME.toml`: a character's shared words, before the prompt layers | The pose editor's character routes (`/api/poses/characters/NAME`, `/api/poses/CELL/line`) | Issue 213: a character's words are its prompt layer, `prompts/characters/NAME.toml` |
| `$GP_HOME/dk-publish.json` | No code; a file left in the home | Issue 213: retired from the home |
| `themes/index/GAME.toml` in the games checkout, its copy `index/themes/GAME.toml` on a package mirror, and the package store `$GP_STORE` (`blobs/`, `packages/`) beside the evidence store | `gp theme publish`, `gp theme recheck` without `--registry`; read by `gp theme list`, `gp theme fetch`, the web preview's catalogue and `gp_present::catalogue` | Issue 165: no checkout or home held one. A theme is listed in its registry's by-game list, where `gp theme recheck --registry` records a recheck |
