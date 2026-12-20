//! The theme kit of an arcade game drawn by its board's art
//! (docs/theme-kit.md, "A game drawn by its board"): one art slot for each
//! entity the board draws, with the picture codes its sprite entry shows
//! as frames; one for each screen the levels' looks show; one for each
//! counter drawn as digits or as a tile repeated. The shareable kit lists
//! what the model says (a code the model fixes); the codes a body shows
//! come from the person's own romset, so `gp theme kit GAME --rom ROM`
//! reads them from `gp theme look sheet`'s names.toml and keeps them, with
//! each code's visible body, in the local part (local.json, never
//! committed).
//!
//! A slot's frames are named by the code in hex (`4d`), a screen's and a
//! tile's `base`, a digit's by the digit, and `picture` gives the name a
//! theme's rules draw it by (`sprite-ENTITY-CODE`, the screen's slot,
//! `counter-NAME-D`), so the kit itself names no entity whose name may be
//! a character's.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use anyhow::{Result, anyhow};
use gp_look::board::{BoardArt, CELL_SIZE, SCREEN_SIZE, SPRITE_SIZE};
use gp_model::Model;
use gp_model::model::BoardSource;

use crate::theme_kit::{ArtSlot, Kit, Local, entity_id, role_label, role_words};

/// A board sprite's slot kind: one picture a code, 32 by 32.
pub(crate) const SPRITE: &str = "board-sprite";
/// A whole screen of the board, 512 by 480.
pub(crate) const SCREEN: &str = "board-screen";
/// A counter's digits or its repeated tile, 16 by 16 a cell.
pub(crate) const COUNTER: &str = "board-counter";
/// The `letters` slot's id (kit-letter-slots): the game's letters, which
/// draw its texts and, where a theme names no picture of their own, its
/// counters.
pub(crate) const LETTERS: &str = "letters";
/// The name a theme gives a letter, before its frame (`letter-A`).
const LETTER: &str = "letter-";

/// Whether a slot is one of a board-drawn game's.
pub(crate) fn is_board(a: &ArtSlot) -> bool {
    matches!(a.kind.as_str(), SPRITE | SCREEN | COUNTER)
}

/// A picture code the model fixes: the picture byte's number with the
/// ninth bit from a fixed flags byte (bit 3), None when a word gives it.
fn fixed_code(picture: &BoardSource, flags: Option<&BoardSource>) -> Option<u16> {
    let p = picture.number.filter(|_| picture.is_plain())?;
    let high = match flags {
        None => 0,
        Some(f) => (f.number.filter(|_| f.is_plain())? >> 3) & 1,
    };
    Some(((high << 8) | (p & 0xff)) as u16)
}

/// The code a frame name stands for (`4d`, and `4d@2`, its picture in
/// colour bank 2).
pub(crate) fn code_of(frame: &str) -> Option<u16> {
    let code = frame.split_once('@').map_or(frame, |(c, _)| c);
    u16::from_str_radix(code, 16).ok()
}

/// The colour bank a frame name gives (`4d@2`: 2), the low two bits of a
/// sprite's flags as `gp_look::board::banked_sprite_name` reads them; None
/// for a code's frame in every bank (`4d`).
pub(crate) fn bank_of_frame(frame: &str) -> Option<u8> {
    let (_, b) = frame.split_once('@')?;
    b.parse::<u8>().ok().filter(|b| *b < 4)
}

/// A code's frame name: lowercase hex, two digits at least, as
/// `gp_look::board::sprite_name` writes it.
fn frame_of(code: u16) -> String {
    format!("{code:02x}")
}

/// A board sprite frame's words in a words file's `[art.frames]`
/// (`words`): by the frame's own name (`1e@2`), else, for a frame in one
/// colour bank, by its code's (`1e`).
pub(crate) fn frame_words<'a>(
    words: &'a BTreeMap<String, String>,
    frame: &str,
) -> Option<&'a String> {
    words.get(frame).or_else(|| {
        bank_of_frame(frame)?;
        words.get(&frame_of(code_of(frame)?))
    })
}

/// A code's frame name in one colour bank (`4d@2`), or in every bank
/// (`4d`): a code seen in more than one bank has a frame for each
/// (row board-picture-by-colour-bank).
pub(crate) fn banked_frame(code: u16, bank: Option<u8>) -> String {
    match bank {
        Some(b) => format!("{}@{}", frame_of(code), b & 3),
        None => frame_of(code),
    }
}

/// The board's slots of a model, from the model alone. `id_names` are the
/// names an entity's slot id hides (`theme_kit::names_of`). A sprite's
/// description is its role's words only: a board game's model describes a
/// body by the program's addresses and routines, which no prompt can use,
/// so the words file gives each its own.
pub(crate) fn slots(m: &Model, id_names: &BTreeSet<String>) -> Vec<ArtSlot> {
    let Some(n) = crate::theme_board::model_names(m) else {
        return Vec::new();
    };
    let colors = "any colors: drawn whole over the board's picture";
    let mut out = Vec::new();
    for name in &n.entities {
        let Some(e) = m.entities.get(name) else {
            continue;
        };
        let Some(b) = &e.core.board_sprite else {
            continue;
        };
        let mut codes: Vec<u16> = std::iter::once(fixed_code(&b.picture, b.flags.as_ref()))
            .chain(
                b.extra
                    .iter()
                    .map(|x| fixed_code(&x.picture, x.flags.as_ref())),
            )
            .flatten()
            .filter(|c| *c != 0)
            .collect();
        codes.sort_unstable();
        codes.dedup();
        let description = format!(
            "{}, {} by {} pixels",
            role_words(&e.core.role),
            SPRITE_SIZE[0],
            SPRITE_SIZE[1]
        );
        let frame_names: Vec<String> = codes.into_iter().map(frame_of).collect();
        out.push(ArtSlot {
            id: entity_id(name, &e.core.role, id_names),
            kind: SPRITE.into(),
            role: e.core.role.clone(),
            size: SPRITE_SIZE,
            frames: frame_names.len() as u32,
            frame_names,
            timing: "a picture for each code its sprite entry draws, the code in hex: the codes the model fixes are listed here, and `gp theme kit GAME --rom ROM` adds the codes your romset's recorded plays show (from `gp theme look sheet`) in the local part".into(),
            colors: colors.into(),
            anchor: format!(
                "the top left of the {} by {} picture the board draws for its entry, flipped as the board flips it",
                SPRITE_SIZE[0], SPRITE_SIZE[1]
            ),
            description,
            label: role_label(&e.core.role, false).into(),
            poses: Vec::new(),
            geometry: None,
            cast: Vec::new(),
        });
    }
    // A screen's slot asks for the room's pieces, never one picture of it
    // (row kit-screen-slot-asks-for-one-picture): `gp theme look check`
    // refuses a screen painted whole. Its one frame stays, so the slot's
    // fingerprint is the one themes made before hold.
    for (i, s) in n.screens.iter().enumerate() {
        out.push(ArtSlot {
            id: format!("screen.{s}"),
            kind: SCREEN.into(),
            role: "background".into(),
            size: SCREEN_SIZE,
            frames: 1,
            frame_names: vec!["base".into()],
            timing: format!(
                "built from pieces while a level's look shows this screen: `#+ room {s}`, its `#+ room_cells` classes of the screen's own cells and the `stage_piece` pieces they lay, never as one picture; `gp theme kit GAME --rom ROM` lists the room's pieces in the local part (`board_pieces`), each with its words in this slot's `[art.pieces]`"
            ),
            colors: colors.into(),
            anchor: "the screen's own cells, as the board lays its tiles".into(),
            description: format!(
                "the pieces of a room the board draws, {} by {} (screen {} of {}), such as its floors, counters, walls and doors, each a piece laid on the cells where the game's own are, since the bodies stand and walk on them; no bodies and no score in them",
                SCREEN_SIZE[0],
                SCREEN_SIZE[1],
                i + 1,
                n.screens.len()
            ),
            label: "room".into(),
            poses: Vec::new(),
            geometry: None,
            cast: Vec::new(),
        });
    }
    for c in &n.digits {
        out.push(ArtSlot {
            id: format!("digits.{c}"),
            kind: COUNTER.into(),
            role: "hud".into(),
            size: CELL_SIZE,
            frames: 10,
            frame_names: (0..10).map(|d| d.to_string()).collect(),
            timing: "one glyph a digit, in the counter's cells: the theme's letter pictures draw them (letter-0 to letter-9 where the digits' tiles are those of the game's texts), so draw these only to set this counter apart".into(),
            colors: colors.into(),
            anchor: "a cell of the board's tile layer".into(),
            description: format!(
                "the digits 0 to 9 of a number the game shows, {} by {} each, drawn with the theme's letters unless the theme names counter-{c}-D",
                CELL_SIZE[0], CELL_SIZE[1]
            ),
            label: "digits".into(),
            poses: (0..10).map(|d| format!("the digit {d}")).collect(),
            geometry: None,
            cast: Vec::new(),
        });
    }
    for c in &n.tiles {
        out.push(ArtSlot {
            id: format!("tile.{c}"),
            kind: COUNTER.into(),
            role: "hud".into(),
            size: CELL_SIZE,
            frames: 1,
            frame_names: vec!["base".into()],
            timing: "one picture, repeated once for each the counter holds".into(),
            colors: colors.into(),
            anchor: "a cell of the board's tile layer".into(),
            description: format!(
                "a small mark the game repeats to count something, such as a life, {} by {}",
                CELL_SIZE[0], CELL_SIZE[1]
            ),
            label: "counter mark".into(),
            poses: vec!["one mark".into()],
            geometry: None,
            cast: Vec::new(),
        });
    }
    // The game's letters (kit-letter-slots): one slot for every text and
    // number the board writes. The model alone gives A to Z and 0 to 9;
    // `gp theme kit GAME --rom ROM` gives the letters the person's lift
    // writes in the local part.
    let texts = m.levels.values().any(|l| {
        l.core
            .present
            .as_ref()
            .and_then(|p| p.board.as_ref())
            .is_some_and(|b| !b.texts.is_empty())
    });
    if texts || !n.digits.is_empty() {
        let frame_names: Vec<String> = ('A'..='Z')
            .chain('0'..='9')
            .map(|c| c.to_string())
            .collect();
        out.push(ArtSlot {
            id: LETTERS.into(),
            kind: COUNTER.into(),
            role: "hud".into(),
            size: CELL_SIZE,
            frames: frame_names.len() as u32,
            poses: frame_names.iter().map(|f| letter_words(f)).collect(),
            frame_names,
            timing: format!("one glyph a letter, in each cell a text or a number writes it: a counter's digits are drawn with these unless the theme names the counter's own (counter-NAME-D); a frame is the letter, or x and its tile code in hex for another mark, and a theme names it {LETTER}FRAME"),
            colors: colors.into(),
            anchor: "a cell of the board's tile layer".into(),
            description: format!(
                "the letters, digits and marks the game writes its words and numbers with, {} by {} each, one font",
                CELL_SIZE[0], CELL_SIZE[1]
            ),
            label: "letters".into(),
            geometry: None,
            cast: Vec::new(),
        });
    }
    out
}

/// A letter frame's pose words: `the letter A`, `the digit 7`, or for a
/// tile no letter or digit is, `the mark of tile 02e`.
fn letter_words(frame: &str) -> String {
    match frame.chars().next() {
        Some(c) if frame.len() == 1 && c.is_ascii_digit() => format!("the digit {c}"),
        Some(c) if frame.len() == 1 => format!("the letter {c}"),
        _ => format!("the mark of tile {}", frame.trim_start_matches('x')),
    }
}

/// The entity a board sprite slot is: the one whose slot id is the slot's.
fn entity_of<'a>(m: &'a Model, slot: &str) -> Option<&'a str> {
    let ids = crate::theme_kit::names_of(m);
    m.entities.iter().find_map(|(n, e)| {
        (e.core.board_sprite.is_some() && entity_id(n, &e.core.role, &ids) == slot)
            .then_some(n.as_str())
    })
}

/// The name a theme's rules give a board slot's frame: `sprite-ENTITY-CODE`
/// (`sprite-ENTITY-CODE@BANK` for a frame in one colour bank), the
/// screen's slot, `counter-NAME-D` or `counter-NAME`.
pub(crate) fn picture(m: &Model, slot: &ArtSlot, frame: &str) -> Option<String> {
    match slot.kind.as_str() {
        SPRITE => {
            let (e, code) = (entity_of(m, &slot.id)?, code_of(frame)?);
            Some(match bank_of_frame(frame) {
                Some(b) => gp_look::board::banked_sprite_name(e, code, b),
                None => gp_look::board::sprite_name(e, code),
            })
        }
        SCREEN => slot.id.strip_prefix("screen.").map(str::to_owned),
        COUNTER => {
            if slot.id == LETTERS {
                Some(format!("{LETTER}{frame}"))
            } else if let Some(c) = slot.id.strip_prefix("digits.") {
                Some(gp_look::board::counter_name(c, Some(frame.parse().ok()?)))
            } else {
                slot.id
                    .strip_prefix("tile.")
                    .map(|c| gp_look::board::counter_name(c, None))
            }
        }
        _ => None,
    }
}

/// The kit with the local part's codes added to each board sprite slot,
/// in code order: what the person's romset was seen to show. A code shown
/// in more than one colour bank is its frames a bank (`1e@0`, `1e@2`), in
/// place of its code's frame.
pub(crate) fn add_seen(kit: &mut Kit, local: &Local) {
    // The letters the person's lift writes, in place of the model's A to Z
    // and 0 to 9.
    if !local.board_letters.is_empty()
        && let Some(a) = kit
            .art
            .iter_mut()
            .find(|a| a.kind == COUNTER && a.id == LETTERS)
    {
        a.frame_names = local.board_letters.clone();
        a.frames = a.frame_names.len() as u32;
        a.poses = a.frame_names.iter().map(|f| letter_words(f)).collect();
    }
    for a in kit.art.iter_mut().filter(|a| a.kind == SPRITE) {
        let Some(seen) = local.board_frames.get(&a.id) else {
            continue;
        };
        // Each frame once, by code then bank: a code the plays showed in
        // more than one colour bank is its banked frames only.
        let banked: BTreeSet<u16> = seen
            .iter()
            .filter(|f| bank_of_frame(f).is_some())
            .filter_map(|f| code_of(f))
            .collect();
        let mut frames: Vec<(u16, Option<u8>)> = a
            .frame_names
            .iter()
            .chain(seen)
            .filter_map(|f| Some((code_of(f)?, bank_of_frame(f))))
            .filter(|(c, b)| b.is_some() || !banked.contains(c))
            .collect();
        frames.sort_unstable();
        frames.dedup();
        a.frame_names = frames
            .into_iter()
            .map(|(c, b)| banked_frame(c, b))
            .collect();
        a.frames = a.frame_names.len() as u32;
        // Each code's pose words from the model's poses, where it names
        // them; the words file's `[art.frames]` still has the last word.
        if let Some(named) = local.board_poses.get(&a.id) {
            a.poses = a
                .frame_names
                .iter()
                .map(|f| pose_words(named.get(f).map_or(&[][..], Vec::as_slice)))
                .collect();
        }
    }
}

/// How a character's colour bank was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BankFrom {
    /// Its `[[art.cast]]` member's `bank`.
    Said,
    /// The bank its frames show in most (the local part's `board_banks`).
    Most,
    /// `gp theme fit --bank`.
    Given,
}

impl BankFrom {
    pub(crate) fn words(self) -> &'static str {
        match self {
            BankFrom::Said => "as its words say",
            BankFrom::Most => "the bank its frames show in most",
            BankFrom::Given => "as --bank gives",
        }
    }
}

/// The colour bank a slot's character (its `[[art.cast]]` member, by its
/// place) is drawn in (row bank-from-the-character): the member's `bank`,
/// else the bank most of its frames (those whose pose words start with
/// its name, as `gp theme sheet` sorts its cells) show in most, by the
/// local part's `board_banks`, the lower bank on a tie. None when neither
/// says.
pub(crate) fn cast_bank(
    m: &Model,
    slot: &ArtSlot,
    member: usize,
    local: Option<&Local>,
) -> Option<(u8, BankFrom)> {
    let c = slot.cast.get(member)?;
    if let Some(b) = c.bank {
        return Some((b & 3, BankFrom::Said));
    }
    let banks = &local?.board_banks;
    let mut count = [0usize; 4];
    for (k, f) in slot.frame_names.iter().enumerate() {
        let pose = crate::theme_sheet::pose_of(slot, k as u32);
        if slot.member_of(&pose) != Some(member) {
            continue;
        }
        if let Some(b) = picture(m, slot, f).and_then(|p| banks.get(&p)) {
            count[usize::from(b & 3)] += 1;
        }
    }
    let (b, n) = count
        .iter()
        .enumerate()
        .max_by_key(|(b, n)| (**n, std::cmp::Reverse(*b)))?;
    (*n > 0).then_some((b as u8, BankFrom::Most))
}

/// One character `gp theme fit --character` fits: its slot, its place in
/// the slot's cast, its name and the colour bank its pictures are written
/// in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CharacterFit {
    pub slot: String,
    pub member: usize,
    pub name: String,
    pub bank: u8,
    pub from: BankFrom,
}

impl CharacterFit {
    /// The character named (its `[[art.cast]]` name, the case aside) and
    /// its bank: `bank` where given, else [`cast_bank`]'s.
    pub(crate) fn find(
        m: &Model,
        kit: &Kit,
        local: Option<&Local>,
        name: &str,
        bank: Option<u8>,
    ) -> Result<Self> {
        let all: Vec<(&ArtSlot, usize)> = kit
            .art
            .iter()
            .flat_map(|a| (0..a.cast.len()).map(move |k| (a, k)))
            .collect();
        let exact: Vec<_> = all
            .iter()
            .filter(|(a, k)| a.cast[*k].name == name)
            .collect();
        let found: Vec<_> = if exact.is_empty() {
            all.iter()
                .filter(|(a, k)| a.cast[*k].name.eq_ignore_ascii_case(name))
                .collect()
        } else {
            exact
        };
        let &&(slot, member) = match found.as_slice() {
            [one] => one,
            [] => {
                let names: Vec<String> = all
                    .iter()
                    .map(|(a, k)| format!("`{}` ({})", a.cast[*k].name, a.id))
                    .collect();
                return Err(anyhow!(
                    "the kit has no character `{name}`: its words' [[art.cast]] name {}",
                    if names.is_empty() {
                        "none".to_owned()
                    } else {
                        names.join(", ")
                    }
                ));
            }
            more => {
                let slots: Vec<&str> = more.iter().map(|(a, _)| a.id.as_str()).collect();
                return Err(anyhow!(
                    "`{name}` is a character of {}: give each its own name",
                    slots.join(" and ")
                ));
            }
        };
        let (bank, from) = match bank {
            Some(b) => (b, BankFrom::Given),
            None => cast_bank(m, slot, member, local).ok_or_else(|| {
                anyhow!(
                    "no colour bank for `{name}`: its [[art.cast]] has no `bank`, and no frame of {} whose words start with its name was seen in a bank (run `gp theme look sheet`, then `gp theme kit` with your ROM). Give it `bank = N` (0 to 3, the low two bits of its sprites' flags in names.toml) or --bank",
                    slot.id
                )
            })?,
        };
        Ok(Self {
            slot: slot.id.clone(),
            member,
            name: slot.cast[member].name.clone(),
            bank,
            from,
        })
    }

    /// Whether a sheet's cell is this character's: a cell of its slot
    /// whose pose words start with its name.
    pub(crate) fn holds(&self, kit: &Kit, cell: &crate::theme_sheet::SheetCell) -> bool {
        cell.slot == self.slot
            && kit
                .art
                .iter()
                .find(|a| a.id == cell.slot)
                .is_some_and(|a| a.member_of(&cell.pose) == Some(self.member))
    }
}

/// A code's pose words: its poses' names, each once, `or` between.
fn pose_words(of: &[PoseOf]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for p in of {
        if !names.contains(&p.pose.as_str()) {
            names.push(&p.pose);
        }
    }
    names.join(" or ")
}

/// A pose a code is shown in (feature `sprite.board.poses`), as the local
/// part lists it: the pose's name, the group of the row it was read from
/// (`room 2, kind 3`; empty when the pose names no groups) and which of
/// the body's sprites shows it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize)]
pub struct PoseOf {
    pub pose: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    /// The `extra` sprite (from 0) that shows it; without it, the body's
    /// own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra: Option<u32>,
}

/// A row of a pose table that says its colour bank: its entity and each
/// code of the row with the bank.
pub(crate) type TableRow = (String, Vec<(u16, u8)>);

/// Each row of the model's pose tables that says its colour bank
/// (`bank_column`, feature `sprite.board.poses`): the entity, and each
/// code a pose of the entity names in that row with the row's bank. It is
/// what the game's own table says it draws, whether or not a recorded
/// play showed it.
pub(crate) fn table_banks(m: &Model, lifted: &Path) -> Result<Vec<TableRow>> {
    let mut tables: BTreeMap<&str, Vec<Vec<u32>>> = BTreeMap::new();
    let mut out = Vec::new();
    for (name, e) in &m.entities {
        let Some(b) = &e.core.board_sprite else {
            continue;
        };
        let mut by_row: BTreeMap<(String, u32), Vec<(u16, u8)>> = BTreeMap::new();
        for (i, p) in b.poses.iter().enumerate() {
            if p.bank_column.is_none() {
                continue;
            }
            if !tables.contains_key(p.rows.as_str()) {
                let r = crate::theme_kit::read_rows(lifted, m, &p.rows)
                    .map_err(|e| anyhow!("entities.{name}.board_sprite.poses[{i}]: {e:#}"))?;
                tables.insert(p.rows.as_str(), r);
            }
            for (r, c, bank) in p.banked_codes(&tables[p.rows.as_str()]) {
                let v = by_row.entry((p.rows.clone(), r)).or_default();
                if !v.contains(&(c, bank)) {
                    v.push((c, bank));
                }
            }
        }
        out.extend(by_row.into_values().map(|v| (name.clone(), v)));
    }
    Ok(out)
}

/// Every code each board-drawn entity's poses name, read from the tables
/// of the person's lift: by entity, by code, each pose once a group.
pub(crate) fn poses_of(
    m: &Model,
    lifted: &Path,
) -> Result<BTreeMap<String, BTreeMap<u16, Vec<PoseOf>>>> {
    let mut tables: BTreeMap<&str, Vec<Vec<u32>>> = BTreeMap::new();
    let mut out: BTreeMap<String, BTreeMap<u16, Vec<PoseOf>>> = BTreeMap::new();
    for (name, e) in &m.entities {
        let Some(b) = &e.core.board_sprite else {
            continue;
        };
        for (i, p) in b.poses.iter().enumerate() {
            let at = format!("entities.{name}.board_sprite.poses[{i}]");
            if !tables.contains_key(p.rows.as_str()) {
                let r = crate::theme_kit::read_rows(lifted, m, &p.rows)
                    .map_err(|e| anyhow!("{at}: {e:#}"))?;
                tables.insert(p.rows.as_str(), r);
            }
            let rows = &tables[p.rows.as_str()];
            if let Some(r) = p.row
                && r as usize >= rows.len()
            {
                return Err(anyhow!(
                    "{at}: `{}` has {} rows, so no row {r}",
                    p.rows,
                    rows.len()
                ));
            }
            if !rows.iter().any(|r| r.len() > p.column as usize) {
                return Err(anyhow!(
                    "{at}: no row of `{}` has a byte {}",
                    p.rows,
                    p.column
                ));
            }
            let codes = out.entry(name.clone()).or_default();
            for (r, c) in p.codes(rows) {
                let of = PoseOf {
                    pose: p.name.clone(),
                    group: p.group_of(r),
                    extra: p.extra,
                };
                let v = codes.entry(c).or_default();
                if !v.contains(&of) {
                    v.push(of);
                }
            }
        }
    }
    Ok(out)
}

/// A part of a figure's pose, as the local part lists it: the picture it
/// is (`sprite-ENTITY-CODE`) and its top left in the figure's picture, in
/// the board's picture's pixels, and whether the board draws it flipped
/// left to right there (row figure-part-drawn-mirrored).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FigurePart {
    pub picture: String,
    pub at: [u32; 2],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
}

impl FigurePart {
    /// The part as `gp theme look piece` takes it: `PICTURE@X,Y`, with
    /// `,flipped` for a part the board draws flipped.
    pub(crate) fn piece_arg(&self) -> String {
        format!(
            "{}@{},{}{}",
            self.picture,
            self.at[0],
            self.at[1],
            if self.flip { ",flipped" } else { "" }
        )
    }
}

/// The figures of a model two of whose parts are one pose of one entity,
/// neither flipped: a line each, for `gp theme look check`. A board draws
/// a symmetric face as one sprite and the same sprite flipped beside it;
/// listed with no flip, the figure's original shows two left halves.
pub(crate) fn twin_parts_unflipped(m: &Model) -> Vec<String> {
    let mut out = Vec::new();
    for (name, e) in &m.entities {
        let Some(b) = &e.core.board_sprite else {
            continue;
        };
        for (i, f) in b.figures.iter().enumerate() {
            let mut seen: Vec<(&str, &str)> = Vec::new();
            for p in f.parts.iter().filter(|p| !p.flip) {
                let key = (p.entity.as_deref().unwrap_or(name), p.pose.as_str());
                if seen.contains(&key) {
                    out.push(format!(
                        "entities.{name}.board_sprite.figures[{i}] (`{}`) has pose `{}` of `{}` as two parts, neither flipped: if the board draws one of them flipped (one symmetric picture, as a face), give that part flip = true, or its original shows two left halves",
                        f.name, key.1, key.0
                    ));
                    break;
                }
                seen.push(key);
            }
        }
    }
    out
}

/// One pose of a figure drawn as several board sprites (feature
/// `sprite.board.figures`), as the local part lists it: its name and
/// group, the size of the whole figure, its parts, and the parts of each
/// pose drawn as this one flipped left to right (`mirror_of`), placed in
/// this pose's picture flipped, so the person's picture maker draws one
/// side only.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FigureOf {
    pub pose: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    pub size: [u32; 2],
    pub parts: Vec<FigurePart>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub mirrored: Vec<FigurePart>,
    /// The recorded plays showed this figure as one (names.toml's
    /// `[together]`, GitHub issue 261): a pose of the model whose pictures
    /// they showed together, or one no pose declares, made of parts of the
    /// model's figures that no one pose has all of. Unless one cell before
    /// it draws all its pictures, it has a cell of its own though other
    /// poses' cells draw each of them ([`add_together`],
    /// `theme_sheet::figure_plan`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub together: bool,
}

