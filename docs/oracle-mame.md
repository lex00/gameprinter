# The MAME oracle

Our own arcade emulators get held to MAME frame by frame, the way gp-nes was held to Mesen in the old repo. This is the reference side: MAME in a pinned Docker image, playing an input log on a romset from power-on and writing what every frame shows. The first game is Tapper, MAME's `rbtapper` set.

## The licence boundary

MAME is GPL-2.0+ as a whole. Here it runs only as an external program, in its own image, installed from Debian's package. Nothing in this repo links, vendors or commits MAME code. The capture script, `scripts/oracle/mame-capture.lua`, is ours: MAME loads it at run time.

ROMs stay where the owner keeps them. The romset zip is mounted read-only into the container for one run and never goes into the image or a repo. Everything a capture writes (RAM, pictures, hashes) is derived from the ROM, so it goes under `$GP_HOME/work/oracle/`, and `mame-record` refuses any other place.

## Running it

| Step | Command |
|---|---|
| Build the image, once per architecture | `just mame-build`, or `just mame-build linux/amd64` |
| Run a capture | `just mame-record ~/Downloads/rbtapper.zip ../games/tapper/inputs/oracle/first.input tapper-first` |
| Fewer or no PNGs | add a fourth argument: `90` for one every 3 seconds, `0` for none |
| The speakers too | add a fifth argument, `1`: MAME records what reaches the speakers as `sound.wav` (48 kHz, 16-bit stereo, about 11 MB a minute) |

OUT is a folder name under `$GP_HOME/work/oracle/` that doesn't exist yet. The recipe prints the frame count, the time taken and the number of input mismatches (see below). To check determinism, run the same log twice into two folders and compare their `SHA256SUMS` files.

Neither recipe is part of `just check`.

## The image

| | |
|---|---|
| Dockerfile | `docker/mame/Dockerfile`, tagged `gameprinter-mame:0.276-arm64` or `-amd64` |
| Base | `debian:trixie-slim`, pinned by the digest of its multi-arch index |
| MAME | Debian 13's own package, `mame` and `mame-data` at `0.276+dfsg.1-1+deb13u1`. MAME 0.276 lists `rbtapper` ("Tapper (Root Beer)") |
| Other packages | Whatever `mame` depends on, from snapshot.debian.org at `20261104T212339Z`, the timestamp the base image names. So every package is the same version whenever the image is built |
| Size | About 940 MB. Debian's `mame` pulls in SDL, Qt and Mesa even though nothing here draws to a screen |
| Headless | `-video none -sound none`, with SDL's dummy video and audio drivers. No host input devices (`-keyboardprovider none` and the like), so only the script presses anything |

Building from source with only the MCR driver would make a smaller image, but Debian's package was recent enough and runs Tapper, so that's what this uses.

## How a run is pinned

| What | How |
|---|---|
| Configuration | `-noreadconfig` reads no ini files, `-noplugins` loads no plugins (so no hiscore plugin), `-nocheat`, `-noautosave` |
| cfg and NVRAM | Both folders are a tmpfs inside the container, empty at the start of each run. Tapper's work RAM at `e000` is battery-backed NVRAM; with no file, MAME fills it with `ff` (the driver's `DEFAULT_ALL_1`) |
| DIP switches | mcr.cpp's defaults: demo sounds on, upright cabinet, one coin meter. Nothing can change them (no cfg, no ini), and the script checks each one against its default and stops if one differs. Port `ip3` in every frame record holds the switch bank as the game reads it |
| Random numbers | MAME's own generator starts from a fixed seed (`0x9d14abd7` in `running_machine`), and Tapper's driver doesn't use the wall clock. The only clock MAME reads is for real-time-clock chips, and the MCR board has none |
| Speed | `-nothrottle -frameskip 0`: MAME runs as fast as it can and draws every frame |

## The input log

gameprinter's own input log is NES pads (`RLDUTSBA`), which can't say "coin". So the oracle has a small text format of its own:

