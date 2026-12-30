//! `gp move` on small made-up videos: a box that slides to and fro in the
//! middle of a chequered ground, encoded by ffmpeg. With no ffmpeg here a
//! test that needs one is skipped.

use super::*;

const W: usize = 160;
const H: usize = 120;
const RATE: usize = 15;

/// A made-up video.
#[derive(Default)]
struct Shot {
    /// The ground slides, as under a camera that pans.
    pan: bool,
    /// The frame another ground starts at.
    cut: Option<usize>,
    /// A click track at this many beats a minute.
    clicks: Option<f64>,
    /// The box slides in for [`LEAD`] frames, then goes round a circle
    /// once every [`ROUND`] frames.
    round: bool,
    /// A dark figure on a plain light ground in place of the box: where
    /// the middle of its foot is and how many times [`BODY`] its size.
    /// It raises an arm to [`ARM`] and lowers it, once every [`WAVE`]
    /// frames.
    figure: Option<(f64, f64, f64)>,
}

const BODY: (f64, f64) = (16.0, 24.0);
const ARM: f64 = 40.0;
const WAVE: usize = 40;

/// How high the figure's arm is at a frame, in its own pixels.
fn arm(frame: usize) -> f64 {
    let k = frame % WAVE;
    ARM * k.min(WAVE - k) as f64 / (WAVE / 2) as f64
}

const LEAD: usize = 22;
const ROUND: usize = 24;

fn have_ffmpeg() -> bool {
    let there = Command::new("ffmpeg")
        .arg("-version")
        .output()
        .is_ok_and(|o| o.status.success());
    if !there {
        eprintln!("skipped: no ffmpeg here");
    }
    there
}

