//! The package scan on made-up ROMs and packages: no game's bytes.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use sha2::{Digest, Sha256};

use super::rom_match::{self, Kind, RomIndex};
use super::{Bucket, Package, Source, fields, roms, scan, transcribe};

/// A made-up NROM image: 16 KB of PRG and 8 KB of CHR of xorshift noise,
/// with a routine at PRG 0x0100 ($8100) and two tables.
fn made_up_rom() -> Vec<u8> {
    let mut x: u32 = 0x1234_5678;
    let mut data: Vec<u8> = (0..16384 + 8192)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 24) as u8
        })
        .collect();
    // LDA $5E; CMP #$10; BCC +4; LDA #$20; STA $68; LDA $0233; AND #$80;
    // BEQ +2; INC $8A; LDA #$FF; STA $72; CMP #$30; RTS
    let routine = [
        0xA5, 0x5E, 0xC9, 0x10, 0x90, 0x04, 0xA9, 0x20, 0x85, 0x68, 0xAD, 0x33, 0x02, 0x29, 0x80,
        0xF0, 0x02, 0xE6, 0x8A, 0xA9, 0xFF, 0x85, 0x72, 0xC9, 0x30, 0x60,
    ];
    data[0x100..0x100 + routine.len()].copy_from_slice(&routine);
    data[0x800..0x800 + TABLE.len()].copy_from_slice(&TABLE);
    // A pointer table: $8123, $8456, $879A, $8BCD.
    data[0x880..0x888].copy_from_slice(&[0x23, 0x81, 0x56, 0x84, 0x9A, 0x87, 0xCD, 0x8B]);
    let mut rom = b"NES\x1a\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00".to_vec();
    rom.extend(data);
    rom
}

const TABLE: [u8; 12] = [11, 12, 13, 21, 22, 23, 24, 25, 26, 30, 31, 156];

fn data(rom: &[u8]) -> &[u8] {
    &rom[16..]
}

fn matches(text: &str, rom: &[u8]) -> Vec<rom_match::Match> {
    let nums = rom_match::numbers(text);
    let lexed = fields::lex(text);
    let groups = super::groups_of(&nums, &lexed.groups);
    let idx = RomIndex::new("rom", data(rom), 16384);
    rom_match::scan_text(&nums, &groups, &idx, (nums.len() * 3).max(1) as f64)
}

/// The mark a kept scan is read under names the scan's rules: the number
/// and the text of every file of the scan's own code, so a change of either
/// is another mark and a build from the same code has the same. The list is
/// held to the files there are, so a detector added in a new file cannot be
/// left out of it.
#[test]
fn the_scans_mark_names_its_rules_number_and_every_file_of_its_own_code() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut there = vec!["package.rs".to_owned(), "package/scan.rs".to_owned()];
    for e in fs::read_dir(src.join("package/scan")).unwrap() {
        let name = e.unwrap().file_name().to_string_lossy().into_owned();
        // The tests decide nothing a scan finds.
        if name != "tests.rs" {
            there.push(format!("package/scan/{name}"));
        }
    }
    there.sort();
    let named: Vec<&str> = super::SOURCES.iter().map(|(n, _)| *n).collect();
    assert_eq!(named, there, "SOURCES names the scan's files, sorted");
    for (name, text) in super::SOURCES {
        assert_eq!(
            fs::read(src.join(name)).unwrap(),
            text,
            "{name} is the file named"
        );
    }
    // Every module of the scan is one of those files.
    for line in include_str!("../scan.rs").lines() {
        if let Some(m) = line
            .strip_prefix("mod ")
            .and_then(|m| m.strip_suffix(';'))
            .filter(|m| *m != "tests")
        {
            assert!(
                named.contains(&format!("package/scan/{m}.rs").as_str()),
                "{m}"
            );
        }
    }

    let mark = super::mark_of(super::RULES, &super::SOURCES);
    assert_eq!(super::rules_mark(), mark);
    assert_eq!(
        mark,
        super::mark_of(super::RULES, &super::SOURCES),
        "the same again"
    );
    assert!(mark.starts_with(&format!("{}:", super::RULES)), "{mark}");
    assert_eq!(
        mark.len(),
        format!("{}:", super::RULES).len() + 32,
        "{mark}"
    );
    assert_ne!(
        mark,
        super::mark_of(super::RULES + 1, &super::SOURCES),
        "the number"
    );
    // One byte of any file changed, a file renamed, or one left out.
    for k in 0..super::SOURCES.len() {
        let mut changed = super::SOURCES[k].1.to_vec();
        changed[0] ^= 1;
        let mut other: Vec<(&str, &[u8])> = super::SOURCES.to_vec();
        other[k].1 = &changed;
        assert_ne!(mark, super::mark_of(super::RULES, &other), "{}", other[k].0);
        let mut other: Vec<(&str, &[u8])> = super::SOURCES.to_vec();
        other[k].0 = "package/scan/other.rs";
        assert_ne!(mark, super::mark_of(super::RULES, &other), "renamed");
        let mut other: Vec<(&str, &[u8])> = super::SOURCES.to_vec();
        other.remove(k);
        assert_ne!(mark, super::mark_of(super::RULES, &other), "left out");
    }
    // A name's end is not the next text's start.
    assert_ne!(
        super::mark_of(1, &[("ab", b"c".as_slice())]),
        super::mark_of(1, &[("a", b"bc".as_slice())])
    );
}

#[test]
fn numbers_reads_literals_not_words_or_floats() {
    let n: Vec<i64> = rom_match::numbers(
        "a = 0x1F, b = $20, c = -3, d = 7u8, speed = \"0.333\", bounce_right1 = 9, v = 1.5, 0b101",
    )
    .iter()
    .map(|n| n.value)
    .collect();
    assert_eq!(n, vec![0x1F, 0x20, -3, 7, 9, 5]);
}

#[test]
fn a_table_split_over_fields_is_found_exactly() {
    let rom = made_up_rom();
    let mut text = String::from("[entities.barrel]\nspeed = 2\n");
    for (k, v) in TABLE.iter().enumerate() {
        text.push_str(&format!("bounce{} = {v}\n", k + 1));
    }
    let m = matches(&text, &rom);
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0].kind, Kind::Exact);
    assert_eq!(m[0].rom_offset, 0x800);
    assert_eq!(m[0].len, 12);
}

