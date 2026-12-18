#!/bin/bash
# Self-test for .githooks/pre-commit, run in a throwaway repo so the real
# index is never touched. Every file here is synthetic; no game data.
set -euo pipefail

hook="$(cd "$(dirname "$0")/.." && pwd)/.githooks/pre-commit"
repo="$(mktemp -d)"
data="$(mktemp -d)"
trap 'rm -rf "$repo" "$data"' EXIT
# A made-up ROM (seeded random bytes in an iNES header), registered in this
# repo's roms/, so the ROM-bytes-in-text check has something to find.
export GP_HOME="$data/home" GP_ROM_DIR="$data/roms"
mkdir -p "$GP_ROM_DIR"
python3 -I -B - "$GP_ROM_DIR/made up.nes" "$data/bytes16.txt" "$data/bytes15.txt" "$data/sha256" <<'PY'
import hashlib, random, sys
body = random.Random(7).randbytes(16384 + 8192)
open(sys.argv[1], "wb").write(b"NES\x1a\x01\x01\x01" + bytes(9) + body)
open(sys.argv[2], "w").write("const T: [u8; 16] = [" + ", ".join(f"0x{b:02X}" for b in body[100:116]) + "];\n")
open(sys.argv[3], "w").write("const T: [u8; 15] = [" + ", ".join(f"0x{b:02X}" for b in body[100:115]) + "];\n")
open(sys.argv[4], "w").write(hashlib.sha256(body).hexdigest())
PY
# A made-up arcade set: two chips of seeded random bytes, as a romset zip in
# the ROM folder and listed in this repo's .githooks/guarded-roms.toml.
mkdir -p "$GP_ROM_DIR/arcade"
python3 -I -B - "$GP_ROM_DIR/arcade/madeup.zip" "$data" <<'PY'
import hashlib, random, sys, zipfile
chips = [("made.1a", random.Random(8).randbytes(4096)), ("made.2a", random.Random(9).randbytes(4096))]
with zipfile.ZipFile(sys.argv[1], "w") as z:
    for n, d in chips:
        z.writestr(n, d)
d = sys.argv[2]
open(f"{d}/chip.bin", "wb").write(chips[0][1])
open(f"{d}/chip16.txt", "w").write("\n".join(" ".join(f"{b:02x}" for b in chips[1][1][i:i + 8]) for i in (512, 520)) + "\n")
open(f"{d}/chips.toml", "w").write("".join(
    f'[[chip]]\nset = "madeup"\nname = "{n}"\nregion = "main"\noffset = {i * 4096}\nsize = 4096\nsha1 = "{hashlib.sha1(c).hexdigest()}"\n'
    for i, (n, c) in enumerate(chips)))
PY
cd "$repo"
mkdir roms
printf '[[source]]\nid = "madeup"\nsha256 = "%s"\n' "$(cat "$data/sha256")" > roms/nes.toml
git init -q
git config user.email test@example.invalid
git config user.name "hook test"
git config core.hooksPath "$(dirname "$hook")"

failures=0
expect() {
  local want="$1" label="$2" file="$3"
  git add -f "$file"
  if git commit -q -m "$label" >/dev/null 2>&1; then got=accept; else got=reject; fi
  git reset -q --hard >/dev/null 2>&1 || true
  git rm -q --cached -f "$file" >/dev/null 2>&1 || true
  rm -f "$file"
  if [ "$got" = "$want" ]; then
    echo "ok    $label ($got)"
  else
    echo "FAIL  $label: wanted $want, got $got"
    failures=$((failures + 1))
  fi
}

printf 'NES\x1a\x02\x01\x00\x00' > disguised.txt
expect reject "iNES header in a .txt file" disguised.txt

printf 'NESM\x1a\x01' > tune.dat
expect reject "NSF header in a .dat file" tune.dat

printf '\x01*NINTENDO-HVC*' > disk.bin.txt
expect reject "FDS header in a .txt file" disk.bin.txt

printf 'hello' > fake.nes
expect reject ".nes extension" fake.nes

printf 'save' > slot.state
expect reject "save state extension" slot.state

printf 'made up' > hack.ips
expect reject "ROM patch extension" hack.ips

printf 'PATCH\x00\x00\x10\x00\x01\x41EOF' > patch.txt
expect reject "IPS patch contents in a .txt file" patch.txt

printf 'BPS1\x80\x80\x80' > notes.dat
expect reject "BPS patch contents in a .dat file" notes.dat

head -c 2000000 /dev/zero > big.dat
expect reject "file over 1MB" big.dat

head -c 40000 /dev/urandom > prg.dat
expect reject "headerless binary blob (a raw PRG dump has no magic bytes)" prg.dat

head -c 1100000 < <(yes "a line of text") > big.txt
expect reject "text file over 1MB" big.txt

mkdir -p .githooks art
printf 'art/*.png\n' > .githooks/binary-allowlist
printf '\x89PNG\r\n\x1a\n\x00\x00' > art/logo.png
expect accept "binary file on the allowlist" art/logo.png
printf '\x89PNG\r\n\x1a\n\x00\x01' > elsewhere.png
expect reject "binary file not on the allowlist" elsewhere.png
rm -rf .githooks art

printf 'plain notes\n' > notes.md
expect accept "ordinary small text file" notes.md

