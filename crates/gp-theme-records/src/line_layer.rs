//! A per-line layer (GitHub issue 296, decision 5 of the format issue
//! 278): one picture drawn line by line, each screen line taking its own
//! row of the picture at its own scale and shift. A floor in perspective
//! and a road that bends are both this. Its record is
//! `THEME-src/line-layers/NAME.toml` (`format = "gp-line-layer 1"`; a
//! plane's is version 2).
//!
//! The record holds a few `[[key]]` lines; the lines between two keys are
//! theirs in proportion ([`LineLayer::lines`]). It stands on a lane like a
//! room's piece, so [`crate::place::order`] sorts it with the actors.
//! Both painters draw one (GitHub issue 297).
//!
//! A layer with a `[plane]` in place of its keys is a level plane under or
//! over the camera of a perspective view, whose lines the view makes
//! (GitHub issue 329; [`gp_present::place::Plane`]). One with a `turn` is
//! seen from the camera turned on the spot, and is version 3 (GitHub issue
//! 341).

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use gp_theme::record_format::{self, Kind};

/// One part in this many of a line's scale.
pub const SCALE_ONE: i64 = 1024;

/// A per-line layer's record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineLayer {
    /// Its name, the file's too.
    pub name: String,
    /// The theme's picture file.
    pub art: String,
    /// The room it is in, by the room record's name. Left out: every
    /// room.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub room: Option<String>,
    /// The lane it stands on. Left out: behind every lane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<i64>,
    /// How far along the lane it stands.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub distance: i64,
    /// Its key lines, from the top one down: two or more.
    #[serde(default, rename = "key", skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Line>,
    /// In place of the keys: the plane its lines are of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Plane>,
    /// Written as note lines above its lines (GitHub issue 305).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: crate::shown::Note,
}

/// A level plane covered with the layer's picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plane {
    /// The picture's size, in its own pixels.
    pub size: [i64; 2],
    /// How high it is over the ground: left out, it is the ground. Over
    /// the camera's height it is a ceiling.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub height: i64,
    /// How many steps of distance the picture's height covers before it
    /// repeats, and how many steps across its width does.
    pub along: i64,
    pub across: i64,
    /// How far the camera has turned to the right on the spot. Left out,
    /// it looks along the lanes. For a `perspective` view: a `camera` one
    /// turns what it sees itself (GitHub issue 326).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Turn>,
}

/// How far a plane is turned, or which way an actor faces.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    /// A whole number, or the name of a field, read of the first body on
    /// the stage that has it.
    pub by: crate::place::Source,
    /// How much of it is a whole turn: 360 for degrees.
    pub circle: i64,
}

impl Turn {
    /// Its words on a `#+ plane` line. None for one that can't be read.
    pub fn words(&self) -> Option<String> {
        use crate::place::Source;
        let by = match &self.by {
            Source::Fixed(n) => n.to_string(),
            Source::Field(f) => format!("field:{f}"),
            Source::Counter { .. } | Source::Band { .. } => return None,
        };
        (1..=gp_present::place::MOST)
            .contains(&self.circle)
            .then(|| format!("turn {by} {}", self.circle))
    }
}

impl Plane {
    /// As a view reads it.
    pub fn of_view(&self) -> gp_present::place::Plane {
        gp_present::place::Plane {
            height: self.height,
            along: self.along,
            across: self.across,
            size: self.size,
        }
    }
}

/// One screen line of a layer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    /// The screen line, in game pixels from the top.
    pub row: i64,
    /// The picture's row drawn on it, in sixteenths of a picture pixel.
    pub src: i64,
    /// How wide a picture pixel is drawn, in 1024ths of a game pixel.
    pub scale: i64,
    /// Where the picture's middle is from the screen's, in sixteenths of
    /// a game pixel.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub shift: i64,
}

#[allow(clippy::trivially_copy_pass_by_ref)]
fn is_zero(n: &i64) -> bool {
    *n == 0
}

/// The line layers folder of a theme's source folder.
pub fn dir(src: &Path) -> PathBuf {
    src.join("line-layers")
}

/// A layer's record file.
pub fn path(src: &Path, name: &str) -> PathBuf {
    dir(src).join(format!("{name}.toml"))
}