#[test]
fn a_short_run_counts_and_small_facts_do_not() {
    let rom = made_up_rom();
    // Six values of the table in order: rare enough by the ROM's own
    // frequencies to count.
    let m = matches("t = [21, 22, 23, 24, 25, 26]\n", &rom);
    assert!(m.is_empty(), "a ramp of one step is too regular: {m:?}");
    let m = matches("t = [12, 13, 21, 22, 23]\n", &rom);
    assert_eq!(m.len(), 1, "{m:?}");
    // Facts: sizes, a speed, a cycle of 0s and 1s.
    let m = matches(
        "size = [16, 16]\nspeed = 2\ncycle = [1, 0, 0, 1, 0, 0, 1]\nhitbox = { x = 2, y = 10, w = 14, h = 4 }\n",
        &rom,
    );
    assert!(m.is_empty(), "{m:?}");
}

/// A record kept line by line says the same few counters on every line (a
/// ledger of paid calls: the attempt, the credits, the sum spent). Where
/// the ROM happens to hold that short unit over and over, the lines are
/// no copy of it: the unit is as long as the shortest run that counts,
/// and saying it again adds nothing (GitHub issue 227).
#[test]
fn one_short_unit_said_over_and_over_is_too_regular() {
    let mut rom = made_up_rom();
    for k in 0..4 {
        rom[16 + 0x900 + 4 * k..16 + 0x900 + 4 * k + 4].copy_from_slice(&[0, 4, 0xF0, 0x18]);
    }
    let line = "{\"event\":\"submitting\",\"attempt\":0,\"credits_est\":4,\"spent\":6384}\n";
    let m = matches(&line.repeat(4), &rom);
    assert!(m.is_empty(), "{m:?}");
    assert!(rom_match::regular(&[
        0, 4, 0xF0, 0x18, 0, 4, 0xF0, 0x18, 0, 4, 0xF0, 0x18
    ]));
    assert!(
        !rom_match::regular(&[11, 12, 13, 21, 22, 11, 12, 13, 21, 22]),
        "a unit of five is long enough to count"
    );
}

#[test]
fn a_reordered_table_is_found() {
    let rom = made_up_rom();
    let m = matches(
        "t = [31, 11, 25, 13, 156, 22, 12, 30, 21, 26, 23, 24]\n",
        &rom,
    );
    assert!(
        m.iter()
            .any(|m| m.kind == Kind::Reordered && m.rom_offset == 0x800),
        "{m:?}"
    );
}

#[test]
fn a_scaled_table_is_found() {
    let rom = made_up_rom();
    let vals: Vec<String> = TABLE
        .iter()
        .map(|v| (i64::from(*v) * 4 + 3).to_string())
        .collect();
    let m = matches(&format!("t = [{}]\n", vals.join(", ")), &rom);
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!(m[0].kind, Kind::Scaled);
    assert_eq!((m[0].scale, m[0].offset, m[0].rom_offset), (4, 3, 0x800));
}

#[test]
fn a_pointer_table_is_found_as_words() {
    let rom = made_up_rom();
    let m = matches("ptrs = [0x8123, 0x8456, 0x879A, 0x8BCD]\n", &rom);
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!((m[0].stream, m[0].rom_offset), ("words", 0x880));
}

#[test]
fn fields_have_paths_lines_and_groups() {
    let l = fields::lex(
        "[a]\nx = 1\ny = { p = 2, q = [3, 4] }\n[[b]]\nz = \"s # not a comment\"\n[[b]]\nz = 5\n",
    );
    let got: Vec<(&str, usize)> = l.fields.iter().map(|f| (f.path.as_str(), f.line)).collect();
    assert_eq!(
        got,
        vec![
            ("a.x", 2),
            ("a.y.p", 3),
            ("a.y.q", 3),
            ("b[0].z", 5),
            ("b[1].z", 7)
        ]
    );
}

const HOOKS: &str = r#"
/// $8100's body, branch by branch.
fn r8100(ram: &mut [u8; 2048]) {
    if ram[0x5E] >= 0x10 {
        ram[0x68] = 0x20;
    }
    if ram[0x233] & 0x80 != 0 {
        ram[0x8A] = ram[0x8A].wrapping_add(1);
    }
    ram[0x72] = 0xFF;
    let _ = 0x30;
}

/// What $8100 does: a slot past its threshold turns.
fn turn(p: &Params, s: &mut Slot) {
    if s.x >= p.threshold {
        s.turned = true;
    }
}

/// $8100 from its JSR.
fn cost(a: u8) -> i64 {
    let mut c = 6;
    c += 3;
    if a < 16 {
        c += 2;
    } else {
        c += 7;
    }
    c += 4;
    c
}
"#;

#[test]
fn a_transcription_is_found_and_a_description_is_not() {
    let rom = made_up_rom();
    let image = gp_nes::codemap::cpu_image(&data(&rom)[..16384]);
    let items = transcribe::items(HOOKS);
    let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, vec!["r8100", "turn", "cost"]);
    let v: Vec<Vec<&str>> = items
        .iter()
        .map(|i| transcribe::judge(HOOKS, i, &image).map_or(vec![], |v| v.signals))
        .collect();
    assert_eq!(v, vec![vec!["same-order"], vec![], vec!["cycle-count"]]);
}

