//! The lines of a theme's built files that are the theme's own, made from
//! its settings' `[build]` in place of copied text (GitHub issue 309):
//!
//! - `[build.head]`: art.txt's head, `gp-art 1`, `scale` and `#+
//!   draw_scale`;
//! - `[build.limit]`: the `limit` line;
//! - `[[build.scene]]`: a `#+ scene` line and its `#+ scene_when` lines;
//! - `[[build.emitter]]`: a `#+ emitter` line, what a burst of particles
//!   looks like (GitHub issue 337);
//! - `[[build.sky]]`: `#+ sky` lines, where a level's own picture is clear
//!   (GitHub issue 359), placed with the far layers.
//! - `[[build.far_layer]]`: a `#+ far_layer` line, a picture that slides
//!   with the level's camera at a rate of its own (GitHub issue 338);
//! - `[build.made]`: the made-from facts' head, `gp-made-from 1`, `sheets`
//!   and `made-with`.
//!
//! The plan's entries `head`, `limit`, `scenes`, `emitters` and `far_layers`
//! place them. Each takes a `note`, written as note lines above its line
//! ([`crate::shown::note_lines`]).

use serde::{Deserialize, Serialize};

use crate::build::Stream;
use crate::shown::{Note, Test, note_lines, test_words};

/// The first line of each built file.
pub const ART_FORMAT: &str = "gp-art 1";
pub const MADE_FROM_FORMAT: &str = "gp-made-from 1";
pub const FRAME_CHECKS_FORMAT: &str = "gp-frame-checks 1";

/// The plan's entries that place the theme's own made lines.
pub const HEAD: &str = "head";
pub const LIMIT: &str = "limit";
pub const SCENES: &str = "scenes";
pub const EMITTERS: &str = "emitters";
pub const FAR_LAYERS: &str = "far_layers";

/// `[build.head]`: art.txt's head after its first line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Head {
    /// Written under the first line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
    /// The art's pixels to one of the game's (`scale N`), 1 to 16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<u32>,
    /// The scale it is drawn at when none is picked (`#+ draw_scale N`),
    /// 1 to 16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw_scale: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draw_scale_note: Note,
}

/// `[build.limit]`: whether the board's limit of sprites a line holds
/// (`limit on`) or not (`limit off`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    pub on: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[build.lit]`: how a body in a routine's burst of light is drawn
/// (`#+ lit WHITE HALO COVER`; GitHub issue 447), each in hundredths.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lit {
    pub white: u8,
    pub halo: u8,
    pub cover: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[build.stands]`: a routine's actor is drawn at its place's size, `tall`
/// pixels of its picture that tall (`#+ stands TALL`; GitHub issue 465).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stands {
    pub tall: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[[build.scene]]`: a scene of the theme's own, its file in the theme
/// and the settings screen's line that plays it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub name: String,
    pub file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub settings: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
    /// When the game plays it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub when: Vec<SceneWhen>,
}

/// `[[build.scene.when]]`: the scene plays on the frame `then` holds,
/// `after` having held the frame before; `once` for the first time only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SceneWhen {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub after: Vec<Test>,
    pub then: Vec<Test>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[[build.emitter]]`: what the bursts of particles the model's effects
