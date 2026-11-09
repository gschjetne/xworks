//! Writing a story back as Markdown: each block it still holds as it was
//! read, unedited and where it was, is written as its author wrote it,
//! byte for byte; the rest afresh, in the file's habits, and read back to
//! check it says what the story does.
//!
//! The story is walked without recursion. Each container around what's
//! written puts its own marks before each line: a list item its marker on
//! its first line and spaces on the rest, a quote its `>`. A block written
//! as it was read already has them, as its author wrote them, so it's
//! written so only where every container around it is too, as it was.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt;
use std::ops::Range;
use std::sync::Arc;

use doc::{Document, Kind, Object, ObjectId, Paragraph, Props, Value};
use story::{StyleSheet, keys};

use crate::inline::{self, Style, Written};
use crate::read::{self, line_end, without_ending};
use crate::shape::{Form, Node, anonymous, canonical, shape_of, text_kind, vanishes};
use crate::{File, Habits, Source, Syntax, TextLine, fold};

/// What a story holds that Markdown can't: what it is, and the block that
/// has it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("Markdown can't hold {what}")]
pub struct Unheld {
    /// The block that has it.
    pub block: ObjectId,
    /// What it is.
    pub what: What,
}

/// What Markdown can't hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    /// A font set on text.
    Font,
    /// A size set on text.
    Size,
    /// A paragraph's own alignment, or a table's cell's that its column
    /// doesn't share.
    Alignment,
    /// A paragraph's own space above or below.
    Spacing,
    /// A paragraph's own indents.
    Indents,
    /// A paragraph's own line height.
    LineHeight,
    /// A paragraph's own tab stops.
    Tabs,
    /// Text in another language than the file's.
    Language,
    /// A style Markdown has no way to write.
    Style(String),
    /// A picture kept in the document rather than linked.
    KeptPicture,
    /// A heading or code in a table's cell.
    BlockInCell,
    /// A table's row with more cells than its header, or a header of none.
    Columns,
    /// A task whose item doesn't start with text.
    TaskStart,
    /// Marks where Markdown can't write them, such as emphasis that starts
    /// with punctuation in the middle of a word.
    Marks,
    /// Another property of the story's.
    Property(String),
    /// A change to the document's stylesheet, which Markdown has no room
    /// for: a Markdown file takes the program's.
    Stylesheet,
    /// A list definition chosen for a list, other than the one lists of
    /// its kind take.
    ListDefinition,
    /// A paragraph that starts a page of its own: a page break.
    PageBreak,
    /// A note in another series than the footnotes, such as an endnote:
    /// Markdown's footnotes are all of one kind.
    Endnote,
}

impl fmt::Display for What {
    /// What it is, as a sentence says it: "a font".
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            What::Font => f.write_str("a font"),
            What::Size => f.write_str("a size"),
            What::Alignment => f.write_str("an alignment"),
            What::Spacing => f.write_str("a paragraph's spacing"),
            What::Indents => f.write_str("indents"),
            What::LineHeight => f.write_str("a line height"),
            What::Tabs => f.write_str("tab stops"),
            What::Language => f.write_str("text in another language"),
            What::Style(name) => write!(f, "the style {name}"),
            What::KeptPicture => f.write_str("a picture kept in the document"),
            What::BlockInCell => f.write_str("a heading or code in a table's cell"),
            What::Columns => f.write_str("a row longer than its table's header"),
            What::TaskStart => f.write_str("a task that doesn't start with text"),
            What::Marks => f.write_str("marks where Markdown can't write them"),
            What::Property(key) => write!(f, "{key}"),
            What::Stylesheet => f.write_str("a change to the stylesheet"),
            What::ListDefinition => f.write_str("a list definition of a list's own"),
            What::PageBreak => f.write_str("a page break"),
            What::Endnote => f.write_str("an endnote"),
        }
    }
}

/// A line written: one of the file's, as it was, without its line ending,
/// its containers' marks in it, and where its text starts after them; or
/// written afresh, to go after theirs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Whole(Range<usize>, usize),
    Fresh(String),
}

/// What writing a block afresh made, kept so the next writing reuses it
/// while the block stays the same: whether its lines could be the file's,
/// on its first line and the rest, and its lines.
#[derive(Clone, Debug)]
pub(crate) struct Made {
    first: bool,
    rest: bool,
    lines: Vec<Line>,
}

/// What a container being written is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    Root,
    List,
    Item,
    Quote,
    /// A footnote's definition: a note's blocks, after its label.
    Note,
}

/// A container being written.
struct Open {
    id: ObjectId,
    frame: Frame,
    children: Vec<ObjectId>,
    next: usize,
    /// Whether it, and every container around it, is written as it was
    /// read, so lines of the file inside it can be written as they were.
    original: bool,
    /// What it puts before its first line, and the rest.
    first: String,
    rest: String,
    /// Whether its first line is still to come.
    pending: bool,
    /// Changes to its first line, where that's one of the file's: a list
    /// item's number or box, changed.
    splices: Vec<(Range<usize>, String)>,
    /// The block last written in it, and whether as it was.
    prev: Option<(ObjectId, bool)>,
    /// The marker of a list written just before the next block, which a
    /// list there mustn't share, or it would join it.
    after_list: Option<char>,
    /// A list's bullet or delimiter, whether it's numbered, the number its
    /// next item has, whether its numbers count up, and whether its items
    /// are apart.
    marker: char,
    ordered: bool,
    number: i64,
    counting: bool,
    loose: bool,
}

impl Open {
    fn new(id: ObjectId, frame: Frame, children: Vec<ObjectId>, original: bool) -> Open {
        Open {
            id,
            frame,
            children,
            next: 0,
            original,
            first: String::new(),
            rest: String::new(),
            pending: true,
            splices: Vec::new(),
            prev: None,
            after_list: None,
            marker: '-',
            ordered: false,
            number: 1,
            counting: true,
            loose: false,
        }
    }
}

/// The last writing's made blocks, and the document they were made from.
#[derive(Clone, Debug)]
pub(crate) struct Cache {
    pub document: Document,
    pub made: HashMap<ObjectId, Made>,
    /// The notes' labels it wrote, and the notes in reading order.
    pub labels: Arc<Labels>,
    /// The definitions text it read back could name.
    pub definitions: Vec<(Option<String>, String)>,
    /// The definitions of notes gone it kept for their repeats.
    pub kept_notes: KeptNotes,
    /// The work it did.
    #[cfg_attr(not(test), allow(dead_code, reason = "the tests read it"))]
    pub work: Work,
}

/// The work a writing did, which a keystroke's is little of, whatever the
/// story's size: the blocks it wrote afresh and read back to check; the
/// notes it labelled, over the whole story; and the labels it looked up
/// in text read back.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Work {
    pub read_back: usize,
    pub labelled: usize,
    pub looked_up: usize,
}

impl File {
    /// `document`'s story as this file: each block read from it and still
    /// as it was, where it was, written as it was, byte for byte; the rest
    /// written afresh in the file's habits, or else the standard style,
    /// and read back to check. With the file's front matter, line endings
    /// and byte order mark. An error if the story holds what Markdown
    /// can't, which nothing is written for.
    pub fn write(&mut self, document: &Document, sheet: &StyleSheet) -> Result<Vec<u8>, Unheld> {
        let cache = self.cache.take();
        let diff = document.changed_since(&self.baseline);
        let file = self.language.as_deref();
        let language = story_language(document, &diff, file);
        let changed = changed(document, &self.baseline, &diff, language.as_deref(), file);
        let mut work = Work::default();
        // The notes' labels as last written, where the document differs
        // from that one only where they can't change: not worked out again
        // over the whole story for a keystroke.
        let labels = match &cache {
            Some(c) if labels_kept(&c.document, document, &c.labels) => Arc::clone(&c.labels),
            _ => {
                let labels = labels(document, &self.labels);
                work.labelled = labels.order.len();
                Arc::new(labels)
            }
        };
        // The notes the file had that are gone, but whose labels references
        // kept as written, repeats, still use: their definitions stay, as
        // they were, as a reference deleted isn't its footnote deleted
        // (W4's coordinator, 2026-11-09, for the owner's review).
        let kept_notes: KeptNotes = self
            .notes
            .keys()
            .filter(|&&note| !document.is_note(note))
            .filter_map(|&note| {
                let Some(Value::Text(label)) = self.baseline.block(note)?.props.get(keys::LABEL)
                else {
                    return None;
                };
                let folded = fold(label);
                (labels.repeated.contains(&folded) && !labels.folded.contains_key(&folded))
                    .then(|| (note, (folded, label.clone())))
            })
            .collect();
        let mut writer = Writer {
            file: self,
            document,
            sheet,
            changed,
            language,
            baseline: &self.baseline,
            out: String::new(),
            open: Vec::new(),
            definitions: std::cell::OnceCell::new(),
            last: None,
            made: HashMap::new(),
            labels,
            notes: Vec::new(),
            emitted: HashSet::new(),
            kept_notes,
            work: Cell::new(work),
        };
        // The blocks the last writing made are written as it made them only
        // where what writing them read besides is as it was: the notes'
        // labels, which marks are written with and text read back takes,
        // and the definitions it may name, notes' kept too. A note inserted
        // or deleted, or a definition edited, has them written afresh. The
        // definitions are found once for every writing, kept with what it
        // made.
        let definitions = writer.definitions();
        let last = cache.as_ref().filter(|c| {
            (Arc::ptr_eq(&c.labels, &writer.labels) || c.labels.of == writer.labels.of)
                && c.definitions == definitions
                && c.kept_notes == writer.kept_notes
        });
        writer.last = last;
        let written = writer.run();
        let (out, made, labels, definitions, kept_notes, work) = (
            std::mem::take(&mut writer.out),
            std::mem::take(&mut writer.made),
            std::mem::take(&mut writer.labels),
            writer.definitions.take().unwrap_or_default(),
            std::mem::take(&mut writer.kept_notes),
            writer.work.get(),
        );
        drop(writer);
        match written {
            Ok(()) => {
                self.cache = Some(Cache {
                    document: document.clone(),
                    made,
                    labels,
                    definitions,
                    kept_notes,
                    work,
                });
                let mut bytes = Vec::with_capacity(out.len() + 3);
                if self.bom {
                    bytes.extend_from_slice(b"\xef\xbb\xbf");
                }
                bytes.extend_from_slice(out.as_bytes());
                Ok(bytes)
            }
            Err(e) => {
                self.cache = cache;
                Err(e)
            }
        }
    }

    /// Whether Markdown holds everything `document`'s story does: what
    /// [`File::write`] checks, without writing.
    pub fn holds(&mut self, document: &Document, sheet: &StyleSheet) -> Result<(), Unheld> {
        self.write(document, sheet).map(drop)
    }
}

/// The language `document`'s story is in, for its file's front matter
/// (review jy4a2tx5): the file's, `file`, unless every paragraph has been
/// put in one other language, its text all in it too. `diff` is what
/// differs from the story as the file was read.
fn story_language(document: &Document, diff: &[ObjectId], file: Option<&str>) -> Option<String> {
    let the_files = || file.map(str::to_string);
    let same = |a: &str, b: &str| a.eq_ignore_ascii_case(b);
    let mut other: Option<&str> = None;
    let mut count = 0;
    for &id in diff {
        let Some(p) = document.paragraph(id) else {
            continue;
        };
        let Some(Value::Text(tag)) = p.props.get(keys::LANGUAGE) else {
            continue;
        };
        if file.is_some_and(|f| same(f, tag)) {
            continue;
        }
        match other {
            Some(o) if !same(o, tag) => return the_files(),
            _ => other = Some(tag),
        }
        let own = |r: &doc::Run| matches!(r.props.get(keys::LANGUAGE), Some(Value::Text(t)) if !same(t, tag));
        if p.runs.iter().any(own) {
            return the_files();
        }
        count += 1;
    }
    match other {
        // Every paragraph: the reader gave each the file's language, so
        // only a story wholly changed has none in it.
        Some(o) if count == document.paragraphs().len() => Some(o.to_string()),
        _ => the_files(),
    }
}

