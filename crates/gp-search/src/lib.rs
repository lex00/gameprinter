//! Derived indexes (GitHub issue 216): search over gp's files with
//! Tantivy, rebuilt from the files.
//!
//! The truth stays in text files (decision 14 of #170: no SQLite index). An
//! index here keeps one rule, the same for every index gp makes:
//!
//! 1. It is built only from files ([`Entry`]s the caller reads from them),
//!    never written to directly: [`rebuild`] is the only code that writes
//!    one.
//! 2. It lives under the home (`$GP_HOME/work/index/NAME/`), never in a
//!    repo.
//! 3. It is keyed by the hash of what it was built from ([`key`]): its
//!    [`Built`] record holds that key, and an index whose key isn't the
//!    files' key now is stale ([`state`]) and is built again.
//! 4. It is never the only copy of anything: deleting its folder loses
//!    nothing, and a rebuild from the same files gives the same answers.
//!
//! A search returns record ids and paths ([`Hit`]), never copies of the
//! text: the caller reads the file the path names.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, Occur, QueryParser, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions, Value as _,
};
use tantivy::{Index, IndexWriter, ReloadPolicy, TantivyDocument, Term, doc};

/// The version of what an index holds and how: a change to the schema or
/// to how entries are read bumps it, so every index built before is stale.
pub const FORMAT: u32 = 1;

/// The record beside the index's own files saying what it was built from.
pub const BUILT_FILE: &str = "derived.json";

/// The writer's memory budget: one thread, so one segment for gp's files.
const WRITER_BYTES: usize = 50_000_000;

/// One thing an index finds: a section of a doc, a command, a quest-log
/// row, an issue, a picture record. Read from a file by the caller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The record's id, unique in the index: `command:theme pose make`,
    /// `row:GAME/ROW`, `issue:216`, `doc:docs/web.md#analytics`.
    pub id: String,
    /// What it is: doc, guide, skill, command, row, issue, picture,
    /// verdict.
    pub kind: String,
    /// The file it was read from (or an address, for an issue); empty when
    /// it has none (a command's help is gp's own).
    pub path: String,
    /// A short name, searched with more weight than the text.
    pub title: String,
    /// The words searched. Not kept in the index.
    pub text: String,
}

/// What a search found: a record by its id and where to read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    pub id: String,
    pub kind: String,
    pub path: String,
    pub title: String,
    pub score: f32,
}

/// What an index was built from and when: its [`BUILT_FILE`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Built {
    pub format: u32,
    /// [`key`] of the entries it was built from.
    pub key: String,
    pub entries: usize,
    /// Entries by kind.
    pub kinds: BTreeMap<String, usize>,
    /// When it was built, in ms since 1970.
    pub built_ms: u64,
    /// How long the build took.
    pub build_ms: u64,
    /// The index folder's size on disk.
    pub bytes: u64,
}

/// An index against the files it is built from now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// No index, or one that can't be read.
    Missing,
    /// Built from other files (or an older [`FORMAT`]): rebuild it.
    Stale(Built),
    /// Built from these files.
    Fresh(Built),
}

/// The entries as an index holds them: sorted by id, the first of each id
/// kept, so the key and the index don't depend on the order files were
/// read in.
pub fn normalize(mut entries: Vec<Entry>) -> Vec<Entry> {
    entries.sort_by(|a, b| a.id.cmp(&b.id));
    entries.dedup_by(|b, a| a.id == b.id);
    entries
}

/// The hash of what an index is built from: [`FORMAT`] and every entry's
/// fields, in [`normalize`]'s order.
pub fn key(entries: &[Entry]) -> String {
    let mut h = blake3::Hasher::new();
    h.update(&FORMAT.to_le_bytes());
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by(|a, b| a.id.cmp(&b.id));
    sorted.dedup_by(|b, a| a.id == b.id);
    for e in sorted {
        for f in [&e.id, &e.kind, &e.path, &e.title, &e.text] {
            h.update(&(f.len() as u64).to_le_bytes());
            h.update(f.as_bytes());
        }
    }
    h.finalize().to_hex().to_string()
}