/// start by this name look like, and how they fly
/// ([`gp_present::particles::Emitter`]). A pair is a range each particle
/// takes its own from.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Emitter {
    pub name: String,
    /// `"#rrggbb"`, or `art`: one of the two.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// A picture of the theme's, its file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub art: Option<String>,
    /// Each one's width and height in game pixels; 1 by 1 when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<[i64; 2]>,
    pub count: u32,
    /// Frames each lives.
    pub life: [i64; 2],
    /// In 256ths of a game pixel a frame.
    #[serde(default)]
    pub speed: [i64; 2],
    /// In degrees: 0 right, 90 down, 270 up. All round when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<[i64; 2]>,
    /// What each frame adds to the speed down, in 256ths of a game pixel.
    #[serde(default)]
    pub pull: i64,
    /// The frames at the end of its life over which each fades out.
    #[serde(default)]
    pub fade: i64,
    #[serde(default)]
    pub seed: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[[build.far_layer]]`: a picture whose place reads the level's camera
/// at a rate of its own ([`gp_present::art::far`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FarLayer {
    pub name: String,
    /// The theme's picture file.
    pub art: String,
    /// Its width and height in game pixels.
    pub size: [i64; 2],
    /// Its top left in the level, with the camera at the level's top left.
    #[serde(default)]
    pub at: [i64; 2],
    /// How fast it slides left to right and up and down, in 1024ths of the
    /// level's own: 1024 moves with the level, 0 never moves.
    pub rate: [i64; 2],
    /// How fast it slides with the heading and the pitch of a `camera` view,
    /// in 1024ths of the horizon's own (GitHub issue 326). Left out: it does
    /// not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<[i64; 2]>,
    /// How far it moves by itself each game frame, left to right and down,
    /// in 1024ths of a game pixel (GitHub issue 499). Left out: it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drift: Option<[i64; 2]>,
    /// `along`, `across` or `both`: the ways it repeats. Left out: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<String>,
    /// `behind` the level (left out), `over` it and behind the bodies, or in
    /// `front` of them. None with a `lane`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand: Option<String>,
    /// In place of `stand`: the lane of the theme's view it is on, and how
    /// far along it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<i64>,
    /// The room it is in, by its name in the data layer. Left out: every
    /// room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[[build.sky]]`: where a level's own picture is sky, clear for the far
/// layers behind it ([`gp_present::art::far::SkyRule`]).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sky {
    /// The room it is in, by its name in the data layer. Left out: every
    /// room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// The boxes that are sky, `[x, y, w, h]` in game pixels. Left out: the
    /// whole level.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub boxes: Vec<[i64; 4]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[build.made]`: the made-from facts' head after its first line.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Made {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
    /// The sheets' plan the cells are of (`sheets PATH`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheets: Option<String>,
    /// The tools that made the pictures (`made-with TOOL...`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub made_with: Vec<String>,
}

fn word(what: &str, w: &str, problems: &mut Vec<String>) {
    if w.is_empty() || w.chars().any(char::is_whitespace) {
        problems.push(format!("{what} {w:?} is not one word"));
    }
}

fn scale(what: &str, n: Option<u32>, problems: &mut Vec<String>) {
    if let Some(n) = n.filter(|n| !(1..=16).contains(n)) {
        problems.push(format!("{what} is {n}; it is 1 to 16"));
    }
}

/// A stream's head: its first line and what the record adds.
pub fn head_lines(
    s: Stream,
    head: Option<&Head>,
    made: Option<&Made>,
) -> (Vec<String>, Vec<String>) {
    let mut problems = Vec::new();
    let lines = match s {
        Stream::Art => {
            let mut out = vec![ART_FORMAT.to_owned()];
            if let Some(h) = head {
                scale("[build.head]: scale", h.scale, &mut problems);
                scale("[build.head]: draw_scale", h.draw_scale, &mut problems);
                out.extend(note_lines(&h.note));
                out.extend(h.scale.map(|n| format!("scale {n}")));
                out.extend(note_lines(&h.draw_scale_note));
                out.extend(h.draw_scale.map(|n| format!("#+ draw_scale {n}")));
            }
            out
        }
        Stream::MadeFrom => {
            let mut out = vec![MADE_FROM_FORMAT.to_owned()];
            if let Some(m) = made {
                out.extend(note_lines(&m.note));
                if let Some(p) = &m.sheets {
                    word("[build.made]: sheets", p, &mut problems);
                    out.push(format!("sheets {p}"));
                }
                for t in &m.made_with {
                    word("[build.made]: made_with's tool", t, &mut problems);
                }
                if !m.made_with.is_empty() {
                    out.push(format!("made-with {}", m.made_with.join(" ")));
                }
            }
            out
        }
        Stream::FrameChecks => vec![FRAME_CHECKS_FORMAT.to_owned()],
    };
    (lines, problems)
}

/// The `limit` line.
pub fn limit_lines(l: &Limit) -> Vec<String> {
    let mut out = note_lines(&l.note);
    out.push(format!("limit {}", if l.on { "on" } else { "off" }));
    out
}

