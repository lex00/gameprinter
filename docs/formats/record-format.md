# The format line of gp's records

Every record gp reads and writes says what it is and which version of that, in a format line: `format = "KIND N"` as the first line of a TOML record, and `"format":"KIND N"` as the first field of a JSON record or of each line of a JSON-lines file. The kinds and their versions are in one place, `gp_theme::record_format` (crates/gp-theme/src/record_format.rs).

| Kind | Version | Where |
|---|---|---|
| `gp-pose` | 2 | A pose's record, `pose-run/poses/CELL.toml` (or the home's run folder): version 2 is the one [picture record](picture.md), version 1 the pose record before it |
| `gp-pose-candidate` | 1 | Each line of a pose's candidates, `poses/CELL.candidates.jsonl` |
| `gp-element` | 2 | An element's record, `GAME/themes/THEME-src/elements/ID.toml`: version 2 is the one [picture record](picture.md), version 1 the [element record](element.md) |
| `gp-element-candidate` | 1 | Each line of an element's candidates, `elements/ID.candidates.jsonl` |
| `gp-ledger` | 1 | Each line of a run's ledger of paid calls, `ledger.jsonl` and its parts `ledger-*.jsonl` |
| `gp-card` | 1 | A card (an ask), `$GP_HOME/work/asks/ID.json`: a yes card, or a row's question (`of` `question`, gp_mcp::asks::question) |
| `gp-row` | 1 | Each row of a game's quest log, `$GP_HOME/mechanics/GAME/queue.json` |
| `gp-actor` | 2 | An actor's record, `GAME/themes/THEME-src/actors/NAME.toml` ([actor.md](actor.md)): version 2 is the actor in the game's terms ([format-v1.md](format-v1.md)), version 1 the actor by the board's sprites |
| `gp-behaviour` | 1 | A behaviour's record, `GAME/themes/THEME-src/behaviours/NAME.toml` ([behaviour.md](behaviour.md)) |
| `gp-theme` | 1 | A theme's settings, `GAME/themes/THEME-src/theme.toml` ([picture.md](picture.md)), with its build plan in `[build]` ([theme-build.md](theme-build.md)) |
| `gp-room` | 2 | A room's record, `GAME/themes/THEME-src/rooms/NAME.toml` ([room.md](room.md)): version 2 is a room of pieces with places ([format-v1.md](format-v1.md)), version 1 the room's copied lines |
| `gp-view` | 4 | A view's record, `GAME/themes/THEME-src/views/NAME.toml` ([format-v1.md](format-v1.md)): version 2 is a view that places what it draws, version 3 one whose camera moves and turns, version 4 one whose lanes come out from a centre, and a flat view is written as version 1 |
| `gp-line-layer` | 3 | A per-line layer's record, `GAME/themes/THEME-src/line-layers/NAME.toml` ([format-v1.md](format-v1.md)): version 2 is a plane a camera sees, version 3 one that turns, and one with keys is written as version 1 |
| `gp-data` | 2 | A game's data layer for one set, `GAME/data/SET.toml` ([format-v1.md](format-v1.md)): version 2 says places, and one that says none is written as version 1 |
| `gp-sound` | 1 | A sound's record, `GAME/themes/THEME-src/sounds/ID.toml`: the picture record's shape for a sound (a prompt, derived or adopted source with model, model version and seed; trim, gain and fade steps; outputs with their length and hash; an approval). The format alone: no command writes one yet (GitHub issue 179) |
| `gp-verdict` | 1 | Each line of a theme's verdicts, `GAME/themes/THEME-src/verdicts.jsonl`, and of a game's locked looks, `GAME/verdicts.jsonl` ([verdict.md](verdict.md)) |

## Reading

A record with no format line is version 1 of its kind, so a file written before the line reads as it did. A record whose line names another kind, a version this gp does not read (0, or past the newest it knows) or anything that is not `KIND N` is refused, with what it says: `its format is "gp-pose 7", a version this gp does not read (it reads gp-pose 1 to 1): a newer gp wrote it`. A refused record is never read as something it is not. Where the reader gives no reason (a list of poses, the open cards), it is left out and the refusal is said on stderr.

The line is taken out before the rest is read, so a record type that refuses unknown fields reads a record with it.

## Writing

gp writes the line on every record it writes, so an old record gets it the next time it is written.

## Moving a theme on

`gp theme migrate GAME THEME` takes every record file of a theme (GAME/themes/THEME and GAME/themes/THEME-src in the games checkout) one version on. Today that is from version 1 with no line to version 1 with it: the line is put first and no other byte changes. Without `--write` it lists what it would change and writes nothing. A file with a record this gp refuses is named and left as it is, and the exit is 1. A line of a JSON-lines file that does not parse (two lines run together by a run cut off while it wrote) is no record: it is left as it is and named.

A later version of a kind is one more number in `record_format` and one step in its `migrate_text`.

## The check


