//! A pose's clip made from a video (`gp theme pose clip`; GitHub issue
//! 379), on the scratch game `cheer` (no ROM) and a made-up clip: a blob on
//! a key colour that steps, hops and grows, and comes round to where it
//! began. It is picked, cut and written, and `gp theme actor check` and `gp
//! theme look check` are clean on what it wrote. The dry run of a paid call
//! names the model, the length and the cost, and nothing is asked of the
//! service.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use gp_theme::pix::Rgba;
use serde_json::Value;

const KEY: [u8; 4] = [255, 0, 255, 255];

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn gp(home: &Path, args: &[&str]) -> Output {
    gp_with(home, args, &[])
}

/// [`gp`] with more of the environment set.
fn gp_with(home: &Path, args: &[&str], env: &[(&str, &str)]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_gp"))
        // A key for the tests' own service, and no keychain.
        .env("RUNWAY_API_KEY", "key_abcdef0123456789")
        .env("GP_RUNWAY_KEYCHAIN", "0")
        .env("GP_VIGGLE_KEYCHAIN", "0")
        .env_remove("VIGGLE_API_KEY")
        .env_remove("GP_VIGGLE_API")
        // No key file of the person's own is read.
        .env("HOME", home)
        .envs(env.iter().copied())
        .env("GP_HOME", home)
        .env("GP_ROM_DIR", home.join("roms"))
        .env_remove("GP_STORE")
        .env_remove("GP_GAMES_DIR")
        .env_remove("RUNWAYML_API_SECRET")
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

/// A blob `w` by `h` on `ground`, its foot at `x`, `y`.
fn blob(size: [u32; 2], ground: [u8; 4], x: u32, y: u32, w: u32, h: u32) -> Rgba {
    let mut img = Rgba::new(size[0], size[1]);
    img.pixels.fill(ground);
    for py in y - h..y {
        for px in x - w / 2..x - w / 2 + w {
            let c = if py < y - h / 2 { 40 } else { 200 };
            img.set(px, py, [c, 180, 60, 255]);
        }
    }
    img
}

/// The made-up clip: 24 frames and the first again.
fn hop() -> Vec<Rgba> {
    (0..=24u32)
        .map(|k| {
            let t = if k <= 12 { k } else { 24 - k };
            let up = if k <= 12 { t.min(12 - t) } else { 0 };
            blob([160, 120], KEY, 60 + 3 * t, 100 - 2 * up, 20, 40 + t)
        })
        .collect()
}

struct Made {
    d: tempfile::TempDir,
    home: PathBuf,
    games: PathBuf,
    theme: PathBuf,
    frames: PathBuf,
}

/// The game, a theme `blobs` whose hero is one still, and the frames.
fn made() -> Made {
    let d = tempfile::tempdir().unwrap();
    let (home, games) = (d.path().join("home"), d.path().join("games"));
    std::fs::create_dir_all(&home).unwrap();
    let game = games.join("cheer");
    copy_dir(&repo().join("crates/gp-exts/scratch/cheer"), &game);
    let write = |f: &str, t: &str| {
        let to = game.join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, t).unwrap();
    };
    let mut data =
        "format = \"gp-data 1\"\nset = \"cheer\"\n\n[[body]]\nname = \"player\"\n".to_owned();
    for (k, pose) in ["stand", "cheer", "wave", "step"].iter().enumerate() {
        data.push_str(&format!(
            "\n[[body.pose]]\nname = \"{pose}\"\nbuilds = [\"frame-{k}-0.png\"]\n"
        ));
    }
    write("data/cheer.toml", &data);
    let mut hero = "format = \"gp-actor 2\"\nname = \"hero\"\nbody = \"player\"\n\n[place]\nlane = 0\ndistance = \"x\"\nheight = \"y\"\n".to_owned();
    for pose in ["stand", "cheer", "wave", "step"] {
        hero.push_str(&format!(
            "\n[[pose]]\nname = \"{pose}\"\nart = \"art/hero.png\"\nsize = [16, 16]\nplaced = true\n"
        ));
    }
    write("themes/blobs-src/actors/hero.toml", &hero);
    write(
        "themes/blobs-src/theme.toml",
        "format = \"gp-theme 1\"\n\n[build]\nart_order = \"\"\"\ntheme\nposes hero\n\"\"\"\nmade_from_order = \"\"\"\ntheme\nposes hero\n\"\"\"\ndata = \"cheer\"\n\n[[build.art]]\nlines = \"\"\"\ngp-art 1\nscale 2\nlimit off\"\"\"\n\n[[build.made_from]]\nlines = \"gp-made-from 1\"\n",
    );
    write(
        "themes/blobs/package.toml",
        "[package]\nname = \"local/blobs-look\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Blobs\"\nlicense = \"CC-BY-4.0\"\n",
    );
    write(
        "themes/blobs/theme/look.txt",
        "gp-look 1\nid blobs-look\ntitle Blobs\nart art.txt\n",
    );
    let theme = game.join("themes/blobs");
    std::fs::create_dir_all(theme.join("theme/art")).unwrap();
    // The still: 14 by 16 game pixels, standing on its body's bottom edge.
    std::fs::write(
        theme.join("theme/art/hero.png"),
        blob([32, 32], [0; 4], 16, 32, 28, 32).png(),
    )
    .unwrap();
    let frames = d.path().join("frames");
    std::fs::create_dir_all(&frames).unwrap();
    for (k, f) in hop().iter().enumerate() {
        std::fs::write(frames.join(format!("{k:03}.png")), f.png()).unwrap();
    }
    let g = games.to_str().unwrap();
    let o = gp(
        &home,
        &["theme", "build", "cheer", "blobs", "--games", g, "--write"],
    );
    assert!(theme.join("theme/art.txt").is_file(), "{}", said(&o));
    let o = gp(&home, &["theme", "kit", game.to_str().unwrap()]);
    assert!(o.status.success(), "{}", said(&o));
    Made {
        d,
        home,
        games,
        theme,
        frames,
    }
}

impl Made {
    /// `gp theme pose clip` for the hero, with `more`.
    fn clip(&self, more: &[&str]) -> Output {
        let mut args = vec!["--json", "theme", "pose", "clip", "cheer", "blobs"];
        args.extend(["--actor", "hero", "--games", self.games.to_str().unwrap()]);
        args.extend(more);
        gp(&self.home, &args)
    }

    /// Both checks, clean.
    fn clean(&self) {
        let g = self.games.to_str().unwrap();
        for args in [
            vec!["theme", "actor", "check", "cheer", "blobs", "--games", g],
            vec!["theme", "build", "cheer", "blobs", "--games", g, "--check"],
        ] {
            let o = gp(&self.home, &args);
            assert!(o.status.success(), "{args:?}: {}", said(&o));
        }
        let game = self.games.join("cheer");
        let o = gp(
            &self.home,
            &[
                "theme",
                "look",
                "check",
                self.theme.to_str().unwrap(),
                "--game",
                game.to_str().unwrap(),
            ],
        );
        let text = said(&o);
        assert!(
            o.status.success() && text.contains("\n0 problems, 0 warnings"),
            "{text}"
        );
    }

    fn picture(&self, file: &str) -> Rgba {
        Rgba::load(&self.theme.join("theme").join(file)).unwrap()
    }

    fn art(&self) -> String {
        std::fs::read_to_string(self.theme.join("theme/art.txt")).unwrap()
    }
}

/// The solid pixels' box.
fn solid(img: &Rgba) -> [i64; 4] {
    let mut b = [i64::MAX, i64::MAX, 0, 0];
    for y in 0..img.height {
        for x in 0..img.width {
            if img.get(x, y)[3] >= 128 {
                let (x, y) = (i64::from(x), i64::from(y));
                b = [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)];
            }
        }
    }
    b
}

