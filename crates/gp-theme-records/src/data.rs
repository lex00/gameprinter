//! A game's data layer (GitHub issue 296, decision 6 of the format issue
//! 278): everything a port takes from one set of its ROMs by the board's
//! own names, in one file beside the model, `GAME/data/SET.toml`
//! (`format = "gp-data 1"`), named for the set.
//!
//! A theme never reads it. A theme's actors say what they are in the
//! game's terms: a body, its poses, its place. The data layer says which
//! of the board's pictures each pose of each body is. So one check lists
//! exactly what a port takes from a ROM, and the same actors play on
//! another set (or another board) with another data layer and no change
//! to any actor's record.
//!
//! - `[[body]]`: a body of the game by the name actors give it, with its
//!   poses, each the board's pictures that show it.
//! - `[[room]]`: a room by the name room records give it, with the
//!   board's name for its screen.
//!
//! [`pic_lines`] makes art.txt's `pic` lines from a theme's version 2
//! actors and a data layer. [`board_names`] lists what a theme's version 2
//! actors and rooms hold that belongs here instead.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

use crate::actor::Actor;
use crate::room::Room;

/// A game's data layer for one set.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    /// The set it is for, the file's name too.
    pub set: String,
    #[serde(default, rename = "body", skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<Body>,
    #[serde(default, rename = "room", skip_serializing_if = "Vec::is_empty")]
    pub rooms: Vec<RoomData>,
}

/// A body of the game: the board's pictures of each of its poses.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Body {
    /// The name actors give it.
    pub name: String,
    #[serde(default, rename = "pose", skip_serializing_if = "Vec::is_empty")]
    pub poses: Vec<BodyPose>,
}

/// A pose of a body: the board's pictures that show it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyPose {
    /// The name actors give it.
    pub name: String,
    /// The board's pictures, by the names the game's kit gives them.
    pub builds: Vec<String>,
}

/// A room of the game: the board's name for its screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomData {
    /// The name room records give it.
    pub name: String,
    /// The board's name for the screen.
    pub screen: String,
}

/// The data folder of a game's folder.
pub fn dir(game: &Path) -> PathBuf {
    game.join("data")
}

/// A set's data file in a game's folder.
pub fn path(game: &Path, set: &str) -> PathBuf {
    dir(game).join(format!("{set}.toml"))
}

/// A data layer from its text.
pub fn from_text(text: &str) -> Result<Data, String> {
    let d: Data = record_format::read_toml(Kind::Data, text)?;
    let mut bodies = BTreeSet::new();
    for b in &d.bodies {
        if !bodies.insert(&b.name) {
            return Err(format!("body {} is there twice", b.name));
        }
        let mut poses = BTreeSet::new();
        for p in &b.poses {
            if !poses.insert(&p.name) {
                return Err(format!("body {}: pose {} is there twice", b.name, p.name));
            }
        }
    }
    Ok(d)
}

/// A data layer as its file's text.
pub fn to_text(d: &Data) -> Result<String, String> {
    record_format::toml_text(Kind::Data, d)
}

/// Reads a game's data layer for a set.
pub fn read(game: &Path, set: &str) -> Result<Data, String> {
    let p = path(game, set);
    let d = fs::read_to_string(&p)
        .map_err(|e| format!("{}: {e}", p.display()))
        .and_then(|t| from_text(&t).map_err(|e| format!("{}: {e}", p.display())))?;
    if d.set != set {
        return Err(format!(
            "{}: it is for the set {:?}, not {set:?}",
            p.display(),
            d.set
        ));
    }
    Ok(d)
}

/// Writes a game's data layer.
pub fn write(game: &Path, d: &Data) -> Result<PathBuf, String> {
    if !crate::actor::name_ok(&d.set) {
        return Err(format!(
            "{:?} can't name a set: lower-case letters, digits, `-` and `_`",
            d.set
        ));
    }
    let p = path(game, &d.set);
    fs::create_dir_all(dir(game)).map_err(|e| e.to_string())?;
    fs::write(&p, to_text(d)?).map_err(|e| e.to_string())?;
    Ok(p)
}