/// Whether `a` is `b`, as the file had it, but for being in `language`,
/// the story's, where `b` was in `file`'s: as Markdown writes them alike.
fn only_language(a: &Object, b: &Object, language: Option<&str>, file: Option<&str>) -> bool {
    let (Object::Paragraph(a), Object::Paragraph(b), Some(language)) = (a, b, language) else {
        return false;
    };
    let tag = |p: &Paragraph| match p.props.get(keys::LANGUAGE) {
        Some(Value::Text(t)) => Some(t.to_lowercase()),
        _ => None,
    };
    if tag(a) != Some(language.to_lowercase()) || tag(b) != file.map(str::to_lowercase) {
        return false;
    }
    let mut props = a.props.clone();
    props.remove(keys::LANGUAGE);
    let mut had = b.props.clone();
    had.remove(keys::LANGUAGE);
    props == had && a.parent == b.parent && a.text == b.text && a.runs == b.runs
}

/// The blocks of `document` that aren't as `baseline` has them, with
/// everything in them, and the containers they're in: of `diff`, those
/// not as the very objects the two share, so it takes time in what was
/// edited. A paragraph put in `language`, the story's, where it was in
/// `file`'s, is as it was: its language is the front matter's.
fn changed(
    document: &Document,
    baseline: &Document,
    diff: &[ObjectId],
    language: Option<&str>,
    file: Option<&str>,
) -> HashSet<ObjectId> {
    let mut out = HashSet::new();
    let moved = language.map(str::to_lowercase) != file.map(str::to_lowercase);
    for &id in diff {
        // Undone, an edit leaves an object as it was, if not the very one.
        if let (Some(a), Some(b)) = (document.object(id), baseline.object(id))
            && (a == b || (moved && only_language(a, b, language, file)))
        {
            continue;
        }
        let mut at = Some(id);
        while let Some(x) = at {
            if !out.insert(x) {
                break;
            }
            // A note edited is its definition's change, not its mark's
            // paragraph's (review dkvf0b3a).
            if document.is_note(x) || baseline.is_note(x) {
                break;
            }
            at = document.parent(x).or_else(|| baseline.parent(x));
        }
    }
    out
}

struct Writer<'a> {
    file: &'a File,
    document: &'a Document,
    sheet: &'a StyleSheet,
    /// What's been edited since the file was read, and the containers
    /// it's in.
    changed: HashSet<ObjectId>,
    /// The language the story is in, which its front matter says.
    language: Option<String>,
    baseline: &'a Document,
    out: String,
    open: Vec<Open>,
    /// The story's link reference definitions, which text read back to
    /// check it is read with, as the file reads it.
    definitions: std::cell::OnceCell<Vec<(Option<String>, String)>>,
    last: Option<&'a Cache>,
    made: HashMap<ObjectId, Made>,
    /// The label each note's mark is written with, and the notes in
    /// reading order.
    labels: Arc<Labels>,
    /// The definitions of the notes the file had, where they were, each
    /// with what's written there: as they were (none), afresh, or nothing
    /// for a note that's gone; in the file's order.
    notes: Vec<(Range<usize>, ObjectId, Option<String>)>,
    /// The notes whose definitions are written.
    emitted: HashSet<ObjectId>,
    /// The notes gone whose definitions stay, for their repeats.
    kept_notes: KeptNotes,
    /// The work done.
    work: Cell<Work>,
}

/// Notes the file had that are gone, whose definitions are kept as they
/// were as references kept as written still use their labels: each with
/// its label, folded and as it was.
pub(crate) type KeptNotes = BTreeMap<ObjectId, (String, String)>;

/// The label each of a document's notes is written with; the notes, in
/// reading order; each note by its label, folded, and the longest of
/// those; whether a note was numbered, having no label of its own to
/// keep; and the labels, folded, of the references kept as written, as a
/// note's repeats are.
#[derive(Clone, Debug, Default)]
pub(crate) struct Labels {
    pub of: HashMap<ObjectId, String>,
    pub order: Vec<ObjectId>,
    pub folded: HashMap<String, ObjectId>,
    pub longest: usize,
    pub numbered: bool,
    pub repeated: HashSet<String>,
}

impl Labels {
    /// Note `note`'s label.
    fn get(&self, note: &ObjectId) -> Option<&String> {
        self.of.get(note)
    }

    /// The notes `text`, folded, refers to, `[^label]`, each once, in the
    /// order of their first references, with their labels folded: found
    /// from the references, not by looking for every label. With how many
    /// labels it looked up.
    fn referenced<'t>(&self, text: &'t str) -> (Vec<(ObjectId, &'t str)>, usize) {
        let mut out: Vec<(ObjectId, &str)> = Vec::new();
        let mut looked_up = 0;
        for (at, _) in text.match_indices("[^") {
            let start = at + 2;
            let end = text.len().min(start + self.longest + 1);
            // Each `]` that could end a label: ASCII, so on a character's
            // boundary.
            let ends = text.as_bytes()[start..end]
                .iter()
                .enumerate()
                .filter(|&(_, &b)| b == b']');
            for (i, _) in ends {
                let label = &text[start..start + i];
                looked_up += 1;
                if let Some(&note) = self.folded.get(label)
                    && !out.iter().any(|&(n, _)| n == note)
                {
                    out.push((note, label));
                }
            }
        }
        (out, looked_up)
    }
}

/// The labels, folded, of the references paragraph `p` keeps as written,
/// as a note's repeats are: runs that are footnotes' references, one or,
/// where they've come together, several.
fn repeats(p: &Paragraph) -> Vec<String> {
    let mut out = Vec::new();
    if !p.runs.iter().any(|r| r.props.contains_key(keys::SOURCE)) {
        return out;
    }
    let mut chars = p.text.chars();
    for run in &p.runs {
        let footnote =
            matches!(run.props.get(keys::SOURCE), Some(Value::Text(k)) if k == "footnote");
        if !footnote {
            chars.by_ref().take(run.len as usize).for_each(drop);
            continue;
        }
        let text: String = chars.by_ref().take(run.len as usize).collect();
        out.extend(bracketed(&text));
    }
    out
}

/// The label, folded, of every `[^label]` in `text`, whether Markdown
/// reads it as a reference there or not.
fn bracketed(text: &str) -> impl Iterator<Item = String> + '_ {
    text.match_indices("[^").filter_map(|(at, _)| {
        let rest = &text[at + 2..];
        rest.find(']').map(|end| fold(&rest[..end]))
    })
}

/// Whether `now`'s notes' labels are those `labels` gives `before`'s: the
/// two differ only in paragraphs whose marks name the same notes in the
/// same order, that keep the same references as written, and, where a
/// note was numbered, which no number could be taken by, holding no
/// footnote's reference. A keystroke leaves them so.
fn labels_kept(before: &Document, now: &Document, labels: &Labels) -> bool {
    let notes =
        |p: &doc::Paragraph| -> Vec<ObjectId> { p.marks().into_iter().map(|(_, n)| n).collect() };
    now.changed_since(before)
        .iter()
        .all(|&id| match (before.paragraph(id), now.paragraph(id)) {
            (Some(a), Some(b)) => {
                (!a.has_marks() && !b.has_marks() || notes(a) == notes(b))
                    && repeats(a) == repeats(b)
                    && !(labels.numbered && (a.text.contains("[^") || b.text.contains("[^")))
            }
            _ => false,
        })
}

/// The label each of `document`'s notes is written with: its own, if no
/// note before it in reading order has it; or else the smallest number
/// no note has, nor the file, `taken`, nor text kept as written, folded,
/// where it would name another definition or come before the mark.
fn labels(document: &Document, taken: &HashSet<String>) -> Labels {
    let mut out = Labels::default();
    let mut used: HashSet<String> = HashSet::new();
    let mut unlabelled = Vec::new();
    let all = document.subtree(document.root());
    for &id in &all {
        if let Some(p) = document.paragraph(id) {
            out.repeated.extend(repeats(p));
            continue;
        }
        let Some(b) = document.block(id).filter(|b| b.kind == Kind::Note) else {
            continue;
        };
        out.order.push(id);
        match b.props.get(keys::LABEL) {
            Some(Value::Text(l)) if valid_label(l) && used.insert(fold(l)) => {
                out.of.insert(id, l.clone());
                let folded = fold(l);
                out.longest = out.longest.max(folded.len());
                out.folded.insert(folded, id);
            }
            _ => unlabelled.push(id),
        }
    }
    if unlabelled.is_empty() {
        return out;
    }
    out.numbered = true;
    // The labels in what's kept as written: definitions, and references
    // repeated or to nothing; and every `[^label]` in it, as a definition
    // of its label would make one a reference, as text typed into a
    // definition kept as written may be.
    let mut kept: HashSet<String> = HashSet::new();
    for &id in &all {
        if let Some(p) = document.paragraph(id)
            && p.text.contains("[^")
            && (p.props.contains_key(keys::SOURCE)
                || p.runs.iter().any(|r| r.props.contains_key(keys::SOURCE)))
        {
            kept.extend(read::footnote_labels(&p.text));
            kept.extend(bracketed(&p.text));
        }
    }
    let mut n = 1u64;
    for id in unlabelled {
        let label = loop {
            let candidate = n.to_string();
            n += 1;
            if !used.contains(&candidate)
                && !taken.contains(&candidate)
                && !kept.contains(&candidate)
            {
                break candidate;
            }
        };
        used.insert(label.clone());
        out.longest = out.longest.max(label.len());
        out.folded.insert(label.clone(), id);
        out.of.insert(id, label);
    }
    out
}

/// Whether `label` can be a footnote's: some characters, no space, nor
/// what would end it; or else, as a label read from a file may have
/// more, whether pulldown-cmark reads it as one.
fn valid_label(label: &str) -> bool {
    let plain = !label.is_empty()
        && label.chars().count() <= 100
        && !label
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '[' | ']' | '\\' | '^'));
    plain || {
        let probe = format!("x[^{label}]\n\n[^{label}]: y\n");
        pulldown_cmark::Parser::new_ext(&probe, crate::OPTIONS).any(
            |e| matches!(e, pulldown_cmark::Event::FootnoteReference(l) if fold(&l) == fold(label)),
        )
    }
}

