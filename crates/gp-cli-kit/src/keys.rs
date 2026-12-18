//! A cache key from parts (moved from gp-cli's scenario.rs, which
//! re-exports it).

use gp_evidence::Hash;

pub fn key(parts: &[&[u8]]) -> String {
    let mut k = Vec::new();
    for p in parts {
        k.extend_from_slice(&(p.len() as u64).to_le_bytes());
        k.extend_from_slice(p);
    }
    let h = Hash::of(&k).to_string();
    h[h.len() - 16..].to_owned()
}
