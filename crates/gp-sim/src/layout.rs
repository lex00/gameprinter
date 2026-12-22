//! The canonical state's version, computed from its layout: a hash of the
//! code that writes and reads it, so it changes when the layout does and
//! is never counted by hand (docs/interpreter.md, "Canonical state").
//!
//! The hash covers the text of `world.rs` between its two layout marks
//! (`World::canonical` and `World::from_canonical`), with whitespace and
//! `//` comments left out, so rewording a comment or reformatting changes
//! nothing and any change to a written or read field changes the version.
//! Code between a pair of `// optional part:` marks inside the layout is
//! left out too: it writes nothing in a state without the part and names
//! its own version in the bytes when there is one ([`crate::input`]), so a
//! state without it keeps its bytes and its version.
//! Two lanes that change the layout get different versions, and a merge of
//! both gets a third, with nothing to number.

const SOURCE: &str = include_str!("world.rs");
const BEGIN: &[u8] = b"// state layout: begin";
const END: &[u8] = b"// state layout: end";

const PART_BEGIN: &[u8] = b"// optional part: begin";
const PART_END: &[u8] = b"// optional part: end";

const fn starts(hay: &[u8], needle: &[u8], at: usize) -> bool {
    let mut j = 0;
    while j < needle.len() {
        if at + j >= hay.len() || hay[at + j] != needle[j] {
            return false;
        }
        j += 1;
    }
    true
}

const fn find(hay: &[u8], needle: &[u8], from: usize) -> usize {
    let mut i = from;
    while i + needle.len() <= hay.len() {
        let mut j = 0;
        while j < needle.len() && hay[i + j] == needle[j] {
            j += 1;
        }
        if j == needle.len() {
            return i;
        }
        i += 1;
    }
    panic!("world.rs has no state layout marks");
}

/// FNV-1a over `src[begin..end]` without whitespace and `//` comments.
pub const fn version_of(src: &[u8]) -> u32 {
    let begin = find(src, BEGIN, 0) + BEGIN.len();
    let end = find(src, END, begin);
    let mut h: u32 = 0x811c_9dc5;
    let mut i = begin;
    while i < end {
        let c = src[i];
        if starts(src, PART_BEGIN, i) {
            i = find(src, PART_END, i) + PART_END.len();
            continue;
        }
        if c == b'/' && i + 1 < end && src[i + 1] == b'/' {
            while i < end && src[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if !(c == b' ' || c == b'\t' || c == b'\n' || c == b'\r') {
            h ^= c as u32;
            h = h.wrapping_mul(0x0100_0193);
        }
        i += 1;
    }
    h
}

/// The canonical state's version for this build.
pub const VERSION: u32 = version_of(SOURCE.as_bytes());

#[cfg(test)]
mod tests {
    use super::version_of;

    fn src(body: &str) -> String {
        format!("x\n// state layout: begin\n{body}\n// state layout: end\ny")
    }

    #[test]
    fn comments_and_spacing_dont_change_it_and_code_does() {
        let a = version_of(src("out.push(b.band);").as_bytes());
        let b = version_of(src("  out.push( b.band ); // the band\n").as_bytes());
        let c = version_of(src("out.push(b.band);out.push(b.flag);").as_bytes());
        assert_eq!(a, b);
        assert_ne!(a, c);
    }

    #[test]
    fn an_optional_part_is_left_out_and_what_follows_isn_t() {
        let part = "// optional part: begin\nx(&mut out);\n// optional part: end\n";
        let a = version_of(src("a();\nb();").as_bytes());
        assert_eq!(a, version_of(src(&format!("a();\n{part}b();")).as_bytes()));
        assert_ne!(
            version_of(src("a();").as_bytes()),
            version_of(src(&format!("a();\n{part}b();")).as_bytes())
        );
    }

    #[test]
    fn it_is_not_a_hand_counted_number() {
        // The last hand-counted version was 18.
        let v = super::version_of(super::SOURCE.as_bytes());
        assert_eq!(v, super::VERSION);
        assert!(v > 18, "{v}");
    }
}