/// A layer's record from its text.
pub fn from_text(text: &str) -> Result<LineLayer, String> {
    let l: LineLayer = record_format::read_toml(Kind::LineLayer, text)?;
    if let Some(p) = &l.plane {
        if !l.keys.is_empty() {
            return Err(
                "it has a `[plane]` and `[[key]]` lines; a view makes a plane's lines".into(),
            );
        }
        if l.lane.is_some() || l.distance != 0 {
            return Err("a plane is behind every lane: it takes no `lane` or `distance`".into());
        }
        if !p.of_view().sound() {
            return Err(format!(
                "its plane's `size` is not 1 to {} a side, or its `along`, `across` or `height` can't be drawn",
                gp_present::place::PLANE_SIDE
            ));
        }
        if p.turn.as_ref().is_some_and(|t| t.words().is_none()) {
            return Err(
                "its plane's `turn` is `by` a number or a field's name, with a `circle` of 1 or more"
                    .into(),
            );
        }
        return Ok(l);
    }
    if l.keys.len() < 2 {
        return Err(format!(
            "it has {} `[[key]]` line(s); a layer needs its top and its bottom",
            l.keys.len()
        ));
    }
    for w in l.keys.windows(2) {
        if w[1].row <= w[0].row {
            return Err(format!(
                "its key at row {} is not below the one at row {}",
                w[1].row, w[0].row
            ));
        }
    }
    if let Some(k) = l.keys.iter().find(|k| k.scale <= 0) {
        return Err(format!("its key at row {} has no width", k.row));
    }
    Ok(l)
}

/// A layer's record as its file's text.
pub fn to_text(l: &LineLayer) -> Result<String, String> {
    record_format::toml_text_of(Kind::LineLayer, l.version(), l)
}

/// Reads a theme's layer.
pub fn read(src: &Path, name: &str) -> Result<LineLayer, String> {
    let p = path(src, name);
    fs::read_to_string(&p)
        .map_err(|e| format!("{}: {e}", p.display()))
        .and_then(|t| from_text(&t).map_err(|e| format!("{}: {e}", p.display())))
}

/// Every layer of the theme whose source folder is `src`, by name, and a
/// line for each file that can't be read as one.
pub fn read_all(src: &Path) -> (Vec<LineLayer>, Vec<String>) {
    let mut files: Vec<PathBuf> = fs::read_dir(dir(src))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .collect();
    files.sort();
    let (mut out, mut bad) = (Vec::new(), Vec::new());
    for f in files {
        match fs::read_to_string(&f)
            .map_err(|e| e.to_string())
            .and_then(|t| from_text(&t))
        {
            Ok(l) => out.push(l),
            Err(e) => bad.push(format!("{}: {e}", f.display())),
        }
    }
    (out, bad)
}

/// Writes a theme's layer.
pub fn write(src: &Path, l: &LineLayer) -> Result<PathBuf, String> {
    if !crate::actor::name_ok(&l.name) {
        return Err(format!(
            "{:?} can't name a layer: lower-case letters, digits, `-` and `_`",
            l.name
        ));
    }
    let p = path(src, &l.name);
    fs::create_dir_all(dir(src)).map_err(|e| e.to_string())?;
    fs::write(&p, to_text(l)?).map_err(|e| e.to_string())?;
    Ok(p)
}

impl LineLayer {
    /// The version its record is written at: 1 until it is a plane, and 2
    /// until the plane turns.
    pub fn version(&self) -> u32 {
        match &self.plane {
            None => 1,
            Some(p) if p.turn.is_none() => 2,
            Some(_) => 3,
        }
    }

    /// Every screen line of the layer, from its first key's row to its
    /// last's: a line between two keys has their numbers in proportion,
    /// rounded down.
    pub fn lines(&self) -> Vec<Line> {
        let keys: Vec<[i64; 4]> = self
            .keys
            .iter()
            .map(|k| [k.row, k.src, k.scale, k.shift])
            .collect();
        gp_present::place::lines(&keys)
            .into_iter()
            .map(|[row, src, scale, shift]| Line {
                row,
                src,
                scale,
                shift,
            })
            .collect()
    }

