//! A game's own block of state: bytes in the world that a game's hooks
//! read and write ([`crate::ExtCx::block`]) and gp does not read, for what
//! counters and a body's four words can't hold: a list that grows, a
//! physics engine's bodies, a path being followed (GitHub issue 323).
//!
//! It is part of the world and of its canonical state, so a save, a
//! rewind, a search and a baseline carry it with nothing more. A world has
//! one block, which every hook of the game shares. Its form is the game's
//! code's, so it has a version of its own, set by the hooks
//! ([`crate::Ext::block_version`]): a state whose block another version
//! wrote is refused in words ([`check`]), since the digest that gates a
//! save covers the model and not the hooks' code.
//!
//! A world with no block has the bytes, the version and the hash it had
//! before there were blocks: the block is an optional part of the
//! canonical state, as the analog input is ([`crate::input`]).

use std::sync::Arc;

use crate::ext::Exts;
use crate::save::OTHER_CODE;
use crate::world::World;

/// The most bytes a block holds: room for a physics engine's world (one of
/// 120 bodies was 195 KB, GitHub issue 334). The searches copy the whole
/// state into and out of the game's module and hash it every frame, and the
/// rewind ring keeps one every other frame (docs/modules.md, "A game's own
/// block", has the cost measured up to this size).
pub const LIMIT: usize = 256 * 1024;

/// The block. Copying it copies no bytes until one of the copies is
/// written: a search keeps thousands of worlds.
#[derive(Clone, Default)]
pub struct Block {
    version: u32,
    bytes: Option<Arc<Vec<u8>>>,
}

impl Block {
    /// The version of the code that wrote it, 0 for a world with no block.
    pub fn version(&self) -> u32 {
        self.version
    }

    pub fn bytes(&self) -> &[u8] {
        self.bytes.as_deref().map_or(&[], Vec::as_slice)
    }

    /// Whether the world has a block, which may still hold no bytes.
    pub fn is_there(&self) -> bool {
        self.version != 0
    }

    /// The bytes' hash, as the state's paths and the reports show a block
    /// gp can't read: the first 16 hex digits of its BLAKE3.
    pub fn hash(&self) -> String {
        blake3::hash(self.bytes()).to_hex()[..16].to_owned()
    }

    /// Makes the block hook `hook`'s to use, at the version its code
    /// gives: a new world's block takes it, and another version's is not
    /// read as this one's. 0 is a hook with no block.
    pub(crate) fn open(&mut self, hook: &str, version: u32) {
        if version == 0 {
            return;
        }
        if self.version == 0 {
            self.version = version;
        }
        assert!(
            self.version == version,
            "the hook `{hook}` keeps version {version} of the game's block, and this world's is version {}",
            self.version
        );
    }

    /// The bytes to write, `len` of them: new ones are 0.
    pub(crate) fn sized(&mut self, hook: &str, version: u32, len: usize) -> &mut Vec<u8> {
        assert!(
            version != 0,
            "the hook `{hook}` writes the game's block and gives it no version (Ext::block_version)"
        );
        assert!(
            len <= LIMIT,
            "the hook `{hook}` asks for a block of {len} bytes; a game's block holds {LIMIT} at most"
        );
        let b = Arc::make_mut(self.bytes.get_or_insert_default());
        b.resize(len, 0);
        b
    }
}

impl PartialEq for Block {
    fn eq(&self, other: &Self) -> bool {
        self.version == other.version && self.bytes() == other.bytes()
    }
}

impl Eq for Block {}

impl std::fmt::Debug for Block {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if !self.is_there() {
            return f.write_str("no block");
        }
        write!(
            f,
            "block version {}, {} bytes, {}",
            self.version,
            self.bytes().len(),
            self.hash()
        )
    }
}

/// The part of a canonical state that only a world with a block has: these
/// four bytes, the part's own version, the block's, its length and its
/// bytes. It comes before the analog input's part.
const PART: &[u8; 4] = b"GPBK";
/// The part's version: raise it when its layout changes.
const PART_VERSION: u8 = 1;
/// The part's bytes before the block's.
const HEAD: usize = 4 + 1 + 4 + 4;

pub(crate) fn write_part(b: &Block, out: &mut Vec<u8>) {
    if !b.is_there() {
        return;
    }
    let bytes = b.bytes();
    out.reserve(HEAD + bytes.len());
    out.extend_from_slice(PART);
    out.push(PART_VERSION);
    out.extend_from_slice(&b.version.to_le_bytes());
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(bytes);
}