/// The `#+ lit` and `#+ stands` lines, which follow the `limit` line.
pub fn routine_lines(lit: Option<&Lit>, stands: Option<&Stands>) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(l) = lit {
        out.extend(note_lines(&l.note));
        out.push(format!("#+ lit {} {} {}", l.white, l.halo, l.cover));
    }
    if let Some(s) = stands {
        out.extend(note_lines(&s.note));
        out.push(format!("#+ stands {}", s.tall));
    }
    out
}

/// Each scene's `#+ scene` line and its `#+ scene_when` lines.
pub fn scene_lines(scenes: &[Scene]) -> (Vec<String>, Vec<String>) {
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for (i, x) in scenes.iter().enumerate() {
        let what = format!("[[build.scene]] {}", x.name);
        word("[[build.scene]]: name", &x.name, &mut problems);
        word(&format!("{what}: file"), &x.file, &mut problems);
        if scenes[..i].iter().any(|y| y.name == x.name) {
            problems.push(format!("{what}: the name is another scene's"));
        }
        out.extend(note_lines(&x.note));
        out.push(match &x.settings {
            Some(t) if t.trim().is_empty() => {
                problems.push(format!("{what}: settings is empty"));
                continue;
            }
            Some(t) => format!("#+ scene {} {} settings {t}", x.name, x.file),
            None => format!("#+ scene {} {}", x.name, x.file),
        });
        for w in &x.when {
            let then = match test_words(&w.then) {
                Ok(t) => t,
                Err(_) => {
                    problems.push(format!("{what}: a `when` has no `then` test"));
                    continue;
                }
            };
            let mut l = format!("#+ scene_when {}", x.name);
            if w.once {
                l.push_str(" once");
            }
            if let Ok(a) = test_words(&w.after) {
                l.push_str(&format!(" after {a} then"));
            }
            out.extend(note_lines(&w.note));
            out.push(format!("{l} {then}"));
        }
    }
    (out, problems)
}

/// Each emitter's `#+ emitter` line.
pub fn emitter_lines(emitters: &[Emitter]) -> (Vec<String>, Vec<String>) {
    use gp_present::particles::{Emitter as Rule, Shows};
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for (i, x) in emitters.iter().enumerate() {
        let what = format!("[[build.emitter]] {}", x.name);
        word("[[build.emitter]]: name", &x.name, &mut problems);
        if emitters[..i].iter().any(|y| y.name == x.name) {
            problems.push(format!("{what}: the name is another emitter's"));
        }
        let shows = match (&x.color, &x.art) {
            (Some(c), None) => match gp_theme::color::Rgb::parse(c) {
                Ok(c) => Shows::Color(c.0),
                Err(e) => {
                    problems.push(format!("{what}: color: {e}"));
                    continue;
                }
            },
            (None, Some(a)) => {
                word(&format!("{what}: art"), a, &mut problems);
                Shows::Art(a.clone())
            }
            _ => {
                problems.push(format!("{what}: has one of `color` and `art`"));
                continue;
            }
        };
        let rule = Rule {
            name: x.name.clone(),
            count: x.count,
            life: x.life,
            speed: x.speed,
            angle: x.angle.unwrap_or([0, 360]),
            pull: x.pull,
            fade: x.fade,
            seed: x.seed,
            size: x.size.unwrap_or([1, 1]),
            shows,
        };
        problems.extend(rule.problems().iter().map(|p| format!("{what}: {p}")));
        out.extend(note_lines(&x.note));
        out.push(format!("#+ emitter {}", rule.words()));
    }
    (out, problems)
}

/// The numbers of a view's lanes.
fn lanes_of(v: &crate::place::View) -> Vec<i64> {
    v.placing()
        .map_or_else(|| v.lanes().iter().map(|l| l.lane).collect(), |p| p.lanes())
}