/// An index stepped by 1 isn't a cycle count: a table walk with `i += 1`
/// four times and one stride is a description, and the same walk adding
/// instruction times is a transcription.
#[test]
fn an_index_step_is_not_a_cycle_count() {
    let src = "/// $8100: the girder by y.\nfn girder(t: &[u8], y: u8) -> u8 {\n    let mut i = 0;\n    let mut k = 1;\n    while t[i] > y {\n        i += 1;\n        k += 1;\n    }\n    i += 1;\n    k += 1;\n    i += 3;\n    k\n}\n\n/// $8100: the same, counted.\nfn girder_cost(t: &[u8], y: u8) -> u8 {\n    let mut c = 6;\n    let mut i = 0;\n    while t[i] > y {\n        c += 7;\n        i += 1;\n    }\n    c += 2;\n    c += 3;\n    c += 6;\n    c\n}\n";
    let items = transcribe::items(src);
    let adds: Vec<usize> = items
        .iter()
        .map(|i| transcribe::fn_operands(src, i).1)
        .collect();
    assert_eq!(adds, vec![1, 4]);
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A made-up package: a model with the table typed out when `table_inline`,
/// a hook that transcribes the routine, and an asset map lifting other bytes.
fn made_up_package(root: &Path, pin: Option<&str>, table_inline: bool) -> std::path::PathBuf {
    let rom = made_up_rom();
    fs::create_dir_all(root.join("roms")).unwrap();
    fs::write(root.join("roms/made-up.nes"), &rom).unwrap();
    let sha = hex::encode(Sha256::digest(data(&rom)));
    let dir = root.join("package");
    let map = format!(
        "schema = 1\nsource = \"made-up\"\ntitle = \"Made Up\"\nsha256 = \"{sha}\"\n\n[[asset]]\nname = \"rows\"\nformat = \"byte-rows\"\nregion = \"prg\"\noffset = 0x0900\ncount = 4\nwidth = 3\n"
    );
    write(&dir.join("assets/made-up.toml"), &map);
    let map_sha = hex::encode(Sha256::digest(map.as_bytes()));
    write(
        &dir.join("package.toml"),
        &format!(
            "[package]\nname = \"test/made-up\"\nversion = \"1.0.0\"\nkind = \"game\"\ntier = \"commercial\"\n\n[[rom.entry]]\nid = \"made-up\"\nrole = \"scored\"\nsha256 = \"{sha}\"\nasset_map = \"assets/made-up.toml\"\nasset_map_sha256 = \"{map_sha}\"\n{}",
            pin.map(|p| format!("lifted_sha256 = \"{p}\"\n"))
                .unwrap_or_default()
        ),
    );
    write(
        &dir.join("roms.toml"),
        &format!("[[source]]\nid = \"made-up\"\nsha256 = \"{sha}\"\n"),
    );
    let mut model = String::from(
        "[model]\nname = \"made_up\"\n\n[assets.rows]\nkind = \"table\"\n\n[assets.rows.from]\nsource = \"made-up\"\nasset = \"rows\"\n\n[entities.barrel]\nspeed = 2\nsize = [16, 16]\nroutine = \"$8100\"\n",
    );
    if table_inline {
        model.push_str("ext_params = { ");
        let parts: Vec<String> = TABLE
            .iter()
            .enumerate()
            .map(|(k, v)| format!("bounce{} = {v}", k + 1))
            .collect();
        model.push_str(&parts.join(", "));
        model.push_str(" }\n");
    }
    write(&dir.join("model.toml"), &model);
    write(
        &dir.join("mapping.toml"),
        "schema = 22\n[[field]]\npath = \"entities.player[0].x\"\nram = [0x203]\n",
    );
    if table_inline {
        write(&dir.join("ext/src/lib.rs"), HOOKS);
    }
    write(&dir.join("clips/a.presses"), "0 a\n60 right\n");
    dir
}

fn found(root: &Path, pkg: &Package) -> BTreeMap<String, roms::Rom> {
    roms::find(&pkg.rom_hashes(), &[], &root.join("roms")).unwrap()
}

fn git_in(repo: &Path, args: &[&str]) {
    let o = std::process::Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["-c", "user.name=t", "-c", "user.email=t@t"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        o.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&o.stderr)
    );
}

/// What is a Git LFS pointer and what is not: the three lines LFS writes,
/// and nothing longer, shorter or of another first line.
#[test]
fn a_pointer_is_told_by_its_three_lines() {
    use super::lfs::{VERSION, pointer_oid};
    let oid = "2c01acd6bd44efc0a6ebb4a88068bb620782f7fb2e957c85f562857f64b85a12";
    let pointer = format!("{VERSION}\noid sha256:{oid}\nsize 13905\n");
    assert_eq!(pointer_oid(pointer.as_bytes()).as_deref(), Some(oid));
    // A picture, a text that only starts so, a hash too short, no size, a
    // first line of another kind, and a pointer's lines in a long file.
    assert_eq!(pointer_oid(b"\x89PNG\r\n\x1a\n\0\0"), None);
    assert_eq!(pointer_oid(format!("{VERSION}\n").as_bytes()), None);
    assert_eq!(
        pointer_oid(format!("{VERSION}\noid sha256:{}\nsize 1\n", &oid[..40]).as_bytes()),
        None
    );
    assert_eq!(
        pointer_oid(format!("{VERSION}\noid sha256:{oid}\n").as_bytes()),
        None
    );
    assert_eq!(pointer_oid(format!("# notes\n{pointer}").as_bytes()), None);
    assert_eq!(
        pointer_oid(format!("{pointer}{}", "x".repeat(1024)).as_bytes()),
        None
    );
}