impl<'a> Writer<'a> {
    fn text(&self) -> &'a str {
        &self.file.text
    }

    /// Whether `id` is as the file had it, with everything in it.
    fn unchanged(&self, id: ObjectId) -> bool {
        !self.changed.contains(&id) && self.baseline.object(id).is_some()
    }

    fn habits(&self) -> &Habits {
        &self.file.habits
    }

    fn ending(&self) -> &'static str {
        self.file.ending
    }

    fn run(&mut self) -> Result<(), Unheld> {
        self.plan_notes()?;
        let (front, added) = self.front_matter();
        if let Some(front) = front {
            self.out.push_str(&front);
        }
        let root = self.document.root();
        let children = self.document.children(root).to_vec();
        self.open.push(Open::new(root, Frame::Root, children, true));
        self.write_open()?;
        self.trailing_notes()?;
        if !self.file.final_newline {
            if self.out.ends_with("\r\n") {
                self.out.truncate(self.out.len() - 2);
            } else if self.out.ends_with(['\n', '\r']) {
                self.out.pop();
            }
        }
        // A thematic break first would be read as front matter's start,
        // if another follows: a blank line first.
        if !added && self.file.front.is_none() && read::front_matter(&self.out).is_some() {
            self.out.insert_str(0, self.file.ending);
        }
        Ok(())
    }

    /// Writes what's open, until nothing is.
    fn write_open(&mut self) -> Result<(), Unheld> {
        while let Some(top) = self.open.last_mut() {
            if top.next >= top.children.len() {
                self.close()?;
                continue;
            }
            if self.copy_run() {
                continue;
            }
            let Some(top) = self.open.last_mut() else {
                break;
            };
            let child = top.children[top.next];
            if let Some(note) = self.note_before(child) {
                self.open_note(note)?;
                continue;
            }
            let Some(top) = self.open.last_mut() else {
                break;
            };
            top.next += 1;
            self.child(child)?;
        }
        Ok(())
    }

    /// The note whose definition is to be written before `child`, a
    /// footnote's definition kept as written, as it has the note's label:
    /// one not yet written, which written after it would read as a
    /// definition repeated, and the note as this one.
    fn note_before(&self, child: ObjectId) -> Option<ObjectId> {
        // In a note, a definition is in another, and never a note's.
        if self.open.iter().any(|o| o.frame == Frame::Note) {
            return None;
        }
        let top = self.open.last()?;
        if top.frame == Frame::Root
            && top.next + 1 == top.children.len()
            && let Some(note) = self.note_before_open_end(child, self.kept_gap(child))
        {
            return Some(note);
        }
        let p = self.document.paragraph(child)?;
        if p.props.get(keys::SOURCE) != Some(&Value::Text("footnote".to_string())) {
            return None;
        }
        let rest = p.text.trim_start_matches(' ').strip_prefix("[^")?;
        let label = fold(&rest[..rest.find("]:")?]);
        self.labels
            .folded
            .get(&label)
            .copied()
            .filter(|&note| !self.emitted.contains(&note) && self.document.is_note(note))
    }

    /// The first note not yet written, if `child`, the story's last block,
    /// is HTML kept as written that takes in what follows it, as a comment
    /// left open: a definition written after it would be its text.
    /// Those whose definitions the file's text `gap` before it has, which
    /// are written there, aren't.
    fn note_before_open_end(&self, child: ObjectId, gap: Option<Range<usize>>) -> Option<ObjectId> {
        let p = self.document.paragraph(child)?;
        if p.props.get(keys::SOURCE) != Some(&Value::Text("html".to_string())) {
            return None;
        }
        let probe = format!("{}\n\nx\n", p.text.replace('\u{2028}', "\n"));
        let ends = pulldown_cmark::Parser::new_ext(&probe, crate::OPTIONS).any(|e| {
            matches!(
                e,
                pulldown_cmark::Event::Start(pulldown_cmark::Tag::Paragraph)
            )
        });
        if ends {
            return None;
        }
        let in_gap = |note: ObjectId| {
            gap.as_ref().is_some_and(|g| {
                self.notes
                    .iter()
                    .any(|(l, n, _)| *n == note && l.start >= g.start && l.end <= g.end)
            })
        };
        self.labels
            .order
            .iter()
            .copied()
            .find(|&id| !self.emitted.contains(&id) && !in_gap(id))
    }

    /// The file's text [`Writer::separate`] writes before `id` as the file
    /// had it, if it does: what's between the block written before it and
    /// it, or before it, the first in the story.
    fn kept_gap(&self, id: ObjectId) -> Option<Range<usize>> {
        let top = self.open.last()?;
        let src = self.file.sources.get(&id)?;
        if !top.original || src.lines.is_empty() {
            return None;
        }
        match top.prev {
            None => (top.frame == Frame::Root && src.prev.is_none())
                .then(|| self.file.front.as_ref().map_or(0, |f| f.end)..src.lines.start),
            Some((prev, _)) => {
                let had = self.file.sources.get(&prev)?;
                (src.prev == Some(prev)
                    && src.parent == top.id
                    && !had.lines.is_empty()
                    && had.lines.end <= src.lines.start)
                    .then_some(had.lines.end..src.lines.start)
            }
        }
    }

    /// Opens note `note`'s definition as a block of the innermost
    /// container: its label, and its blocks, the first on the label's
    /// line and the rest indented under it.
    fn open_note(&mut self, note: ObjectId) -> Result<(), Unheld> {
        self.check_note(note)?;
        self.separate(note, false);
        self.top().prev = Some((note, false));
        let label = self.labels.get(&note).cloned().unwrap_or_default();
        let children = self.document.children(note).to_vec();
        let mut open = Open::new(note, Frame::Note, children, false);
        open.first = format!("[^{label}]: ");
        open.rest = "    ".to_string();
        self.open.push(open);
        self.emitted.insert(note);
        Ok(())
    }

    // ---- notes

    /// What's written of each note the file had, where its definition was:
    /// as it was, if neither it nor its label changed; afresh in its
    /// place, if it was edited; nothing, if it's gone.
    fn plan_notes(&mut self) -> Result<(), Unheld> {
        let mut planned: Vec<(Range<usize>, ObjectId, Option<String>)> = Vec::new();
        let mut file_notes: Vec<(&ObjectId, &crate::NoteSource)> = self.file.notes.iter().collect();
        file_notes.sort_by_key(|(_, s)| s.lines.start);
        for (&note, source) in file_notes {
            let alive = self.document.is_note(note);
            let label = self.labels.get(&note);
            let had = match self
                .baseline
                .block(note)
                .and_then(|b| b.props.get(keys::LABEL))
            {
                Some(Value::Text(l)) => Some(l),
                _ => None,
            };
            let what = if !alive {
                // Gone, but kept as it was where its repeats use it.
                (!self.kept_notes.contains_key(&note)).then(String::new)
            } else if self.unchanged(note) && label == had {
                None
            } else {
                Some(self.definition(note, &source.prefix)?)
            };
            planned.push((source.lines.clone(), note, what));
        }
        self.notes = planned;
        Ok(())
    }

    /// Note `note`'s definition, written afresh: its label, and its blocks,
    /// the first on the label's line and the rest indented under it, each
    /// line after what its containers put there, `prefix`.
    fn definition(&mut self, note: ObjectId, prefix: &str) -> Result<String, Unheld> {
        self.check_note(note)?;
        let b = self.document.block(note).expect("a note");
        let label = self.labels.get(&note).cloned().unwrap_or_default();
        let rest: String = prefix
            .chars()
            .map(|c| if c == '>' { '>' } else { ' ' })
            .collect();
        let mut open = Open::new(note, Frame::Note, b.children.clone(), false);
        open.first = format!("{prefix}[^{label}]: ");
        open.rest = format!("{rest}    ");
        let out = std::mem::take(&mut self.out);
        let around = std::mem::replace(&mut self.open, vec![open]);
        let written = self.write_open();
        let text = std::mem::replace(&mut self.out, out);
        self.open = around;
        written.map(|()| text)
    }

    /// Refuses note `note` if Markdown can't hold it: an endnote, or a
    /// property a footnote's definition can't say.
    fn check_note(&self, note: ObjectId) -> Result<(), Unheld> {
        let b = self.document.block(note).expect("a note");
        for (key, value) in &b.props {
            match key.as_str() {
                keys::LABEL => {}
                keys::SERIES => {
                    let footnote = match value {
                        Value::Ref(id) => self.sheet.footnotes().id == Some(*id),
                        _ => true,
                    };
                    if !footnote {
                        return Err(Unheld {
                            block: note,
                            what: What::Endnote,
                        });
                    }
                }
                _ => {
                    return Err(Unheld {
                        block: note,
                        what: What::Property(key.clone()),
                    });
                }
            }
        }
        Ok(())
    }

    /// The file's text in `range`, as it's written: with `splices` to it,
    /// and each note's definition in it as it's written now. Notes whose
    /// definitions it writes are written.
    fn spliced(&mut self, range: Range<usize>, splices: &[(Range<usize>, String)]) -> String {
        let text = self.text();
        let mut all: Vec<(Range<usize>, String)> = splices
            .iter()
            .filter(|(r, _)| r.start >= range.start && r.end <= range.end)
            .cloned()
            .collect();
        for (lines, note, what) in notes_in(&self.notes, &range) {
            if lines.end > range.end {
                continue;
            }
            // Written already, before a definition of its label kept as
            // written: gone from here.
            let empty = Some(String::new());
            let what = if self.emitted.contains(note) {
                &empty
            } else {
                what
            };
            match what {
                None => {
                    self.emitted.insert(*note);
                }
                Some(written) if !written.is_empty() => {
                    self.emitted.insert(*note);
                    all.push((lines.clone(), written.clone()));
                }
                Some(_) => {
                    // Gone: its lines, and a blank line after them, or
                    // else before.
                    let blank = |r: &Range<usize>| {
                        text[r.clone()]
                            .trim_matches(|c: char| c.is_whitespace() || c == '>')
                            .is_empty()
                    };
                    let after = lines.end..line_end(text, lines.end);
                    let gone = if after.end > after.start && after.end <= range.end && blank(&after)
                    {
                        lines.start..after.end
                    } else {
                        let before_start = text[..lines.start.saturating_sub(1)]
                            .rfind(['\n', '\r'])
                            .map_or(0, |i| i + 1);
                        let before = before_start..lines.start;
                        if before.start >= range.start
                            && before.end > before.start
                            && blank(&before)
                        {
                            before.start..lines.end
                        } else {
                            lines.clone()
                        }
                    };
                    all.push((gone, String::new()));
                }
            }
        }
        all.sort_by_key(|(r, _)| r.start);
        let mut out = String::with_capacity(range.len());
        let mut at = range.start;
        for (r, s) in all {
            if r.start < at {
                continue;
            }
            out.push_str(&text[at..r.start]);
            out.push_str(&s);
            at = r.end;
        }
        out.push_str(&text[at..range.end]);
        out
    }

    /// Writes the definitions of the notes not yet written, after the
    /// story, where files keep them: those of new notes, and those whose
    /// places weren't written as the file had them.
    fn trailing_notes(&mut self) -> Result<(), Unheld> {
        // The notes gone whose definitions are kept go here, as they were,
        // where nothing wrote them where they were and they were alone on
        // their lines.
        let kept = self.kept_notes.keys().copied().filter(|note| {
            self.file
                .notes
                .get(note)
                .is_some_and(|s| s.prefix.is_empty())
        });
        let notes: Vec<ObjectId> = self
            .labels
            .order
            .iter()
            .copied()
            .chain(kept)
            .filter(|id| !self.emitted.contains(id))
            .collect();
        for note in notes {
            let planned = self
                .notes
                .iter()
                .find(|(_, n, _)| *n == note)
                .map(|(lines, _, what)| (lines.clone(), what.clone()));
            let text = match planned {
                // As it was, where it was alone on its lines.
                Some((lines, None))
                    if self
                        .file
                        .notes
                        .get(&note)
                        .is_some_and(|s| s.prefix.is_empty()) =>
                {
                    let mut text = self.text()[lines].to_string();
                    if !text.ends_with(['\n', '\r']) {
                        text.push_str(self.ending());
                    }
                    text
                }
                _ => self.definition(note, "")?,
            };
            let e = self.ending();
            if !self.out.is_empty() {
                if !self.out.ends_with(['\n', '\r']) {
                    self.out.push_str(e);
                }
                if !self.out.ends_with(&format!("{e}{e}")) {
                    self.out.push_str(e);
                }
            }
            self.out.push_str(&text);
            self.emitted.insert(note);
        }
        Ok(())
    }

    /// Copies the story's next blocks, after one written as the file had
    /// it, as far as each is as the file had it, right after the one
    /// before it there: the file's text from the end of the one written to
    /// the end of the last, blocks and what's between them, as writing
    /// each as it was would, but at once, so writing takes time in what
    /// was edited rather than in the whole story. Whether it copied any.
    fn copy_run(&mut self) -> bool {
        let Some(top) = self.open.last() else {
            return false;
        };
        let Some((last, true)) = top.prev else {
            return false;
        };
        if top.frame != Frame::Root || !top.original || top.next == 0 {
            return false;
        }
        let sources = &self.file.sources;
        let list_marker = |id: ObjectId| match sources.get(&id).map(|s| &s.syntax) {
            Some(Syntax::List { marker, .. }) => Some(*marker),
            _ => None,
        };
        let (from, mut end) = (top.next, top.next);
        let mut before = last;
        while let Some(&c) = top.children.get(end) {
            let fits = self.unchanged(c)
                && sources.get(&c).is_some_and(|s| {
                    !s.lines.is_empty()
                        && s.prev == Some(before)
                        && s.first_of.is_empty()
                        && s.parent == top.id
                })
                // A list right after one of its bullet would join it, but
                // for a note's definition between them.
                && !(list_marker(c).is_some()
                    && list_marker(c) == list_marker(before)
                    && !self.defined_between(before, c))
                // HTML left open at the end, with a note's definition to
                // go before it.
                && !(end + 1 == top.children.len()
                    && self
                        .note_before_open_end(c, Some(sources[&before].lines.end..sources[&c].lines.start))
                        .is_some());
            if !fits {
                break;
            }
            before = c;
            end += 1;
        }
        if end == from {
            return false;
        }
        let start = sources[&last].lines.end;
        let stop = sources[&before].lines.end;
        let text = self.spliced(start..stop, &[]);
        self.out.push_str(&text);
        if !self.out.is_empty() && !self.out.ends_with(['\n', '\r']) {
            self.out.push_str(self.file.ending);
        }
        let after_list = list_marker(before);
        let top = self.top();
        top.next = end;
        top.prev = Some((before, true));
        top.after_list = after_list;
        top.pending = false;
        true
    }

    /// The front matter to write, and whether it's added, the file having
    /// none: the file's as it was, unless the story is in another
    /// language than it says, when its `lang` says that one, edited in
    /// place or added; or, with none, YAML's, `lang` alone, and a blank
    /// line after it.
    fn front_matter(&self) -> (Option<String>, bool) {
        let front = self.file.front.clone().map(|r| self.text()[r].to_string());
        let same = match (&self.language, &self.file.language) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            (a, b) => a == b,
        };
        let Some(tag) = self.language.as_deref().filter(|_| !same) else {
            return (front, false);
        };
        match front {
            Some(front) => (Some(with_lang(&front, tag)), false),
            None => {
                let e = self.ending();
                (Some(format!("---{e}lang: {tag}{e}---{e}{e}")), true)
            }
        }
    }

    fn top(&mut self) -> &mut Open {
        self.open.last_mut().expect("a container is open")
    }

    /// The list items whose first line is still to come, innermost first.
    fn pending_items(&self) -> Vec<ObjectId> {
        self.open
            .iter()
            .rev()
            .take_while(|o| o.pending)
            .filter(|o| o.frame == Frame::Item)
            .map(|o| o.id)
            .collect()
    }

    /// Their changes to their first line.
    fn pending_splices(&self) -> Vec<(Range<usize>, String)> {
        self.open
            .iter()
            .filter(|o| o.pending && o.frame == Frame::Item)
            .flat_map(|o| o.splices.iter().cloned())
            .collect()
    }

    // ---- lines

    /// What goes before a line written afresh: each container's, its first
    /// line's if that's still to come.
    fn prefix(&mut self) -> String {
        let mut s = String::new();
        for o in &mut self.open {
            s.push_str(if o.pending { &o.first } else { &o.rest });
            o.pending = false;
        }
        s
    }

    /// A line written afresh, after its containers' marks; a blank line if
    /// it's empty.
    fn fresh(&mut self, content: &str) {
        let ending = self.ending();
        if content.is_empty() && !self.open.iter().any(|o| o.pending && !o.first.is_empty()) {
            // What every container puts before its lines, less the spaces
            // that would end it: a quote's `>` in a list item keeps the
            // item's indent.
            let blank: String = self.open.iter().map(|o| o.rest.as_str()).collect();
            self.out.push_str(blank.trim_end());
            self.out.push_str(ending);
            return;
        }
        let prefix = self.prefix();
        let line = format!("{prefix}{content}");
        self.out.push_str(if content.is_empty() {
            line.trim_end()
        } else {
            &line
        });
        self.out.push_str(ending);
    }

    /// The file's lines `range`, as they were but for `splices` to them,
    /// and the notes' definitions in them as they're written now, ending
    /// in a line ending.
    fn whole(&mut self, range: Range<usize>, splices: &[(Range<usize>, String)]) {
        let text = self.spliced(range, splices);
        self.out.push_str(&text);
        if !self.out.ends_with(['\n', '\r']) && !self.out.is_empty() {
            self.out.push_str(self.file.ending);
        }
        for o in &mut self.open {
            o.pending = false;
        }
    }

    /// `lines`, a block's, written.
    fn lines(&mut self, lines: &[Line]) {
        for (i, line) in lines.iter().enumerate() {
            match line {
                Line::Whole(range, _) => {
                    let splices = if i == 0 {
                        self.pending_splices()
                    } else {
                        Vec::new()
                    };
                    let end = line_end(self.text(), range.end);
                    self.whole(range.start..end, &splices);
                }
                Line::Fresh(content) => self.fresh(content),
            }
        }
    }

    // ---- blocks

    /// Writes `id`, a child of the innermost container.
    fn child(&mut self, id: ObjectId) -> Result<(), Unheld> {
        let document = self.document;
        let Some(object) = document.object(id) else {
            return Ok(());
        };
        // What Markdown writes as nothing; but what the file had, as it
        // had it.
        let whole = self.whole_plan(id);
        match object {
            Object::Paragraph(p) if whole.is_none() && vanishes(p, self.sheet) => {
                self.check_paragraph(id, p, false, false)?;
                return Ok(());
            }
            Object::Block(b)
                if matches!(b.kind, Kind::List | Kind::Table) && b.children.is_empty() =>
            {
                return Ok(());
            }
            _ => {}
        }
        let place = self.may_be_whole(id);
        self.separate(id, whole.is_some());
        let after_list = self.top().after_list.take();
        self.top().prev = Some((id, whole.is_some()));
        if let Some(splices) = whole {
            let lines = self.file.sources[&id].lines.clone();
            self.whole(lines, &splices);
            if let Object::Block(b) = object
                && b.kind == Kind::List
                && let Some(Syntax::List { marker, .. }) =
                    self.file.sources.get(&id).map(|s| &s.syntax)
            {
                self.top().after_list = Some(*marker);
            }
            if let Object::Block(b) = object
                && b.kind == Kind::Item
            {
                self.top().number += 1;
            }
            return Ok(());
        }
        match object {
            Object::Paragraph(p) => {
                let lines = self.paragraph(id, p, place)?;
                self.lines(&lines);
            }
            Object::Block(b) => match b.kind {
                Kind::List => self.open_list(id, after_list)?,
                Kind::Item => self.open_item(id)?,
                Kind::Quote => self.open_quote(id)?,
                Kind::Table => self.table(id)?,
                Kind::Row => {}
                Kind::Rule => self.rule(id)?,
                // A note is its mark's paragraph's, never a child.
                Kind::Note => {}
            },
            Object::Story(_) | Object::Sheet(_) | Object::Style(_) => {}
        }
        Ok(())
    }

    /// The changes to the first line of `id`, if it's to be written as the
    /// file had it: as it was read, where it was, its containers written
    /// as they were.
    fn whole_plan(&self, id: ObjectId) -> Option<Vec<(Range<usize>, String)>> {
        let src = self.file.sources.get(&id)?;
        if !self.unchanged(id) || !self.in_place(src) {
            return None;
        }
        let top = self.open.last()?;
        if self.pending_items() != src.first_of {
            return None;
        }
        let mut splices = self.pending_splices();
        match &src.syntax {
            // An indented code block only after what it was after: after a
            // list it would be the list's.
            Syntax::Code(None) if top.prev.map(|p| p.0) != src.prev => return None,
            // A list after a list with its marker would join it, but for a
            // note's definition between them.
            Syntax::List { marker, .. }
                if top.after_list == Some(*marker)
                    && !top
                        .prev
                        .is_some_and(|(prev, _)| self.defined_between(prev, id)) =>
            {
                return None;
            }
            Syntax::Item { marker, .. } => {
                // Its number, if its list counts and it's moved.
                let want = self.marker_text(top);
                let had = &self.text()[marker.clone()];
                if want != had {
                    if want.len() != had.len() {
                        return None;
                    }
                    splices.push((marker.clone(), want));
                }
            }
            _ => {}
        }
        Some(splices)
    }

    /// Whether the file's text between blocks `a` and `b` has a note's
    /// definition that's written there, as it was or afresh.
    fn defined_between(&self, a: ObjectId, b: ObjectId) -> bool {
        let (Some(x), Some(y)) = (self.file.sources.get(&a), self.file.sources.get(&b)) else {
            return false;
        };
        let between = x.lines.end..y.lines.start;
        notes_in(&self.notes, &between)
            .iter()
            .any(|(lines, note, what)| {
                lines.end <= y.lines.start
                    && what.as_ref().is_none_or(|w| !w.is_empty())
                    && !self.emitted.contains(note)
            })
    }

    /// The separator before `id`, which is to be written as the file had
    /// it with `whole`: what the file had there, if it had it there, or a
    /// blank line where blocks need one.
    fn separate(&mut self, id: ObjectId, whole: bool) {
        let top = self.open.last().expect("open");
        let src = self.file.sources.get(&id);
        let Some((prev, prev_whole)) = top.prev else {
            // The first in its container.
            if top.frame == Frame::Root {
                let start = self.file.front.as_ref().map_or(0, |f| f.end);
                match src {
                    Some(src) if top.original && src.prev.is_none() && !src.lines.is_empty() => {
                        let gap = self.spliced(start..src.lines.start, &[]);
                        self.out.push_str(&gap);
                    }
                    _ if self.file.front.is_some() => self.fresh(""),
                    _ => {}
                }
            }
            return;
        };
        if let (Some(src), Some(had)) = (src, self.file.sources.get(&prev))
            && top.original
            && src.prev == Some(prev)
            && src.parent == top.id
            && !had.lines.is_empty()
            && had.lines.end <= src.lines.start
        {
            let range = had.lines.end..src.lines.start;
            if self.text()[range.clone()].contains(['\n', '\r']) || (prev_whole && whole) {
                let gap = self.spliced(range, &[]);
                self.out.push_str(&gap);
                return;
            }
        }
        match top.frame {
            Frame::List if !top.loose => {}
            Frame::Item => {
                // In a tight list, a list right under its item's text.
                let list = &self.open[self.open.len() - 2];
                let interrupts = match self.document.block(id) {
                    Some(b) if b.kind == Kind::List => {
                        !matches!(b.props.get(keys::START), Some(Value::Int(n)) if *n != 1)
                    }
                    _ => false,
                };
                let after_text = self
                    .document
                    .paragraph(prev)
                    .is_some_and(|p| text_kind(p, self.sheet).is_empty());
                if list.loose || !interrupts || !after_text {
                    self.fresh("");
                }
            }
            _ => self.fresh(""),
        }
    }

    /// Whether the file's text in `range` is blank, as `str::trim` has
    /// it, but for the notes' definitions in it, and with `quoted`, the
    /// marks of the quotes it's in.
    fn blank_but_notes(&self, range: Range<usize>, quoted: bool) -> bool {
        let text = self.text();
        let blank = |s: &str| {
            s.trim_matches(|c: char| c.is_whitespace() || (quoted && c == '>'))
                .is_empty()
        };
        let mut at = range.start;
        for (lines, _, _) in notes_in(&self.notes, &range) {
            if lines.start < at || lines.end > range.end {
                continue;
            }
            if !blank(&text[at..lines.start]) {
                return false;
            }
            at = lines.end;
        }
        blank(&text[at..range.end])
    }

    /// The marker the next item of list `list` has: its bullet, or its
    /// number and delimiter.
    fn marker_text(&self, list: &Open) -> String {
        if list.ordered {
            format!("{}{}", list.number, list.marker)
        } else {
            list.marker.to_string()
        }
    }

    /// Ends the innermost container.
    fn close(&mut self) -> Result<(), Unheld> {
        let open = self.open.last().expect("open");
        match open.frame {
            Frame::Root => {
                // What the file had after its last block, if that's last:
                // the last it had lines for, past a paragraph the reader
                // made to end a story of rules, which is written as
                // nothing.
                let base = &self.file.baseline;
                let had_last = base.children(base.root()).iter().rev().find(|c| {
                    self.file
                        .sources
                        .get(c)
                        .is_some_and(|s| !s.lines.is_empty())
                });
                if let Some((last, _)) = open.prev
                    && let Some(src) = self.file.sources.get(&last)
                    && open.original
                    && !src.lines.is_empty()
                    && had_last == Some(&last)
                {
                    // Blank, but for notes' definitions, as files keep
                    // them at their ends.
                    let range = src.lines.end..self.file.text.len();
                    if self.blank_but_notes(range.clone(), false) {
                        let tail = self.spliced(range, &[]);
                        self.out.push_str(&tail);
                    }
                } else if open.prev.is_none() && self.unchanged(open.id) {
                    // A file of blank lines, as it was.
                    let start = self.file.front.as_ref().map_or(0, |f| f.end);
                    let range = start..self.file.text.len();
                    if self.blank_but_notes(range.clone(), false) {
                        let rest = self.spliced(range, &[]);
                        self.out.push_str(&rest);
                    }
                }
            }
            Frame::Item | Frame::Quote | Frame::Note if open.pending => {
                // Nothing in it: its marker alone.
                self.fresh("");
            }
            Frame::Item | Frame::Quote if open.original => {
                // A note's definition after its last block, as a quote
                // may end with: what the file had there, as it's written.
                let sources = &self.file.sources;
                if let (Some((last, _)), Some(container)) = (open.prev, sources.get(&open.id))
                    && let Some(had) = sources.get(&last).filter(|s| s.parent == open.id)
                    && !had.lines.is_empty()
                    && had.lines.end < container.lines.end
                {
                    let range = had.lines.end..container.lines.end;
                    let noted = self
                        .notes
                        .iter()
                        .any(|(l, _, _)| l.start >= range.start && l.end <= range.end);
                    if noted && self.blank_but_notes(range.clone(), true) {
                        let tail = self.spliced(range, &[]);
                        self.out.push_str(&tail);
                    }
                }
            }
            _ => {}
        }
        let closed = self.open.pop().expect("open");
        if let Some(parent) = self.open.last_mut() {
            match closed.frame {
                Frame::List => parent.after_list = Some(closed.marker),
                Frame::Item => parent.number += 1,
                _ => {}
            }
        }
        Ok(())
    }

    fn open_list(&mut self, id: ObjectId, after_list: Option<char>) -> Result<(), Unheld> {
        let b = self.document.block(id).expect("a list");
        if b.props.contains_key(keys::LIST) {
            return Err(Unheld {
                block: id,
                what: What::ListDefinition,
            });
        }
        check_props(id, &b.props, &[keys::ORDERED, keys::START])?;
        let ordered = matches!(b.props.get(keys::ORDERED), Some(Value::Bool(true)));
        let start = match b.props.get(keys::START) {
            Some(Value::Int(n)) if ordered => (*n).clamp(0, 999_999_999),
            _ => 1,
        };
        let habits = self.habits().clone();
        let parent = self.open.last().expect("open");
        let src = self.file.sources.get(&id).filter(|s| s.parent == parent.id);
        let had = src.and_then(|s| match s.syntax {
            Syntax::List {
                marker,
                loose,
                counting,
            } => Some((marker, loose, counting)),
            _ => None,
        });
        let (mut marker, loose, counting) = had.unwrap_or((
            if ordered {
                habits.delimiter
            } else {
                habits.bullet
            },
            false,
            habits.counting,
        ));
        if ordered != matches!(marker, '.' | ')') {
            marker = if ordered {
                habits.delimiter
            } else {
                habits.bullet
            };
        }
        if after_list == Some(marker) {
            marker = match marker {
                '-' => '*',
                '*' => '+',
                '+' => '-',
                '.' => ')',
                _ => '.',
            };
        }
        // Lists begun on one line, with three of one bullet and nothing
        // after them, would read as a thematic break: one that's changed
        // takes `+`, which never makes one, after two of its own.
        if !ordered && marker != '+' && !self.unchanged(id) {
            let line: String = self
                .open
                .iter()
                .map(|o| if o.pending { &o.first } else { &o.rest }.as_str())
                .collect();
            if line.matches(marker).count() >= 2 {
                marker = '+';
            }
        }
        let parent = self.open.last().expect("open");
        let original = parent.original && had.is_some_and(|h| h.0 == marker);
        let children = b.children.clone();
        let mut open = Open::new(id, Frame::List, children, original);
        open.marker = marker;
        open.ordered = ordered;
        open.number = start;
        open.counting = counting;
        open.loose = loose;
        self.open.push(open);
        Ok(())
    }

    fn open_item(&mut self, id: ObjectId) -> Result<(), Unheld> {
        let document = self.document;
        let b = document.block(id).expect("an item");
        check_props(id, &b.props, &[keys::TASK])?;
        let task = match b.props.get(keys::TASK) {
            Some(Value::Bool(done)) => Some(*done),
            _ => None,
        };
        // A task's box goes before text; before another block, alone on
        // its line, as `- [ ]` with a list under it reads, but not where
        // the block starts on the box's line in the file.
        let mut box_alone = false;
        if task.is_some() {
            let first = b.children.iter().find(|&&c| match document.object(c) {
                Some(Object::Paragraph(p)) => !vanishes(p, self.sheet),
                _ => true,
            });
            if let Some(&first) = first
                && !document
                    .paragraph(first)
                    .is_some_and(|p| text_kind(p, self.sheet).is_empty())
            {
                let on_its_line = self
                    .file
                    .sources
                    .get(&first)
                    .is_some_and(|s| s.first_of.contains(&id));
                if on_its_line {
                    return Err(Unheld {
                        block: id,
                        what: What::TaskStart,
                    });
                }
                box_alone = true;
            }
        }
        let list = self.open.last().expect("its list");
        let marker = self.marker_text(list);
        let src = self.file.sources.get(&id).filter(|s| s.parent == list.id);
        let text = self.text();
        let (indent, spaces, splices, original) = match src.map(|s| &s.syntax) {
            Some(Syntax::Item {
                marker: had,
                indent: Some(indent),
                spaces,
                task: had_task,
            }) if list.original && text[had.clone()].len() == marker.len() => {
                let mut splices = Vec::new();
                if text[had.clone()] != marker {
                    splices.push((had.clone(), marker.clone()));
                }
                let content = had.end + spaces;
                let line = without_ending(text, line_end(text, had.end));
                match (had_task, task) {
                    (Some(range), Some(done)) => {
                        let was = text[range.clone()].eq_ignore_ascii_case("[x]");
                        if was != done {
                            splices.push((range.clone(), box_of(done).to_string()));
                        }
                    }
                    (None, Some(done)) if content <= line => {
                        splices.push((content..content, format!("{} ", box_of(done))));
                    }
                    (Some(range), None) => {
                        let end = text[range.end..line]
                            .chars()
                            .take_while(|&c| c == ' ')
                            .count()
                            + range.end;
                        splices.push((range.start..end, String::new()));
                    }
                    _ => {}
                }
                (*indent, *spaces, splices, true)
            }
            _ => (0, 1, Vec::new(), false),
        };
        let mut first = format!("{}{marker}{}", " ".repeat(indent), " ".repeat(spaces));
        if let Some(done) = task {
            first.push_str(box_of(done));
            first.push(' ');
        }
        let rest = " ".repeat(indent + marker.len() + spaces);
        let children = b.children.clone();
        let mut open = Open::new(id, Frame::Item, children, original);
        open.first = first;
        open.rest = rest;
        open.splices = splices;
        self.open.push(open);
        if box_alone {
            self.fresh("");
        }
        Ok(())
    }

    fn open_quote(&mut self, id: ObjectId) -> Result<(), Unheld> {
        let b = self.document.block(id).expect("a quote");
        check_props(id, &b.props, &[])?;
        let parent = self.open.last().expect("open");
        let src = self.file.sources.get(&id).filter(|s| s.parent == parent.id);
        let had = match src.map(|s| &s.syntax) {
            Some(Syntax::Quote(prefix)) => prefix.clone(),
            _ => None,
        };
        let original = parent.original && had.is_some();
        let prefix = had.unwrap_or_else(|| "> ".to_string());
        let children = b.children.clone();
        let mut open = Open::new(id, Frame::Quote, children, original);
        open.first = prefix.clone();
        open.rest = prefix;
        self.open.push(open);
        Ok(())
    }

    /// Rule `id`, a thematic break written afresh: `---`, after the blank
    /// line every block written afresh has before it, so it's never read
    /// as a heading's underline; or, on the first line of a list item
    /// whose marker or another's on that line is a `-`, of a character
    /// none of them is, as the line would otherwise be a thematic break
    /// itself, not an item holding one.
    fn rule(&mut self, id: ObjectId) -> Result<(), Unheld> {
        let b = self.document.block(id).expect("a rule");
        check_props(id, &b.props, &[])?;
        let markers: String = self
            .open
            .iter()
            .filter(|o| o.pending && o.frame == Frame::Item)
            .map(|o| o.first.as_str())
            .collect();
        let c = ['-', '*', '_']
            .into_iter()
            .find(|c| !markers.contains(*c))
            .unwrap_or('_');
        self.fresh(&c.to_string().repeat(3));
        Ok(())
    }

    // ---- paragraphs

    /// Whether `id`'s lines may be the file's: the rest of them, and its
    /// first.
    fn may_be_whole(&self, id: ObjectId) -> (bool, bool) {
        let Some(src) = self.file.sources.get(&id) else {
            return (false, false);
        };
        let rest = self.in_place(src);
        (rest && self.pending_items() == src.first_of, rest)
    }

    /// Whether a block read as `src` is where the file had it, so its
    /// lines can be the file's: in the container it was in, written as it
    /// was, and not after a list written afresh where it starts indented,
    /// which might make it the list's.
    fn in_place(&self, src: &Source) -> bool {
        let Some(top) = self.open.last() else {
            return false;
        };
        let after_fresh_list = matches!(top.prev, Some((prev, false))
            if self.document.block(prev).is_some_and(|b| b.kind == Kind::List));
        !src.lines.is_empty()
            && top.original
            && src.parent == top.id
            && !(after_fresh_list && self.text()[src.lines.start..].starts_with([' ', '\t']))
    }

    /// Paragraph `id`'s lines.
    fn paragraph(
        &mut self,
        id: ObjectId,
        p: &Paragraph,
        (first, rest): (bool, bool),
    ) -> Result<Vec<Line>, Unheld> {
        self.check_paragraph(id, p, false, false)?;
        if let Some(last) = self.last
            && let (Some(a), Some(b)) = (last.document.object(id), self.document.object(id))
            && std::ptr::eq(a, b)
            && let Some(made) = last.made.get(&id)
            && made.first == first
            && made.rest == rest
        {
            let lines = made.lines.clone();
            self.made.insert(id, made.clone());
            return Ok(lines);
        }
        let kind = text_kind(p, self.sheet);
        let lines = match kind.as_str() {
            "code" => code_lines(self.file, id, p),
            "source" => p
                .text
                .split('\u{2028}')
                .map(|l| Line::Fresh(l.to_string()))
                .collect(),
            "" => self.text_lines(id, p, first, rest)?,
            heading => {
                let level = heading[1..].parse().unwrap_or(1);
                self.heading_lines(id, p, level)?
            }
        };
        self.made.insert(
            id,
            Made {
                first,
                rest,
                lines: lines.clone(),
            },
        );
        Ok(lines)
    }

    /// What Markdown can't hold of paragraph `id`, if anything, `cell` if
    /// it's a table's, and `header` if it's in the table's header row.
    fn check_paragraph(
        &self,
        id: ObjectId,
        p: &Paragraph,
        cell: bool,
        header: bool,
    ) -> Result<(), Unheld> {
        let unheld = |what| Err(Unheld { block: id, what });
        let style = self.sheet.style_of(p);
        // Markdown holds the program's sheet's styles that it has: body
        // text, headings and code; and in a table, Table Header in the
        // header row, as reading gives it, and body text in the others.
        // It writes the first row as the header by its place, never the
        // style.
        let table_header = self.sheet.table_header().is_some();
        // In a note, its text's Note Text, as reading gives it.
        let in_note = self.document.note_of(id).is_some();
        let markdown = |role: &str| match (cell, header) {
            (true, true) if table_header => role == story::TABLE_HEADER,
            (true, _) => role == "body",
            (false, _) => {
                role == "body"
                    || role == "code"
                    || role.strip_prefix("heading-").is_some()
                    || (in_note && role == "note-text")
            }
        };
        if style.id.is_some() && !style.role.as_deref().is_some_and(markdown) {
            return unheld(What::Style(style.name.clone()));
        }
        if cell && (style.code || style.heading.is_some()) {
            return unheld(What::BlockInCell);
        }
        let language = p.props.get(keys::LANGUAGE);
        for (key, value) in &p.props {
            let what = match key.as_str() {
                keys::STYLE | keys::INFO | keys::SOURCE => continue,
                keys::LANGUAGE if self.file_language(value) => continue,
                keys::ALIGN if cell => continue,
                keys::LANGUAGE => What::Language,
                keys::ALIGN => What::Alignment,
                keys::SPACE_BEFORE | keys::SPACE_AFTER => What::Spacing,
                keys::LINE_HEIGHT => What::LineHeight,
                keys::INDENT_START | keys::INDENT_END | keys::INDENT_FIRST => What::Indents,
                keys::TABS => What::Tabs,
                keys::PAGE_BREAK | keys::PAGE_BREAK_STYLE | keys::PAGE_BREAK_NUMBER => {
                    What::PageBreak
                }
                _ => What::Property(key.clone()),
            };
            return unheld(what);
        }
        let plain = style.code;
        for run in &p.runs {
            for (key, value) in run.props.iter() {
                if matches!(value, Value::Bool(false)) {
                    continue;
                }
                let what = match key.as_str() {
                    keys::LANGUAGE if Some(value) == language || self.file_language(value) => {
                        continue;
                    }
                    keys::LANGUAGE => What::Language,
                    keys::FONT => What::Font,
                    keys::SIZE => What::Size,
                    _ if plain => What::Property(key.clone()),
                    keys::NOTE
                    | keys::BOLD
                    | keys::ITALIC
                    | keys::STRIKETHROUGH
                    | keys::CODE
                    | keys::LINK
                    | keys::LINK_TITLE
                    | keys::SOURCE
                    | keys::PICTURE_ALT
                    | keys::PICTURE_WIDTH
                    | keys::PICTURE_HEIGHT
                    | keys::PICTURE_SRC
                    | keys::PICTURE_TITLE => continue,
                    keys::PICTURE if run.props.contains_key(keys::PICTURE_SRC) => continue,
                    keys::PICTURE => What::KeptPicture,
                    _ => What::Property(key.clone()),
                };
                return unheld(what);
            }
        }
        Ok(())
    }

    /// Whether `value` is the story's language, which its front matter
    /// says.
    fn file_language(&self, value: &Value) -> bool {
        match (value, &self.language) {
            (Value::Text(tag), Some(language)) => tag.eq_ignore_ascii_case(language),
            _ => false,
        }
    }

    /// The inline style the file writes paragraph `id` with.
    fn style(&self, id: ObjectId, careful: bool, cell: bool) -> Style<'_> {
        let own = self.file.inline.get(&id);
        Style {
            emphasis: own
                .and_then(|o| o.emphasis)
                .unwrap_or(self.habits().emphasis),
            strong: own.and_then(|o| o.strong).unwrap_or(self.habits().strong),
            careful,
            cell,
            literal_breaks: cell,
            spaced_breaks: own.is_some_and(|o| o.spaced_breaks) && !careful,
            references: own.map_or(&[], |o| o.references.as_slice()),
            angled: own.map_or(&[], |o| o.angled.as_slice()),
            notes: &self.labels.of,
        }
    }

    /// How wide a paragraph's lines may be, after its containers' marks.
    fn width(&self) -> Option<usize> {
        let prefix: usize = self.open.iter().map(|o| o.rest.chars().count()).sum();
        self.habits()
            .width
            .map(|w| w.saturating_sub(prefix).max(20))
    }

    /// A body paragraph's lines: those it had that its edit left as they
    /// were, if it was read and they may be the file's, and the rest
    /// afresh; or all afresh, broken where it was and at the file's width.
    fn text_lines(
        &mut self,
        id: ObjectId,
        p: &Paragraph,
        first: bool,
        rest: bool,
    ) -> Result<Vec<Line>, Unheld> {
        let (text, props) = canonical(p);
        let chars: Vec<(char, Props)> = text.chars().zip(props).collect();
        let expected = shape_of(self.document, self.sheet, id);
        // A quote's first paragraph that starts with a GitHub alert's
        // `[!NOTE]` reads back as one only in its quote.
        let alert = self.alert_len(id, &chars);
        let within = if alert.is_some() {
            Within::Quote
        } else {
            Within::Story
        };
        let had = match self.file.sources.get(&id).map(|s| &s.syntax) {
            Some(Syntax::Paragraph(lines)) if !lines.is_empty() => Some(lines.clone()),
            _ => None,
        };
        let base = self.file.baseline.paragraph(id).map(|b| {
            let (text, props) = canonical(b);
            (b.text == text, text.chars().zip(props).collect::<Vec<_>>())
        });
        if rest
            && let (Some(lines), Some((true, base))) = (&had, &base)
            && let Some(out) = self.reuse(id, &chars, base, lines, first)
            && self.reads_back(id, &self.content(&out), &expected, within)
        {
            return Ok(out);
        }
        // Afresh: broken where the file broke it, as far as the edit left
        // those places, and where it's too wide.
        let mut kept = BTreeSet::new();
        if let (Some(lines), Some((_, base))) = (&had, &base) {
            let (n0, n1) = (base.len(), chars.len());
            let p = common_prefix(base, &chars);
            let s = common_suffix(base, &chars, p);
            for line in lines.iter().filter(|l| l.soft) {
                let b = line.chars.end as usize;
                let at = if b < p {
                    Some(b)
                } else if b >= n0 - s {
                    Some(b + n1 - n0)
                } else {
                    None
                };
                if let Some(at) = at.filter(|&at| breakable(&chars, at)) {
                    kept.insert(at);
                }
            }
        }
        // An alert's `[!NOTE]` stays alone on its line, as GitHub reads it.
        let alert = alert.filter(|&n| chars.get(n).is_some_and(|(c, p)| *c == ' ' && p.is_empty()));
        kept.extend(alert);
        let width = self.width();
        for (careful, breaks, width) in [
            (false, kept.clone(), width),
            (true, kept, width),
            (true, alert.into_iter().collect(), None),
        ] {
            let written = wrap(
                &chars,
                0,
                chars.len(),
                breaks,
                self.style(id, careful, false),
                width,
            );
            let out: Vec<Line> = written
                .iter()
                .map(|w| Line::Fresh(inline::guard_start(w)))
                .collect();
            if self.reads_back(id, &self.content(&out), &expected, within) {
                return Ok(out);
            }
        }
        Err(Unheld {
            block: id,
            what: What::Marks,
        })
    }

    /// How many of the characters `chars` of paragraph `id` starts with
    /// are a GitHub alert's `[!NOTE]` kept as written, if it starts with
    /// one as its quote's first block.
    fn alert_len(&self, id: ObjectId, chars: &[(char, Props)]) -> Option<usize> {
        let quote = self.document.parent(id)?;
        if self.document.block(quote)?.kind != Kind::Quote
            || self.document.children(quote).first() != Some(&id)
        {
            return None;
        }
        let is_alert =
            |p: &Props| matches!(p.get(keys::SOURCE), Some(Value::Text(k)) if k == "alert");
        let n = chars.iter().take_while(|(_, p)| is_alert(p)).count();
        (n > 0).then_some(n)
    }

    /// A paragraph's lines, of the file's `lines` it had, as `base`, those
    /// before and after what's changed in it as they were, and those
    /// between afresh: if its marks don't reach across from what's changed
    /// into what isn't.
    fn reuse(
        &self,
        id: ObjectId,
        chars: &[(char, Props)],
        base: &[(char, Props)],
        lines: &[TextLine],
        first: bool,
    ) -> Option<Vec<Line>> {
        let (n0, n1) = (base.len(), chars.len());
        let k = lines.len();
        let p = common_prefix(base, chars);
        let s = common_suffix(base, chars, p);
        let sep = |i: usize| usize::from(lines[i].soft);
        let mut i0 = 0;
        while i0 < k
            && (i0 > 0 || first)
            && lines[i0].chars.end as usize + sep(i0) <= p
            && (i0 + 1 < k || n0 == n1 && p == n0)
        {
            i0 += 1;
        }
        if i0 == k {
            return Some(lines.iter().map(whole_line).collect());
        }
        let mut j0 = k;
        while j0 > i0.max(1) {
            let j = j0 - 1;
            let start = lines[j].chars.start as usize;
            if start - sep(j - 1) >= n0 - s {
                j0 = j;
            } else {
                break;
            }
        }
        let m0 = if i0 == 0 {
            0
        } else {
            lines[i0 - 1].chars.end as usize + sep(i0 - 1)
        };
        let m1 = if j0 == k {
            n1
        } else {
            (lines[j0].chars.start as usize - sep(j0 - 1) + n1).checked_sub(n0)?
        };
        if m0 >= m1 || m1 > n1 {
            return None;
        }
        let crosses = |at: usize| at > 0 && at < n1 && shares_marks(&chars[at - 1].1, &chars[at].1);
        if crosses(m0) || crosses(m1) {
            return None;
        }
        let mut written = wrap(
            chars,
            m0,
            m1,
            BTreeSet::new(),
            self.style(id, false, false),
            self.width(),
        );
        if written.len() > 1 && written.last().is_some_and(|w| w.text.is_empty()) {
            written.pop();
        }
        let mut out: Vec<Line> = lines[..i0].iter().map(whole_line).collect();
        out.extend(written.iter().map(|w| Line::Fresh(inline::guard_start(w))));
        out.extend(lines[j0..].iter().map(whole_line));
        Some(out)
    }

    /// `lines` as one block's Markdown, without what its containers put
    /// before them, to read back.
    fn content(&self, lines: &[Line]) -> String {
        let text = self.text();
        let mut out = String::new();
        for (i, line) in lines.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            match line {
                Line::Whole(range, content) => {
                    // The text after its containers' marks.
                    out.push_str(&text[(*content).min(range.end)..range.end]);
                }
                Line::Fresh(s) => out.push_str(s),
            }
        }
        out
    }

    /// Whether `markdown`, block `id` written, read back as the file
    /// would read it, is one block of `expected`'s shape: on its own, as a
    /// table of one column whose header cell it is, or as a quote's first
    /// block.
    fn reads_back(&self, id: ObjectId, markdown: &str, expected: &[Node], within: Within) -> bool {
        let cell = within == Within::Cell;
        let mut text = match within {
            Within::Story => markdown.to_string(),
            Within::Cell => format!("| {markdown} |\n| --- |\n"),
            Within::Quote => markdown.split('\n').map(|l| format!("> {l}\n")).collect(),
        };
        // The definitions it might name: all of them, or of many, those
        // whose labels it has, case folded.
        let definitions = self.definitions();
        let folded = fold(&text);
        let named: Vec<&str> = definitions
            .iter()
            .filter(|(label, _)| {
                definitions.len() <= MANY_DEFINITIONS
                    || label
                        .as_ref()
                        .is_none_or(|l| folded.contains(&format!("[{l}")))
            })
            .map(|(_, d)| d.as_str())
            .collect();
        if !named.is_empty() {
            text.push_str("\n\n");
            text.push_str(&named.join("\n"));
        }
        // Notes' marks read back as marks, with a definition each; the
        // labels of notes whose marks it doesn't have, repeated as written,
        // as such: found from its references, as a keystroke's text is
        // looked through, not every note's label looked for.
        let mut marked: HashSet<String> = HashSet::new();
        for node in expected {
            if let Form::Text { runs, .. } = &node.form {
                for (_, props) in runs {
                    for (k, v) in props {
                        if let (true, Value::Ref(note)) = (k == keys::NOTE, v)
                            && let Some(label) = self.labels.get(note)
                        {
                            marked.insert(fold(label));
                        }
                    }
                }
            }
        }
        let mut taken: HashSet<String> = HashSet::new();
        let mut notes = String::new();
        let folded_all = if self.labels.folded.is_empty() && self.kept_notes.is_empty() {
            String::new()
        } else {
            fold(&text)
        };
        let (referenced, looked_up) = self.labels.referenced(&folded_all);
        for (note, folded) in referenced {
            if !marked.contains(folded) {
                taken.insert(folded.to_string());
            }
            notes.push_str(&format!("\n\n[^{}]: x", self.labels.of[&note]));
        }
        // The labels of notes gone whose definitions are kept, as their
        // repeats name them.
        for (folded, label) in self.kept_notes.values() {
            if folded_all.contains(&format!("[^{folded}]")) {
                taken.insert(folded.clone());
                notes.push_str(&format!("\n\n[^{label}]: x"));
            }
        }
        let mut work = self.work.get();
        work.read_back += 1;
        work.looked_up += looked_up;
        self.work.set(work);
        text.push_str(&notes);
        // In a note, a reference is never a mark, as it's read in a
        // definition: every label it has is taken.
        if self.document.note_of(id).is_some() {
            taken.extend(read::footnote_labels(&text));
        }
        let sheet = story::sheet_objects(self.document);
        let Ok(read) = read::read_taken(text.as_bytes(), &sheet, None, 1, &taken)
            .and_then(|read| read.finish(&|_| None))
        else {
            return false;
        };
        let document = &read.document;
        let Some(&first) = document.children(document.root()).first() else {
            return false;
        };
        let first = match within {
            Within::Story => first,
            Within::Cell => {
                let Some(&cell) = document
                    .children(first)
                    .first()
                    .and_then(|&row| document.children(row).first())
                else {
                    return false;
                };
                cell
            }
            Within::Quote => {
                let Some(&inner) = document.children(first).first() else {
                    return false;
                };
                inner
            }
        };
        let mut got: Vec<Node> = shape_of(document, self.sheet, first)
            .into_iter()
            .map(anonymous)
            .collect();
        let mut expected: Vec<Node> = expected.iter().cloned().map(anonymous).collect();
        if cell {
            // A cell's alignment is its column's, which the row says.
            for node in got.iter_mut().chain(expected.iter_mut()) {
                if let Form::Text { kind, detail, .. } = &mut node.form {
                    kind.clear();
                    detail.clear();
                }
            }
        }
        got == expected
    }

    /// The story's link reference definitions and footnotes, as kept,
    /// each with its label, folded, where that can be told.
    fn definitions(&self) -> &[(Option<String>, String)] {
        self.definitions.get_or_init(|| {
            // Those the file had and still has as it had them, and those
            // edited since; found in what's changed, not in the whole
            // story.
            let mut texts: Vec<&str> = self
                .file
                .definitions
                .iter()
                .filter(|id| !self.changed.contains(id))
                .filter_map(|&id| self.document.paragraph(id).map(|p| p.text.as_str()))
                .collect();
            let mut edited: Vec<ObjectId> = self.changed.iter().copied().collect();
            edited.sort_unstable();
            for id in edited {
                if let Some(p) = self.document.paragraph(id)
                    && is_definition(p)
                {
                    texts.push(&p.text);
                }
            }
            let mut out = Vec::new();
            for text in texts {
                for definition in text.split('\u{2028}') {
                    let label = definition
                        .trim_start()
                        .strip_prefix('[')
                        .and_then(|rest| rest.split_once("]:"))
                        .map(|(label, _)| fold(label));
                    out.push((label, definition.to_string()));
                }
            }
            out
        })
    }

    /// A heading's lines: `#`s and its text, or its text underlined where
    /// it was, or where it has line breaks and is of the first two levels.
    fn heading_lines(
        &mut self,
        id: ObjectId,
        p: &Paragraph,
        level: usize,
    ) -> Result<Vec<Line>, Unheld> {
        let (text, props) = canonical(p);
        let chars: Vec<(char, Props)> = text.chars().zip(props).collect();
        let had = match self.file.sources.get(&id).map(|s| &s.syntax) {
            Some(Syntax::Heading(Some(c))) => Some(*c),
            _ => None,
        };
        let underline = if level == 1 { '=' } else { '-' };
        // Underlined as it was; its line breaks the characters they are.
        let setext = level <= 2 && !chars.is_empty() && had == Some(underline);
        let expected = shape_of(self.document, self.sheet, id);
        for careful in [false, true] {
            let style = Style {
                literal_breaks: true,
                ..self.style(id, careful, false)
            };
            let written = inline::write(&chars, 0, chars.len(), &BTreeSet::new(), style);
            let lines: Vec<Line> = if setext {
                let mut lines: Vec<Line> = written
                    .iter()
                    .map(|w| Line::Fresh(inline::guard_start(w)))
                    .collect();
                let width = written.last().map_or(3, |w| w.text.chars().count()).max(3);
                lines.push(Line::Fresh(underline.to_string().repeat(width)));
                lines
            } else {
                let hashes = "#".repeat(level);
                match written.first().map(|w| w.text.as_str()) {
                    None | Some("") => vec![Line::Fresh(hashes)],
                    Some(content) => {
                        vec![Line::Fresh(format!("{hashes} {}", guard_closing(content)))]
                    }
                }
            };
            if self.reads_back(id, &self.content(&lines), &expected, Within::Story) {
                return Ok(lines);
            }
        }
        Err(Unheld {
            block: id,
            what: What::Marks,
        })
    }

    // ---- tables

    /// Table `id`: its header, delimiter row and rows, each row as the file
    /// had it if it's unchanged and the table's columns are as they were.
    fn table(&mut self, id: ObjectId) -> Result<(), Unheld> {
        let document = self.document;
        let b = document.block(id).expect("a table");
        check_props(id, &b.props, &[])?;
        let rows = b.children.clone();
        let columns = document.children(rows[0]).len();
        if columns == 0 {
            return Err(Unheld {
                block: id,
                what: What::Columns,
            });
        }
        let align_of = |cell: ObjectId| match document
            .paragraph(cell)
            .and_then(|p| p.props.get(keys::ALIGN))
        {
            Some(Value::Text(a)) => a.trim().to_string(),
            _ => String::new(),
        };
        let aligns: Vec<String> = document
            .children(rows[0])
            .iter()
            .map(|&c| align_of(c))
            .collect();
        for (i, &row) in rows.iter().enumerate() {
            let r = document.block(row).expect("a row");
            check_props(row, &r.props, &[])?;
            if r.children.len() > columns {
                return Err(Unheld {
                    block: row,
                    what: What::Columns,
                });
            }
            for (column, &cell) in r.children.iter().enumerate() {
                let p = document.paragraph(cell).expect("a cell");
                self.check_paragraph(cell, p, true, i == 0)?;
                let align = align_of(cell);
                if align != aligns[column]
                    || !["", "start", "center", "end"].contains(&align.as_str())
                {
                    return Err(Unheld {
                        block: cell,
                        what: What::Alignment,
                    });
                }
            }
        }
        let top = self.open.last().expect("open");
        let src = self.file.sources.get(&id).filter(|s| s.parent == top.id);
        let original = top.original && src.is_some();
        let base = &self.file.baseline;
        let same_columns = original
            && base.block(id).is_some_and(|t| {
                t.children.first().is_some_and(|&h| {
                    let had: Vec<String> = base
                        .children(h)
                        .iter()
                        .map(
                            |&c| match base.paragraph(c).and_then(|p| p.props.get(keys::ALIGN)) {
                                Some(Value::Text(a)) => a.trim().to_string(),
                                _ => String::new(),
                            },
                        )
                        .collect();
                    had == aligns
                })
            });
        let (delimiter, had_widths) = match src.map(|s| &s.syntax) {
            Some(Syntax::Table { delimiter, widths }) => (Some(delimiter.clone()), widths.clone()),
            _ => (None, None),
        };
        // Each row's cells, written, where it isn't as the file had it.
        let mut written: Vec<Option<Vec<String>>> = Vec::new();
        for (i, &row) in rows.iter().enumerate() {
            let whole = same_columns && self.row_whole(row, i == 0);
            if whole {
                written.push(None);
                continue;
            }
            let mut cells = Vec::new();
            for &cell in document.children(row) {
                cells.push(self.cell(cell)?);
            }
            while cells.len() < columns {
                cells.push(String::new());
            }
            written.push(Some(cells));
        }
        let padded = if original {
            had_widths.is_some()
        } else {
            self.habits().padded
        };
        let widths: Vec<usize> = match (&had_widths, same_columns) {
            (Some(w), true) if w.len() == columns => w.clone(),
            _ if padded => (0..columns)
                .map(|c| {
                    written
                        .iter()
                        .flatten()
                        .map(|cells| cells[c].chars().count())
                        .max()
                        .unwrap_or(0)
                        .max(3)
                })
                .collect(),
            _ => vec![0; columns],
        };
        // Each cell padded to its column's width on the side away from its
        // alignment.
        let row_line = |cells: &[String]| {
            let parts: Vec<String> = cells
                .iter()
                .zip(widths.iter().zip(&aligns))
                .map(|(c, (&w, align))| {
                    let pad = w.saturating_sub(c.chars().count());
                    match align.as_str() {
                        "end" => format!("{}{c}", " ".repeat(pad)),
                        "center" => {
                            format!("{}{c}{}", " ".repeat(pad / 2), " ".repeat(pad - pad / 2))
                        }
                        _ => format!("{c}{}", " ".repeat(pad)),
                    }
                })
                .collect();
            format!("| {} |", parts.join(" | "))
        };
        for (i, &row) in rows.iter().enumerate() {
            match &written[i] {
                None => {
                    let src = &self.file.sources[&row];
                    let splices = self.pending_splices();
                    self.whole(src.lines.clone(), &splices);
                }
                Some(cells) => {
                    let line = row_line(cells);
                    self.fresh(&line);
                }
            }
            if i == 0 {
                match &delimiter {
                    Some(range) if same_columns => self.whole(range.clone(), &[]),
                    _ => {
                        let cells: Vec<String> = aligns
                            .iter()
                            .zip(&widths)
                            .map(|(a, &w)| {
                                let w = w.max(3);
                                match a.as_str() {
                                    "start" => format!(":{}", "-".repeat(w - 1)),
                                    "center" => format!(":{}:", "-".repeat(w - 2)),
                                    "end" => format!("{}:", "-".repeat(w - 1)),
                                    _ => "-".repeat(w),
                                }
                            })
                            .collect();
                        let line = format!("| {} |", cells.join(" | "));
                        self.fresh(&line);
                    }
                }
            }
        }
        Ok(())
    }

    /// Whether table row `row` can be written as the file had it.
    fn row_whole(&self, row: ObjectId, header: bool) -> bool {
        let Some(src) = self.file.sources.get(&row) else {
            return false;
        };
        let table = self.document.parent(row);
        !src.lines.is_empty()
            && self.unchanged(row)
            && Some(src.parent) == table
            && (!header || self.pending_items() == src.first_of)
            && (header || self.file.baseline.children(src.parent).first() != Some(&row))
    }

    /// A table's cell's text, written, read back to check.
    fn cell(&mut self, id: ObjectId) -> Result<String, Unheld> {
        let p = self.document.paragraph(id).expect("a cell");
        let (text, props) = canonical(p);
        let chars: Vec<(char, Props)> = text.chars().zip(props).collect();
        let expected = vec![Node {
            depth: 0,
            form: match crate::shape::shape_of(self.document, self.sheet, id).pop() {
                Some(node) => node.form,
                None => return Ok(String::new()),
            },
        }];
        for careful in [false, true] {
            let written = inline::write(
                &chars,
                0,
                chars.len(),
                &BTreeSet::new(),
                self.style(id, careful, true),
            );
            let line = written.first().map(|w| w.text.clone()).unwrap_or_default();
            if self.reads_back(id, &line, &expected, Within::Cell) {
                return Ok(line);
            }
        }
        Err(Unheld {
            block: id,
            what: What::Marks,
        })
    }
}