#[test]
fn a_blob_from_a_video_is_a_loop_of_the_poses_cut_as_one() {
    let m = made();
    let frames = m.frames.to_str().unwrap();
    let before = m.art();
    let args = [
        "--pose",
        "wave",
        "--frames-dir",
        frames,
        "--loop",
        "--count",
        "8",
    ];
    // A dry run writes nothing.
    let v = json(&m.clip(&[&args[..], &["--dry-run"]].concat()));
    assert_eq!(v["dry_run"], true);
    assert_eq!(m.art(), before);
    assert!(!m.theme.join("theme/art/clips").exists());

    let v = json(&m.clip(&args));
    // The first frame come again is left out.
    assert_eq!(v["frames"], serde_json::json!([0, 3, 6, 9, 12, 15, 18, 21]));
    let p = &v["placing"];
    let num = |v: &Value| v.as_f64().unwrap();
    let (scale, pixels) = (num(&p["scale"]), num(&p["pixels"]));
    assert_eq!(p["foot"], serde_json::json!([60.0, 100.0]));
    // Each picture is the one canvas, and the blob in it is where the one
    // crop box, scale and foot point put it.
    let all = hop();
    let files: Vec<&str> = v["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_str().unwrap())
        .collect();
    assert_eq!(files.len(), 8);
    for (k, f) in files.iter().enumerate() {
        let img = m.picture(f);
        assert_eq!(f64::from(img.width), num(&p["size"][0]) * pixels);
        assert_eq!(f64::from(img.height), num(&p["size"][1]) * pixels);
        let mut cut = all[3 * k].clone();
        for px in &mut cut.pixels {
            if *px == KEY {
                *px = [0; 4];
            }
        }
        let (from, got) = (solid(&cut), solid(&img));
        for e in 0..4 {
            let c = e % 2;
            let want = num(&p["foot_at"][c]) - num(&p["at"][c]) * pixels
                + (from[e] as f64 - num(&p["foot"][c])) / scale;
            // The key pulls the edge in by under a pixel of the video and
            // leaves it part clear, so the solid box is a little inside.
            assert!((got[e] as f64 - want).abs() <= 1.5, "{f}: {got:?}, {want}");
        }
    }
    // Its lines: 24 frames at 24 a second is 60 game frames, round and
    // round.
    let art = m.art();
    let timed: Vec<&str> = art.lines().filter(|l| l.contains("clips/")).collect();
    assert_eq!(timed.len(), 8, "{art}");
    assert!(timed.iter().all(|l| l.contains("every=60")), "{art}");
    m.clean();

    // One thing on the pending page: an animated picture that goes round.
    let run = gp_mcp::pose::run_dir(&m.home, "cheer", "blobs");
    let c = gp_mcp::pose::candidates(&run, "clip-hero-wave");
    assert_eq!(c.len(), 1);
    let film = std::fs::read(gp_mcp::pose::picture(&run, "clip-hero-wave", &c[0].sha256)).unwrap();
    let r = png::Decoder::new(std::io::Cursor::new(film))
        .read_info()
        .unwrap();
    let a = r.info().animation_control().unwrap();
    assert_eq!((a.num_frames, a.num_plays), (8, 0));
    let src = m.games.join("cheer/themes/blobs-src");
    let o = gp(
        &m.home,
        &[
            "theme",
            "pending",
            "cheer",
            "blobs",
            "--src",
            src.to_str().unwrap(),
        ],
    );
    assert!(said(&o).contains("clip-hero-wave"), "{}", said(&o));
    assert!(!gp_mcp::pose::approved(&run, "clip-hero-wave"));

    // Made again with fewer pictures, the older ones go.
    json(&m.clip(&[
        "--pose",
        "wave",
        "--frames-dir",
        frames,
        "--count",
        "3",
        "--hold",
        "4",
        "--loop",
    ]));
    let left = std::fs::read_dir(m.theme.join("theme/art/clips/hero-wave"))
        .unwrap()
        .count();
    assert_eq!((left, m.art().matches("clips/").count()), (3, 3));
    m.clean();

    // A pose plays one loop: another clip that loops there is refused by
    // the name of the one that plays, and --replace takes that one off.
    let other = ["--pose", "wave", "--frames-dir", frames, "--loop"];
    let other = [&other[..], &["--count", "2", "--name", "hero-other"]].concat();
    let o = m.clip(&other);
    let text = said(&o);
    assert!(
        !o.status.success()
            && text.contains("plays the loop hero-wave already")
            && text.contains("--replace")
            && text.contains("actors/hero.toml"),
        "{text}"
    );
    json(&m.clip(&[&other[..], &["--replace"]].concat()));
    let art = m.art();
    assert_eq!(
        (
            art.matches("clips/hero-other/").count(),
            art.matches("clips/hero-wave/").count()
        ),
        (2, 0),
        "{art}"
    );
    m.clean();
}

/// An actor is brought into another theme with what he has, every
/// picture fitted to the new theme's pixels by his still's foot and
/// height, as a cut fits a clip (GitHub issue 463).
#[test]
fn an_actor_is_copied_to_another_theme_with_his_clips_fitted() {
    let m = made();
    let (frames, g) = (m.frames.to_str().unwrap(), m.games.to_str().unwrap());
    let cut = ["--pose", "wave", "--frames-dir", frames, "--loop"];
    let v = json(&m.clip(&[&cut[..], &["--count", "4"]].concat()));
    let game = m.games.join("cheer");
    std::fs::create_dir_all(game.join("themes/blobs-src/moves")).unwrap();
    std::fs::write(
        game.join("themes/blobs-src/moves/hero.toml"),
        "format = \"gp-moves 1\"\nactor = \"hero\"\n\n[[clip]]\nname = \"hero-wave\"\nmove = \"wave\"\npose = \"wave\"\nloop = true\n",
    )
    .unwrap();
    // A theme at twice the pixels, with no actor yet.
    let write = |f: &str, t: &str| {
        let to = game.join(f);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, t).unwrap();
    };
    write(
        "themes/big-src/theme.toml",
        "format = \"gp-theme 1\"\n\n[build]\nart_order = \"theme\"\nmade_from_order = \"theme\"\ndata = \"cheer\"\n\n[[build.art]]\nlines = \"\"\"\ngp-art 1\nscale 4\nlimit off\"\"\"\n\n[[build.made_from]]\nlines = \"gp-made-from 1\"\n",
    );
    write(
        "themes/big/package.toml",
        "[package]\nname = \"local/big-look\"\nversion = \"0.1.0\"\nkind = \"content\"\ntitle = \"Big\"\nlicense = \"CC-BY-4.0\"\n",
    );
    write(
        "themes/big/theme/look.txt",
        "gp-look 1\nid big-look\ntitle Big\nart art.txt\n",
    );
    let o = gp(
        &m.home,
        &["theme", "build", "cheer", "big", "--games", g, "--write"],
    );
    assert!(o.status.success(), "{}", said(&o));
    let big = game.join("themes/big/theme");
    let copy = |more: &[&str]| {
        let mut args = vec!["--json", "theme", "actor", "copy", "cheer", "blobs", "hero"];
        args.extend(["cheer", "big", "--as", "champ", "--games", g]);
        args.extend(more);
        gp(&m.home, &args)
    };

    // The dry run says what it would write, and writes nothing.
    let record = game.join("themes/big-src/actors/champ.toml");
    let d = json(&copy(&["--dry-run"]));
    assert_eq!(
        (&d["dry_run"], &d["body"]),
        (&true.into(), &"player".into())
    );
    assert_eq!(d["clips"][0]["name"], "champ-wave");
    assert!(!record.exists() && !big.join("art/clips").exists());

    let w = json(&copy(&["--write"]));
    assert_eq!(w["clips"], d["clips"]);
    let text = std::fs::read_to_string(&record).unwrap();
    assert!(
        text.contains("name = \"champ\"") && text.contains("body = \"player\""),
        "{text}"
    );
    // The still and each picture of the clip: the same game pixels, the
    // figure twice the pixels with its foot where it was.
    let twice = |from: &Path, to: &Path| {
        let (a, b) = (Rgba::load(from).unwrap(), Rgba::load(to).unwrap());
        assert_eq!([b.width, b.height], [a.width * 2, a.height * 2], "{to:?}");
        let (a, b) = (solid(&a), solid(&b));
        for e in 0..4 {
            assert!((b[e] - 2 * a[e]).abs() <= 1, "{to:?}: {a:?}, {b:?}");
        }
    };
    twice(
        &m.theme.join("theme/art/hero.png"),
        &big.join("art/actors/champ/hero.png"),
    );
    let files = v["files"].as_array().unwrap();
    assert_eq!(files.len(), 4);
    for f in files {
        let f = f.as_str().unwrap();
        twice(
            &m.theme.join("theme").join(f),
            &big.join(f.replace("hero-wave", "champ-wave")),
        );
    }
    let art = std::fs::read_to_string(big.join("art.txt")).unwrap();
    assert_eq!(art.matches("clips/champ-wave/").count(), 4, "{art}");
    assert!(art.contains("every=60"), "{art}");
    // His set, and the clip's record with its candidate and its picture.
    let set = std::fs::read_to_string(game.join("themes/big-src/moves/champ.toml")).unwrap();
    assert!(
        set.contains("actor = \"champ\"") && set.contains("name = \"champ-wave\""),
        "{set}"
    );
    let run = gp_mcp::pose::run_dir(&m.home, "cheer", "big");
    let c = gp_mcp::pose::candidates(&run, "clip-champ-wave");
    assert_eq!(c.len(), 1);
    assert!(gp_mcp::pose::picture(&run, "clip-champ-wave", &c[0].sha256).is_file());
    for args in [
        vec!["theme", "actor", "check", "cheer", "big", "--games", g],
        vec!["theme", "build", "cheer", "big", "--games", g, "--check"],
    ] {
        let o = gp(&m.home, &args);
        assert!(o.status.success(), "{args:?}: {}", said(&o));
    }

    // He is there now: only --replace writes over him.
    let o = copy(&["--write"]);
    assert!(
        !o.status.success() && said(&o).contains("--replace"),
        "{}",
        said(&o)
    );
    json(&copy(&["--write", "--replace"]));
}