/// The index folder's [`Built`] record, when it has one.
pub fn built(dir: &Path) -> Option<Built> {
    let t = fs::read_to_string(dir.join(BUILT_FILE)).ok()?;
    serde_json::from_str(&t).ok()
}

/// Whether the index in `dir` was built from files whose [`key`] is `key`.
pub fn state(dir: &Path, key: &str) -> State {
    match built(dir) {
        None => State::Missing,
        Some(b) if b.format == FORMAT && b.key == key && Index::open_in_dir(dir).is_ok() => {
            State::Fresh(b)
        }
        Some(b) => State::Stale(b),
    }
}

struct Fields {
    id: Field,
    kind: Field,
    path: Field,
    title: Field,
    text: Field,
}

fn schema() -> (Schema, Fields) {
    let mut b = Schema::builder();
    let words = TextFieldIndexing::default()
        .set_tokenizer("en_stem")
        .set_index_option(IndexRecordOption::WithFreqsAndPositions);
    let id = b.add_text_field("id", STRING | STORED);
    let kind = b.add_text_field("kind", STRING | STORED);
    let path = b.add_text_field("path", STORED);
    let title = b.add_text_field(
        "title",
        TextOptions::default()
            .set_indexing_options(words.clone())
            .set_stored(),
    );
    let text = b.add_text_field("text", TextOptions::default().set_indexing_options(words));
    (
        b.build(),
        Fields {
            id,
            kind,
            path,
            title,
            text,
        },
    )
}

fn fields_of(index: &Index) -> Result<Fields, String> {
    let s = index.schema();
    let f = |n: &str| {
        s.get_field(n)
            .map_err(|_| format!("the index has no field {n}: rebuild it"))
    };
    Ok(Fields {
        id: f("id")?,
        kind: f("kind")?,
        path: f("path")?,
        title: f("title")?,
        text: f("text")?,
    })
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

fn folder_bytes(dir: &Path) -> u64 {
    fs::read_dir(dir)
        .map(|d| {
            d.filter_map(Result::ok)
                .map(|e| match e.metadata() {
                    Ok(m) if m.is_dir() => folder_bytes(&e.path()),
                    Ok(m) => m.len(),
                    Err(_) => 0,
                })
                .sum()
        })
        .unwrap_or(0)
}

/// A folder beside `dir` for a build to fill, or the one it replaces.
fn beside(dir: &Path, what: &str) -> PathBuf {
    let name = dir
        .file_name()
        .map_or_else(|| "index".into(), |n| n.to_string_lossy().into_owned());
    dir.with_file_name(format!(".{name}.{what}-{}", std::process::id()))
}

/// Builds the index in `dir` from `entries`, whole: the only code that
/// writes an index. It is built in a folder beside `dir` and put in its
/// place when done, so a search never reads half an index, and what was in
/// `dir` before is removed.
pub fn rebuild(dir: &Path, entries: Vec<Entry>) -> Result<Built, String> {
    let started = Instant::now();
    let entries = normalize(entries);
    let key = key(&entries);
    let parent = dir
        .parent()
        .ok_or_else(|| format!("{} has no parent folder", dir.display()))?;
    fs::create_dir_all(parent).map_err(|e| format!("creating {}: {e}", parent.display()))?;
    let fresh = beside(dir, "building");
    let _ = fs::remove_dir_all(&fresh);
    fs::create_dir_all(&fresh).map_err(|e| format!("creating {}: {e}", fresh.display()))?;
    let (schema, f) = schema();
    let index = Index::create_in_dir(&fresh, schema).map_err(|e| e.to_string())?;
    // One thread and no merges: one segment, so the same entries give the
    // same scores in every build.
    let mut w: IndexWriter = index
        .writer_with_num_threads(1, WRITER_BYTES)
        .map_err(|e| e.to_string())?;
    w.set_merge_policy(Box::new(tantivy::indexer::NoMergePolicy));
    let mut kinds = BTreeMap::new();
    for e in &entries {
        *kinds.entry(e.kind.clone()).or_insert(0) += 1;
        w.add_document(doc!(
            f.id => e.id.as_str(),
            f.kind => e.kind.as_str(),
            f.path => e.path.as_str(),
            f.title => e.title.as_str(),
            f.text => e.text.as_str(),
        ))
        .map_err(|e| e.to_string())?;
    }
    w.commit().map_err(|e| e.to_string())?;
    w.wait_merging_threads().map_err(|e| e.to_string())?;
    let mut b = Built {
        format: FORMAT,
        key,
        entries: entries.len(),
        kinds,
        built_ms: now_ms(),
        build_ms: 0,
        bytes: 0,
    };
    b.bytes = folder_bytes(&fresh);
    b.build_ms = started.elapsed().as_millis() as u64;
    let text = serde_json::to_string_pretty(&b).map_err(|e| e.to_string())? + "\n";
    fs::write(fresh.join(BUILT_FILE), text).map_err(|e| e.to_string())?;
    let old = beside(dir, "old");
    let _ = fs::remove_dir_all(&old);
    if dir.exists() {
        fs::rename(dir, &old).map_err(|e| format!("moving {} aside: {e}", dir.display()))?;
    }
    fs::rename(&fresh, dir).map_err(|e| format!("putting the index at {}: {e}", dir.display()))?;
    let _ = fs::remove_dir_all(&old);
    Ok(b)
}

/// What to look for.
#[derive(Debug, Clone, Default)]
pub struct Query<'a> {
    /// Words, or Tantivy's query syntax (`"exact words"`, `title:pose`,
    /// `+must -not`); what doesn't parse is read as plain words.
    pub text: &'a str,
    /// Only these kinds; none for every kind.
    pub kinds: &'a [String],
    /// The most hits.
    pub limit: usize,
    /// Read `text` as plain words only, with no query syntax: a row's
    /// words, say, for a likely duplicate.
    pub words_only: bool,
}

