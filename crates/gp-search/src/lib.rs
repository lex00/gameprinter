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
//! A search answers with each record's id and path and the short passage of
//! it that holds the words asked for ([`Hit::passage`]), with the commands
//! and tools it names and when each is used ([`Hit::uses`]), so one search
//! says whether a thing is there and how to reach it (GitHub issue 344).
//! The whole text stays in the file the path names.
//!
//! Plain words are weighed by meaning: a word every text holds counts
//! little, words of a sentence that name nothing ("can", "please", "the")
//! count nothing, "no ROM" is read as the two words together, and a record
//! holding more of what was asked ([`Hit::covers`]), best in one sentence and
//! better still in its first, comes before one that repeats a single word.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tantivy::collector::TopDocs;
use tantivy::query::{
    BooleanQuery, BoostQuery, ConstScoreQuery, Occur, PhraseQuery, Query as TQuery, QueryParser,
    TermQuery,
};
use tantivy::schema::{
    Field, IndexRecordOption, STORED, STRING, Schema, TextFieldIndexing, TextOptions, Value as _,
};
use tantivy::tokenizer::{TextAnalyzer, TokenStream as _};
use tantivy::{Index, IndexWriter, ReloadPolicy, TantivyDocument, Term, doc};

/// The version of what an index holds and how: a change to the schema or
/// to how entries are read bumps it, so every index built before is stale.
pub const FORMAT: u32 = 2;

/// The record beside the index's own files saying what it was built from.
pub const BUILT_FILE: &str = "derived.json";

/// The writer's memory budget: one thread, so one segment for gp's files.
const WRITER_BYTES: usize = 50_000_000;

/// One thing an index finds: a section of a doc, a command, a quest-log
/// row, an issue, a picture record. Read from a file by the caller.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// The record's id, unique in the index: `command:theme pose make`,
    /// `row:GAME/ROW`, `issue:216`, `doc:docs/web.md#analytics`.
    pub id: String,
    /// What it is: doc, guide, skill, command, tool, row, issue, picture,
    /// verdict.
    pub kind: String,
    /// The file it was read from (or an address, for an issue); empty when
    /// it has none (a command's help is gp's own).
    pub path: String,
    /// A short name, searched with more weight than the text.
    pub title: String,
    /// The words searched, and where a hit's passage is cut from.
    pub text: String,
    /// When it is used, in a sentence: a command's, a tool's or a skill's.
    pub when: String,
    /// The commands and tools it names: each an id, and after a tab the
    /// command as the text writes it, with its arguments.
    pub uses: Vec<String>,
}

/// A command or tool a hit names, and when it is used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Use {
    pub id: String,
    /// As the text writes it (`gp game new NAME --empty`); empty when the
    /// text gives the id's words alone.
    pub written: String,
    pub when: String,
}