/// art.txt's `pic` lines for a theme's version 2 actors on one data
/// layer: for each pose of each actor, a line for each of the board's
/// pictures the data layer gives that pose of its body. The second list
/// is what does not join: an actor with no body in the data layer, or a
/// pose the body has not got there.
pub fn pic_lines(actors: &[Actor], data: &Data) -> (Vec<String>, Vec<String>) {
    let (mut lines, mut problems) = (Vec::new(), Vec::new());
    for a in actors {
        let Some(body) = &a.body else {
            continue;
        };
        let Some(b) = data.bodies.iter().find(|b| &b.name == body) else {
            problems.push(format!(
                "actor {}: the set {} has no body {body}",
                a.name, data.set
            ));
            continue;
        };
        for p in &a.poses {
            let Some(bp) = b.poses.iter().find(|x| x.name == p.name) else {
                problems.push(format!(
                    "actor {}: the set {} has no pose {} of the body {body}",
                    a.name, data.set, p.name
                ));
                continue;
            };
            // art.txt has no word for a transform yet: the painters'
            // issue (297) gives it one. Until then it is said, not dropped.
            if p.transform.is_some_and(|t| !t.is_identity()) {
                problems.push(format!(
                    "actor {}: pose {} has a transform, which no painter draws yet (GitHub issue 297)",
                    a.name, p.name
                ));
            }
            for build in &bp.builds {
                lines.push(format!(
                    "pic {build} {} {} {} {} {}",
                    p.art, p.size[0], p.size[1], p.at[0], p.at[1]
                ));
            }
        }
    }
    (lines, problems)
}

