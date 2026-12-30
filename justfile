# Game Printer's tool repo. `just check` is the check for every change.

gp_home := env_var_or_default("GP_HOME", env_var("HOME") / ".gameprinter")
target := env_var_or_default("CARGO_TARGET_DIR", justfile_directory() / "target")
# Default dev, the checks' profile; a --rust worker sets GP_PROFILE=fastdev.
profile := env_var_or_default("GP_PROFILE", "dev")
profile_dir := if profile == "dev" { "debug" } else { profile }
# GP_CHECK_BIN: the copy of gp that just check's lanes run, made once its
# builds are done, so a lane's cargo build or test (which writes another gp
# to target/, its features unified otherwise) never replaces the binary
# another lane is running.
gp := env_var_or_default("GP_CHECK_BIN", target / profile_dir / "gp")
# Where check's clippy step compiles: the target folder, unless
# GP_CLIPPY_TARGET_DIR names another (two cargo runs in one target folder
# wait for each other).
clippy_target := env_var_or_default("GP_CLIPPY_TARGET_DIR", target)
mosshop_dir := target / "mosshop"
mosshop_rom := mosshop_dir / "mosshop.nes"
assets := gp_home / "work" / "assets" / "mosshop"

# Fails unless the ROM-blocking pre-commit hook is on in this clone.
_hook-enabled:
    @h="$(git config core.hooksPath)"; [ "$h" = ".githooks" ] || cmp -s "$h/pre-commit" .githooks/pre-commit || { echo "The ROM-blocking hook isn't enabled. Run: just setup" >&2; exit 1; }

# Turns on the ROM-blocking hook and installs the locked cargo.
setup:
    git config core.hooksPath .githooks
    mkdir -p {{quote(gp_home / "bin" / "locked")}}
    install -m 755 scripts/cargo/locked.py {{quote(gp_home / "bin" / "locked" / "cargo")}}

# Publishes this checkout's gp, optimized, at $GP_HOME/bin/gp (docs/landing.md,
# "A commit lands it": a change to gp is published from its build).
# The editor is built first: a gp is published only with its page's files
# (mechanic/ and editor/dist) beside it.
publish: editor
    cargo build -q --profile fastdev -p gp-cli
    {{quote(target / "fastdev" / "gp")}} self publish

build:
    cargo build -q --profile {{profile}} -p gp-cli

# A released gp for this machine, or for `--target TARGET` (a Rust target
# such as x86_64-unknown-linux-gnu or x86_64-pc-windows-msvc; default
# GP_RELEASE_TARGET, else this machine's): one binary that carries the files
# it reads at run time, so a maker needs no checkout, archived with its
# SHA-256 in OUT, which must be new or empty, as
# gp-VERSION-COMMIT-TARGET.tar.gz (.zip for Windows)
# (scripts/release/build.sh; site/src/content/docs/install.md). PAGE is the
# built public page to carry, default the newest that passed the release
# check. Another system's target needs its linker, so the release workflow
# builds each on its own runner (it has no Intel Mac build; an Apple silicon
# Mac can build one with --target x86_64-apple-darwin). Publishes nothing: no
# tag, no upload, no push.
#   just release-build OUT [--target TARGET] [PAGE]
release-build OUT *ARGS:
    scripts/release/build.sh {{quote(OUT)}} {{ARGS}}

# The release job's check of an archive, run on this machine
# (scripts/release/check-archive.sh): unpacked in an empty home with this
# checkout hidden, gp --version, gp self check --as-installed and gp game
# kit. An Intel Mac archive on an Apple silicon Mac runs under Rosetta.
# VERSION, given, is what gp --version must say.
#   just release-check OUT/gp-VERSION-COMMIT-TARGET.tar.gz [--version VERSION]
release-check ARCHIVE *ARGS:
    bash scripts/release/check-archive.sh {{quote(ARCHIVE)}} {{ARGS}}

# Start a release of gp (chant.config.ts, docs/release.md), from any
# checkout of gameprinter: it never reads local main (GitHub issue 192). It
# fetches origin's main and makes a throwaway worktree of that commit in
# $GP_HOME/work/release/tree, builds gp there and runs `gp tool preflight
# LABEL` (crates/gp-cli/src/tool_preflight.rs) from a copy of it, since its
# `just check` builds gp again: nothing uncommitted, HEAD is origin's main,
# the dry run of the cut passes (the commit is green on GitHub and
# CHANGELOG.md has the version's section, which the workflow checks only
# after every build), then `just check` with the slow tests and `just
# check-web`. When it refuses, nothing is dispatched. When origin's main
# moved during the preflight, nothing is dispatched either. Otherwise it
# dispatches .github/workflows/release.yml from main and removes the
# worktree. The workflow builds gp on each platform's runner, cuts the
# release v<version>, stamps the version into crates/gp-cli/Cargo.toml and
# the plugin's manifests, and publishes the GitHub release (notes from
# CHANGELOG.md's "## gp VERSION" section, which must be there) and the
# Homebrew formula in lex00/tap. LABEL is auto (the next patch from the
# commits since the last release) or a version such as 0.2.0. It then waits
# for the run and, once it has passed, puts the released version on main
# (just release-on-main), since Claude Code's plugin marketplace reads the
# plugin from main, and publishes gp at the released commit (`just publish`
# in $GP_HOME/work/release/published, a worktree kept for the published
# build's files). A failed run leaves main as it was. Builds go to
# $GP_HOME/work/release/target, kept between releases.
#   just release
#   just release 0.2.0
release label="auto":
    #!/usr/bin/env bash
    set -euo pipefail
    bash scripts/release/person-only.sh "just release"
    label={{quote(label)}}
    src="$(git rev-parse --show-toplevel)"
    work={{quote(gp_home / "work" / "release")}}
    tree="$work/tree"
    mkdir -p "$work"
    export CARGO_TARGET_DIR="$work/target"
    # Origin's main, fetched now: local main is never read.
    git -C "$src" fetch -q origin main
    commit="$(git -C "$src" rev-parse FETCH_HEAD)"
    git -C "$src" worktree prune
    if [ -e "$tree" ]; then
      echo "release: $tree is there: another release is running, or one was cut off. If none runs: git worktree remove --force $tree" >&2
      exit 1
    fi
    gone() { git -C "$src" worktree remove --force "$tree" >/dev/null 2>&1 || true; }
    trap gone EXIT
    git -C "$src" worktree add -q --detach "$tree" "$commit"
    echo "release: the preflight runs in a throwaway worktree of origin's main at ${commit:0:12}"
    (
      cd "$tree"
      # The CHANGELOG section first: it needs no build and no green commit.
      bash "$src/scripts/release/changelog-first.sh" "$label"
      just --no-deps build
      mkdir -p "$CARGO_TARGET_DIR/preflight-bin"
      cp "$(just --evaluate gp)" "$CARGO_TARGET_DIR/preflight-bin/gp"
      "$CARGO_TARGET_DIR/preflight-bin/gp" tool preflight "$label"
    )
    theirs="$(git -C "$src" ls-remote origin refs/heads/main | cut -f1)"
    if [ "$theirs" != "$commit" ]; then
      echo "release: origin's main moved to ${theirs:0:12} while the preflight checked ${commit:0:12}; nothing dispatched. Run just release again" >&2
      exit 1
    fi
    before="$(gh run list --workflow release.yml --limit 1 --json databaseId --jq '.[0].databaseId // ""')"
    gh workflow run release.yml --ref main -f label="$label"
    gone
    trap - EXIT
    run=""
    for _ in $(seq 30); do
      run="$(gh run list --workflow release.yml --limit 1 --json databaseId --jq '.[0].databaseId // ""')"
      [ -n "$run" ] && [ "$run" != "$before" ] && break
      run=""; sleep 2
    done
    if [ -z "$run" ]; then
      echo "release: dispatched, but found no new run of release.yml; once it passes, run: just release-on-main latest" >&2
      exit 1
    fi
    echo "release: run $run; waiting for it (Ctrl-C leaves it running; then just release-on-main latest)"
    gh run watch "$run" --exit-status --interval 30 >/dev/null
    bash scripts/release/version-on-main.sh latest
    # gp published at the released commit, or at the stamp commit on it,
    # which carries its version; nothing else origin's main got since.
    git -C "$src" fetch -q origin main
    at="$(git -C "$src" rev-parse FETCH_HEAD)"
    if [ "$at" != "$commit" ] && [ "$(git -C "$src" rev-parse -q --verify "$at^" || true)" != "$commit" ]; then
      at="$commit"
    fi
    pub="$work/published"
    if [ -e "$pub/.git" ]; then
      git -C "$pub" fetch -q origin main
      git -C "$pub" checkout -q --detach "$at"
    else
      git -C "$src" worktree add -q --detach "$pub" "$at"
    fi
    echo "release: publishing gp at ${at:0:12}"
    (cd "$pub" && just publish)