/// A `rows` slot's table from the lift, read once.
fn table<'a>(
    tables: &'a mut BTreeMap<String, Vec<Vec<u32>>>,
    m: &Model,
    lifted: &Path,
    slot: &str,
) -> Result<&'a Vec<Vec<u32>>> {
    if !tables.contains_key(slot) {
        let r = crate::theme_kit::read_rows(lifted, m, slot)?;
        tables.insert(slot.to_owned(), r);
    }
    Ok(&tables[slot])
}

/// A figure's pose's instances, each keyed by its row (none for a pose
/// whose parts are each of one row) and its toggled code.
type Instances = Vec<((Option<u32>, usize), FigureOf)>;

/// A part of a figure's pose on the tables: its entity, its codes by row,
/// whether its pose is of one row only, its place and whether it is drawn
/// flipped.
type PartCodes<'a> = (&'a str, BTreeMap<u32, Vec<u16>>, bool, [i32; 2], bool);

/// A figure's pose resolved on the tables: each of its instances (a row of
/// its parts' tables and a toggled code), keyed by row and toggle, with
/// its group and its parts placed from the figure's top left.
fn figure_instances(
    m: &Model,
    lead: &str,
    f: &gp_model::model::BoardFigure,
    tables: &mut BTreeMap<String, Vec<Vec<u32>>>,
    lifted: &Path,
    at: &str,
) -> Result<Instances> {
    // Each part's codes by row, and whether its pose is of one row only.
    let mut parts: Vec<PartCodes> = Vec::new();
    let mut group_by: Option<&gp_model::model::BoardPose> = None;
    for (k, p) in f.parts.iter().enumerate() {
        let entity = p.entity.as_deref().unwrap_or(lead);
        let pose = m
            .entities
            .get(entity)
            .and_then(|e| e.core.board_sprite.as_ref())
            .and_then(|b| b.poses.iter().find(|q| q.name == p.pose))
            .ok_or_else(|| anyhow!("{at}.parts[{k}]: `{entity}` has no pose `{}`", p.pose))?;
        let rows = table(tables, m, lifted, &pose.rows).map_err(|e| anyhow!("{at}: {e:#}"))?;
        let mut by_row: BTreeMap<u32, Vec<u16>> = BTreeMap::new();
        for (r, c) in pose.codes(rows) {
            by_row.entry(r).or_default().push(c);
        }
        if pose.row.is_none() && group_by.is_none() {
            group_by = Some(pose);
        }
        parts.push((entity, by_row, pose.row.is_some(), p.at, p.flip));
    }
    let rows: Vec<Option<u32>> = if parts.iter().all(|p| p.2) {
        vec![None]
    } else {
        let mut all: BTreeSet<u32> = BTreeSet::new();
        for p in parts.iter().filter(|p| !p.2) {
            all.extend(p.1.keys());
        }
        all.into_iter().map(Some).collect()
    };
    let x0 = parts.iter().map(|p| p.3[0]).min().unwrap_or(0);
    let y0 = parts.iter().map(|p| p.3[1]).min().unwrap_or(0);
    let x1 = parts.iter().map(|p| p.3[0]).max().unwrap_or(0) + SPRITE_SIZE[0] as i32;
    let y1 = parts.iter().map(|p| p.3[1]).max().unwrap_or(0) + SPRITE_SIZE[1] as i32;
    let size = [(x1 - x0) as u32, (y1 - y0) as u32];
    let mut out = Vec::new();
    for r in rows {
        let lists: Option<Vec<&Vec<u16>>> = parts
            .iter()
            .map(|p| {
                if p.2 {
                    p.1.values().next()
                } else {
                    p.1.get(&r.unwrap_or(0))
                }
                .filter(|l| !l.is_empty())
            })
            .collect();
        let Some(lists) = lists else {
            continue;
        };
        let n = lists.iter().map(|l| l.len()).max().unwrap_or(0);
        for k in 0..n {
            let placed = parts
                .iter()
                .zip(&lists)
                .map(|(p, l)| FigurePart {
                    picture: gp_look::board::sprite_name(p.0, l[k.min(l.len() - 1)]),
                    at: [(p.3[0] - x0) as u32, (p.3[1] - y0) as u32],
                    flip: p.4,
                })
                .collect();
            out.push((
                (r, k),
                FigureOf {
                    pose: f.name.clone(),
                    group: match (group_by, r) {
                        (Some(g), Some(r)) => g.group_of(r),
                        _ => String::new(),
                    },
                    size,
                    parts: placed,
                    mirrored: Vec::new(),
                    together: false,
                },
            ));
        }
    }
    Ok(out)
}

/// Every board-drawn body's figures (feature `sprite.board.figures`),
/// resolved on the person's lift: by the body's slot, each pose of each
/// figure once (a pose whose parts are another's is that one), the poses
/// drawn as another flipped given as that one's `mirrored` parts.
pub(crate) fn figures_of(m: &Model, lifted: &Path) -> Result<BTreeMap<String, Vec<FigureOf>>> {
    let ids = crate::theme_kit::names_of(m);
    let mut tables: BTreeMap<String, Vec<Vec<u32>>> = BTreeMap::new();
    let mut out: BTreeMap<String, Vec<FigureOf>> = BTreeMap::new();
    for (name, e) in &m.entities {
        let Some(b) = &e.core.board_sprite else {
            continue;
        };
        if b.figures.is_empty() {
            continue;
        }
        let mut own: Vec<(&str, Instances)> = Vec::new();
        for (i, f) in b
            .figures
            .iter()
            .enumerate()
            .filter(|(_, f)| f.mirror_of.is_none())
        {
            let at = format!("entities.{name}.board_sprite.figures[{i}]");
            own.push((
                f.name.as_str(),
                figure_instances(m, name, f, &mut tables, lifted, &at)?,
            ));
        }
        for (i, f) in b.figures.iter().enumerate() {
            let Some(of) = &f.mirror_of else {
                continue;
            };
            let at = format!("entities.{name}.board_sprite.figures[{i}]");
            let Some((_, to)) = own.iter_mut().find(|(n, _)| n == of) else {
                return Err(anyhow!("{at}.mirror_of: no figure `{of}`"));
            };
            for (key, mut mf) in figure_instances(m, name, f, &mut tables, lifted, &at)? {
                let Some((_, t)) = to.iter_mut().find(|(k, _)| *k == key) else {
                    continue;
                };
                if mf.size != t.size {
                    return Err(anyhow!(
                        "{at}: its parts make a figure {} by {}, and `{of}`'s is {} by {}; a figure drawn as another flipped is the same size",
                        mf.size[0],
                        mf.size[1],
                        t.size[0],
                        t.size[1]
                    ));
                }
                t.mirrored.append(&mut mf.parts);
            }
        }
        let mut list: Vec<FigureOf> = Vec::new();
        for (_, v) in own {
            for (_, f) in v {
                match list.iter_mut().find(|o| o.parts == f.parts) {
                    Some(o) => {
                        for p in f.mirrored {
                            if !o.mirrored.contains(&p) {
                                o.mirrored.push(p);
                            }
                        }
                    }
                    None => list.push(f),
                }
            }
        }
        out.insert(entity_id(name, &e.core.role, &ids), list);
    }
    Ok(out)
}

/// By each entity that declares figures (feature `sprite.board.figures`):
/// the entities its figures take parts of, itself among them.
pub(crate) fn figure_entities(m: &Model) -> BTreeMap<String, BTreeSet<String>> {
    let mut out = BTreeMap::new();
    for (name, e) in &m.entities {
        let Some(b) = e
            .core
            .board_sprite
            .as_ref()
            .filter(|b| !b.figures.is_empty())
        else {
            continue;
        };
        let mut of: BTreeSet<String> = BTreeSet::from([name.clone()]);
        for f in &b.figures {
            of.extend(f.parts.iter().filter_map(|p| p.entity.clone()));
        }
        out.insert(name.clone(), of);
    }
    out
}

/// A figure's parts as names.toml's `[together]` keys it: each part's
/// `PICTURE@X,Y` (`,flipped` after it for a part drawn flipped), the
/// body's own first, by spaces.
pub(crate) fn together_key(parts: &[FigurePart]) -> String {
    parts
        .iter()
        .map(FigurePart::piece_arg)
        .collect::<Vec<_>>()
        .join(" ")
}

/// A `[together]` key's parts ([`together_key`]); None for one that
/// doesn't read.
pub(crate) fn together_parts(key: &str) -> Option<Vec<FigurePart>> {
    key.split_whitespace()
        .map(|w| {
            let (picture, at) = w.rsplit_once('@')?;
            let mut it = at.split(',');
            let x = it.next()?.parse().ok()?;
            let y = it.next()?.parse().ok()?;
            let flip = match it.next() {
                None => false,
                Some("flipped") => true,
                Some(_) => return None,
            };
            Some(FigurePart {
                picture: picture.to_owned(),
                at: [x, y],
                flip,
            })
        })
        .collect::<Option<Vec<_>>>()
        .filter(|v| v.len() > 1)
}

/// The figures one frame of the board shows (`gp theme look sheet`, GitHub
/// issue 261), as [`together_key`]s: for each sprite of an entity that
/// declares figures (`leads`, [`figure_entities`]), it and each sprite
/// touching it (within a sprite's size across and down) of the same body
/// or of another entity its figures take parts of. Each is placed from
/// their box's top left; a figure whose own sprite the board draws flipped
/// is given as it stands unflipped, so a figure facing either way is one.
/// A sprite with nothing beside it is no figure.
pub(crate) fn together_of(
    drawn: &[gp_look::board::Drawn],
    kind_names: &[String],
    leads: &BTreeMap<String, BTreeSet<String>>,
) -> Vec<String> {
    let [sw, sh] = SPRITE_SIZE.map(i64::from);
    let mut out = Vec::new();
    for (i, d) in drawn.iter().enumerate() {
        let Some(lead) = kind_names.get(d.kind) else {
            continue;
        };
        let Some(takes) = leads.get(lead) else {
            continue;
        };
        let near = |o: &gp_look::board::Drawn| {
            (o.rect[0] - d.rect[0]).abs() <= sw && (o.rect[1] - d.rect[1]).abs() <= sh
        };
        let mut parts: Vec<(String, i64, i64, bool)> = Vec::new();
        for (j, o) in drawn.iter().enumerate() {
            let Some(e) = kind_names.get(o.kind) else {
                continue;
            };
            let with = j == i
                || (near(o)
                    && if o.body == d.body {
                        true
                    } else {
                        o.kind != d.kind && takes.contains(e)
                    });
            if with {
                parts.push((
                    gp_look::board::sprite_name(e, o.code),
                    o.rect[0],
                    o.rect[1],
                    o.flags & 0x10 != 0,
                ));
            }
        }
        if parts.len() < 2 {
            continue;
        }
        // Turned back when the body's own sprite is drawn flipped.
        if d.flags & 0x10 != 0 {
            for p in &mut parts {
                p.1 = -p.1 - sw;
                p.3 = !p.3;
            }
        }
        let x0 = parts.iter().map(|p| p.1).min().unwrap_or(0);
        let y0 = parts.iter().map(|p| p.2).min().unwrap_or(0);
        let own = parts.remove(
            parts
                .iter()
                .position(|p| p.0 == gp_look::board::sprite_name(lead, d.code))
                .unwrap_or(0),
        );
        parts.sort_by(|a, b| (a.2, a.1, &a.0).cmp(&(b.2, b.1, &b.0)));
        let placed: Vec<FigurePart> = std::iter::once(own)
            .chain(parts)
            .map(|(picture, x, y, flip)| FigurePart {
                picture,
                at: [(x - x0) as u32, (y - y0) as u32],
                flip,
            })
            .collect();
        out.push(together_key(&placed));
    }
    out.sort();
    out.dedup();
    out
}

/// A picture's name with no colour bank (`NAME@BANK`'s NAME).
fn unbanked(picture: &str) -> &str {
    gp_look::board::split_banked(picture).map_or(picture, |(p, _)| p)
}

/// What [`add_together`] did with one figure the plays showed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Together {
    /// A pose of the model whose pictures the plays showed as one, marked.
    Marked,
    /// A figure no pose declares, added after the model's poses.
    Added,
}

/// Marks and adds the figures the recorded plays showed as one (`together`,
/// names.toml's `[together]` with the frames each showed in; GitHub issue
/// 261: the board drew a torso of one pose over the legs of another, no
/// cell held the two, so their pictures were made apart and did not meet).
/// A pose of the model with the same pictures (colour banks aside) is
/// marked `together`. Else one whose every part is a picture one of its
/// body's figures has, and that no one pose (nor the parts it is cut for
/// flipped) has all the pictures of, is added as a figure of its own,
/// marked so, as the plays showed it, in its slot after the model's poses;
/// one a pose draws only part of (a foot hidden for a frame) is that
/// pose's. Each marked or added one is returned with its slot and frames,
/// for the kit to say.
pub(crate) fn add_together(
    m: &Model,
    figures: &mut BTreeMap<String, Vec<FigureOf>>,
    together: &BTreeMap<String, u64>,
) -> Vec<(String, FigureOf, u64, Together)> {
    let ids = crate::theme_kit::names_of(m);
    let slot_of = |entity: &str| {
        m.entities
            .get(entity)
            .map(|e| entity_id(entity, &e.core.role, &ids))
    };
    let set = |ps: &[FigurePart]| -> BTreeSet<String> {
        ps.iter().map(|p| unbanked(&p.picture).to_owned()).collect()
    };
    let mut out = Vec::new();
    for (key, frames) in together {
        let Some(parts) = together_parts(key) else {
            continue;
        };
        let Some((entity, _)) = parts[0]
            .picture
            .strip_prefix("sprite-")
            .and_then(|r| r.rsplit_once('-'))
        else {
            continue;
        };
        let Some(slot) = slot_of(entity) else {
            continue;
        };
        let list = figures.entry(slot.clone()).or_default();
        let mine = set(&parts);
        let mut marked = false;
        for f in list.iter_mut() {
            if set(&f.parts) == mine || set(&f.mirrored) == mine {
                if !f.together {
                    f.together = true;
                    out.push((slot.clone(), f.clone(), *frames, Together::Marked));
                }
                marked = true;
            }
        }
        if marked {
            continue;
        }
        let known: BTreeSet<String> = list
            .iter()
            .flat_map(|f| set(&f.parts).into_iter().chain(set(&f.mirrored)))
            .collect();
        let covered = list
            .iter()
            .any(|f| mine.is_subset(&set(&f.parts)) || mine.is_subset(&set(&f.mirrored)));
        if covered || !mine.is_subset(&known) {
            continue;
        }
        let w = parts.iter().map(|p| p.at[0]).max().unwrap_or(0) + SPRITE_SIZE[0];
        let h = parts.iter().map(|p| p.at[1]).max().unwrap_or(0) + SPRITE_SIZE[1];
        let f = FigureOf {
            pose: "seen together in the recorded plays".to_owned(),
            group: String::new(),
            size: [w, h],
            parts,
            mirrored: Vec::new(),
            together: true,
        };
        list.push(f.clone());
        out.push((slot, f, *frames, Together::Added));
    }
    out
}

/// The local part of a board-drawn game's kit: from the names its recorded
/// plays showed on the person's romset (`seen`, names.toml), each board
/// sprite slot's codes and each code's visible body in the original
/// (`[x0, y0, x1, y1]` in its 32 by 32 picture, as the board draws it
/// unflipped), from the person's own lift.
pub(crate) fn local_of(
    m: &Model,
    kit: &Kit,
    seen: &BTreeMap<String, u64>,
    lifted: &Path,
) -> Result<Local> {
    let bundle = gp_look::bundle(m, lifted).map_err(anyhow::Error::msg)?;
    let spec = gp_interp::compile::compile(m, &bundle.assets).map_err(anyhow::Error::msg)?;
    let art = BoardArt::load(m, &spec, lifted)
        .map_err(anyhow::Error::msg)?
        .ok_or_else(|| anyhow!("the model names no board art"))?;
    let level = (0..spec.levels.len())
        .find(|&l| art.sprite_rgba(l, 0, 0).is_some())
        .ok_or_else(|| anyhow!("no level of the model is drawn by the board"))?;
    let ids = crate::theme_kit::names_of(m);
    let slot_of: BTreeMap<&str, String> = m
        .entities
        .iter()
        .filter(|(_, e)| e.core.board_sprite.is_some())
        .map(|(n, e)| (n.as_str(), entity_id(n, &e.core.role, &ids)))
        .collect();
    let mut local = Local {
        game: kit.game.clone(),
        ..Local::default()
    };
    for name in seen.keys() {
        // A code's name in one colour bank (`NAME@BANK`) is taken with the
        // code's own name, below.
        if gp_look::board::split_banked(name).is_some() {
            continue;
        }
        let Some((entity, code)) = name
            .strip_prefix("sprite-")
            .and_then(|r| r.rsplit_once('-'))
        else {
            continue;
        };
        let (Some(slot), Some(c)) = (slot_of.get(entity), code_of(code)) else {
            continue;
        };
        // A code seen in more than one colour bank has a frame a bank
        // (`1e@0`, `1e@2`), each its own picture; else the code's frame.
        let banks = crate::theme_board::banks_seen(seen.keys(), name);
        let frames: Vec<(String, String)> = if banks.len() > 1 {
            banks
                .iter()
                .map(|b| {
                    (
                        banked_frame(c, Some(*b)),
                        gp_look::board::banked_sprite_name(entity, c, *b),
                    )
                })
                .collect()
        } else {
            vec![(frame_of(c), name.clone())]
        };
        // Its visible body and outline, the same in every bank (the solid
        // pixels are the code's), by the code's name and each banked one.
        if let Some(px) = art.sprite_rgba(level, c, 0) {
            let tones: Vec<u8> = px.iter().map(|p| u8::from(p[3] > 0)).collect();
            let body = crate::theme_geometry::body_of(&tones, SPRITE_SIZE[0]);
            let shape = crate::theme_geometry::shape_of(&tones, SPRITE_SIZE[0]);
            let pictures = std::iter::once(name).chain(frames.iter().map(|(_, p)| p));
            for p in pictures {
                if let Some(b) = body {
                    local.board_bodies.insert(p.clone(), b);
                }
                if let Some(s) = &shape {
                    local.board_shapes.insert(p.clone(), s.clone());
                }
            }
        }
        for (frame, _) in frames {
            local
                .board_frames
                .entry(slot.clone())
                .or_default()
                .push(frame);
        }
    }
    for v in local.board_frames.values_mut() {
        v.sort_by_key(|f| (code_of(f), bank_of_frame(f)));
        v.dedup();
    }
    // Each code's pose from the model's poses (feature
    // `sprite.board.poses`), the codes they name that no play showed, and
    // the codes shown that none names, for each body that declares poses.
    for (entity, named) in poses_of(m, lifted)? {
        let Some(slot) = slot_of.get(entity.as_str()) else {
            continue;
        };
        let shown: BTreeSet<u16> = local
            .board_frames
            .get(slot)
            .into_iter()
            .flatten()
            .filter_map(|f| code_of(f))
            .collect();
        let unshown: Vec<String> = named
            .keys()
            .filter(|c| !shown.contains(c))
            .map(|c| frame_of(*c))
            .collect();
        let unnamed: Vec<String> = shown
            .iter()
            .filter(|c| !named.contains_key(c))
            .map(|c| frame_of(*c))
            .collect();
        if !unshown.is_empty() {
            local.board_unshown.insert(slot.clone(), unshown);
        }
        if !unnamed.is_empty() {
            local.board_unnamed.insert(slot.clone(), unnamed);
        }
        // By frame: a code's poses are each of its banked frames' too.
        let mut by_frame: BTreeMap<String, Vec<PoseOf>> = BTreeMap::new();
        for f in local.board_frames.get(slot).into_iter().flatten() {
            if bank_of_frame(f).is_some()
                && let Some(p) = code_of(f).and_then(|c| named.get(&c))
            {
                by_frame.insert(f.clone(), p.clone());
            }
        }
        by_frame.extend(named.into_iter().map(|(c, p)| (frame_of(c), p)));
        local.board_poses.insert(slot.clone(), by_frame);
    }
    local.board_figures = figures_by_bank(figures_of(m, lifted)?, seen);
    local.board_cycles = cycles_of(m, lifted)?;
    // Each screen's pieces (docs/theme-kit.md, "A room's pieces"), from the
    // person's own lift.
    for a in kit.art.iter().filter(|a| a.kind == SCREEN) {
        let Some(screen) = a.id.strip_prefix("screen.") else {
            continue;
        };
        if let Some(cells) = art.screen_cells(screen) {
            let pieces = pieces_in(&cells);
            if !pieces.is_empty() {
                local.board_pieces.insert(a.id.clone(), pieces);
            }
        }
    }
    // The letters the texts write and the counters' letter slots: the
    // `letters` slot's frames on this lift.
    local.board_letters = art
        .names()
        .into_iter()
        .filter_map(|(n, _)| n.strip_prefix(LETTER).map(str::to_owned))
        .collect();
    Ok(local)
}

/// Two cells' tiles are of one family when they are in one colour bank and
/// their codes are fewer than this apart: a board keeps a thing's tiles
/// together in its tile set, so a counter's, a door's or a sign's cells
/// are codes near each other and the floor's beside them are others.
pub(crate) const FAMILY_SPAN: u16 = 16;

/// A piece of a room: a group of a screen's cells, side by side or one
/// above the other, whose tiles are of one family, drawn as one picture the
/// way a body's code is. Groups with the same tiles at the same places are
/// one piece, and so is a group that is another drawn mirrored left to
/// right (its tiles flipped and its columns the other way round).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Piece {
    /// Its number in the room, from 1, in the order of its first place
    /// (rows top to bottom, each left to right): the key of its words in
    /// `[art.pieces]`.
    pub piece: String,
    /// Its size in cells (16 by 16 pixels of the board's picture each).
    pub size: [u32; 2],
    /// Each place the room draws it.
    pub places: Vec<PiecePlace>,
}

/// A place a room draws a piece: its box in the screen's cells, `[c0, r0,
/// c1, r1]` (the right and bottom past it), and whether it is drawn there
/// mirrored left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PiecePlace {
    pub cells: [u32; 4],
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirrored: bool,
}

/// A cell as a piece's shape holds it: its tile, colour bank and flips.
type ShapeCell = (u16, u8, [bool; 2]);

/// A screen's pieces: every group of neighbouring cells (side by side or
/// one above the other) whose tiles are of one family ([`FAMILY_SPAN`]),
/// leaving out the cells whose tile draws one colour only (the room's
/// ground), each group a place of the piece its shape is.
pub(crate) fn pieces_in(cells: &gp_present::art::room::Cells) -> Vec<Piece> {
    let (cols, rows) = (cells.cols, cells.rows);
    let flat = |c: &gp_present::art::room::Cell| c.colors.windows(2).all(|w| w[0] == w[1]);
    let at = |x: usize, y: usize| &cells.cells[y * cols + x];
    let mut group = vec![usize::MAX; cols * rows];
    let mut out: Vec<(Piece, Vec<Option<ShapeCell>>)> = Vec::new();
    for start in 0..(cols * rows).min(cells.cells.len()) {
        if group[start] != usize::MAX || flat(&cells.cells[start]) {
            continue;
        }
        // The group: the cells reached from this one through neighbours of
        // its family.
        group[start] = start;
        let mut todo = vec![start];
        let mut members = Vec::new();
        while let Some(i) = todo.pop() {
            members.push(i);
            let (x, y) = (i % cols, i / cols);
            let here = at(x, y);
            let near = [
                (x > 0).then(|| i - 1),
                (x + 1 < cols).then(|| i + 1),
                (y > 0).then(|| i - cols),
                (y + 1 < rows).then(|| i + cols),
            ];
            for j in near.into_iter().flatten() {
                let c = &cells.cells[j];
                if group[j] == usize::MAX
                    && !flat(c)
                    && c.bank == here.bank
                    && c.tile.abs_diff(here.tile) < FAMILY_SPAN
                {
                    group[j] = start;
                    todo.push(j);
                }
            }
        }
        let x0 = members.iter().map(|i| i % cols).min().unwrap_or(0);
        let x1 = members.iter().map(|i| i % cols).max().unwrap_or(0) + 1;
        let y0 = members.iter().map(|i| i / cols).min().unwrap_or(0);
        let y1 = members.iter().map(|i| i / cols).max().unwrap_or(0) + 1;
        let (w, h) = (x1 - x0, y1 - y0);
        let shape: Vec<Option<ShapeCell>> = (0..w * h)
            .map(|k| {
                let i = (y0 + k / w) * cols + x0 + k % w;
                (group[i] == start).then(|| {
                    let c = &cells.cells[i];
                    (c.tile, c.bank, c.flip)
                })
            })
            .collect();
        let mirror: Vec<Option<ShapeCell>> = (0..w * h)
            .map(|k| shape[(k / w) * w + (w - 1 - k % w)].map(|(t, b, f)| (t, b, [!f[0], f[1]])))
            .collect();
        let size = [w as u32, h as u32];
        let place = |mirrored| PiecePlace {
            cells: [x0 as u32, y0 as u32, x1 as u32, y1 as u32],
            mirrored,
        };
        if let Some((p, _)) = out.iter_mut().find(|(p, s)| p.size == size && *s == shape) {
            p.places.push(place(false));
        } else if let Some((p, _)) = out.iter_mut().find(|(p, s)| p.size == size && *s == mirror) {
            p.places.push(place(true));
        } else {
            let piece = (out.len() + 1).to_string();
            out.push((
                Piece {
                    piece,
                    size,
                    places: vec![place(false)],
                },
                shape,
            ));
        }
    }
    out.into_iter().map(|(p, _)| p).collect()
}

/// The pieces of the local part that the words file gives no words in its
/// screen's `[art.pieces]`: a line each, for `gp theme kit` to warn of,
/// since a sheet can't ask for a piece it can't describe.
pub(crate) fn pieces_without_words(
    local: &Local,
    words: Option<&crate::theme_words::Words>,
) -> Vec<String> {
    let mut out = Vec::new();
    for (slot, pieces) in &local.board_pieces {
        let named = words
            .and_then(|w| w.art.iter().find(|a| &a.id == slot))
            .map(|a| &a.pieces);
        for p in pieces {
            if named
                .and_then(|n| n.get(&p.piece))
                .is_some_and(|t| !t.trim().is_empty())
            {
                continue;
            }
            let mirrored = p.places.iter().filter(|q| q.mirrored).count();
            let [c0, r0, ..] = p.places[0].cells;
            out.push(format!(
                "{slot} piece {}, {} by {} cells, drawn {} times ({mirrored} mirrored), first at column {c0} row {r0}, has no words: give it a line in that slot's [art.pieces] in words.toml (\"{}\" = \"...\")",
                p.piece,
                p.size[0],
                p.size[1],
                p.places.len(),
                p.piece
            ));
        }
    }
    out
}