/// What a theme's version 2 actors and rooms hold that belongs in the
/// game's data layer: a name of the board's (a sprite code, a tile code)
/// or a pixel test. A version 1 record is held to nothing.
pub fn board_names(actors: &[Actor], rooms: &[Room]) -> Vec<String> {
    actors
        .iter()
        .flat_map(Actor::board_names)
        .chain(rooms.iter().flat_map(Room::board_names))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor;

    const HOPPER: &str = "format = \"gp-actor 2\"\nname = \"hopper\"\nidentity = \"hopper\"\nbody = \"player\"\n\n\
        [place]\nlane = 0\ndistance = \"x\"\nheight = \"y\"\n\n\
        [[pose]]\nname = \"stand\"\nart = \"art/hopper-stand.png\"\nsize = [16, 16]\n\n\
        [[pose]]\nname = \"fall\"\nart = \"art/hopper-fall.png\"\nsize = [16, 20]\nat = [0, -4]\n";

    fn set(name: &str, stand: &[&str], fall: &[&str]) -> Data {
        let pose = |n: &str, b: &[&str]| BodyPose {
            name: n.into(),
            builds: b.iter().map(|s| (*s).to_owned()).collect(),
        };
        Data {
            set: name.into(),
            bodies: vec![Body {
                name: "player".into(),
                poses: vec![pose("stand", stand), pose("fall", fall)],
            }],
            rooms: vec![RoomData {
                name: "start".into(),
                screen: "level-0".into(),
            }],
        }
    }

    #[test]
    fn a_data_layer_reads_and_writes_whole() {
        let d = set("first", &["frame-1-0.png"], &["frame-0-0.png"]);
        let text = to_text(&d).unwrap();
        assert!(text.starts_with("format = \"gp-data 1\"\n"), "{text}");
        assert_eq!(from_text(&text).unwrap(), d);
        let dir = tempfile::tempdir().unwrap();
        write(dir.path(), &d).unwrap();
        assert_eq!(read(dir.path(), "first").unwrap(), d);
        assert!(read(dir.path(), "second").is_err());
        let e =
            from_text("set = \"s\"\n[[body]]\nname = \"a\"\n[[body]]\nname = \"a\"\n").unwrap_err();
        assert!(e.contains("twice"), "{e}");
    }

    #[test]
    fn an_actor_s_record_reads_and_writes_whole_with_its_place() {
        let a = actor::from_text(HOPPER).unwrap();
        assert_eq!(a.version(), 2);
        assert_eq!(a.body.as_deref(), Some("player"));
        assert_eq!(a.poses.len(), 2);
        assert!(a.place.is_some());
        assert_eq!(actor::to_text(&a).unwrap(), HOPPER);
        // A record from before the format still reads and writes as
        // version 1.
        let old = actor::from_text("name = \"mug\"\nsprites = [\"mug@0\"]\n").unwrap();
        assert_eq!(old.version(), 1);
        assert!(
            actor::to_text(&old)
                .unwrap()
                .starts_with("format = \"gp-actor 1\"\n")
        );
    }

    #[test]
    fn the_same_actor_plays_on_two_data_layers() {
        let actors = [actor::from_text(HOPPER).unwrap()];
        let before = actor::to_text(&actors[0]).unwrap();
        let first = set("first", &["frame-1-0.png"], &["frame-0-0.png"]);
        let second = set(
            "second",
            &["sprite-hero-04", "sprite-hero-05"],
            &["sprite-hero-11"],
        );
        let (a, pa) = pic_lines(&actors, &first);
        let (b, pb) = pic_lines(&actors, &second);
        assert!(pa.is_empty() && pb.is_empty(), "{pa:?} {pb:?}");
        assert_eq!(
            a,
            [
                "pic frame-1-0.png art/hopper-stand.png 16 16 0 0",
                "pic frame-0-0.png art/hopper-fall.png 16 20 0 -4",
            ]
        );
        assert_eq!(
            b,
            [
                "pic sprite-hero-04 art/hopper-stand.png 16 16 0 0",
                "pic sprite-hero-05 art/hopper-stand.png 16 16 0 0",
                "pic sprite-hero-11 art/hopper-fall.png 16 20 0 -4",
            ]
        );
        assert_eq!(actor::to_text(&actors[0]).unwrap(), before);
    }

    #[test]
    fn a_body_or_pose_the_set_has_not_got_is_named() {
        let mut actors = [actor::from_text(HOPPER).unwrap()];
        let mut d = set("first", &["a"], &["b"]);
        d.bodies[0].poses.pop();
        let (lines, problems) = pic_lines(&actors, &d);
        assert_eq!(lines.len(), 1);
        assert!(problems[0].contains("no pose fall"), "{problems:?}");
        actors[0].poses[0].transform = Some(crate::place::Transform([512, 0, 0, 512, 0, 0]));
        let (_, problems) = pic_lines(&actors, &d);
        assert!(
            problems.iter().any(|p| p.contains("has a transform")),
            "{problems:?}"
        );
        actors[0].poses[0].transform = Some(crate::place::Transform::IDENTITY);
        let (_, problems) = pic_lines(&actors, &d);
        assert!(
            !problems.iter().any(|p| p.contains("has a transform")),
            "{problems:?}"
        );
        actors[0].body = Some("slug".into());
        let (lines, problems) = pic_lines(&actors, &d);
        assert!(lines.is_empty());
        assert!(problems[0].contains("no body slug"), "{problems:?}");
    }

    #[test]
    fn a_version_2_record_that_names_the_board_is_refused() {
        let clean = actor::from_text(HOPPER).unwrap();
        assert!(board_names(std::slice::from_ref(&clean), &[]).is_empty());

        let mut a = clean.clone();
        a.sprites = vec!["sprite-hero-04@0".into()];
        a.shares = vec!["arm@1".into()];
        a.figures = vec![actor::Figure {
            name: "hopper-sip".into(),
            anchors: vec!["sprite-hero-1f@0".into()],
            inputs: vec![actor::Input {
                name: "full".into(),
                kind: "claim".into(),
                build: "sprite-mug-02".into(),
                ..actor::Input::default()
            }],
            ..actor::Figure::default()
        }];
        a.art = vec![crate::build::Chunk::default()];
        let p = board_names(&[a.clone()], &[]);
        for want in [
            "`sprites` names the board's sprite sprite-hero-04@0",
            "`shares` names the board's sprite arm@1",
            "anchored on the board's sprite sprite-hero-1f@0",
            "looks for the board's sprite sprite-mug-02",
            "`[[art]]` block(s) of copied lines",
        ] {
            assert!(p.iter().any(|l| l.contains(want)), "{want}: {p:?}");
        }

        // The same fields on a version 1 record are what version 1 is.
        a.body = None;
        a.place = None;
        a.poses.clear();
        a.v2 = false;
        assert!(board_names(&[a], &[]).is_empty());

        let room = crate::room::from_text(
            "format = \"gp-room 2\"\nname = \"start\"\n\n[[piece]]\nname = \"door-end\"\n\
             art = \"pieces/door-end.png\"\nsize = [16, 48]\nat = [200, 96]\nlane = 0\n\
             distance = 50\nover_actors = true\n",
        )
        .unwrap();
        assert_eq!(room.version(), 2);
        assert!(board_names(&[], std::slice::from_ref(&room)).is_empty());
        assert_eq!(
            crate::room::from_text(&crate::room::to_text(&room).unwrap()).unwrap(),
            room
        );
        let mut bad = room;
        bad.art = vec![crate::build::Chunk::default()];
        let p = board_names(&[], &[bad]);
        assert!(
            p[0].contains("room start") && p[0].contains("pixel tests"),
            "{p:?}"
        );
    }
}