#[test]
fn a_clip_is_a_sequence_the_game_starts_by_name() {
    let m = made();
    let frames = m.frames.to_str().unwrap();
    let v = json(&m.clip(&[
        "--play",
        "player.cheer",
        "--frames-dir",
        frames,
        "--count",
        "5",
        "--hold",
        "3",
    ]));
    assert_eq!(v["frames"], serde_json::json!([0, 6, 12, 18, 24]));
    let art = m.art();
    assert_eq!(art.matches("#+ play player cheer ").count(), 5, "{art}");
    assert!(
        art.contains("#+ play player cheer 12 15 art/clips/hero-cheer/05.png"),
        "{art}"
    );
    // A still drawn at half the theme's pixels is as large in the game, and
    // so is its clip.
    let still = m.theme.join("theme/art/hero.png");
    let whole = std::fs::read(&still).unwrap();
    std::fs::write(&still, blob([16, 16], [0; 4], 8, 16, 14, 16).png()).unwrap();
    let half = json(&m.clip(&[
        "--play",
        "player.cheer",
        "--frames-dir",
        frames,
        "--count",
        "5",
        "--dry-run",
    ]));
    assert_eq!(half["placing"]["size"], v["placing"]["size"]);
    std::fs::write(&still, whole).unwrap();
    json(&m.clip(&[
        "--play",
        "player.wave",
        "--frames-dir",
        frames,
        "--count",
        "6",
        "--loop",
    ]));
    assert_eq!(m.art().matches("every=60").count(), 6, "{}", m.art());
    m.clean();
    // A sequence the game hasn't got is not written.
    let o = m.clip(&["--play", "player.bow", "--frames-dir", frames]);
    assert!(
        !o.status.success() && said(&o).contains("cheer, wave"),
        "{}",
        said(&o)
    );
}

/// The same from a video file, where this machine has ffmpeg.
#[test]
fn a_video_file_gives_the_same_pictures_as_its_frames() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("no ffmpeg here: a video file is not tried");
        return;
    }
    let m = made();
    let video = m.d.path().join("hop.mkv");
    let o = Command::new("ffmpeg")
        .args(["-v", "error", "-framerate", "24", "-i"])
        .arg(m.frames.join("%03d.png"))
        .args(["-c:v", "ffv1", "-pix_fmt", "bgr0"])
        .arg(&video)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", said(&o));
    let rest = [
        "--pose",
        "wave",
        "--loop",
        "--count",
        "6",
        "--dry-run",
        "--preview",
    ];
    let mut films = Vec::new();
    for (from, at) in [("--video", &video), ("--frames-dir", &m.frames)] {
        let film = m.d.path().join(format!("{}.png", &from[2..]));
        let mut args = rest.to_vec();
        args.extend([film.to_str().unwrap(), from, at.to_str().unwrap()]);
        json(&m.clip(&args));
        films.push(std::fs::read(film).unwrap());
    }
    assert!(films[0] == films[1]);
    // A video the run's ledger knows as a paid call's is cut with that
    // call's recipe kept on the clip's candidate, and nothing paid.
    let run = m.home.join("work/theme-runs/cheer/blobs");
    let recipe = serde_json::json!({
        "model": "gen4_turbo", "prompt": "He hops, on flat cyan.", "seed": 7, "ground": "cyan",
        "seconds": 5, "ratio": "960:960", "looped": true, "first_frame_sha256": "f1",
        "words": "He hops.", "layers": [{"layer": "global", "sha256": "a1"}],
        "still": {"tag": "still", "sha256": "b2", "from": "outside", "file": "theme/art/hero.png"},
    });
    let line = |event: &str, more: Value| {
        let mut v = serde_json::json!({"format": "gp-ledger 1", "event": event,
            "call": "clip:clip-hero-wave", "task": "t1", "credits_est": 25});
        v.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        v.to_string()
    };
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(
        run.join("ledger.jsonl"),
        format!(
            "{}\n{}\n",
            line("submitted", serde_json::json!({"recipe": recipe})),
            line("downloaded", serde_json::json!({"result": "clips/hop.mkv"}))
        ),
    )
    .unwrap();
    let cut = ["--pose", "wave", "--loop", "--count", "6", "--video"];
    let mut args = cut.to_vec();
    args.push(video.to_str().unwrap());
    json(&m.clip(&args));
    let kept = std::fs::read_to_string(run.join("poses/clip-hero-wave.candidates.jsonl")).unwrap();
    let c: Value = serde_json::from_str(kept.lines().last().unwrap()).unwrap();
    assert_eq!(
        (&c["model"], &c["prompt"], &c["task"], &c["credits"]),
        (&recipe["model"], &recipe["prompt"], &"t1".into(), &0.into())
    );
    for (k, v) in [
        ("seed", "7"),
        ("ground", "cyan"),
        ("seconds", "5"),
        ("loop", "true"),
    ] {
        assert_eq!(c["settings"][k], v, "{k}: {c}");
    }
    assert!(c["settings"]["crop"].is_string());
    assert_eq!(c["references"][0], recipe["still"]);
    assert_eq!(c["layers"], recipe["layers"]);
}