/// GitHub issue 127: a folder that holds a Git LFS pointer where git's
/// index says a picture is kept in LFS is not scanned, and the error names
/// the file and what to run. The same text is scanned as the text it is
/// where the index holds the path outside LFS, where the index doesn't
/// hold it, and in a copy that is in no repo. A made-up repo whose own
/// config makes LFS's filter change nothing, so no LFS runs.
#[test]
fn a_folder_with_a_pointer_where_a_picture_is_kept_is_not_scanned() {
    let t = tempfile::tempdir().unwrap();
    let repo = t.path().join("repo");
    let g = repo.join("rooftop");
    fs::create_dir_all(g.join("themes/dusk")).unwrap();
    git_in(&repo, &["init", "-q", "-b", "main"]);
    for (k, v) in [
        ("filter.lfs.clean", "cat"),
        ("filter.lfs.smudge", "cat"),
        ("filter.lfs.process", ""),
        ("filter.lfs.required", "false"),
    ] {
        git_in(&repo, &["config", k, v]);
    }
    write(
        &repo.join(".gitattributes"),
        "*/themes/**/*.png filter=lfs diff=lfs merge=lfs -text\n",
    );
    write(
        &g.join("package.toml"),
        "[package]\nname = \"rooftop\"\nversion = \"0.1.0\"\n",
    );
    write(&g.join("model.toml"), "a = 1\n");
    let oid = "2c01acd6bd44efc0a6ebb4a88068bb620782f7fb2e957c85f562857f64b85a12";
    let pointer = format!("{}\noid sha256:{oid}\nsize 4\n", super::lfs::VERSION);
    let sky = g.join("themes/dusk/sky.png");
    write(&sky, &pointer);
    // The same text at a path the attributes don't put in LFS.
    write(&g.join("pointer.txt"), &pointer);
    git_in(&repo, &["add", "-A"]);
    let paths = gp_evidence::Paths {
        home: t.path().join("home"),
        store: t.path().join("home/store"),
        roms: t.path().join("roms"),
    };

    assert_eq!(
        super::lfs::pointers_in(&g),
        vec![("themes/dusk/sky.png".to_owned(), oid.to_owned())]
    );
    let why = match super::run(&g, &[], &[], &paths) {
        Err(e) => format!("{e:#}"),
        Ok(o) => panic!("scanned: {}", o.text),
    };
    for part in [
        "1 file that git keeps in Git LFS as its pointer and not the picture",
        "themes/dusk/sky.png",
        "nothing is scanned",
        "git lfs checkout",
        "git lfs pull",
    ] {
        assert!(why.contains(part), "{part}: {why}");
    }
    assert!(!why.contains("pointer.txt"), "{why}");
    // The theme's own folder is asked about the same way.
    assert_eq!(super::lfs::pointers_in(&g.join("themes/dusk")).len(), 1);

    // The picture in place: scanned.
    fs::write(&sky, [7u8, 0xff, 0xfe, 9]).unwrap();
    assert!(super::lfs::pointers_in(&g).is_empty());
    assert_eq!(super::run(&g, &[], &[], &paths).unwrap().exit, 0);

    // A pointer the index doesn't hold is a file like any other.
    write(&g.join("themes/dusk/new.png"), &pointer);
    assert!(super::lfs::pointers_in(&g).is_empty());
    assert!(super::run(&g, &[], &[], &paths).is_ok());

    // A copy in no repo has no index to ask: scanned as it is.
    let copy = t.path().join("copy/rooftop");
    for f in ["package.toml", "model.toml"] {
        write(&copy.join(f), &fs::read_to_string(g.join(f)).unwrap());
    }
    write(&copy.join("themes/dusk/sky.png"), &pointer);
    assert!(super::lfs::lfs_paths(&copy).unwrap_or_default().is_empty());
    assert!(super::run(&copy, &[], &[], &paths).is_ok());
}

#[test]
fn the_scan_buckets_lists_and_rederives() {
    let d = tempfile::tempdir().unwrap();
    let dir = made_up_package(d.path(), None, true);
    let pkg = Package::load(&dir).unwrap();
    let r = scan(&pkg, &found(d.path(), &pkg)).unwrap();
    let p = &r.parts[0];
    let c = super::counts(p);
    // The table (one inline table's twelve fields), the transcribing hook
    // and the counting hook.
    assert_eq!(c[Bucket::Rewrite as usize], 12 + 2, "{:?}", p.rewrite);
    assert!(
        p.rewrite
            .iter()
            .any(|x| x.at.starts_with("entities.barrel.ext_params.bounce1"))
    );
    assert!(p.rewrite.iter().any(|x| x.at == "fn r8100"));
    // The mapping row and the routine field are references.
    assert!(c[Bucket::Reference as usize] >= 3, "{c:?}");
    // The asset map's one recipe and the model's field naming it.
    assert_eq!(c[Bucket::FromRom as usize], 2, "{c:?}");
    // The rebuild works but has no pin to check against.
    let (_, d2) = &p.rederive[0];
    assert_eq!(d2.roundtrip_differences, 0);
    assert!(d2.pin.is_none());
    // No line of the report holds the table's bytes.
    let out = r.outcome();
    assert!(!out.text.contains("11, 12, 13"));
    assert_eq!(out.exit, 1);
}

#[test]
fn a_clean_pinned_package_is_complete() {
    let d = tempfile::tempdir().unwrap();
    let dir = made_up_package(d.path(), None, false);
    let pkg = Package::load(&dir).unwrap();
    let digest = scan(&pkg, &found(d.path(), &pkg)).unwrap().parts[0].rederive[0]
        .1
        .digest
        .clone();
    let dir = made_up_package(d.path(), Some(&digest), false);
    let pkg = Package::load(&dir).unwrap();
    let r = scan(&pkg, &found(d.path(), &pkg)).unwrap();
    assert!(r.parts[0].rewrite.is_empty(), "{:?}", r.parts[0].rewrite);
    let out = r.outcome();
    assert_eq!(out.exit, 0, "{}", out.text);
    assert!(out.text.contains("complete: yes"), "{}", out.text);
}

#[test]
fn with_no_rom_the_report_says_nothing_was_compared() {
    let d = tempfile::tempdir().unwrap();
    // The typed-out table would be found if a ROM were there to compare.
    let dir = made_up_package(d.path(), None, true);
    let pkg = Package::load(&dir).unwrap();
    let r = scan(&pkg, &BTreeMap::new()).unwrap();
    let out = r.outcome();
    assert_eq!(out.exit, 0, "{}", out.text);
    assert!(out.text.contains("NOT RUN"), "{}", out.text);
    assert!(out.text.contains("compared with no ROM"), "{}", out.text);
    assert!(out.text.contains("complete: not known"), "{}", out.text);
    assert!(!out.text.contains("complete: yes"), "{}", out.text);
    assert_eq!(out.json["rom_compared"], false);
}