/// What a search found: a record by its id and where to read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    pub id: String,
    pub kind: String,
    pub path: String,
    pub title: String,
    pub score: f32,
    /// The part of its text that holds the words, at most about
    /// [`PASSAGE`] characters.
    pub passage: String,
    /// How much of what was asked its title and passage hold, 0 to 1: the
    /// share of the words, each by how rare it is.
    pub covers: f32,
    /// How many of the things asked for they hold.
    pub held: usize,
    /// When it is used ([`Entry::when`]).
    pub when: String,
    /// The commands and tools it names, those in the passage first.
    pub uses: Vec<Use>,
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
        let uses = e.uses.join("\n");
        for f in [&e.id, &e.kind, &e.path, &e.title, &e.text, &e.when, &uses] {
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
    when: Field,
    uses: Field,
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
    let text = b.add_text_field(
        "text",
        TextOptions::default()
            .set_indexing_options(words)
            .set_stored(),
    );
    let when = b.add_text_field("when", STORED);
    let uses = b.add_text_field("uses", STORED);
    (
        b.build(),
        Fields {
            id,
            kind,
            path,
            title,
            text,
            when,
            uses,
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
        when: f("when")?,
        uses: f("uses")?,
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
            f.when => e.when.as_str(),
            f.uses => e.uses.join("\n"),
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
    /// What a hit of this kind and id counts for beside another (1 when
    /// left out): a page on what gp does before a finished row that shares
    /// its words.
    pub weigh: Option<fn(&str, &str) -> f32>,
}

/// About how long a [`Hit::passage`] is, in characters.
pub const PASSAGE: usize = 360;

/// How many records are read whole to choose the hits among.
const CANDIDATES: usize = 60;

/// Words of a sentence that name nothing to look for.
const STOP: &[&str] = &[
    "a",
    "about",
    "actually",
    "add",
    "after",
    "again",
    "all",
    "already",
    "also",
    "an",
    "and",
    "any",
    "are",
    "as",
    "at",
    "be",
    "because",
    "been",
    "before",
    "but",
    "by",
    "can",
    "cannot",
    "could",
    "d",
    "did",
    "do",
    "does",
    "doing",
    "done",
    "don",
    "for",
    "from",
    "get",
    "give",
    "go",
    "going",
    "gp",
    "had",
    "has",
    "have",
    "he",
    "her",
    "here",
    "him",
    "his",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "just",
    "let",
    "like",
    "ll",
    "m",
    "make",
    "me",
    "more",
    "my",
    "need",
    "now",
    "of",
    "off",
    "ok",
    "okay",
    "on",
    "one",
    "or",
    "other",
    "our",
    "out",
    "over",
    "please",
    "re",
    "s",
    "see",
    "she",
    "should",
    "so",
    "some",
    "something",
    "still",
    "t",
    "tell",
    "than",
    "that",
    "the",
    "their",
    "them",
    "then",
    "there",
    "these",
    "they",
    "thing",
    "things",
    "this",
    "those",
    "to",
    "too",
    "up",
    "us",
    "use",
    "using",
    "ve",
    "very",
    "want",
    "was",
    "way",
    "we",
    "were",
    "what",
    "when",
    "where",
    "which",
    "while",
    "who",
    "why",
    "will",
    "with",
    "would",
    "yes",
    "yet",
    "you",
    "your",
];

/// Words that turn the one after them round: read with it, never alone.
const NOT: &[&str] = &["no", "not", "without"];

/// One thing asked for: a word, or a word with the "no" before it.
struct Concept {
    /// Its stemmed words, one after the other.
    words: Vec<String>,
    /// How much it says: the rarer, the more.
    idf: f32,
}

/// The stemmed words of `text` with where each stands in it.
fn stems(tok: &mut TextAnalyzer, text: &str) -> Vec<(String, usize, usize)> {
    let mut out = Vec::new();
    let mut s = tok.token_stream(text);
    while s.advance() {
        let t = s.token();
        out.push((t.text.clone(), t.offset_from, t.offset_to));
    }
    out
}

/// What the words of `text` ask for, each once.
fn concepts(
    tok: &mut TextAnalyzer,
    text: &str,
    idf: impl Fn(&str) -> f32,
) -> (Vec<Concept>, Vec<String>) {
    let all = stems(tok, text);
    let low = |a: usize, b: usize| text[a..b].to_lowercase();
    let content: Vec<&(String, usize, usize)> = all
        .iter()
        .filter(|(_, a, b)| !STOP.contains(&low(*a, *b).as_str()))
        .collect();
    let mut out: Vec<Concept> = Vec::new();
    let mut line = Vec::new();
    let mut no: Option<String> = None;
    for (w, a, b) in content {
        line.push(w.clone());
        if NOT.contains(&low(*a, *b).as_str()) {
            no = Some(w.clone());
            continue;
        }
        let c = match no.take() {
            // The word with its "no" says more than the word.
            Some(n) => Concept {
                idf: idf(w) + 2.0,
                words: vec![n, w.clone()],
            },
            None => Concept {
                idf: idf(w),
                words: vec![w.clone()],
            },
        };
        if !out.iter().any(|o| o.words == c.words) {
            out.push(c);
        }
    }
    (out, line)
}

/// What of `asked` the stemmed words `have` hold: how many, and the sum of
/// their idf.
fn holds(have: &[&str], asked: &[Concept]) -> (usize, f32) {
    asked
        .iter()
        .filter(|c| {
            have.windows(c.words.len())
                .any(|w| w.iter().zip(&c.words).all(|(a, b)| a == b))
        })
        .fold((0, 0.0), |(n, sum), c| (n + 1, sum + c.idf))
}

/// A text's sentences and table rows, without headings' marks, fences and
/// table rules.
fn units(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim().trim_matches('|').trim();
        if l.is_empty()
            || l.starts_with("```")
            || l.starts_with("# ")
            || l.chars().all(|c| "-|: ".contains(c))
        {
            continue;
        }
        let mut from = 0;
        for (i, _) in l.match_indices(". ") {
            let next = l[i + 2..].chars().next();
            if next.is_some_and(|c| c.is_uppercase() || c == '`') && i > from {
                out.push(&l[from..=i]);
                from = i + 2;
            }
        }
        out.push(&l[from..]);
    }
    out
}

/// `s` cut to about `max` characters at a word.
fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_owned();
    }
    let t: String = s.chars().take(max).collect();
    let t = t.rsplit_once(' ').map_or(t.as_str(), |(a, _)| a);
    format!("{}...", t.trim_end_matches([',', ';', ':']))
}