    /// The layer as [`crate::place::order`] sorts it, with the pieces.
    pub fn thing(&self) -> crate::place::Thing {
        crate::place::Thing {
            name: self.name.clone(),
            piece: true,
            lane: self.lane,
            distance: self.distance,
            over_actors: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLOOR: &str = "format = \"gp-line-layer 1\"\nname = \"floor\"\nart = \"pieces/floor.png\"\nlane = 0\n\n\
        [[key]]\nrow = 120\nsrc = 0\nscale = 256\n\n\
        [[key]]\nrow = 124\nsrc = 64\nscale = 1024\nshift = -32\n";

    #[test]
    fn a_line_layer_reads_and_writes_whole() {
        let l = from_text(FLOOR).unwrap();
        assert_eq!(to_text(&l).unwrap(), FLOOR);
        let d = tempfile::tempdir().unwrap();
        write(d.path(), &l).unwrap();
        assert_eq!(read(d.path(), "floor").unwrap(), l);
        assert_eq!(l.thing().lane, Some(0));
    }

    #[test]
    fn the_lines_between_two_keys_are_theirs_in_proportion() {
        let l = from_text(FLOOR).unwrap();
        let lines = l.lines();
        assert_eq!(
            lines.iter().map(|x| x.row).collect::<Vec<_>>(),
            [120, 121, 122, 123, 124]
        );
        assert_eq!(
            lines.iter().map(|x| x.src).collect::<Vec<_>>(),
            [0, 16, 32, 48, 64]
        );
        assert_eq!(
            lines.iter().map(|x| x.scale).collect::<Vec<_>>(),
            [256, 448, 640, 832, 1024]
        );
        assert_eq!(
            lines.iter().map(|x| x.shift).collect::<Vec<_>>(),
            [0, -8, -16, -24, -32]
        );
    }

    /// GitHub issue 329.
    #[test]
    fn a_plane_reads_and_writes_whole_and_takes_no_keys() {
        let text = "format = \"gp-line-layer 2\"\nname = \"sky\"\nart = \"pieces/sky.png\"\n\n\
            [plane]\nsize = [256, 128]\nheight = 110\nalong = 64\nacross = 128\n";
        let l = from_text(text).unwrap();
        assert_eq!(to_text(&l).unwrap(), text);
        for (from, to, want) in [
            ("[plane]", "lane = 0\n[plane]", "behind every lane"),
            ("along = 64", "along = 0", "can't be drawn"),
            ("[256, 128]", "[256, 0]", "can't be drawn"),
            (
                "[plane]",
                "[[key]]\nrow = 1\nsrc = 0\nscale = 1024\n[plane]",
                "a view makes",
            ),
        ] {
            let e = from_text(&text.replace(from, to)).unwrap_err();
            assert!(e.contains(want), "{want}: {e}");
        }
    }

    /// GitHub issue 341.
    #[test]
    fn a_plane_that_turns_reads_and_writes_whole() {
        let text = "format = \"gp-line-layer 3\"\nname = \"sea\"\nart = \"pieces/sea.png\"\n\n\
            [plane]\nsize = [256, 128]\nalong = 64\nacross = 128\n\n\
            [plane.turn]\nby = \"heading\"\ncircle = 360\n";
        let l = from_text(text).unwrap();
        assert_eq!(to_text(&l).unwrap(), text);
        let words = |l: &LineLayer| l.plane.as_ref()?.turn.as_ref()?.words();
        assert_eq!(words(&l).unwrap(), "turn field:heading 360");
        let fixed = from_text(&text.replace("\"heading\"", "45")).unwrap();
        assert_eq!(words(&fixed).unwrap(), "turn 45 360");
        for (from, to) in [
            ("circle = 360", "circle = 0"),
            ("\"heading\"", "{ counter = \"heading\" }"),
        ] {
            let e = from_text(&text.replace(from, to)).unwrap_err();
            assert!(e.contains("`turn` is `by`"), "{e}");
        }
    }

    #[test]
    fn a_layer_with_one_key_or_keys_out_of_order_is_refused() {
        let one = "name = \"f\"\nart = \"a.png\"\n[[key]]\nrow = 1\nsrc = 0\nscale = 1024\n";
        assert!(from_text(one).unwrap_err().contains("top and its bottom"));
        let up = format!("{one}[[key]]\nrow = 0\nsrc = 0\nscale = 1024\n");
        assert!(from_text(&up).unwrap_err().contains("not below"));
        let thin = format!("{one}[[key]]\nrow = 2\nsrc = 0\nscale = 0\n");
        assert!(from_text(&thin).unwrap_err().contains("no width"));
    }
}
