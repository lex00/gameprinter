//! What a version 2 actor's pose draws besides its own picture (GitHub
//! issue 305), each in the game's terms, and the lines of art.txt made
//! from it.
//!
//! - `[[pose.timed]]`: a picture on the body's clock (`timed`).
//! - `[[pose.also]]`: a picture drawn over the pose (`also`).
//! - `[[pose.with]]`: a picture drawn in the pose's place while another
//!   body shows one of its poses at an offset (`#+ with`).
//! - `[[pose.when]]`: a picture drawn while tests of the model's counters
//!   hold (`#+ when`).
//! - `[[pose.recolor]]`: pens of the original drawn in other colours, or
//!   not at all (`#+ recolor`).
//!
//! No entry names a picture of the board's. Another body's pose is named
//! by the body and the pose, and the game's data layer gives its pictures
//! ([`Resolve`]). Each entry takes a `note`, written as note lines above
//! its line ([`note_lines`]).

use serde::{Deserialize, Serialize};

/// A note as the record keeps it: its lines. A line is written as `#
/// LINE`; a blank line and a line that starts with `#` are written as they
/// are ([`note_lines`]).
pub type Note = Option<String>;

/// The lines a note is written as.
pub fn note_lines(note: &Note) -> Vec<String> {
    let Some(n) = note else {
        return Vec::new();
    };
    n.split('\n')
        .map(|l| {
            let t = l.trim_start();
            if t.is_empty() || t.starts_with('#') {
                l.to_owned()
            } else {
                format!("# {l}")
            }
        })
        .collect()
}

/// A note made from note lines of art.txt: the inverse of [`note_lines`].
/// None for no lines.
pub fn note_of(lines: &[&str]) -> Note {
    if lines.is_empty() {
        return None;
    }
    let kept: Vec<String> = lines
        .iter()
        .map(|l| match l.strip_prefix("# ") {
            Some(rest) if !rest.trim_start().is_empty() && !rest.trim_start().starts_with('#') => {
                rest.to_owned()
            }
            _ => (*l).to_owned(),
        })
        .collect();
    Some(kept.join("\n"))
}

/// A pose of a body: the actor's own body when `body` is left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseRef {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    pub pose: String,
}

/// A body showing one of its poses, as a `#+ with` line tests it: drawn
/// at least `count` times, the first at `dx`, `dy` from the pose's own
/// body (`NAME*COUNT+DX+DY`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shows {
    /// The body. Left out: the actor's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    pub pose: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dx: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dy: Option<i64>,
    /// The offsets of 0 written `-0`, as the line was read (`dx`, `dy`):
    /// the build keeps the sign (GitHub issue 306). Left out: `+0`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub minus_zero: Vec<String>,
}

/// An offset's word on a `#+ with` line: `-0` for a 0 written so.
fn offset_word(n: i64, minus: bool) -> String {
    if n == 0 && minus {
        "-0".to_owned()
    } else {
        format!("{n:+}")
    }
}

/// What a draw is: a picture in the pose's place, one over it, or one on
/// the body's clock.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Pic,
    Also,
    Timed,
}

impl Kind {
    fn is_pic(&self) -> bool {
        *self == Kind::Pic
    }
}

/// One picture a pose draws besides its own: its file, size and offset,
/// and for `also` and `timed` the frames it shows on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draw {
    /// Left out: a picture in the pose's place. In `[[pose.also]]` and
    /// `[[pose.timed]]` it is that kind and is left out.
    #[serde(default, skip_serializing_if = "Kind::is_pic")]
    pub kind: Kind,
    /// The theme's picture file.
    pub art: String,
    pub size: [i64; 2],
    /// Its top left from the body's, in game pixels.
    #[serde(default, skip_serializing_if = "is_origin")]
    pub at: [i64; 2],
    /// `timed`: the first frame and the frame it stops on. `also`: the
    /// same, each left out for the start and the end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<u64>,
    /// A repeat of this many frames on the look's clock.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub every: Option<u64>,
    /// `timed`: only when the picture before was this pose's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<PoseRef>,
    /// `timed`: only once the body has shown the pose this long.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait: Option<u64>,
    /// `timed`: the pose holds something, and the pictures held by it are
    /// not drawn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide: bool,
    /// Written above its line, in `[[pose.also]]` and `[[pose.timed]]`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

fn is_origin(v: &[i64; 2]) -> bool {
    *v == [0, 0]
}

/// `[[pose.with]]`: `draw` in the pose's place while one of `shows`
/// holds, each a list of bodies' poses that all show.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct With {
    pub shows: Vec<Vec<Shows>>,
    pub draw: Draw,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// A test of a model counter: its name, a comparison (`<`, `<=`, `==`,
/// `!=`, `>=`, `>`) and a value.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Test {
    pub counter: String,
    pub cmp: String,
    pub value: i64,
}