/// Each figure as the plays showed it in colour banks (names.toml's
/// `[seen]`, `seen`): a figure whose first part's code was seen in more
/// than one bank is one figure a bank, its group saying the bank
/// (`bank 2`), each part (and each flipped pose's part) by its picture in
/// that bank where its code was seen in it, else by the code's own; any
/// other figure as it is (row board-picture-by-colour-bank).
pub(crate) fn figures_by_bank(
    figures: BTreeMap<String, Vec<FigureOf>>,
    seen: &BTreeMap<String, u64>,
) -> BTreeMap<String, Vec<FigureOf>> {
    let in_bank = |p: &FigurePart, b: u8| -> FigurePart {
        let banked = format!("{}@{b}", p.picture);
        FigurePart {
            picture: if seen.contains_key(&banked) {
                banked
            } else {
                p.picture.clone()
            },
            at: p.at,
            flip: p.flip,
        }
    };
    figures
        .into_iter()
        .map(|(slot, list)| {
            let mut out = Vec::new();
            for f in list {
                let banks = f
                    .parts
                    .first()
                    .map(|p| crate::theme_board::banks_seen(seen.keys(), &p.picture))
                    .unwrap_or_default();
                if banks.len() < 2 {
                    out.push(f);
                    continue;
                }
                for b in banks {
                    out.push(FigureOf {
                        pose: f.pose.clone(),
                        group: if f.group.is_empty() {
                            format!("bank {b}")
                        } else {
                            format!("{}, bank {b}", f.group)
                        },
                        size: f.size,
                        parts: f.parts.iter().map(|p| in_bank(p, b)).collect(),
                        mirrored: f.mirrored.iter().map(|p| in_bank(p, b)).collect(),
                        together: f.together,
                    });
                }
            }
            (slot, out)
        })
        .collect()
}

/// One of the board's colour cycles, as the local part lists it: the
/// level whose look names it, where its list is in the lift, and its steps
/// in order.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Cycle {
    pub level: String,
    /// The `rows` slot, row and column the list starts at.
    pub slot: String,
    pub row: u32,
    pub column: u32,
    pub steps: Vec<CycleStep>,
}

/// A step of a colour cycle: the frames it waits, the colour slot it
/// writes and the colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CycleStep {
    pub frames: u32,
    pub slot: u32,
    pub colour: u32,
}

/// The steps of a list from byte `column` of `row`: three bytes a step,
/// up to a zero frames byte or the row's end (a step cut short by the
/// row's end isn't one).
fn steps_of(row: &[u32], column: u32) -> Vec<CycleStep> {
    row.get(column as usize..)
        .unwrap_or_default()
        .as_chunks::<3>()
        .0
        .iter()
        .take_while(|s| s[0] != 0)
        .map(|s| CycleStep {
            frames: s[0],
            slot: s[1],
            colour: s[2],
        })
        .collect()
}