/// The part of `text` that holds the most of what was asked, the first of
/// equals: whole sentences up to about [`PASSAGE`] characters. With it, how
/// much one sentence of the text holds alone (the sum of the words' idf),
/// a first sentence, which says what the text is about, a quarter more.
fn passage(tok: &mut TextAnalyzer, text: &str, asked: &[Concept]) -> (String, f32) {
    let units = units(text);
    let words: Vec<Vec<String>> = units
        .iter()
        .map(|u| stems(tok, u).into_iter().map(|(w, _, _)| w).collect())
        .collect();
    let of = |i: usize, j: usize| -> f32 {
        let have: Vec<&str> = words[i..j].iter().flatten().map(String::as_str).collect();
        holds(&have, asked).1
    };
    let mut near = 0.0f32;
    let mut best = (0.0f32, 0, 0);
    for i in 0..units.len() {
        let mut j = i + 1;
        let mut n = units[i].chars().count();
        while j < units.len() && n + units[j].chars().count() < PASSAGE {
            n += units[j].chars().count() + 1;
            j += 1;
        }
        // The one that starts on the words, of two that hold the same.
        let alone = of(i, i + 1);
        near = near.max(if i == 0 { alone * 1.25 } else { alone });
        let s = of(i, j) + alone / 2.0;
        if j > best.2 && (best.2 == 0 || s > best.0 + 0.001) {
            best = (s, i, j);
        }
    }
    let (_, i, j) = best;
    if j == 0 {
        return (String::new(), 0.0);
    }
    let joined = units[i..j].join(" ");
    if joined.chars().count() <= PASSAGE {
        return (joined, near);
    }
    // One long sentence or row: from a little before its first word asked.
    let first = stems(tok, &joined)
        .into_iter()
        .find(|(w, _, _)| asked.iter().any(|c| c.words.last() == Some(w)))
        .map_or(0, |(_, a, _)| a);
    let mut from = 0;
    if joined[..first].chars().count() > PASSAGE / 2 {
        from = joined[..first]
            .char_indices()
            .rev()
            .nth(PASSAGE / 4)
            .map_or(0, |(i, _)| i);
        from += joined[from..].find(' ').map_or(0, |i| i + 1);
    }
    let lead = if from > 0 { "..." } else { "" };
    (format!("{lead}{}", cut(&joined[from..], PASSAGE)), near)
}

/// Whether `text` is written in the query syntax and not as plain words.
fn has_syntax(text: &str) -> bool {
    text.contains(['"', ':', '*', '^'])
        || text.split_whitespace().any(|w| {
            w.len() > 1 && (w.starts_with('+') || w.starts_with('-')) || w == "AND" || w == "OR"
        })
}