/// The dry run of a paid call says what it would ask for and what it
/// costs; it, and a call nobody said yes to, reach no service.
#[test]
fn the_dry_run_names_the_model_the_length_and_the_cost_and_makes_no_call() {
    let m = made();
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    l.set_nonblocking(true).unwrap();
    let api = format!("http://{}", l.local_addr().unwrap());
    let words = [
        "--pose",
        "wave",
        "--words",
        "He waves one hand.",
        "--api",
        &api,
    ];
    let first = m.d.path().join("first.png");
    let mut dry = words.to_vec();
    dry.extend([
        "--seconds",
        "5",
        "--dry-run",
        "--preview",
        first.to_str().unwrap(),
    ]);
    let v = json(&m.clip(&dry));
    let c = &v["call"];
    assert_eq!(c["model"], "gen4_turbo");
    assert_eq!(c["seconds"], 5);
    assert_eq!(c["size"], serde_json::json!([960, 960]));
    assert_eq!(c["credits"], 25);
    assert_eq!(c["cost"], "$0.25");
    let prompt = c["prompt"].as_str().unwrap();
    for w in ["He waves one hand", "Locked camera", "magenta (#FF00FF)"] {
        assert!(prompt.contains(w), "{prompt}");
    }
    // The theme has no prompt layers, so none went in.
    assert!(c["layers"].as_str().unwrap().starts_with("none"), "{c}");
    // The frame it would start from: the still, on the key colour.
    let img = Rgba::load(&first).unwrap();
    assert_eq!((img.width, img.height, img.get(0, 0)), (960, 960, KEY));
    assert_ne!(img.get(480, 700), KEY);
    // The words a person reads.
    let mut args = vec!["theme", "pose", "clip", "cheer", "blobs", "--actor", "hero"];
    args.extend(["--games", m.games.to_str().unwrap(), "--loop", "--dry-run"]);
    args.extend(words);
    let text = said(&gp(&m.home, &args));
    for w in [
        "model: kling3.0_standard",
        "length: 3 seconds",
        "cost: 27 credits ($0.27)",
        "no call was made",
    ] {
        assert!(text.contains(w), "{w}: {text}");
    }
    // Without a yes nothing is sent either.
    let o = m.clip(&words);
    assert!(!o.status.success(), "{}", said(&o));
    // With prompt layers the prompt is composed from them, as the hero's
    // stills are: the shared words less the sentence about a picture a
    // clip does not send, gp's lighting, his description, the move, then
    // the clip's own sentences. The theme prefers green, which the green
    // hero rules out, and the ground named is one of the five.
    let prompts = m.home.join("work/theme-runs/cheer/blobs/prompts");
    std::fs::create_dir_all(prompts.join("characters")).unwrap();
    std::fs::write(
        prompts.join("theme.toml"),
        "global = \"Redraw @orig as a paper cutout. Soft paper grain. Keep the flat {ground} ground.\"\nground = \"green\"\n",
    )
    .unwrap();
    std::fs::write(
        prompts.join("characters/hero.toml"),
        "name = \"hero\"\ndescription = \"He is a round blob.\"\nlook_features = \"two tones\"\n",
    )
    .unwrap();
    let mut layered = words.to_vec();
    layered.extend(["--seed", "7", "--dry-run"]);
    let c = json(&m.clip(&layered))["call"].clone();
    assert_eq!(c["ground"], "magenta");
    assert!(
        c["ground_said"][0]
            .as_str()
            .unwrap()
            .contains("the theme prefers green, which the figure's colours rule out"),
        "{c}"
    );
    let mut cyan = layered.clone();
    cyan.extend(["--ground", "cyan"]);
    let c = json(&m.clip(&cyan))["call"].clone();
    // The whole prompt, the clip's own sentences last: a clip no move
    // drives says nothing of a performer or of how large the figure is.
    assert_eq!(
        c["prompt"].as_str().unwrap().lines().collect::<Vec<_>>(),
        [
            "Soft paper grain. Keep the flat cyan ground.",
            "Flat, even light, the same in every picture and on every frame of a video. No light, reflection, tint, glow or rim of the cyan background falls on the figure.",
            "He is a round blob.",
            "He waves one hand.",
            "The character stays exactly as drawn in the first frame: the same two tones, outline and size. Locked camera: no pan, zoom, shake or cut. The whole figure stays inside the frame. The background is one flat, even cyan (#00FFFF) in every frame, with no floor, shadow, gradient, light or other object.",
        ]
    );
    let prompt = c["prompt"].as_str().unwrap();
    assert!(
        prompt.contains("the same two tones, outline and size")
            && prompt.contains("cyan (#00FFFF)")
    );
    let recipe = c["recipe"].clone();
    assert_eq!(
        (&recipe["seed"], &recipe["ground"]),
        (&7.into(), &"cyan".into())
    );
    assert_eq!(recipe["layers"][1]["layer"], "lighting");
    // Words that ask for light of the ground's own colour are refused.
    let o = m.clip(&[
        "--pose",
        "wave",
        "--words",
        "He waves in a cyan glow.",
        "--ground",
        "cyan",
        "--dry-run",
    ]);
    assert!(
        !o.status.success() && said(&o).contains("\"cyan glow\""),
        "{}",
        said(&o)
    );
    // The check of the still, before any call: gp theme actor check says
    // which grounds are safe for him.
    let o = gp(
        &m.home,
        &[
            "theme",
            "actor",
            "check",
            "cheer",
            "blobs",
            "--games",
            m.games.to_str().unwrap(),
        ],
    );
    assert!(
        said(&o).contains("hero: keeps none; magenta is safe"),
        "{}",
        said(&o)
    );
    assert!(
        said(&o).contains("safe: magenta, blue, cyan"),
        "{}",
        said(&o)
    );
    // A recipe the ledger keeps is sent again unchanged by --redo alone,
    // and its dry run prints it.
    std::fs::write(
        m.home.join("work/theme-runs/cheer/blobs/ledger.jsonl"),
        serde_json::json!({"format": "gp-ledger 1", "event": "submitted", "call": "clip:clip-hero-wave",
            "task": "t1", "credits_est": 10, "recipe": recipe})
        .to_string()
            + "\n",
    )
    .unwrap();
    let o = m.clip(&["--pose", "wave", "--redo", "--dry-run", "--api", &api]);
    let again = json(&o)["call"].clone();
    assert_eq!((&again["again"], &again["recipe"]), (&true.into(), &recipe));
    assert!(l.accept().is_err(), "something was asked of the service");
    assert!(!m.theme.join("theme/art/clips").exists());
}

/// What a service was asked: each request's first line with its body.
type Asked = std::sync::Arc<std::sync::Mutex<Vec<(String, String)>>>;

