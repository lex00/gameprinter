# The package scan

`gp package scan DIR` sorts everything in a game's folder into what its package (the published version of that folder) may hold and what must be lifted again from the person's own ROM. Each piece of a game's model ships in its package, or ships as a recipe that lifts it from the ROM with a hash that checks the result. Nothing may simply be missing. It came from game-printer's docs/package-scan.md, where it read a template folder; here it reads a package folder in the games checkout and its `[[rom.entry]]` list, and `gp package rederive` is part of the scan only.

```text
gp package scan ../games/donkey-kong [--rom ROM] [--wasm MODULE] [--baseline SCAN.json] [--game-roms] [--need-roms]
gp package scan ../games/donkey-kong --json > scan.json
```

The ROMs compared with are each ROM entry of `package.toml` found by its hash in `$GP_ROM_DIR`, or the file `--rom` gives. With no ROM found the report says plainly that nothing was compared and names the sets it looked for, and the only items it can find are the ones that need no ROM. The ROM is read locally and nothing of it is printed: a match is reported by where it is in the file, where it is in the ROM, and its length.

A theme's package (`kind = "content"` with no `[[rom.entry]]` of its own, such as `GAME/themes/NAME/package.toml`) is compared with the ROM sets of the game it is for when `--game-roms` is given (`--need-roms` gives it too). Without it the theme names no ROM, nothing is compared, the scan passes as any package naming no ROM does, and one line says so: `ROM sets: the ROMs of the game this content is for were not compared; --game-roms compares them`. The flag is asked for because the games repo's commit hook, its `just check` and its runner job scan every package on every commit: a first match in a theme there would refuse every commit, the model gate's landings among them, until a person has looked at it. With the flag, the game is the package folder with `[[rom.entry]]`s nearest above the theme's, up to three folders up; with `[package].for_games` (NAMESPACE/NAME, or NAME alone) it is the one of those names, above the theme or in a folder beside one of those above. Its entries are taken without their asset maps, which are the game's recipes, so every file of the theme is compared with every byte of each set, and the report's line `ROM sets: those of GAME (FILE)` says where they came from (`rom_sets_of` in the JSON). When no such game is found, the line says so.

### A first match in a theme

A theme's files had never been compared with a ROM before `--game-roms`, so its first scan with the flag can find a match in a file written long ago: a run of numbers in a comment or a table that the chance model says is unlikely to be there by chance. A match is a claim that the bytes may be the ROM's, with its chance in the report; a small run (three values, five bytes, a chance near `ALPHA`) can be a coincidence, such as a list of a room's tile numbers that happens to follow a stretch of a graphics ROM. Whether it is ROM data is a person's call, and the scan doesn't make it. It is settled one of two ways:

- A person reviews it and keeps it: an entry in `scan-reviewed.toml` in the theme's folder, with the match's `key` from the scan's JSON and a `why` saying what the numbers are and who looked (`[[reviewed]]`, `key = "..."`, `why = "..."`). Only that match is excused; a new one still fails. The entry is the owner's to write, never a worker's. An entry whose match the scan no longer finds excuses nothing and doesn't fail the scan; a line says `scan-reviewed.toml lists KEY, which matches nothing now`, for the owner to take it out. A match's chance grows with the numbers around it, so one near `ALPHA` fades as its file grows: on 2026-12-04 a pose approval that only added picture lines to a theme's `art.txt` took a reviewed match from under `ALPHA` to over it, and the commit hook refused the landing while the entry failed the scan. A scan without `--game-roms` compares nothing, so it says nothing of the entry.
- The file is rewritten so the numbers aren't there: the comment reworded or the table made from the game's own lift, and the scan run again with `--game-roms` until it passes.

Until one of the two lands, the theme's scan without the flag passes as before, and nothing else waits on it.

A scan with no ROM to compare with passes, since GitHub's machines hold none. `--need-roms` makes it fail (exit 1, with a `NEED ROMS` line naming the sets looked for), for a runner that holds the ROMs, where a scan that compared with nothing means a set is missing or the package names the wrong one. A scan that compared with some of the sets and not others passes with it; its `ROM comparison` line names the ones not run.

A folder is not scanned at all when it holds a Git LFS pointer where a picture belongs: a file git's index holds for the folder with the attribute `filter=lfs` that is, on disk, the three lines of a pointer (package/scan/lfs.rs, GitHub issue 127). The scan would compare the pointer's text with the ROMs and say nothing of the picture, so it stops with an error that names the files and says to run `git lfs checkout`, or `git lfs pull` when the store doesn't have them. A copy of a folder outside any repo has no index to ask and is scanned as it is; the hook's copy is made by `git checkout-index`, which writes pictures where LFS's filter runs.