/// Every colour cycle the model's levels' board looks name, in level
/// order, each list once (the first level naming it), read from the lift.
fn cycles_of(m: &Model, lifted: &Path) -> Result<Vec<Cycle>> {
    let mut rows: BTreeMap<&str, Vec<Vec<u32>>> = BTreeMap::new();
    let mut out: Vec<Cycle> = Vec::new();
    for (name, l) in &m.levels {
        let Some(b) = l.core.present.as_ref().and_then(|p| p.board.as_ref()) else {
            continue;
        };
        for c in &b.cycles {
            let s = &c.steps;
            if out
                .iter()
                .any(|o| (o.slot.as_str(), o.row, o.column) == (s.slot.as_str(), s.row, s.column))
            {
                continue;
            }
            if !rows.contains_key(s.slot.as_str()) {
                let r = crate::theme_kit::read_rows(lifted, m, &s.slot)?;
                rows.insert(s.slot.as_str(), r);
            }
            let row = rows[s.slot.as_str()].get(s.row as usize).ok_or_else(|| {
                anyhow!(
                    "levels.{name}.present.board.cycles: `{}` has no row {}",
                    s.slot,
                    s.row
                )
            })?;
            out.push(Cycle {
                level: name.clone(),
                slot: s.slot.clone(),
                row: s.row,
                column: s.column,
                steps: steps_of(row, s.column),
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A made-up arcade model: a hero whose picture a word gives, a
    /// coin fixed at code 0x14d (the ninth bit in its fixed flags), two
    /// screens, a score drawn as digits and lives as a tile.
    const MODEL: &str = r#"
[model]
schema = "0.4"
name = "cab"
title = "Cab"
view = "side"
frame_rate = "30"
systems = ["rules"]

[entities.player]
role = "player"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.player.board_sprite]
slot = "sprites"
picture = { word = 1, byte = 1 }

[entities.coin]
role = "collectible"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.coin.board_sprite]
slot = "sprites"
picture = { number = 0x4d }
flags = { number = 8 }

[levels.main]
size = [32, 30]
tile_size = 16

[levels.main.present.board]
palette = "colors"
tiles = "tiles"
screen = "stage"

[[levels.main.present.board.looks]]
when = [{ counter = "bar", cmp = "==", value = 1 }]
screen = "stage2"

[[levels.main.present.board.counters]]
counter = "score"
at = [2, 1]
digits = 4
tile = { slot = "codes" }
high = { slot = "codes", column = 1 }

[[levels.main.present.board.repeats]]
counter = "lives"
at = [8, 2]
most = 3
tile = { slot = "codes", column = 3 }
high = { slot = "codes", column = 1 }
"#;

    #[test]
    fn a_board_drawn_game_has_a_slot_for_each_entity_screen_and_counter() {
        let m = Model::parse(MODEL).unwrap();
        let kit = crate::theme_kit::kit_of(&m, "cab");
        let ids: Vec<(&str, &str, u32)> = kit
            .art
            .iter()
            .map(|a| (a.id.as_str(), a.kind.as_str(), a.frames))
            .collect();
        assert_eq!(
            ids,
            [
                ("entity.coin", SPRITE, 1),
                ("entity.player", SPRITE, 0),
                ("screen.stage", SCREEN, 1),
                ("screen.stage2", SCREEN, 1),
                ("digits.score", COUNTER, 10),
                ("tile.lives", COUNTER, 1),
                (LETTERS, COUNTER, 36),
            ]
        );
        let coin = &kit.art[0];
        assert_eq!(coin.frame_names, ["14d"]);
        assert_eq!(coin.size, [32, 32]);
        assert_eq!(kit.art[2].size, [512, 480]);
        assert_eq!(kit.art[4].size, [16, 16]);
        // Each frame's picture name, as a theme's rules draw it.
        let names: Vec<String> = kit
            .art
            .iter()
            .flat_map(|a| a.frame_names.iter().filter_map(|f| picture(&m, a, f)))
            .collect();
        assert_eq!(
            names
                .iter()
                .filter(|n| n.starts_with("counter-score-"))
                .count(),
            10
        );
        for n in ["sprite-coin-14d", "stage", "stage2", "counter-lives"] {
            assert!(names.iter().any(|x| x == n), "{n} in {names:?}");
        }
        // The board's own names hold every one of them.
        assert!(
            kit.art.iter().all(|a| a.geometry.is_none()),
            "the board's slots have no tile geometry"
        );
        // The slot fingerprint holds them, so a kit with them differs.
        let without = crate::theme_kit::slot_lines([512, 480], &[], &[], false);
        assert_ne!(
            gp_package::slots_digest(&without),
            kit.slots,
            "the board's slots are in the fingerprint"
        );
    }

    /// theme-steps-in-order, for a game drawn by its board: `gp theme kit`
    /// writes nothing until `gp theme look sheet` has written names.toml,
    /// and `gp theme sheet` writes nothing until the kit and then its
    /// local part are there. Each refusal names the command that makes
    /// what is missing.
    #[test]
    fn a_board_drawn_kit_and_sheet_wait_for_the_step_before() {
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("cab");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join(gp_model::MODEL_FILE), MODEL).unwrap();
        std::fs::write(game.join("template.toml"), "[template]\nid = \"cab\"\n").unwrap();
        let home = tempfile::tempdir().unwrap();
        let paths = gp_evidence::Paths {
            home: home.path().to_owned(),
            store: home.path().join("store"),
            roms: home.path().join("roms"),
        };
        let kit_file = game.join("themes/kit").join(crate::theme_kit::KIT_FILE);
        let Err(e) = crate::theme_kit::kit(
            &game,
            None,
            None,
            None,
            &paths,
            &mut crate::theme::RunRecorder,
        ) else {
            panic!("a kit with no names.toml was written");
        };
        let e = format!("{e:#}");
        assert!(e.contains("names.toml"), "{e}");
        assert!(
            e.contains(&format!("gp theme look sheet --game {}", game.display())),
            "{e}"
        );
        assert!(!kit_file.exists(), "no kit is written");

        let out = tempfile::tempdir().unwrap();
        let refused = |what: &str| {
            let e = match crate::theme_sheet::sheet_cmd(
                &game,
                None,
                out.path(),
                "CAB",
                true,
                false,
                &paths,
            ) {
                Ok(o) => panic!("{what}: the sheets were written: {}", o.text),
                Err(e) => format!("{e:#}"),
            };
            assert!(
                !out.path().join(crate::theme_sheet::SHEETS_FILE).exists(),
                "{what}: nothing is written"
            );
            e
        };
        let e = refused("no kit");
        assert!(e.contains("has no theme kit"), "{e}");
        assert!(
            e.contains(&format!("gp theme kit {}", game.display())),
            "{e}"
        );

        // The kit as the command writes it, the local part still to make.
        let m = Model::parse(MODEL).unwrap();
        let (kit, _) = crate::theme_kit::kit_for(&m, "cab", &game).unwrap();
        std::fs::create_dir_all(kit_file.parent().unwrap()).unwrap();
        std::fs::write(&kit_file, crate::theme_kit::kit_text(&kit)).unwrap();
        let e = refused("no local part");
        assert!(e.contains("local.json"), "{e}");
        assert!(
            e.contains(&format!("gp theme kit {}", game.display())),
            "{e}"
        );

        // With the local part the sheets are written.
        let ldir = crate::theme_kit::local_dir(&paths, "cab");
        std::fs::create_dir_all(&ldir).unwrap();
        let local = Local {
            board_frames: [("entity.player".to_owned(), vec!["4e".to_owned()])].into(),
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();
        crate::theme_sheet::sheet_cmd(&game, None, out.path(), "CAB", true, false, &paths).unwrap();
        assert!(out.path().join(crate::theme_sheet::SHEETS_FILE).is_file());
    }

    #[test]
    fn the_local_part_adds_the_codes_the_romset_showed() {
        let m = Model::parse(MODEL).unwrap();
        let mut kit = crate::theme_kit::kit_of(&m, "cab");
        let local = Local {
            board_frames: [(
                "entity.player".to_owned(),
                vec!["4e".to_owned(), "12".to_owned()],
            )]
            .into(),
            ..Local::default()
        };
        add_seen(&mut kit, &local);
        let p = kit.art.iter().find(|a| a.id == "entity.player").unwrap();
        assert_eq!(p.frame_names, ["12", "4e"]);
        assert_eq!(p.frames, 2);
        assert_eq!(picture(&m, p, "4e").as_deref(), Some("sprite-player-4e"));
        // A code the model fixes stays when the plays didn't show it.
        let mk = kit.art.iter().find(|a| a.id == "entity.coin").unwrap();
        assert_eq!(mk.frame_names, ["14d"]);
    }

    /// The row bank-from-the-character's measure: a character's colour
    /// bank is its `[[art.cast]]` member's `bank`, else the bank its
    /// frames (those whose pose words start with its name) show in most,
    /// numbered as names.toml's flags give it (their low two bits); `gp
    /// theme fit --character` finds the character by name, takes that bank
    /// unless --bank gives one, and fits only its cells.
    #[test]
    fn a_characters_cells_are_fitted_in_its_own_bank() {
        let m = Model::parse(MODEL).unwrap();
        let d = tempfile::tempdir().unwrap();
        let kd = d.path().join("themes").join("kit");
        std::fs::create_dir_all(&kd).unwrap();
        let words = |cast: &str| {
            std::fs::write(
                kd.join(crate::theme_words::WORDS_FILE),
                format!(
                    "format = \"0.1.0\"\n\n[[art]]\nid = \"entity.player\"\nlabel = \"rider\"\n{cast}\n[art.frames]\n\"4e\" = \"first rider, walking\"\n\"12\" = \"first rider, waving\"\n\"13\" = \"second rider, waving\"\n\"14\" = \"second rider, walking\"\n"
                ),
            )
            .unwrap();
        };
        words(
            "[[art.cast]]\nname = \"first rider\"\nlook = \"a tall rider\"\n\n[[art.cast]]\nname = \"second rider\"\nlook = \"a short rider\"\nbank = 2\n",
        );
        // names.toml's [most]: each sprite's level and flags in the frames
        // it showed in most; the bank is the flags' low two bits.
        let banks = crate::theme_board::banks_of(
            "[seen]\n\"sprite-player-4e\" = 9\n\n[most]\n\"sprite-player-4e\" = [0, 19]\n\"sprite-player-12\" = [1, 3]\n\"sprite-player-13\" = [0, 16]\n\"sprite-player-14\" = [0, 16]\n\"stage\" = [0, 0]\n",
        );
        assert_eq!(
            banks
                .iter()
                .map(|(n, b)| (n.as_str(), *b))
                .collect::<Vec<_>>(),
            [
                ("sprite-player-12", 3),
                ("sprite-player-13", 0),
                ("sprite-player-14", 0),
                ("sprite-player-4e", 3),
            ]
        );
        assert_eq!(
            crate::theme_board::banks_of("[first]\n\"sprite-player-4e\" = [0, 2]\n")["sprite-player-4e"],
            2,
            "a sheet written before [most] has [first]"
        );
        let local = Local {
            board_frames: [(
                "entity.player".to_owned(),
                ["4e", "12", "13", "14"].map(str::to_owned).to_vec(),
            )]
            .into(),
            board_banks: banks,
            ..Local::default()
        };
        let (kit, problems) =
            crate::theme_kit::kit_with_local(&m, "cab", d.path(), Some(&local)).unwrap();
        assert!(problems.is_empty(), "{problems:?}");
        let p = kit.art.iter().find(|a| a.id == "entity.player").unwrap();
        // The first rider's frames show in bank 3; the second says 2,
        // though its frames show in 0.
        assert_eq!(cast_bank(&m, p, 0, Some(&local)), Some((3, BankFrom::Most)));
        assert_eq!(cast_bank(&m, p, 1, Some(&local)), Some((2, BankFrom::Said)));
        assert_eq!(
            cast_bank(&m, p, 0, None),
            None,
            "no local kit, no words: no bank"
        );

        let first = CharacterFit::find(&m, &kit, Some(&local), "First Rider", None).unwrap();
        assert_eq!(
            (
                first.slot.as_str(),
                first.member,
                first.name.as_str(),
                first.bank,
                first.from
            ),
            ("entity.player", 0, "first rider", 3, BankFrom::Most)
        );
        let second = CharacterFit::find(&m, &kit, Some(&local), "second rider", None).unwrap();
        assert_eq!((second.bank, second.from), (2, BankFrom::Said));
        let given = CharacterFit::find(&m, &kit, Some(&local), "first rider", Some(1)).unwrap();
        assert_eq!((given.bank, given.from), (1, BankFrom::Given));
        let err = CharacterFit::find(&m, &kit, Some(&local), "third rider", None)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("`first rider`") && err.contains("`second rider`"),
            "{err}"
        );
        let err = CharacterFit::find(&m, &kit, None, "first rider", None)
            .unwrap_err()
            .to_string();
        assert!(err.contains("bank = N") && err.contains("--bank"), "{err}");

        // Fit takes only the character's cells: its slot's, whose pose
        // words start with its name.
        let cell = |slot: &str, pose: &str| -> crate::theme_sheet::SheetCell {
            serde_json::from_value(serde_json::json!({
                "cell": "A01", "slot": slot, "label": "rider", "frames": [0],
                "frame_names": ["4e"], "rect": [0, 0, 64, 64], "body": [0, 0, 64, 64],
                "size": [32, 32], "anchor": "", "baseline": 64, "pose": pose,
            }))
            .unwrap()
        };
        assert!(first.holds(&kit, &cell("entity.player", "first rider, walking")));
        assert!(!first.holds(&kit, &cell("entity.player", "second rider, waving")));
        assert!(!first.holds(&kit, &cell("entity.coin", "first rider, walking")));
        assert!(second.holds(&kit, &cell("entity.player", "second rider, walking")));

        // A bank past 3 is refused in the words.
        words("[[art.cast]]\nname = \"first rider\"\nlook = \"a tall rider\"\nbank = 5\n");
        let (_, problems) =
            crate::theme_kit::kit_with_local(&m, "cab", d.path(), Some(&local)).unwrap();
        assert!(
            problems
                .iter()
                .any(|p| p.contains("bank 5") && p.contains("0 to 3")),
            "{problems:?}"
        );
    }

    /// The row bank-from-the-character: `gp theme fit --large --character
    /// NAME` with no --bank fits the character's cell under the bank its
    /// `[[art.cast]]` says, each picture named `NAME@BANK` as --bank names
    /// it, never the plain name the other characters are drawn by.
    #[test]
    fn a_characters_fit_writes_its_pictures_in_its_bank() {
        use crate::theme_sheet::{Manifest, SHEETS_FILE};
        // banked_guest_fit's made-up board, its player's cell now the
        // rider's, a character the words put in bank 3.
        let (d, _, _) = banked_guest_fit("", None);
        let game = d.path().join("cab");
        let kd = game.join("themes").join("kit");
        std::fs::create_dir_all(&kd).unwrap();
        std::fs::write(
            kd.join(crate::theme_words::WORDS_FILE),
            "format = \"0.1.0\"\n\n[[art]]\nid = \"entity.player\"\nlabel = \"rider\"\n\n[[art.cast]]\nname = \"rider\"\nlook = \"a tall rider\"\nbank = 3\n\n[art.frames]\n\"02\" = \"rider, waving\"\n",
        )
        .unwrap();
        let sheets = d.path().join("sheets");
        let mut manifest = Manifest::load(&sheets).unwrap();
        manifest.sheets[0].cells[0].pose = "rider, waving".into();
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        let out = d.path().join("rider-out");
        std::fs::create_dir_all(out.join("theme")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
        let art_path = out.join("theme/art.txt");
        std::fs::write(&art_path, "gp-art 1\n").unwrap();
        let paths = crate::test_paths(&d.path().join("home"));
        crate::theme_fit_large::fit_large(
            &game,
            &sheets,
            &out,
            Some(1),
            None,
            crate::theme_fit_large::FitBy::default(),
            None,
            &[],
            None,
            Some("rider"),
            None,
            &paths,
        )
        .unwrap_or_else(|e| panic!("the fit: {e:#}"));
        let art = std::fs::read_to_string(&art_path).unwrap();
        let rider = banked_pic(&art, &out, "sprite-player-02@3");
        assert!(rider.get(20, 20)[3] >= 128, "the rider has no body");
        assert!(
            !art.lines().any(|l| l.starts_with("pic sprite-player-02 ")),
            "the rider was written under the plain name:\n{art}"
        );
    }

    /// kit-letter-slots: the kit lists the game's letters, A to Z and 0 to
    /// 9 from the model, the letters the person's lift writes from the
    /// local part; each frame is the picture `letter-FRAME`, which draws the
    /// texts and, unless the theme names their own, the counters' digits.
    #[test]
    fn the_kit_lists_the_games_letters() {
        let m = Model::parse(MODEL).unwrap();
        let mut kit = crate::theme_kit::kit_of(&m, "cab");
        let a = kit.art.iter().find(|a| a.id == LETTERS).unwrap();
        assert_eq!(a.frame_names.first().map(String::as_str), Some("A"));
        assert_eq!(a.frame_names.last().map(String::as_str), Some("9"));
        assert_eq!(a.poses[0], "the letter A");
        assert_eq!(picture(&m, a, "A").as_deref(), Some("letter-A"));
        let local = Local {
            board_letters: vec!["H".into(), "7".into(), "x02e".into()],
            ..Local::default()
        };
        add_seen(&mut kit, &local);
        let a = kit.art.iter().find(|a| a.id == LETTERS).unwrap();
        assert_eq!(a.frame_names, ["H", "7", "x02e"]);
        assert_eq!(a.frames, 3);
        assert_eq!(
            a.poses,
            ["the letter H", "the digit 7", "the mark of tile 02e"]
        );
        assert_eq!(picture(&m, a, "x02e").as_deref(), Some("letter-x02e"));
        let d = kit.art.iter().find(|a| a.id == "digits.score").unwrap();
        assert!(
            d.description.contains("drawn with the theme's letters"),
            "{}",
            d.description
        );
    }

    #[test]
    fn a_board_sprites_pose_words_go_by_code() {
        let m = Model::parse(MODEL).unwrap();
        let d = tempfile::tempdir().unwrap();
        let kd = d.path().join("themes").join("kit");
        std::fs::create_dir_all(&kd).unwrap();
        let words = |art: &str| {
            std::fs::write(
                kd.join(crate::theme_words::WORDS_FILE),
                format!("format = \"0.1.0\"\ndeny = [\"taxi\"]\n\n[[art]]\nid = \"entity.player\"\nlabel = \"driver\"\n{art}"),
            )
            .unwrap();
        };
        words(
            "[art.frames]\n\"4e\" = \"turning the wheel\"\n\"12\" = \"waving\"\n\"77\" = \"a taxi horn\"\n",
        );
        let local = Local {
            board_frames: [("entity.player".to_owned(), vec!["4e".to_owned()])].into(),
            ..Local::default()
        };
        let (kit, problems) =
            crate::theme_kit::kit_with_local(&m, "cab", d.path(), Some(&local)).unwrap();
        let p = kit.art.iter().find(|a| a.id == "entity.player").unwrap();
        assert_eq!(p.poses, ["turning the wheel"]);
        // A code this romset didn't show keeps to the denied words too.
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(problems[0].contains("frame 77"), "{problems:?}");
        // Poses in order are refused: the codes are the romset's.
        words("poses = [\"standing\", \"walking\"]\n");
        let (_, problems) =
            crate::theme_kit::kit_with_local(&m, "cab", d.path(), Some(&local)).unwrap();
        assert!(
            problems.iter().any(|p| p.contains("[art.frames]")),
            "{problems:?}"
        );
    }

    /// A made-up arcade lift for the local part: 1024 blank tiles but tile
    /// 1, four sprites of one value each, a screen of tile 1, a palette
    /// whose entry n is n, and `lights`, two rows of colour-cycle steps
    /// (frames to wait, colour slot, colour), each list ending at a zero
    /// byte. No game's bytes.
    fn board_lift(dir: &Path) {
        let map = "schema = 1\nplatform = \"arcade\"\nsource = \"cab\"\nsets = [\"cab\"]\n\n\
                   [[asset]]\nname = \"tiles\"\nformat = \"mcr-tiles\"\nregion = \"gfx1\"\ncount = 1024\nper_row = 32\n\n\
                   [[asset]]\nname = \"sprites\"\nformat = \"mcr-sprites\"\nregion = \"gfx2\"\ncount = 4\nper_row = 4\n\n\
                   [[asset]]\nname = \"stage\"\nformat = \"mcr-screen\"\nregion = \"maincpu\"\noffset = 0\n\n\
                   [[asset]]\nname = \"colors\"\nformat = \"mcr-palette\"\nregion = \"maincpu\"\noffset = 0\n\n\
                   [[asset]]\nname = \"lights\"\nformat = \"byte-rows\"\nregion = \"maincpu\"\noffset = 0\ncount = 2\nwidth = 10\n";
        std::fs::write(dir.join("assets.toml"), map).unwrap();
        let png = |w: u32, h: u32, px: &[u8]| {
            let mut out = Vec::new();
            let mut e = png::Encoder::new(&mut out, w, h);
            e.set_color(png::ColorType::Indexed);
            e.set_depth(png::BitDepth::Eight);
            e.set_palette((0..=255u8).flat_map(|i| [i; 3]).collect::<Vec<_>>());
            let mut wr = e.write_header().unwrap();
            wr.write_image_data(px).unwrap();
            wr.finish().unwrap();
            out
        };
        let (tw, th) = (32 * 8, 32 * 8);
        let mut t = vec![0u8; (tw * th) as usize];
        for y in 0..8 {
            for x in 8..16 {
                t[y * tw as usize + x] = 5;
            }
        }
        std::fs::write(dir.join("tiles.png"), png(tw, th, &t)).unwrap();
        let (sw, sh) = (4 * 32, 32);
        let s: Vec<u8> = (0..sw * sh)
            .map(|i| [5, 3, 3, 2][(i % sw / 32) as usize])
            .collect();
        std::fs::write(dir.join("sprites.png"), png(sw, sh, &s)).unwrap();
        let row = vec!["0x1001"; 32].join(", ");
        let rows = vec![format!("[{row}]"); 30].join(",\n");
        std::fs::write(dir.join("stage.toml"), format!("rows = [{rows}]\n")).unwrap();
        let colors: Vec<String> = (0..64).map(|n| n.to_string()).collect();
        std::fs::write(
            dir.join("colors.toml"),
            format!("colors = [{}]\n", colors.join(", ")),
        )
        .unwrap();
        // Two lists: three steps, then one; the bytes after a list's zero
        // aren't its steps.
        std::fs::write(
            dir.join("lights.toml"),
            "rows = [[8, 33, 63, 4, 33, 7, 12, 34, 28, 0], [16, 48, 21, 0, 9, 9, 9, 0, 0, 0]]\n",
        )
        .unwrap();
    }

    /// The made-up board's model, its level's look naming the colour
    /// cycles (`cycles`) when `cycles` is given.
    pub(crate) fn board_model(cycles: &str) -> String {
        format!(
            r#"
[model]
schema = "0.4"
name = "cab"
title = "Cab"
description = "A made-up arcade game"
source = "cab"
view = "side"
frame_rate = "30"
systems = ["rules", "entity_states", "counters", "spawn", "platformer.player", "platformer.enemies", "platformer.contact", "exits", "camera"]
start_level = "main"

[model.extensions]
platformer = "0.4"

[input]
device = "arcade"

[input.actions]
left = "left"

[assets.tiles]
kind = "board-tiles"
role = "graphics"
[assets.tiles.from]
source = "cab"
asset = "tiles"

[assets.sprites]
kind = "board-sprites"
role = "graphics"
[assets.sprites.from]
source = "cab"
asset = "sprites"

[assets.stage]
kind = "board-screen"
role = "layout"
[assets.stage.from]
source = "cab"
asset = "stage"

[assets.colors]
kind = "board-palette"
role = "palettes"
[assets.colors.from]
source = "cab"
asset = "colors"

[assets.lights]
kind = "rows"
role = "palettes"
[assets.lights.from]
source = "cab"
asset = "lights"

[entities.player]
role = "player"
size = [16, 16]
hitbox = {{ x = 0, y = 0, w = 16, h = 16 }}

[entities.player.board_sprite]
slot = "sprites"
picture = {{ number = 2 }}

[levels.main]
description = "A screen"
empty = true
size = [32, 30]
tile_size = 16

[levels.main.present.board]
palette = "colors"
tiles = "tiles"
screen = "stage"
{cycles}
"#
        )
    }

    /// The row theme-kit-board-colour-cycles's measure: the local
    /// part of a board-drawn game's kit lists its board's colour cycles,
    /// each list's steps in order with the frames each waits, the colour
    /// slot it writes and the colour, read up to the list's zero byte, so a
    /// theme's flashes can keep the board's time with no script reading
    /// the ROM (a theme maker's script read three such lists of
    /// a game's space room). The model names them in
    /// `levels.*.present.board.cycles` (feature `level.board.cycles`).
    #[test]
    fn the_local_part_lists_the_boards_colour_cycles() {
        let d = tempfile::tempdir().unwrap();
        board_lift(d.path());
        // The made-up board's local part builds with no cycles named, and
        // lists none.
        let plain = Model::parse(&board_model("")).unwrap();
        let kit = crate::theme_kit::kit_of(&plain, "cab");
        let local = local_of(&plain, &kit, &BTreeMap::new(), d.path()).unwrap();
        let json = serde_json::to_value(&local).unwrap();
        assert!(
            json.get("board_cycles")
                .is_none_or(|c| c.as_array().is_some_and(Vec::is_empty)),
            "{json}"
        );
        // Its look names two lists of steps, each a row of `lights`.
        let m = Model::parse(&board_model(
            r#"cycles = [{ steps = { slot = "lights", row = 0 } }, { steps = { slot = "lights", row = 1 } }]"#,
        ))
        .unwrap_or_else(|e| panic!("the model can't name a board's colour cycles: {e}"));
        let kit = crate::theme_kit::kit_of(&m, "cab");
        let local = local_of(&m, &kit, &BTreeMap::new(), d.path()).unwrap();
        let json = serde_json::to_value(&local).unwrap();
        let lists = json
            .get("board_cycles")
            .and_then(|c| c.as_array())
            .unwrap_or_else(|| panic!("the local part lists no board_cycles: {json}"));
        let steps: Vec<Vec<[u64; 3]>> = lists
            .iter()
            .map(|l| {
                l["steps"]
                    .as_array()
                    .unwrap_or_else(|| panic!("a cycle with no steps: {l}"))
                    .iter()
                    .map(|s| {
                        ["frames", "slot", "colour"]
                            .map(|k| s[k].as_u64().unwrap_or_else(|| panic!("a step's {k}: {s}")))
                    })
                    .collect()
            })
            .collect();
        assert_eq!(
            steps,
            [
                vec![[8, 33, 63], [4, 33, 7], [12, 34, 28]],
                vec![[16, 48, 21]],
            ],
            "{json}"
        );
    }

    /// The row theme-kit-poses-by-code-from-model's measure: a made-up
    /// model that declares poses for a body (`board_sprite.poses`, each a
    /// column of a `rows` table, its rows grouped, a code and the one
    /// beside it) gives each code its pose name and group in the kit's
    /// local part, read on the person's own lift, lists the codes the
    /// poses name that no play showed and the codes shown that no pose
    /// names, and gives the kit's slot each shown code's pose words.
    #[test]
    fn the_local_part_names_each_code_by_its_pose() {
        let d = tempfile::tempdir().unwrap();
        board_lift(d.path());
        // `lights` rows: [8, 33, 63, ...] and [16, 48, 21, ...]. Walking
        // is byte 0 of each row and the code after it, a room a row;
        // drinking is byte 2 of row 1 alone.
        let m = Model::parse(&board_model("").replace(
            "picture = { number = 2 }",
            "picture = { number = 2 }\nposes = [{ name = \"walking\", rows = \"lights\", toggle = 1, groups = [{ name = \"room\" }] }, { name = \"drinking\", rows = \"lights\", column = 2, row = 1 }]",
        ))
        .unwrap_or_else(|e| panic!("the model can't declare a body's poses: {e}"));
        let kit = crate::theme_kit::kit_of(&m, "cab");
        // The plays showed 08 and 10, which poses name, and 02, which none
        // does.
        let seen: BTreeMap<String, u64> =
            ["sprite-player-08", "sprite-player-10", "sprite-player-02"]
                .into_iter()
                .map(|n| (n.to_owned(), 1))
                .collect();
        let local = local_of(&m, &kit, &seen, d.path()).unwrap();
        let json = serde_json::to_value(&local).unwrap();
        let poses = json
            .get("board_poses")
            .and_then(|p| p.get("entity.player"))
            .and_then(|p| p.as_object())
            .unwrap_or_else(|| panic!("the local part names no poses: {json}"));
        let by_code: Vec<(String, String, String)> = poses
            .iter()
            .flat_map(|(code, of)| {
                of.as_array().unwrap().iter().map(move |p| {
                    (
                        code.clone(),
                        p["pose"].as_str().unwrap_or_default().to_owned(),
                        p.get("group")
                            .and_then(|g| g.as_str())
                            .unwrap_or_default()
                            .to_owned(),
                    )
                })
            })
            .collect();
        let want = [
            ("08", "walking", "room 1"),
            ("09", "walking", "room 1"),
            ("10", "walking", "room 2"),
            ("11", "walking", "room 2"),
            ("15", "drinking", ""),
        ]
        .map(|(c, p, g)| (c.to_owned(), p.to_owned(), g.to_owned()));
        assert_eq!(by_code, want, "{json}");
        assert_eq!(
            json["board_unshown"]["entity.player"],
            serde_json::json!(["09", "11", "15"]),
            "{json}"
        );
        assert_eq!(
            json["board_unnamed"]["entity.player"],
            serde_json::json!(["02"]),
            "{json}"
        );
        // The kit's slot gives each shown code its pose words.
        let (kit, _) = crate::theme_kit::kit_with_local(&m, "cab", d.path(), Some(&local)).unwrap();
        let p = kit.art.iter().find(|a| a.id == "entity.player").unwrap();
        assert_eq!(p.frame_names, ["02", "08", "10"]);
        assert_eq!(p.poses, ["", "walking", "walking"]);
        // A pose's row the table hasn't is refused, naming the pose.
        let bad = Model::parse(&board_model("").replace(
            "picture = { number = 2 }",
            "picture = { number = 2 }\nposes = [{ name = \"waving\", rows = \"lights\", row = 5 }]",
        ))
        .unwrap();
        let err = local_of(&bad, &kit, &seen, d.path())
            .unwrap_err()
            .to_string();
        assert!(err.contains("poses[0]") && err.contains("row 5"), "{err}");
    }

    /// The row kit-screen-slot-asks-for-one-picture's measure: a board
    /// screen's kit slot asks for the room's pieces laid by `#+ room`, not
    /// one picture of the screen, and `gp theme fit --large` on sheets with
    /// a cell and a whole picture for a screen fits the sprite beside them
    /// and writes no `pic` line for the screen, naming `#+ room` for each.
    #[test]
    fn a_board_screen_is_built_from_pieces_and_never_fitted_whole() {
        use crate::theme_sheet::{
            Manifest, PictureJob, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell,
        };
        let m = Model::parse(&board_model("")).unwrap();
        let kit = crate::theme_kit::kit_of(&m, "cab");
        let screen = kit.art.iter().find(|a| a.id == "screen.stage").unwrap();
        assert!(
            !screen.timing.starts_with("one picture") && screen.timing.contains("#+ room stage"),
            "{}",
            screen.timing
        );
        assert!(
            screen.description.contains("pieces") && !screen.description.contains("a whole screen"),
            "{}",
            screen.description
        );
        // Its one frame stays, so a theme made before keeps its kit.
        assert_eq!((screen.frames, screen.size), (1, SCREEN_SIZE));

        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("cab");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join(gp_model::MODEL_FILE), board_model("")).unwrap();
        let home = d.path().join("home");
        let paths = crate::test_paths(&home);
        let ldir = crate::theme_kit::local_dir(&paths, "cab");
        std::fs::create_dir_all(&ldir).unwrap();
        let local = Local {
            board_bodies: [("sprite-player-02".to_owned(), [8, 8, 24, 32])].into(),
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();
        let out = d.path().join("theme-out");
        std::fs::create_dir_all(out.join("theme")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();

        // A grid of two cells on the key: the player's, a green body, and
        // the screen's, painted blue all over; and the screen drawn whole.
        let sheets = d.path().join("sheets");
        std::fs::create_dir_all(sheets.join("pictures")).unwrap();
        let (key, green, blue) = ([255, 0, 255, 255], [0, 200, 0, 255], [0, 0, 200, 255]);
        let mut grid = gp_theme::pix::Rgba::new(64, 32);
        for y in 0..32 {
            for x in 0..64 {
                let c = match (x, y) {
                    (8..24, 8..32) => green,
                    (32.., _) => blue,
                    _ => key,
                };
                grid.set(x, y, c);
            }
        }
        std::fs::write(sheets.join("grid.png"), grid.png()).unwrap();
        let mut whole = gp_theme::pix::Rgba::new(64, 60);
        whole.pixels.fill(blue);
        std::fs::write(sheets.join("pictures/screen-stage.out.png"), whole.png()).unwrap();
        let cell = |cell: &str, slot: &str, frame: &str, x: u32| SheetCell {
            cell: cell.into(),
            slot: slot.into(),
            label: "a cell".into(),
            frames: vec![0],
            frame_names: vec![frame.into()],
            rect: [x, 0, 32, 32],
            body: [x, 0, 32, 32],
            size: [32, 32],
            anchor: String::new(),
            baseline: 32,
            pose: String::new(),
            keep: None,
            pictures: Vec::new(),
            parts: Vec::new(),
            mirrored: Vec::new(),
            member: None,
            unworded: false,
            only: Vec::new(),
        };
        let manifest = Manifest {
            format: SHEETS_FORMAT.into(),
            game: "cab".into(),
            style: None,
            key: "#FF00FF".into(),
            refs: Vec::new(),
            sheets: vec![Sheet {
                id: "sheet-01".into(),
                image: "grid.png".into(),
                size: [64, 32],
                scale: 1,
                model: "gen4_image".into(),
                prompts: BTreeMap::new(),
                out: "grid.png".into(),
                refs: Vec::new(),
                cells: vec![
                    cell("A01", "entity.player", "02", 0),
                    cell("A02", "screen.stage", "base", 32),
                ],
            }],
            pictures: vec![PictureJob {
                id: "screen-stage".into(),
                slot: "screen.stage".into(),
                size: SCREEN_SIZE,
                model: "gen4_image".into(),
                ratio: "1440:1080".into(),
                prompt_file: "pictures/screen-stage.gen4_image.txt".into(),
                out: "pictures/screen-stage.out.png".into(),
                guide: None,
                rom_derived: false,
                refs: Vec::new(),
                pictures: vec!["stage".into()],
            }],
            code: Vec::new(),
        };
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();

        let o = crate::theme_fit_large::fit_large(
            &game,
            &sheets,
            &out,
            Some(1),
            None,
            crate::theme_fit_large::FitBy::default(),
            None,
            &[],
            None,
            None,
            None,
            &paths,
        )
        .unwrap();
        let art = std::fs::read_to_string(out.join("theme/art.txt")).unwrap();
        let pics: Vec<&str> = art
            .lines()
            .filter_map(|l| l.strip_prefix("pic "))
            .filter_map(|l| l.split_whitespace().next())
            .collect();
        assert_eq!(pics, ["sprite-player-02"], "{art}");
        let missing: Vec<&str> = o.json["missing"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v.as_str())
            .collect();
        assert_eq!(missing.len(), 2, "{missing:?}");
        assert!(
            missing.iter().all(|l| l.contains("#+ room stage")),
            "{missing:?}"
        );
    }

    /// The row fit-keeps-cut-rules's measure: fitting twice over the same
    /// theme leaves every recolor line the theme had before the first fit
    /// (as the fit reads them), and the second fit's picture is cut by
    /// them as the first's was, with no `#+ recolor` left for the page to
    /// draw the original by.
    #[test]
    fn a_second_fit_keeps_the_cut_rules_of_the_first() {
        use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("cab");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join(gp_model::MODEL_FILE), board_model("")).unwrap();
        let home = d.path().join("home");
        let paths = crate::test_paths(&home);
        let ldir = crate::theme_kit::local_dir(&paths, "cab");
        std::fs::create_dir_all(&ldir).unwrap();
        let local = Local {
            board_bodies: [("sprite-player-02".to_owned(), [0, 0, 32, 32])].into(),
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();
        let out = d.path().join("theme-out");
        std::fs::create_dir_all(out.join("theme")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
        // The theme cuts a glass out of the player: every pen in a box.
        let clear: Vec<String> = (1..16).map(|p| format!("{p}=-")).collect();
        let cut = format!(
            "#+ recolor sprite-player-02 box=12,12,17,17 {}",
            clear.join(" ")
        );
        let art_path = out.join("theme/art.txt");
        std::fs::write(&art_path, format!("gp-art 1\n{cut}\n")).unwrap();
        let before = crate::theme_fit_large::fit_rules(&format!("gp-art 1\n{cut}\n"))
            .unwrap()
            .recolor;
        assert_eq!(before.len(), 1);

        // One cell, a green body on the key.
        let sheets = d.path().join("sheets");
        std::fs::create_dir_all(&sheets).unwrap();
        let mut grid = gp_theme::pix::Rgba::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let body = (4..28).contains(&x) && (4..28).contains(&y);
                grid.set(
                    x,
                    y,
                    if body {
                        [0, 200, 0, 255]
                    } else {
                        [255, 0, 255, 255]
                    },
                );
            }
        }
        std::fs::write(sheets.join("grid.png"), grid.png()).unwrap();
        let manifest = Manifest {
            format: SHEETS_FORMAT.into(),
            game: "cab".into(),
            style: None,
            key: "#FF00FF".into(),
            refs: Vec::new(),
            sheets: vec![Sheet {
                id: "sheet-01".into(),
                image: "grid.png".into(),
                size: [32, 32],
                scale: 1,
                model: "gen4_image".into(),
                prompts: BTreeMap::new(),
                out: "grid.png".into(),
                refs: Vec::new(),
                cells: vec![SheetCell {
                    cell: "A01".into(),
                    slot: "entity.player".into(),
                    label: "a cell".into(),
                    frames: vec![0],
                    frame_names: vec!["02".into()],
                    rect: [0, 0, 32, 32],
                    body: [0, 0, 32, 32],
                    size: [32, 32],
                    anchor: String::new(),
                    baseline: 32,
                    pose: String::new(),
                    keep: None,
                    pictures: Vec::new(),
                    parts: Vec::new(),
                    mirrored: Vec::new(),
                    member: None,
                    unworded: false,
                    only: Vec::new(),
                }],
            }],
            pictures: Vec::new(),
            code: Vec::new(),
        };
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();

        for fit in ["first", "second"] {
            crate::theme_fit_large::fit_large(
                &game,
                &sheets,
                &out,
                Some(1),
                None,
                crate::theme_fit_large::FitBy::default(),
                None,
                &[],
                None,
                None,
                None,
                &paths,
            )
            .unwrap_or_else(|e| panic!("the {fit} fit: {e:#}"));
            let art = std::fs::read_to_string(&art_path).unwrap();
            let rules = crate::theme_fit_large::fit_rules(&art).unwrap();
            for rc in &before {
                assert!(
                    rules.recolor.contains(rc),
                    "the {fit} fit lost {rc:?}:\n{art}"
                );
            }
            assert!(
                !art.lines().any(|l| l.starts_with("#+ recolor")),
                "the page would draw the original after the {fit} fit:\n{art}"
            );
            let file = art
                .lines()
                .filter_map(|l| l.strip_prefix("pic sprite-player-02 "))
                .find_map(|l| l.split_whitespace().next())
                .unwrap_or_else(|| panic!("no pic line after the {fit} fit:\n{art}"));
            let pic = gp_theme::pix::Rgba::load(&out.join("theme").join(file)).unwrap();
            assert_eq!(pic.get(14, 14)[3], 0, "the {fit} fit's glass isn't cut");
            assert!(pic.get(20, 20)[3] >= 128, "the {fit} fit drew no body");
        }

        // GitHub issue 238: a fit that draws what the theme draws changes
        // no byte of art.txt or made-from.txt, wherever their lines are: the
        // pose's `pic` line under a `#+ when` line among the theme's own,
        // its record lines before a hand-placed picture's line held to it.
        // A fit that draws the pose otherwise changes its `pic` line where
        // it is and nothing else.
        let made_path = out.join("theme").join(crate::theme_fit_large::MADE_FROM);
        let art = std::fs::read_to_string(&art_path).unwrap();
        let pic = art
            .lines()
            .find(|l| l.starts_with("pic sprite-player-02 "))
            .unwrap()
            .to_owned();
        let rest: Vec<&str> = art.lines().filter(|l| *l != pic).collect();
        let moved = format!(
            "{}\n# the player at the door\n#+ when lives > 0\n{pic}\npic sprite-lamp-09 art/lamp.png 8 8 0 0\n{}\n",
            rest[0],
            rest[1..].join("\n")
        );
        std::fs::write(&art_path, &moved).unwrap();
        std::fs::write(out.join("theme/art/lamp.png"), grid_lamp().png()).unwrap();
        let made = std::fs::read_to_string(&made_path).unwrap();
        let (head, tail) = made.split_at(made.find("\ncell ").unwrap() + 1);
        let made_moved =
            format!("{head}placed sprite-lamp-09 with sprite-player-02\n{tail}# a note\n");
        std::fs::write(&made_path, &made_moved).unwrap();
        let fit_again = || {
            crate::theme_fit_large::fit_large(
                &game,
                &sheets,
                &out,
                Some(1),
                None,
                crate::theme_fit_large::FitBy::default(),
                None,
                &["A01".to_owned()],
                None,
                None,
                None,
                &paths,
            )
            .unwrap_or_else(|e| panic!("the third fit: {e:#}"));
        };
        fit_again();
        assert_eq!(std::fs::read_to_string(&art_path).unwrap(), moved);
        assert_eq!(std::fs::read_to_string(&made_path).unwrap(), made_moved);
        // The pose's line placed by hand elsewhere: written again in its
        // place with the fit's numbers, every other line as it was.
        let off: Vec<&str> = pic.split(' ').collect();
        let hand = format!("{} 3 3", off[..off.len() - 2].join(" "));
        std::fs::write(&art_path, moved.replace(&pic, &hand)).unwrap();
        fit_again();
        assert_eq!(std::fs::read_to_string(&art_path).unwrap(), moved);
    }

    /// An 8 by 8 lamp, drawn by hand.
    fn grid_lamp() -> gp_theme::pix::Rgba {
        let mut img = gp_theme::pix::Rgba::new(8, 8);
        img.pixels.fill([200, 200, 0, 255]);
        img
    }

    /// The row fit-refreshes-its-own-entity-copies's measure: `gp theme
    /// fit --large` run twice on a board where a second entity draws the
    /// same code, with a new picture for the cell the second time, leaves
    /// the second entity's copy the new picture, not the first run's; a
    /// picture recorded as drawn by hand stays as it is.
    #[test]
    fn a_second_fit_refreshes_the_copies_the_first_made() {
        use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("cab");
        std::fs::create_dir_all(&game).unwrap();
        // Two more entities drawing the player's code: a guest and a
        // lamp, whose picture the theme drew by hand.
        let other = |n: &str, k: u8| {
            format!(
                "\n\n[entities.{n}]\nrole = \"npc\"\nsize = [16, 16]\nhitbox = {{ x = 0, y = 0, w = 16, h = 16 }}\n\n[entities.{n}.board_sprite]\nslot = \"sprites\"\npicture = {{ number = {k} }}"
            )
        };
        let model = board_model("").replace(
            "picture = { number = 2 }",
            &format!(
                "picture = {{ number = 2 }}{}{}",
                other("guest", 3),
                other("lamp", 4)
            ),
        );
        Model::parse(&model).unwrap_or_else(|e| panic!("the model: {e}"));
        std::fs::write(game.join(gp_model::MODEL_FILE), &model).unwrap();
        let home = d.path().join("home");
        let paths = crate::test_paths(&home);
        let ldir = crate::theme_kit::local_dir(&paths, "cab");
        std::fs::create_dir_all(&ldir).unwrap();
        let local = Local {
            board_bodies: [("sprite-player-02".to_owned(), [0, 0, 32, 32])].into(),
            board_frames: ["entity.player", "entity.guest", "entity.lamp"]
                .iter()
                .map(|s| ((*s).to_owned(), vec!["02".to_owned()]))
                .collect(),
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();
        let out = d.path().join("theme-out");
        std::fs::create_dir_all(out.join("theme/art")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
        let red = [200, 0, 0, 255];
        let mut lamp = gp_theme::pix::Rgba::new(32, 32);
        lamp.pixels.fill(red);
        std::fs::write(out.join("theme/art/lamp.png"), lamp.png()).unwrap();
        let art_path = out.join("theme/art.txt");
        std::fs::write(
            &art_path,
            "gp-art 1\npic sprite-lamp-02@3 art/lamp.png 32 32 0 0\n",
        )
        .unwrap();
        std::fs::write(
            out.join("theme/made-from.txt"),
            "gp-made-from 1\nhand sprite-lamp-02@3\n",
        )
        .unwrap();

        let sheets = d.path().join("sheets");
        std::fs::create_dir_all(&sheets).unwrap();
        let manifest = Manifest {
            format: SHEETS_FORMAT.into(),
            game: "cab".into(),
            style: None,
            key: "#FF00FF".into(),
            refs: Vec::new(),
            sheets: vec![Sheet {
                id: "sheet-01".into(),
                image: "grid.png".into(),
                size: [32, 32],
                scale: 1,
                model: "gen4_image".into(),
                prompts: BTreeMap::new(),
                out: "grid.png".into(),
                refs: Vec::new(),
                cells: vec![SheetCell {
                    cell: "A01".into(),
                    slot: "entity.player".into(),
                    label: "a cell".into(),
                    frames: vec![0],
                    frame_names: vec!["02".into()],
                    rect: [0, 0, 32, 32],
                    body: [0, 0, 32, 32],
                    size: [32, 32],
                    anchor: String::new(),
                    baseline: 32,
                    pose: String::new(),
                    keep: None,
                    pictures: Vec::new(),
                    parts: Vec::new(),
                    mirrored: Vec::new(),
                    member: None,
                    unworded: false,
                    only: Vec::new(),
                }],
            }],
            pictures: Vec::new(),
            code: Vec::new(),
        };
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();

        // The first fit draws a green body, the second a blue one.
        for (fit, color) in [("first", [0, 200, 0, 255]), ("second", [0, 0, 200, 255])] {
            let mut grid = gp_theme::pix::Rgba::new(32, 32);
            for y in 0..32 {
                for x in 0..32 {
                    let body = (4..28).contains(&x) && (4..28).contains(&y);
                    grid.set(x, y, if body { color } else { [255, 0, 255, 255] });
                }
            }
            std::fs::write(sheets.join("grid.png"), grid.png()).unwrap();
            crate::theme_fit_large::fit_large(
                &game,
                &sheets,
                &out,
                Some(1),
                None,
                crate::theme_fit_large::FitBy::default(),
                Some(3),
                &[],
                None,
                None,
                None,
                &paths,
            )
            .unwrap_or_else(|e| panic!("the {fit} fit: {e:#}"));
            let art = std::fs::read_to_string(&art_path).unwrap();
            let pic_of = |name: &str| {
                let file = art
                    .lines()
                    .filter_map(|l| l.strip_prefix(&format!("pic {name} ")))
                    .find_map(|l| l.split_whitespace().next())
                    .unwrap_or_else(|| {
                        panic!("no pic line for {name} after the {fit} fit:\n{art}")
                    });
                gp_theme::pix::Rgba::load(&out.join("theme").join(file)).unwrap()
            };
            for name in ["sprite-player-02@3", "sprite-guest-02@3"] {
                let got = pic_of(name).get(20, 20);
                assert!(
                    got[3] >= 128 && got[..3] == color[..3],
                    "{name} after the {fit} fit is {got:?}, not the {fit} picture {color:?}:\n{art}"
                );
            }
            assert_eq!(
                pic_of("sprite-lamp-02@3").get(20, 20),
                red,
                "the {fit} fit drew over a picture drawn by hand"
            );
        }
    }

    /// The row fit-bank-copies-to-scene-entity's measure: `gp theme fit
    /// --large --bank 3` of a cell whose code another entity also draws
    /// writes `NAME@3` for both, though the theme cuts a glass out of the
    /// first only; the other entity's picture keeps the body there.
    #[test]
    fn a_banked_fit_is_drawn_for_every_entity_showing_its_code() {
        let (_d, art, out) = banked_guest_fit("", None);
        let pic_of = |name: &str| banked_pic(&art, &out, name);
        let player = pic_of("sprite-player-02@3");
        let guest = pic_of("sprite-guest-02@3");
        assert_eq!(player.get(14, 14)[3], 0, "the player's glass isn't cut");
        assert!(
            guest.get(14, 14)[3] >= 128,
            "the guest lost his body where the player's glass is cut"
        );
        assert!(guest.get(20, 20)[3] >= 128, "the guest has no body");
        assert!(
            !art.lines().any(|l| l.starts_with("pic sprite-guest-02 ")),
            "the guest's plain picture was drawn over:\n{art}"
        );
    }

    /// A banked fit reaches another entity whose kit frames are banked too
    /// (`02@0`, `02@3`: its code shown in two colour banks, row
    /// board-picture-by-colour-bank), as it does one whose frame is `02`.
    #[test]
    fn a_banked_fit_reaches_an_entity_with_banked_frames() {
        let (_d, art, out) = banked_guest_fit_showing("", None, &["02@0", "02@3"]);
        let guest = banked_pic(&art, &out, "sprite-guest-02@3");
        assert!(guest.get(20, 20)[3] >= 128, "the guest has no body");
        assert!(guest.get(14, 14)[3] >= 128, "{art}");
    }

    /// The row fit-bank-copies-to-scene-entity, reopened: the other
    /// entity's `NAME@3` drawn before, as a copy (placed by an earlier fit,
    /// or a `pic` line with no record), is drawn again by the next fit; one
    /// drawn from its own cell stays.
    #[test]
    fn a_banked_fit_draws_again_the_copies_an_earlier_one_made() {
        let old = "pic sprite-guest-02@3 art/old.png 32 32 0 0\n";
        for record in [
            Some("gp-made-from 1\nplaced sprite-guest-02@3\n"),
            Some("gp-made-from 1\ncell sheet-01 A01 sprite-player-02\n"),
        ] {
            let (_d, art, out) = banked_guest_fit(old, record);
            let guest = banked_pic(&art, &out, "sprite-guest-02@3");
            assert!(
                guest.get(20, 20)[3] >= 128,
                "the guest kept his old picture ({record:?}):\n{art}"
            );
            assert_eq!(
                art.lines()
                    .filter(|l| l.starts_with("pic sprite-guest-02@3 "))
                    .count(),
                1,
                "{art}"
            );
        }
        let (_d, art, _) = banked_guest_fit(
            old,
            Some("gp-made-from 1\ncell sheet-02 G01 sprite-guest-02@3\n"),
        );
        assert!(
            art.lines().any(|l| l == old.trim_end()),
            "the guest's own picture was drawn over:\n{art}"
        );
    }

    /// The row shared-picture-has-one-pose's measure: two poses whose
    /// figures share a game picture, each approved as the pose editor does
    /// (fit --only that pose, then its record approved), in either order:
    /// the picture is the first pose's, its owner, and the pose editor's
    /// list of shared pictures names it so.
    #[test]
    fn a_shared_picture_stays_its_owning_poses() {
        use crate::theme_board_kit::FigurePart;
        use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};
        let (green, blue) = ([0, 200, 0, 255], [0, 0, 200, 255]);
        for order in [["A01", "A02"], ["A02", "A01"]] {
            let d = tempfile::tempdir().unwrap();
            let game = d.path().join("cab");
            std::fs::create_dir_all(&game).unwrap();
            std::fs::write(game.join(gp_model::MODEL_FILE), board_model("")).unwrap();
            let home = d.path().join("home");
            let paths = crate::test_paths(&home);
            let ldir = crate::theme_kit::local_dir(&paths, "cab");
            std::fs::create_dir_all(&ldir).unwrap();
            let local = Local {
                board_bodies: [("sprite-player-02".to_owned(), [0, 0, 32, 32])].into(),
                board_frames: [("entity.player".to_owned(), vec!["02".to_owned()])].into(),
                ..Local::default()
            };
            std::fs::write(
                ldir.join("local.json"),
                serde_json::to_string(&local).unwrap(),
            )
            .unwrap();
            let out = d.path().join("theme-out");
            std::fs::create_dir_all(out.join("theme")).unwrap();
            std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
            let art_path = out.join("theme/art.txt");
            std::fs::write(&art_path, "gp-art 1\n").unwrap();
            // The run's sheet: A01 green, A02 blue, each a figure of the
            // one shared picture.
            let run = d.path().join("run");
            let sheets = run.join("sheets");
            std::fs::create_dir_all(&sheets).unwrap();
            let mut grid = gp_theme::pix::Rgba::new(64, 32);
            for y in 0..32 {
                for x in 0..64 {
                    let c = match x {
                        4..28 if (4..28).contains(&y) => green,
                        36..60 if (4..28).contains(&y) => blue,
                        _ => [255, 0, 255, 255],
                    };
                    grid.set(x, y, c);
                }
            }
            std::fs::write(sheets.join("grid.png"), grid.png()).unwrap();
            let cell = |id: &str, x: u32| SheetCell {
                cell: id.into(),
                slot: "entity.player".into(),
                label: "a pose".into(),
                frames: vec![0],
                frame_names: vec!["02".into()],
                rect: [x, 0, 32, 32],
                body: [x, 0, 32, 32],
                size: [32, 32],
                anchor: String::new(),
                baseline: 32,
                pose: String::new(),
                keep: None,
                pictures: Vec::new(),
                parts: vec![FigurePart {
                    picture: "sprite-player-02".into(),
                    at: [0, 0],
                    flip: false,
                }],
                mirrored: Vec::new(),
                member: None,
                unworded: false,
                only: Vec::new(),
            };
            let manifest = Manifest {
                format: SHEETS_FORMAT.into(),
                game: "cab".into(),
                style: None,
                key: "#FF00FF".into(),
                refs: Vec::new(),
                sheets: vec![Sheet {
                    id: "sheet-01".into(),
                    image: "grid.png".into(),
                    size: [64, 32],
                    scale: 1,
                    model: "gen4_image".into(),
                    prompts: BTreeMap::new(),
                    out: "grid.png".into(),
                    refs: Vec::new(),
                    cells: vec![cell("A01", 0), cell("A02", 32)],
                }],
                pictures: Vec::new(),
                code: Vec::new(),
            };
            std::fs::write(
                sheets.join(SHEETS_FILE),
                serde_json::to_string(&manifest).unwrap(),
            )
            .unwrap();
            for pose in order {
                crate::theme_fit_large::fit_large(
                    &game,
                    &sheets,
                    &out,
                    Some(1),
                    None,
                    crate::theme_fit_large::FitBy::default(),
                    None,
                    &[pose.to_owned()],
                    None,
                    None,
                    None,
                    &paths,
                )
                .unwrap_or_else(|e| panic!("approving {pose} after {order:?}: {e:#}"));
                gp_mcp::pose::write(
                    &run,
                    &gp_mcp::pose::Record {
                        cell: pose.into(),
                        approved: true,
                        ..gp_mcp::pose::Record::default()
                    },
                )
                .unwrap();
            }
            let art = std::fs::read_to_string(&art_path).unwrap();
            let pic = banked_pic(&art, &out, "sprite-player-02");
            assert_eq!(
                pic.get(16, 16),
                green,
                "approved {order:?}: the shared picture isn't A01's:\n{art}"
            );
            let owners = crate::theme_fit_large::picture_owners(
                &manifest.sheets[0].cells.iter().collect::<Vec<_>>(),
            );
            assert_eq!(
                owners.get("sprite-player-02").map(Vec::as_slice),
                Some(&["A01".to_owned(), "A02".to_owned()][..])
            );
        }
    }

    /// GitHub issue 218: two poses of one figure share a part (Q02 and Q03
    /// of a ported game theme's alien, e2@3 beside e7@3 and beside e6@3). The part is
    /// the first pose's; the second's picture of it is held to its own
    /// other part by a `#+ with` line of its own, so the game draws each
    /// pose whole, where it drew the second as the first's half beside its
    /// own. Fitted in either order, as APPROVE fits them.
    #[test]
    fn a_part_two_poses_of_one_figure_share_is_held_to_each_poses_own_parts() {
        let (green, blue) = ([0, 200, 0, 255], [0, 0, 200, 255]);
        for order in [["A01", "A02"], ["A02", "A01"]] {
            let (_d, out, art, rec) = two_poses_sharing_a_part(order, "");
            let pic = banked_pic(&art, &out, "sprite-player-02");
            assert_eq!(
                pic.get(16, 16),
                green,
                "{order:?}: the part isn't A01's:\n{art}"
            );
            let held: Vec<&str> = art
                .lines()
                .filter(|l| l.starts_with("#+ with sprite-player-04 pic sprite-player-02 "))
                .collect();
            assert_eq!(held.len(), 1, "{order:?}:\n{art}");
            let file = held[0].split_whitespace().nth(5).unwrap();
            let theirs = gp_theme::pix::Rgba::load(&out.join("theme").join(file)).unwrap();
            assert_eq!(
                theirs.get(16, 16),
                blue,
                "{order:?}: A02's own part:\n{art}"
            );
            assert!(
                rec.lines()
                    .any(|l| l == "placed sprite-player-02 with sprite-player-04"),
                "{order:?}:\n{rec}"
            );
            assert!(
                !art.contains("#+ with sprite-player-03"),
                "{order:?}: A01 owns it:\n{art}"
            );
        }
    }

    /// [`a_part_two_poses_of_one_figure_share_is_held_to_each_poses_own_parts`]'s
    /// theme fitted in `order`: A01 green and A02 blue, each two parts,
    /// sprite-player-02 shared, beside 03 and 04; art.txt starts as
    /// `gp-art 1` and `more`. The folder, the theme, art.txt and the record.
    fn two_poses_sharing_a_part(
        order: [&str; 2],
        more: &str,
    ) -> (tempfile::TempDir, std::path::PathBuf, String, String) {
        use crate::theme_board_kit::FigurePart;
        use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};
        let (green, blue) = ([0, 200, 0, 255], [0, 0, 200, 255]);
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("cab");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join(gp_model::MODEL_FILE), board_model("")).unwrap();
        let home = d.path().join("home");
        let paths = crate::test_paths(&home);
        let ldir = crate::theme_kit::local_dir(&paths, "cab");
        std::fs::create_dir_all(&ldir).unwrap();
        let local = Local {
            board_bodies: ["02", "03", "04"]
                .map(|c| (format!("sprite-player-{c}"), [0, 0, 32, 32]))
                .into(),
            board_frames: [(
                "entity.player".to_owned(),
                vec!["02".to_owned(), "03".to_owned(), "04".to_owned()],
            )]
            .into(),
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();
        let out = d.path().join("theme-out");
        std::fs::create_dir_all(out.join("theme")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
        let art_path = out.join("theme/art.txt");
        std::fs::write(&art_path, format!("gp-art 1\n{more}")).unwrap();
        // A01 green over its two parts, A02 blue over its two.
        let run = d.path().join("run");
        let sheets = run.join("sheets");
        std::fs::create_dir_all(&sheets).unwrap();
        let mut grid = gp_theme::pix::Rgba::new(128, 32);
        for y in 0..32 {
            for x in 0..128 {
                let c = match x {
                    4..60 if (4..28).contains(&y) => green,
                    68..124 if (4..28).contains(&y) => blue,
                    _ => [255, 0, 255, 255],
                };
                grid.set(x, y, c);
            }
        }
        std::fs::write(sheets.join("grid.png"), grid.png()).unwrap();
        let part = |c: &str, x: u32| FigurePart {
            picture: format!("sprite-player-{c}"),
            at: [x, 0],
            flip: false,
        };
        let cell = |id: &str, x: u32, other: &str| SheetCell {
            cell: id.into(),
            slot: "entity.player".into(),
            label: "a pose".into(),
            frames: vec![0],
            frame_names: vec!["02".into()],
            rect: [x, 0, 64, 32],
            body: [x, 0, 64, 32],
            size: [64, 32],
            anchor: String::new(),
            baseline: 32,
            pose: String::new(),
            keep: None,
            pictures: Vec::new(),
            parts: vec![part("02", 0), part(other, 32)],
            mirrored: Vec::new(),
            member: None,
            unworded: false,
            only: Vec::new(),
        };
        let manifest = Manifest {
            format: SHEETS_FORMAT.into(),
            game: "cab".into(),
            style: None,
            key: "#FF00FF".into(),
            refs: Vec::new(),
            sheets: vec![Sheet {
                id: "sheet-01".into(),
                image: "grid.png".into(),
                size: [128, 32],
                scale: 1,
                model: "gen4_image".into(),
                prompts: BTreeMap::new(),
                out: "grid.png".into(),
                refs: Vec::new(),
                cells: vec![cell("A01", 0, "03"), cell("A02", 64, "04")],
            }],
            pictures: Vec::new(),
            code: Vec::new(),
        };
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        for pose in order {
            crate::theme_fit_large::fit_large(
                &game,
                &sheets,
                &out,
                Some(1),
                None,
                crate::theme_fit_large::FitBy::default(),
                None,
                &[pose.to_owned()],
                None,
                None,
                None,
                &paths,
            )
            .unwrap_or_else(|e| panic!("approving {pose} after {order:?}: {e:#}"));
        }
        let art = std::fs::read_to_string(&art_path).unwrap();
        let rec = std::fs::read_to_string(out.join("theme/made-from.txt")).unwrap();
        (d, out, art, rec)
    }

    /// A pose whose every part another pose owns (issue 261's whole figure:
    /// A03 is A01's head 02 over A02's legs 05) is fitted as two copies,
    /// each held beside the other by a `#+ with` line of its own. Before,
    /// the fit drew no picture under a name of its own and kept none of
    /// the theme's, so it said "nothing to fit" and APPROVE refused it.
    #[test]
    fn a_pose_made_of_parts_other_poses_own_is_fitted_as_held_copies() {
        use crate::theme_board_kit::FigurePart;
        use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};
        let (green, blue, red) = ([0, 200, 0, 255], [0, 0, 200, 255], [200, 0, 0, 255]);
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("rooftop");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join(gp_model::MODEL_FILE), board_model("")).unwrap();
        let home = d.path().join("home");
        let paths = crate::test_paths(&home);
        let ldir = crate::theme_kit::local_dir(&paths, "rooftop");
        std::fs::create_dir_all(&ldir).unwrap();
        let codes = ["02", "03", "04", "05"];
        let local = Local {
            board_bodies: codes
                .map(|c| (format!("sprite-player-{c}"), [0, 0, 32, 32]))
                .into(),
            board_frames: [(
                "entity.player".to_owned(),
                codes.map(str::to_owned).to_vec(),
            )]
            .into(),
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();
        let out = d.path().join("alook");
        std::fs::create_dir_all(out.join("theme")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
        let art_path = out.join("theme/art.txt");
        std::fs::write(&art_path, "gp-art 1\n").unwrap();
        // A01 green, A02 blue, A03 red, each over its two parts.
        let sheets = d.path().join("run").join("sheets");
        std::fs::create_dir_all(&sheets).unwrap();
        let mut grid = gp_theme::pix::Rgba::new(192, 32);
        for y in 0..32 {
            for x in 0..192 {
                let c = match x {
                    4..60 if (4..28).contains(&y) => green,
                    68..124 if (4..28).contains(&y) => blue,
                    132..188 if (4..28).contains(&y) => red,
                    _ => [255, 0, 255, 255],
                };
                grid.set(x, y, c);
            }
        }
        std::fs::write(sheets.join("grid.png"), grid.png()).unwrap();
        let part = |c: &str, x: u32| FigurePart {
            picture: format!("sprite-player-{c}"),
            at: [x, 0],
            flip: false,
        };
        let cell = |id: &str, x: u32, parts: [&str; 2]| SheetCell {
            cell: id.into(),
            slot: "entity.player".into(),
            label: "a pose".into(),
            frames: vec![0],
            frame_names: vec![parts[0].into()],
            rect: [x, 0, 64, 32],
            body: [x, 0, 64, 32],
            size: [64, 32],
            anchor: String::new(),
            baseline: 32,
            pose: String::new(),
            keep: None,
            pictures: Vec::new(),
            parts: vec![part(parts[0], 0), part(parts[1], 32)],
            mirrored: Vec::new(),
            member: None,
            unworded: false,
            only: Vec::new(),
        };
        let manifest = Manifest {
            format: SHEETS_FORMAT.into(),
            game: "rooftop".into(),
            style: None,
            key: "#FF00FF".into(),
            refs: Vec::new(),
            sheets: vec![Sheet {
                id: "sheet-01".into(),
                image: "grid.png".into(),
                size: [192, 32],
                scale: 1,
                model: "gen4_image".into(),
                prompts: BTreeMap::new(),
                out: "grid.png".into(),
                refs: Vec::new(),
                cells: vec![
                    cell("A01", 0, ["02", "03"]),
                    cell("A02", 64, ["04", "05"]),
                    cell("A03", 128, ["02", "05"]),
                ],
            }],
            pictures: Vec::new(),
            code: Vec::new(),
        };
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        crate::theme_fit_large::fit_large(
            &game,
            &sheets,
            &out,
            Some(1),
            None,
            crate::theme_fit_large::FitBy::default(),
            None,
            &["A03".to_owned()],
            None,
            None,
            None,
            &paths,
        )
        .unwrap_or_else(|e| panic!("approving A03: {e:#}"));
        let art = std::fs::read_to_string(&art_path).unwrap();
        let rec = std::fs::read_to_string(out.join("theme/made-from.txt")).unwrap();
        for (name, held) in [("02", "05"), ("05", "02")] {
            let lines: Vec<&str> = art
                .lines()
                .filter(|l| {
                    l.starts_with(&format!(
                        "#+ with sprite-player-{held} pic sprite-player-{name} "
                    ))
                })
                .collect();
            assert_eq!(lines.len(), 1, "{name} held to {held}:\n{art}");
            let file = lines[0].split_whitespace().nth(5).unwrap();
            let pic = gp_theme::pix::Rgba::load(&out.join("theme").join(file)).unwrap();
            assert_eq!(pic.get(16, 16), red, "A03's own {name}:\n{art}");
            assert!(
                rec.lines()
                    .any(|l| l == format!("placed sprite-player-{name} with sprite-player-{held}")),
                "{rec}"
            );
        }
        // The owners' plain pictures are not A03's to write.
        assert!(
            !art.lines().any(|l| l.starts_with("pic ")),
            "A03 wrote an owner's picture:\n{art}"
        );
    }

    /// GitHub issue 218: a line of art.txt that holds the shared part to
    /// the second pose's own part and to others too (the owner's line,
    /// held to every guest's body) is not stood beside: the part stays the
    /// owner's, and the line as it was.
    #[test]
    fn a_shared_part_held_by_a_broader_line_stays_the_owners() {
        let broad = "#+ with sprite-player-04 sprite-player-05 pic sprite-player-02 art/broad.png 32 32 0 0\n";
        let (_d, _out, art, rec) = two_poses_sharing_a_part(["A01", "A02"], broad);
        assert!(art.contains(broad), "{art}");
        assert!(!art.contains("#+ with sprite-player-04 pic"), "{art}");
        assert!(!rec.contains("placed sprite-player-02 with"), "{rec}");
    }

    /// Two characters the game draws with one code, each in its own colour
    /// bank, each with a cell of the sheets (`gp theme pose banks`): one
    /// whole `gp theme fit --large`, with no bank and no cell named, writes
    /// each cell's picture under its own `pic NAME@K` line, and the two are
    /// no shared picture that only the first cell's fit writes.
    #[test]
    fn two_cells_of_one_code_in_two_banks_are_each_fitted_under_its_own_name() {
        use crate::theme_board_kit::FigurePart;
        use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};
        let (green, blue) = ([0, 200, 0, 255], [0, 0, 200, 255]);
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("cab");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join(gp_model::MODEL_FILE), board_model("")).unwrap();
        let home = d.path().join("home");
        let paths = crate::test_paths(&home);
        let ldir = crate::theme_kit::local_dir(&paths, "cab");
        std::fs::create_dir_all(&ldir).unwrap();
        let local = Local {
            board_bodies: [("sprite-player-02".to_owned(), [0, 0, 32, 32])].into(),
            board_frames: [(
                "entity.player".to_owned(),
                vec!["02@1".to_owned(), "02@3".to_owned()],
            )]
            .into(),
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();
        let out = d.path().join("theme-out");
        std::fs::create_dir_all(out.join("theme")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
        let art_path = out.join("theme/art.txt");
        std::fs::write(&art_path, "gp-art 1\n").unwrap();
        let sheets = d.path().join("run/sheets");
        std::fs::create_dir_all(&sheets).unwrap();
        let mut grid = gp_theme::pix::Rgba::new(64, 32);
        for y in 0..32 {
            for x in 0..64 {
                let c = match x {
                    4..28 if (4..28).contains(&y) => green,
                    36..60 if (4..28).contains(&y) => blue,
                    _ => [255, 0, 255, 255],
                };
                grid.set(x, y, c);
            }
        }
        std::fs::write(sheets.join("grid.png"), grid.png()).unwrap();
        let cell = |id: &str, x: u32, bank: u8| SheetCell {
            cell: id.into(),
            slot: "entity.player".into(),
            label: "a pose".into(),
            frames: Vec::new(),
            frame_names: Vec::new(),
            rect: [x, 0, 32, 32],
            body: [x, 0, 32, 32],
            size: [32, 32],
            anchor: String::new(),
            baseline: 32,
            pose: String::new(),
            keep: None,
            pictures: Vec::new(),
            parts: vec![FigurePart {
                picture: format!("sprite-player-02@{bank}"),
                at: [0, 0],
                flip: false,
            }],
            mirrored: Vec::new(),
            member: None,
            unworded: false,
            only: Vec::new(),
        };
        let manifest = Manifest {
            format: SHEETS_FORMAT.into(),
            game: "cab".into(),
            style: None,
            key: "#FF00FF".into(),
            refs: Vec::new(),
            sheets: vec![Sheet {
                id: "sheet-01".into(),
                image: "grid.png".into(),
                size: [64, 32],
                scale: 1,
                model: "gen4_image".into(),
                prompts: BTreeMap::new(),
                out: "grid.png".into(),
                refs: Vec::new(),
                cells: vec![cell("A01", 0, 1), cell("A02", 32, 3)],
            }],
            pictures: Vec::new(),
            code: Vec::new(),
        };
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        crate::theme_fit_large::fit_large(
            &game,
            &sheets,
            &out,
            Some(1),
            None,
            crate::theme_fit_large::FitBy::default(),
            None,
            &[],
            None,
            None,
            None,
            &paths,
        )
        .unwrap_or_else(|e| panic!("the whole fit: {e:#}"));
        let art = std::fs::read_to_string(&art_path).unwrap();
        assert_eq!(
            banked_pic(&art, &out, "sprite-player-02@1").get(16, 16),
            green,
            "bank 1's picture isn't A01's:\n{art}"
        );
        assert_eq!(
            banked_pic(&art, &out, "sprite-player-02@3").get(16, 16),
            blue,
            "bank 3's picture isn't A02's:\n{art}"
        );
        assert!(
            !art.lines().any(|l| l.starts_with("pic sprite-player-02 ")),
            "a picture for every bank was written:\n{art}"
        );
        assert!(
            crate::theme_fit_large::picture_owners(
                &manifest.sheets[0].cells.iter().collect::<Vec<_>>()
            )
            .is_empty()
        );
        let made =
            std::fs::read_to_string(out.join("theme").join(crate::theme_fit_large::MADE_FROM))
                .unwrap();
        for line in [
            "cell sheet-01 A01 sprite-player-02@1",
            "cell sheet-01 A02 sprite-player-02@3",
        ] {
            assert!(made.lines().any(|l| l == line), "{line}:\n{made}");
        }
    }

    /// A banked fit's picture of `name`, by its `pic` line in `art`.
    fn banked_pic(art: &str, out: &Path, name: &str) -> gp_theme::pix::Rgba {
        let file = art
            .lines()
            .filter_map(|l| l.strip_prefix(&format!("pic {name} ")))
            .find_map(|l| l.split_whitespace().next())
            .unwrap_or_else(|| panic!("no pic line for {name}:\n{art}"));
        gp_theme::pix::Rgba::load(&out.join("theme").join(file)).unwrap()
    }

    /// `gp theme fit --large --bank 3` of the player's cell 02, on a board
    /// whose guest draws the same code, the theme cutting a glass out of
    /// the player only; `before` is more of the theme's art.txt, `record`
    /// its made-from.txt. Gives the folder, the art.txt fit wrote and the
    /// theme's folder.
    fn banked_guest_fit(
        before: &str,
        record: Option<&str>,
    ) -> (tempfile::TempDir, String, std::path::PathBuf) {
        banked_guest_fit_showing(before, record, &["02"])
    }

    /// [`banked_guest_fit`] with the guest's frames in the local part
    /// `guest_frames` (`02@0` where the plays showed its code in more than
    /// one colour bank).
    fn banked_guest_fit_showing(
        before: &str,
        record: Option<&str>,
        guest_frames: &[&str],
    ) -> (tempfile::TempDir, String, std::path::PathBuf) {
        use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("cab");
        std::fs::create_dir_all(&game).unwrap();
        // A second entity, a guest the title screen draws, with the same
        // codes as the player.
        let model = board_model("").replace(
            "picture = { number = 2 }",
            "picture = { number = 2 }\n\n[entities.guest]\nrole = \"npc\"\nsize = [16, 16]\nhitbox = { x = 0, y = 0, w = 16, h = 16 }\n\n[entities.guest.board_sprite]\nslot = \"sprites\"\npicture = { number = 3 }",
        );
        Model::parse(&model).unwrap_or_else(|e| panic!("the model: {e}"));
        std::fs::write(game.join(gp_model::MODEL_FILE), &model).unwrap();
        let home = d.path().join("home");
        let paths = crate::test_paths(&home);
        let ldir = crate::theme_kit::local_dir(&paths, "cab");
        std::fs::create_dir_all(&ldir).unwrap();
        let local = Local {
            board_bodies: [("sprite-player-02".to_owned(), [0, 0, 32, 32])].into(),
            board_frames: [
                ("entity.player".to_owned(), vec!["02".to_owned()]),
                (
                    "entity.guest".to_owned(),
                    guest_frames.iter().map(|f| (*f).to_owned()).collect(),
                ),
            ]
            .into(),
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();
        let out = d.path().join("theme-out");
        std::fs::create_dir_all(out.join("theme")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
        // The theme cuts a glass out of the player only.
        let clear: Vec<String> = (1..16).map(|p| format!("{p}=-")).collect();
        let art_path = out.join("theme/art.txt");
        std::fs::write(
            &art_path,
            format!(
                "gp-art 1\n#+ recolor sprite-player-02 box=12,12,17,17 {}\n{before}",
                clear.join(" ")
            ),
        )
        .unwrap();
        // An old picture, blank, for a `pic` line of `before`.
        std::fs::create_dir_all(out.join("theme/art")).unwrap();
        std::fs::write(
            out.join("theme/art/old.png"),
            gp_theme::pix::Rgba::new(32, 32).png(),
        )
        .unwrap();
        if let Some(r) = record {
            std::fs::write(out.join("theme").join("made-from.txt"), r).unwrap();
        }

        let sheets = d.path().join("sheets");
        std::fs::create_dir_all(&sheets).unwrap();
        let mut grid = gp_theme::pix::Rgba::new(32, 32);
        for y in 0..32 {
            for x in 0..32 {
                let body = (4..28).contains(&x) && (4..28).contains(&y);
                grid.set(
                    x,
                    y,
                    if body {
                        [0, 200, 0, 255]
                    } else {
                        [255, 0, 255, 255]
                    },
                );
            }
        }
        std::fs::write(sheets.join("grid.png"), grid.png()).unwrap();
        let manifest = Manifest {
            format: SHEETS_FORMAT.into(),
            game: "cab".into(),
            style: None,
            key: "#FF00FF".into(),
            refs: Vec::new(),
            sheets: vec![Sheet {
                id: "sheet-01".into(),
                image: "grid.png".into(),
                size: [32, 32],
                scale: 1,
                model: "gen4_image".into(),
                prompts: BTreeMap::new(),
                out: "grid.png".into(),
                refs: Vec::new(),
                cells: vec![SheetCell {
                    cell: "A01".into(),
                    slot: "entity.player".into(),
                    label: "a cell".into(),
                    frames: vec![0],
                    frame_names: vec!["02".into()],
                    rect: [0, 0, 32, 32],
                    body: [0, 0, 32, 32],
                    size: [32, 32],
                    anchor: String::new(),
                    baseline: 32,
                    pose: String::new(),
                    keep: None,
                    pictures: Vec::new(),
                    parts: Vec::new(),
                    mirrored: Vec::new(),
                    member: None,
                    unworded: false,
                    only: Vec::new(),
                }],
            }],
            pictures: Vec::new(),
            code: Vec::new(),
        };
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();

        crate::theme_fit_large::fit_large(
            &game,
            &sheets,
            &out,
            Some(1),
            None,
            crate::theme_fit_large::FitBy::default(),
            Some(3),
            &[],
            None,
            None,
            None,
            &paths,
        )
        .unwrap_or_else(|e| panic!("the fit: {e:#}"));
        let art = std::fs::read_to_string(&art_path).unwrap();
        (d, art, out)
    }

    /// `gp theme fit --large` of one figure's cell on the made-up board:
    /// the player's `parts` (each a 32 by 32 sprite whose original body is
    /// its whole box), the figure `size` game pixels, the grid `grid`
    /// pixels at one a game pixel, the cell its whole, the original's body
    /// at `body` (`[x, y, w, h]`) in it and the figure green where `fill`
    /// says; `enhanced`, the cell as an enhance run pasted it (its record
    /// beside it). Gives the folder, the art.txt fit wrote and the theme's
    /// folder.
    fn figure_fit(
        parts: &[(&str, [u32; 2])],
        size: [u32; 2],
        grid: [u32; 2],
        body: [u32; 4],
        fill: &dyn Fn(u32, u32) -> bool,
        enhanced: bool,
    ) -> (tempfile::TempDir, String, std::path::PathBuf) {
        let parts: Vec<FigurePart> = parts
            .iter()
            .map(|(n, at)| FigurePart {
                picture: (*n).to_owned(),
                at: *at,
                flip: false,
            })
            .collect();
        figure_fit_parts(&parts, size, grid, body, fill, enhanced)
    }

    /// [`figure_fit`] of parts that may be drawn flipped.
    fn figure_fit_parts(
        parts: &[FigurePart],
        size: [u32; 2],
        grid: [u32; 2],
        body: [u32; 4],
        fill: &dyn Fn(u32, u32) -> bool,
        enhanced: bool,
    ) -> (tempfile::TempDir, String, std::path::PathBuf) {
        figure_fit_in(
            parts,
            (size, grid, body),
            fill,
            enhanced,
            ("gp-art 1\n", None, false),
        )
    }

    /// [`figure_fit_parts`] into a theme whose art.txt is `art`, fitted
    /// into `bank` when one is given; with `guest`, a second entity, a
    /// guest, draws the same codes as the player.
    fn figure_fit_in(
        parts: &[FigurePart],
        dims: ([u32; 2], [u32; 2], [u32; 4]),
        fill: &dyn Fn(u32, u32) -> bool,
        enhanced: bool,
        theme: (&str, Option<u8>, bool),
    ) -> (tempfile::TempDir, String, std::path::PathBuf) {
        figure_fit_with(parts, dims, fill, enhanced, theme, (None, &[]))
    }

    /// [`figure_fit_in`] with the theme's made-from.txt `record` written
    /// first, and --only `only`.
    fn figure_fit_with(
        parts: &[FigurePart],
        dims: ([u32; 2], [u32; 2], [u32; 4]),
        fill: &dyn Fn(u32, u32) -> bool,
        enhanced: bool,
        theme: (&str, Option<u8>, bool),
        fit: (Option<&str>, &[String]),
    ) -> (tempfile::TempDir, String, std::path::PathBuf) {
        let (d, art, out, _) = figure_fit_said(parts, dims, fill, enhanced, theme, fit, &[]);
        (d, art, out)
    }

    /// [`figure_fit_with`] with each `(FILE, PNG)` of `files` written under
    /// the theme's folder first, and the fit's outcome too.
    fn figure_fit_said(
        parts: &[FigurePart],
        (size, grid, body): ([u32; 2], [u32; 2], [u32; 4]),
        fill: &dyn Fn(u32, u32) -> bool,
        enhanced: bool,
        (art, bank, guest): (&str, Option<u8>, bool),
        (record, only): (Option<&str>, &[String]),
        files: &[(&str, Vec<u8>)],
    ) -> (
        tempfile::TempDir,
        String,
        std::path::PathBuf,
        crate::Outcome,
    ) {
        use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};
        let d = tempfile::tempdir().unwrap();
        let game = d.path().join("cab");
        std::fs::create_dir_all(&game).unwrap();
        let model = if guest {
            board_model("").replace(
                "picture = { number = 2 }",
                "picture = { number = 2 }\n\n[entities.guest]\nrole = \"npc\"\nsize = [16, 16]\nhitbox = { x = 0, y = 0, w = 16, h = 16 }\n\n[entities.guest.board_sprite]\nslot = \"sprites\"\npicture = { number = 3 }",
            )
        } else {
            board_model("")
        };
        std::fs::write(game.join(gp_model::MODEL_FILE), model).unwrap();
        let home = d.path().join("home");
        let paths = crate::test_paths(&home);
        let ldir = crate::theme_kit::local_dir(&paths, "cab");
        std::fs::create_dir_all(&ldir).unwrap();
        let codes: Vec<String> = parts
            .iter()
            .filter_map(|p| p.picture.rsplit_once('-').map(|(_, c)| c.to_owned()))
            .collect();
        let local = Local {
            board_bodies: parts
                .iter()
                .map(|p| (p.picture.clone(), [0, 0, 32, 32]))
                .collect(),
            board_frames: if guest {
                [
                    ("entity.player".to_owned(), codes.clone()),
                    ("entity.guest".to_owned(), codes),
                ]
                .into()
            } else {
                Default::default()
            },
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();
        let out = d.path().join("theme-out");
        std::fs::create_dir_all(out.join("theme")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
        let art_path = out.join("theme/art.txt");
        std::fs::write(&art_path, art).unwrap();
        if let Some(r) = record {
            std::fs::write(out.join("theme/made-from.txt"), r).unwrap();
        }
        for (f, png) in files {
            let at = out.join("theme").join(f);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, png).unwrap();
        }
        let sheets = d.path().join("sheets");
        std::fs::create_dir_all(&sheets).unwrap();
        let mut img = gp_theme::pix::Rgba::new(grid[0], grid[1]);
        for y in 0..grid[1] {
            for x in 0..grid[0] {
                let c = if fill(x, y) {
                    [0, 200, 0, 255]
                } else {
                    [255, 0, 255, 255]
                };
                img.set(x, y, c);
            }
        }
        std::fs::write(sheets.join("grid.png"), img.png()).unwrap();
        if enhanced {
            std::fs::create_dir_all(sheets.join("cells")).unwrap();
            std::fs::write(sheets.join("cells/R01.enhanced.json"), "{}").unwrap();
        }
        let manifest = Manifest {
            format: SHEETS_FORMAT.into(),
            game: "cab".into(),
            style: None,
            key: "#FF00FF".into(),
            refs: Vec::new(),
            sheets: vec![Sheet {
                id: "sheet-01".into(),
                image: "grid.png".into(),
                size: grid,
                scale: 1,
                model: "gen4_image".into(),
                prompts: BTreeMap::new(),
                out: "grid.png".into(),
                refs: Vec::new(),
                cells: vec![SheetCell {
                    cell: "R01".into(),
                    slot: "entity.player".into(),
                    label: "a pose".into(),
                    frames: vec![0],
                    frame_names: vec!["02".into()],
                    rect: [0, 0, grid[0], grid[1]],
                    body,
                    size,
                    anchor: String::new(),
                    baseline: body[1] + body[3],
                    pose: String::new(),
                    keep: None,
                    pictures: Vec::new(),
                    parts: parts.to_vec(),
                    mirrored: Vec::new(),
                    member: None,
                    unworded: false,
                    only: Vec::new(),
                }],
            }],
            pictures: Vec::new(),
            code: Vec::new(),
        };
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        let said = crate::theme_fit_large::fit_large(
            &game,
            &sheets,
            &out,
            Some(1),
            None,
            crate::theme_fit_large::FitBy::default(),
            bank,
            only,
            None,
            None,
            None,
            &paths,
        )
        .unwrap_or_else(|e| panic!("the fit: {e:#}"));
        let art = std::fs::read_to_string(&art_path).unwrap();
        (d, art, out, said)
    }

    /// The row theme-fit-only-redraws-hand-placed-picture's measure: `gp
    /// theme fit --large --only R01` of a figure an earlier fit made both
    /// parts of (made-from.txt's `cell` line), where art.txt now draws one
    /// of them from a picture placed by hand, fits the other again and
    /// leaves the hand-placed one's `pic` line and file alone; made-from.txt
    /// keeps its header note and another pose's lines. A pose of the
    /// hand-placed part alone fits nothing and is no error.
    #[test]
    fn a_refit_of_one_pose_keeps_a_hand_placed_picture_and_the_records_other_lines() {
        let art = "gp-art 1\n\
                   # hilltop: the lamp is drawn by hand\n\
                   pic sprite-player-02 art/obj/lamp-02.png 32 32 0 0\n\
                   pic sprite-player-03 art/sprite-player-03.png 32 32 0 0\n";
        let record = "gp-made-from 1\n\
                      # The hilltop theme's record: the lamp was placed by hand.\n\
                      sheets /nowhere/sheets.json\n\
                      cell sheet-01 R01 sprite-player-02 sprite-player-03\n\
                      fit model sprite-player-02 sprite-player-03\n\
                      kept sprite-player-09 (R02's; R03 shares it)\n\
                      locked R04 (approved pose)\n";
        let part = |n: &str, at: [u32; 2]| FigurePart {
            picture: n.into(),
            at,
            flip: false,
        };
        let only = ["R01".to_owned()];
        // The figure with a border of the key round it.
        let fill = |x: u32, y: u32| (2..30).contains(&x) && y >= 2;
        let (_d, after, out) = figure_fit_with(
            &[
                part("sprite-player-02", [0, 0]),
                part("sprite-player-03", [0, 32]),
            ],
            ([32, 64], [32, 66], [0, 0, 32, 64]),
            &fill,
            false,
            (art, None, false),
            (Some(record), &only),
        );
        let lines: Vec<&str> = after.lines().collect();
        assert!(
            lines.contains(&"pic sprite-player-02 art/obj/lamp-02.png 32 32 0 0"),
            "the hand-placed picture's line went:\n{after}"
        );
        assert!(
            lines.contains(&"# hilltop: the lamp is drawn by hand"),
            "{after}"
        );
        assert!(
            !out.join("theme/art/sprite-player-02.png").exists(),
            "the fit drew the hand-placed picture:\n{after}"
        );
        assert!(
            out.join("theme/art/sprite-player-03.png").exists(),
            "the other part wasn't fitted again:\n{after}"
        );
        let rec = std::fs::read_to_string(out.join("theme/made-from.txt")).unwrap();
        let rec_lines: Vec<&str> = rec.lines().collect();
        for kept in [
            "# The hilltop theme's record: the lamp was placed by hand.",
            "kept sprite-player-09 (R02's; R03 shares it)",
            "locked R04 (approved pose)",
            "cell sheet-01 R01 sprite-player-02",
            "cell sheet-01 R01 sprite-player-03",
        ] {
            assert!(rec_lines.contains(&kept), "no `{kept}` in:\n{rec}");
        }
        assert_eq!(
            rec_lines
                .iter()
                .filter(|l| l.starts_with("sheets "))
                .count(),
            1,
            "{rec}"
        );

        // A pose of the hand-placed part alone fits nothing, as no error.
        let (_d, after, out) = figure_fit_with(
            &[part("sprite-player-02", [0, 0])],
            ([32, 32], [32, 34], [0, 0, 32, 32]),
            &fill,
            false,
            (art, None, false),
            (Some(record), &only),
        );
        assert!(
            after.contains("pic sprite-player-02 art/obj/lamp-02.png 32 32 0 0"),
            "{after}"
        );
        let rec = std::fs::read_to_string(out.join("theme/made-from.txt")).unwrap();
        assert!(
            rec.lines().all(|l| l != "cell sheet-01 R01"),
            "a cell line naming nothing:\n{rec}"
        );
    }

    /// GitHub issue 239: a theme script wrote a recolour of each part of
    /// pose R01 in colour bank 1 under the fit's own file name
    /// (art/sprite-player-02-bank1.png), drew it with a plain `pic` line and
    /// named it `placed` in made-from.txt, with no `cell` line. A whole fit
    /// keeps the recolours and says so, naming the cell and `--only`. A fit
    /// with `--only R01`, as APPROVE and `gp theme refit` run it, writes both
    /// from the pose's picture: the files are the pose's, the `pic` lines
    /// stay, and made-from.txt has the pose's `cell` and `fit` lines and
    /// no longer names the two as placed (its third placed name stays).
    /// Before, the `--only` fit kept both recolours too, wrote no `cell`
    /// line, and said nothing.
    #[test]
    fn an_approved_poses_parts_are_fitted_over_a_recolour_placed_under_the_fits_file() {
        let art = "gp-art 1\n\
                   pic sprite-player-02@1 art/sprite-player-02-bank1.png 32 32 0 0\n\
                   pic sprite-player-03@1 art/sprite-player-03-bank1.png 32 32 0 0\n";
        let record = "gp-made-from 1\n\
                      sheets /nowhere/sheets.json\n\
                      placed sprite-player-02@1 sprite-player-03@1 sprite-player-07@1\n";
        let mut red = gp_theme::pix::Rgba::new(32, 32);
        red.pixels.fill([200, 0, 0, 255]);
        let recolours = [
            ("art/sprite-player-02-bank1.png", red.png()),
            ("art/sprite-player-03-bank1.png", red.png()),
        ];
        let part = |n: &str, at: [u32; 2]| FigurePart {
            picture: n.into(),
            at,
            flip: false,
        };
        let parts = [
            part("sprite-player-02", [0, 0]),
            part("sprite-player-03", [0, 32]),
        ];
        let fill = |x: u32, y: u32| (2..30).contains(&x) && y >= 2;
        let dims = ([32, 64], [32, 66], [0, 0, 32, 64]);
        let pixel = |out: &std::path::Path, f: &str| {
            gp_theme::pix::Rgba::load(&out.join("theme").join(f))
                .unwrap()
                .get(16, 16)
        };

        // A whole fit keeps them, and says which and why.
        let (_d, after, out, said) = figure_fit_said(
            &parts,
            dims,
            &fill,
            false,
            (art, Some(1), false),
            (Some(record), &[]),
            &recolours,
        );
        for (f, _) in &recolours {
            assert_eq!(pixel(&out, f), [200, 0, 0, 255], "{f}:\n{after}");
        }
        let left = said.json["not_written"].as_array().unwrap();
        assert_eq!(left.len(), 2, "{}", said.json);
        assert_eq!(left[0]["cell"], "R01");
        assert_eq!(left[0]["picture"], "sprite-player-02@1");
        let why = left[0]["why"].as_str().unwrap();
        assert!(
            why.contains("art/sprite-player-02-bank1.png") && why.contains("--only R01"),
            "{why}"
        );
        assert!(
            said.text
                .contains("warning: 2 pictures of the poses fitted now not written"),
            "{}",
            said.text
        );

        // The pose's own fit, as its approval runs it, writes them.
        let only = ["R01".to_owned()];
        let (_d, after, out, said) = figure_fit_said(
            &parts,
            dims,
            &fill,
            false,
            (art, Some(1), false),
            (Some(record), &only),
            &recolours,
        );
        for (f, _) in &recolours {
            assert_eq!(pixel(&out, f), [0, 200, 0, 255], "{f}:\n{after}");
        }
        assert_eq!(said.json["not_written"], serde_json::json!([]));
        assert!(!said.text.contains("not written"), "{}", said.text);
        let lines: Vec<&str> = after.lines().collect();
        for l in [
            "pic sprite-player-02@1 art/sprite-player-02-bank1.png 32 32 0 0",
            "pic sprite-player-03@1 art/sprite-player-03-bank1.png 32 32 0 0",
        ] {
            assert!(lines.contains(&l), "no `{l}` in:\n{after}");
        }
        let rec = std::fs::read_to_string(out.join("theme/made-from.txt")).unwrap();
        let rec_lines: Vec<&str> = rec.lines().collect();
        for l in [
            "cell sheet-01 R01 sprite-player-02@1 sprite-player-03@1",
            "fit model sprite-player-02@1 sprite-player-03@1",
            "placed sprite-player-07@1",
        ] {
            assert!(rec_lines.contains(&l), "no `{l}` in:\n{rec}");
        }
        assert_eq!(
            rec_lines.iter().filter(|l| l.starts_with("placed")).count(),
            1,
            "{rec}"
        );
    }

    /// GitHub issue 239, what stays: a part the theme draws from a file of
    /// its own (art/obj/lamp.png, placed by hand) keeps that file and line
    /// even in a fit with `--only R01`, as its approval runs it, while the
    /// pose's other part is fitted; the fit names the part it left, its
    /// cell and the file, in its report and its JSON, and made-from.txt
    /// still says the lamp was placed.
    #[test]
    fn a_hand_placed_part_with_a_file_of_its_own_stays_and_the_fit_says_so() {
        let art = "gp-art 1\n\
                   pic sprite-player-02@1 art/obj/lamp.png 32 32 0 0\n\
                   pic sprite-player-03@1 art/sprite-player-03-bank1.png 32 32 0 0\n";
        let record = "gp-made-from 1\n\
                      sheets /nowhere/sheets.json\n\
                      placed sprite-player-02@1\n\
                      cell sheet-01 R01 sprite-player-03@1\n";
        let mut red = gp_theme::pix::Rgba::new(32, 32);
        red.pixels.fill([200, 0, 0, 255]);
        let files = [
            ("art/obj/lamp.png", red.png()),
            ("art/sprite-player-03-bank1.png", red.png()),
        ];
        let part = |n: &str, at: [u32; 2]| FigurePart {
            picture: n.into(),
            at,
            flip: false,
        };
        let only = ["R01".to_owned()];
        let (_d, after, out, said) = figure_fit_said(
            &[
                part("sprite-player-02", [0, 0]),
                part("sprite-player-03", [0, 32]),
            ],
            ([32, 64], [32, 66], [0, 0, 32, 64]),
            &|x, y| (2..30).contains(&x) && y >= 2,
            false,
            (art, Some(1), false),
            (Some(record), &only),
            &files,
        );
        assert_eq!(
            std::fs::read(out.join("theme/art/obj/lamp.png")).unwrap(),
            red.png(),
            "the fit drew over the hand-placed lamp:\n{after}"
        );
        assert!(
            !out.join("theme/art/sprite-player-02-bank1.png").exists(),
            "{after}"
        );
        assert!(
            after
                .lines()
                .any(|l| l == "pic sprite-player-02@1 art/obj/lamp.png 32 32 0 0"),
            "{after}"
        );
        let fitted =
            gp_theme::pix::Rgba::load(&out.join("theme/art/sprite-player-03-bank1.png")).unwrap();
        assert_eq!(fitted.get(16, 16), [0, 200, 0, 255], "{after}");
        let left = said.json["not_written"].as_array().unwrap();
        assert_eq!(left.len(), 1, "{}", said.json);
        assert_eq!(left[0]["cell"], "R01");
        assert_eq!(left[0]["picture"], "sprite-player-02@1");
        let why = left[0]["why"].as_str().unwrap();
        assert!(why.contains("art/obj/lamp.png"), "{why}");
        assert!(
            said.text
                .contains("R01 sprite-player-02@1: art.txt draws it from art/obj/lamp.png"),
            "{}",
            said.text
        );
        let rec = std::fs::read_to_string(out.join("theme/made-from.txt")).unwrap();
        assert!(
            rec.lines().any(|l| l == "placed sprite-player-02@1"),
            "{rec}"
        );
        assert!(
            rec.lines()
                .any(|l| l == "cell sheet-01 R01 sprite-player-03@1"),
            "{rec}"
        );
    }

    /// A made-up board for GitHub issue 105 and a rooftop theme of it with
    /// `art` as its art.txt and `rec` as its made-from.txt: the player's
    /// cell R01 and the guest's cell B01 each list the cup, sprite code 03,
    /// under their own name, and a third entity, the shelf, shows the cup's
    /// code and no other picture of either figure. Gives the game, the
    /// sheets, the theme's folder and the paths.
    fn shared_cup_theme(
        d: &std::path::Path,
        art: &str,
        rec: &str,
    ) -> (
        std::path::PathBuf,
        std::path::PathBuf,
        std::path::PathBuf,
        gp_evidence::Paths,
    ) {
        use crate::theme_sheet::{Manifest, SHEETS_FILE, SHEETS_FORMAT, Sheet, SheetCell};
        let game = d.join("cab");
        std::fs::create_dir_all(&game).unwrap();
        let entity = |name: &str, number: u32| {
            format!(
                "\n\n[entities.{name}]\nrole = \"npc\"\nsize = [16, 16]\nhitbox = {{ x = 0, y = 0, w = 16, h = 16 }}\n\n[entities.{name}.board_sprite]\nslot = \"sprites\"\npicture = {{ number = {number} }}"
            )
        };
        let model = board_model("").replace(
            "picture = { number = 2 }",
            &format!(
                "picture = {{ number = 2 }}{}{}",
                entity("guest", 5),
                entity("shelf", 3)
            ),
        );
        Model::parse(&model).unwrap_or_else(|e| panic!("the model: {e}"));
        std::fs::write(game.join(gp_model::MODEL_FILE), &model).unwrap();
        let home = d.join("home");
        let paths = crate::test_paths(&home);
        let ldir = crate::theme_kit::local_dir(&paths, "cab");
        std::fs::create_dir_all(&ldir).unwrap();
        let codes = |c: &[&str]| c.iter().map(|c| (*c).to_owned()).collect::<Vec<_>>();
        let local = Local {
            board_bodies: ["sprite-player-02", "sprite-player-03"]
                .iter()
                .map(|p| ((*p).to_owned(), [0, 0, 32, 32]))
                .collect(),
            // The shelf shows the cup's code alone.
            board_frames: [
                ("entity.player".to_owned(), codes(&["02", "03"])),
                ("entity.guest".to_owned(), codes(&["05", "03"])),
                ("entity.shelf".to_owned(), codes(&["03"])),
            ]
            .into(),
            ..Local::default()
        };
        std::fs::write(
            ldir.join("local.json"),
            serde_json::to_string(&local).unwrap(),
        )
        .unwrap();

        // The rooftop theme as it stands before the fit.
        let out = d.join("rooftop");
        std::fs::create_dir_all(out.join("theme/art")).unwrap();
        std::fs::write(out.join("theme").join(gp_present::looks::LOOK_FILE), "").unwrap();
        std::fs::write(out.join("theme/art.txt"), art).unwrap();
        std::fs::write(out.join("theme/made-from.txt"), rec).unwrap();

        let sheets = d.join("sheets");
        std::fs::create_dir_all(&sheets).unwrap();
        let mut img = gp_theme::pix::Rgba::new(32, 66);
        for y in 0..66 {
            for x in 0..32 {
                let c = if (2..30).contains(&x) && y >= 2 {
                    [0, 200, 0, 255]
                } else {
                    [255, 0, 255, 255]
                };
                img.set(x, y, c);
            }
        }
        std::fs::write(sheets.join("grid.png"), img.png()).unwrap();
        let cell = |cell: &str, slot: &str, parts: [&str; 2]| SheetCell {
            cell: cell.into(),
            slot: slot.into(),
            label: "a pose".into(),
            frames: vec![0],
            frame_names: vec!["02".into()],
            rect: [0, 0, 32, 66],
            body: [0, 0, 32, 64],
            size: [32, 64],
            anchor: String::new(),
            baseline: 64,
            pose: String::new(),
            keep: None,
            pictures: Vec::new(),
            parts: vec![
                FigurePart {
                    picture: parts[0].into(),
                    at: [0, 0],
                    flip: false,
                },
                FigurePart {
                    picture: parts[1].into(),
                    at: [0, 32],
                    flip: false,
                },
            ],
            mirrored: Vec::new(),
            member: None,
            unworded: false,
            only: Vec::new(),
        };
        let manifest = Manifest {
            format: SHEETS_FORMAT.into(),
            game: "cab".into(),
            style: None,
            key: "#FF00FF".into(),
            refs: Vec::new(),
            sheets: vec![Sheet {
                id: "sheet-01".into(),
                image: "grid.png".into(),
                size: [32, 66],
                scale: 1,
                model: "gen4_image".into(),
                prompts: BTreeMap::new(),
                out: "grid.png".into(),
                refs: Vec::new(),
                cells: vec![
                    cell(
                        "R01",
                        "entity.player",
                        ["sprite-player-02", "sprite-player-03"],
                    ),
                    // The guest's drinking pose: the same cup, by its name.
                    cell(
                        "B01",
                        "entity.guest",
                        ["sprite-guest-05", "sprite-guest-03"],
                    ),
                ],
            }],
            pictures: Vec::new(),
            code: Vec::new(),
        };
        std::fs::write(
            sheets.join(SHEETS_FILE),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();

        (game, sheets, out, paths)
    }

    /// GitHub issue 105: `gp theme fit --large --only R01` of a figure whose
    /// cup another figure's cell lists too (the guest's, by the same code
    /// under its own name), on a board where a third entity, the shelf,
    /// shows the cup's code and none of the figure's other pictures. An
    /// earlier fit of R01 placed the cup under the shelf's name
    /// (made-from.txt's `placed` line, a plain `pic` line). Fitting R01
    /// again, twice, makes that copy again each time: the shelf's plain
    /// `pic` line stays, its file is the new picture, and the record says
    /// `placed`. Before, the second fit wrote `not placed` and took the
    /// line away with nothing in its place, so the game drew the original's
    /// cup there.
    #[test]
    fn a_pose_fitted_again_keeps_the_copy_of_a_part_another_figure_shares() {
        let d = tempfile::tempdir().unwrap();
        // The theme as an earlier fit of R01 left it: the cup under the
        // shelf's name too, an old blank picture.
        let (game, sheets, out, paths) = shared_cup_theme(
            d.path(),
            "gp-art 1\n\
             pic sprite-player-02 art/sprite-player-02.png 32 32 0 0\n\
             pic sprite-player-03 art/sprite-player-03.png 32 32 0 0\n\
             pic sprite-shelf-03 art/sprite-shelf-03.png 32 32 0 0\n",
            "gp-made-from 1\n\
             sheets /nowhere/sheets.json\n\
             cell sheet-01 R01 sprite-player-02 sprite-player-03\n\
             placed sprite-shelf-03\n\
             fit model sprite-player-02 sprite-player-03 sprite-shelf-03\n",
        );
        let art_path = out.join("theme/art.txt");
        let rec_path = out.join("theme/made-from.txt");
        let blank = gp_theme::pix::Rgba::new(32, 32).png();
        for n in ["sprite-player-02", "sprite-player-03", "sprite-shelf-03"] {
            std::fs::write(out.join(format!("theme/art/{n}.png")), &blank).unwrap();
        }
        let only = ["R01".to_owned()];
        for time in ["first", "second"] {
            crate::theme_fit_large::fit_large(
                &game,
                &sheets,
                &out,
                Some(1),
                None,
                crate::theme_fit_large::FitBy::default(),
                None,
                &only,
                None,
                None,
                None,
                &paths,
            )
            .unwrap_or_else(|e| panic!("the {time} fit: {e:#}"));
            let art = std::fs::read_to_string(&art_path).unwrap();
            assert!(
                art.lines()
                    .any(|l| l == "pic sprite-shelf-03 art/sprite-shelf-03.png 32 32 0 0"),
                "the {time} fit of R01 took the cup's line under the shelf's name away:\n{art}"
            );
            let rec = std::fs::read_to_string(&rec_path).unwrap();
            assert!(
                rec.lines().any(|l| l == "placed sprite-shelf-03"),
                "the {time} fit:\n{rec}"
            );
            assert!(!rec.contains("not placed sprite-shelf-03"), "{rec}");
            // The copy is this fit's picture, not the old blank one.
            let pic =
                gp_theme::pix::Rgba::load(&out.join("theme/art/sprite-shelf-03.png")).unwrap();
            assert_eq!(
                pic.get(16, 16),
                [0, 200, 0, 255],
                "the {time} fit:\n{art}\n{rec}"
            );
            // The guest's own name of the cup is the guest's cell's: the
            // player's cup goes beside it, held to the player's figure.
            assert!(
                art.lines()
                    .any(|l| l.starts_with("#+ with sprite-player-02 pic sprite-guest-03 ")),
                "{art}"
            );
            assert!(
                art.lines().all(|l| !l.starts_with("pic sprite-guest-03 ")),
                "{art}"
            );
        }
    }

    /// One fit of pose R01 of the shared-cup theme at scale 1.
    fn fit_r01(
        game: &std::path::Path,
        sheets: &std::path::Path,
        out: &std::path::Path,
        paths: &gp_evidence::Paths,
    ) -> anyhow::Result<crate::Outcome> {
        crate::theme_fit_large::fit_large(
            game,
            sheets,
            out,
            Some(1),
            None,
            crate::theme_fit_large::FitBy::default(),
            None,
            &["R01".to_owned()],
            None,
            None,
            None,
            paths,
        )
    }

    /// GitHub issue 124, the scene copies: art.txt draws the cup under
    /// the shelf's name from the fit's own file for that name, the record
    /// says nothing of that name, and the local kit's frames of the shelf
    /// do not show the cup's code, so the kit never leads the fit there.
    /// Fitting R01 again, twice, makes that copy again from this fit: its
    /// file is the new picture, the record says `placed` with the name on
    /// the `fit` line, and the record alone then says it is R01's.
    /// Before, the copy kept the picture of whichever fit first made it.
    /// A picture of the same code the record gives to a cut (`placed`,
    /// on no `fit` line) and one drawn from a file of its own stay.
    #[test]
    fn a_copy_art_txt_draws_from_the_fits_file_is_fitted_again_without_the_kits_frames() {
        let d = tempfile::tempdir().unwrap();
        let (game, sheets, out, paths) = shared_cup_theme(
            d.path(),
            "gp-art 1\n\
             pic sprite-player-02 art/sprite-player-02.png 32 32 0 0\n\
             pic sprite-player-03 art/sprite-player-03.png 32 32 0 0\n\
             pic sprite-shelf-03 art/sprite-shelf-03.png 32 32 0 0\n\
             pic sprite-crate-03 art/sprite-crate-03.png 32 32 0 0\n\
             pic sprite-rack-03 art/hand/rack.png 32 32 0 0\n",
            "gp-made-from 1\n\
             sheets /nowhere/sheets.json\n\
             cell sheet-01 R01 sprite-player-02 sprite-player-03\n\
             placed sprite-crate-03\n\
             fit model sprite-player-02 sprite-player-03\n",
        );
        // The kit's frames of the shelf show another code only.
        let local = crate::theme_kit::local_dir(&paths, "cab").join("local.json");
        let mut l: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&local).unwrap()).unwrap();
        l["board_frames"]["entity.shelf"] = serde_json::json!(["07"]);
        std::fs::write(&local, l.to_string()).unwrap();
        let blank = gp_theme::pix::Rgba::new(32, 32).png();
        std::fs::create_dir_all(out.join("theme/art/hand")).unwrap();
        for f in [
            "art/sprite-player-02.png",
            "art/sprite-player-03.png",
            "art/sprite-shelf-03.png",
            "art/sprite-crate-03.png",
            "art/hand/rack.png",
        ] {
            std::fs::write(out.join("theme").join(f), &blank).unwrap();
        }
        for time in ["first", "second"] {
            fit_r01(&game, &sheets, &out, &paths)
                .unwrap_or_else(|e| panic!("the {time} fit: {e:#}"));
            let art = std::fs::read_to_string(out.join("theme/art.txt")).unwrap();
            let rec = std::fs::read_to_string(out.join("theme/made-from.txt")).unwrap();
            assert_eq!(
                art.lines()
                    .filter(|l| *l == "pic sprite-shelf-03 art/sprite-shelf-03.png 32 32 0 0")
                    .count(),
                1,
                "the {time} fit:\n{art}"
            );
            let pic =
                gp_theme::pix::Rgba::load(&out.join("theme/art/sprite-shelf-03.png")).unwrap();
            assert_eq!(
                pic.get(16, 16),
                [0, 200, 0, 255],
                "the {time} fit left the shelf's copy as it was:\n{art}\n{rec}"
            );
            assert!(
                rec.lines().any(|l| l == "placed sprite-shelf-03"),
                "the {time} fit:\n{rec}"
            );
            assert!(
                rec.lines()
                    .any(|l| l == "fit model sprite-player-02 sprite-player-03 sprite-shelf-03"),
                "the {time} fit:\n{rec}"
            );
            // The record alone says whose the copy is.
            let cells = crate::theme_fit_large::copies_cells(&rec);
            assert_eq!(
                cells.get("sprite-shelf-03").map(String::as_str),
                Some("R01"),
                "{rec}"
            );
            // A cut's picture and one from a file of its own stay.
            for f in ["art/sprite-crate-03.png", "art/hand/rack.png"] {
                assert_eq!(
                    std::fs::read(out.join("theme").join(f)).unwrap(),
                    blank,
                    "the {time} fit changed {f}"
                );
            }
            assert!(!rec.contains("placed sprite-rack-03"), "{rec}");
            assert!(!cells.contains_key("sprite-crate-03"), "{rec}");
        }
    }

    /// GitHub issue 217: a plain line of a name the theme also draws in
    /// a colour bank is the picture of the other banks' figures of that
    /// code, and a fit makes no copy of its pose there.
    #[test]
    fn no_copy_goes_to_a_plain_line_whose_name_has_banked_lines() {
        let d = tempfile::tempdir().unwrap();
        let (game, sheets, out, paths) = shared_cup_theme(
            d.path(),
            "gp-art 1\n\
             pic sprite-player-02 art/sprite-player-02.png 32 32 0 0\n\
             pic sprite-player-03 art/sprite-player-03.png 32 32 0 0\n\
             pic sprite-shelf-03 art/sprite-shelf-03.png 32 32 0 0\n\
             pic sprite-shelf-03@3 art/sprite-shelf-03-bank3.png 32 32 0 0\n",
            "gp-made-from 1\n\
             sheets /nowhere/sheets.json\n\
             cell sheet-01 R01 sprite-player-02 sprite-player-03\n\
             fit model sprite-player-02 sprite-player-03\n",
        );
        let local = crate::theme_kit::local_dir(&paths, "cab").join("local.json");
        let mut l: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&local).unwrap()).unwrap();
        l["board_frames"]["entity.shelf"] = serde_json::json!(["07"]);
        std::fs::write(&local, l.to_string()).unwrap();
        let blank = gp_theme::pix::Rgba::new(32, 32).png();
        for f in [
            "art/sprite-player-02.png",
            "art/sprite-player-03.png",
            "art/sprite-shelf-03.png",
            "art/sprite-shelf-03-bank3.png",
        ] {
            std::fs::write(out.join("theme").join(f), &blank).unwrap();
        }
        fit_r01(&game, &sheets, &out, &paths).unwrap();
        let rec = std::fs::read_to_string(out.join("theme/made-from.txt")).unwrap();
        assert_eq!(
            std::fs::read(out.join("theme/art/sprite-shelf-03.png")).unwrap(),
            blank,
            "{rec}"
        );
        assert!(!rec.contains("sprite-shelf-03"), "{rec}");
    }

    /// GitHub issue 124, the second case: art.txt draws a pose's parts
    /// through one composed picture, hung on one part, and draws the
    /// other part as nothing. The fit's own files of the two parts are in
    /// the theme from an earlier fit, and no line draws them. Fitting the
    /// pose again writes each of those files from the new pick and leaves
    /// art.txt's lines, the composed picture and the blank as they are,
    /// with no `cell` line and no empty `fit` line in the record, and its
    /// report names the files. Before, the fit wrote nothing for the
    /// pose, so a record built from the parts took the earlier pick's. A
    /// part with no file of the fit's in the theme gets none.
    #[test]
    fn a_pose_drawn_through_a_composed_picture_still_has_its_fitted_parts_written() {
        let d = tempfile::tempdir().unwrap();
        let art = "gp-art 1\n\
             pic sprite-player-02 art/close/whole.png 32 64 0 0\n\
             pic sprite-player-03 art/obj/blank.png 32 32 0 0\n";
        let (game, sheets, out, paths) = shared_cup_theme(
            d.path(),
            art,
            "gp-made-from 1\nsheets /nowhere/sheets.json\nmade-with a-model\n",
        );
        let theme = out.join("theme");
        let blank = gp_theme::pix::Rgba::new(32, 32).png();
        std::fs::create_dir_all(theme.join("art/close")).unwrap();
        std::fs::create_dir_all(theme.join("art/obj")).unwrap();
        let whole = gp_theme::pix::Rgba::new(32, 64).png();
        std::fs::write(theme.join("art/close/whole.png"), &whole).unwrap();
        std::fs::write(theme.join("art/obj/blank.png"), &blank).unwrap();
        // Only the first part's file is there yet.
        std::fs::write(theme.join("art/sprite-player-02.png"), &blank).unwrap();
        let o = fit_r01(&game, &sheets, &out, &paths).unwrap();
        let part = |n: &str| gp_theme::pix::Rgba::load(&theme.join(format!("art/{n}.png")));
        assert_eq!(
            part("sprite-player-02").unwrap().get(16, 16),
            [0, 200, 0, 255]
        );
        assert!(
            !theme.join("art/sprite-player-03.png").exists(),
            "a part with no file of the fit's got one"
        );
        assert!(
            o.text.contains(
                "1 fitted part the theme draws through another picture written again as a file only, with no line of art.txt changed: art/sprite-player-02.png."
            ),
            "{}",
            o.text
        );
        // Both parts' files there, as an earlier fit left them.
        std::fs::write(theme.join("art/sprite-player-02.png"), &blank).unwrap();
        std::fs::write(theme.join("art/sprite-player-03.png"), &blank).unwrap();
        let o = fit_r01(&game, &sheets, &out, &paths).unwrap();
        for n in ["sprite-player-02", "sprite-player-03"] {
            assert_eq!(part(n).unwrap().get(16, 16), [0, 200, 0, 255], "{n}");
        }
        assert!(
            o.text.contains("2 fitted parts the theme draws"),
            "{}",
            o.text
        );
        // What the game draws is as it was, and so are its lines.
        let after = std::fs::read_to_string(theme.join("art.txt")).unwrap();
        for l in art.lines().skip(1) {
            assert_eq!(
                after.lines().filter(|x| *x == l).count(),
                1,
                "{l}:\n{after}"
            );
        }
        assert!(!after.contains("art/sprite-player-0"), "{after}");
        assert_eq!(
            std::fs::read(theme.join("art/close/whole.png")).unwrap(),
            whole
        );
        assert_eq!(
            std::fs::read(theme.join("art/obj/blank.png")).unwrap(),
            blank
        );
        let rec = std::fs::read_to_string(theme.join("made-from.txt")).unwrap();
        assert!(
            rec.lines()
                .all(|l| !l.starts_with("cell ") && !l.starts_with("fit ")),
            "{rec}"
        );
        assert!(rec.contains("made-with a-model\n"), "{rec}");
    }

    /// GitHub issue 105, the rest: a fit of one pose takes no plain `pic`
    /// line away. The theme has four plain lines for the cup that were put
    /// in by hand, none with a `placed` record: under the shelf's name, plain
    /// and in colour bank 3, each with a file of its own, and under the
    /// player's own name of it and the guest's in bank 3, each naming the
    /// picture the fit makes. Fitting the guest's pose B01 into bank 3 and
    /// the player's pose R01, each twice, leaves the four lines: the fit
    /// writes each figure's own cup held to its figure (`#+ with`), which
    /// draws only where that figure is, and makes no copy for the shelf, so
    /// the shelf's lines and files are as they were and the figures' plain
    /// lines draw the fit's new picture. Before, the first fit took out the
    /// plain line of each name it wrote held and of each name it didn't
    /// place, and the game drew the original's cup there.
    #[test]
    fn a_fit_keeps_the_plain_lines_written_by_hand_for_a_part_figures_share() {
        let d = tempfile::tempdir().unwrap();
        // The shelf's: no fit writes these names.
        let shelf = [
            "pic sprite-shelf-03 art/hand/shelf-cup.png 32 32 0 0",
            "pic sprite-shelf-03@3 art/hand/shelf-cup-3.png 32 32 0 0",
        ];
        // The figures' own: beside the held line, as what draws elsewhere.
        let own = [
            "pic sprite-player-03 art/sprite-player-03.png 32 32 0 0",
            "pic sprite-guest-03@3 art/sprite-guest-03-bank3.png 32 32 0 0",
        ];
        let (game, sheets, out, paths) = shared_cup_theme(
            d.path(),
            &format!(
                "gp-art 1\n\
                 pic sprite-player-02 art/sprite-player-02.png 32 32 0 0\n\
                 #+ with sprite-player-02 pic sprite-player-03 art/sprite-player-03.png 32 32 0 0\n\
                 pic sprite-guest-05@3 art/sprite-guest-05-bank3.png 32 32 0 0\n\
                 #+ with sprite-guest-05@3 pic sprite-guest-03@3 art/sprite-guest-03-bank3.png 32 32 0 0\n\
                 {}\n{}\n",
                shelf.join("\n"),
                own.join("\n")
            ),
            // Earlier fits made each pose's own pictures; nothing says
            // `placed` for the shelf's names.
            "gp-made-from 1\n\
             sheets /nowhere/sheets.json\n\
             cell sheet-01 R01 sprite-player-02 sprite-player-03\n\
             fit model sprite-player-02 sprite-player-03\n\
             cell sheet-01 B01 sprite-guest-05@3 sprite-guest-03@3\n\
             fit model sprite-guest-05@3 sprite-guest-03@3\n",
        );
        let art_path = out.join("theme/art.txt");
        let rec_path = out.join("theme/made-from.txt");
        let file_of = |line: &str| out.join("theme").join(line.split(' ').nth(2).unwrap());
        let blank = gp_theme::pix::Rgba::new(32, 32).png();
        for n in ["sprite-player-02", "sprite-guest-05-bank3"] {
            std::fs::write(out.join(format!("theme/art/{n}.png")), &blank).unwrap();
        }
        for line in &own {
            std::fs::write(file_of(line), &blank).unwrap();
        }
        // The shelf's pictures, a colour each.
        std::fs::create_dir_all(out.join("theme/art/hand")).unwrap();
        for (i, line) in shelf.iter().enumerate() {
            let mut img = gp_theme::pix::Rgba::new(32, 32);
            img.set(1, 1, [200, 10 * (i as u8 + 1), 0, 255]);
            std::fs::write(file_of(line), img.png()).unwrap();
        }
        let before: Vec<Vec<u8>> = shelf
            .iter()
            .map(|l| std::fs::read(file_of(l)).unwrap())
            .collect();

        for (time, cell, bank, held, plain) in [
            ("first", "B01", Some(3), "sprite-guest-05@3", own[1]),
            ("second", "B01", Some(3), "sprite-guest-05@3", own[1]),
            ("first", "R01", None, "sprite-player-02", own[0]),
            ("second", "R01", None, "sprite-player-02", own[0]),
        ] {
            crate::theme_fit_large::fit_large(
                &game,
                &sheets,
                &out,
                Some(1),
                None,
                crate::theme_fit_large::FitBy::default(),
                bank,
                &[cell.to_owned()],
                None,
                None,
                None,
                &paths,
            )
            .unwrap_or_else(|e| panic!("the {time} fit of {cell}: {e:#}"));
            let art = std::fs::read_to_string(&art_path).unwrap();
            let rec = std::fs::read_to_string(&rec_path).unwrap();
            for line in shelf.iter().chain(&own) {
                assert_eq!(
                    art.lines().filter(|l| l == line).count(),
                    1,
                    "the {time} fit of {cell} and `{line}`:\n{art}\n{rec}"
                );
            }
            for (line, was) in shelf.iter().zip(&before) {
                assert_eq!(
                    &std::fs::read(file_of(line)).unwrap(),
                    was,
                    "the {time} fit of {cell} changed the file of `{line}`"
                );
            }
            // The fit wrote its own figure's cup, held to the figure, and
            // the plain line beside it draws the same new picture.
            assert!(
                art.lines()
                    .any(|l| l == plain.replacen("pic ", &format!("#+ with {held} pic "), 1)),
                "the {time} fit of {cell}:\n{art}\n{rec}"
            );
            let pic = gp_theme::pix::Rgba::load(&file_of(plain)).unwrap();
            assert_eq!(
                pic.get(16, 16),
                [0, 200, 0, 255],
                "the {time} fit of {cell}:\n{art}\n{rec}"
            );
        }
    }

    /// The row fit-cuts-an-enhanced-picture-with-the-board-mugs-box's
    /// measure: the theme clears every pen of a box of the player's sprite
    /// (the original's prop), some pens of another, and lays its own prop
    /// over it; a guest draws the same code and is cut by the same box.
    /// A cell an enhance run pasted, fitted plain and into a bank, writes
    /// the model's pixels inside both boxes as the model drew them, in the
    /// player's picture and the guest's copy. Without a record beside it,
    /// the same cell's guest copy is cut by the box.
    #[test]
    fn an_enhanced_cell_keeps_its_pixels_in_the_boxes_the_theme_cuts() {
        let clear: Vec<String> = (1..16).map(|p| format!("{p}=-")).collect();
        let art = format!(
            "gp-art 1\n\
             #+ recolor sprite-player-02 box=18,3,31,11 {all}\n\
             #+ recolor sprite-player-02 box=19,13,23,16 2=- 10=-\n\
             also sprite-player-02 art/prop.png 32 32 0 0\n\
             #+ recolor sprite-guest-02 box=18,3,31,11 {all}\n",
            all = clear.join(" ")
        );
        let parts = [FigurePart {
            picture: "sprite-player-02".into(),
            at: [0, 0],
            flip: false,
        }];
        // The figure fills the cell but for a column at each side: the
        // model's long nose runs into the box.
        let fill = |x: u32, _y: u32| (2..30).contains(&x);
        for bank in [None, Some(3)] {
            let (_d, after, out) = figure_fit_in(
                &parts,
                ([32, 32], [32, 32], [0, 0, 32, 32]),
                &fill,
                true,
                (&art, bank, true),
            );
            let at = |n: &str| match bank {
                Some(b) => format!("{n}@{b}"),
                None => n.to_owned(),
            };
            for name in [at("sprite-player-02"), at("sprite-guest-02")] {
                let pic = banked_pic(&after, &out, &name);
                let rows = green_rows(&pic);
                assert!(
                    rows.iter().all(|r| *r == Some((2, 29))),
                    "{name}: every row as the model drew it, inside the boxes too: {rows:?}\n{after}"
                );
            }
        }
        // Not enhanced, the guest's copy is cut by its box (its own
        // rules, fit-bank-copies-to-scene-entity), as before; the player's
        // rules moved to another name, so it needs no board to fit.
        let (_d, after, out) = figure_fit_in(
            &parts,
            ([32, 32], [32, 32], [0, 0, 32, 32]),
            &fill,
            false,
            (
                &art.replace("sprite-player-02", "sprite-hiker-02"),
                None,
                true,
            ),
        );
        let guest = banked_pic(&after, &out, "sprite-guest-02");
        assert_eq!(green_rows(&guest)[5], Some((2, 17)), "{after}");
    }

    /// The rows of a fitted picture holding green, as `(first, last)`
    /// column of each, top to bottom.
    fn green_rows(img: &gp_theme::pix::Rgba) -> Vec<Option<(u32, u32)>> {
        (0..img.height)
            .map(|y| {
                let xs: Vec<u32> = (0..img.width)
                    .filter(|&x| img.get(x, y) == [0, 200, 0, 255])
                    .collect();
                Some((*xs.first()?, *xs.last()?))
            })
            .collect()
    }

    /// The row fit-keeps-pixels-past-sprite-boxes's measure: a figure of
    /// two 32 by 32 parts, one over the other, drawn 3 pixels over the
    /// original's body (a round head over a flat one) is fitted with those
    /// pixels: the top part's picture 35 tall, its `pic` line 32 35 0 -3,
    /// the figure at its size (the box's top to its feet the body's
    /// height); the part under it as it was. The same for a cell an
    /// enhance run pasted, kept where it sits.
    #[test]
    fn a_figure_drawn_over_its_parts_boxes_keeps_those_pixels() {
        for enhanced in [false, true] {
            figure_drawn_over_its_boxes(enhanced);
        }
    }

    fn figure_drawn_over_its_boxes(enhanced: bool) {
        // The grid: the original's body 32 by 64 from row 4, the figure
        // from row 1 to its feet on the body's bottom, columns 4 to 27.
        let (_d, art, out) = figure_fit(
            &[("sprite-player-02", [0, 0]), ("sprite-player-03", [0, 32])],
            [32, 64],
            [32, 72],
            [0, 4, 32, 64],
            &|x, y| (4..28).contains(&x) && (1..68).contains(&y),
            enhanced,
        );
        assert!(
            art.lines()
                .any(|l| l == "pic sprite-player-02 art/sprite-player-02.png 32 35 0 -3"),
            "{art}"
        );
        assert!(
            art.lines()
                .any(|l| l == "pic sprite-player-03 art/sprite-player-03.png 32 32 0 0"),
            "{art}"
        );
        let head = banked_pic(&art, &out, "sprite-player-02");
        assert_eq!((head.width, head.height), (32, 35));
        let rows = green_rows(&head);
        assert!(
            rows.iter().all(|r| *r == Some((4, 27))),
            "every row of the head's picture, the 3 over its box first, is the figure's: {rows:?}"
        );
        let legs = banked_pic(&art, &out, "sprite-player-03");
        assert_eq!((legs.width, legs.height), (32, 32));
        assert!(green_rows(&legs).iter().all(|r| *r == Some((4, 27))));
    }

    /// And a part with no part over it inside the figure (a head sprite
    /// from the figure's row 32, nothing in the quarter over it, a part
    /// beside it reaching the figure's top): the figure's 3 rows over the
    /// head's box, which no part's box holds, are the head's, its `pic`
    /// line 32 35 0 -3; the parts beside it as they were.
    #[test]
    fn a_part_with_no_part_over_it_keeps_the_figure_over_its_box() {
        let (_d, art, out) = figure_fit(
            &[
                ("sprite-player-02", [32, 0]),
                ("sprite-player-03", [0, 32]),
                ("sprite-player-04", [32, 32]),
            ],
            [64, 64],
            [64, 64],
            [0, 0, 64, 64],
            &|x, y| (32..60).contains(&x) || (4..28).contains(&x) && y >= 29,
            true,
        );
        for l in [
            "pic sprite-player-03 art/sprite-player-03.png 32 35 0 -3",
            "pic sprite-player-02 art/sprite-player-02.png 32 32 0 0",
            "pic sprite-player-04 art/sprite-player-04.png 32 32 0 0",
        ] {
            assert!(art.lines().any(|a| a == l), "{l} in:\n{art}");
        }
        let head = banked_pic(&art, &out, "sprite-player-03");
        assert_eq!((head.width, head.height), (32, 35));
        let rows = green_rows(&head);
        assert!(rows.iter().all(|r| *r == Some((4, 27))), "{rows:?}");
    }

    /// The row figure-part-drawn-mirrored's measure: a made-up board draws
    /// one sprite twice side by side, the second flipped left to right (a
    /// symmetric face). The piece is one symmetric figure, its parts listed
    /// the flipped one first, and fit writes that sprite once, from the
    /// unflipped half: the left half's mark (columns 0 to 11) where it is,
    /// not the right half's (columns 52 to 63, at 20 to 31 of its box) cut
    /// as it is. The piece's arguments say which part is drawn flipped.
    #[test]
    fn a_figure_part_drawn_mirrored_is_one_picture_cut_from_its_unflipped_half() {
        let part = |x: u32, flip: bool| FigurePart {
            picture: "sprite-player-02".into(),
            at: [x, 0],
            flip,
        };
        let parts = [part(32, true), part(0, false)];
        assert_eq!(
            parts.iter().map(FigurePart::piece_arg).collect::<Vec<_>>(),
            ["sprite-player-02@32,0,flipped", "sprite-player-02@0,0"]
        );
        let (_d, art, out) = figure_fit_parts(
            &parts,
            [64, 32],
            [72, 40],
            [4, 4, 64, 32],
            &|x, y| (4..36).contains(&y) && ((4..16).contains(&x) || (56..68).contains(&x)),
            false,
        );
        let lines: Vec<&str> = art
            .lines()
            .filter(|l| l.starts_with("pic sprite-player-02 "))
            .collect();
        assert_eq!(
            lines,
            ["pic sprite-player-02 art/sprite-player-02.png 32 32 0 0"],
            "{art}"
        );
        let face = banked_pic(&art, &out, "sprite-player-02");
        let rows = green_rows(&face);
        assert_eq!(rows.len(), 32);
        assert!(
            rows.iter().all(|r| *r == Some((0, 11))),
            "every row of the face is the left half's: {rows:?}"
        );
        // Cut from a flipped part alone, the picture is flipped back.
        let mut pic = gp_theme::pix::Rgba::new(64, 32);
        for y in 0..32 {
            for x in 52..60 {
                pic.set(x, y, [0, 200, 0, 255]);
            }
        }
        let cut = crate::theme_fit_large::cut_figure(&pic, 1, &[part(32, true)], &[]);
        assert_eq!(cut.len(), 1);
        assert!(green_rows(&cut[0].1).iter().all(|r| *r == Some((4, 11))));
    }

    /// A model whose figure has one pose as two parts, neither flipped, is
    /// named by `gp theme look check`; with the second flipped it isn't.
    #[test]
    fn a_figure_of_one_picture_twice_unflipped_is_named() {
        let model = |flip: &str| {
            let text = board_model("").replace(
                "picture = { number = 2 }",
                &format!(
                    "picture = {{ number = 2 }}\nposes = [{{ name = \"face\", rows = \"lights\" }}]\nfigures = [{{ name = \"facing\", parts = [{{ pose = \"face\" }}, {{ pose = \"face\", at = [32, 0]{flip} }}] }}]"
                ),
            );
            Model::parse(&text).unwrap_or_else(|e| panic!("{e}:\n{text}"))
        };
        let named = twin_parts_unflipped(&model(""));
        assert_eq!(named.len(), 1, "{named:?}");
        assert!(named[0].contains("`facing`") && named[0].contains("flip = true"));
        assert!(twin_parts_unflipped(&model(", flip = true")).is_empty());
    }

    /// A made-up screen's cells, row by row: a tile code each, `!` after it
    /// for a cell the board draws mirrored left to right, `.` for the
    /// room's ground (a tile of one colour). All in colour bank 0.
    fn made_up_cells(rows: &[&str]) -> gp_present::art::room::Cells {
        let grid: Vec<Vec<&str>> = rows
            .iter()
            .map(|r| r.split_whitespace().collect())
            .collect();
        let cells = grid
            .iter()
            .flatten()
            .map(|c| {
                let ground = *c == ".";
                gp_present::art::room::Cell {
                    tile: if ground {
                        0
                    } else {
                        u16::from_str_radix(c.trim_end_matches('!'), 16).unwrap()
                    },
                    bank: 0,
                    prio: 0,
                    colors: if ground {
                        vec![[0, 0, 0]; 4]
                    } else {
                        vec![[9, 9, 9], [200, 90, 40], [9, 9, 9], [200, 90, 40]]
                    },
                    flip: [c.ends_with('!'), false],
                }
            })
            .collect();
        gp_present::art::room::Cells {
            cols: grid[0].len(),
            rows: grid.len(),
            size: 16,
            cells,
        }
    }

    /// The row kit-room-pieces's measure: a made-up screen of 4 by 3 cells
    /// with two tile families side by side gives two pieces, each its size
    /// in cells and its box in the room; a group that is another drawn
    /// mirrored is that piece placed mirrored; the local part of a lift
    /// lists each screen's pieces; and the kit warns of a piece the words
    /// file gives no words in its screen's `[art.pieces]`, holds those words
    /// to the denied ones and refuses them on a slot that isn't a screen.
    #[test]
    fn a_rooms_cells_are_grouped_into_pieces_by_tile_family() {
        // A counter of four codes near each other (20 to 23) and a tap of
        // two others (50, 51) beside it, over the room's ground.
        let pieces = pieces_in(&made_up_cells(&["20 21 50 .", "22 23 51 .", ".  .  .  ."]));
        #[allow(clippy::type_complexity)]
        let got: Vec<(&str, [u32; 2], Vec<[u32; 4]>)> = pieces
            .iter()
            .map(|p| {
                (
                    p.piece.as_str(),
                    p.size,
                    p.places.iter().map(|q| q.cells).collect(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("1", [2, 2], vec![[0, 0, 2, 2]]),
                ("2", [1, 2], vec![[2, 0, 3, 2]]),
            ]
        );
        assert!(pieces.iter().flat_map(|p| &p.places).all(|q| !q.mirrored));
        // A sign and the same sign the board draws mirrored, apart, and a
        // third the same way round as the first: one piece, three places.
        let pieces = pieces_in(&made_up_cells(&["30 31 . 31! 30! . 30 31"]));
        assert_eq!(pieces.len(), 1, "{pieces:?}");
        assert_eq!(pieces[0].size, [2, 1]);
        let places: Vec<([u32; 4], bool)> = pieces[0]
            .places
            .iter()
            .map(|q| (q.cells, q.mirrored))
            .collect();
        assert_eq!(
            places,
            [
                ([0, 0, 2, 1], false),
                ([3, 0, 5, 1], true),
                ([6, 0, 8, 1], false)
            ]
        );

        // The local part of a made-up lift whose screen is one tile of two
        // colours everywhere: one piece, the whole room.
        let d = tempfile::tempdir().unwrap();
        board_lift(d.path());
        let (tw, th) = (32 * 8u32, 32 * 8u32);
        let mut t = vec![0u8; (tw * th) as usize];
        for y in 0..8 {
            for x in 8..16 {
                t[y * tw as usize + x] = if x < 12 { 5 } else { 3 };
            }
        }
        let mut png_bytes = Vec::new();
        let mut e = png::Encoder::new(&mut png_bytes, tw, th);
        e.set_color(png::ColorType::Indexed);
        e.set_depth(png::BitDepth::Eight);
        e.set_palette((0..=255u8).flat_map(|i| [i; 3]).collect::<Vec<_>>());
        let mut wr = e.write_header().unwrap();
        wr.write_image_data(&t).unwrap();
        wr.finish().unwrap();
        std::fs::write(d.path().join("tiles.png"), png_bytes).unwrap();
        let m = Model::parse(&board_model("")).unwrap();
        let kit = crate::theme_kit::kit_of(&m, "cab");
        let local = local_of(&m, &kit, &BTreeMap::new(), d.path()).unwrap();
        let room = local
            .board_pieces
            .get("screen.stage")
            .unwrap_or_else(|| panic!("the local part lists no pieces: {local:?}"));
        assert_eq!(room.len(), 1, "{room:?}");
        assert_eq!(room[0].size, [32, 30]);
        assert_eq!(room[0].places[0].cells, [0, 0, 32, 30]);
        // The screen's slot points to its pieces in the local part and
        // their words.
        let screen = kit.art.iter().find(|a| a.id == "screen.stage").unwrap();
        assert!(
            screen.timing.contains("`board_pieces`") && screen.timing.contains("[art.pieces]"),
            "{screen:?}"
        );

        // The words: a piece with none is warned of, one with some isn't.
        let local = Local {
            board_pieces: [(
                "screen.stage".to_owned(),
                pieces_in(&made_up_cells(&["20 21 50 .", "22 23 51 ."])),
            )]
            .into(),
            ..Local::default()
        };
        let all = pieces_without_words(&local, None);
        assert_eq!(all.len(), 2, "{all:?}");
        let words = |pieces: &str, on: &str| {
            toml::from_str::<crate::theme_words::Words>(&format!(
                "format = \"0.1.0\"\ndeny = [\"taxi\"]\n\n[[art]]\nid = \"{on}\"\n\n[art.pieces]\n{pieces}"
            ))
            .unwrap()
        };
        let w = words("\"1\" = \"a long wooden counter top\"\n", "screen.stage");
        let left = pieces_without_words(&local, Some(&w));
        assert_eq!(left.len(), 1, "{left:?}");
        assert!(
            left[0].starts_with("screen.stage piece 2, 1 by 2 cells")
                && left[0].contains("[art.pieces]"),
            "{left:?}"
        );
        // Piece words keep to the denied words, and only a screen takes
        // them.
        let kd = d.path().join("themes").join("kit");
        std::fs::create_dir_all(&kd).unwrap();
        let file = |pieces: &str, on: &str| {
            std::fs::write(
                kd.join(crate::theme_words::WORDS_FILE),
                format!("format = \"0.1.0\"\ndeny = [\"taxi\"]\n\n[[art]]\nid = \"{on}\"\n\n[art.pieces]\n{pieces}"),
            )
            .unwrap();
        };
        file("\"2\" = \"a taxi stand\"\n", "screen.stage");
        let (_, problems) = crate::theme_kit::kit_with_local(&m, "cab", d.path(), None).unwrap();
        assert!(
            problems
                .iter()
                .any(|p| p.contains("piece 2") && p.contains("taxi")),
            "{problems:?}"
        );
        file("\"1\" = \"a stand\"\n", "entity.player");
        let (_, problems) = crate::theme_kit::kit_with_local(&m, "cab", d.path(), None).unwrap();
        assert!(
            problems.iter().any(|p| p.contains("only a board's screen")),
            "{problems:?}"
        );
    }

    /// A code the plays showed in two colour banks is a frame a bank
    /// (`08@0`, `08@2`), each its own picture (`sprite-player-08@2`), with
    /// its code's pose, outline and words; one shown in one bank is its
    /// code's frame as before (row board-picture-by-colour-bank).
    #[test]
    fn a_code_shown_in_two_colour_banks_is_a_frame_a_bank() {
        let d = tempfile::tempdir().unwrap();
        board_lift(d.path());
        let m = Model::parse(&board_model("").replace(
            "picture = { number = 2 }",
            "picture = { number = 2 }\nposes = [{ name = \"walking\", rows = \"lights\", toggle = 1, groups = [{ name = \"room\" }] }]",
        ))
        .unwrap();
        let kit = crate::theme_kit::kit_of(&m, "cab");
        let seen: BTreeMap<String, u64> = [
            "sprite-player-08",
            "sprite-player-08@0",
            "sprite-player-08@2",
            "sprite-player-02",
            "sprite-player-02@1",
        ]
        .into_iter()
        .map(|n| (n.to_owned(), 1))
        .collect();
        let local = local_of(&m, &kit, &seen, d.path()).unwrap();
        assert_eq!(local.board_frames["entity.player"], ["02", "08@0", "08@2"]);
        let poses = &local.board_poses["entity.player"];
        assert_eq!(poses["08@2"], poses["08"]);
        assert_eq!(poses["08@0"][0].pose, "walking");
        for n in [
            "sprite-player-08@0",
            "sprite-player-08@2",
            "sprite-player-08",
        ] {
            assert!(local.board_shapes.contains_key(n), "{n}");
        }
        assert!(!local.board_shapes.contains_key("sprite-player-02@1"));
        let (kit, _) = crate::theme_kit::kit_with_local(&m, "cab", d.path(), Some(&local)).unwrap();
        let p = kit.art.iter().find(|a| a.id == "entity.player").unwrap();
        assert_eq!(p.frame_names, ["02", "08@0", "08@2"]);
        assert_eq!(p.poses, ["", "walking", "walking"]);
        assert_eq!(
            picture(&m, p, "08@2").as_deref(),
            Some("sprite-player-08@2")
        );
        assert_eq!(picture(&m, p, "02").as_deref(), Some("sprite-player-02"));
        // The model's own code for a code shown in banks is its banked
        // frames only.
        let mut k2 = kit.clone();
        k2.art
            .iter_mut()
            .find(|a| a.id == "entity.player")
            .unwrap()
            .frame_names = vec!["08".into()];
        add_seen(&mut k2, &local);
        let p2 = k2.art.iter().find(|a| a.id == "entity.player").unwrap();
        assert_eq!(p2.frame_names, ["02", "08@0", "08@2"]);
        // Words by the banked frame, else by its code.
        let words: BTreeMap<String, String> = [
            ("08".to_owned(), "walking in".to_owned()),
            ("08@2".to_owned(), "the other guest walking in".to_owned()),
        ]
        .into();
        assert_eq!(
            frame_words(&words, "08@2").map(String::as_str),
            Some("the other guest walking in")
        );
        assert_eq!(
            frame_words(&words, "08@0").map(String::as_str),
            Some("walking in")
        );
        assert_eq!(frame_words(&words, "02@1"), None);
        // A figure whose first part shows in two banks is a figure a bank.
        let fig = FigureOf {
            pose: "walking".into(),
            group: String::new(),
            size: [32, 64],
            parts: vec![
                FigurePart {
                    picture: "sprite-player-08".into(),
                    at: [0, 0],
                    flip: false,
                },
                FigurePart {
                    picture: "sprite-player-02".into(),
                    at: [0, 32],
                    flip: true,
                },
            ],
            mirrored: Vec::new(),
            together: false,
        };
        let figs = figures_by_bank([("entity.player".to_owned(), vec![fig])].into(), &seen);
        let figs = &figs["entity.player"];
        assert_eq!(figs.len(), 2);
        assert_eq!(figs[1].group, "bank 2");
        assert_eq!(figs[1].parts[0].picture, "sprite-player-08@2");
        // Its other part wasn't seen in bank 2: the code's own picture.
        assert_eq!(figs[1].parts[1].picture, "sprite-player-02");
        // A part drawn flipped stays flipped in each bank's figure.
        assert!(figs[1].parts[1].flip && !figs[1].parts[0].flip);
    }

    /// The made-up board's model with a figure of three objects: the
    /// body's legs (a code and the one beside it, a room a row of
    /// `lights`), a head over them and a tray beside them (one row only,
    /// so the same code in every pose). `walking back` is `walking`
    /// flipped, with the legs' own codes; `resting` is the legs and head
    /// alone.
    fn figure_model() -> String {
        board_model("").replace(
            "picture = { number = 2 }",
            r#"picture = { number = 2 }
poses = [{ name = "legs", rows = "lights", toggle = 1, groups = [{ name = "room" }] }, { name = "legs back", rows = "lights", column = 2 }]
figures = [
  { name = "walking", parts = [{ pose = "legs", at = [0, 32] }, { entity = "head", pose = "head" }, { entity = "tray", pose = "tray", at = [32, 16] }] },
  { name = "walking back", mirror_of = "walking", parts = [{ pose = "legs back", at = [32, 32] }, { entity = "head", pose = "head", at = [32, 0] }, { entity = "tray", pose = "tray", at = [0, 16] }] },
  { name = "resting", parts = [{ pose = "legs", at = [0, 32] }, { entity = "head", pose = "head" }] },
]

[entities.head]
role = "npc"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.head.board_sprite]
slot = "sprites"
picture = { number = 3 }
poses = [{ name = "head", rows = "lights", column = 1 }]

[entities.tray]
role = "npc"
size = [16, 16]
hitbox = { x = 0, y = 0, w = 16, h = 16 }

[entities.tray.board_sprite]
slot = "sprites"
picture = { number = 4 }
poses = [{ name = "tray", rows = "lights", column = 4, row = 1 }]"#,
        )
    }

    /// The row theme-kit-figures-from-parts's measure: a figure the board
    /// draws as three objects (`board_sprite.figures`) is asked for as one
    /// cell a pose at the whole figure's size, the cut of that picture
    /// gives each object's picture by its code at its seam, a pose drawn
    /// as another flipped asks for no cell and is cut from that one's
    /// picture flipped, and a code two poses share is drawn once.
    #[test]
    fn a_figure_is_drawn_whole_and_cut_into_its_parts() {
        use crate::theme_board_kit::FigurePart;
        let d = tempfile::tempdir().unwrap();
        board_lift(d.path());
        let m = Model::parse(&figure_model())
            .unwrap_or_else(|e| panic!("the model can't declare a figure: {e}"));
        let kit = crate::theme_kit::kit_of(&m, "cab");
        let local = local_of(&m, &kit, &BTreeMap::new(), d.path()).unwrap();
        let figs = local
            .board_figures
            .get("entity.player")
            .unwrap_or_else(|| panic!("the local part has no figures: {local:?}"));
        let part = |p: &str, x: u32, y: u32| FigurePart {
            picture: p.to_owned(),
            at: [x, y],
            flip: false,
        };
        // `lights` rows: [8, 33, 63, 4, 33, ...] and [16, 48, 21, 0, 9, ...].
        let first = &figs[0];
        assert_eq!(
            (first.pose.as_str(), first.group.as_str(), first.size),
            ("walking", "room 1", [64, 64])
        );
        assert_eq!(
            first.parts,
            [
                part("sprite-player-08", 0, 32),
                part("sprite-head-21", 0, 0),
                part("sprite-tray-09", 32, 16),
            ]
        );
        assert_eq!(
            first.mirrored,
            [
                part("sprite-player-3f", 32, 32),
                part("sprite-head-21", 32, 0),
                part("sprite-tray-09", 0, 16),
            ]
        );
        // The sheet: one cell for each pose with a picture of its own, at
        // the whole figure's size; none for the pose drawn flipped, none
        // for `resting`, whose pictures `walking` draws.
        let (cells, drawn) = crate::theme_sheet::figure_plan(Some(&local));
        let asked: Vec<(&str, String, [u32; 2])> = cells
            .iter()
            .map(|(s, f)| (*s, format!("{} {}", f.pose, f.group), f.size))
            .collect();
        assert_eq!(
            asked,
            [
                ("entity.player", "walking room 1".to_owned(), [64, 64]),
                ("entity.player", "walking room 1".to_owned(), [64, 64]),
                ("entity.player", "walking room 2".to_owned(), [64, 64]),
                ("entity.player", "walking room 2".to_owned(), [64, 64]),
            ]
        );
        assert_eq!(cells[1].1.parts[0].picture, "sprite-player-09");
        for p in ["sprite-player-3f", "sprite-player-15", "sprite-tray-09"] {
            assert!(drawn.contains(p), "{p} in {drawn:?}");
        }
        assert!(
            figs.iter().any(|f| f.pose == "resting"),
            "resting is in the local part"
        );
        // The cut: a picture of the whole figure, the head red, the legs
        // green on their left half and yellow on their right, the tray
        // blue; each part is its piece, the flipped legs their mirror.
        let (red, green, yellow, blue) = (
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [255, 255, 0, 255],
            [0, 0, 255, 255],
        );
        let mut pic = gp_theme::pix::Rgba::new(64, 64);
        for y in 0..64 {
            for x in 0..64 {
                let c = match (x, y) {
                    (0..32, 0..32) => red,
                    (0..16, 32..) => green,
                    (16..32, 32..) => yellow,
                    (32.., 16..48) => blue,
                    _ => continue,
                };
                pic.set(x, y, c);
            }
        }
        let cut = crate::theme_fit_large::cut_figure(&pic, 1, &first.parts, &first.mirrored);
        let names: Vec<&str> = cut.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            [
                "sprite-player-08",
                "sprite-head-21",
                "sprite-tray-09",
                "sprite-player-3f"
            ],
            "a picture two poses share is cut once"
        );
        let at = |n: &str, x: u32, y: u32| cut.iter().find(|(m, _)| m == n).unwrap().1.get(x, y);
        assert_eq!(at("sprite-player-08", 0, 0), green);
        assert_eq!(at("sprite-player-08", 31, 31), yellow);
        assert_eq!(at("sprite-head-21", 5, 5), red);
        assert_eq!(at("sprite-tray-09", 0, 0), blue);
        assert_eq!(at("sprite-tray-09", 0, 31), blue);
        assert_eq!(at("sprite-player-3f", 0, 0), yellow);
        assert_eq!(at("sprite-player-3f", 31, 0), green);
        // At the theme's scale, each piece is a sprite's picture at it.
        let big = crate::theme_fit::area_scale(&pic, 128, 128);
        let cut2 = crate::theme_fit_large::cut_figure(&big, 2, &first.parts, &[]);
        assert!(cut2.iter().all(|(_, p)| (p.width, p.height) == (64, 64)));
        assert_eq!(cut2[2].1.get(10, 10), blue);
        // A pose drawn flipped whose parts make another size is refused.
        let bad = Model::parse(&figure_model().replace(
            "{ entity = \"tray\", pose = \"tray\", at = [0, 16] }",
            "{ entity = \"tray\", pose = \"tray\", at = [0, 48] }",
        ))
        .unwrap();
        let err = local_of(&bad, &kit, &BTreeMap::new(), d.path())
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("figures[1]") && err.contains("same size"),
            "{err}"
        );
    }

    /// GitHub issue 261: a frame that shows one body's sprite of one pose
    /// with parts of another pose (a made-up porter's legs of room 1 under
    /// the head of room 2) is a figure no pose of the model draws. The
    /// sheet's frames record it as one, facing either way alike; the kit
    /// adds it as a figure `together`, not one a pose draws all or some of
    /// nor one with a part no figure has; the sheet gives it a cell though
    /// every picture of it is another pose's; and a fit holds each of its
    /// parts to the other by `#+ with`, so its picture is drawn only there.
    #[test]
    fn a_figure_the_plays_show_from_two_poses_gets_a_cell_of_its_own() {
        use crate::theme_board_kit::FigurePart;
        use gp_look::board::Drawn;
        let d = tempfile::tempdir().unwrap();
        board_lift(d.path());
        let m = Model::parse(&figure_model()).unwrap();
        let kinds: Vec<String> = ["player", "head", "tray", "pot"]
            .iter()
            .map(|s| (*s).to_owned())
            .collect();
        let leads = figure_entities(&m);
        assert_eq!(
            leads["player"].iter().collect::<Vec<_>>(),
            ["head", "player", "tray"]
        );
        let sprite = |body: usize, kind: usize, x: i64, y: i64, code: u16, flags: u8| Drawn {
            body,
            extra: None,
            kind,
            entry: body,
            rect: [x, y, 32, 32],
            code,
            flags,
        };
        // Room 1's legs (08) under room 2's head (30); a pot beside them
        // is no part of any figure, and a head far off is another's.
        let frame = |flags: u8| {
            vec![
                sprite(0, 0, 100, 132, 0x08, flags),
                sprite(1, 1, 100, 100, 0x30, flags),
                sprite(2, 3, 110, 120, 0x05, 0),
                sprite(3, 1, 300, 300, 0x21, 0),
            ]
        };
        let want = "sprite-player-08@0,32 sprite-head-30@0,0";
        assert_eq!(together_of(&frame(0), &kinds, &leads), [want]);
        assert_eq!(
            together_of(&frame(0x10), &kinds, &leads),
            [want],
            "facing the other way it is the same figure"
        );
        // As names.toml keeps it, beside a figure a pose draws whole, one
        // it draws some of, and one with a part no figure has.
        let names = format!(
            "[seen]\n\"sprite-player-08\" = 3\n\n[together]\n\"{want}\" = 12\n\"sprite-player-08@0,32 sprite-head-21@0,0 sprite-tray-09@32,16\" = 40\n\"sprite-player-08@0,32 sprite-head-21@0,0\" = 4\n\"sprite-player-08@0,32 sprite-tray-77@32,0\" = 2\n"
        );
        let together = crate::theme_board::together_in(&names);
        assert_eq!(together.len(), 4);
        let kit = crate::theme_kit::kit_of(&m, "cab");
        let mut local = local_of(&m, &kit, &BTreeMap::new(), d.path()).unwrap();
        let before = local.board_figures["entity.player"].len();
        let added = add_together(&m, &mut local.board_figures, &together);
        let part = |p: &str, x: u32, y: u32| FigurePart {
            picture: p.to_owned(),
            at: [x, y],
            flip: false,
        };
        // `walking` and `resting` are poses the plays showed whole: marked.
        // The legs under room 2's head are added; the legs beside a tray
        // no figure has are not.
        let how: Vec<(&str, &Together)> = added.iter().map(|a| (a.1.pose.as_str(), &a.3)).collect();
        assert_eq!(
            how,
            [
                ("resting", &Together::Marked),
                ("walking", &Together::Marked),
                ("seen together in the recorded plays", &Together::Added),
            ],
            "{added:?}"
        );
        let (slot, f, frames, _) = &added[2];
        assert_eq!(
            (slot.as_str(), *frames, f.together, f.size),
            ("entity.player", 12, true, [32, 64])
        );
        assert_eq!(
            f.parts,
            [
                part("sprite-player-08", 0, 32),
                part("sprite-head-30", 0, 0)
            ]
        );
        assert_eq!(local.board_figures["entity.player"].len(), before + 1);
        // A second kit adds and marks nothing more.
        assert!(add_together(&m, &mut local.board_figures, &together).is_empty());
        // local.json keeps the marks.
        let json = serde_json::to_string(&local.board_figures["entity.player"]).unwrap();
        assert_eq!(json.matches("\"together\":true").count(), 3, "{json}");
        // The sheet: the four cells of the model's poses, then this one,
        // though `walking` and room 2 draw both its pictures; none for
        // `resting`, marked or not, whose pictures one cell, `walking`,
        // draws together.
        let (cells, _) = crate::theme_sheet::figure_plan(Some(&local));
        assert_eq!(cells.len(), 5);
        assert!(cells.iter().all(|(_, f)| f.pose != "resting"));
        assert!(cells[4].1.together);
        assert_eq!(cells[4].1.parts, f.parts);
        // The fit: each of its parts another pose's cell owns is held to
        // this figure's other part, which that cell has not.
        let cell = |name: &str, parts: Vec<FigurePart>| crate::theme_sheet::SheetCell {
            cell: name.into(),
            slot: "entity.player".into(),
            label: "porter".into(),
            frames: Vec::new(),
            frame_names: Vec::new(),
            rect: [0, 0, 300, 200],
            body: [10, 20, 256, 128],
            size: [64, 64],
            anchor: String::new(),
            baseline: 148,
            pose: "walking".into(),
            keep: None,
            pictures: Vec::new(),
            parts,
            mirrored: Vec::new(),
            member: None,
            unworded: false,
            only: Vec::new(),
        };
        let sheet: Vec<crate::theme_sheet::SheetCell> = cells
            .iter()
            .enumerate()
            .map(|(i, (_, f))| cell(&format!("A{:02}", i + 1), f.parts.clone()))
            .collect();
        let refs: Vec<&crate::theme_sheet::SheetCell> = sheet.iter().collect();
        let owners = crate::theme_fit_large::picture_owners(&refs);
        let mine = &sheet[4];
        for (p, held) in [
            ("sprite-player-08", "sprite-head-30"),
            ("sprite-head-30", "sprite-player-08"),
        ] {
            let owner = &owners[p][0];
            assert_ne!(owner, &mine.cell, "{p} is another pose's first");
            assert_eq!(
                crate::theme_fit_large::held_beside(mine, owner, &refs, p),
                [held],
                "{p} held to {held}"
            );
        }
    }
}