/// A service on this machine that answers a clip's call: it takes the
/// task (t9, then t10 and on), says it succeeded and hands out `video`.
fn service(video: Vec<u8>) -> (String, Asked) {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let api = format!("http://{}", l.local_addr().unwrap());
    let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (keep, at) = (asked.clone(), api.clone());
    std::thread::spawn(move || {
        let mut task = 8;
        for mut c in l.incoming().flatten() {
            let mut got = Vec::new();
            let mut buf = [0u8; 65536];
            let (head, body) = loop {
                let n = c.read(&mut buf).unwrap_or(0);
                got.extend(&buf[..n]);
                let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") else {
                    if n == 0 {
                        break (String::new(), Vec::new());
                    }
                    continue;
                };
                let head = String::from_utf8_lossy(&got[..end]).to_lowercase();
                let long = head
                    .lines()
                    .find_map(|h| {
                        h.strip_prefix("content-length:")?
                            .trim()
                            .parse::<usize>()
                            .ok()
                    })
                    .unwrap_or(0);
                if head.contains("100-continue") && got.len() == end + 4 {
                    let _ = c.write_all(b"HTTP/1.1 100 Continue\r\n\r\n");
                }
                while got.len() < end + 4 + long {
                    let n = c.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    got.extend(&buf[..n]);
                }
                break (
                    String::from_utf8_lossy(&got[..end]).into_owned(),
                    got[end + 4..].to_vec(),
                );
            };
            let line = head.lines().next().unwrap_or_default().to_owned();
            let answer = if line.starts_with("POST /v1/video_to_video") {
                task += 1;
                format!(r#"{{"id":"t{task}","estimatedCost":{{"credits":52}}}}"#).into_bytes()
            } else if line.starts_with("GET /v1/tasks/t") {
                format!(r#"{{"status":"SUCCEEDED","output":["{at}/out"]}}"#).into_bytes()
            } else if line.starts_with("POST /v1/renders") {
                // A rig's render: asked for, then ready with its video.
                br#"{"id":"r1","status":"queued"}"#.to_vec()
            } else if line.starts_with("GET /v1/videos/r1") {
                format!(r#"{{"id":"r1","status":"ready","video_url":"{at}/out"}}"#).into_bytes()
            } else {
                video.clone()
            };
            keep.lock()
                .unwrap()
                .push((line, String::from_utf8_lossy(&body).into_owned()));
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

fn ffmpeg(args: &[&str], to: &Path) {
    let o = Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .arg(to)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", said(&o));
}

/// A move of the home's library: `seconds` of a test card with its sound.
fn add_move(m: &Made, name: &str, seconds: &str) {
    let file = m.d.path().join(format!("{name}.mp4"));
    let card = format!("testsrc=duration={seconds}:size=320x240:rate=60");
    let tone = format!("sine=duration={seconds}");
    ffmpeg(
        &[
            "-f", "lavfi", "-i", &card, "-f", "lavfi", "-i", &tone, "-pix_fmt", "yuv420p",
        ],
        &file,
    );
    let o = gp(
        &m.home,
        &["move", "add", file.to_str().unwrap(), "--name", name],
    );
    assert!(o.status.success(), "{}", said(&o));
}

/// What the service gives back: a tall figure on flat magenta that leans,
/// 720 by 1280.
fn given_back(m: &Made) -> Vec<u8> {
    video_back(m, "back", 6, &[0, 10, 20, 30, 40, 50])
}

/// A video of the figure, a frame for each of `leans`, `rate` a second.
fn video_back(m: &Made, name: &str, rate: u32, leans: &[u32]) -> Vec<u8> {
    let back = m.d.path().join(name);
    std::fs::create_dir_all(&back).unwrap();
    for (k, lean) in leans.iter().enumerate() {
        let f = blob([720, 1280], KEY, 360 + lean, 1100, 300, 800);
        std::fs::write(back.join(format!("{k:03}.png")), f.png()).unwrap();
    }
    let video = m.d.path().join(format!("{name}.mkv"));
    ffmpeg(
        &[
            "-framerate",
            &rate.to_string(),
            "-i",
            back.join("%03d.png").to_str().unwrap(),
            "-c:v",
            "ffv1",
            "-pix_fmt",
            "bgr0",
        ],
        &video,
    );
    std::fs::read(&video).unwrap()
}

/// A clip a move drives (docs/moves.md, "Driving a clip"): the dry run,
/// the call as the service gets it, the video it gives back cut at the
/// still's size, a backdrop of words kept whole, a clip on a backdrop's
/// picture sized by its figure, and the recipe sent again on another
/// model, or refused once the move has changed. Then a
/// loop under three seconds, played twice and cut to one turn.
#[test]
fn a_move_drives_a_clip_and_its_recipe_is_kept() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("no ffmpeg here: a move is not tried");
        return;
    }
    let m = made();
    // Two moves: four seconds and two.
    add_move(&m, "sway", "4");
    add_move(&m, "short", "2");
    let (api, asked) = service(given_back(&m));

    // A move under three seconds drives nothing.
    let o = m.clip(&["--pose", "wave", "--move", "short", "--dry-run"]);
    assert!(
        !o.status.success() && said(&o).contains("pick a longer span"),
        "{}",
        said(&o)
    );
    // The dry run: the move's whole seconds, upright, the driver made
    // small, the price by the second of both, and the rights' notice.
    let flash = [
        "--pose",
        "wave",
        "--move",
        "sway",
        "--model",
        "kling_4_flash",
        "--api",
        &api,
    ];
    // The move's performer box is wider than tall, so its frame is the
    // model's square one unless --ratio says another.
    let c = json(&m.clip(&[&flash[..], &["--dry-run"]].concat()))["call"].clone();
    assert_eq!(c["ratio"], "940:940");
    let flash = [&flash[..], &["--ratio", "720:1280"]].concat();
    let c = json(&m.clip(&[&flash[..], &["--dry-run"]].concat()))["call"].clone();
    assert_eq!(
        (
            &c["seconds"],
            &c["ratio"],
            &c["credits"],
            &c["final_credits"]
        ),
        (&4.into(), &"720:1280".into(), &51.into(), &76.into())
    );
    assert_eq!(c["driver"]["size"], serde_json::json!([720, 1280]));
    assert!(c["driver"]["bytes"].as_u64().unwrap() < 2_000_000, "{c}");
    assert_eq!(
        c["notice"],
        "this move's rights are unknown: a clip driven by it is for trials"
    );
    let prompt = c["prompt"].as_str().unwrap();
    for w in [
        "Replace the performer in the video with the character from the reference image",
        "not a person in a costume",
        "one flat, even magenta (#FF00FF)",
        // How large the character is, in the clip's own sentences.
        "exactly as tall in the frame as the performer in the video",
        "its head is where the performer's head is",
        "close to the camera, not small or far away",
    ] {
        assert!(prompt.contains(w), "{prompt}");
    }
    // A clip that is to loop says the driver's own seam first.
    let c = json(&m.clip(&[&flash[..], &["--loop", "--dry-run"]].concat()))["call"].clone();
    assert!(c["driver"]["seam"].as_f64().unwrap() > 0.0, "{c}");
    assert!(asked.lock().unwrap().is_empty());

    // The call: what the service is sent, and the video it gives cut to
    // the still, 16 game pixels tall on its foot.
    let v = json(&m.clip(&[&flash[..], &["--count", "3", "--yes"]].concat()));
    let sent = asked.lock().unwrap().clone();
    assert!(sent[0].0.starts_with("POST /v1/video_to_video"), "{sent:?}");
    let body: Value = serde_json::from_str(&sent[0].1).unwrap();
    let mut keys: Vec<&str> = body
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "duration",
            "model",
            "promptText",
            "ratio",
            "references",
            "videoUri"
        ]
    );
    assert_eq!(
        (
            &body["model"],
            &body["duration"],
            &body["ratio"],
            &body["promptText"]
        ),
        (
            &"kling_4_flash".into(),
            &4.into(),
            &"720:1280".into(),
            &c["prompt"]
        )
    );
    let uri = |v: &Value, kind: &str| {
        v.as_str()
            .unwrap()
            .starts_with(&format!("data:{kind};base64,"))
    };
    assert!(uri(&body["videoUri"], "video/mp4") && uri(&body["references"][0]["uri"], "image/png"));
    assert!(Path::new(v["driver"].as_str().unwrap()).is_file(), "{v}");
    let p = &v["placing"];
    assert_eq!(p["size"][1], 16, "{p}");
    assert_eq!(p["foot"][1], 1100.0, "{p}");
    assert_eq!(m.art().matches("clips/hero-wave/").count(), 3);
    // The ledger keeps the service's own estimate and the recipe.
    let run = m.home.join("work/theme-runs/cheer/blobs");
    let ledger = std::fs::read_to_string(run.join("ledger.jsonl")).unwrap();
    let line: Value = ledger
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find(|l| l["event"] == "submitted")
        .unwrap();
    assert_eq!(
        (&line["credits_est"], &line["task"]),
        (&52.into(), &"t9".into())
    );
    assert_eq!(line["recipe"]["driven_by"]["name"], "sway");

    // A backdrop of words, each frame kept whole (--whole-frame).
    let studio = [
        "--backdrop",
        "a plain grey studio",
        "--whole-frame",
        "--name",
        "hero-studio",
        "--count",
        "2",
        "--yes",
    ];
    let v = json(&m.clip(&[&flash[..], &studio[..]].concat()));
    assert_eq!(v["call"]["whole"], true);
    assert!(
        v["call"]["prompt"]
            .as_str()
            .unwrap()
            .contains("Replace the setting with a plain grey studio."),
        "{v}"
    );
    assert_eq!(v["placing"]["crop"], serde_json::json!([0, 0, 720, 1280]));
    // Its video cut again for nothing, under another name and with no
    // backdrop said: whole frames as its recipe has it, and every frame
    // of the video a picture.
    let kept = run.join("clips/clip-hero-studio-t10.mp4");
    let again = ["--name", "hero-again", "--video", kept.to_str().unwrap()];
    let again = [&["--pose", "wave", "--whole-frame"][..], &again[..]].concat();
    let v = json(&m.clip(&again));
    assert_eq!(
        (&v["pictures"], &v["placing"]["crop"]),
        (&6.into(), &serde_json::json!([0, 0, 720, 1280])),
        "{v}"
    );
    assert_eq!(
        asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.0.starts_with("POST"))
            .count(),
        2
    );

    // The theme's own backdrop is the setting of a clip that names none.
    // A picture goes as the second reference, and the prompt speaks of
    // the setting and names the still's ground nowhere.
    let prompts = m.home.join("work/theme-runs/cheer/blobs/prompts");
    std::fs::create_dir_all(&prompts).unwrap();
    std::fs::write(
        prompts.join("theme.toml"),
        "global = \"Cut paper.\"\nbackdrop = \"a quiet paper stage\"\n",
    )
    .unwrap();
    let c = json(&m.clip(&[&flash[..], &["--dry-run"]].concat()))["call"].clone();
    let prompt = c["prompt"].as_str().unwrap();
    assert!(
        prompt.contains("Replace the setting with a quiet paper stage."),
        "{prompt}"
    );
    assert!(
        c["backdrop_from"].as_str().unwrap().contains("the theme's"),
        "{c}"
    );
    // The video that comes back has a small figure on that picture, 400
    // of its 1280 pixels tall, that leans and jumps once.
    let tile = m.d.path().join("tile.png");
    let mut stage = Rgba::new(720, 1280);
    for (k, px) in stage.pixels.iter_mut().enumerate() {
        let (x, y) = (k as u32 % 720, k as u32 / 720);
        let c = if y >= 900 {
            120
        } else {
            60 + (x / 40 % 2) as u8 * 40
        };
        *px = [c, c, c, 255];
    }
    std::fs::write(&tile, stage.png()).unwrap();
    let small = m.d.path().join("small");
    std::fs::create_dir_all(&small).unwrap();
    for (k, (lean, up)) in [(0, 0), (10, 0), (20, 100), (10, 0), (0, 0)]
        .iter()
        .enumerate()
    {
        let mut f = stage.clone();
        for y in 500 - up..900 - up {
            for x in 310 + lean..410 + lean {
                f.set(x, y, [200, 180, 60, 255]);
            }
        }
        std::fs::write(small.join(format!("{k:03}.png")), f.png()).unwrap();
    }
    let video = m.d.path().join("small.mkv");
    let from = small.join("%03d.png");
    let read = ["-framerate", "6", "-i", from.to_str().unwrap()];
    ffmpeg(
        &[&read[..], &["-c:v", "ffv1", "-pix_fmt", "bgr0"]].concat(),
        &video,
    );
    let (api2, asked2) = service(std::fs::read(&video).unwrap());
    let mut on_stage = flash.to_vec();
    on_stage[7] = api2.as_str();
    let pictured = [
        "--backdrop-picture",
        tile.to_str().unwrap(),
        "--name",
        "hero-tile",
        "--yes",
    ];
    let v = json(&m.clip(&[&on_stage[..], &pictured[..]].concat()));
    // The clip is sized by its figure: one transform for all five
    // pictures draws it as tall as the still, 32 of the theme's pixels,
    // its feet on the still's foot line, and the jump changes neither.
    let (fig, p) = (&v["figure"], &v["placing"]);
    assert_eq!(
        (&fig["height"], &fig["foot"][1]),
        (&400.into(), &900.0.into()),
        "{v}"
    );
    assert_eq!(fig["share"], 0.3125, "{v}");
    let foot_line = (p["foot_at"][1].as_f64().unwrap() - p["at"][1].as_f64().unwrap() * 2.0) as i64;
    let files = v["files"].as_array().unwrap();
    assert_eq!(files.len(), 5);
    for (k, up) in [(0, 0), (2, 8)] {
        let img = m.picture(files[k].as_str().unwrap());
        let rows: Vec<i64> = (0..img.height)
            .filter(|y| {
                (0..img.width).any(|x| {
                    let c = img.get(x, *y);
                    c[3] == 255 && c[0] > 160 && c[2] < 90
                })
            })
            .map(i64::from)
            .collect();
        let (top, low) = (rows[0], rows[rows.len() - 1] + 1);
        assert!(
            (low - (foot_line - up)).abs() <= 1 && (low - top - 32).abs() <= 1,
            "{k}: {top} to {low}, the foot line {foot_line}"
        );
    }
    let sent = asked2.lock().unwrap().clone();
    let post = sent.iter().rfind(|a| a.0.starts_with("POST")).unwrap();
    let body: Value = serde_json::from_str(&post.1).unwrap();
    let refs = body["references"].as_array().unwrap();
    use base64::Engine as _;
    let tile_uri = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(std::fs::read(&tile).unwrap())
    );
    assert_eq!(refs.len(), 2);
    assert!(uri(&refs[0]["uri"], "image/png") && refs[1]["uri"] == tile_uri);
    let prompt = body["promptText"].as_str().unwrap();
    for w in [
        "the character from the first reference image",
        "The setting is exactly the second reference image, unchanged, in every frame",
        "of the setting falls on the figure",
    ] {
        assert!(prompt.contains(w), "{prompt}");
    }
    let ground = v["call"]["ground"].as_str().unwrap();
    assert!(!prompt.to_lowercase().contains(ground), "{prompt}");
    assert_eq!(v["call"]["whole"], true);

    // The draft's recipe sent again on the dearer model, unchanged but
    // for it; once the move's video has changed it is refused.
    let redo = ["--pose", "wave", "--redo", "--dry-run", "--api", &api];
    let again = json(&m.clip(&[&redo[..], &["--model", "kling_4"]].concat()))["call"].clone();
    assert_eq!(
        (&again["again"], &again["credits"]),
        (&true.into(), &76.into())
    );
    let (was, now) = (&line["recipe"], &again["recipe"]);
    assert_eq!(
        now["remade_from"],
        serde_json::json!({"model": "kling_4_flash", "task": "t9"})
    );
    assert_eq!(
        (&now["model"], &now["prompt"], &now["driven_by"]),
        (&"kling_4".into(), &was["prompt"], &was["driven_by"])
    );
    let source = m.home.join("moves/sway/source.mp4");
    let mut bytes = std::fs::read(&source).unwrap();
    bytes.push(0);
    std::fs::write(&source, bytes).unwrap();
    let o = m.clip(&redo);
    assert!(
        !o.status.success() && said(&o).contains("is not the one the clip was made from"),
        "{}",
        said(&o)
    );

    // A loop under three seconds, for a clip that is to loop: the driver
    // plays it three times, so a whole turn lies after the model settles
    // and the call is five seconds or longer, and
    // the call's seconds and its cost follow. The cut searches the video
    // for where it comes round: of the spans one turn long that start
    // after the first 0.75 s, the one whose last frame is nearest its
    // first. Here that is frames 4 to 9, and no whole turn. The same
    // video cut again keeps the same span.
    let record = m.home.join("moves/short/move.toml");
    let mut text = std::fs::read_to_string(&record).unwrap();
    text.push_str("\n[from]\nname = \"sway\"\nsha256 = \"0\"\n");
    text.push_str("start = 0.0\nend = 2.0\nloop_seam = 1.0\n");
    std::fs::write(&record, text).unwrap();
    let leans = [0, 40, 80, 10, 50, 90, 0, 40, 85, 75, 20, 90];
    let (api, _) = service(video_back(&m, "turns", 3, &leans));
    let short = ["--pose", "wave", "--move", "short", "--loop", "--api", &api];
    let short = [
        &short[..],
        &["--model", "kling_4_flash", "--name", "hero-turn"],
        &["--ratio", "720:1280"],
    ]
    .concat();
    let o = m.clip(&[&short[..], &["--dry-run"]].concat());
    let c = json(&o)["call"].clone();
    assert_eq!(
        (&c["seconds"], &c["credits"], &c["driver"]["turns"]),
        (
            &6.into(),
            &76.into(),
            &serde_json::json!({"seconds": 2.0, "played": 3})
        ),
        "{}",
        said(&o)
    );
    // The turns reach a call of five seconds or more (three of this
    // loop) whatever --seconds says, which no longer picks
    // them: --turns does, and the call's seconds and cost follow. A move
    // that is no marked loop is sent once, and its dry run says how to
    // cut one that comes round.
    let o = m.clip(&[&short[..], &["--dry-run", "--seconds", "10"]].concat());
    let c = json(&o)["call"].clone();
    assert_eq!(
        (&c["seconds"], &c["driver"]["turns"]["played"]),
        (&6.into(), &3.into())
    );
    let plain = |more: &[&str]| {
        let head = ["theme", "pose", "clip", "cheer", "blobs", "--actor", "hero"];
        let games = ["--games", m.games.to_str().unwrap(), "--dry-run"];
        said(&gp(&m.home, &[&head[..], &games[..], more].concat()))
    };
    let text = plain(&[&short[..], &["--seconds", "10"]].concat());
    assert!(
        text.contains("the 2.00 s loop played 3 times, 6.00 s, a call of 6 s")
            && text.contains("--seconds 10 is not used")
            && text.contains("cost: 76 credits"),
        "{text}"
    );
    let c = json(&m.clip(&[&short[..], &["--dry-run", "--turns", "2"]].concat()))["call"].clone();
    assert_eq!(
        (
            &c["seconds"],
            &c["credits"],
            &c["driver"]["turns"]["played"]
        ),
        (&4.into(), &51.into(), &2.into()),
        "{c}"
    );
    add_move(&m, "bare", "3");
    let text = plain(&["--pose", "wave", "--move", "bare", "--loop"]);
    assert!(
        text.contains("driver seam: ")
            && text.contains("bare is no marked loop")
            && text.contains("`gp move trim bare --loop --as NEW` first")
            && !text.contains(" loop played "),
        "{text}"
    );
    let v = json(&m.clip(&[&short[..], &["--yes"]].concat()));
    let span = serde_json::json!([4, 5, 6, 7, 8, 9]);
    assert_eq!(
        (&v["loop"]["start"], &v["loop"]["frames"], &v["frames"]),
        (&4.into(), &6.into(), &span),
        "{v}"
    );
    let (seam, first) = (&v["loop"]["seam"], &v["loop"]["first"]);
    assert!(
        seam.as_f64().unwrap() < 1.0 && first.as_f64().unwrap() > 1.5,
        "{v}"
    );
    let notes = v["notes"].to_string();
    assert!(
        notes.contains("loop: frames 4 to 9 of 12 (2.00 s), seam")
            && notes.contains("the first turn's was"),
        "{v}"
    );
    let kept = format!("clips/clip-hero-turn-{}.mp4", v["task"].as_str().unwrap());
    let again = ["--pose", "wave", "--loop", "--name", "hero-turn", "--video"];
    let v = json(&m.clip(&[&again[..], &[run.join(kept).to_str().unwrap()]].concat()));
    assert_eq!(
        (&v["loop"]["again"], &v["frames"]),
        (&true.into(), &span),
        "{v}"
    );
    assert!(v["notes"].to_string().contains("earlier cut kept"), "{v}");
    // The owner sends the clip's round back: its next dry run says why.
    let back = ["theme", "pending", "say", "cheer", "blobs"];
    let o = gp(
        &m.home,
        &[&back[..], &["--sent-back", "clip-hero-turn", "loop jumps"]].concat(),
    );
    assert!(o.status.success(), "{}", said(&o));
    let v = json(&m.clip(&[&short[..], &["--dry-run"]].concat()));
    assert_eq!(v["sent_back_for"], serde_json::json!(["loop jumps"]));
    // And the pending list, the page's, shows the round sent back with
    // those words, on a game with no ROM (GitHub issue 409).
    let o = gp(&m.home, &["theme", "pending", "cheer", "blobs", "--json"]);
    assert!(o.status.success(), "{}", said(&o));
    let v = json(&o);
    assert_eq!(v["counts"]["sent_back"], 1, "{v}");
    let poses = v["groups"][0]["poses"].as_array().unwrap();
    let turn = poses
        .iter()
        .find(|p| p["cell"] == "clip-hero-turn")
        .unwrap();
    assert_eq!(turn["items"][0]["sent_back"]["words"], "loop jumps", "{v}");
}

