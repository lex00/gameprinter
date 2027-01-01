//! A new character started from words (`gp theme actor new`; GitHub issue
//! 409), on the scratch game `cheer` (no ROM) with no theme at all, and a
//! service on this machine that hands out made-up pictures. The dry run
//! writes nothing; the call writes the theme, the actor, the layers and a
//! candidate with its recipe, the picture at the pose's box times the
//! scale, and the build's check passes; `--redo` sends the same words
//! again; a figure of its ground's hue is said. A theme whose stills are
//! photographs composes the photo sentences and keeps its model, and the
//! owner's words on a round sent back are said in the next dry run.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use gp_theme::pix::Rgba;
use serde_json::Value;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn gp(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gp"))
        .env("GP_HOME", home)
        .env("GP_ROM_DIR", home.join("roms"))
        .env("RUNWAY_API_KEY", "key_abcdef0123456789")
        .env("GP_RUNWAY_KEYCHAIN", "0")
        .env_remove("GP_STORE")
        .env_remove("GP_GAMES_DIR")
        .args(args)
        .current_dir(repo())
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap()
}

fn said(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn json(o: &Output) -> Value {
    assert!(o.status.success(), "{}", said(o));
    serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", said(o)))
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, t) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_dir(&p, &t);
        } else {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// A figure `w` by `h` of `colour` with a dark outline, standing in the
/// middle of a square of flat `ground`.
fn figure(ground: [u8; 3], colour: [u8; 3], w: u32, h: u32) -> Vec<u8> {
    let mut img = Rgba::new(240, 240);
    img.pixels.fill([ground[0], ground[1], ground[2], 255]);
    let (x0, y0) = (120 - w / 2, 200 - h);
    for y in y0..200 {
        for x in x0..x0 + w {
            let edge = x < x0 + 4 || x >= x0 + w - 4 || y < y0 + 4 || y >= 196;
            let c = if edge { [30, 20, 20] } else { colour };
            img.set(x, y, [c[0], c[1], c[2], 255]);
        }
    }
    img.png()
}

/// What a service was asked: each call's body.
type Asked = std::sync::Arc<std::sync::Mutex<Vec<Value>>>;

/// A service on this machine: each call is a task that has succeeded at
/// once, the nth one's picture the nth of `pictures`.
fn service(pictures: Vec<Vec<u8>>) -> (String, Asked) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let api = format!("http://{}", l.local_addr().unwrap());
    let asked = Asked::default();
    let (keep, at) = (asked.clone(), api.clone());
    std::thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            let mut got = Vec::new();
            let mut buf = [0u8; 65536];
            let end = loop {
                let n = c.read(&mut buf).unwrap_or(0);
                got.extend(&buf[..n]);
                if let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                    break end;
                }
                if n == 0 {
                    break 0;
                }
            };
            let head = String::from_utf8_lossy(&got[..end]).into_owned();
            let long = head
                .to_lowercase()
                .lines()
                .find_map(|h| h.strip_prefix("content-length:")?.trim().parse().ok())
                .unwrap_or(0usize);
            while got.len() < end + 4 + long {
                let n = c.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                got.extend(&buf[..n]);
            }
            let line = head.lines().next().unwrap_or_default();
            let path = line.split_whitespace().nth(1).unwrap_or_default();
            let answer = if line.starts_with("POST") {
                let mut k = keep.lock().unwrap();
                k.push(serde_json::from_slice(&got[end + 4..]).unwrap_or_default());
                format!(r#"{{"id":"t{}"}}"#, k.len()).into_bytes()
            } else if path == "/v1/organization" {
                br#"{"creditBalance":1000}"#.to_vec()
            } else if let Some(t) = path.strip_prefix("/v1/tasks/") {
                format!(r#"{{"status":"SUCCEEDED","output":["{at}/out/{t}"]}}"#).into_bytes()
            } else {
                let n: usize = path.rsplit('t').next().unwrap().parse().unwrap();
                pictures[n - 1].clone()
            };
            let _ = c.write_all(
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    answer.len()
                )
                .as_bytes(),
            );
            let _ = c.write_all(&answer);
        }
    });
    (api, asked)
}