/// A theme's package names no ROM of its own: it is compared with the ROM
/// sets of the game it is for, the game's folder above it or, by
/// for_games, beside it; with none here the scan names the sets it looked
/// for and passes, unless --need-roms is given
/// (theme-package-scan-compares-with-the-game-s-roms).
#[test]
fn a_theme_package_scan_compares_with_the_game_s_roms() {
    let d = tempfile::tempdir().unwrap();
    let game = made_up_package(d.path(), None, false);
    let theme = game.join("themes/dusk");
    write(
        &theme.join("package.toml"),
        "[package]\nname = \"test/dusk\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Dusk\"\n",
    );
    // A table of the game's ROM typed out in the theme.
    let vals: Vec<String> = TABLE.iter().map(u8::to_string).collect();
    write(
        &theme.join("look.toml"),
        &format!("t = [{}]\n", vals.join(", ")),
    );
    let paths = |roms: &str| gp_evidence::Paths {
        home: d.path().join("home"),
        store: d.path().join("home/store"),
        roms: d.path().join(roms),
    };
    let o = super::run_with(&theme, &[], &[], &paths("roms"), true).unwrap();
    assert!(
        o.text.contains("ROM sets: those of test/made-up"),
        "{}",
        o.text
    );
    assert!(o.text.contains("done against made-up"), "{}", o.text);
    assert_eq!(o.json["rom_compared"], true);
    assert_eq!(o.json["rom_sets_of"], "test/made-up");
    assert_eq!(o.exit, 1, "{}", o.text);
    assert!(
        o.json["parts"][0]["rewrite"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| r["file"] == "look.toml")
    );
    let mut held = o;
    super::need_roms(&mut held);
    assert!(!held.text.contains("NEED ROMS"), "{}", held.text);

    // No ROM here: the sets looked for are named and it passes, unless
    // --need-roms.
    fs::create_dir_all(d.path().join("none")).unwrap();
    let mut o = super::run_with(&theme, &[], &[], &paths("none"), true).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert!(
        o.text.contains("No ROM with the hash of made-up"),
        "{}",
        o.text
    );
    super::need_roms(&mut o);
    assert_eq!(o.exit, 1);
    assert!(
        o.text.contains("NEED ROMS") && o.text.contains("looked for made-up"),
        "{}",
        o.text
    );

    // A theme beside the game, by for_games; one naming a game not here.
    let beside = d.path().join("dusk");
    write(
        &beside.join("package.toml"),
        "[package]\nname = \"test/dusk\"\nversion = \"0.1.0\"\nkind = \"content\"\nfor_games = [\"test/made-up\"]\n",
    );
    let o = super::run_with(&beside, &[], &[], &paths("roms"), true).unwrap();
    assert_eq!(o.json["rom_sets_of"], "test/made-up", "{}", o.text);
    assert_eq!(o.json["rom_compared"], true);
    write(
        &beside.join("package.toml"),
        "[package]\nname = \"test/dusk\"\nversion = \"0.1.0\"\nkind = \"content\"\nfor_games = [\"test/hilltop\"]\n",
    );
    let mut o = super::run_with(&beside, &[], &[], &paths("roms"), true).unwrap();
    assert!(
        o.text
            .contains("ROM sets: none found; no package of test/hilltop"),
        "{}",
        o.text
    );
    assert_eq!(o.exit, 0, "{}", o.text);
    super::need_roms(&mut o);
    assert_eq!(o.exit, 1);
    assert!(o.text.contains("names no ROM set"), "{}", o.text);
}

/// The comparison of a theme with its game's ROMs is asked for, with
/// --game-roms: without it the theme names no ROM, nothing is compared, it
/// passes and one line names the flag; with it the theme is compared with
/// the game's ROM (theme-scan-with-game-roms-is-asked-for).
#[test]
fn a_theme_scan_compares_with_the_game_s_roms_only_when_asked() {
    let d = tempfile::tempdir().unwrap();
    made_up_package(d.path(), None, false);
    let theme = d.path().join("dusk");
    write(
        &theme.join("package.toml"),
        "[package]\nname = \"test/dusk\"\nversion = \"0.1.0\"\nkind = \"content\"\nfor_games = [\"test/made-up\"]\n",
    );
    // A table of the game's ROM typed out in the theme.
    let vals: Vec<String> = TABLE.iter().map(u8::to_string).collect();
    write(
        &theme.join("look.toml"),
        &format!("t = [{}]\n", vals.join(", ")),
    );
    let paths = gp_evidence::Paths {
        home: d.path().join("home"),
        store: d.path().join("home/store"),
        roms: d.path().join("roms"),
    };

    let o = super::run(&theme, &[], &[], &paths).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert_eq!(o.json["rom_compared"], false);
    assert!(o.json["rom_sets_of"].is_null());
    assert!(o.text.contains("this package names no ROM"), "{}", o.text);
    let line = "ROM sets: the ROMs of the game this content is for were not compared; --game-roms compares them";
    assert_eq!(o.text.matches(line).count(), 1, "{}", o.text);
    // Held to a baseline, the same.
    let base = d.path().join("base.json");
    fs::write(&base, o.json.to_string()).unwrap();
    let again = super::run_against(&theme, &[], &[], &base, &paths, false).unwrap();
    assert_eq!(again.exit, 0, "{}", again.text);
    assert_eq!(again.json["rom_compared"], false);

    let o = super::run_with(&theme, &[], &[], &paths, true).unwrap();
    assert!(!o.text.contains(line), "{}", o.text);
    assert_eq!(o.json["rom_compared"], true);
    assert_eq!(o.json["rom_sets_of"], "test/made-up");
    assert!(o.text.contains("done against made-up"), "{}", o.text);
    assert_eq!(o.exit, 1, "{}", o.text);
    let again = super::run_against(&theme, &[], &[], &base, &paths, true).unwrap();
    assert_eq!(again.json["rom_compared"], true);
    assert_eq!(again.exit, 1, "{}", again.text);

    // A person reviews the match and keeps it: the scan with the flag
    // passes, and the one without doesn't call the entry stale.
    let keys: Vec<String> = o.json["parts"][0]["rewrite"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["key"].as_str().map(str::to_owned))
        .collect();
    assert!(!keys.is_empty(), "{}", o.text);
    let entries: Vec<String> = keys
        .iter()
        .map(|k| format!("[[reviewed]]\nkey = {k:?}\nwhy = \"a room's tile numbers\"\n"))
        .collect();
    write(&theme.join("scan-reviewed.toml"), &entries.join("\n"));
    let o = super::run_with(&theme, &[], &[], &paths, true).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    let o = super::run(&theme, &[], &[], &paths).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert!(!o.text.contains("matches nothing now"), "{}", o.text);
}