A model gate gives the scans its hook runs three variables, `GP_SCAN_KEEP` (a folder), `GP_SCAN_KEEP_FOR` (a word of its run) and `GP_SCAN_KEEP_REL` (the game's folder in the repo the scan runs in). A scan of a copy of that folder that is given all three, with no `--rom` and no `--wasm`, writes its exit and the count of its needs-rewrite items there, under the files git's index holds for the folder, its rules and its ROMs, once it has proved its copy to be those files byte for byte, for that gate to read in place of scanning the same files again ([the gate](gate.md), "The patched tree is scanned once"). The scan and its report are the same with them or without, and nothing reads a kept scan but the gate that asked.

The copy is outside the repo, so the check above finds no index for it. A scan given the three variables asks the repo it runs in which paths of the folder are kept in LFS. When the copy holds a pointer at one of them, the copy was made where LFS's filter did not run: the scan stops with an error that names the files and says to commit where Git LFS works (`git lfs install` in the checkout, `git lfs pull` when its store doesn't have the pictures), and nothing is kept (package/kept.rs, GitHub issue 132). For such a path the proof is that the copy's file has the SHA-256 and the size the index's pointer names. A scan of a copy without the three variables does not know the repo and scans the copy as it is.

A package with an open version (an `[open]` table in `package.toml`, naming a model in a folder of the package with its own `template.toml`) is scanned in two parts: the ROM game at the root, and the open version in its folder. An original (`source.how = "authored"`) isn't compared with its own image, which is built from its files.

## The buckets

| Bucket | What goes in it |
|---|---|
| ours | Facts, rules, state machines, behaviour written as model fields, hook code that describes behaviour, themes with original art, clip and probe recipes, scores, docs |
| reference | Code addresses, routine names, RAM addresses, mapping rows. They point at the ROM and copy nothing |
| from the ROM | A value that is the ROM's content, present as a recipe: an asset map entry (where and how to decode) and a model field that names it (`assets.*.from.asset`, `ext_tables`), checked by the lifted files' hash |
| needs rewrite | ROM content in the package without a recipe (a table typed out as numbers in model.toml, in hook code or in a comment, including short runs, reordered or scaled copies and values split over fields), a line of a lifted file pasted in, a model field naming an asset the recipe doesn't make, or hook code that transcribes a routine |

What is counted depends on the file:

| File | Unit | Bucket unless a detector flags it |
|---|---|---|
| `package.toml`, `roms.toml`, `template.toml` | field | ours |
| `model.toml` (or the open version's model), `delta.toml` | field | from the ROM for `assets.*.from.asset` and `*.ext_tables.*`; reference for a key in the reference list or a string of addresses only; else ours |
| `mapping.toml` at the part's root | field | reference |
| Other TOML (probes, corpus, profiles, fidelity, observe) | field | reference by key or address string, else ours |
| `authored.toml` | field | ours, never compared with the part's own image |
| `.rs` files | function, const or static | ours |
| `clips/*` and `inputs/*` (clip recipes), `evidence/*` and `baselines/*` (scores), `themes/*`, `.md` and `.txt` | file | ours |
| An asset map a ROM entry names | asset | from the ROM |

The reference keys are `routine`, `routines`, `addr`, `address`, `addresses`, `ram`, `pc`, `reads`, `writes`, `rom_offset`, `entry_pc` and `code`. A string of addresses only is one such as `"$C890"`, `"$FA48-$FE58"` or `"0x0203"`.

A unit is needs rewrite when a needs-rewrite item covers any of its bytes. An item that covers no unit (a match in a comment between fields) counts as a unit of its own.

An arcade entry's asset map names pictures by graphics region and index, not by spans of one ROM, so it marks no bytes as the ROM's own: its chips are compared whole.

## Detectors

### ROM content in text

The code is `crates/gp-cli/src/package/scan/rom_match.rs`. Every file's integer tokens are read in order, wherever they are (values, arrays, comments, strings): decimal, `0x` or `$` hex, `0b` binary, with an optional Rust type suffix, and a leading `-` after a space, `=`, `,`, `[` or `(`. Floats, digits inside identifiers (`bounce_right1`) and version numbers aren't tokens. Two streams are read from them: `bytes`, each value from -128 to 255 as one byte, and `words`, where a value over 255 or written in hex with more than two digits is two bytes, low first (a pointer table). Because the stream skips everything between tokens, a table split over fields or lines is still one run.

| Detector | Finds | How |
|---|---|---|
| exact | The ROM's bytes in the same order | Seeded by 3-byte windows of the ROM, grown while the stream follows the ROM; up to 2 other numbers may sit between matched ones when the next 3 match again |
| reordered | The ROM's bytes in another order | Within a group (an array, an inline table, a table's fields between headers, a bracketed list in code), windows of 6 to 16 values whose multiset is a ROM window's |
| scaled | Each value k times the ROM's plus one offset | Within a group, windows of 6 to 16 values whose steps are k times a ROM window's steps, k one of 1, 2, 3, 4, 5, 6, 8, 10, 16, 32, 64, 128 or 256 either sign, the ROM read as unsigned or signed; k = 1 with offset 0 is the exact detector's |