/// A move's rig (docs/moves.md, "The rig"): one paid call to a service
/// on this machine renders the move on the library's figure, and the
/// render is kept in the move's folder with its record. The key shows
/// nowhere. A rigged move drives a clip from its rig, and from its own
/// video with `--raw`. A move trimmed from it has its rig cut with it.
/// Once the move's video changes the rig is stale and drives nothing.
#[test]
fn a_move_is_rigged_and_drives_from_its_rig() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("no ffmpeg here: a rig is not tried");
        return;
    }
    let m = made();
    add_move(&m, "sway", "4");
    // What the service renders: four seconds, upright.
    let render = m.d.path().join("render.mp4");
    let card = "testsrc=duration=4:size=180x320:rate=24";
    ffmpeg(&["-f", "lavfi", "-i", card, "-pix_fmt", "yuv420p"], &render);
    let render = std::fs::read(&render).unwrap();
    let (api, asked) = service(render.clone());
    let key = "vk-0123456789abcdefghij";
    let rig = |more: &[&str]| {
        let args = [&["--json", "move"][..], more].concat();
        let env = [("VIGGLE_API_KEY", key), ("GP_VIGGLE_API", api.as_str())];
        gp_with(&m.home, &args, &env)
    };
    // With no figure nothing is rendered, and the refusal says how one
    // is kept.
    let o = rig(&["rig", "sway", "--dry-run"]);
    assert!(
        !o.status.success() && said(&o).contains("gp move figure FILE"),
        "{}",
        said(&o)
    );
    let figure = m.d.path().join("figure.png");
    std::fs::write(
        &figure,
        blob([64, 128], [200, 200, 200, 255], 32, 120, 24, 100).png(),
    )
    .unwrap();
    json(&rig(&["figure", figure.to_str().unwrap()]));
    // The dry run: a credit a second, and that the video is sent.
    let o = rig(&["rig", "sway", "--dry-run"]);
    assert_eq!(json(&o)["credits"], 4, "{}", said(&o));
    let o = gp_with(&m.home, &["move", "rig", "sway", "--dry-run"], &[]);
    let text = said(&o);
    assert!(
        text.contains("is SENT to Viggle") && text.contains("the move's rights are unknown"),
        "{text}"
    );
    // It asks, as every paid call does.
    let o = rig(&["rig", "sway"]);
    assert!(!o.status.success() && asked.lock().unwrap().is_empty());
    // The call: the figure, the move's video and a plain background go
    // as a form, the render is waited on and fetched, and it is kept.
    let o = rig(&["rig", "sway", "--yes"]);
    let v = json(&o);
    assert!(!said(&o).contains(key), "{}", said(&o));
    let sent = asked.lock().unwrap().clone();
    let lines: Vec<&str> = sent.iter().map(|a| a.0.as_str()).collect();
    assert!(
        lines[0].starts_with("POST /v1/renders")
            && lines[1].starts_with("GET /v1/videos/r1")
            && lines[2].starts_with("GET /out"),
        "{lines:?}"
    );
    for field in ["name=\"image\"", "name=\"motion_video\"", "solid"] {
        assert!(sent[0].1.contains(field), "{field}");
    }
    let dir = m.home.join("moves/sway");
    assert_eq!(std::fs::read(dir.join("rig.mp4")).unwrap(), render);
    let kept = &v["move"]["rig"];
    assert_eq!(
        (&kept["service"], &kept["render"], &kept["credits"]),
        (&"viggle".into(), &"r1".into(), &4.into()),
        "{v}"
    );
    assert_eq!(kept["source"], v["move"]["sha256"], "{v}");
    let ledger = std::fs::read_to_string(m.home.join("moves/ledger.jsonl")).unwrap();
    assert!(ledger.contains("\"downloaded\"") && !ledger.contains(key));
    // A current rig is not paid for twice.
    let o = rig(&["rig", "sway", "--yes"]);
    assert!(!o.status.success() && said(&o).contains("--again"));

    // The rig drives a clip, and the recipe keeps it beside the move.
    let dry = ["--pose", "wave", "--move", "sway", "--dry-run"];
    let c = json(&m.clip(&dry))["call"].clone();
    assert_eq!(
        (&c["move"]["driver"], &c["recipe"]["driven_by"]["rig"]),
        (&"rig".into(), &kept["sha256"]),
        "{c}"
    );
    assert_eq!(c["recipe"]["driven_by"]["sha256"], kept["source"]);
    let c = json(&m.clip(&[&dry[..], &["--raw"]].concat()))["call"].clone();
    assert_eq!(
        (&c["move"]["driver"], &c["recipe"]["driven_by"]["rig"]),
        (&"source".into(), &Value::Null),
        "{c}"
    );
    // A span cut out of the move takes the same span of its rig.
    let cut = [
        "trim", "sway", "--from", "0", "--to", "3", "--as", "sway-cut",
    ];
    let v = json(&rig(&cut));
    assert_eq!(
        (
            &v["rig"]["cut_from"],
            &v["rig"]["credits"],
            &v["rig"]["source"]
        ),
        (&"sway".into(), &0.into(), &v["sha256"]),
        "{v}"
    );
    assert!(m.home.join("moves/sway-cut/rig.mp4").is_file());
    // The move's video changes: the rig is stale, and the source drives.
    let source = dir.join("source.mp4");
    let mut bytes = std::fs::read(&source).unwrap();
    bytes.push(0);
    std::fs::write(&source, bytes).unwrap();
    let o = gp(&m.home, &["move", "show", "sway"]);
    assert!(said(&o).contains("stale"), "{}", said(&o));
    let c = json(&m.clip(&dry))["call"].clone();
    assert_eq!(c["move"]["driver"], "source", "{c}");
    assert_eq!(
        asked
            .lock()
            .unwrap()
            .iter()
            .filter(|a| a.0.starts_with("POST"))
            .count(),
        1
    );
}