/// A reviewed match that the theme no longer holds (the numbers taken out,
/// or a match near ALPHA faded as the file grew) excuses nothing: the scan
/// with the game's ROMs passes and says the entry matches nothing
/// (trouble-card-failed-in-the-last-hour-fail-hook-b956da).
#[test]
fn a_reviewed_match_that_fades_away_does_not_fail_the_scan() {
    let d = tempfile::tempdir().unwrap();
    made_up_package(d.path(), None, false);
    let theme = d.path().join("dusk");
    write(
        &theme.join("package.toml"),
        "[package]\nname = \"test/dusk\"\nversion = \"0.1.0\"\nkind = \"content\"\nfor_games = [\"test/made-up\"]\n",
    );
    let vals: Vec<String> = TABLE.iter().map(u8::to_string).collect();
    write(
        &theme.join("look.toml"),
        &format!("t = [{}]\n", vals.join(", ")),
    );
    let paths = gp_evidence::Paths {
        home: d.path().join("home"),
        store: d.path().join("home/store"),
        roms: d.path().join("roms"),
    };
    let o = super::run_with(&theme, &[], &[], &paths, true).unwrap();
    assert_eq!(o.exit, 1, "{}", o.text);
    let entries: Vec<String> = o.json["parts"][0]["rewrite"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["key"].as_str())
        .map(|k| format!("[[reviewed]]\nkey = {k:?}\nwhy = \"a room's tile numbers\"\n"))
        .collect();
    assert!(!entries.is_empty(), "{}", o.text);
    write(&theme.join("scan-reviewed.toml"), &entries.join("\n"));

    // The numbers are gone; the entry stays.
    write(&theme.join("look.toml"), "t = [7]\n");
    let o = super::run_with(&theme, &[], &[], &paths, true).unwrap();
    assert_eq!(o.exit, 0, "{}", o.text);
    assert!(o.text.contains("complete: yes"), "{}", o.text);
    assert!(o.text.contains("matches nothing now"), "{}", o.text);
}

#[test]
fn a_disagreement_between_package_and_roms_toml_needs_rewrite() {
    let d = tempfile::tempdir().unwrap();
    let dir = made_up_package(d.path(), None, false);
    write(
        &dir.join("roms.toml"),
        &format!(
            "[[source]]\nid = \"made-up\"\nsha256 = \"{}\"\n",
            "00".repeat(32)
        ),
    );
    let pkg = Package::load(&dir).unwrap();
    let r = scan(&pkg, &BTreeMap::new()).unwrap();
    assert_eq!(r.rewrite_count(), 1);
    assert_eq!(r.outcome().exit, 1);
}

/// A place in a romset is named by MAME's region and the chip, not PRG.
#[test]
fn a_romset_place_names_its_region_and_chip() {
    gp_arcade::testrom::known_made_up_set("madeupscan");
    let set = gp_arcade::romset::set("madeupscan").unwrap();
    let total: usize = set.chips.iter().map(|c| c.size).sum();
    let s = Source::of_romset("t".into(), "madeupscan", &vec![0; total], Vec::new());
    let first = &set.chips[0];
    assert_eq!(
        s.place(0x10),
        format!(
            "{} {:#07x} ({} +0x0010)",
            first.region.name(),
            first.offset + 0x10,
            first.name
        )
    );
    let last = set.chips.last().unwrap();
    assert!(
        s.place(total - 1).starts_with(last.region.name()),
        "{}",
        s.place(total - 1)
    );
    assert!(!s.place(total - 1).contains("PRG"));
}

/// With a baseline, the items an earlier scan listed are known and only a
/// new one fails (game-printer's `--baseline`).
#[test]
fn a_baseline_excuses_the_items_it_lists() {
    let d = tempfile::tempdir().unwrap();
    let dir = made_up_package(d.path(), None, true);
    let paths = gp_evidence::Paths {
        home: d.path().join("home"),
        store: d.path().join("home/store"),
        roms: d.path().join("roms"),
    };
    let first = super::run(&dir, &[], &[], &paths).unwrap();
    assert_eq!(first.exit, 1);
    let base = d.path().join("base.json");
    fs::write(&base, first.json.to_string()).unwrap();
    let again = super::run_against(&dir, &[], &[], &base, &paths, false).unwrap();
    assert_eq!(again.exit, 0, "{}", again.text);
    assert!(
        again
            .text
            .contains("against the baseline: 0 new needs-rewrite items, 3 known"),
        "{}",
        again.text
    );
    // A baseline that lists only some of them: the rest are new.
    let mut v = first.json.clone();
    v["parts"][0]["rewrite"]
        .as_array_mut()
        .unwrap()
        .retain(|r| r["at"] != "fn r8100");
    fs::write(&base, v.to_string()).unwrap();
    let again = super::run_against(&dir, &[], &[], &base, &paths, false).unwrap();
    assert_eq!(again.exit, 1);
    assert_eq!(again.json["new_rewrite"], 1);
    // game-printer's scan JSON, its items at the top level, reads the same.
    let old = serde_json::json!({"rewrite": first.json["parts"][0]["rewrite"]});
    assert_eq!(
        super::known_keys(&old.to_string()).unwrap().len(),
        super::known_keys(&first.json.to_string()).unwrap().len()
    );
}

/// A clip's press timings may equal a short rising run of ROM bytes by
/// chance; such a match is allowed, a longer one, one on other numbers or
/// one in another kind of file isn't.
#[test]
fn press_timings_have_an_allowance() {
    let text = "gp-presses 0\nframes 335\narcade acmeset CSRLDUT\ntap@9-41\ndown@51-58\ntap@68-100\nstart1@110-117\n";
    let x = super::Text {
        rel: "inputs/a.presses".into(),
        role: super::Role::Whole("clip recipe"),
        text: text.into(),
        nums: rom_match::numbers(text),
        groups: Vec::new(),
        lexed: None,
    };
    let timings = super::press_timings(&x);
    // 335, then 9 41 51 58 68 100 110 117: the 1 of start1 isn't one.
    let values: Vec<i64> = timings.iter().map(|&i| x.nums[i].value).collect();
    assert_eq!(values, [335, 9, 41, 51, 58, 68, 100, 110, 117]);
    let m = |first: usize, last: usize| rom_match::Match {
        kind: Kind::Exact,
        stream: "bytes",
        rom: "rom".into(),
        rom_offset: 0,
        len: last + 1 - first,
        first,
        last,
        scale: 1,
        offset: 0,
        ln_expected: -10.0,
    };
    let first_span = x.nums.iter().position(|n| n.value == 9).unwrap();
    assert!(super::press_allowance(
        &m(first_span, first_span + 6),
        &x,
        &timings
    ));
    // The frame count before them doesn't rise into them.
    assert!(!super::press_allowance(
        &m(first_span - 1, first_span + 5),
        &x,
        &timings
    ));
    let other = super::Text {
        rel: "notes.txt".into(),
        role: super::Role::Whole("doc"),
        ..x
    };
    assert!(super::press_timings(&other).is_empty());
}