# Put a released version on main (scripts/release/version-on-main.sh): stamp
# it into the files release.version names on a fresh worktree of origin/main
# and push that commit, so /plugin install gp@gameprinter gives the plugin of
# the gp just released. Local main is never read for it; it follows by a
# fast-forward when it can, and is left as it is when it has commits
# origin/main lacks. LABEL is the version or latest; a version with no
# GitHub release is refused. `just release` runs it after a run passes.
#   just release-on-main latest
#   just release-on-main 0.1.3
release-on-main label="latest":
    bash scripts/release/version-on-main.sh {{quote(label)}}

# What `just release` would cut from this checkout's commit: the label, the
# checks it would pass or refuse, and what would be published where. A dry
# run of chant release cut: cuts, tags, pushes and publishes nothing. Asks
# GitHub for the commit's checks with `gh auth token` when GH_TOKEN is unset.
# The archives come from the run's build jobs: for each one dist/ lacks, the
# dry run records a stand-in, removed after (scripts/release/plan.sh).
#   just release-plan
#   just release-plan 0.2.0
release-plan label="auto":
    bash scripts/release/plan.sh {{quote(label)}}

# Render .github/workflows/release.yml from chant.config.ts. Never edit that
# file by hand. The first render replaces the hand-written build-only file,
# which chant refuses to overwrite without --force.
#   just release-workflow [--force]
release-workflow *args:
    bash scripts/release/chant.sh release workflow {{args}}

mosshop:
    scripts/mosshop/build.sh {{quote(mosshop_dir)}}

# Everything this repo holds, on Moss Hop alone. Exits non-zero when any
# step fails. After the steps everything else reads (_check-first: fmt, Moss Hop's
# assets lifted and packed), the rest runs as lanes at once
# (scripts/check/parallel.sh): each lane's steps in order, each step timed
# (scripts/check/step.sh), each lane's output printed whole when it ends,
# and the first failing lane stops the others. Sub-recipes run with
# --no-deps: their dependencies (build, mosshop) ran once, here, so no lane
# rewrites the Moss Hop ROM another reads. The lanes run gp from a copy
# (target/check-bin/gp, as GP_CHECK_BIN), since the tests' cargo builds
# write a different gp to target/ while other lanes run it. Each line that
# runs gp sets GP_CHECK_RUN to this just's pid ($PPID of the line's
# shell), so an agent's or a worker's shell runs the check whole: a gp
# with that just above it is the check's own line, not the agent's call
# (gp_mcp::steps::in_check).
check: _check-first
    GP_CHECK_RUN=$PPID GP_CHECK_BIN={{quote(target / "check-bin" / "gp")}} GP_CHECK_LIFTED=1 scripts/check/parallel.sh {{quote(target / "check-lanes")}} \
        "rust=just --no-deps _check-rust" \
        "tests=just --no-deps _check-tests"
    @echo "just check: passed"

# What check's Rust lane reads, done once before the lanes: fmt, Moss Hop's
# assets lifted and packed, and the lanes' copy of gp.
_check-first: _hook-enabled build mosshop
    scripts/check/step.sh fmt cargo fmt --all --check
    mkdir -p {{quote(assets)}}
    GP_CHECK_RUN=$PPID scripts/check/step.sh assets-lift {{gp}} assets lift {{quote(mosshop_rom)}} --map assets/mosshop.toml -o {{quote(assets)}} --force
    GP_CHECK_RUN=$PPID scripts/check/step.sh assets-pack {{gp}} assets pack {{quote(assets)}} --check {{quote(mosshop_rom)}}
    mkdir -p {{quote(target / "check-bin")}}
    cp {{gp}} {{quote(target / "check-bin" / "gp.new")}}
    mv {{quote(target / "check-bin" / "gp.new")}} {{quote(target / "check-bin" / "gp")}}

# `just check` as GitHub's check runs it, a lane a job with a runner each
# (.github/workflows/check.yml, GitHub issue 117): check-rust is all of
# `just check` but its tests lane, and check-tests is its tests lane, which
# needs no build of gp before it and none of Moss Hop's files. The two
# together run what `just check` runs: the same _check-first, _check-rust
# and _check-tests (crates/gp-cli/src/tool_preflight.rs holds this file and
# the workflow to that). GitHub runs the tests lane as shards, a job each
# (GitHub issue 122): `just check-tests I/N` builds the same tests and runs
# part I of N of the test binaries and the doctests, and the N parts are
# every run, each in exactly one (scripts/check/test-binaries.py, --shard).
# With no SHARD it is the whole lane, as in `just check`, which never takes
# one: the shard is the recipe's argument and no variable of the shell.
check-rust: _check-first
    GP_CHECK_RUN=$PPID GP_CHECK_BIN={{quote(target / "check-bin" / "gp")}} GP_CHECK_LIFTED=1 scripts/check/step.sh lane-rust just --no-deps _check-rust
    @echo "just check-rust: passed"

check-tests SHARD="": _hook-enabled
    scripts/check/step.sh lane-tests just --no-deps _check-tests {{ if SHARD == "" { "" } else { quote(SHARD) } }}
    @echo "just check-tests: passed"

