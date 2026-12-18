# One source for each copied fact

A fact that more than one file needs has one file that is its source. Every other place it is written is a copy, and a copy that says something else is wrong, never the source (GitHub issue 212). Before this page there was no rule for which was which. On 2026-12-05 three copies disagreed: a theme's package.toml said 0.2.4 while the registry listed 0.2.5, a game's package.toml `[corpus]` said 0.2.0 while its corpus.toml said 3.4.0, and a game's two asset map hashes differed.

The table below is the one list of them. The same rows are `FACTS` in `crates/gp-cli/src/package/sources.rs`, which the check reads, and a test holds this page to that table.

## The facts and their sources

| Fact | Source | Copies | How the copies are kept |
|---|---|---|---|
| A ROM set's SHA-256 | roms.toml [[source]] sha256, by the source's id | package.toml [[rom.entry]] sha256, the entry of the same id; template.toml [source] accepts, by its id; template.toml [[loads]] accepts, by its source; corpus.toml [target] rom, by its game | Checked |
| An asset map's hash | the SHA-256 of the asset map file itself | package.toml [[rom.entry]] asset_map_sha256, for its asset_map; template.toml [recipe] asset_map_sha256, for its asset_map; template.toml [[loads]] asset_map_sha256, for its asset_map | Checked |
| The corpus's name, version and recipes hash | corpus.toml [corpus] name, version and recipes | package.toml [corpus] name, version and recipes | Checked |
| A package's name | package.toml [package] name | template.toml [template] game, the name after the namespace; theme/look.txt id, the name after the namespace | Checked |
| A theme's title | package.toml [package] title | theme/look.txt title | Checked |
| A package's name and version, published | package.toml [package] name and version | gp registry publish's --name and --version; the registry's packages/NAME/VERSION and its list files; the published record, $GP_HOME/work/published/GAME.json | Publish reads them from package.toml and refuses a `--name` or `--version` that differs. The registry's files and the record are written by the publish |
| A ROM set's lifted hash | the lift of the ROM through its asset map | package.toml [[rom.entry]] lifted_sha256; template.toml [recipe] lifted_sha256 | It needs the ROM. `gp package scan` names a stale one when the ROM is here, and `gp template build --write` rewrites an authored game's |
| gp's version | crates/gp-cli/Cargo.toml version, in gameprinter | Cargo.lock's gp-cli version; plugin/.claude-plugin/plugin.json version; .claude-plugin/marketplace.json plugins[].version; the release's tag, v and the version; the Homebrew formula's version; gp --version; CHANGELOG.md's heading for the release | Made by the release and the build, below |

"Checked" means `gp package check-sources` reads the copy in a package folder and names it when it disagrees. A copy whose file isn't in the folder is not checked, and neither is one whose source file isn't there.

Not copies: a template.toml's `[scored_against]` names the corpus version the score record was made on, which is a record of that run and stays as it was. A score record under `evidence/` names the ROM it was scored on for the same reason. The workspace's own `version` in the top Cargo.toml (0.1.0) is the library crates' version, not gp's.

## gp's version

gp's version is in eight places. The source is `version` in `crates/gp-cli/Cargo.toml`. The other seven are copies, and none is written by hand but the changelog's heading:

1. `Cargo.lock`, gp-cli's entry. Stamped by the release (`chant.config.ts`, `release.version`).
2. `plugin/.claude-plugin/plugin.json`, `version`. Stamped by the release.
3. `.claude-plugin/marketplace.json`, each plugin's `version`. Stamped by the release. `scripts/release/version-on-main.sh` puts all three on main after the release.
4. The tag, `v` and the version. Cut by the release.
5. The Homebrew formula in lex00/homebrew-tap, `version`. Written by the release's publish from `scripts/release/homebrew/gp.rb`.
6. `gp --version`. The build reads Cargo.toml.
7. `CHANGELOG.md`'s heading `## gp VERSION`. Written by hand; the release's cut fails when it is missing (`scripts/release/changelog.sh`).

So every copy of gp's version but the changelog's is already made by the build or the release.

## The check

```
gp package check-sources GAME_DIR
gp package check-sources GAME_DIR --write
```

It names every copy that disagrees with its source, one a line: the file, the key, what the copy says, and the source's file, key and value. It exits 1 when one does. It writes nothing without `--write`, and says what it would rewrite. With `--write` it rewrites each copy from its source. Only the copy's value on its own line changes, so the file's comments and order stay as the file's writer keeps them. A copy whose source has no value for it (a ROM entry whose id roms.toml doesn't list) is named and not written: add the source, or take the copy out.

`gp package scan` runs the same check and fails on a copy that disagrees. The games repo's commit hook scans each package folder a commit changes, so a commit that leaves a copy disagreeing with its source is refused there, with the line that names it.

## Publishing

`gp registry publish TARGET DIR` reads the package's name and version from `DIR/package.toml`. `--name` and `--version` are needed only for a folder with no package.toml. A `--name` or `--version` that differs from package.toml is refused before anything is written, with a message that says to change package.toml. The same holds for every way of publishing: `scripts/web/publish-game.sh`, `gp game share`, `gp registry submit` and a theme's publish all go through it.

## The asset map hashes of 2026-12-05

The review found a game's `asset_map_sha256` in package.toml differing from the one in its template.toml. Read on 2026-12-18 in the games repo, the cause is that both were stale. An asset map hash is the SHA-256 of the map file. The template's pin was written by `gp game new` on 2026-11-12, with the first map. Package.toml's pins were last written on 2026-11-18, with the map of that day. The map was edited 23 more times after that, as the game's elements were found, and nothing wrote the pins again: no command rewrote them, and the only checks of them (`gp package scan` and `gp template extract`) compare them only when the ROM is on the machine. So neither copy was the source. The map itself is. `gp package check-sources --write` rewrote both from it. The other ported game's pins agreed with its maps.

The lifted hash (`lifted_sha256`) beside each pin is made from the ROM and the map together, so it goes stale with the map too. It needs the ROM to make again, and this check doesn't read it.