/// Four seconds of a shot, as `NAME.mp4` in `dir`.
fn video(dir: &Path, name: &str, shot: &Shot) -> PathBuf {
    let frames = 4 * RATE;
    let mut raw = Vec::with_capacity(frames * W * H * 3);
    for k in 0..frames {
        let lit = shot.cut.is_some_and(|c| k >= c);
        let slide = if shot.pan { 2 * k } else { 0 };
        let t = if k < frames / 2 { k } else { frames - k };
        let (bx, by) = if !shot.round {
            (60 + t, 40)
        } else if k < LEAD {
            (90 - 2 * (LEAD - k), 40)
        } else {
            let turn = (k - LEAD) as f64 / ROUND as f64 * std::f64::consts::TAU;
            (
                (65.0 + 25.0 * turn.cos()).round() as usize,
                (40.0 + 25.0 * turn.sin()).round() as usize,
            )
        };
        for y in 0..H {
            for x in 0..W {
                let boxed = (bx..bx + 30).contains(&x) && (by..by + 40).contains(&y);
                let ground = ((x + slide) / 8 * 37 + y / 8 * 91) % 100 + 20;
                let c = if let Some((foot, floor, times)) = shot.figure {
                    // The body, and the arm up from its right shoulder.
                    let (px, py) = (
                        (x as f64 + 0.5 - foot) / times,
                        (floor - y as f64 - 0.5) / times,
                    );
                    let body = px.abs() < BODY.0 / 2.0 && (0.0..BODY.1).contains(&py);
                    let raised = (2.0..BODY.0 / 2.0).contains(&px)
                        && (BODY.1..BODY.1 + arm(k)).contains(&py);
                    if body || raised { 30 } else { 235 }
                } else if boxed {
                    255
                } else if lit {
                    255 - ground
                } else {
                    ground
                } as u8;
                raw.extend([c, c, c]);
            }
        }
    }
    fs::write(dir.join("frames.raw"), raw).unwrap();
    let out = dir.join(format!("{name}.mp4"));
    let mut c = Command::new("ffmpeg");
    c.args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgb24"])
        .args(["-s", &format!("{W}x{H}"), "-r", &RATE.to_string(), "-i"])
        .arg(dir.join("frames.raw"));
    if let Some(bpm) = shot.clicks {
        // A 30 ms burst of a 1 kHz sine on each beat, as a WAV.
        let rate = 8000usize;
        let every = (60.0 / bpm * rate as f64) as usize;
        let pcm: Vec<u8> = (0..4 * rate)
            .flat_map(|i| {
                let s = if i % every < 240 {
                    (f64::from((i % every) as u32) * std::f64::consts::TAU * 1000.0 / 8000.0).sin()
                } else {
                    0.0
                };
                ((s * 20000.0) as i16).to_le_bytes()
            })
            .collect();
        let mut wav = Vec::new();
        wav.extend(b"RIFF");
        wav.extend((36 + pcm.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend(1u16.to_le_bytes());
        wav.extend((rate as u32).to_le_bytes());
        wav.extend((2 * rate as u32).to_le_bytes());
        wav.extend(2u16.to_le_bytes());
        wav.extend(16u16.to_le_bytes());
        wav.extend(b"data");
        wav.extend((pcm.len() as u32).to_le_bytes());
        wav.extend(pcm);
        fs::write(dir.join("clicks.wav"), wav).unwrap();
        c.arg("-i")
            .arg(dir.join("clicks.wav"))
            .args(["-c:a", "aac"]);
    }
    let o = c
        .args(["-c:v", "libx264", "-pix_fmt", "yuv420p"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    out
}

fn gp(home: &Path, cmd: MoveCmd) -> Result<Outcome> {
    run(&MoveArgs { library: None, cmd }, &crate::test_paths(home))
}

fn added(home: &Path, file: &Path, name: &str, style: &str) -> Move {
    gp(
        home,
        MoveCmd::Add {
            source: file.display().to_string(),
            name: name.to_owned(),
            about: About {
                style: Some(style.to_owned()),
                ..About::default()
            },
            dry_run: false,
            take: None,
            build: None,
        },
    )
    .unwrap();
    Move::read(&home.join("moves").join(name)).unwrap()
}

#[test]
fn a_file_is_copied_in_with_its_record_and_measures() {
    if !have_ffmpeg() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let file = video(d.path(), "plain", &Shot::default());
    let m = added(d.path(), &file, "slide", "footwork");
    let dir = d.path().join("moves/slide");
    assert_eq!(
        fs::read(dir.join("source.mp4")).unwrap(),
        fs::read(&file).unwrap()
    );
    assert_eq!(
        (
            m.format.as_str(),
            m.file.as_str(),
            m.rights,
            m.style.as_str()
        ),
        (FORMAT, "source.mp4", Rights::Unknown, "footwork")
    );
    assert_eq!(m.sha256, sha_of(&file).unwrap());
    let s = &m.measures;
    assert_eq!((s.width, s.height, s.fps, s.audio), (160, 120, 15.0, false));
    assert!((s.seconds - 4.0).abs() < 0.1, "{}", s.seconds);
    assert!(s.cuts.is_empty() && s.camera.steady, "{s:?}");
    assert!(s.motion.mean > 0.0 && s.blur.median > 0.0, "{s:?}");
    assert!(s.beats.is_none());
    // The performer's box holds all the box slides over, and not the
    // whole frame.
    let [x, y, w, h] = s.performer.expect("a box");
    assert!(x <= 60 && y <= 40 && x + w >= 120 && y + h >= 80, "{s:?}");
    assert!(w <= 100 && h <= 80, "{s:?}");
}

#[test]
fn a_cut_is_found_at_its_time() {
    if !have_ffmpeg() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let shot = Shot {
        cut: Some(30),
        ..Shot::default()
    };
    let (m, _) = measure::measure(&video(d.path(), "cut", &shot)).unwrap();
    assert_eq!(m.cuts, [2.0]);
}

#[test]
fn a_ground_that_slides_is_a_moving_camera() {
    if !have_ffmpeg() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let pan = Shot {
        pan: true,
        ..Shot::default()
    };
    let (still, _) = measure::measure(&video(d.path(), "still", &Shot::default())).unwrap();
    let (pan, _) = measure::measure(&video(d.path(), "pan", &pan)).unwrap();
    assert!(
        still.camera.steady && still.camera.border < 1.0,
        "{still:?}"
    );
    assert!(!pan.camera.steady && pan.cuts.is_empty(), "{pan:?}");
    assert!(still.performer.is_some() && pan.performer.is_none());
}

#[test]
fn a_click_track_gives_its_tempo() {
    if !have_ffmpeg() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let shot = Shot {
        clicks: Some(120.0),
        ..Shot::default()
    };
    let (m, _) = measure::measure(&video(d.path(), "clicks", &shot)).unwrap();
    let b = m.beats.expect("it has sound");
    let tempo = b.tempo.expect("a pulse");
    assert!((tempo - 120.0).abs() < 3.0, "{tempo}");
    assert!((7..=9).contains(&b.beats.len()), "{:?}", b.beats);
    assert!((7..=9).contains(&b.onsets.len()), "{:?}", b.onsets);
}

/// The best span keeps clear of the cut, and the new move says which
/// move and span it is of.
#[test]
fn a_trimmed_move_keeps_its_parent_and_span() {
    if !have_ffmpeg() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let shot = Shot {
        cut: Some(30),
        ..Shot::default()
    };
    let parent = added(d.path(), &video(d.path(), "cut", &shot), "whole", "waltz");
    let o = gp(
        d.path(),
        MoveCmd::Trim {
            name: "whole".to_owned(),
            from: None,
            to: None,
            best: Some(1.5),
            looped: None,
            to_pose: None,
            reach: ends::REACH,
            fill: None,
            new: "part".to_owned(),
        },
    )
    .unwrap();
    let m = Move::read(&d.path().join("moves/part")).unwrap();
    let from = m.from.clone().expect("its parent");
    assert_eq!(
        (from.name.as_str(), &from.sha256),
        ("whole", &parent.sha256)
    );
    assert!((from.end - from.start - 1.5).abs() < 0.01, "{from:?}");
    assert!(from.end <= 2.0 || from.start >= 2.0, "{from:?}");
    assert!(
        o.text
            .starts_with(&format!("Chose {} s to {} s", from.start, from.end)),
        "{}",
        o.text
    );
    assert_eq!((m.style.as_str(), m.rights), ("waltz", Rights::Unknown));
    assert!(m.measures.cuts.is_empty(), "{:?}", m.measures);
    assert!((m.measures.seconds - 1.5).abs() < 0.2, "{:?}", m.measures);
    assert_ne!(m.sha256, parent.sha256);
}

/// A box that slides in and then goes round: the best loop is one turn
/// of it, after the slide, and the move cut from it says so.
#[test]
fn a_loop_is_one_turn_of_what_comes_round() {
    if !have_ffmpeg() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let shot = Shot {
        round: true,
        ..Shot::default()
    };
    let m = added(d.path(), &video(d.path(), "round", &shot), "round", "");
    let (rate, turn) = (RATE as f64, ROUND as f64 / RATE as f64);
    let best = m.loops.first().expect("a loop");
    assert!(best.from >= (LEAD as f64 - 1.0) / rate, "{:?}", m.loops);
    assert!(
        (best.to - best.from - turn).abs() <= 2.0 / rate,
        "{:?}",
        m.loops
    );
    assert!((0.5..measure::SEAM).contains(&best.seam), "{:?}", m.loops);
    let o = gp(
        d.path(),
        MoveCmd::Trim {
            name: "round".to_owned(),
            from: None,
            to: None,
            best: None,
            looped: Some(1),
            to_pose: None,
            reach: ends::REACH,
            fill: None,
            new: "turn".to_owned(),
        },
    )
    .unwrap();
    let from = Move::read(&d.path().join("moves/turn"))
        .unwrap()
        .from
        .expect("its parent");
    assert_eq!(
        (from.start, from.end, from.loop_seam),
        (best.from, best.to, Some(best.seam))
    );
    assert!(o.text.starts_with("Chose loop 1, "), "{}", o.text);
    // A marked loop drives a clip that loops in whole turns, two at
    // least whatever its length: more to reach a call's three seconds,
    // and more that one whole turn lies after the 0.75 s a model takes
    // to settle, and more that the call is five seconds or longer.
    let dir = d.path().join("moves/turn");
    let mut by = driver::Driver::of(Move::read(&dir).unwrap(), &dir, false).unwrap();
    let mut turns = |seconds: f64, asked: Option<u32>, most: u32, looped: bool| {
        by.seconds = seconds;
        by.turns(looped, asked, (3, most), measure::SETTLE)
            .map(|p| (p.turns, p.said.is_some()))
            .map_err(|e| e.to_string())
    };
    for (seconds, n) in [
        (1.84, 3),
        (0.9, 5),
        (0.6, 7),
        (2.12, 2),
        (3.36, 2),
        (4.96, 2),
    ] {
        assert_eq!(turns(seconds, None, 30, true), Ok((Some(n), false)));
    }
    // --turns says how many, within what a call holds.
    assert_eq!(turns(4.96, Some(3), 30, true), Ok((Some(3), false)));
    let refused = turns(4.96, Some(7), 30, true).unwrap_err();
    assert!(refused.contains("--turns 1 to 6"), "{refused}");
    // Two turns that do not fit the model's longest call: one is sent,
    // and the seam's risk is said. A loop longer than that call is sent
    // by its seconds, and that is said too.
    assert_eq!(turns(6.0, None, 10, true), Ok((Some(1), true)));
    assert_eq!(turns(12.0, None, 10, true), Ok((None, true)));
    // A clip that does not loop is sent once, and takes no --turns.
    assert_eq!(turns(1.84, None, 30, false), Ok((None, false)));
    assert!(turns(1.84, Some(2), 30, false).is_err());
}

/// Three spans of a box that slides: the first ends a frame before the
/// second starts, so the two ends are one group and the second can
/// follow the first. The third's ends are near neither. Then two videos
/// of one figure on a plain ground, small on the left in one and half as
/// large again on the right in the other: a span of the first ends with
/// the arm where a span of the second starts, and the two are one group.
#[test]
fn the_ends_that_are_alike_are_a_group_and_say_what_can_follow() {
    if !have_ffmpeg() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    added(
        d.path(),
        &video(d.path(), "plain", &Shot::default()),
        "whole",
        "",
    );
    // Each span is cut between two frames.
    let at = |frame: f64| (frame - 0.5).max(0.0) / RATE as f64;
    for (new, from, to) in [
        ("one", 0.0, 20.0),
        ("two", 20.0, 35.0),
        ("three", 50.0, 56.0),
    ] {
        gp(
            d.path(),
            MoveCmd::Trim {
                name: "whole".to_owned(),
                from: Some(at(from)),
                to: Some(at(to)),
                best: None,
                looped: None,
                to_pose: None,
                reach: ends::REACH,
                fill: None,
                new: new.to_owned(),
            },
        )
        .unwrap();
    }
    let sheet = d.path().join("ends.png");
    let o = gp(
        d.path(),
        MoveCmd::Ends {
            names: ["one", "two", "three"].map(str::to_owned).to_vec(),
            style: None,
            within: None,
            reach: ends::REACH,
            sheet: Some(sheet.clone()),
        },
    )
    .unwrap();
    // A ground with a pattern is not plain: the box is compared.
    assert_eq!(o.json["measure"], "box", "{}", o.text);
    assert!(o.text.contains("These groups are rough"), "{}", o.text);
    assert_eq!(
        o.json["moves"],
        json!([
            {"name": "one", "start": "", "end": "A"},
            {"name": "two", "start": "A", "end": ""},
            {"name": "three", "start": "", "end": ""},
        ]),
        "{}",
        o.text
    );
    let follows = o.json["follows"].as_array().unwrap();
    assert_eq!(follows.len(), 1, "{}", o.text);
    assert_eq!(
        (&follows[0]["from"], &follows[0]["to"]),
        (&json!("one"), &json!("two"))
    );
    assert!(follows[0]["seam"].as_f64().unwrap() < 2.0, "{}", o.text);
    assert!(o.text.contains("in no group: one start"), "{}", o.text);
    assert!(Rgba::from_png(&fs::read(&sheet).unwrap()).is_ok());
    // The record keeps them, and show prints them.
    let shown = gp(
        d.path(),
        MoveCmd::Show {
            name: "one".to_owned(),
        },
    )
    .unwrap();
    assert!(
        shown
            .text
            .contains("starts in no group, ends in A, among one, two, three"),
        "{}",
        shown.text
    );
    plain(d.path());
    let o = gp(
        d.path(),
        MoveCmd::Ends {
            names: ["near-up", "far-on"].map(str::to_owned).to_vec(),
            style: None,
            within: None,
            reach: ends::REACH,
            sheet: Some(sheet.clone()),
        },
    )
    .unwrap();
    assert_eq!(o.json["measure"], "figure", "{}", o.text);
    assert_eq!(
        o.json["moves"],
        json!([
            {"name": "near-up", "start": "", "end": "A"},
            {"name": "far-on", "start": "A", "end": ""},
        ]),
        "{}",
        o.text
    );
    assert!(Rgba::from_png(&fs::read(&sheet).unwrap()).is_ok());
}

/// The two plain videos and their spans: `near-up` ends with the arm
/// half way up, and `far-on` starts there and ends with it up.
fn plain(home: &Path) {
    let at = |frame: f64| (frame - 0.5).max(0.0) / RATE as f64;
    for (name, figure, new, from, to) in [
        ("near", (40.0, 100.0, 1.0), "near-up", 0.0, 11.0),
        ("far", (110.0, 118.0, 1.5), "far-on", 11.0, 21.0),
    ] {
        let shot = Shot {
            figure: Some(figure),
            ..Shot::default()
        };
        added(home, &video(home, name, &shot), name, "");
        gp(
            home,
            MoveCmd::Trim {
                name: name.to_owned(),
                from: Some(at(from)),
                to: Some(at(to)),
                best: None,
                looped: None,
                to_pose: None,
                reach: ends::REACH,
                fill: None,
                new: new.to_owned(),
            },
        )
        .unwrap();
    }
}

/// A span that starts and ends between two poses is cut to the pose of
/// a kept group: from the moment after its start to the one before its
/// end where the arm is half way up. With no such moment in reach
/// nothing is cut.
#[test]
fn a_move_is_cut_to_a_kept_groups_pose() {
    if !have_ffmpeg() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    plain(d.path());
    let cut = |name: &str, from: Option<f64>, to_pose: Option<&str>, reach: f64, new: &str| {
        gp(
            d.path(),
            MoveCmd::Trim {
                name: name.to_owned(),
                from,
                to: from.map(|_| 33.5 / RATE as f64),
                best: None,
                looped: None,
                to_pose: to_pose.map(str::to_owned),
                reach,
                fill: None,
                new: new.to_owned(),
            },
        )
    };
    // Frames 6 to 33 of the wave: the arm at 12 going up, then at 14
    // coming down.
    cut("near", Some(5.5 / RATE as f64), None, 0.0, "off").unwrap();
    let none = cut("off", None, Some("A"), ends::REACH, "home")
        .err()
        .expect("refused");
    assert!(none.to_string().contains("no groups are kept"), "{none}");
    gp(
        d.path(),
        MoveCmd::Ends {
            names: ["near-up", "far-on"].map(str::to_owned).to_vec(),
            style: None,
            within: None,
            reach: ends::REACH,
            sheet: None,
        },
    )
    .unwrap();
    let none = cut("off", None, Some("A"), 0.0, "home")
        .err()
        .expect("refused");
    assert!(
        none.to_string()
            .contains("no moment within 0 s of off's start is in A"),
        "{none}"
    );
    let o = cut("off", None, Some("A"), ends::REACH, "home").unwrap();
    let from = Move::read(&d.path().join("moves/home"))
        .unwrap()
        .from
        .expect("its parent");
    let pose = from.pose.clone().expect("its pose");
    assert_eq!(pose.group, "A");
    assert!(pose.start < 1.5 && pose.end < 1.5, "{pose:?}");
    // The arm is half way up 4 or 5 frames in, and as many before the
    // end.
    let frames = |s: f64| s * RATE as f64;
    assert!((3.5..=5.5).contains(&frames(from.start)), "{from:?}");
    assert!((22.5..=25.5).contains(&frames(from.end)), "{from:?}");
    assert!(o.text.contains("the start is in A"), "{}", o.text);
}

#[test]
fn the_list_ranks_a_clean_move_over_one_with_a_cut() {
    if !have_ffmpeg() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let cut = Shot {
        cut: Some(30),
        ..Shot::default()
    };
    added(d.path(), &video(d.path(), "cut", &cut), "a-cut", "waltz");
    added(
        d.path(),
        &video(d.path(), "clean", &Shot::default()),
        "clean",
        "footwork",
    );
    let list = |style: Option<&str>| {
        gp(
            d.path(),
            MoveCmd::List {
                rights: Vec::new(),
                style: style.map(str::to_owned),
                tag: None,
            },
        )
        .unwrap()
    };
    let o = list(None);
    let lines: Vec<&str> = o.text.lines().collect();
    assert!(lines[0].starts_with(" 70  clean  "), "{}", o.text);
    assert!(
        lines[1].starts_with(" 55  a-cut  ") && lines[1].ends_with(": 1 cut"),
        "{}",
        o.text
    );
    // What no reviewer has said is not known, and costs nothing.
    assert!(
        lines[0].contains("people ?, whole body ?, face ?"),
        "{}",
        o.text
    );
    gp(
        d.path(),
        MoveCmd::Set {
            name: "a-cut".to_owned(),
            people: Some(1),
            whole_body: Some(YesNo::Yes),
            face: Some(YesNo::No),
            about: About::default(),
        },
    )
    .unwrap();
    let o = list(Some("waltz"));
    assert_eq!(o.json["moves"].as_array().unwrap().len(), 1);
    assert_eq!(o.json["moves"][0]["score"], 65);
    assert!(o.text.ends_with(": 1 cut; no face\n"), "{}", o.text);
}

#[test]
fn a_library_inside_a_git_work_tree_is_refused() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join(".git")).unwrap();
    let a = MoveArgs {
        library: Some(d.path().join("moves")),
        cmd: MoveCmd::List {
            rights: Vec::new(),
            style: None,
            tag: None,
        },
    };
    let e = run(&a, &crate::test_paths(&d.path().join("home")))
        .err()
        .unwrap();
    assert!(e.to_string().contains("inside the git work tree"), "{e}");
}

/// No call is made here: the dry run says the calls, and a downloader
/// that isn't installed is named with how to get it.
#[test]
fn a_link_is_fetched_one_video_at_a_time_with_yt_dlp() {
    let d = tempfile::tempdir().unwrap();
    let link = "https://video.example/post/1";
    let add = |dry: bool, program: &str| {
        add(
            &d.path().join("moves"),
            link,
            "post",
            &About::default(),
            dry,
            program,
        )
    };
    let o = add(true, YT_DLP).unwrap();
    let calls = o.json["calls"].as_array().unwrap();
    assert_eq!(calls.len(), 2, "{}", o.text);
    for c in calls {
        let c = c.as_str().unwrap();
        assert!(
            c.starts_with("yt-dlp --no-playlist ") && c.ends_with(&format!(" -- {link}")),
            "{c}"
        );
    }
    assert!(calls[1].as_str().unwrap().contains("--write-info-json"));
    assert!(!d.path().join("moves").exists());
    let e = add(false, "yt-dlp-that-is-not-here")
        .err()
        .unwrap()
        .to_string();
    assert!(e.contains("Install it (brew install yt-dlp"), "{e}");
    assert!(!d.path().join("moves/post").exists());
}

/// A phrase drawn in a build is found by the plain move of the same
/// phrase and that build, and no other build finds it.
#[test]
fn a_phrase_drawn_in_a_build_is_found_by_its_plain_move_and_the_build() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("moves");
    fs::write(d.path().join("pack.bvh"), b"x").unwrap();
    let at = d.path().join("spin.toml");
    let text = "format = \"gp-phrase 1\"\nbpm = 120\nfile = \"pack.bvh\"\n[[piece]]\ntake = \"turn\"\nbeats = 4\n";
    let plain = phrase::Phrase::read(text, &at).unwrap();
    let built = phrase::Phrase::read(&format!("{text}[build]\nlegs = 0.5\n"), &at).unwrap();
    for (name, p) in [("spin", &plain), ("spin-fox", &built)] {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        let m = Move {
            name: name.to_owned(),
            phrase: Some(p.clone()),
            ..Move::default()
        };
        m.write(&dir).unwrap();
    }
    let short = built.build.clone().unwrap();
    assert_eq!(
        drawn_in(&root, "spin", &short).unwrap().as_deref(),
        Some("spin-fox")
    );
    let other = phrase::Build {
        legs: 2.0,
        ..short.clone()
    };
    assert_eq!(drawn_in(&root, "spin", &other).unwrap(), None);
    assert_eq!(build_of(&root, "spin-fox"), Some(short));
    assert_eq!(build_of(&root, "spin"), None);
}

/// A span cut from a phrase sent two turns holds the second turn's
/// first beat, and a span before it the first's.
#[test]
fn a_phrases_first_beat_is_found_in_a_span() {
    assert_eq!(measure::beat_in(4.933, 24.0, 83, 118), Some(118));
    assert_eq!(measure::beat_in(4.933, 24.0, 118, 118), Some(118));
    assert_eq!(measure::beat_in(4.933, 24.0, 0, 100), Some(0));
    assert_eq!(measure::beat_in(4.933, 24.0, 10, 100), None);
}

/// A fill slows a span by the two lengths' ratio, and one shorter than
/// the span is refused.
#[test]
fn a_fill_slows_a_span_and_a_shorter_one_is_refused() {
    let k = fill::factor(0.5, 4.0).unwrap();
    assert_eq!(
        fill::filter(k, 30.0),
        "tpad=stop_mode=clone:stop=3,setpts=8*PTS,minterpolate=fps=30:mi_mode=mci:mc_mode=aobmc:vsbmc=1"
    );
    let e = fill::factor(2.0, 1.5).unwrap_err().to_string();
    assert!(e.contains("shorter than the span"), "{e}");
}