/// `[[pose.when]]`: `draw` while every test holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct When {
    pub test: Vec<Test>,
    pub draw: Draw,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// A pen drawn in a colour of the theme's.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pen {
    pub pen: u8,
    /// `#rrggbb`.
    pub colour: String,
}

/// `[[pose.recolor]]`: pens of the original's picture under the theme's,
/// in a box of it or all of it. `clear` pens are drawn as nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recolor {
    /// `[x0, y0, x1, y1]` of the original's picture.
    #[serde(default, rename = "box", skip_serializing_if = "Option::is_none")]
    pub area: Option<[u8; 4]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clear: Vec<u8>,
    #[serde(default, rename = "pen", skip_serializing_if = "Vec::is_empty")]
    pub pens: Vec<Pen>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// A pose limited to some rooms (GitHub issue 306): its picture is drawn
/// only on their screens, and with `x` only where the body's box starts
/// in that range of the screen's columns (`#+ on`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct On {
    /// The rooms, by name. The data layer gives each one's screens; a room
    /// it does not list is the screen of its own name.
    pub rooms: Vec<String>,
    /// `[A, B]`: the columns, in game pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<[i64; 2]>,
}

/// One step of a cycle drawn under a body: a picture of the stage and the
/// game frames it is held.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// The stage's picture, by name (a `stage_piece`).
    pub name: String,
    pub hold: u64,
}

/// `[[under]]` of an actor (GitHub issue 306): a cycle of the stage's
/// pictures drawn under its body, whatever its pose (`#+ under`). With
/// `rooms`, only on their screens (`#+ on ... under`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Under {
    /// The rooms, by name, as [`On`] names them. Left out: every screen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<String>,
    /// Its middle from the middle of the body's box, and its top from the
    /// box's bottom row, in screen pixels.
    #[serde(default, skip_serializing_if = "is_origin")]
    pub at: [i64; 2],
    #[serde(rename = "frame")]
    pub frames: Vec<Step>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// A made-from fact a fit wrote about a pose's picture in words of its
/// own (GitHub issue 307): `[[pose.kept]]` writes `kept NAME (WHY)` and
/// `[[pose.not_placed]]` writes `not placed NAME (WHY)`, one for each of
/// the board's pictures of the pose.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Said {
    /// The words in the brackets.
    pub why: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// `[[pose.placed_with]]` (GitHub issue 307): the pose's picture was
/// placed with other poses' pictures, `placed NAME with NAMES`. Each pose
/// is named by its body and pose, as a `with` names it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedWith {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub with: Vec<PoseRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Note,
}

/// Gives a body's pose its pictures of the board's, by the game's data
/// layer: the body (None, the actor's own) and the pose.
pub type Resolve<'a> = &'a dyn Fn(Option<&str>, &str) -> Result<Vec<String>, String>;

fn rest(art: &str, size: [i64; 2], at: [i64; 2]) -> String {
    format!("{art} {} {} {} {}", size[0], size[1], at[0], at[1])
}

/// A draw's line for the board's picture `build`: `pic`, `also` or
/// `timed`.
pub fn draw_line(d: &Draw, kind: Kind, build: &str, resolve: Resolve) -> Result<String, String> {
    let r = rest(&d.art, d.size, d.at);
    Ok(match kind {
        Kind::Pic => format!("pic {build} {r}"),
        Kind::Also => {
            let mut l = format!("also {build} {r}");
            for (k, v) in [("from", d.from), ("to", d.to), ("every", d.every)] {
                if let Some(v) = v {
                    l.push_str(&format!(" {k}={v}"));
                }
            }
            l
        }
        Kind::Timed => {
            let (Some(from), Some(to)) = (d.from, d.to) else {
                return Err(format!(
                    "a timed picture ({}) has no `from` and `to`",
                    d.art
                ));
            };
            let mut l = format!("timed {build} {from} {to} {r}");
            if let Some(e) = d.every {
                l.push_str(&format!(" every={e}"));
            }
            if let Some(a) = &d.after {
                let b = one(resolve, a.body.as_deref(), &a.pose)?;
                l.push_str(&format!(" after={b}"));
            }
            if let Some(w) = d.wait {
                l.push_str(&format!(" wait={w}"));
            }
            if d.hide {
                l.push_str(" hide");
            }
            l
        }
    })
}

/// The one picture of the board's a pose has.
fn one(resolve: Resolve, body: Option<&str>, pose: &str) -> Result<String, String> {
    let b = resolve(body, pose)?;
    match b.as_slice() {
        [one] => Ok(one.clone()),
        _ => Err(format!(
            "`after` names the pose {pose}, which has {} pictures of the board's; it names one",
            b.len()
        )),
    }
}