/// The words of `text` that a query can hold as they are.
fn plain_words(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The query for plain words: each by itself and each two that stand
/// together, a title's words counting more.
fn plain_query(f: &Fields, asked: &[Concept], line: &[String]) -> Box<dyn TQuery> {
    let mut any: Vec<(Occur, Box<dyn TQuery>)> = Vec::new();
    let mut add = |q: Box<dyn TQuery>, boost: f32| {
        any.push((Occur::Should, Box::new(BoostQuery::new(q, boost))));
    };
    for (field, boost) in [(f.title, 3.0), (f.text, 1.0)] {
        for c in asked {
            let last = c.words.last().map_or("", String::as_str);
            let t = Term::from_field_text(field, last);
            add(
                Box::new(TermQuery::new(t, IndexRecordOption::WithFreqs)),
                boost,
            );
        }
        for w in line.windows(2).filter(|w| w[0] != w[1]) {
            let two = w.iter().map(|w| Term::from_field_text(field, w)).collect();
            let mut p = PhraseQuery::new(two);
            p.set_slop(1);
            add(Box::new(p), boost);
        }
    }
    Box::new(BooleanQuery::new(any))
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
    let mut tok = index
        .tokenizer_for_field(f.text)
        .map_err(|e| e.to_string())?;
    let words = plain_words(q.text);
    if words.is_empty() {
        return Ok(Vec::new());
    }
    let n = searcher.num_docs() as f32;
    let idf = |w: &str| {
        let df = searcher
            .doc_freq(&Term::from_field_text(f.text, w))
            .unwrap_or(0) as f32;
        (1.0 + (n - df + 0.5).max(0.0) / (df + 0.5)).ln()
    };
    let (asked, line) = concepts(&mut tok, &words, idf);
    let parsed: Box<dyn TQuery> = if !q.words_only && has_syntax(q.text) {
        let mut parser = QueryParser::for_index(&index, vec![f.title, f.text]);
        parser.set_field_boost(f.title, 3.0);
        parser.parse_query_lenient(q.text).0
    } else {
        plain_query(&f, &asked, &line)
    };
    let query: Box<dyn TQuery> = if q.kinds.is_empty() {
        parsed
    } else {
        let kinds: Vec<(Occur, Box<dyn TQuery>)> = q
            .kinds
            .iter()
            .map(|k| {
                let t = TermQuery::new(Term::from_field_text(f.kind, k), IndexRecordOption::Basic);
                (Occur::Should, Box::new(t) as Box<dyn TQuery>)
            })
            .collect();
        Box::new(BooleanQuery::new(vec![
            (Occur::Must, parsed),
            (
                Occur::Must,
                Box::new(ConstScoreQuery::new(
                    Box::new(BooleanQuery::new(kinds)),
                    0.0,
                )),
            ),
        ]))
    };
    let limit = q.limit.max(1);
    // More than asked, so hits that tie at the limit are cut by id.
    let top = searcher
        .search(
            &query,
            &TopDocs::with_limit(CANDIDATES.max(limit + 16)).order_by_score(),
        )
        .map_err(|e| e.to_string())?;
    let whole: f32 = asked.iter().map(|c| c.idf).sum();
    let read = |at| -> Result<_, String> {
        let d: TantivyDocument = searcher.doc(at).map_err(|e| e.to_string())?;
        let s = move |field: Field| {
            d.get_first(field)
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_owned()
        };
        Ok(s)
    };
    let mut found = Vec::new();
    for (score, at) in top {
        let s = read(at)?;
        let (id, kind, title, text) = (s(f.id), s(f.kind), s(f.title), s(f.text));
        let (mut passage, near) = passage(&mut tok, &text, &asked);
        // A way of working is short and answers whole (GitHub issue 383):
        // a cut of it would leave out what to do.
        if WHOLE.contains(&kind.as_str()) {
            passage = text.clone();
        }
        let have = stems(&mut tok, &format!("{title}\n{passage}"));
        let have: Vec<&str> = have.iter().map(|(w, _, _)| w.as_str()).collect();
        let (held, sum) = holds(&have, &asked);
        let (covers, near) = if whole > 0.0 {
            (sum / whole, near / whole)
        } else {
            (1.0, 1.0)
        };
        let weigh = q.weigh.map_or(1.0, |w| w(&kind, &id));
        let hit = Hit {
            score: score * weigh * (0.1 + 0.4 * covers * covers + 0.5 * near * near),
            id,
            kind,
            path: s(f.path),
            title,
            passage,
            covers,
            held,
            when: s(f.when),
            uses: Vec::new(),
        };
        found.push((hit, s(f.uses)));
    }
    found.sort_by(|(a, _), (b, _)| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
    found.truncate(limit);
    let when_of = |id: &str| -> Option<String> {
        let t = TermQuery::new(Term::from_field_text(f.id, id), IndexRecordOption::Basic);
        let got = searcher
            .search(&t, &TopDocs::with_limit(1).order_by_score())
            .ok()?;
        Some(read(got.first()?.1).ok()?(f.when))
    };
    let mut hits = Vec::new();
    for (mut h, uses) in found {
        let mut named: Vec<(&str, &str)> = uses
            .lines()
            .map(|u| u.split_once('\t').unwrap_or((u, "")))
            .collect();
        named.sort_by_key(|(id, _)| {
            let name = id.split_once(':').map_or(*id, |(_, n)| n);
            !h.passage.contains(name)
        });
        h.uses = named
            .into_iter()
            .filter_map(|(id, written)| {
                Some(Use {
                    when: when_of(id)?,
                    id: id.to_owned(),
                    written: written.to_owned(),
                })
            })
            .take(USES)
            .collect();
        hits.push(h);
    }
    Ok(hits)
}

/// The kinds whose hits give their whole text as the passage.
pub const WHOLE: &[&str] = &["way"];

/// The most commands and tools a hit gives.
const USES: usize = 3;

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
            ..Entry::default()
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
            weigh: None,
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
                weigh: None,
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
                            weigh: None,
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
                weigh: None,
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
                weigh: None,
            },
        )
        .unwrap();
        assert_eq!(h[0].id, "command:theme pose make");
        assert_eq!(plain_words("a+b: c"), "a b c");
    }

    /// GitHub issue 344: a hit gives the passage that holds the words, the
    /// commands it names with when each is used, and how much of the
    /// question it holds; one that holds all of it comes before one that
    /// repeats a word of it.
    #[test]
    fn a_hit_answers_with_its_passage_and_the_commands_it_names() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("search");
        let mut turn = entry(
            "doc:a.md#turn",
            "doc",
            "Draws: Turn or scale a sprite",
            "Some words first. They say nothing of it.\n\nTo turn or scale a sprite, give its pose a transform. `gp theme build` writes it.\n",
        );
        turn.uses = vec![
            "command:gone".into(),
            "command:theme build\tgp theme build GAME".into(),
        ];
        let mut build = entry("command:theme build", "command", "gp theme build", "Build");
        build.when = "Build a theme.".into();
        let turns = entry(
            "row:x/turns",
            "row",
            "whose turn",
            "The turn of a turn takes its turn",
        );
        let mut all = vec![turn, build, turns];
        all.extend(
            (0..20).map(|i| entry(&format!("row:y/{i}"), "row", "music", "The music stops")),
        );
        rebuild(&dir, all).unwrap();
        let ask = |text: &str| {
            let q = Query {
                text,
                limit: 5,
                ..Query::default()
            };
            search(&dir, &q).unwrap()
        };
        let h = ask("can gp turn a sprite?");
        assert_eq!(h[0].id, "doc:a.md#turn");
        assert!(h[0].passage.contains("To turn or scale a sprite"));
        assert!(h[0].covers > 0.99, "{}", h[0].covers);
        // A command that is gone is not given.
        let when = "Build a theme.".into();
        let id = "command:theme build".into();
        let written = "gp theme build GAME".into();
        assert_eq!(h[0].uses, [Use { id, written, when }]);
        let row = h.iter().find(|h| h.id == "row:x/turns").unwrap();
        assert!(row.covers < 0.9, "{}", row.covers);
        // A word no record holds makes every hit cover less.
        assert!(ask("turn the kubernetes sprite")[0].covers < 0.8);
        // Words that name nothing ask for nothing.
        assert!(ask("yes please go on").is_empty());
    }

    #[test]
    fn no_is_read_with_the_word_after_it() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("search");
        rebuild(
            &dir,
            vec![
                entry(
                    "doc:rom",
                    "doc",
                    "A game",
                    "A game reads its ROM. A ROM is a game.",
                ),
                entry(
                    "doc:none",
                    "doc",
                    "Originals",
                    "Such a game has no ROM at all.",
                ),
            ],
        )
        .unwrap();
        let q = Query {
            text: "a game with no ROM",
            limit: 5,
            ..Query::default()
        };
        let h = search(&dir, &q).unwrap();
        assert_eq!(h[0].id, "doc:none");
        assert!(h[1].covers < 0.8, "{h:?}");
    }

    #[test]
    fn a_passage_is_cut_from_a_long_row_around_its_words() {
        let d = tempfile::tempdir().unwrap();
        let dir = d.path().join("search");
        let long = format!(
            "| {} the ledge is short {} |",
            "word ".repeat(300),
            "x ".repeat(300)
        );
        rebuild(&dir, vec![entry("doc:l", "doc", "Long", &long)]).unwrap();
        let q = Query {
            text: "ledge",
            limit: 1,
            ..Query::default()
        };
        let h = search(&dir, &q).unwrap();
        assert!(h[0].passage.contains("the ledge is short"), "{h:?}");
        assert!(h[0].passage.chars().count() < PASSAGE + 10);
    }
}