A match counts only when it is unlikely by chance. Its chance is the expected number of chance matches over the whole scan: the ROM's size, times the chance of the values (each value's chance the larger of its frequency in the ROM and its step's frequency from the value before, so the ROM's ramps and counters count as likely), times the places tried (every number in the three detectors, against each ROM, and for reordered and scaled every window length). The thresholds:

| Setting | Value |
|---|---|
| The largest chance that counts (`ALPHA`) | 0.01 |
| The fewest values in an exact run | 4 |
| The fewest values in a reordered or scaled window | 6 |
| The longest window tried | 16 |
| Other numbers allowed between matched ones | 2, each adding a factor of 3 to the chance |
| Too regular to count | fewer than 3 distinct values, one step repeated (a ramp, with or without gaps), distinct values that are a block of consecutive values in any order (a metatile's tile numbers), or one unit of at most 4 values said over and over (a record's counters, the same on every line) |
| Reordered and scaled look in | PRG only: CHR is pictures, whose regular rows line up with anything reordered or scaled, and a picture typed out is found exactly |

Some numbers are a run's measures, not typed, and aren't read: in the game's `approved.toml` as `gp mechanic approve` writes it, the frame numbers; in a score record under `evidence/` (a JSON in-toto Statement with the score record's predicate type, as `gp corpus score --write` writes it), the JSON numbers under the record's own keys (`frames`, `lag`, `permille`, `same`, `total` and the rest of `SCORE_RECORD_MEASURES` in `scan.rs`). A big corpus's record holds thousands, and on 2026-11-23 ten of tapper's `lag` frames were a ROM table times ten by chance, which refused the gate's own commit. A number in a string, or under any other key, is still read.

In a theme's `made-from.txt` and `frame-checks.txt` (the file's first line `gp-made-from 1` or `gp-frame-checks 1`), the numbers inside the names on the lines `gp theme fit` writes aren't read either: on the `cell`, `fit`, `kept`, `placed`, `not placed`, `sheets` and `made-with` lines of made-from.txt, a word that starts with a letter (`sheet-157`, `sprite-customer-90@1`); on a frame-checks.txt line with its 64-digit hash, the picture and the cell. They are gp's names for sheets, sprite codes and banks, and with hundreds of such lines a run of seven was a ROM run by chance on Last Call on 2026-12-08 (GitHub issue 242). A number standing alone on those lines, a comment, a check's measures and every other line are still read.

Each match's report gives its chance, so a reader can tell a near miss from a certain copy. Lines of 24 characters or more of the lifted files found in a package file are needs rewrite too (`template::shared_lines`, as `gp template served` uses).

### Transcriptions

The code is `crates/gp-cli/src/package/scan/transcribe.rs`. The rule for hook code is "model what the code does, never transcribe how". A hook function cites the routine it models by its name (`fn e166`, `fn dfe4_body`) or by a `$XXXX` address of $8000 or more in its doc comment. For each cited routine (up to 4), two sequences are compared:

| Side | Its operands |
|---|---|
| The function | The numbers in its body in order (literals, and addresses written in its comments), less 0 and 1 and the literals added to an accumulator |
| The routine | Each 6502 instruction's operand in address order (immediates, the addresses read and written, JSR targets), walking the routine in the ROM from its address through branches and JMPs within $400 bytes of its start, to its RTS, RTI or BRK, at most 2048 instructions |

| Signal | When it fires |
|---|---|
| same-order | The longest common subsequence of the two is at least 6, at least 0.4 of the shorter, and at least twice the longest common subsequence with the routine's operands reversed. The reversed sequence has the same values in another order, so the signal is about order, which is what a transcription keeps |
| cycle-count | The function adds a literal of 2 or more to an accumulator (`let mut c = 6; c += 3;`) 4 or more times: it counts the routine's instruction cycles, which is how the routine runs, not what it does. An add of 1 is a counter's or an index's step (`i += 1`): no 6502 instruction takes fewer than 2 cycles (the test `an_index_step_is_not_a_cycle_count`) |