#[test]
fn a_character_from_words_is_an_actor_a_picture_and_a_candidate_with_its_recipe() {
    let d = tempfile::tempdir().unwrap();
    let (home, games) = (d.path().join("home"), d.path().join("games"));
    std::fs::create_dir_all(&home).unwrap();
    let game = games.join("cheer");
    copy_dir(&repo().join("crates/gp-exts/scratch/cheer"), &game);
    let g = games.to_str().unwrap();
    let (api, asked) = service(vec![
        figure([255, 0, 255], [220, 120, 40], 60, 120),
        figure([255, 0, 255], [220, 120, 40], 64, 120),
        figure([0, 255, 0], [40, 200, 60], 60, 120),
        figure([255, 0, 255], [220, 120, 40], 62, 120),
    ]);
    let new = |more: &[&str]| {
        let mut args = vec!["--json", "theme", "actor", "new", "cheer", "paper"];
        args.extend(["--actor", "fox", "--games", g, "--api", &api]);
        args.extend(["--poll-ms", "1"]);
        args.extend(more);
        gp(&home, &args)
    };
    let words = [
        "--describe",
        "He is a small orange fox in a long coat.",
        "--look-features",
        "orange fur, a long coat",
        "--size",
        "16,24",
    ];

    // The dry run says what it would make and writes nothing; so does a
    // call nobody said yes to.
    let v = json(&new(&[&words[..], &["--dry-run"]].concat()));
    assert_eq!(v["dry_run"], true);
    assert_eq!((&v["body"], &v["pose"]), (&"player".into(), &"base".into()));
    // 16 by 24 on the game's 16 by 16 picture: standing on its bottom edge.
    assert_eq!(v["at"], serde_json::json!([0, -8]));
    assert_eq!(v["call"]["credits"], 5);
    assert!(!new(&words).status.success());
    assert!(!game.join("themes").exists() && !game.join("data").exists());
    assert!(asked.lock().unwrap().is_empty());

    // The call.
    let v = json(&new(&[&words[..], &["--yes"]].concat()));
    let src = game.join("themes/paper-src");
    let read =
        |f: &str| std::fs::read_to_string(src.join(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
    let actor = read("actors/fox.toml");
    for w in [
        "format = \"gp-actor 2\"",
        "body = \"player\"",
        "name = \"base\"",
        "art = \"art/actors/fox/base.png\"",
        "size = [16, 24]",
        "picture = \"fox-base\"",
    ] {
        assert!(actor.contains(w), "{w}: {actor}");
    }
    assert!(read("pose-run/prompts/theme.toml").contains("lighting = "));
    let fox = read("pose-run/prompts/characters/fox.toml");
    assert!(
        fox.contains("a small orange fox") && fox.contains("ground = \"magenta\""),
        "{fox}"
    );
    // The candidate keeps the recipe: the prompt as sent, the layers by
    // hash, the model, the seed, the ratio and the ground.
    let sent = asked.lock().unwrap()[0].clone();
    let lines = read("pose-run/poses/fox-base.candidates.jsonl");
    let c: Value = serde_json::from_str(lines.lines().last().unwrap()).unwrap();
    assert_eq!(c["prompt"], sent["promptText"]);
    // A theme that says no kind of picture composes as it always did.
    assert_eq!(
        sent["promptText"],
        "A character of a 2D game, drawn as crisp pixel art: a dark outline round the whole figure, flat readable colours and a little shading.\n\
         Flat, even light, the same in every picture and on every frame of a video. No light, reflection, tint, glow or rim of the magenta background falls on the figure.\n\
         He is a small orange fox in a long coat.\n\
         The whole figure from head to feet, standing upright and facing the viewer, arms at the sides.\n\
         One figure alone, whole inside the picture, with a clear margin of background on every side. The background is one flat, even magenta (#FF00FF) with no floor, shadow, gradient, text or border."
    );
    let theme = read("pose-run/prompts/theme.toml");
    assert!(
        !theme.contains("picture =") && !theme.contains("still_model"),
        "{theme}"
    );
    assert_eq!(
        (&c["model"], &c["origin"]),
        (&"gen4_image".into(), &"actor".into())
    );
    assert_eq!(c["settings"]["seed"], sent["seed"].to_string());
    assert_eq!(c["settings"]["ratio"], sent["ratio"]);
    assert_eq!(c["settings"]["ground"], "magenta");
    let layers: Vec<&str> = c["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["layer"].as_str().unwrap())
        .collect();
    assert_eq!(layers, ["global", "lighting", "character:fox"]);
    assert_eq!(v["sha256"], c["sha256"]);
    assert_eq!(v["ground"]["clashes"], false);
    // The picture is the box times the scale, the ground cut, the figure
    // standing on its bottom edge; and the checks are clean.
    let pic = Rgba::load(&game.join("themes/paper/theme/art/actors/fox/base.png")).unwrap();
    assert_eq!((pic.width, pic.height), (96, 144));
    assert_eq!(pic.get(0, 0)[3], 0);
    assert_eq!(pic.get(48, 143), [30, 20, 20, 255]);
    for cmd in [
        vec!["theme", "build", "cheer", "paper", "--games", g, "--check"],
        vec!["theme", "actor", "check", "cheer", "paper", "--games", g],
    ] {
        let o = gp(&home, &cmd);
        assert!(o.status.success(), "{cmd:?}: {}", said(&o));
    }
    let o = gp(&home, &["theme", "pending", "cheer", "paper"]);
    assert!(said(&o).contains("fox-base"), "{}", said(&o));

    // --redo alone sends the kept recipe again, unchanged.
    json(&new(&["--redo", "--yes"]));
    let again = asked.lock().unwrap()[1].clone();
    assert_eq!(again, sent);

    // A figure of its ground's hue is said, with the grounds that are safe.
    let green = [
        "--describe",
        "He is a green frog.",
        "--ground",
        "green",
        "--size",
        "16,24",
        "--yes",
    ];
    let v = json(&new(&green));
    assert_eq!(v["ground"]["clashes"], true);
    let check = v["ground"]["check"].as_str().unwrap();
    assert!(
        check.contains("green clashes") && check.contains("safe: magenta"),
        "{check}"
    );

    // A picture he is made like is sent as a reference, said in the
    // prompt, and kept in the run with the round's recipe.
    let photo = d.path().join("photo.png");
    std::fs::write(&photo, figure([10, 20, 30], [200, 200, 200], 20, 20)).unwrap();
    let like = [
        "--describe",
        "He is a small orange fox in a long coat.",
        "--ground",
        "magenta",
        "--size",
        "16,24",
        "--like",
        photo.to_str().unwrap(),
        "--yes",
    ];
    json(&new(&like));
    let sent = asked.lock().unwrap()[3].clone();
    assert_eq!(sent["referenceImages"].as_array().unwrap().len(), 1);
    assert_eq!(sent["referenceImages"][0]["tag"], "like1");
    assert!(
        sent["promptText"]
            .as_str()
            .unwrap()
            .ends_with("The character is the one in @like1: its face, its colours and its markings are taken from there, and nothing else is: not the pose, the setting, the light or the kind of picture."),
        "{sent}"
    );
    let lines = read("pose-run/poses/fox-base.candidates.jsonl");
    let c: Value = serde_json::from_str(lines.lines().last().unwrap()).unwrap();
    let kept = c["settings"]["likes"].as_str().unwrap();
    // A kept reference is the home run's, as every call's is: no commit lands it.
    assert!(
        home.join("work/theme-runs/cheer/paper")
            .join(kept)
            .is_file(),
        "{kept}"
    );
}

#[test]
fn a_photo_theme_composes_photo_sentences_keeps_its_model_and_says_a_send_back() {
    let d = tempfile::tempdir().unwrap();
    let (home, games) = (d.path().join("home"), d.path().join("games"));
    std::fs::create_dir_all(&home).unwrap();
    copy_dir(
        &repo().join("crates/gp-exts/scratch/cheer"),
        &games.join("cheer"),
    );
    let g = games.to_str().unwrap();
    // A theme of photos writes WebP, which cwebp makes.
    if std::process::Command::new("cwebp")
        .arg("-version")
        .output()
        .is_err()
    {
        eprintln!("no cwebp here: a theme of photos is not tried");
        return;
    }
    let (api, asked) = service(vec![figure([255, 0, 255], [120, 80, 40], 60, 120)]);
    let new = |more: &[&str]| {
        let mut args = vec!["--json", "theme", "actor", "new", "cheer", "studio"];
        args.extend(["--actor", "cub", "--games", g, "--api", &api]);
        args.extend(["--poll-ms", "1"]);
        args.extend(more);
        gp(&home, &args)
    };
    let words = ["--describe", "A brown bear cub with thick fur."];

    // A photograph the size of a sprite is refused before it is paid for.
    let o = new(&[
        &words[..],
        &["--picture", "photo", "--size", "16,24", "--dry-run"],
    ]
    .concat());
    assert!(
        !o.status.success() && said(&o).contains("is a thumbnail"),
        "{}",
        said(&o)
    );

    // The first character says the theme's kind of picture and its model.
    let first = ["--picture", "photo", "--model", "seedream5.5", "--yes"];
    let first = [&first[..], &["--size", "60,120"]].concat();
    let v = json(&new(&[&words[..], &first].concat()));
    assert_eq!(v["call"]["model_from"], "--model");
    let sent = asked.lock().unwrap()[0].clone();
    let prompt = sent["promptText"].as_str().unwrap();
    for w in [
        "A photograph of",
        "from the top of its head to its feet",
        "facing the camera, limbs relaxed at its sides",
        "seamless studio backdrop of magenta (#FF00FF)",
        "no visible horizon line and no cast shadow",
        "a logo or a brand mark",
    ] {
        assert!(prompt.contains(w), "{w}: {prompt}");
    }
    assert!(
        !prompt.contains("arms") && !prompt.contains("pixel art"),
        "{prompt}"
    );
    let theme =
        std::fs::read_to_string(games.join("cheer/themes/studio-src/pose-run/prompts/theme.toml"))
            .unwrap();
    assert!(
        theme.contains("picture = \"photo\"") && theme.contains("still_model = \"seedream5.5\""),
        "{theme}"
    );
    // A theme of photos keeps its pictures as lossy WebP (GitHub issue 379).
    let file = v["file"].as_str().unwrap();
    let picture = std::fs::read(games.join("cheer/themes/studio/theme").join(file)).unwrap();
    assert!(
        file.ends_with(".webp") && gp_theme::pix::Rgba::is_lossy(&picture),
        "{file}"
    );
    let shown = gp(&home, &["theme", "prompts", "show", "cheer", "studio"]);
    assert!(
        said(&shown).contains("stills are: photo") && said(&shown).contains("goes to: seedream5.5"),
        "{}",
        said(&shown)
    );

    // The owner sends the round back: the next dry run says their words,
    // and takes the theme's model and its sentences with nothing said.
    let back = ["theme", "pending", "say", "cheer", "studio"];
    let o = gp(
        &home,
        &[&back[..], &["--sent-back", "cub-base", "wrong pose"]].concat(),
    );
    assert!(o.status.success(), "{}", said(&o));
    let again = ["--describe", "A brown bear cub, upright.", "--dry-run"];
    let again = [&again[..], &["--size", "60,120"]].concat();
    let v = json(&new(&again));
    assert_eq!(v["sent_back_for"], serde_json::json!(["wrong pose"]));
    assert_eq!(
        (&v["call"]["model"], &v["call"]["model_from"]),
        (&"seedream5.5".into(), &"the theme's".into())
    );
    assert!(
        v["call"]["prompt"]
            .as_str()
            .unwrap()
            .contains("facing the camera")
    );
    let plain: Vec<&str> = ["theme", "actor", "new", "cheer", "studio", "--actor", "cub"].to_vec();
    let o = gp(&home, &[&plain[..], &["--games", g], &again].concat());
    assert!(
        said(&o).contains("last round was sent back for: wrong pose"),
        "{}",
        said(&o)
    );
    // Its kind of picture is not changed by the way.
    let o = new(&[&again[..], &["--picture", "sprite"]].concat());
    assert!(
        !o.status.success() && said(&o).contains("picture = \"sprite\""),
        "{}",
        said(&o)
    );

    // A picture made elsewhere is the next round, with what made it: no
    // call, and the pose keeps its box with none said.
    let theirs = d.path().join("dressed.png");
    std::fs::write(&theirs, figure([255, 0, 255], [40, 80, 120], 60, 120)).unwrap();
    let from = ["--from", theirs.to_str().unwrap(), "--made-by"];
    let from = [&from[..], &["an editor: the same cub in a hat", "--redo"]].concat();
    let v = json(&new(
        &[&from[..], &["--describe", "A cub in a hat."]].concat()
    ));
    assert_eq!(
        (&v["call"]["model"], &v["size"], &v["round"]),
        (&"outside".into(), &serde_json::json!([60, 120]), &2.into())
    );
    assert_eq!(asked.lock().unwrap().len(), 1, "no call for it");

    // The rounds with what each sent.
    let o = gp(&home, &["theme", "pending", "cheer", "studio", "--prompts"]);
    let t = said(&o);
    assert!(
        t.contains("cub-base R2  outside")
            && t.contains("an editor: the same cub in a hat")
            && t.contains("cub-base R1  seedream5.5  2 credits")
            && t.contains("\"wrong pose\"")
            && t.contains("      A photograph of"),
        "{t}"
    );
}