/// With no program image (an arcade game's scan) a routine's walk finds no
/// operands and doesn't panic.
#[test]
fn a_routine_in_no_image_has_no_operands() {
    assert!(transcribe::routine_operands(&[], 0x8000).is_empty());
}

/// A score record as `gp corpus score --write` writes it: its measures (a
/// clip's `lag` frames, its counts) are a run's, not typed, so ten lag
/// frames that are a ROM table times ten aren't a copy. A number under a
/// key the record doesn't have, or in a string, is still compared, and a
/// JSON that isn't a score record keeps every number.
#[test]
fn a_score_records_measures_are_not_compared() {
    let lag: Vec<u64> = (0..10).map(|k| 400 + 10 * k * k).collect();
    let record = serde_json::json!({
        "_type": "https://in-toto.io/Statement/v1",
        "predicateType": crate::corpus_score::PREDICATE,
        "predicate": {
            "results": {"clips": 1, "exact": 0, "fidelity_permille": 912},
            "clips": [{
                "id": "game.level.003",
                "frames": 900, "frames_together": 820, "permille": 911, "score": 3,
                "first": {"frame": 77, "original_frame": 171, "path": "s 12 = 3"},
                "pairing": {"model": 51, "original": 145, "offset": -94, "lag": lag, "last_offset": 104},
                "screen": {"sprites": {"same": 880, "total": 900}},
                "table": [17, 34, 51, 68],
            }],
        },
    });
    let text = serde_json::to_string_pretty(&record).unwrap();
    let mut kept: Vec<i64> = super::score_record_measures(&text, rom_match::numbers(&text))
        .iter()
        .map(|n| n.value)
        .collect();
    kept.sort_unstable();
    // The table under a key of its own, and the numbers of strings: the
    // path's 12 and 3, the predicate type's 0.
    assert_eq!(kept, [0, 3, 12, 17, 34, 51, 68], "{text}");

    let mut other = record.clone();
    other["predicateType"] = "urn:example:other".into();
    let text = serde_json::to_string_pretty(&other).unwrap();
    let all = rom_match::numbers(&text).len();
    assert_eq!(
        super::score_record_measures(&text, rom_match::numbers(&text)).len(),
        all
    );
}

/// An approved.toml as `gp mechanic approve` writes it: its frame numbers
/// count the clip's frames, so a lock on consecutive frames isn't a ROM
/// run; its pixel counts are still compared. A file that isn't approved
/// looks, or whose rows don't count up, keeps every number.
#[test]
fn approved_frame_numbers_are_not_compared() {
    let mut looks = vec![crate::approved::Look {
        row: "confirm-level-two".to_owned(),
        clip: "game.level.two".to_owned(),
        frames: [0, 40],
        look: "game".to_owned(),
        approved: "today".to_owned(),
        apart: (0..=40)
            .map(|f| [f, 0, if f == 7 { 12 } else { 0 }])
            .collect(),
    }];
    let text = crate::approved::text(&looks);
    let kept: Vec<i64> = super::approved_measures(&text, rom_match::numbers(&text))
        .iter()
        .map(|n| n.value)
        .collect();
    assert_eq!(kept.len(), 41 * 2, "{kept:?}");
    assert_eq!(kept.iter().filter(|&&v| v == 12).count(), 1, "{kept:?}");
    assert!(kept.iter().all(|&v| v == 0 || v == 12), "{kept:?}");

    looks[0].apart.swap(3, 4);
    let text = crate::approved::text(&looks);
    let all = rom_match::numbers(&text).len();
    assert_eq!(
        super::approved_measures(&text, rom_match::numbers(&text)).len(),
        all
    );
    let other = "frames = [1, 2, 3]\nt = [4, 5, 6]\n";
    let all = rom_match::numbers(other).len();
    assert_eq!(
        super::approved_measures(other, rom_match::numbers(other)).len(),
        all
    );
}

