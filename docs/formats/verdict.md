# Verdicts

Every approval-like fact of a theme is one verdict (GitHub issue 209): an approval, a keep, a refusal, a send-back, a locked look and an approval taken off. A verdict is the person's or a check's, on one asset at one version by its hash. The type is `gp_theme_records::verdict` (crates/gp-theme-records/src/verdict.rs).

A theme's verdicts are the lines of `GAME/themes/THEME-src/verdicts.jsonl` in the games repo, only ever added to. A game's locked looks (`gp mechanic approve`) are lines of `GAME/verdicts.jsonl`. Each line has its format first (`gp-verdict 1`, [record-format.md](record-format.md)):

```json
{"format":"gp-verdict 1","what":{"asset":"pose/FL01","sha256":"<64 hex>"},"kind":"approve","by":"owner","given":"page","at":"2026-12-05","at_ms":1796760100000,"round":2}
```

| Field | What |
|---|---|
| `what.asset` | `pose/CELL`, `element/ID`, `look/ROW` (a game's locked look), `behaviour/ACTOR/NAME` (approved by the person after its clip), `theme` (the theme as played) or `file/PATH` (a file of the theme) |
| `what.sha256` | The version judged: a pose's picture, an element's candidate (or the hash of its approved outputs), the theme's art.txt, a file |
| `kind` | `approve`, `keep`, `refuse`, `request_changes` (SEND BACK), `lock` or `unlock` |
| `reason` | Why, in the judge's words. A refusal and a send-back always have one |
| `by` | The judge: `owner` (the person: a decision recorded as theirs), `agent`, or `check:NAME` |
| `given` | Where it was said: `page`, `editor`, `chat`, `record` (read from a record's table by the migration), `test` (a refusal a test held) |
| `at`, `at_ms` | The day (UTC) and the time |
| `round` | The candidate's round, for a candidate |

## A verdict ends with its version

A verdict holds only on the version it names. When an agent changes a record, the asset has another hash and the verdict on the old one no longer stands. Nothing is written for that. The newest verdict on an asset at its version now is the one that stands: an `unlock` after an `approve` takes the approval off.

## The buttons

The page has one button a kind the person gives: APPROVE, KEEP, SEND BACK and UNLOCK. The pending page's KEEP (it was KEEP APPROVED) writes a `keep` on the approved picture and a `refuse` on each round it turns down.

## Commands

- `gp theme verdict give GAME THEME KIND ASSET [--sha SHA] [--reason WORDS]` gives one. Its version is what the asset is now unless `--sha` names one.
- `gp theme verdict list GAME THEME [ASSET]` lists them, with whether each stands.
- `gp theme verdict migrate GAME THEME [--write]` turns the stores before this type into verdicts: the home run's `verdicts.jsonl` and the records' `[approved]`, `[kept]`, `[[turned_down]]` and `[unapproved]`. Each fact is added once.
- `gp theme verdict check GAME THEME` exits 1 naming each approval-like fact of the records with no verdict.

The pending page, the pose editor, the elements panel and `gp theme pending say` keep writing their run's line, and the same verdict goes to the theme's source when it is on the machine. The ladder (`gp progress GAME/THEME`) reads approvals from the verdicts once the file is there, and its Played stage is the owner's `approve` on `theme`.