/// Reads the part from the bytes left after the rest of a state, and how
/// many it took: none when the state has no block.
pub(crate) fn read_part(left: &[u8]) -> Result<(Block, usize), String> {
    if !left.starts_with(PART) {
        return Ok((Block::default(), 0));
    }
    let head = left.get(..HEAD).ok_or("the state's block is cut short")?;
    if head[4] != PART_VERSION {
        return Err(format!(
            "the state's block is laid out as version {}; this build reads {PART_VERSION}",
            head[4]
        ));
    }
    let n = |i: usize| u32::from_le_bytes([head[i], head[i + 1], head[i + 2], head[i + 3]]);
    let (version, len) = (n(5), n(9) as usize);
    if version == 0 {
        return Err("the state's block has no version".into());
    }
    if len > LIMIT {
        return Err(format!(
            "the state's block is {len} bytes; a game's block holds {LIMIT} at most"
        ));
    }
    let bytes = left
        .get(HEAD..HEAD + len)
        .ok_or("the state's block is cut short")?;
    let block = Block {
        version,
        bytes: (len > 0).then(|| Arc::new(bytes.to_vec())),
    };
    Ok((block, HEAD + len))
}

/// Refuses a state whose block the game's code didn't write: a save made
/// with an older hook, say. A state with no block loads, as a power-on
/// state is. With no hooks to run, the block is carried and not judged.
pub fn check(w: &World, exts: &Exts) -> Result<(), String> {
    if !w.block.is_there() || exts.is_empty() {
        return Ok(());
    }
    let was = w.block.version();
    if exts.values().any(|h| h.block_version() == was) {
        return Ok(());
    }
    let now = exts.values().map(|h| h.block_version()).max().unwrap_or(0);
    Err(match now {
        0 => format!("{OTHER_CODE} (its block is version {was}; this code keeps none)"),
        _ => format!("{OTHER_CODE} (its block is version {was}; this code's is {now})"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(version: u32, bytes: &[u8]) -> Block {
        let mut b = Block::default();
        b.open("h", version);
        b.sized("h", version, bytes.len()).copy_from_slice(bytes);
        b
    }

    #[test]
    fn the_part_reads_back_and_a_world_with_no_block_has_none() {
        let mut out = vec![];
        write_part(&Block::default(), &mut out);
        assert!(out.is_empty());
        assert_eq!(read_part(&[]).unwrap(), (Block::default(), 0));
        assert_eq!(read_part(b"GPAN").unwrap().1, 0, "another part's bytes");
        // The last is as large as a physics engine's world was.
        for b in [block(1, &[]), block(7, &[1, 2, 3]), block(1, &[5; 194_832])] {
            let mut out = vec![];
            write_part(&b, &mut out);
            let n = out.len();
            assert_eq!(n, HEAD + b.bytes().len());
            assert_eq!(read_part(&out).unwrap(), (b, n));
            assert!(read_part(&out[..n - 1]).is_err(), "cut short");
            let mut later = out.clone();
            later[4] = 9;
            assert!(read_part(&later).unwrap_err().contains("version 9"));
            let mut long = out;
            long[9..13].copy_from_slice(&(LIMIT as u32 + 1).to_le_bytes());
            assert!(read_part(&long).unwrap_err().contains("at most"));
        }
    }

    #[test]
    fn a_copy_shares_the_bytes_until_one_is_written() {
        let a = block(1, &[1, 2, 3]);
        let mut b = a.clone();
        assert_eq!(a.bytes().as_ptr(), b.bytes().as_ptr());
        b.sized("h", 1, 3)[0] = 9;
        assert_eq!((a.bytes()[0], b.bytes()[0]), (1, 9));
        assert_ne!(a, b);
        assert_ne!(a.hash(), b.hash());
    }

    #[test]
    #[should_panic(
        expected = "the hook `h` asks for a block of 262145 bytes; a game's block holds 262144 at most"
    )]
    fn a_hook_past_the_limit_is_stopped_in_words() {
        block(1, &[]).sized("h", 1, LIMIT + 1);
    }

    #[test]
    #[should_panic(expected = "gives it no version (Ext::block_version)")]
    fn a_hook_with_no_version_can_t_write() {
        Block::default().sized("h", 0, 1);
    }

    #[test]
    #[should_panic(expected = "keeps version 2 of the game's block, and this world's is version 1")]
    fn another_versions_block_is_not_read() {
        block(1, &[]).open("h", 2);
    }
}