# The browser-heavy checks, left out of `just check` so a change lands in
# minutes: the editor, web parity, the player in a browser, the mechanic
# page and the public page's sections that need no ROM. CI runs them after `just check`; run them by hand when you change
# scripts/web, editor, mechanic or the play and web crates. No ROM, no games
# checkout: Moss Hop only. Each line marks its gp as the check's, as check's
# do (GP_CHECK_RUN).
check-web: build mosshop
    GP_CHECK_RUN=$PPID scripts/check/step.sh editor just --no-deps editor
    GP_CHECK_RUN=$PPID scripts/check/step.sh web-parity just --no-deps web-parity
    GP_CHECK_RUN=$PPID scripts/check/step.sh play-web just --no-deps play-web
    GP_CHECK_RUN=$PPID scripts/check/step.sh mechanic-page just --no-deps mechanic-page
    GP_CHECK_RUN=$PPID scripts/check/step.sh test-pages scripts/web/test-pages.sh {{quote(target / "test-pages")}}
    GP_CHECK_RUN=$PPID scripts/check/step.sh test-publish-game env GP={{quote(gp)}} scripts/web/test-publish-game.sh {{quote(target / "test-publish-game")}}
    GP_CHECK_RUN=$PPID scripts/check/step.sh test-publish-stage scripts/web/test-publish-stage.sh
    GP_CHECK_RUN=$PPID scripts/check/step.sh test-registry-records env GP={{quote(gp)}} scripts/web/test-registry-records.sh
    GP_CHECK_RUN=$PPID scripts/check/step.sh page-no-roms just --no-deps page-no-roms
    GP_CHECK_RUN=$PPID scripts/check/step.sh test-parallel scripts/check/test-parallel.sh {{quote(target / "test-parallel")}}
    GP_CHECK_RUN=$PPID scripts/check/step.sh check-vendor just --no-deps check-vendor
    @echo "just check-web: passed"

# check's lanes. The Rust lane: the words lint (scripts/check/words.sh:
# no ported game named in the tools, every gp command the docs name is
# gp's, the skills' rules), clippy, the generated files, Moss Hop's
# baselines and model, the originals and the repo's own script checks, and
# that each commit after the commit-subject rule's floor has a subject of
# 72 characters or fewer (scripts/check/commit-subjects.py; GitHub's check
# gives it the push's base as GP_COMMIT_BASE).
_check-rust:
    scripts/check/step.sh words bash scripts/check/words.sh
    scripts/check/step.sh commit-subjects python3 -I -B scripts/check/commit-subjects.py
    CARGO_TARGET_DIR={{quote(clippy_target)}} scripts/check/step.sh clippy cargo clippy -q --workspace --all-targets --profile {{profile}} -- -D warnings
    scripts/check/step.sh cli-docs {{gp}} self docs --check CLI.md
    scripts/check/step.sh schemas {{gp}} self schemas --check schema
    scripts/check/step.sh baseline-mosshop {{gp}} baseline check --rom {{quote(mosshop_rom)}} baselines/mosshop
    scripts/check/step.sh baseline-testrom {{gp}} baseline check baselines/gp-testrom
    scripts/check/step.sh model-check {{gp}} model check templates/mosshop --assets {{quote(assets)}}
    scripts/check/step.sh models-canonical scripts/check/models-canonical.sh {{gp}}
    scripts/check/step.sh models-canonical-self-test scripts/check/models-canonical.sh --self-test {{gp}}
    scripts/check/step.sh labels {{gp}} labels check templates/mosshop/mapping.toml
    scripts/check/step.sh interp-mosshop just --no-deps _interp-mosshop
    scripts/check/step.sh template-check {{gp}} template check templates/mosshop --rom {{quote(mosshop_rom)}}
    scripts/check/step.sh originals just --no-deps originals
    scripts/check/step.sh scratch just --no-deps scratch
    scripts/check/step.sh test-hook scripts/test-hook.sh
    scripts/check/step.sh romguard python3 -I -B -m unittest discover -s scripts/romguard -q
    scripts/check/step.sh site-prose just --no-deps site-prose

# The tests' lane: `just test`. SHARD is check-tests' (I/N, one part of the
# runs); `just check` gives none.
_check-tests SHARD="":
    #!/usr/bin/env bash
    exec scripts/check/step.sh test just --no-deps test {{ if SHARD == "" { "" } else { quote(SHARD) } }}

# Formats the Rust code.
fmt:
    cargo fmt --all

# Runs every Rust test, the slow ones too (GP_SLOW_TESTS=1, docs/workers.md).
# The tests are built once (`cargo test --workspace --no-run`), then each
# test binary cargo built runs as a process of its own, several at once, and
# the doctests as one more run beside them (scripts/check/test-binaries.py):
# the run takes about as long as its longest binary, where one `cargo test`
# took their sum (GitHub issue 117). How many at once is $GP_TEST_JOBS, else
# the machine's cores less a quarter. The slow tests need no run of their
# own any more: they sit in four binaries, which run beside each other, and
# the tests of one binary run at once as they always did. A binary runs as
# cargo runs it, in its package's folder. Each binary's time is printed as
# it ends (`check-step: tests/NAME S s`, on GitHub too), its output is in
# TARGET/test-runs/NAME.log, a failed one's is printed, every binary runs to
# its end and every failed one is named. Every test runs once, or the run
# fails: the binaries run are the ones cargo built, each once, and each must
# run as many tests as it lists with none filtered out. The binaries named
# in scripts/check/serial-tests.txt never run beside each other. The tests
# named in scripts/check/timing-tests.txt (they time a deadline or wait on a
# process) run after the rest, one at a time, with one retry (GitHub issue
# 193). The tests run with
# no ROM and no games checkout (row tests-run-without-roms): GP_GAMES_DIR is
# unset and GP_ROM_DIR is an empty folder, $GP_HOME/work/no-roms, so a
# shell's own don't reach them; Moss Hop, built from source, is their game.
# `just test I/N` runs part I
# of N of the runs, as one of GitHub's tests jobs does, cut by the times
# kept in scripts/check/test-times.tsv; the N parts are every run, once.
test SHARD="":
    #!/usr/bin/env bash
    set -uo pipefail
    export GP_SLOW_TESTS=1
    # A test's thread has 2 MB of stack, and building gp's whole command
    # tree in a dev build takes nearly all of it (within 8 KB on x86_64 on
    # 2026-11-30, when one test went over on GitHub's profile): 8 MB, so a
    # few more commands don't fail the tests that build the tree.
    export RUST_MIN_STACK="${RUST_MIN_STACK:-8388608}"
    unset GP_GAMES_DIR
    export GP_ROM_DIR={{quote(gp_home / "work" / "no-roms")}}
    mkdir -p "$GP_ROM_DIR" || exit
    if [ -n "$(ls -A "$GP_ROM_DIR")" ]; then
        echo "tests: $GP_ROM_DIR holds files: empty it, since the tool's tests run with no ROM" >&2
        exit 1
    fi
    # Every crate the lock names, for any platform, in cargo's cache: the
    # tests of gp-kit's make run cargo metadata and cargo vendor --offline,
    # which read them all, where a build downloads only what it compiles. GitHub's tests job, with a cache of its own,
    # had no fiat-crypto (trouble-github-s-check-of-gameprinter-fails-on-c77ece).
    # Reads no network when they are all there.
    cargo fetch --locked || exit
    exec python3 -I -B scripts/check/test-binaries.py --logs {{quote(target / "test-runs")}} --profile {{profile}} --timing scripts/check/timing-tests.txt --serial scripts/check/serial-tests.txt {{ if SHARD == "" { "" } else { "--times scripts/check/test-times.tsv --shard " + quote(SHARD) } }}