A function with either signal is needs rewrite. The fix is to describe what the routine does (the states it moves between, what it tests and what it changes) as model rules or `ext_params`, and to take a cost from the ROM's code: the hook answers the routine's branches by their addresses from model state and `gp_cycles::walk` adds the cycles from the lifted code ([cycles](cycles.md#costs-from-the-roms-code)), with a draw it doesn't model kept as a measured fact. A constant the code holds as an immediate (a compare's operand, a place it loads) is read from the lifted code at its operand's address, not typed out.

### Modules and other binary files

Every `.wasm` in the folder (a `target` or `.git` folder aside), and each module `--wasm` names, is read by its data segments and custom sections, and every other file that isn't text is compared whole. Any run of 32 of a ROM's bytes in one is needs rewrite (`served::runs_of_rom`, as `gp template served` reads files). A built module of the game's hooks is checked this way before it goes anywhere.

### Where a scan's seconds go

`GP_SCAN_TIMES=1 gp package scan DIR` says on stderr where the scan's seconds went, a line a stretch (`scan time: STRETCH SECONDS s`). The report is the same with it.

Measured on 2026-12-03 on a copy of one game's folder as the commit hook makes it (`git checkout-index`, 0.6 s for the whole repo): 1817 files, 529 MB, 956 of them pictures of 520 MB in all, against 5 romsets, with the published build's profile on an 18-core machine. The scan took 158.9 s, and 153.0 s of it was the comparison of the files that aren't text with the ROMs. The text files took 3.2 s (their numbers and fields 1.3 s, the ROMs' indexes 0.7 s, the matching 1.1 s), reading every file 0.1 s, and the rebuild from the ROMs nothing that shows. All of it ran on one core.

The comparison made each ROM's map of windows again for every file, 4780 times, and looked up every byte of every file in it. Now each ROM is made ready once (`served::RomRuns`), with a table of one bit for each hash a window of the ROM can have, 2 MB a ROM: a window of a file whose bit is not set is in no ROM window and is not looked up, and one whose bit is set is looked up as before, so the finds are the same. The files are compared on the helper threads (`--jobs`, `GP_JOBS`, else half the cores), and so are the texts' numbers, fields and matches; each file's lines and finds are put together in the files' order, so the report is the same to the byte for any number of threads. The same folder scans in 3.0 s (0.5 s for the comparison), and in 6.3 s on one thread (`GP_JOBS=1`). The reports of the build before and of this one were compared byte for byte, as text and as JSON, on that folder and on three other package folders.

Nothing is kept from one scan to the next for a file: with the comparison at half a second there is nothing left for a kept result to save, and a scan stays a reading of the files as they are.

## Rederive

The scan rebuilds everything in the from-the-ROM bucket from the package alone and each ROM found: for each ROM entry, its asset map checked against the entry's `asset_map_sha256`, the lift's digest against its `lifted_sha256`, the lifted files encoded back and compared with the ROM byte for byte, and every asset the model names found in the lift. A missing pin is a problem: a lift with no hash to check it against is trusted, not checked.

A package is complete when it has no needs-rewrite item and the lift from the ROM passes with every hash present. `gp package scan` exits 1 when the package isn't complete, or with `--baseline` only when it finds a needs-rewrite item the baseline doesn't list (or ROM bytes in a module).

Not here yet: `gp package rederive`, the rebuild on its own.

## In the gate

`gp model gate` scans the game's folder at the tip before a patch and again after it, with the module the patch builds. The scan before is counted by file. A file with more needs-rewrite items after the patch than before fails the try (`gp package scan: new needs-rewrite items: ...`), and so does a scan that fails where the tip's passed. The items the tip already has don't fail it, so the gate doesn't block every patch while they are rewritten. A new game has no tip to scan, so its first patch is held to nothing here.

The pre-commit hook scans too: in a repo with package folders (the games checkout), every `package.toml`'s folder is scanned as staged, from a copy of the index, and the commit is refused when a scan fails. With no ROM on the machine the scan says nothing was compared.

## Limits

- The chance model treats the ROM's bytes as independent beyond one step, so a ROM with long regular structure can give a match below `ALPHA` by chance. Each match's chance is in the report.
- A routine is read from the power-on view of PRG ($8000 to $FFFF): a routine in a switched bank of a banked board is read from whatever the power-on view holds there.
- A function that names fields (`s.time`) where the routine names addresses (`$8A`) is compared by its literals and comment addresses only. Its cycle counting still shows.
- Theme pictures, clip presses and scores are counted as whole files, so a match in one makes the whole file needs rewrite.