/// Where a block written afresh is read back, to check it: on its own, as
/// a table's cell, or as a quote's first block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Within {
    Story,
    Cell,
    Quote,
}

/// `front`, front matter, saying `lang` is `tag`: its `lang` line's value
/// replaced, quoted as it was and with any comment after it kept, at its
/// top level; or, with none, a line added before its closing fence, YAML's
/// or TOML's as the front matter is.
fn with_lang(front: &str, tag: &str) -> String {
    let lines: Vec<&str> = front.split_inclusive('\n').collect();
    let first = lines.first().copied().unwrap_or("");
    let ending = &first[first.trim_end_matches(['\n', '\r']).len()..];
    let toml = first.starts_with("+++");
    let mut out = String::with_capacity(front.len() + tag.len() + 10);
    let mut done = false;
    for (i, line) in lines.iter().enumerate() {
        let body = line.trim_end_matches(['\n', '\r']);
        if !done && i > 0 && i + 1 < lines.len() {
            let value = body
                .strip_prefix("lang")
                .map(str::trim_start)
                .and_then(|r| r.strip_prefix(':').or_else(|| r.strip_prefix('=')));
            if let Some(value) = value {
                let start = body.len() - value.len();
                let lead = value.len() - value.trim_start().len();
                let value = value.trim_start();
                let (old, comment) = value.find(" #").map_or((value, ""), |k| value.split_at(k));
                let trimmed = old.trim_end();
                let quoted = match trimmed.chars().next() {
                    Some(q @ ('"' | '\'')) => format!("{q}{tag}{q}"),
                    _ => tag.to_string(),
                };
                out.push_str(&body[..start + lead]);
                out.push_str(&quoted);
                out.push_str(&old[trimmed.len()..]);
                out.push_str(comment);
                out.push_str(&line[body.len()..]);
                done = true;
                continue;
            }
        }
        if !done && i > 0 && i + 1 == lines.len() {
            if toml {
                out.push_str(&format!("lang = \"{tag}\"{ending}"));
            } else {
                out.push_str(&format!("lang: {tag}{ending}"));
            }
            done = true;
        }
        out.push_str(line);
    }
    out
}