/// The words of a `#+ with` line before its rule: each group of bodies'
/// poses, a word of `&`-joined pictures, one word for each of the
/// pictures a pose has.
pub fn shows_words(groups: &[Vec<Shows>], resolve: Resolve) -> Result<String, String> {
    let mut words: Vec<String> = Vec::new();
    for g in groups {
        // Each pose of the group by its pictures; a group of poses with
        // several pictures each is every one of their combinations.
        let mut combos: Vec<Vec<String>> = vec![Vec::new()];
        for s in g {
            let builds = resolve(s.body.as_deref(), &s.pose)?;
            if builds.is_empty() {
                return Err(format!("the pose {} has no picture of the board's", s.pose));
            }
            let mut tail = String::new();
            if let Some(n) = s.count {
                tail.push_str(&format!("*{n}"));
                let minus = |k: &str| s.minus_zero.iter().any(|m| m == k);
                if let Some(dx) = s.dx {
                    tail.push_str(&offset_word(dx, minus("dx")));
                    if let Some(dy) = s.dy {
                        tail.push_str(&offset_word(dy, minus("dy")));
                    }
                }
            }
            let mut next = Vec::new();
            for c in &combos {
                for b in &builds {
                    let mut c = c.clone();
                    c.push(format!("{b}{tail}"));
                    next.push(c);
                }
            }
            combos = next;
        }
        words.extend(combos.into_iter().map(|c| c.join("&")));
    }
    if words.is_empty() {
        return Err("a `with` shows no pose".to_owned());
    }
    Ok(words.join(" "))
}

/// A `#+ recolor` line for the board's picture `build`.
pub fn recolor_line(r: &Recolor, build: &str) -> Result<String, String> {
    let mut l = format!("#+ recolor {build}");
    if let Some([x0, y0, x1, y1]) = r.area {
        l.push_str(&format!(" box={x0},{y0},{x1},{y1}"));
    }
    for p in &r.clear {
        l.push_str(&format!(" {p}=-"));
    }
    for p in &r.pens {
        l.push_str(&format!(" {}={}", p.pen, p.colour));
    }
    if r.clear.is_empty() && r.pens.is_empty() {
        return Err("a recolor names no pen".to_owned());
    }
    Ok(l)
}

/// A `#+ when` line's tests.
pub fn test_words(tests: &[Test]) -> Result<String, String> {
    if tests.is_empty() {
        return Err("a `when` has no test".to_owned());
    }
    Ok(tests
        .iter()
        .map(|t| format!("{} {} {}", t.counter, t.cmp, t.value))
        .collect::<Vec<_>>()
        .join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_writes_and_reads_back_line_for_line() {
        for lines in [
            vec!["# a note"],
            vec!["", "# Fitted by fit."],
            vec![""],
            vec!["#", "# #hash", "#  two spaces", "  # indented", "# "],
        ] {
            let n = note_of(&lines);
            assert_eq!(note_lines(&n), lines, "{n:?}");
        }
        assert_eq!(note_of(&["# a note"]).as_deref(), Some("a note"));
        assert_eq!(note_lines(&Some("plain words".into())), ["# plain words"]);
        assert!(note_lines(&None).is_empty());
    }

    #[test]
    fn a_with_s_poses_are_words_of_the_board_s_pictures() {
        let resolve = |body: Option<&str>, pose: &str| -> Result<Vec<String>, String> {
            match (body, pose) {
                (Some("server"), "reach") => Ok(vec!["arm-03".into()]),
                (Some("server"), "pour") => Ok(vec!["arm-06".into(), "arm-07".into()]),
                (None, "rest") => Ok(vec!["tap-09".into()]),
                _ => Err(format!("no pose {pose}")),
            }
        };
        let shows = |body: &str, pose: &str, count, dx, dy| Shows {
            body: Some(body.into()),
            pose: pose.into(),
            count,
            dx,
            dy,
            ..Shows::default()
        };
        let groups = vec![
            vec![shows("server", "reach", Some(1), Some(0), None)],
            vec![
                shows("server", "pour", Some(1), Some(-12), Some(4)),
                Shows {
                    pose: "rest".into(),
                    ..Shows::default()
                },
            ],
        ];
        assert_eq!(
            shows_words(&groups, &resolve).unwrap(),
            "arm-03*1+0 arm-06*1-12+4&tap-09 arm-07*1-12+4&tap-09"
        );
        // GitHub issue 306: an offset of 0 read as `-0` is written so.
        let mut minus = groups[0].clone();
        minus[0].minus_zero = vec!["dx".into()];
        assert_eq!(shows_words(&[minus], &resolve).unwrap(), "arm-03*1-0");
        let d = Draw {
            kind: Kind::Timed,
            art: "art/burst.png".into(),
            size: [68, 68],
            at: [-18, -36],
            from: Some(0),
            to: Some(2),
            after: Some(PoseRef {
                body: Some("server".into()),
                pose: "reach".into(),
            }),
            ..Draw::default()
        };
        assert_eq!(
            draw_line(&d, Kind::Timed, "mug-11", &resolve).unwrap(),
            "timed mug-11 0 2 art/burst.png 68 68 -18 -36 after=arm-03"
        );
        let mut bad = d.clone();
        bad.after.as_mut().unwrap().pose = "pour".into();
        assert!(draw_line(&bad, Kind::Timed, "mug-11", &resolve).is_err());
    }
}