# The words lint alone (scripts/check/words.sh), as check.yml runs it for a
# push of words alone: no build, a few seconds.
words:
    bash scripts/check/words.sh

# Builds the docs site with its link and contrast checks, then the prose lint.
site:
    cd site && ([ -f node_modules/.package-lock.json ] || npm ci --silent --no-audit --no-fund) && npm run build --silent
    just site-prose

# Serves the site at http://localhost:4321 while editing.
site-dev:
    cd site && ([ -f node_modules/.package-lock.json ] || npm ci --silent --no-audit --no-fund) && npm run dev

# The site's prose lint (site/scripts/lint-prose.mjs, the `sentences` trope
# rules) on its pages and README.md: a ratchet that fails only when a
# file's count of a rule grows over site/scripts/prose-baseline.json. When
# counts drop, `node site/scripts/lint-prose.mjs --update-baseline`.
site-prose:
    cd site && ([ -f node_modules/.package-lock.json ] || npm ci --silent --no-audit --no-fund) && npm run --silent lint:prose && npm run --silent test:prose > /dev/null

# The public page's share and theme-line tests, the game page's scale
# and lanczos filter, its scenes, the theme files it reads, its sound
# board started beside a loaded state, and the
# mechanic page's pending page under node (no
# browser, no game). The two painters are held to each other in a headless
# browser, skipped where there is none.
page-tests:
    node --test scripts/web/public/share.test.mjs scripts/web/public/theme-line.test.mjs scripts/web/page/resample.test.mjs scripts/web/page/scene-play.test.mjs scripts/web/page/scene-modes.test.mjs scripts/web/page/theme-files.test.mjs scripts/web/page/board-boot.test.mjs scripts/web/page/seek-draw.test.mjs scripts/web/page/module-age.test.mjs scripts/web/page/art-depth.test.mjs scripts/web/page/painters.test.mjs scripts/web/page/particles.test.mjs scripts/web/page/ground.test.mjs scripts/web/page/panels.test.mjs scripts/web/page/stages.test.mjs scripts/web/page/far-layers.test.mjs scripts/web/page/level.test.mjs scripts/web/page/letters.test.mjs mechanic/pending.test.mjs

# The checks of a game against its ROM (its module's profiles and clips,
# its corpus scored, its arcade player and web parity, its MAME captures)
# are the games repo's: its justfile runs them from a game's folder with an
# installed gp. The tool knows no game, so nothing here reads a game's files.

# The original templates (docs/originals.md): each built from its
# authored.toml into $GP_HOME/work, held to its pins, its model checked
# against the build and in canonical form, every level's model baseline
# replayed in the interpreter, and gp validate, which those baselines show
# each stage finished to. A few seconds for the three.
originals_list := "badge-in signal-failure swing-state"

originals: build
    #!/usr/bin/env bash
    set -euo pipefail
    for t in {{originals_list}}; do
        {{gp}} template build "templates/$t" > /dev/null
        {{gp}} model check "templates/$t" --assets {{quote(gp_home / "work" / "assets")}}/"$t" > /dev/null
        {{gp}} model fmt --check "templates/$t" > /dev/null
        {{gp}} interp baselines "templates/$t" > /dev/null
        {{gp}} validate "templates/$t" --no-save > /dev/null
        echo "originals: $t ok"
    done

# The scratch games with their own hook code (crates/gp-exts/scratch:
# own_rule, docs/originals.md, "A game with its own code"; aim, played with
# a stick and a pointer, docs/controls.md; trail, whose hook keeps a block
# of state, docs/modules.md; words, whose hook puts words where a thing
# happened, docs/originals.md; glide, whose hook flies a camera;
# station, whose walkers a theme lays out round a centre; and routine,
# whose actors gp's own hook stands by two tables): each built from its
# authored.toml, held to its pins, its model checked, and its baseline
# replayed twice, by the hooks gp links (--native) and through the module
# gp game build makes of the same crate. One digest holds both, so the
# module's run is the native run. No ROM. A module is built once for a
# kit and its hook code (about a minute) and reused after. Then the quick
# module PLAY uses while a game is tuned: the same digest, and a changed line
# of hook code built within the time docs/originals.md states.
scratch: build
    #!/usr/bin/env bash
    set -euo pipefail
    for name in own_rule aim trail cheer words glide station routine; do
        dir="crates/gp-exts/scratch/$name"
        {{gp}} template build "$dir" > /dev/null
        {{gp}} template check "$dir" --rom {{quote(gp_home / "work" / "images")}}/"$name.nes" > /dev/null
        {{gp}} model check "$dir" --assets {{quote(gp_home / "work" / "assets")}}/"$name" > /dev/null
        {{gp}} model fmt --check "$dir" > /dev/null
        {{gp}} interp baselines "$dir" --native > /dev/null
        {{gp}} interp baselines "$dir" > /dev/null
        echo "scratch: $name ok, natively and through its module"
    done
    scripts/check-tuning.sh {{gp}} crates/gp-exts/scratch/own_rule

# Writes the generated files: CLI.md from gp's commands and schema/ from
# the Rust types that read each format (schema/README.md).
docs: build
    {{gp}} self docs CLI.md
    {{gp}} self schemas schema
    {{gp}} self shell
    {{gp}} self features > docs/features.md

# The editor (game-printer's editor/, served at / by `gp serve`): its
# packages from its own lock, its type check and tests, and its build into
# editor/dist.
editor:
    cd editor && npm ci --silent --no-audit --no-fund
    cd editor && npx vitest run --silent
    cd editor && npm run --silent build > /dev/null

# The mechanic page's live player: gp_play.wasm built into target/play-web,
# Moss Hop played in it under node with scripted buttons and a save point
# restored on the way, then the input log replayed natively; both builds
# must give the same frame hash digest.
play-web: mosshop
    #!/usr/bin/env bash
    set -euo pipefail
    scripts/web/build-play.sh {{quote(target / "play-web")}} > /dev/null
    work={{quote(gp_home / "work" / "play-web")}}
    mkdir -p "$work"
    web=$(node scripts/web/check-play.mjs {{quote(target / "play-web" / "gp_play.wasm")}} {{quote(mosshop_rom)}} "$work/played.log")
    cargo build -q --profile {{profile}} -p gp-play --example digest
    native=$({{quote(target / profile_dir / "examples" / "digest")}} {{quote(mosshop_rom)}} "$work/played.log")
    if [ "$web" != "$native" ]; then
        echo "play-web: gp_play.wasm's frame hashes ($web) differ from the native replay's ($native)" >&2
        exit 1
    fi
    echo "play-web: Moss Hop played in gp_play.wasm and replayed natively: every frame hash agrees ($web)"