/// A task's box: `[x]` when it's done, `[ ]` when not.
fn box_of(done: bool) -> &'static str {
    if done { "[x]" } else { "[ ]" }
}

/// What Markdown can't hold of a container's properties: any but `held`.
fn check_props(id: ObjectId, props: &Props, held: &[&str]) -> Result<(), Unheld> {
    match props.keys().find(|k| !held.contains(&k.as_str())) {
        Some(key) => Err(Unheld {
            block: id,
            what: What::Property(key.clone()),
        }),
        None => Ok(()),
    }
}

/// A code block's lines: fenced, in the fence it had or the file's habit,
/// long enough that no line of its ends it; or indented, as it was, if it
/// still can be.
fn code_lines(file: &File, id: ObjectId, p: &Paragraph) -> Vec<Line> {
    let lines: Vec<&str> = if p.text.is_empty() {
        Vec::new()
    } else {
        p.text.split('\u{2028}').collect()
    };
    let info = match p.props.get(keys::INFO) {
        Some(Value::Text(info)) => info.trim().to_string(),
        _ => String::new(),
    };
    let had = match file.sources.get(&id).map(|s| &s.syntax) {
        Some(Syntax::Code(fence)) => Some(*fence),
        _ => None,
    };
    let blank = |l: &&str| l.trim_matches([' ', '\t']).is_empty();
    if had == Some(None)
        && info.is_empty()
        && !lines.is_empty()
        && !lines.first().is_some_and(blank)
        && !lines.last().is_some_and(blank)
    {
        return lines
            .iter()
            .map(|l| {
                if l.is_empty() {
                    Line::Fresh(String::new())
                } else {
                    Line::Fresh(format!("    {l}"))
                }
            })
            .collect();
    }
    let (mut c, mut n) = had.flatten().unwrap_or((file.habits.fence, 3));
    if c == '`' && info.contains('`') {
        c = '~';
    }
    for line in &lines {
        let rest = line.trim_start_matches(' ');
        if line.len() - rest.len() <= 3 {
            n = n.max(rest.chars().take_while(|&x| x == c).count() + 1);
        }
    }
    let fence = c.to_string().repeat(n.max(3));
    let mut out = vec![Line::Fresh(format!("{fence}{info}"))];
    out.extend(lines.iter().map(|l| Line::Fresh(l.to_string())));
    out.push(Line::Fresh(fence));
    out
}

