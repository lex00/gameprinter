//! ROM sets from MAME's own list: a `mame -listxml` output the person has
//! (the whole list, or `mame -listxml SET` for one set and its parent),
//! read for each set's name, its source file, its CPUs and its chips
//! (file name, region, offset, size and SHA-1). Never ROM bytes: the list
//! holds none, and gp carries no copy of it.
//!
//! A set is known to the tools from its MAME entry, so a new game's chip
//! list ([`crate::romset::SetInfo`]) is MAME's, not written by hand, and
//! [`MameSet::board`] says which board of [`crate::board::boards`] runs it,
//! or why none does. The rule for a board is what the list can say of it:
//! the source file, the CPUs by tag, kind and clock, and the ROM regions.
//! The proof that a set really runs is still the oracle's (`gp oracle
//! board`).

use crate::board::{BoardSpec, boards};
use crate::romset::{Chip, Region, SetInfo};

/// The environment variable naming a `mame -listxml` output file.
pub const ENV: &str = "GP_MAME_LIST";

/// One `<rom>` of a set's entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MameRom {
    pub name: String,
    pub size: usize,
    /// Lower-case hex; empty for a chip MAME has no dump of.
    pub sha1: String,
    pub region: String,
    pub offset: usize,
}

/// One `<chip type="cpu">` of a set's entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MameCpu {
    pub tag: String,
    pub name: String,
    pub clock: u32,
}

/// One `<machine>` of the list.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MameSet {
    pub name: String,
    pub description: String,
    pub sourcefile: String,
    pub cloneof: Option<String>,
    pub is_device: bool,
    pub cpus: Vec<MameCpu>,
    pub roms: Vec<MameRom>,
}

impl MameSet {
    /// The board of gp's that runs this set, or why none does, in a few
    /// words. A board runs it when the set comes from the board's source
    /// file, its CPUs are the board's (tag, kind and clock, none more), and
    /// each of its chips fits one of the board's ROM regions. The board's
    /// own PROM ([`crate::romset::SSIO_PROM`]) is left out, as the set's
    /// identity leaves it out.
    pub fn board(&self) -> Result<&'static BoardSpec, String> {
        let mut why = Vec::new();
        for b in boards() {
            match self.fits(b) {
                Ok(()) => return Ok(b),
                Err(e) => why.push(e),
            }
        }
        Err(why.join("; "))
    }

    fn fits(&self, b: &BoardSpec) -> Result<(), String> {
        if !self.sourcefile.ends_with(b.mame_source) {
            return Err(format!(
                "its driver is {}, not {}",
                self.sourcefile, b.mame_source
            ));
        }
        for c in &self.cpus {
            let Some(want) = b.cpus.iter().find(|w| w.tag == c.tag) else {
                return Err(format!(
                    "it has a CPU {} ({}) the board hasn't",
                    c.tag, c.name
                ));
            };
            if !c.name.contains(want.kind) {
                return Err(format!(
                    "its {} is a {}, not a {}",
                    c.tag, c.name, want.kind
                ));
            }
            if c.clock != want.clock {
                return Err(format!(
                    "its {} runs at {} Hz, not {} Hz",
                    c.tag, c.clock, want.clock
                ));
            }
        }
        for w in b.cpus {
            if !self.cpus.iter().any(|c| c.tag == w.tag) {
                return Err(format!("it has no CPU {}", w.tag));
            }
        }
        let mut regions: Vec<(&str, usize)> = Vec::new();
        for r in self.chips() {
            if r.sha1.is_empty() {
                return Err(format!("MAME has no dump of its chip {}", r.name));
            }
            let end = r.offset + r.size;
            match regions.iter_mut().find(|(n, _)| *n == r.region) {
                Some((_, e)) => *e = (*e).max(end),
                None => regions.push((&r.region, end)),
            }
        }
        if !b.fits_regions(regions.iter().copied()) {
            let names: Vec<&str> = regions.iter().map(|(n, _)| *n).collect();
            return Err(format!(
                "its ROM regions ({}) aren't the board's",
                names.join(", ")
            ));
        }
        Ok(())
    }

    /// The set's chips, without the board's own PROM.
    pub fn chips(&self) -> impl Iterator<Item = &MameRom> {
        self.roms
            .iter()
            .filter(|r| r.sha1 != crate::romset::SSIO_PROM.sha1)
    }

    /// The set as the tools know a set: its chips by region, offset, size
    /// and SHA-1, titled by its description. None when no board of gp's
    /// runs it.
    pub fn set_info(&self) -> Option<SetInfo> {
        self.board().ok()?;
        let mut chips = Vec::new();
        for r in self.chips() {
            chips.push(Chip {
                name: leak(r.name.clone()),
                region: Region::from_name(&r.region)?,
                offset: r.offset,
                size: r.size,
                sha1: leak(r.sha1.clone()),
            });
        }
        Some(SetInfo {
            name: leak(self.name.clone()),
            title: leak(self.description.clone()),
            chips: Box::leak(chips.into_boxed_slice()),
        })
    }
}

fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// The sets of a `-listxml` output, devices left out. A list with no
/// `<machine>` is an error.
pub fn parse(text: &str) -> Result<Vec<MameSet>, String> {
    let mut out = Vec::new();
    let mut cur: Option<MameSet> = None;
    let mut in_description = false;
    let mut rest = text;
    while let Some(lt) = rest.find('<') {
        let before = &rest[..lt];
        if in_description && let Some(m) = cur.as_mut() {
            m.description.push_str(&unescape(before));
        }
        let Some(gt) = rest[lt..].find('>') else {
            break;
        };
        let tag = &rest[lt + 1..lt + gt];
        rest = &rest[lt + gt + 1..];
        if tag.starts_with('?') || tag.starts_with('!') {
            // A comment's `>` may come early; skip to its end.
            if let Some(body) = tag.strip_prefix("!--")
                && !body.ends_with("--")
                && let Some(end) = rest.find("-->")
            {
                rest = &rest[end + 3..];
            }
            continue;
        }
        let (name, attrs) = split_tag(tag);
        match name {
            "machine" | "game" => {
                cur = Some(MameSet {
                    name: attr(attrs, "name").unwrap_or_default(),
                    sourcefile: attr(attrs, "sourcefile").unwrap_or_default(),
                    cloneof: attr(attrs, "cloneof"),
                    is_device: attr(attrs, "isdevice").as_deref() == Some("yes"),
                    ..MameSet::default()
                });
            }
            "/machine" | "/game" => {
                if let Some(m) = cur.take()
                    && !m.is_device
                    && !m.name.is_empty()
                {
                    out.push(m);
                }
            }
            "description" => in_description = true,
            "/description" => in_description = false,
            "rom" => {
                if let Some(m) = cur.as_mut() {
                    m.roms.push(MameRom {
                        name: attr(attrs, "name").unwrap_or_default(),
                        size: attr(attrs, "size")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0),
                        sha1: attr(attrs, "sha1").unwrap_or_default().to_ascii_lowercase(),
                        region: attr(attrs, "region").unwrap_or_default(),
                        offset: attr(attrs, "offset")
                            .and_then(|s| {
                                usize::from_str_radix(s.trim_start_matches("0x"), 16).ok()
                            })
                            .unwrap_or(0),
                    });
                }
            }
            "chip" => {
                if let Some(m) = cur.as_mut()
                    && attr(attrs, "type").as_deref() == Some("cpu")
                {
                    m.cpus.push(MameCpu {
                        tag: attr(attrs, "tag").unwrap_or_default(),
                        name: attr(attrs, "name").unwrap_or_default(),
                        clock: attr(attrs, "clock")
                            .and_then(|s| s.parse().ok())
                            .unwrap_or(0),
                    });
                }
            }
            _ => {}
        }
    }
    if out.is_empty() {
        return Err("no <machine> in it: not a `mame -listxml` output".into());
    }
    Ok(out)
}

/// A tag's name and the text of its attributes.
fn split_tag(tag: &str) -> (&str, &str) {
    let tag = tag.trim_end_matches('/').trim();
    match tag.find(char::is_whitespace) {
        Some(i) => (&tag[..i], &tag[i..]),
        None => (tag, ""),
    }
}

/// An attribute's value, unescaped.
fn attr(attrs: &str, key: &str) -> Option<String> {
    let mut rest = attrs;
    loop {
        let eq = rest.find('=')?;
        let k = rest[..eq].trim();
        let after = rest[eq + 1..].trim_start();
        let q = after.chars().next()?;
        if q != '"' && q != '\'' {
            return None;
        }
        let end = after[1..].find(q)?;
        let v = &after[1..=end];
        if k == key {
            return Some(unescape(v));
        }
        rest = &after[end + 2..];
    }
}

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The list [`ENV`] names, read, or None when it names none.
pub fn from_env() -> Option<Result<Vec<MameSet>, String>> {
    let path = std::env::var_os(ENV).filter(|v| !v.is_empty())?;
    let path = std::path::PathBuf::from(path);
    Some(
        std::fs::read_to_string(&path)
            .map_err(|e| format!("${ENV} ({}): {e}", path.display()))
            .and_then(|t| parse(&t).map_err(|e| format!("{}: {e}", path.display()))),
    )
}