/// The words of `text` that a query can hold as they are.
fn plain_words(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Searches the index in `dir`: the best hits first, by score and then
/// by id, so a tie reads the same in every build.
pub fn search(dir: &Path, q: &Query) -> Result<Vec<Hit>, String> {
    let index = Index::open_in_dir(dir).map_err(|e| {
        format!(
            "no search index at {} ({e}): gp index rebuild builds it",
            dir.display()
        )
    })?;
    let f = fields_of(&index)?;
    let reader = index
        .reader_builder()
        .reload_policy(ReloadPolicy::Manual)
        .try_into()
        .map_err(|e: tantivy::TantivyError| e.to_string())?;
    let searcher = reader.searcher();
    let mut parser = QueryParser::for_index(&index, vec![f.title, f.text]);
    parser.set_field_boost(f.title, 3.0);
    let words = if q.words_only {
        plain_words(q.text)
    } else {
        q.text.to_owned()
    };
    if words.trim().is_empty() {
        return Ok(Vec::new());
    }
    let (parsed, _) = parser.parse_query_lenient(&words);
    let query: Box<dyn tantivy::query::Query> = if q.kinds.is_empty() {
        parsed
    } else {
        let kinds: Vec<(Occur, Box<dyn tantivy::query::Query>)> = q
            .kinds
            .iter()
            .map(|k| {
                let t = TermQuery::new(Term::from_field_text(f.kind, k), IndexRecordOption::Basic);
                (Occur::Should, Box::new(t) as Box<dyn tantivy::query::Query>)
            })
            .collect();
        Box::new(BooleanQuery::new(vec![
            (Occur::Must, parsed),
            (Occur::Must, Box::new(BooleanQuery::new(kinds))),
        ]))
    };
    let limit = q.limit.max(1);
    // More than asked, so hits that tie at the limit are cut by id.
    let top = searcher
        .search(&query, &TopDocs::with_limit(limit + 16).order_by_score())
        .map_err(|e| e.to_string())?;
    let mut hits = Vec::new();
    for (score, at) in top {
        let d: TantivyDocument = searcher.doc(at).map_err(|e| e.to_string())?;
        let s = |field: Field| {
            d.get_first(field)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        hits.push(Hit {
            id: s(f.id),
            kind: s(f.kind),
            path: s(f.path),
            title: s(f.title),
            score,
        });
    }
    hits.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    hits.truncate(limit);
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, kind: &str, title: &str, text: &str) -> Entry {
        Entry {
            id: id.into(),
            kind: kind.into(),
            path: format!("{id}.md"),
            title: title.into(),
            text: text.into(),
        }
    }

    fn entries() -> Vec<Entry> {
        vec![
            entry(
                "command:theme pose make",
                "command",
                "gp theme pose make",
                "Make one pose of a character with one paid call",
            ),
            entry(
                "row:mosshop/jump-height",
                "row",
                "jump-height",
                "The hop rises two pixels short of the ledge in clip 3",
            ),
            entry(
                "doc:docs/web.md#analytics",
                "doc",
                "Analytics",
                "A page sends no analytics unless its owner gives a key",
            ),
            entry(
                "issue:216",
                "issue",
                "Derivable indexes",
                "search over the files with Tantivy, rebuilt from the files",
            ),
        ]
    }

    fn ids(h: &[Hit]) -> Vec<&str> {
        h.iter().map(|h| h.id.as_str()).collect()
    }

    #[test]
    fn the_key_does_not_depend_on_order_and_changes_with_any_field() {
        let a = entries();
        let mut b = a.clone();
        b.reverse();
        assert_eq!(key(&a), key(&b));
        b[0].text.push('!');
        assert_ne!(key(&a), key(&b));
    }

    #[test]
    fn a_search_finds_the_record_and_returns_its_id_and_path() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("search");
        let b = rebuild(&dir, entries()).unwrap();
        assert_eq!(b.entries, 4);
        assert_eq!(state(&dir, &key(&entries())), State::Fresh(b.clone()));
        let q = |t: &'static str| Query {
            text: t,
            kinds: &[],
            limit: 5,
            words_only: false,
        };
        let h = search(&dir, &q("paid pose")).unwrap();
        assert_eq!(h[0].id, "command:theme pose make");
        assert_eq!(h[0].path, "command:theme pose make.md");
        // Stemmed: "rising" finds "rises".
        let h = search(&dir, &q("rising ledge")).unwrap();
        assert_eq!(h[0].id, "row:mosshop/jump-height");
        let kinds = ["issue".to_owned()];
        let h = search(
            &dir,
            &Query {
                text: "files",
                kinds: &kinds,
                limit: 5,
                words_only: false,
            },
        )
        .unwrap();
        assert_eq!(ids(&h), ["issue:216"]);
    }

    /// The acceptance criterion: deleting the index folder and rebuilding
    /// gives the same answers.
    #[test]
    fn deleting_the_index_and_rebuilding_gives_the_same_answers() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("search");
        rebuild(&dir, entries()).unwrap();
        let ask = |dir: &Path| {
            ["pose", "analytics key", "files", "the"]
                .iter()
                .map(|t| {
                    search(
                        dir,
                        &Query {
                            text: t,
                            kinds: &[],
                            limit: 10,
                            words_only: true,
                        },
                    )
                    .unwrap()
                })
                .collect::<Vec<_>>()
        };
        let before = ask(&dir);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(state(&dir, &key(&entries())), State::Missing);
        let mut shuffled = entries();
        shuffled.rotate_left(2);
        rebuild(&dir, shuffled).unwrap();
        assert_eq!(ask(&dir), before);
    }

    #[test]
    fn an_index_of_other_files_is_stale() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("search");
        rebuild(&dir, entries()).unwrap();
        let mut now = entries();
        now.pop();
        assert!(matches!(state(&dir, &key(&now)), State::Stale(_)));
        // Rebuilt, the gone entry is gone.
        rebuild(&dir, now.clone()).unwrap();
        assert!(matches!(state(&dir, &key(&now)), State::Fresh(_)));
        let h = search(
            &dir,
            &Query {
                text: "Tantivy",
                kinds: &[],
                limit: 5,
                words_only: true,
            },
        )
        .unwrap();
        assert!(h.is_empty(), "{h:?}");
    }

    #[test]
    fn words_only_reads_query_syntax_as_words() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("search");
        rebuild(&dir, entries()).unwrap();
        let h = search(
            &dir,
            &Query {
                text: "title:(pose) -- \"make",
                kinds: &[],
                limit: 5,
                words_only: true,
            },
        )
        .unwrap();
        assert_eq!(h[0].id, "command:theme pose make");
        assert_eq!(plain_words("a+b: c"), "a b c");
    }
}