/// A heading's text with a `#` run at its end escaped, which would be
/// taken for its closing sequence.
fn guard_closing(content: &str) -> String {
    let trimmed = content.trim_end_matches('#');
    if trimmed.len() < content.len() && (trimmed.is_empty() || trimmed.ends_with([' ', '\t'])) {
        format!("{trimmed}\\{}", &content[trimmed.len()..])
    } else {
        content.to_string()
    }
}

/// How many characters `a` and `b` share at their start, marks and all.
fn common_prefix(a: &[(char, Props)], b: &[(char, Props)]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

/// How many they share at their end, not reaching into the first `p`.
fn common_suffix(a: &[(char, Props)], b: &[(char, Props)], p: usize) -> usize {
    let most = a.len().min(b.len()) - p;
    a.iter()
        .rev()
        .zip(b.iter().rev())
        .take(most)
        .take_while(|(x, y)| x == y)
        .count()
}

/// Whether two neighbouring characters share a mark that reaches across
/// them.
fn shares_marks(a: &Props, b: &Props) -> bool {
    [
        keys::BOLD,
        keys::ITALIC,
        keys::STRIKETHROUGH,
        keys::CODE,
        keys::LINK,
        keys::SOURCE,
    ]
    .iter()
    .any(|k| a.get(*k).is_some() && a.get(*k) == b.get(*k))
}

/// Whether a line may break at character `at`: a space between two
/// characters that aren't, outside code and kept Markdown.
fn breakable(chars: &[(char, Props)], at: usize) -> bool {
    let plain = |p: &Props| !p.contains_key(keys::CODE) && !p.contains_key(keys::SOURCE);
    let text = |i: usize| {
        chars
            .get(i)
            .is_some_and(|(c, p)| !c.is_whitespace() && plain(p))
    };
    at > 0
        && chars.get(at).is_some_and(|(c, p)| *c == ' ' && plain(p))
        && text(at - 1)
        && text(at + 1)
}

/// `chars[from..to]` written as lines, broken at `breaks`, and where a
/// line is wider than `width` at the last space it can break at that
/// fits, or the first after.
fn wrap(
    chars: &[(char, Props)],
    from: usize,
    to: usize,
    mut breaks: BTreeSet<usize>,
    style: Style<'_>,
    width: Option<usize>,
) -> Vec<Written> {
    loop {
        let lines = inline::write(chars, from, to, &breaks, style);
        let Some(width) = width else {
            return lines;
        };
        let mut added = false;
        for line in &lines {
            if line.text.chars().count() <= width {
                continue;
            }
            let fits: Vec<&(usize, usize)> = line
                .spaces
                .iter()
                .filter(|(_, at)| breakable(chars, *at))
                .collect();
            let best = fits
                .iter()
                .rev()
                .find(|(offset, _)| line.text[..*offset].chars().count() <= width)
                .or(fits.first());
            if let Some(&&(_, at)) = best
                && breaks.insert(at)
            {
                added = true;
            }
        }
        if !added {
            return lines;
        }
    }
}

/// A paragraph's line as the file had it.
fn whole_line(line: &TextLine) -> Line {
    Line::Whole(line.whole.clone(), line.content)
}

/// Whether `p` is Markdown kept as written that defines what text may
/// name: link reference definitions, and footnotes.
pub(crate) fn is_definition(p: &Paragraph) -> bool {
    matches!(p.props.get(keys::SOURCE), Some(Value::Text(kind)) if kind == "definition" || kind == "footnote")
}

/// How many link reference definitions a story may have before text read
/// back to check it is read with only those its labels name.
const MANY_DEFINITIONS: usize = 64;

/// Those of `notes`, the file's notes' definitions where they were, in the
/// file's order, that start in `range`: found without looking at the
/// rest, as a keystroke's writing looks in each gap it writes.
fn notes_in<'n>(
    notes: &'n [(Range<usize>, ObjectId, Option<String>)],
    range: &Range<usize>,
) -> &'n [(Range<usize>, ObjectId, Option<String>)] {
    let first = notes.partition_point(|(l, _, _)| l.start < range.start);
    let end = first + notes[first..].partition_point(|(l, _, _)| l.start <= range.end);
    &notes[first..end]
}