/// The screens the data layer `data` gives a record's `room`, each to have a
/// line of its own; the one word for every screen with no room.
fn room_screens(
    what: &str,
    room: Option<&str>,
    data: Option<&crate::data::Data>,
    problems: &mut Vec<String>,
) -> Vec<Option<String>> {
    let (room, d) = match (room, data) {
        (None, _) => return vec![None],
        (Some(room), Some(d)) => (room, d),
        (Some(room), None) => {
            problems.push(format!(
                "{what}: it is in the room {room}, and the build plan names no data layer (`data` in [build])"
            ));
            return Vec::new();
        }
    };
    let screens = crate::room_lines::screens_of(&crate::room_lines::entries(d, room));
    if screens.is_empty() {
        problems.push(format!("{what}: the set {} has no room {room}", d.set));
    }
    screens.into_iter().map(Some).collect()
}

/// Each sky's `#+ sky` lines, one a box for each screen of its room.
pub fn sky_lines(skies: &[Sky], data: Option<&crate::data::Data>) -> (Vec<String>, Vec<String>) {
    use gp_present::art::far::SkyRule;
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for x in skies {
        let what = format!(
            "[[build.sky]] {}",
            x.room.as_deref().unwrap_or("of every room")
        );
        out.extend(note_lines(&x.note));
        for screen in room_screens(&what, x.room.as_deref(), data, &mut problems) {
            let boxes = x.boxes.iter().copied().map(Some);
            let all = x.boxes.is_empty().then_some(None);
            for bounds in boxes.chain(all) {
                let rule = SkyRule {
                    screen: screen.clone(),
                    bounds,
                };
                problems.extend(rule.problem().map(|p| format!("{what}: {p}")));
                out.push(format!("#+ sky {}", rule.words()));
            }
        }
    }
    (out, problems)
}