/// Adds every set of the list a board of gp's runs to those the tools know
/// ([`crate::romset::add_sets`]); how many were new.
pub fn add_supported(sets: &[MameSet]) -> usize {
    crate::romset::add_sets(sets.iter().filter_map(MameSet::set_info).collect())
}

/// The set of the list a zip's files are, by their SHA-1s (lower-case
/// hex): the one all of whose dumped chips are among them, the one with
/// the most chips when several are (a clone holds its parent's).
pub fn find<'a>(
    sets: &'a [MameSet],
    sha1s: &std::collections::HashSet<String>,
) -> Option<&'a MameSet> {
    sets.iter()
        .filter(|s| {
            let mut chips = s.chips().filter(|r| !r.sha1.is_empty()).peekable();
            chips.peek().is_some()
                && s.chips()
                    .all(|r| r.sha1.is_empty() || sha1s.contains(&r.sha1))
        })
        .max_by_key(|s| s.chips().count())
}

/// The SHA-1s of a zip's files, lower-case hex: what [`find`] takes.
pub fn zip_sha1s(zip: &[u8]) -> Result<std::collections::HashSet<String>, String> {
    Ok(crate::romset::read_zip(zip)?
        .iter()
        .map(|(_, d)| {
            crate::sha1::sha1(d)
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect()
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A made-up list: one set on the board, one clone of it, one whose
    /// CPU board is another, one with a speech board, and a device.
    const LIST: &str = r#"<?xml version="1.0"?>
<!DOCTYPE mame [
<!ELEMENT mame (machine+)>
]>
<mame build="0.276" debug="no" mameconfig="10">
	<machine name="madeupa" sourcefile="midway/mcr.cpp">
		<description>Made Up &amp; Co (A)</description>
		<rom name="a.1c" size="16384" crc="00000001" sha1="1111111111111111111111111111111111111111" region="maincpu" offset="0"/>
		<rom name="a.2c" size="16384" crc="00000002" sha1="2222222222222222222222222222222222222222" region="maincpu" offset="4000"/>
		<rom name="snd.a7" size="4096" crc="00000003" sha1="3333333333333333333333333333333333333333" region="ssio:cpu" offset="0"/>
		<rom name="bg.6f" size="16384" crc="00000004" sha1="4444444444444444444444444444444444444444" region="gfx1" offset="0"/>
		<rom name="fg.a7" size="32768" crc="00000005" sha1="5555555555555555555555555555555555555555" region="gfx2" offset="0"/>
		<rom name="82s123.12d" size="32" crc="e1281ee9" sha1="9ac9b01d24affc0ee9227a4364c4fd8f8290343a" region="ssio:proms" offset="0"/>
		<chip type="cpu" tag="maincpu" name="Zilog Z80" clock="5000000"/>
		<chip type="cpu" tag="ssio:cpu" name="Zilog Z80" clock="2000000"/>
		<chip type="audio" tag="ssio:ay1" name="AY-3-8910A PSG" clock="2000000"/>
	</machine>
	<machine name="madeupb" sourcefile="midway/mcr.cpp" cloneof="madeupa" romof="madeupa">
		<description>Made Up (B)</description>
		<rom name="b.1c" size="16384" crc="00000006" sha1="6666666666666666666666666666666666666666" region="maincpu" offset="0"/>
		<rom name="a.2c" merge="a.2c" size="16384" crc="00000002" sha1="2222222222222222222222222222222222222222" region="maincpu" offset="4000"/>
		<rom name="snd.a7" merge="snd.a7" size="4096" crc="00000003" sha1="3333333333333333333333333333333333333333" region="ssio:cpu" offset="0"/>
		<rom name="bg.6f" merge="bg.6f" size="16384" crc="00000004" sha1="4444444444444444444444444444444444444444" region="gfx1" offset="0"/>
		<rom name="fg.a7" merge="fg.a7" size="32768" crc="00000005" sha1="5555555555555555555555555555555555555555" region="gfx2" offset="0"/>
		<chip type="cpu" tag="maincpu" name="Zilog Z80" clock="5000000"/>
		<chip type="cpu" tag="ssio:cpu" name="Zilog Z80" clock="2000000"/>
	</machine>
	<machine name="madeupc" sourcefile="midway/mcr.cpp">
		<description>Made Up (90010)</description>
		<rom name="c.1c" size="16384" crc="00000007" sha1="7777777777777777777777777777777777777777" region="maincpu" offset="0"/>
		<chip type="cpu" tag="maincpu" name="Zilog Z80" clock="2496000"/>
		<chip type="cpu" tag="ssio:cpu" name="Zilog Z80" clock="2000000"/>
	</machine>
	<machine name="madeupd" sourcefile="midway/mcr.cpp">
		<description>Made Up (talking)</description>
		<rom name="d.1c" size="16384" crc="00000008" sha1="8888888888888888888888888888888888888888" region="maincpu" offset="0"/>
		<rom name="snt.u2" size="16384" crc="00000009" sha1="9999999999999999999999999999999999999999" region="snt:cpu" offset="0"/>
		<chip type="cpu" tag="maincpu" name="Zilog Z80" clock="5000000"/>
		<chip type="cpu" tag="ssio:cpu" name="Zilog Z80" clock="2000000"/>
		<chip type="cpu" tag="snt:cpu" name="Motorola MC6802" clock="3579545"/>
	</machine>
	<machine name="madeupe" sourcefile="other/elsewhere.cpp">
		<description>Made Up (elsewhere)</description>
		<rom name="e.1" size="16384" crc="0000000a" sha1="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" region="maincpu" offset="0"/>
		<chip type="cpu" tag="maincpu" name="Motorola M6809" clock="1500000"/>
	</machine>
	<machine name="midway_ssio" sourcefile="midway/midway.cpp" isdevice="yes" runnable="no">
		<description>Midway SSIO Sound Board</description>
	</machine>
</mame>
"#;

    #[test]
    fn a_list_reads_its_sets_and_leaves_out_devices() {
        let sets = parse(LIST).unwrap();
        let names: Vec<&str> = sets.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            names,
            ["madeupa", "madeupb", "madeupc", "madeupd", "madeupe"]
        );
        let a = &sets[0];
        assert_eq!(a.description, "Made Up & Co (A)");
        assert_eq!(a.sourcefile, "midway/mcr.cpp");
        assert_eq!(a.roms[1].offset, 0x4000);
        assert_eq!(a.roms[1].size, 16384);
        assert_eq!(a.cpus.len(), 2);
        assert_eq!(sets[1].cloneof.as_deref(), Some("madeupa"));
        assert!(parse("<mame></mame>").is_err());
    }

    #[test]
    fn each_set_is_said_to_run_on_the_board_or_why_not() {
        let sets = parse(LIST).unwrap();
        assert_eq!(sets[0].board().unwrap().id, "mcr-91490");
        assert_eq!(sets[1].board().unwrap().id, "mcr-91490");
        let c = sets[2].board().unwrap_err();
        assert!(c.contains("maincpu runs at 2496000 Hz"), "{c}");
        let d = sets[3].board().unwrap_err();
        assert!(d.contains("snt:cpu"), "{d}");
        let e = sets[4].board().unwrap_err();
        assert!(e.contains("other/elsewhere.cpp"), "{e}");
    }

    #[test]
    fn a_supported_set_becomes_a_chip_list_without_the_boards_prom() {
        let sets = parse(LIST).unwrap();
        let info = sets[0].set_info().unwrap();
        assert_eq!(info.name, "madeupa");
        assert_eq!(info.title, "Made Up & Co (A)");
        assert_eq!(info.chips.len(), 5);
        assert!(info.chips.iter().all(|c| c.name != "82s123.12d"));
        assert_eq!(info.chips[1].region, Region::MainCpu);
        assert_eq!(info.chips[1].offset, 0x4000);
        assert!(sets[2].set_info().is_none());
    }

    #[test]
    fn a_zip_is_found_by_its_chips_the_fullest_set_first() {
        let sets = parse(LIST).unwrap();
        let have = |s: &[&str]| -> std::collections::HashSet<String> {
            s.iter().map(|c| c.repeat(40)).collect()
        };
        assert_eq!(
            find(&sets, &have(&["1", "2", "3", "4", "5"])).unwrap().name,
            "madeupa"
        );
        assert_eq!(
            find(&sets, &have(&["6", "2", "3", "4", "5"])).unwrap().name,
            "madeupb"
        );
        assert_eq!(find(&sets, &have(&["8", "9"])).unwrap().name, "madeupd");
        assert!(find(&sets, &have(&["1", "2"])).is_none());
    }
}