```text
gp-arcade-input 0
system rbtapper
columns CSRLDUT
900 .......
6 C......
54 .......
6 .S.....
20 ......T
```

- The first line is the format and its version.
- `system` is MAME's name for the set, and must match the zip's name.
- `columns` lists the controls, which must be the script's list for that system. Tapper's are coin 1, start 1, right, left, down, up and tap, `CSRLDUT`. A log may add the tilt switch as an eighth column, `CSRLDUTX`.
- `joystick 4way`, before the frames, sends the joystick's columns through MAME's 4-way filter, as a player's joystick would be (see "The joystick" below). Without it, or with `joystick direct`, they reach the ports as the log holds them.
- Each other line is a frame count, then one character per column: the column's letter when held, `.` when not.
- `#` starts a comment.

The lines run from frame 1. Frame 1 must hold nothing (see below). Player 2's controls, coin 2 and service aren't in version 0.

## What a frame is

MAME ends a video frame when the primary screen's VBLANK starts. At that point `video_manager::frame_update` finishes the screen's picture and calls the machine's frame notifiers. Tapper's screen runs at 30 Hz, so a capture has 30 frames a second.

- Frame 0 is power-on. The script runs at emulated time zero, after the reset and before any instruction.
- Frame n is the state at the n-th frame notifier, after emulating from the end of frame n-1. Frame 1 is a little shorter than the rest, since the first VBLANK comes before a full period has passed.
- MAME's input system has its own frame notifier, which runs before the script's. Only that notifier copies a value the script sets into the ports the game reads. So the script sets the log's frame n+2 at the end of frame n, and the game sees it during frame n+2. Nothing set by a script can reach frame 1, so the log's frame 1 must be empty.
- Each record holds the input ports as MAME had them during that frame, read back from MAME, not copied from the log. `buttons` is those ports turned back into the log's letters. If it differs from the log, `input_mismatches` in `capture.txt` counts it. A coin the game has locked out, for example, wouldn't reach the port, and with `joystick 4way` every frame the filter changed counts.
- A soft reset (the watchdog's) doesn't end the capture. MAME runs the autoboot script again after every reset, in the same Lua state, so the script does nothing the second time and its frame notifier goes on counting.

## The joystick

Tapper's joystick is `PORT_4WAY` in mcr.cpp. MAME filters it in `digital_joystick::frame_update` (ioport.cpp): opposing directions cancel, a diagonal keeps the direction that just changed, a diagonal reached from rest or from the other diagonal keeps the horizontal one, and a diagonal held on keeps what it chose. The filter only acts on what a field's input sequence says is pressed: a value a script sets with `set_value` skips it. So by default the oracle's log reaches the board as written, diagonals included, and a log with `joystick 4way` presses each direction through its sequence instead (`NOT KEYCODE_A`, which reads as pressed with no keyboard attached), so MAME filters it as a player's keys. gp-arcade's `FourWay` is a port of the filter: the oracle reader applies it to `joystick 4way` logs, and the mechanic page's player applies it to what a person holds, keeping what reached the board in the clip's log.

## The output

A folder under `$GP_HOME/work/oracle/`:

| File | What |
|---|---|
| `capture.txt` | MAME's version, the system, the frame count, the refresh rate, the picture size and hash, the DIP check, the number of input mismatches, and the layout of `ram.bin` |
| `frames.tsv` | One line per frame, with a header line (columns below) |
| `ram.bin` | One fixed-size record per frame, frame 0 first, 5,760 bytes each (layout below) |
| `ay.tsv` | One line per frame, with a header line: the frame, then the sound CPU's writes to its two AY-8910s in that frame, in order (below) |
| `sound.wav` | With the fifth argument only: the speakers, left and right, as MAME's `-wavwrite` writes them |
| `shots/frame-NNNNNN.png` | The picture of every Nth frame, from frame 0, written by MAME at the screen's native 512x480 |
| `SHA256SUMS` | A digest of every file above, to compare two runs |
| `mame.log` | MAME's own output. Left out of `SHA256SUMS` |

The columns of `frames.tsv`:

| Column | What |
|---|---|
| `frame` | 0 for power-on, then 1, 2, ... |
| `time` | MAME's emulated time at the frame's end, as seconds and attoseconds (`0.033...`) |
| `buttons` | The ports during this frame, in the log's letters; `-` for frame 0 |
| `ip0` to `ip4` | The SSIO input ports as the game reads them during this frame, in hex, active low. `ip0` is coins, starts, tilt and service; `ip1` is player 1; `ip2` player 2; `ip3` the DIP switches; `ip4` unused |
| `picture` | A hash of the frame's picture (below) |
| `main_pc`, `ssio_pc` | The two Z80s' program counters at the boundary. These depend on where MAME's scheduler stops each CPU, so they're for reading, not for comparing |
| `shot` | The PNG's path, or `-` |

The layout of each `ram.bin` record:

| Offset | Size | What |
|---|---|---|
| 0 | 2048 | Main CPU `e000-e7ff`, work RAM (the NVRAM) |
| 2048 | 512 | Main CPU `e800-e9ff`, sprite RAM |
| 2560 | 2048 | Main CPU `f000-f7ff`, video RAM |
| 4608 | 128 | Main CPU `f800-f87f`, palette RAM, read from its memory share because the bus can't read it |
| 4736 | 1024 | Sound CPU `8000-83ff`, the SSIO board's RAM |

The main board's ranges are mcr.cpp's `cpu_91490_map`; the sound board's is midway_sound.cpp's `ssio_map`.

**The AY writes.** A write tap on the sound CPU's program space sees every write to `a000-bfff`. midway.cpp's `ssio_map` puts the first AY at `a000` and the second at `b000`, each with its address latch at offset 0 and its data latch at offset 2, mirrored over `0ffc`, so the tap keeps writes whose offset ends in 0 or 2. Each is written as the chip, `a` or `d` and the value in hex, a space between: `0a07 0d38` selects the first chip's register 7 and writes `38` to it. A frame with none has `-`. Captures made before the tap have no `ay.tsv`.

**The picture hash.** The script asks MAME for the frame as 32-bit pixels, `0xAARRGGBB`, in rows from the top, at 512x480. It then takes FNV-1a over 64 bits, one pixel at a time, using each pixel's 24-bit `0xRRGGBB` with alpha left out. h starts at `0xcbf29ce484222325`, and for each pixel h = (h XOR rgb) * `0x100000001b3`, modulo 2^64. It works on whole pixels, not bytes, so our emulator can compute the same number from its own picture without matching MAME's pixel format.

## Captures the repo names

A capture is derived from the ROM, so it is never in a repo. Each game's `oracle/mame-captures.toml`, in its folder of the games checkout, names the captures gp holds gp-arcade to on that game, with only what it takes to make each one again and the hash it must come out with. The tool knows no game by name, so it keeps no captures file of its own; `gp oracle golden --against NAME` looks in every game's, and the games repo's `just mame`, run in a game's folder, plays every capture it names on gp-arcade (with this repo's compare example, from `GAMEPRINTER`, else `../gameprinter`). The game's `oracle/mame-controls.lua` holds the control table the capture script reads for its sets (columns, ports and RAM, from MAME's source), which `just mame-record` finds beside the log's game folder.

| Field | What |
|---|---|
| `name` | The folder under `$GP_HOME/work/oracle/` the capture is kept in on each machine |
| `system` | MAME's name for the romset (roms.toml's `system`) |
| `mame` | The MAME version that made it, the image's |
| `input`, `input_sha256` | The input log, from the game's folder (its `inputs/oracle/`), and its SHA-256, so a changed log is caught |
| `frames` | How many frames it runs |
| `sha256` | The capture's hash: the SHA-256 of the digest lines (`HASH  ./FILE`, as `shasum -a 256` prints them) of `ay.tsv`, `capture.txt`, `frames.tsv` and `ram.bin`, those it has, in that order. For a capture made with no pictures and no WAV, it is the SHA-256 of its `SHA256SUMS` |

The same file's `[[replay]]` rows, each a `name` and an `input`, are the captures `gp oracle board` replays against the board (below, "Checks of a game against its ROM"): captures made once by hand and kept on this machine, with no hash, each skipped where it isn't there.

To make one: `just mame-build` once, then `just mame-record $GP_ROM_DIR/arcade/SYSTEM.zip INPUT NAME 0`. The `0` asks for no pictures, which would change `frames.tsv` and `capture.txt`. A gp that finds a capture missing prints that command with the romset's path, and one that finds a capture whose hash isn't the file's refuses it and says the same.

| Command | What |
|---|---|
| `gp oracle golden ID --against NAME` | ID is a gp-arcade recording (`gp record --rom ZIP --input INPUT`). The capture must be one the file names, with its hash; the recording must be of its romset and have run its input. Then the recording plays on gp-arcade against the capture, and if every frame matches, a verdict object (the capture's name, hash, MAME version and input, and the comparison) goes in the store and the recordings log gets a golden entry naming it. Otherwise it prints the frames that differ and exits 1 |
| `gp oracle check GAME/oracle/mame-captures.toml` | Each capture's input on gp-arcade against the capture, every frame, with no store. A capture whose romset or folder isn't on this machine is skipped, the folder's with the command that makes it; a wrong hash, a changed input or a frame that differs fails it (exit 1). NES baselines given with it are checked as before |

`gp oracle check` takes a TOML file with `[[capture]]` tables as a captures file and any other as a baseline.

## Checks of a game against its ROM

`gp oracle board GAME` runs, from an arcade game's folder in the games checkout, the checks that need the game's own ROM. The tool's tests never run them: they play only made-up sets (gp_arcade::testrom), and the same checks are tested there on those (gp_arcade::checks). Each set is found in `$GP_ROM_DIR` by its identity (or `--rom ZIP`), each capture under `$GP_HOME/work/oracle/NAME`; a check without its set, capture or file is skipped with why. It exits 1 when a check fails and 2 when every one was skipped. A flag picks checks; none runs them all.

| Flag | Check |
|---|---|
| `--board` | Each `[[replay]]` capture's input log played on the board from power-on matches MAME on every frame (RAM, ports, picture, and the AY writes with `ay.tsv`); with `sound.wav`, the speakers' samples are as many, none more than one step apart and fewer than 1 in 100000 apart; a 4-way log's filter changes some frame; a log whose watchdog runs out resets the board, snapshots over the next 20 frames restore exactly, and the game reads its inputs on over 300 frames after. On the game's first set here: a snapshot at frame 320 put back into a machine that ran on, and a fresh run, end alike at frame 410 (a coin at 300); and over 300 idle frames from power-on the runtime's frame event says the game read its inputs on over half |
| `--sound` | The first `[[replay]]` log, up to 1500 frames, on the whole board, and the latch writes that reached its sound board fed to a sound board of its own: the same AY writes and samples every frame, with some latch writes, AY writes and loud samples |
| `--dasm` | On the game's first set here, 900 frames (a coin at 600, Start at 666), traced every 30th frame and the last 30: every instruction either CPU runs is followed by the one its decoded length and flow say, unless an interrupt comes between; over 100000 pairs |
| `--harvest` | The game's `harvest.toml`: `set`, then `[[fact]]` (`path`, `value` when given), `[[list]]` (`path`, `starts_with`), `[[dispatch]]` (`at`, `subject`, `cases`) and `[[machine]]` (`byte`, `transitions` as `[from, to, routine]`). The static harvest of that set's main CPU must find each; it lists every one it missed |

## Holding gp-arcade to it

`crates/gp-arcade` is our own Tapper, and our own Donkey Kong. Its compare example plays a capture's input log and checks every frame's RAM, input ports and picture hash against the capture, stopping at the first difference and saying what it is:

```text
cargo run --release -p gp-arcade --example compare -- \
    --rom ~/Downloads/rbtapper.zip \
    --capture ~/.gameprinter/work/oracle/tapper-first-a \
    --log ../games/tapper/inputs/oracle/first.input
```

When the capture has an `ay.tsv`, the AY writes are compared too, frame by frame. `--all` runs to the end and counts the frames that differ in each way. `--png DIR --at N` writes our picture of frame N beside MAME's shot and a third panel with the differing pixels in red; DIR goes outside the repo, since the pictures show the game. `--dump N` prints frame N's differing RAM rows and both CPUs' registers, and `--trace N` every instruction both CPUs start in frame N.

| Capture | Input log | Frames | Result |
|---|---|---|---|
| `tapper-first-a` | `tapper-first.input` | 1511 | all match |
| `tapper-deaths-a` | `tapper-deaths.input` | 6095 | all match |
| `tapper-first-sound` | `tapper-first.input` | 1511 | all match, AY writes too (3,500 writes) |
| `tapper-m3-gameover-ay` (set `tapper`) | `tapper-gameover.input` | 5351 | all match, AY writes too (18,212 writes) |
| `tapper-m3-five-ay` (set `tapper`) | `tapper-five-levels.input` | 10934 | all match, AY writes too (109,838 writes) |
| `tapper-m3-eight-ay` (set `tapper`) | `tapper-eight-levels.input` | 18001 | all match, AY writes too (342,346 writes) |
| `tapper-m3b-cycle` (set `tapper`) | `tapper-cycle.input` | 27819 | all match, AY writes too (489,996 writes) |
| `tapper-watchdog-b` | `tapper-watchdog.input` | 2023 | all match, AY writes too (5,462 writes), the watchdog's reset at frame 684 included; the speakers too (10 of 6,468,480 samples one step apart) |
| `tapper-diagonal-a` | `tapper-diagonal.input` | 1167 | all match, AY writes too (5,390 writes); diagonals reach the board as held |
| `tapper-diagonal-4way-a` | `tapper-diagonal-4way.input` | 1167 | all match, AY writes too (5,338 writes); MAME's 4-way filter changed 160 frames, and `FourWay` changes the same |

The `tapper-*` plays of milestone 3 were made by the game's auto-player (now a game-side driver in its folder, which `gp mechanic autoplay` runs), a player that reads the board's RAM and decides each frame's presses: coin and start, then serving, catching mugs and taking tips. tapper-eight-levels clears eight levels (the saloon, the sports bar and three punk bar levels) and both bonus rounds. tapper-cycle, from the player's search, clears levels 1 to 15 (the saloon, the sports bar, the punk bar, the space bar and the saloon again as the game cycles) and wins bonus rounds 1 to 5. The speakers on tapper-five-levels (`tapper-m3-five-sound`, 6 minutes) differ from MAME's WAV by at most one step of 16 bits, as on tapper-first.

tapper-watchdog makes the watchdog run out from the game's own code. Tapper checks the tilt switch in the CTC's channel 1 interrupt (0158 in rbtapper and tapper): while the switch is held it feeds the watchdog, and once it's let go it jumps to itself with interrupts off. So a tilt during play hangs the game, and 16 frames later the watchdog resets the board as MAME's soft reset does: every device's reset in MAME's order, the RAM, the palette and the screen's timing kept. The game then tests its RAM again, goes back to attract mode and takes a second coin. Two things about the reset were found only by comparing with MAME's WAV: the sound devices are brought up to the reset's time before they reset (`device_sound_interface::interface_pre_reset`), so the speaker samples before it keep the volumes from before, and that update ends at the 48 kHz sample its time rounds down to.

The sound example plays a capture's log with the sound on and compares the speakers with the capture's `sound.wav`:

```text
cargo run --release -p gp-arcade --example sound -- \
    --rom ~/Documents/roms/arcade/rbtapper.zip \
    --capture ~/.gameprinter/work/oracle/tapper-first-sound \
    --log ../games/tapper/inputs/oracle/first.input
```

On `tapper-first-sound`, 2,415,360 samples a speaker (50.3 seconds), 5 of the 4,830,720 differ, each by one step of 16 bits; the rest are equal. gp-arcade makes the sound the way MAME 0.276 does: each AY's 250 kHz samples with a write landing at the first sample at or after its time, MAME's 50 Hz stream updates with the gains as they stand at each, its default resampler to 48 kHz, and its 16-bit mix. The one-step differences look like float rounding in the order the mixer adds the channels. One thing was found only by comparing: MAME's speakers get each 48 kHz sample one sample after the resampler makes it, so gp-arcade holds each back one sample too.

`cargo test -p gp-arcade` runs the comparisons, and the sound one on `tapper-first-sound`, when the romset and the captures are present, and skips them otherwise.

### Donkey Kong's board

The same two examples hold Donkey Kong's board (`dkong`) to MAME. `--mame 0.264` or `--mame 0.221` times the board as that MAME did (docs/sources.md, "Boards"); without it the board is timed as the oracle's 0.276.

| Capture | MAME | Input log | Frames | Result |
|---|---|---|---|---|
| `dkong-first-a` | 0.276 | `first.input` | 2295 | all match: RAM, input ports, picture hash |
| `dkong-idle-a` | 0.276 | `idle.input` | 1801 | all match |
| `dkong-first-264` | 0.264 | `first.input` | 2295 | all match |
| `dkong-idle-264` | 0.264 | `idle.input` | 1801 | all match |
| `dkong-first-wav` | 0.276 | `first.input` | 2295 | the speaker's 1,816,320 samples all equal |

The 0.264 captures were made with Ubuntu 24.04's MAME package in a throwaway image; `docker/mame` builds 0.276 only.

The game never flips the screen in an upright cabinet and never sets the second sprite bank, so those were checked another way: a MAME 0.276 run in which a script writes the flip, sprite bank and palette bank latches through all 16 combinations, 50 frames each. The board, poked the same way (`Dkong::poke`), draws the same picture on all 2,400 frames.

A real recording is the longer check. `--inp FILE.inp` plays a MAME recording to its end and prints the game's mode, lives, level and score; `--check DIR` compares it with MAME's own playback of the recording (112 bytes of every frame and the whole RAM each 1000 frames):

```text
cargo run --release -p gp-arcade --example compare -- \
    --rom ~/Documents/roms/arcade/dkong.zip --mame 0.264 \
    --inp RECORDING.inp --check ~/.gameprinter/work/oracle/dkong-wolf260-264
```

| Recording made with | Timing | Frames | Result |
|---|---|---|---|
| WolfMAME 0.260 | 0.264 | 639,839 | plays to its end at its score; against MAME 0.264's playback no frame's bytes differ |
| WolfMAME 0.241 | 0.264 | 690,600 | plays to its end at its score |
| WolfMAME 0.221 | 0.221 | 748,992 | plays to its end at its score |
| WolfMAME 0.217 | 0.221 | 679,988 | plays to its end at its score |
| WolfMAME 0.200, 0.153 | any | | loses sync: not played yet |

MAME 0.264 itself loses the 0.217 and 0.221 recordings at the frames the board's 0.264 timing does, and 0.276 loses them all: a recording plays only on the timing of the MAME that made it. The sound circuit's reset at a watchdog reset and its output compressor are ported and not yet held to a capture, since no log reaches either. Its samples are equal to MAME's arm64 build on an arm64 Mac; they depend on the machine's math library and fused multiply-add, so another machine's may differ in a last bit.