/// A character's set of moves (docs/moves.md, "A character's set"): its
/// clips as made, missing and stale with what the rest costs, the dry
/// run's total the clips' own dry runs summed, and the missing made on
/// one yes while the made one is left. A draft whose still is approved
/// after it was made is the same figure's: not stale, and sent again.
/// So is one whose approved still the theme then draws as another file.
#[test]
fn a_set_of_moves_says_what_is_made_and_makes_the_rest() {
    if Command::new("ffmpeg").arg("-version").output().is_err() {
        eprintln!("no ffmpeg here: a set of moves is not tried");
        return;
    }
    let m = made();
    // The cheer's still is a picture of the run's, not yet made there.
    let hero = m.games.join("cheer/themes/blobs-src/actors/hero.toml");
    let text = std::fs::read_to_string(&hero).unwrap();
    let named = "name = \"cheer\"\n";
    std::fs::write(
        &hero,
        text.replace(named, &format!("{named}picture = \"hero-still\"\n")),
    )
    .unwrap();
    add_move(&m, "sway", "4");
    add_move(&m, "bob", "3");
    let (api, asked) = service(given_back(&m));
    let posts = || {
        let all = asked.lock().unwrap();
        all.iter().filter(|a| a.0.starts_with("POST")).count()
    };
    let set = |verb: &str, more: &[&str]| {
        let mut args = vec!["--json", "theme", "actor", "moves", verb, "cheer", "blobs"];
        args.extend(["--actor", "hero", "--games", m.games.to_str().unwrap()]);
        args.extend(more);
        gp(&m.home, &args)
    };
    for (clip, by, pose) in [
        ("hero-wave", "sway", "wave"),
        ("hero-step", "bob", "step"),
        ("hero-cheer", "sway", "cheer"),
    ] {
        let v = json(&set("add", &[clip, "--move", by, "--pose", pose]));
        assert_eq!(v["rights"], "unknown");
    }
    // A move the library has not got is not put in.
    let o = set("add", &["hero-bow", "--move", "bow", "--pose", "stand"]);
    assert!(!o.status.success(), "{}", said(&o));
    // Two are made on the final model; then one's move changes. A clip
    // of his own video is no clip of the set.
    let two = ["--only", "hero-wave,hero-step", "--final", "--api", &api];
    let v = json(&set("make", &[&two[..], &["--yes"]].concat()));
    assert_eq!(
        (v["made"].as_array().unwrap().len(), posts()),
        (2, 2),
        "{v}"
    );
    let source = m.home.join("moves/bob/source.mp4");
    let mut bytes = std::fs::read(&source).unwrap();
    bytes.push(0);
    std::fs::write(&source, bytes).unwrap();
    let frames = m.frames.to_str().unwrap();
    json(&m.clip(&["--pose", "stand", "--frames-dir", frames, "--count", "3"]));

    let v = json(&set("status", &[]));
    let states: Vec<(&str, &str)> = v["clips"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["clip"].as_str().unwrap(), c["state"].as_str().unwrap()))
        .collect();
    assert_eq!(
        states,
        [
            ("hero-wave", "made"),
            ("hero-step", "stale"),
            ("hero-cheer", "missing")
        ]
    );
    assert_eq!(v["clips"][0]["model"], "kling_4");
    assert_eq!(v["not_in_set"], serde_json::json!(["hero-stand"]));
    assert!(v["notice"].as_str().unwrap().starts_with("3 of 3"), "{v}");
    // The costs are the clips' own dry runs'.
    let own = |pose: &str, by: &str| {
        let dry = ["--move", by, "--model", "kling_4_flash", "--dry-run"];
        json(&m.clip(&[&["--pose", pose][..], &dry[..]].concat()))["call"]["credits"]
            .as_u64()
            .unwrap()
    };
    let sum = own("step", "bob") + own("cheer", "sway");
    assert_eq!(v["drafts_credits"], sum);
    let dry = json(&set("make", &["--dry-run", "--api", &api]));
    assert_eq!((&dry["credits"], posts()), (&sum.into(), 2), "{dry}");
    // The check's line, which is no problem of the theme's.
    let g = m.games.to_str().unwrap();
    let o = gp(
        &m.home,
        &["theme", "actor", "check", "cheer", "blobs", "--games", g],
    );
    assert!(
        o.status.success() && said(&o).contains("hero: 1 of 3 made, 1 stale"),
        "{}",
        said(&o)
    );
    // One yes makes the two and leaves the made one, at the set's rate:
    // three pictures a second of a video one second long.
    json(&set("defaults", &["--rate", "3"]));
    let v = json(&set("make", &["--yes", "--api", &api]));
    assert_eq!(
        (&v["made"], posts()),
        (&serde_json::json!(["hero-step", "hero-cheer"]), 4),
        "{v}"
    );
    let v = json(&set("status", &[]));
    assert_eq!(v["clips"][2]["state"], "draft", "{v}");
    assert_eq!(v["clips"][2]["pictures"], 3, "{v}");

    // The owner approves the cheer's still: the run's candidate is the
    // same figure the theme draws, so the draft stands and its recipe is
    // sent again.
    let run = m.home.join("work/theme-runs/cheer/blobs");
    let still = m.d.path().join("still.png");
    std::fs::write(&still, blob([64, 64], KEY, 32, 64, 56, 64).png()).unwrap();
    let made = gp_mcp::pose::Made {
        model: "test",
        credits: 0,
        outline: None,
        prompt: "",
        refs: Vec::new(),
    };
    let c = gp_mcp::pose::add_candidate(&run, "hero-still", &still, &made).unwrap();
    gp_mcp::pose::approve(&run, "hero-still", Some(&c.sha256)).unwrap();
    let c_still = c.sha256.clone();
    let v = json(&set("status", &[]));
    assert_eq!(v["clips"][2]["state"], "draft", "{v}");
    let o = m.clip(&["--pose", "cheer", "--redo", "--dry-run"]);
    assert!(o.status.success(), "{}", said(&o));
    assert_eq!(json(&o)["call"]["again"], true);

    // An approved clip is cut again from its kept video at another rate,
    // for nothing. Its approval stays on the earlier cut, and status says
    // the theme plays one not judged, at its own rate.
    gp_mcp::pose::approve(&run, "clip-hero-cheer", None).unwrap();
    let v = json(&set("recut", &["--only", "hero-cheer", "--rate", "2"]));
    assert_eq!(
        (&v["cut"][0]["pictures"], &v["credits"], posts()),
        (&2.into(), &0.into(), 4),
        "{v}"
    );
    assert!(gp_mcp::pose::approved(&run, "clip-hero-cheer"));
    let c = json(&set("status", &[]))["clips"][2].clone();
    assert_eq!(
        (&c["pictures"], &c["rate"], &c["unjudged"]),
        (&2.into(), &2.0.into(), &2.into()),
        "{c}"
    );
    // A clip's speed is a setting of its cut: the same video cut again
    // at speed 2 has the same pictures held half as long, for nothing,
    // and the set keeps the speed. With a tempo the length is said in
    // beats, and --beats takes the speed that makes the clip that long.
    // Where a picture would be held under a game frame, pictures are
    // skipped evenly. The approval stays where it was.
    json(&set("defaults", &["--bpm", "120"]));
    let cheer = ["--only", "hero-cheer"];
    let v = json(&set("recut", &[&cheer[..], &["--speed", "2"]].concat()))["cut"][0].clone();
    assert_eq!(
        (&v["pictures"], &v["seconds"], &v["speed"], &v["beats"]),
        (&3.into(), &0.5.into(), &2.0.into(), &1.0.into()),
        "{v}"
    );
    let kept = std::fs::read_to_string(m.games.join("cheer/themes/blobs-src/moves/hero.toml"));
    assert!(kept.unwrap().contains("speed = 2.0"));
    let o = set("recut", &[&cheer[..], &["--beats", "4"]].concat());
    let v = json(&o)["cut"][0].clone();
    assert_eq!(
        (&v["seconds"], &v["speed"], &v["skipped"]),
        (&2.0.into(), &0.5.into(), &0.into()),
        "{v}"
    );
    let v = json(&set(
        "recut",
        &[&cheer[..], &["--speed", "30", "--dry-run"]].concat(),
    ));
    assert_eq!(
        (&v["cut"][0]["pictures"], &v["cut"][0]["skipped"]),
        (&2.into(), &1.into()),
        "{v}"
    );
    assert!(gp_mcp::pose::approved(&run, "clip-hero-cheer"));
    assert_eq!(posts(), 4);

    // The theme's picture of the still is written again, another file of
    // the same figure, as a change of format makes it. An approved still
    // is its approved candidate: a clip made from it since kept the
    // picture the theme drew it as, so the cheer's draft stands and is
    // sent again from the run's candidate, not the theme's copy. A still
    // with no approved candidate is the theme's file, and the wave's clip
    // is stale.
    let encore = ["--pose", "cheer", "--name", "hero-encore", "--move", "sway"];
    let o = m.clip(&[&encore[..], &["--api", &api, "--yes"]].concat());
    assert!(o.status.success(), "{}", said(&o));
    let file = m.games.join("cheer/themes/blobs/theme/art/hero.png");
    let mut img = Rgba::load(&file).unwrap();
    let solid = img.pixels.iter_mut().find(|p| p[3] == 255).unwrap();
    solid[0] ^= 1;
    std::fs::write(&file, img.png()).unwrap();
    let v = json(&set("status", &[]));
    assert_eq!(
        (&v["clips"][0]["state"], &v["clips"][2]["state"]),
        (&"stale".into(), &c["state"]),
        "{v}"
    );
    let o = m.clip(&["--pose", "cheer", "--redo", "--dry-run"]);
    assert!(o.status.success(), "{}", said(&o));
    let sent = gp_mcp::pose::picture(&run, "hero-still", &c_still);
    assert_eq!(json(&o)["call"]["still_file"], sent.to_str().unwrap());
}