/// A theme's made-from.txt and frame-checks.txt as `gp theme fit` writes
/// them: the numbers in the names on its own lines (sheet numbers, sprite
/// codes, banks) are gp's names, so a run of them that happens to be a ROM
/// run is not one (GitHub issue 242). The same bytes standing alone on such
/// a line, in a comment, in a check's measures, on a line of another kind
/// or in a file without the format's first line are still found.
#[test]
fn names_on_a_theme_records_own_lines_are_not_compared() {
    let rom = made_up_rom();
    let found = |rel: &str, text: &str| {
        let nums = super::theme_record_names(rel, text, rom_match::numbers(text));
        let groups = super::groups_of(&nums, &super::bracket_spans(text));
        let idx = RomIndex::new("rom", data(&rom), 16384);
        rom_match::scan_text(&nums, &groups, &idx, (nums.len() * 3).max(1) as f64)
    };
    // The made-up ROM's table, as the fit's cell and fit lines would name it:
    // sheet-11, then sprite codes and banks.
    let t = TABLE;
    let mut made =
        String::from("gp-made-from 1\n# Where each picture came from.\nsheets sheets.json\n");
    for (k, w) in t.chunks(3).enumerate() {
        let _ = std::fmt::Write::write_fmt(
            &mut made,
            format_args!(
                "cell sheet-{} A0{k} sprite-guest-{}@{}\nfit model sprite-guest-{}@{}\n",
                w[0], w[1], w[2], w[1], w[2]
            ),
        );
    }
    made.push_str("kept sprite-guest-12@13 (A00's; A01 shares it)\nnot placed sprite-hat-21 (not sprite-guest-22's figure)\nmade-with gp\n");
    // Without the rule the names' numbers are the ROM's table.
    let plain = matches(&made.replace("gp-made-from 1", "notes"), &rom);
    assert!(!plain.is_empty(), "the names hold the table: {made}");
    assert!(found("theme/made-from.txt", &made).is_empty(), "{made}");

    let table = t.map(|v| v.to_string()).join(" ");
    for (what, line) in [
        (
            "standing alone on a gp line",
            format!("placed sprite-a {table}\n"),
        ),
        ("in a comment", format!("# {table}\n")),
        ("on a line of another kind", format!("rows {table}\n")),
        (
            "written as names on a line of another kind",
            format!("rows {}\n", t.map(|v| format!("x-{v}")).join(" ")),
        ),
    ] {
        let text = format!("{made}{line}");
        assert!(!found("theme/made-from.txt", &text).is_empty(), "{what}");
    }
    // Another file, or the same text without the format's line, keeps all.
    assert!(!found("theme/notes.txt", &made).is_empty());
    assert!(
        !found(
            "theme/made-from.txt",
            &made.replacen("gp-made-from 1", "x", 1)
        )
        .is_empty()
    );

    // frame-checks.txt: the picture's name is a name, the measures are not.
    let sha = "ab".repeat(32);
    let mut checks = String::from("gp-frame-checks 1\n# about\n");
    for w in t.chunks(2) {
        let _ = std::fmt::Write::write_fmt(
            &mut checks,
            format_args!("sprite-guest-{}@{} R01 {sha} ok\n", w[0], w[1]),
        );
    }
    assert!(!matches(&checks.replace("gp-frame-checks 1", "x"), &rom).is_empty());
    assert!(
        found("theme/frame-checks.txt", &checks).is_empty(),
        "{checks}"
    );
    let measures = t.map(|v| format!("pens: {v} left")).join(" | ");
    let text = format!("{checks}sprite-guest-5a R02 {sha} {measures}\n");
    assert!(!found("theme/frame-checks.txt", &text).is_empty(), "{text}");
}

/// A scan's helper threads: `f` of each item, in the items' order, for any
/// number of threads, with the work of some items long and of others
/// short, so a thread that finishes late still has its place.
#[test]
fn work_shared_out_over_threads_comes_back_in_the_items_order() {
    let items: Vec<usize> = (0..200).collect();
    let slow = |n: &usize| {
        if n.is_multiple_of(7) {
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        n * n
    };
    let plain: Vec<usize> = items.iter().map(slow).collect();
    for jobs in [0, 1, 2, 7, 64, 1000] {
        assert_eq!(
            super::in_order_on(jobs, &items, slow),
            plain,
            "{jobs} threads"
        );
    }
    assert!(super::in_order_on(8, &[] as &[usize], slow).is_empty());
    assert_eq!(super::in_order_on(8, &[3usize], slow), vec![9]);
}

/// The same report, to the byte, from one thread and from many (GitHub
/// issue 103, its point 3): a made-up package with typed-out ROM data in
/// its model and hook, and forty files that aren't text, of which some hold
/// a run of the ROM's bytes, one holds two, and most hold none. Each find
/// is the one the plain search of that file gives, in the files' order.
#[test]
fn a_scan_on_many_threads_gives_the_report_of_one() {
    let t = tempfile::tempdir().unwrap();
    let dir = made_up_package(t.path(), None, true);
    let rom = made_up_rom();
    let mut x: u32 = 0x0bad_5eed;
    let mut noise = |n: usize| -> Vec<u8> {
        (0..n)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                (x >> 16) as u8
            })
            .chain([0xff, 0xfe])
            .collect()
    };
    for n in 0..40usize {
        let mut bytes = noise(300 + 37 * n);
        if n % 9 == 4 {
            bytes.extend(&data(&rom)[0x1000 + 64 * n..0x1000 + 64 * n + 48]);
            bytes.extend(noise(20));
        }
        if n == 22 {
            bytes.extend(&data(&rom)[0x3000..0x3040]);
        }
        fs::create_dir_all(dir.join("themes/dusk")).unwrap();
        fs::write(dir.join(format!("themes/dusk/pic-{n:02}.png")), bytes).unwrap();
    }
    let pkg = Package::load(&dir).unwrap();
    let found = found(t.path(), &pkg);
    let sets: Vec<&str> = pkg.entries.iter().map(|e| e.id.as_str()).collect();

    let one = super::scan_on(1, &pkg, &found).unwrap().outcome();
    assert!(one.json["rewrite"].as_u64().unwrap() > 0, "{}", one.text);
    let files_one = super::scan_wasm(1, Some(&dir), &[], &found, &sets).unwrap();
    assert!(files_one.2, "a file holds ROM bytes");
    let finds = files_one.1["finds"].as_array().unwrap();
    // pic-04, 13, 22 (two runs), 31.
    assert_eq!(finds.len(), 5, "{finds:?}");
    for f in finds {
        let bytes = fs::read(f["file"].as_str().unwrap()).unwrap();
        let plain = crate::served::runs_of_rom(&bytes, data(&rom));
        let at = (
            f["rom_offset"].as_u64().unwrap() as usize,
            f["len"].as_u64().unwrap() as usize,
        );
        assert!(plain.contains(&at), "{f}: {plain:?}");
    }
    for jobs in [2, 8, 64] {
        let many = super::scan_on(jobs, &pkg, &found).unwrap().outcome();
        assert_eq!(many.text, one.text, "{jobs} threads");
        assert_eq!(many.json, one.json, "{jobs} threads");
        assert_eq!(many.exit, one.exit);
        let files = super::scan_wasm(jobs, Some(&dir), &[], &found, &sets).unwrap();
        assert_eq!(files, files_one, "{jobs} threads");
    }

    // A module that doesn't read stops the scan with the same error from
    // one thread and from many: the first such file's.
    for n in 0..6 {
        fs::write(
            dir.join(format!("bad-{n}.wasm")),
            format!("not a module {n}"),
        )
        .unwrap();
    }
    let why = |jobs| {
        format!(
            "{:#}",
            super::scan_wasm(jobs, Some(&dir), &[], &found, &sets).unwrap_err()
        )
    };
    let first = why(1);
    assert!(first.contains("bad-"), "{first}");
    for jobs in [2, 8, 64] {
        assert_eq!(why(jobs), first, "{jobs} threads");
    }
}