#[cfg(test)]
mod tests {
    use doc::{Op, Run};

    use super::*;

    fn neutral() -> (Vec<(ObjectId, Object)>, StyleSheet) {
        let source = testkit::specs("styles")
            .expect("spec/styles")
            .into_iter()
            .find(|(name, _)| name == "neutral")
            .expect("spec/styles/neutral.ron")
            .1;
        let spec = story::SheetSpec::parse(&source).expect("neutral.ron is a stylesheet");
        (spec.objects(story::SHEET_AT), StyleSheet::from_spec(&spec))
    }

    /// The paragraph, in the text or in a note, that has `text`.
    fn paragraph_with(document: &Document, text: &str) -> ObjectId {
        document
            .subtree(document.root())
            .into_iter()
            .find(|&id| {
                document
                    .paragraph(id)
                    .is_some_and(|p| p.text.contains(text))
            })
            .unwrap_or_else(|| panic!("no paragraph has {text:?}"))
    }

    /// Types a letter at the start of the paragraph that has `text`.
    fn type_in(document: &mut Document, text: &str) {
        let paragraph = paragraph_with(document, text);
        document
            .apply(&Op::InsertText {
                paragraph,
                offset: 0,
                text: "x".into(),
                runs: vec![Run::new(1, Props::new())],
            })
            .expect("it types");
    }