# The arcade player alone, for a game's own check of it (the games repo's
# play-web-arcade): gp_arcade_play.wasm built into OUT (default
# target/play-web) and the native examples it is held to (gp-arcade-play's
# pictures, sounds and latches, in the profile's examples folder). Reads no
# game and no romset.
play-arcade-wasm OUT=(target / "play-web"):
    scripts/web/build-play.sh --arcade {{quote(OUT)}} > /dev/null
    cargo build -q --profile {{profile}} -p gp-arcade-play --example pictures --example sounds --example latches
    @echo "play-arcade-wasm: {{OUT}}/gp_arcade_play.wasm, and pictures, sounds and latches in {{target / profile_dir / "examples"}}"

# The mechanic page in a headless browser on Moss Hop, in a GP_HOME made
# for the run: the screen page at gp mechanic start's and gp serve's
# addresses, the first screen, the copies and their tabs
# (scripts/web/check-mechanic.mjs). It needs no games checkout. The arcade
# run on a game's own romset (check-mechanic.mjs --only arcade
# --arcade-game DIR --arcade-rom ZIP --arcade-wasm WASM) is the games
# repo's to run. The player is built into target/play-web-mech, its own
# folder, so it can run beside play-web, which writes target/play-web.
mechanic-page: build mosshop
    #!/usr/bin/env bash
    set -euo pipefail
    scripts/web/build-play.sh {{quote(target / "play-web-mech")}} > /dev/null
    if [ -z "${PLAYWRIGHT_FROM:-}" ] && [ ! -d scripts/web/node_modules/playwright-core ]; then
        npm ci --prefix scripts/web --silent --no-audit --no-fund
    fi
    browser=$(scripts/inspector/fetch-browser.sh {{quote(gp_home)}})
    node scripts/web/check-mechanic.mjs --gp {{quote(gp)}} --rom {{quote(mosshop_rom)}} \
        --wasm {{quote(target / "play-web-mech" / "gp_play.wasm")}} --browser "$browser" \
        --shots {{quote(gp_home / "work" / "mechanic-page")}}

# The public page with no ROM and no games checkout: built by
# scripts/web/build-page.sh for Own Hop, a Moss Hop copy that plays from its
# own pictures, from a registry folder of its own, and the sections of
# scripts/web/public/check-page.mjs that need no ROM run on it in a headless
# browser, and again on the page gp page build makes from it with the
# registry beside it (scripts/web/check-page-no-roms.sh), with an empty games folder
# and an empty ROM folder in a GP_HOME made for the run. The sections that
# play a ROM are the games repo's release check's.
page-no-roms: build mosshop
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -z "${PLAYWRIGHT_FROM:-}" ] && [ ! -d scripts/web/node_modules/playwright-core ]; then
        npm ci --prefix scripts/web --silent --no-audit --no-fund
    fi
    browser=$(scripts/inspector/fetch-browser.sh {{quote(gp_home)}})
    GP={{quote(gp)}} bash scripts/web/check-page-no-roms.sh {{quote(target / "page-no-roms")}} "$browser" {{quote(mosshop_rom)}}