cp "$data/bytes16.txt" table.rs
expect reject "16 bytes of a registered ROM written as hex in source" table.rs
cp "$data/bytes15.txt" table.rs
expect accept "15 bytes of a registered ROM" table.rs
cp "$data/bytes16.txt" table.rs
GP_ROM_DIR="$data/none" expect accept "16 bytes of a ROM, with no ROM folder" table.rs

# Arcade chips: guarded by SHA-1 from .githooks/guarded-roms.toml.
mkdir -p .githooks art
cp "$data/chips.toml" .githooks/guarded-roms.toml
printf 'art/*.png\n' > .githooks/binary-allowlist
git add .githooks && git commit -q --no-verify -m "the made-up set's hashes" >/dev/null
cp "$data/chip.bin" art/title.png
expect reject "an arcade chip on the binary allowlist, by its SHA-1" art/title.png
cp "$data/chip.bin" art/title.png
GP_ROM_DIR="$data/none" expect reject "an arcade chip by its SHA-1, with no ROM folder" art/title.png
cp "$GP_ROM_DIR/arcade/madeup.zip" set.zip
expect reject "a romset zip" set.zip
cp "$data/chip16.txt" chip.md
expect reject "16 bytes of an arcade chip typed out as a hex table" chip.md
cp "$data/chip16.txt" chip.md
GP_ROM_DIR="$data/none" expect accept "16 bytes of an arcade chip, with no romset here (hashes only)" chip.md
git rm -q -r --cached .githooks >/dev/null && git commit -q --no-verify -m "made-up set gone" >/dev/null
rm -rf .githooks art

# The package scan: a package folder goes through $GP, and a failing scan or
# no gp refuses the commit. Shims stand in for gp; the scan's own tests are in
# crates/gp-cli (gameprinter repo).
printf '#!/bin/sh\necho "ROM comparison: shim"\nexit 0\n' > "$data/gp-pass"
printf '#!/bin/sh\necho "needs rewrite (1)"\nexit 1\n' > "$data/gp-fail"
chmod +x "$data/gp-pass" "$data/gp-fail"
mkdir -p pk
printf '[package]\nname = "x/y"\n' > pk/package.toml
GP="$data/gp-pass" expect accept "a package folder the scan passes" pk/package.toml
mkdir -p pk
printf '[package]\nname = "x/y"\n' > pk/package.toml
GP="$data/gp-fail" expect reject "a package folder the scan fails" pk/package.toml
mkdir -p pk
printf '[package]\nname = "x/y"\n' > pk/package.toml
GP="$data/none" expect reject "a package folder with no gp to scan it" pk/package.toml
rm -rf pk

# A merge without conflicts runs pre-merge-commit, not pre-commit: it must
# refuse the ROM a side branch brings in (committed there with --no-verify).
base=$(git symbolic-ref --short HEAD)
git commit -q --allow-empty --no-verify -m "merge base" >/dev/null
git checkout -q -b side
cp "$GP_ROM_DIR/made up.nes" side.nes
git add -f side.nes && git commit -q --no-verify -m "a ROM on a side branch" >/dev/null
git checkout -q "$base"
git commit -q --allow-empty --no-verify -m "main moves on" >/dev/null
if git merge -q --no-ff -m "merge side" side >/dev/null 2>&1; then got=accept; else got=reject; fi
git merge --abort >/dev/null 2>&1 || true
git reset -q --hard >/dev/null 2>&1 || true
if [ "$got" = reject ]; then
  echo "ok    a merge that brings in a ROM ($got)"
else
  echo "FAIL  a merge that brings in a ROM: wanted reject, got $got"
  failures=$((failures + 1))
fi

# commit-msg: a subject of 72 characters or fewer, the detail in the body
# (GitHub issue 194).
subject_case() {
  local want="$1" label="$2" msg="$3"
  if git commit -q --allow-empty -m "$msg" >/dev/null 2>&1; then got=accept; else got=reject; fi
  if [ "$got" = "$want" ]; then
    echo "ok    $label ($got)"
  else
    echo "FAIL  $label: wanted $want, got $got"
    failures=$((failures + 1))
  fi
}
s72=$(printf 'a%.0s' $(seq 72))
subject_case accept "a subject of 72 characters" "$s72"
subject_case reject "a subject of 73 characters" "${s72}b"
subject_case accept "a short subject with a long body" "$(printf 'short subject\n\n%s%s%s' "$s72" "$s72" "$s72")"
subject_case accept "72 characters that are not all one byte" "$(printf 'é%.0s' $(seq 72))"

# The range check over a push's commits: only commits after the floor.
checker="$(dirname "$hook")/../scripts/check/commit-subjects.py"
git commit -q --allow-empty --no-verify -m "${s72}b" >/dev/null
old=$(git rev-parse HEAD)
git commit -q --allow-empty -m "a short subject" >/dev/null
if python3 -I -B "$checker" "$old" >/dev/null 2>&1; then got=accept; else got=reject; fi
[ "$got" = accept ] && echo "ok    a push whose commits are short ($got)" || { echo "FAIL  a push whose commits are short: got $got"; failures=$((failures + 1)); }
if python3 -I -B "$checker" "$old^" >/dev/null 2>&1; then got=accept; else got=reject; fi
[ "$got" = reject ] && echo "ok    a push that adds a long subject ($got)" || { echo "FAIL  a push that adds a long subject: got $got"; failures=$((failures + 1)); }

[ "$failures" -eq 0 ] || { echo "$failures hook checks failed"; exit 1; }