/// Each far layer's `#+ far_layer` line, one for each screen the data layer
/// `data` gives its room.
pub fn far_layer_lines(
    layers: &[FarLayer],
    data: Option<&crate::data::Data>,
    view: Option<&crate::place::View>,
) -> (Vec<String>, Vec<String>) {
    use gp_present::art::far::{FarRule, REPEATS, Stand};
    let (mut out, mut problems) = (Vec::new(), Vec::new());
    for (i, x) in layers.iter().enumerate() {
        let what = format!("[[build.far_layer]] {}", x.name);
        word("[[build.far_layer]]: name", &x.name, &mut problems);
        word(&format!("{what}: art"), &x.art, &mut problems);
        if layers[..i].iter().any(|y| y.name == x.name) {
            problems.push(format!("{what}: the name is another far layer's"));
        }
        let repeat = x.repeat.as_deref().unwrap_or("none");
        let Some(&(_, repeat)) = REPEATS.iter().find(|(n, _)| *n == repeat) else {
            problems.push(format!(
                "{what}: repeat is {repeat:?}; it is `along`, `across` or `both`"
            ));
            continue;
        };
        let stand = match (x.stand.as_deref(), x.lane, x.distance) {
            (None | Some("behind"), None, None) => Stand::Behind,
            (Some("over"), None, None) => Stand::Over,
            (Some("front"), None, None) => Stand::Front,
            (None, Some(lane), distance) => Stand::Lane {
                lane,
                distance: distance.unwrap_or(0),
            },
            _ => {
                problems.push(format!(
                    "{what}: takes a `stand` of `behind`, `over` or `front`, or a `lane` with a `distance`"
                ));
                continue;
            }
        };
        if let Stand::Lane { lane, .. } = stand {
            match view {
                None => problems.push(format!(
                    "{what}: is on a lane, and the build plan names no view (`view` in [build])"
                )),
                Some(v) if !lanes_of(v).contains(&lane) => {
                    problems.push(format!("{what}: the view {} has no lane {lane}", v.name));
                }
                Some(_) => {}
            }
        }
        if x.turn.is_some() && view.is_none_or(|v| v.kind != crate::place::CAMERA) {
            problems.push(format!(
                "{what}: has a `turn`, which slides it with a view of the kind `camera`, and the build plan's view is not one"
            ));
        }
        let screens = room_screens(&what, x.room.as_deref(), data, &mut problems);
        out.extend(note_lines(&x.note));
        for (n, screen) in screens.into_iter().enumerate() {
            let rule = FarRule {
                screen,
                name: x.name.clone(),
                art: x.art.clone(),
                size: x.size,
                at: x.at,
                rate: x.rate,
                repeat,
                stand,
                turn: x.turn,
                drift: x.drift,
            };
            if n == 0 {
                problems.extend(rule.problems().iter().map(|p| format!("{what}: {p}")));
            }
            out.push(format!("#+ far_layer {}", rule.words()));
        }
    }
    (out, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GitHub issue 338: a far layer's record makes the line the art rules
    /// read, and what is wrong with one is named.
    #[test]
    fn a_far_layer_is_made_from_its_record() {
        let hills: FarLayer = toml::from_str(
            "name = \"hills\"\nart = \"art/hills.png\"\nsize = [64, 48]\nat = [0, 120]\n\
             rate = [512, 1024]\nrepeat = \"along\"\n",
        )
        .unwrap();
        let make = |x: &FarLayer| far_layer_lines(std::slice::from_ref(x), None, None);
        let (l, bad) = make(&hills);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(
            l,
            ["#+ far_layer - hills art/hills.png 64 48 0 120 512 1024 along behind"]
        );
        let rules = gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", l[0])).unwrap();
        assert!(rules.skipped.is_empty() && rules.depth.far.len() == 1);

        // With the camera's heading and pitch (GitHub issue 326).
        let turning = FarLayer {
            turn: Some([1024, 512]),
            ..hills.clone()
        };
        assert!(make(&turning).1[0].contains("kind `camera`"));
        let camera = crate::place::from_text(
            "name = \"c\"\nkind = \"camera\"\nvanish = [128, 90]\nfocal = 160\n[camera]\n",
        )
        .unwrap();
        let (l, bad) = far_layer_lines(&[turning], None, Some(&camera));
        assert!(
            bad.is_empty() && l[0].ends_with(" along behind turn 1024 512"),
            "{l:?} {bad:?}"
        );

        let view = crate::place::from_text(
            "format = \"gp-view 1\"\nname = \"flat\"\nkind = \"flat\"\n\n\
             [[lane]]\nlane = 2\norigin = [0, 0]\nalong = [1, 0]\nup = [0, 1]\nnearer = \"more\"\n",
        )
        .unwrap();
        let on = |lane| FarLayer {
            lane: Some(lane),
            distance: Some(40),
            ..hills.clone()
        };
        let with = |x: FarLayer| far_layer_lines(&[x], None, Some(&view));
        let (l, bad) = with(on(2));
        assert!(
            bad.is_empty() && l[0].ends_with(" along lane 2 40"),
            "{l:?} {bad:?}"
        );
        assert!(with(on(3)).1[0].contains("flat has no lane 3"));
        assert!(make(&on(2)).1[0].contains("names no view"));

        let wrong = |x: FarLayer, says: &str| {
            let bad = make(&x).1;
            assert!(bad.iter().any(|b| b.contains(says)), "{says}: {bad:?}");
        };
        let h = || hills.clone();
        wrong(
            FarLayer {
                rate: [-1, 0],
                ..h()
            },
            "rate is -1 and 0",
        );
        wrong(
            FarLayer {
                size: [4, 48],
                ..h()
            },
            "a side that repeats is 8",
        );
        wrong(
            FarLayer {
                repeat: Some("down".into()),
                ..h()
            },
            "repeat is \"down\"",
        );
        wrong(
            FarLayer {
                stand: Some("near".into()),
                ..h()
            },
            "takes a `stand`",
        );
        wrong(
            FarLayer {
                stand: Some("over".into()),
                ..on(2)
            },
            "takes a `stand`",
        );
        wrong(
            FarLayer {
                room: Some("hall".into()),
                ..h()
            },
            "names no data layer",
        );
        assert!(far_layer_lines(&[h(), h()], None, None).1[0].contains("another far layer's"));
    }

    /// GitHub issue 337: an emitter's record makes the line the art rules
    /// read, and what is wrong with one is named.
    #[test]
    fn an_emitter_is_made_from_its_record() {
        let e: Emitter = toml::from_str(
            "name = \"puff\"\ncolor = \"#ffcc00\"\ncount = 24\nlife = [12, 30]\n\
             speed = [128, 512]\nangle = [180, 360]\npull = 24\nfade = 8\nseed = 5\nsize = [2, 2]\n",
        )
        .unwrap();
        let (l, bad) = emitter_lines(std::slice::from_ref(&e));
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(
            l,
            ["#+ emitter puff 24 12 30 128 512 180 360 24 8 5 2 2 color=ffcc00"]
        );
        let rules = gp_present::art::ArtRules::read(&format!("gp-art 1\n{}\n", l[0])).unwrap();
        assert!(rules.skipped.is_empty() && rules.emitters.len() == 1);
        let leaf = Emitter {
            color: None,
            art: Some("art/leaf.png".into()),
            angle: None,
            size: None,
            ..e.clone()
        };
        assert_eq!(
            emitter_lines(&[leaf]).0,
            ["#+ emitter puff 24 12 30 128 512 0 360 24 8 5 1 1 art=art/leaf.png"]
        );
        let both = Emitter {
            art: Some("art/leaf.png".into()),
            ..e.clone()
        };
        let long = Emitter {
            life: [1, 601],
            ..e.clone()
        };
        assert!(emitter_lines(&[both]).1[0].contains("one of `color` and `art`"));
        assert!(emitter_lines(&[long]).1[0].contains("life is 1 to 601"));
        assert!(emitter_lines(&[e.clone(), e]).1[0].contains("another emitter's"));
    }

    fn test(counter: &str, value: i64) -> Test {
        Test {
            counter: counter.to_owned(),
            cmp: "==".to_owned(),
            value,
        }
    }

    #[test]
    fn the_heads_are_made_from_their_records() {
        let h = Head {
            note: Some("Moss Hop in clay.".into()),
            scale: Some(8),
            draw_scale: Some(4),
            draw_scale_note: Some("Drawn at 4.".into()),
        };
        let (l, bad) = head_lines(Stream::Art, Some(&h), None);
        assert_eq!(
            l,
            [
                "gp-art 1",
                "# Moss Hop in clay.",
                "scale 8",
                "# Drawn at 4.",
                "#+ draw_scale 4"
            ]
        );
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(head_lines(Stream::Art, None, None).0, ["gp-art 1"]);
        let m = Made {
            note: None,
            sheets: Some("sheets.json".into()),
            made_with: vec!["Runway".into(), "gen4_image".into()],
        };
        assert_eq!(
            head_lines(Stream::MadeFrom, None, Some(&m)).0,
            [
                "gp-made-from 1",
                "sheets sheets.json",
                "made-with Runway gen4_image"
            ]
        );
        assert_eq!(
            head_lines(Stream::FrameChecks, Some(&h), Some(&m)).0,
            ["gp-frame-checks 1"]
        );
        let far = Head {
            scale: Some(17),
            ..Head::default()
        };
        assert_eq!(head_lines(Stream::Art, Some(&far), None).1.len(), 1);
    }

    #[test]
    fn a_limit_and_a_scene_are_made_from_their_records() {
        let l = Limit {
            on: false,
            note: Some("--- end objects ---".into()),
        };
        assert_eq!(limit_lines(&l), ["# --- end objects ---", "limit off"]);
        let scenes = vec![Scene {
            name: "credits".into(),
            file: "scenes/credits.txt".into(),
            settings: Some("The Credits".into()),
            note: Some("After the last pond.".into()),
            when: vec![
                SceneWhen {
                    once: false,
                    after: vec![test("bonus", 1), test("shown", 0)],
                    then: vec![test("bonus", 0)],
                    note: Some("Every time.".into()),
                },
                SceneWhen {
                    once: true,
                    after: Vec::new(),
                    then: vec![test("pond", 3)],
                    note: None,
                },
            ],
        }];
        let (lines, bad) = scene_lines(&scenes);
        assert!(bad.is_empty(), "{bad:?}");
        assert_eq!(
            lines,
            [
                "# After the last pond.",
                "#+ scene credits scenes/credits.txt settings The Credits",
                "# Every time.",
                "#+ scene_when credits after bonus == 1 shown == 0 then bonus == 0",
                "#+ scene_when credits once pond == 3",
            ]
        );
        // A name is one scene's.
        let twice = [scenes[0].clone(), scenes[0].clone()];
        assert!(!scene_lines(&twice).1.is_empty());
    }
}