    /// A keystroke's writing does work for what it changed, not for the
    /// story's size: the paragraph typed in read back, and nothing else;
    /// the notes' labels as last written; and in the text read back, the
    /// labels its references have looked up, not every note's. Typing
    /// where there's no note, in a mark's paragraph and in a note, alike.
    /// A new note labels them all again, as a story read does. What's
    /// written is what writing afresh writes.
    #[test]
    fn a_keystroke_does_work_for_what_it_changed() {
        let notes = 200;
        let mut text = String::new();
        for i in 0..notes {
            text.push_str(&format!(
                "Plain {i}, no note.\n\nMarked {i}, a note.[^n{i}]\n\n[^n{i}]: Note {i}.\n\n"
            ));
        }
        let (objects, sheet) = neutral();
        let settings = crate::Settings {
            sheet: &objects,
            language: None,
            sizes: &|_| None,
        };
        let mut read = crate::read(text.as_bytes(), &settings).expect("it reads");
        let mut document = read.document.clone();
        let mut work = |document: &Document| -> Work {
            let written = read.file.write(document, &sheet).expect("it writes");
            let mut afresh = crate::read(text.as_bytes(), &settings).expect("it reads");
            assert_eq!(afresh.file.write(document, &sheet), Ok(written));
            read.file.cache.as_ref().expect("a writing").work
        };
        let as_read = Work {
            read_back: 0,
            labelled: notes,
            looked_up: 0,
        };
        assert_eq!(work(&document), as_read);
        for (typed, looked_up) in [("Plain 100,", 0), ("Marked 100,", 1), ("Note 100.", 0)] {
            type_in(&mut document, typed);
            let keystroke = Work {
                read_back: 1,
                labelled: 0,
                looked_up,
            };
            assert_eq!(work(&document), keystroke, "typing in {typed:?}");
        }
        // A new note, numbered: all labelled again, once.
        let at = paragraph_with(&document, "Plain 50,");
        let op = story::note_op(&mut document, at, 3, Props::new(), None, None, "New.");
        document.apply(&op).expect("a new note");
        assert_eq!(work(&document).labelled, notes + 1);
        type_in(&mut document, "Plain 150,");
        let keystroke = Work {
            read_back: 1,
            labelled: 0,
            looked_up: 0,
        };
        assert_eq!(work(&document), keystroke);
    }
}