_interp-mosshop:
    #!/usr/bin/env bash
    set -euo pipefail
    for f in baselines/mosshop/*.toml; do
        echo "$(basename "$f"): $({{quote(gp)}} interp compare templates/mosshop --rom {{quote(mosshop_rom)}} --baseline "$f" --assets {{quote(assets)}} | tail -1)"
    done

# Moss Hop held to its contract (docs/validation.md): templates/mosshop
# against its baselines, the model in the interpreter. Nothing is kept
# (--no-save). The same as crates/gp-cli/tests/validate.rs's first test.
validate-mosshop: build mosshop _validate-mosshop

_validate-mosshop:
    mkdir -p {{quote(assets)}}
    {{gp}} assets lift {{quote(mosshop_rom)}} --map assets/mosshop.toml -o {{quote(assets)}} --force
    {{gp}} validate templates/mosshop --against baselines/mosshop --rom {{quote(mosshop_rom)}} --assets {{quote(assets)}} --no-save

# Moss Hop's facts read back from games/mosshop/mosshop.s and its lifted
# tables (docs/derivation.md), then a copy with its kill line made wrong:
# derive must find 208 again and ask about it. Writes only under
# $GP_HOME/work/mosshop. game-printer also measured the baselines'
# recordings here with `gp input-log generate`, which this recipe doesn't run.
derive-mosshop: build mosshop _derive-mosshop

_derive-mosshop:
    #!/usr/bin/env bash
    set -euo pipefail
    work={{quote(gp_home / "work" / "mosshop")}}
    mkdir -p "$work" {{quote(assets)}}
    {{gp}} assets lift {{quote(mosshop_rom)}} --map assets/mosshop.toml -o {{quote(assets)}} --force >/dev/null
    out=$({{gp}} model derive templates/mosshop --no-questions --assets {{quote(assets)}}) || { echo "$out"; exit 1; }
    echo "derive-mosshop: $(head -1 <<<"$out")"
    copy="$work/derive-copy"
    mkdir -p "$copy"
    cp templates/mosshop/model.toml "$copy/"
    : > "$copy/questions.toml"
    python3 -I -c 'import sys; p = sys.argv[1]; t = open(p).read().replace("kill_below = 208\n", "kill_below = 200\n", 1); open(p, "w").write(t)' "$copy/model.toml"
    out=$({{gp}} model derive "$copy" --from evidence --root .) || { echo "$out"; exit 1; }
    grep -q 'differ .*levels.main.kill_below .* -> 208' <<<"$out" || { echo "$out"; echo "derive-mosshop: the wrong kill_below wasn't found" >&2; exit 1; }
    grep -q 'id = "derive:levels.main.kill_below"' "$copy/questions.toml" || { echo "derive-mosshop: no question for kill_below" >&2; exit 1; }
    echo "derive-mosshop: the mutated copy: $(head -1 <<<"$out")"

# Stage 0's ROM dataset (docs/formats/rom-dataset.md) for every ROM on this
# machine: Moss Hop and the NES ROMs in $GP_ROM_DIR/nes, each written to
# $GP_HOME/work/datasets/NAME and never into the repo. One line a ROM.
dataset-all: mosshop
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build -q --profile fastdev -p gp-cli
    gp={{quote(target / "fastdev" / "gp")}}
    roms="${GP_ROM_DIR:-$HOME/roms}"
    out={{quote(gp_home / "work" / "datasets")}}
    one() { "$gp" dataset rom "$2" --out "$out/$1" | sed "s|^.* -> $out/||"; }
    one mosshop {{quote(mosshop_rom)}}
    for r in "$roms"/nes/*.nes; do [ -f "$r" ] && one "$(basename "$r" .nes | tr -c 'A-Za-z0-9\n' '-')" "$r"; done

# Laya, the open Jev-compatible decision model, served on 127.0.0.1:7720
# over Jev's wire format for `gp mechanic demo` and `gp mechanic say --judge`
# (docs/mechanic-page.md). Installs @receptron/laya under $GP_HOME/work/laya,
# outside the repo, unless LAYA_DIR names an install already made; its weights (about 1.7 GB)
# download on first use to ~/.cache/receptron-laya.
laya port="7720":
    #!/usr/bin/env bash
    set -euo pipefail
    dir="${LAYA_DIR:-{{gp_home / "work" / "laya"}}}"
    mkdir -p "$dir"
    if [ ! -d "$dir/node_modules/@receptron/laya" ]; then
        (cd "$dir" && { [ -f package.json ] || npm init -y >/dev/null; } && npm install --silent --no-audit --no-fund @receptron/laya)
    fi
    node scripts/laya/serve.mjs "$dir" {{port}}

# The MAME oracle (docs/oracle-mame.md): MAME in its own pinned image, run on
# an arcade romset with an input log, writing what each frame shows. An
# optional pair of recipes, not part of `just check`. The tag names Debian's
# MAME version, which docker/mame/Dockerfile pins.
mame_version := "0.276"
host_arch := if arch() == "aarch64" { "arm64" } else { "amd64" }
mame_image := "gameprinter-mame:" + mame_version + "-" + host_arch

# Builds the MAME oracle image, for this machine's architecture by default.
mame-build platform=("linux/" + host_arch):
    #!/usr/bin/env bash
    set -euo pipefail
    tag="gameprinter-mame:{{mame_version}}-{{replace(platform, "linux/", "")}}"
    start=$SECONDS
    docker build -q --platform {{platform}} -t "$tag" docker/mame > /dev/null
    version=$(docker run --rm --network none --platform {{platform}} --entrypoint cat "$tag" /MAME_VERSION)
    case "$version" in
        "{{mame_version}} "*|"{{mame_version}}") ;;
        *) echo "mame-build: the image holds MAME $version, the justfile says {{mame_version}}" >&2; exit 1 ;;
    esac
    echo "mame-build: $tag (MAME $version) in $((SECONDS - start))s"

# ROMSET is a MAME romset zip, mounted read-only for the run; OUT goes under
# $GP_HOME/work/oracle/; SHOT_EVERY 0 writes no PNGs.
# Plays an input log on a romset in the MAME image, writing every frame.
mame-record ROMSET LOG OUT SHOT_EVERY="30" WAV="0":
    GP_HOME={{quote(gp_home)}} GP_ORACLE_WAV={{quote(WAV)}} scripts/oracle/mame-record.sh {{mame_image}} {{quote(ROMSET)}} {{quote(LOG)}} {{quote(OUT)}} {{quote(SHOT_EVERY)}}

# The Mesen oracle (docs/oracle.md): Mesen 2 built from source at a pinned
# commit, in its own image, separate from the toolchain image. The tag
# names the commit's first 8 hex digits, as gp_oracle::mesen::image does.
# Optional, not part of `just check`.
mesen_image := "game-printer-mesen:b9fa69dd"

# Builds the Mesen image, for this machine's architecture by default.
mesen-build platform=("linux/" + host_arch):
    @echo "building the Mesen image for {{platform}} (from source: a few minutes, longer under emulation)"
    docker build -q --platform {{platform}} -t {{mesen_image}}-{{replace(platform, "linux/", "")}} docker/mesen

# Each baseline in gp-nes and in Mesen on both architectures, diffed, every class triaged in oracle/triage.toml.
check-mesen: build (mesen-build "linux/arm64") (mesen-build "linux/amd64")
    {{gp}} oracle check baselines/gp-testrom --platform linux/arm64 --platform linux/amd64

# The accuracy baseline (docs/test-roms.md): the standard NES test ROMs, downloaded at pinned hashes, run on gp-nes. Not part of check, since it needs the network once.
check-testroms *suites: build build-testroms
    {{gp}} testroms run {{suites}}

# Assemble our own test programs, every `built_from` source in test-roms/suites.toml (`gp testroms built` lists them), with ca65 into $GP_HOME/work/test-roms/. Each x.s is linked with the x.cfg beside it.
build-testroms: build _build-testroms

_build-testroms:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v ca65 >/dev/null && command -v ld65 >/dev/null || { echo "build-testroms: needs ca65 and ld65 (cc65): brew install cc65, or apt-get install cc65" >&2; exit 2; }
    work={{quote(gp_home / "work" / "test-roms")}}
    built=$({{gp}} testroms built)
    [ -n "$built" ] || { echo "build-testroms: the manifest lists no programs to build" >&2; exit 2; }
    while IFS=$'\t' read -r path src; do
        mkdir -p "$work/$(dirname "$path")"
        ca65 -o "$work/${path%.nes}.o" "$src"
        ld65 -C "${src%.s}.cfg" -o "$work/$path" "$work/${path%.nes}.o"
    done <<< "$built"

# The page, built from the games repo beside this one (the game its
# page.toml names).
page out="target/page":
    just build
    GP={{quote(gp)}} scripts/web/build-page.sh "$(scripts/web/page-game.sh)" {{quote(out)}}

# The public page (docs/web.md, "The public page"), built from the games
# repo beside this one (the game its page.toml names) into $GP_HOME/work/page/ and checked to hold no game
# data; with `check`, also played headless (scripts/web/public/check-page.mjs,
# the ROM from $GP_ROM_DIR, its ROM steps skipped without it) and its lift
# run under Node (lift.test.mjs); `accept-pictures` writes the picture
# sections' new hashes into scripts/web/public/pictures.txt.
# Builds the public page; `check` plays it headless and runs the lift's tests.
web-page *args: build
    #!/usr/bin/env bash
    set -euo pipefail
    case "{{args}}" in ""|check|accept-pictures) ;; *) echo "web-page: give nothing, check or accept-pictures" >&2; exit 2 ;; esac
    WEB_TOOLS=$(scripts/web/fetch-tools.sh {{quote(gp_home)}})
    export WEB_TOOLS
    out={{quote(gp_home / "work" / "page")}}
    game=$(scripts/web/page-game.sh)
    # The deployed page's theme, as the release check builds it: the games
    # checkout's page.toml names it (`content = "NAMESPACE/NAME"`), none if not.
    export GP_PAGE_CONTENT="${GP_PAGE_CONTENT-$(python3 -I -c 'import sys, tomllib; print(tomllib.load(open(sys.argv[1], "rb")).get("content", ""))' "$(dirname "$game")/page.toml")}"
    GP={{quote(gp)}} scripts/web/build-page.sh "$game" "$out"
    [ -n "{{args}}" ] || exit 0
    browser=$(scripts/inspector/fetch-browser.sh {{quote(gp_home)}})
    if [ -z "${PLAYWRIGHT_FROM:-}" ] && [ ! -d scripts/web/node_modules/playwright-core ]; then
        npm ci --prefix scripts/web --silent --no-audit --no-fund
    fi
    shots={{quote(gp_home / "work" / "page-shots")}}
    case "{{args}}" in
      # Every section, the picture references among them, then the lift.
      check)
        node scripts/web/public/check-page.mjs --dist "$out" --browser "$browser" --shots "$shots"
        mkdir -p "$out.lift-test/lift" "$out.lift-test/work"
        cp -R "$out/game/lift/gp-web-lift.wasm" "$out.play/lift/"* "$out.lift-test/lift/"
        GP_WEB_LIFT_OUT="$out.lift-test" GP_WORKER_OUT="$out.lift-test/work" node --test scripts/web/public/lift.test.mjs ;;
      # The picture sections alone, their new hashes written into pictures.txt: look at
      # the pictures in $GP_HOME/work/page-shots/ (MOMENT-new.png) before committing it.
      accept-pictures) node scripts/web/public/check-page.mjs --dist "$out" --browser "$browser" --shots "$shots" --accept-pictures ;;
    esac

# The web build against the native interpreter on Moss Hop's baselines
# (docs/web.md, "Parity"): gp_web.wasm under Node and the interpreter built
# for this machine must give the same state hash on every frame. No ROM but
# Moss Hop. WEB_TOOLS, when set, has wasm-opt shrink the module first.
# Moss Hop's baselines in gp_web.wasm and the native interpreter, every frame's hash.
web-parity: build mosshop
    #!/usr/bin/env bash
    set -euo pipefail
    assets={{quote(assets)}}
    mkdir -p "$assets"
    # Under check the assets are lifted once, before the lanes (GP_CHECK_LIFTED=1).
    if [ -z "${GP_CHECK_LIFTED:-}" ]; then
        {{quote(gp)}} assets lift {{quote(mosshop_rom)}} --map assets/mosshop.toml -o "$assets" --force > /dev/null
    fi
    out={{quote(target / "web" / "mosshop")}}
    scripts/web/build-preview.sh "$out" templates/mosshop "$assets" > /dev/null
    scripts/web/parity.sh "$out" templates/mosshop "$assets" scripts/web/parity/mosshop.toml | grep -v '^{'
    # The same inputs on a made-up model that uses the scene, rule and
    # counter features (scripts/web/parity/features.toml).
    made={{quote(target / "web" / "features-model")}}
    python3 -I scripts/web/parity/features.py templates/mosshop "$made"
    scripts/web/build-preview.sh "$out-features" "$made" "$assets" > /dev/null
    scripts/web/parity.sh "$out-features" "$made" "$assets" scripts/web/parity/mosshop.toml | grep -v '^{'

# Build a registry in a folder on this machine and the page that installs from it.
local-registry GAMES THEME:
    GP_HOME={{quote(gp_home)}} scripts/web/local-registry.sh {{quote(GAMES)}} {{quote(THEME)}}

# Serve them at http://127.0.0.1:8377/p?g=NAMESPACE/NAME (the page's game,
# as its package.toml names it) until stopped.
# A game's module, built in the sandbox from the kit (GAME is its package folder).
game-module GAME OUT:
    target/debug/gp game kit -o target/module-kit
    target/debug/gp game build {{quote(GAME)}} --kit target/module-kit -o {{quote(OUT)}}

local-play:
    target/debug/gp registry serve {{quote(gp_home)}}/registry --page target/page-local

# game-printer's recipe also graded `gp behave`, which isn't ported.
# An optimized build, since a large banked game takes about a minute.
# Stage 0 on Moss Hop and each ROM given, from its own starts with no clip
# file: routines read (gp model static ROM --unread), one line a ROM.
[positional-arguments]
stage0 *ROMS: mosshop
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build -q --profile fastdev -p gp-cli
    gp={{quote(target / "fastdev" / "gp")}}
    for r in {{quote(mosshop_rom)}} "$@"; do
        line=$("$gp" model static "$r" --unread | grep '^Unread:')
        echo "$r: ${line#Unread: }"
    done

# The wasmtime release the WASM checks expect.
wasmtime_version := "48.0.7"

# gp-wasm-check on the WASM platform (docs/platform-checks.md): the open-tier
# baseline (baselines/gp-testrom/buttons.toml, compiled in) natively and
# under wasmtime, then Moss Hop's baselines under wasmtime. Both must give
# the committed digests. Not part of `just check`: it builds gp-wasm-check
# for wasm32-wasip2 in release.
check-wasm: mosshop
    #!/usr/bin/env bash
    set -euo pipefail
    cargo build --release -q -p gp-wasm-check
    field() { sed -n "s/^$1 //p" <<<"$2"; }
    native=$({{quote(target / "release" / "gp-wasm-check")}}) || { echo "$native"; echo "check-wasm: the native build doesn't match baselines/gp-testrom/buttons.toml" >&2; exit 1; }
    echo "check-wasm: native $(field digest "$native") at $(field fps "$native") frames/s"
    if ! command -v wasmtime >/dev/null; then
        echo "check-wasm: wasmtime not found, so the WASM platform can't be checked. Install it with: cargo install --locked wasmtime-cli@{{wasmtime_version}}" >&2
        exit 1
    fi
    version=$(wasmtime --version | cut -d' ' -f2)
    [ "$version" = "{{wasmtime_version}}" ] || echo "check-wasm: note, wasmtime $version is not the pinned {{wasmtime_version}}"
    cargo build --release -q -p gp-wasm-check --target wasm32-wasip2
    module={{quote(target / "wasm32-wasip2" / "release" / "gp-wasm-check.wasm")}}
    wasm=$(wasmtime run "$module") || { echo "$wasm"; echo "check-wasm: the wasm32-wasip2 build doesn't match baselines/gp-testrom/buttons.toml" >&2; exit 1; }
    echo "check-wasm: wasm   $(field digest "$wasm") at $(field fps "$wasm") frames/s (wasmtime $version)"
    files=()
    for f in baselines/mosshop/*.toml; do files+=("/baselines/$(basename "$f")"); done
    echo "check-wasm: baselines/mosshop under wasmtime $version"
    wasmtime run --dir {{quote(mosshop_dir)}}::/rom --dir baselines/mosshop::/baselines "$module" baseline /rom/mosshop.nes "${files[@]}"

# Every recording in the store ($GP_STORE, else $GP_HOME/store) replayed
# natively and under wasmtime by gp-wasm-check, each ROM found by hash in
# $GP_ROM_DIR: NES images, arcade romsets by their identity, and model
# recordings from the store alone. Both must replay every recording that
# runs identically. Reads the store and the ROMs, writes nothing.
check-wasm-roms:
    #!/usr/bin/env bash
    set -euo pipefail
    store="${GP_STORE:-{{gp_home / "store"}}}"
    roms="${GP_ROM_DIR:-{{gp_home / "roms"}}}"
    cargo build --release -q -p gp-wasm-check
    echo "check-wasm-roms: natively"
    {{quote(target / "release" / "gp-wasm-check")}} replay-all "$store" "$roms"
    if ! command -v wasmtime >/dev/null; then
        echo "check-wasm-roms: wasmtime not found. Install it with: cargo install --locked wasmtime-cli@{{wasmtime_version}}" >&2
        exit 1
    fi
    cargo build --release -q -p gp-wasm-check --target wasm32-wasip2
    echo "check-wasm-roms: under wasmtime $(wasmtime --version | cut -d' ' -f2)"
    wasmtime run --dir "$store"::/store --dir "$roms"::/roms {{quote(target / "wasm32-wasip2" / "release" / "gp-wasm-check.wasm")}} replay-all /store /roms

# The open-tier baseline and Moss Hop's baselines on an x86_64 build of
# gp-wasm-check, under Rosetta on an Apple Silicon Mac: the same digests as
# the native and WASM builds. macOS only.
check-x86_64: mosshop
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$(uname -s)" != Darwin ]; then echo "check-x86_64: macOS only (Rosetta)"; exit 0; fi
    cargo build --release -q -p gp-wasm-check --target x86_64-apple-darwin
    bin={{quote(target / "x86_64-apple-darwin" / "release" / "gp-wasm-check")}}
    "$bin" | sed -n 's/^digest /check-x86_64: digest /p'
    "$bin" baseline {{quote(mosshop_rom)}} baselines/mosshop/*.toml

# The vendored emulator core is exactly its import plus our patch
# (third_party/README.md), and the check catches each kind of edit.
check-vendor:
    scripts/vendor/tetanes-core.sh --check
    scripts/test-vendor.sh

# Full sprite capture on Moss Hop (docs/capture.md, "Sprites"), end to
# end: two baseline inputs recorded into a store of its own under
# $GP_HOME/work/sprites-check, captured (Moss Hop's sprites agree with
# capture, so the proposed model must equal the template's).
sprites-mosshop: build mosshop
    #!/usr/bin/env bash
    set -euo pipefail
    work={{quote(gp_home / "work" / "sprites-check")}}
    mkdir -p "$work/store" {{quote(assets)}}
    {{gp}} assets lift {{quote(mosshop_rom)}} --map assets/mosshop.toml -o {{quote(assets)}} --force > /dev/null
    ids=()
    for b in finish-level stomp-then-pit; do
        {{gp}} input-log generate --baseline baselines/mosshop/$b.toml --out "$work/$b.log" >/dev/null
        id=$(GP_STORE="$work/store" {{gp}} --json record --rom {{quote(mosshop_rom)}} --input "$work/$b.log" --name "mosshop-$b" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["id"])')
        ids+=(--recording "$id")
    done
    GP_STORE="$work/store" {{gp}} sprites capture templates/mosshop "${ids[@]}"
    cmp templates/mosshop/model.toml {{quote(gp_home / "work" / "sprites" / "mosshop" / "model.toml")}} || { echo "sprites-mosshop: capture proposes a change to Moss Hop's model" >&2; exit 1; }

# Every version pin in the repo (the toolchain, crates, npm, the MAME
# image, wasmtime, the inspector's browser, tetanes-core) with its newest
# release, the newest the pinned toolchain can use, and what blocks the
# rest. Read only: it asks public indexes what exists and changes nothing.
# Needs the network except with --offline.
upgrades *args:
    python3 -I -B scripts/upgrades/report.py {{args}}

# gp-nes's criterion micro-benchmarks, each mean recorded as a metric
# (bench.criterion.*, docs/platform-checks.md).
bench:
    #!/usr/bin/env bash
    set -euo pipefail
    stamp={{quote(target / "criterion-started")}}
    mkdir -p {{quote(target)}}
    touch "$stamp"
    cargo bench -q -p gp-nes --bench hot_paths -- --quick
    python3 -I -B scripts/bench/criterion-metrics.py --since "$stamp" {{quote(target / "criterion")}} | while read -r name value; do
        {{gp}} metrics record --name "$name" --value "$value" --unit ns >/dev/null
    done

# Time a clean build and an incremental one, as metrics, and save cargo's
# per-crate timing report. Builds into its own target directory
# (target/timings, emptied first), so the usual one stays warm.
build-timings: build
    #!/usr/bin/env bash
    set -euo pipefail
    dir={{quote(target / "timings")}}
    rm -rf "$dir"
    ms() { python3 -I -c 'import time; print(int(time.monotonic() * 1000))'; }
    t0=$(ms)
    CARGO_TARGET_DIR="$dir" cargo build --workspace --all-targets --timings -q
    t1=$(ms)
    {{gp}} metrics record --name build.clean.duration --value $((t1 - t0)) --unit ms >/dev/null
    # One edited line in the emulator crate: what most work on gp-nes costs.
    touch crates/gp-nes/src/lib.rs
    t0=$(ms)
    CARGO_TARGET_DIR="$dir" cargo build --workspace --all-targets -q
    t1=$(ms)
    {{gp}} metrics record --name build.incremental.gp-nes.duration --value $((t1 - t0)) --unit ms >/dev/null
    mkdir -p {{quote(gp_home / "reports")}}
    cp "$dir/cargo-timings/cargo-timing.html" {{quote(gp_home / "reports" / "cargo-timing.html")}}
    python3 -I -B scripts/build-timings.py "$dir/cargo-timings/cargo-timing.html" | while read -r name value; do
        {{gp}} metrics record --name "$name" --value "$value" --unit ms >/dev/null
    done
    python3 -I -B scripts/build-timings.py --summary "$dir/cargo-timings/cargo-timing.html"
    echo "clean build and incremental gp-nes rebuild recorded; cargo's report: {{gp_home / "reports" / "cargo-timing.html"}}"

# A tree per agent, for when two or more agents edit and build at once
# (docs/agents.md, "A tree per agent"; scripts/trees/, macOS only).
# tree-new clones this checkout and its target into $GP_HOME/trees/NAME on
# branch tree/NAME, without the checkout's uncommitted changes.
tree-new NAME:
    scripts/trees/new.sh {{quote(NAME)}}

# Cherry-picks tree NAME's commits onto work here, in order, stopping at
# the first conflict with work left as it was before that pick.
tree-take NAME:
    scripts/trees/take.sh {{quote(NAME)}}

# Each tree: branch, base, commits ahead, clean or not, its own disk use,
# age; then what .done holds and the command that clears it.
tree-list:
    scripts/trees/list.sh

# Moves the stale incremental sessions of this checkout's target (or
# TARGET) into $GP_HOME/trees/.done, keeping the newest of each crate and
# any a build holds; --dry-run says what it would move. Deletes nothing.
tree-prune *ARGS:
    scripts/trees/prune.sh {{ARGS}}

# Moves a taken tree to $GP_HOME/trees/.done and deletes its branch, once
# every one of its commits' patches is on work.
tree-done NAME:
    scripts/trees/done.sh {{quote(NAME)}}
