//! Reading a Markdown file into a story: pulldown-cmark's events, each
//! with its place in the file, made into `doc`'s objects as one snapshot,
//! with what writing them back needs of each.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use doc::{Block, Document, Kind, Object, ObjectId, Paragraph, Props, Run, Snapshot, Value};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, LinkType, Parser, Tag, TagEnd};
use story::{OBJECT, keys};

use crate::{
    File, Habits, InlineHabits, Items, NoteSource, OPTIONS, Read, Reference, Source, Syntax,
    TextLine, fold,
};

/// What reading needs from outside the file.
pub struct Settings<'a> {
    /// The stylesheet the document read takes, as its objects, the sheet
    /// first: the program's, as Markdown can't hold one
    /// ([`story::SheetSpec::objects`]). Headings, code and paragraphs name
    /// its styles by role.
    pub sheet: &'a [(ObjectId, Object)],
    /// The language paragraphs are in where the file's front matter
    /// doesn't say: the system's, as a BCP 47 tag.
    pub language: Option<&'a str>,
    /// The size each picture the file links to is placed at, by its link,
    /// in layout units, where it's known.
    pub sizes: &'a dyn Fn(&str) -> Option<(i64, i64)>,
}

/// Why a file couldn't be read.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ReadError {
    /// It isn't UTF-8, from this byte on.
    #[error("it isn't UTF-8 text (byte {0} isn't)")]
    NotUtf8(usize),
    /// What was read didn't make a story: a fault in the reader.
    #[error("it couldn't be made a story: {0}")]
    Story(String),
}

/// The links of the pictures the Markdown in `bytes` shows, each once, in
/// the order they come: so they can be found and measured before the file
/// is read ([`Settings::sizes`]).
pub fn links(bytes: &[u8]) -> Vec<String> {
    let body = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let Ok(text) = std::str::from_utf8(body) else {
        return Vec::new();
    };
    let start = front_matter(text).map_or(0, |r| r.end);
    let mut out: Vec<String> = Vec::new();
    for event in Parser::new_ext(&text[start..], OPTIONS) {
        if let Event::Start(Tag::Image { dest_url, .. }) = event {
            // As the story holds it, a NUL read as U+FFFD (`replace_nul`).
            let link = dest_url.replace('\0', "\u{fffd}");
            if !out.contains(&link) {
                out.push(link);
            }
        }
    }
    out
}

/// Reads the Markdown file `bytes`: UTF-8, with or without a byte order
/// mark.
pub fn read(bytes: &[u8], settings: &Settings<'_>) -> Result<Read, ReadError> {
    read_from(bytes, settings, 1)
}

/// Reads the Markdown file `bytes`, as [`read`] does, its story's objects'
/// IDs from `first` on, or past its stylesheet's if they're higher, the
/// story's 0: so a file read again can go into the document read before,
/// its objects beside that one's.
pub fn read_from(bytes: &[u8], settings: &Settings<'_>, first: u64) -> Result<Read, ReadError> {
    read_unsized(bytes, settings.sheet, settings.language, first)?.finish(settings.sizes)
}

/// Reads the Markdown file `bytes` as [`read_from`] does, but for the
/// sizes its pictures are placed at, which [`Unsized::finish`] takes: so
/// the pictures can be found and measured without reading the file twice,
/// as [`links`] and [`read_from`] would. `sheet` and `language` are as
/// [`Settings`] has them.
pub fn read_unsized<'a>(
    bytes: &'a [u8],
    sheet: &'a [(ObjectId, Object)],
    language: Option<&str>,
    first: u64,
) -> Result<Unsized<'a>, ReadError> {
    read_taken(bytes, sheet, language, first, &HashSet::new())
}

/// Reads as [`read_unsized`] does, but with the footnotes labelled as
/// `taken`, folded, kept as written, as a note's repeated references are:
/// for reading back what's written of a paragraph that repeats a note
/// whose mark is elsewhere.
pub(crate) fn read_taken<'a>(
    bytes: &'a [u8],
    sheet: &'a [(ObjectId, Object)],
    language: Option<&str>,
    first: u64,
    taken: &HashSet<String>,
) -> Result<Unsized<'a>, ReadError> {
    let (bom, body) = match bytes.strip_prefix(b"\xef\xbb\xbf") {
        Some(rest) => (true, rest),
        None => (false, bytes),
    };
    let text = std::str::from_utf8(body)
        .map_err(|e| ReadError::NotUtf8(e.valid_up_to() + if bom { 3 } else { 0 }))?;
    let front = front_matter(text);
    let language = front
        .clone()
        .and_then(|r| lang(&text[r]))
        .or_else(|| language.map(str::to_string));
    let start = front.as_ref().map_or(0, |r| r.end);
    let mut builder = Builder::new(text, sheet, language.clone(), start);
    builder.next = builder.next.max(first);
    (builder.real, builder.labels) = footnotes(text, start, taken);
    for (event, range) in Parser::new_ext(&text[start..], OPTIONS).into_offset_iter() {
        builder.event(event, range.start + start..range.end + start);
    }
    builder.end_file();
    Ok(Unsized {
        text,
        bom,
        front,
        language,
        builder,
    })
}

/// A Markdown file read but for the sizes its pictures are placed at
/// ([`read_unsized`]): the links of its pictures, to find and measure, and
/// the rest of what it read, for [`Unsized::finish`] to make its story of.
pub struct Unsized<'a> {
    text: &'a str,
    bom: bool,
    front: Option<Range<usize>>,
    language: Option<String>,
    builder: Builder<'a>,
}

impl Unsized<'_> {
    /// The links of the pictures its story shows, each once, in the order
    /// they come.
    pub fn links(&self) -> &[String] {
        &self.builder.links
    }

    /// The file read, each picture placed at the size `sizes` gives its
    /// link, where it gives one, in layout units ([`Settings::sizes`]).
    pub fn finish(self, sizes: &dyn Fn(&str) -> Option<(i64, i64)>) -> Result<Read, ReadError> {
        let Unsized {
            text,
            bom,
            front,
            language,
            builder,
        } = self;
        let Built {
            document,
            sources,
            inline,
            habits,
            definitions,
            notes,
            labels,
        } = builder.finish(sizes)?;
        // The line ending the file's first line has.
        let ending = match text.find(['\n', '\r']) {
            Some(i) if text[i..].starts_with("\r\n") => "\r\n",
            Some(i) if text[i..].starts_with('\r') => "\r",
            _ => "\n",
        };
        let file = File {
            text: text.to_string(),
            bom,
            ending,
            final_newline: text.is_empty() || text.ends_with(['\n', '\r']),
            front,
            language,
            habits,
            baseline: document.clone(),
            sources,
            inline,
            definitions,
            notes,
            labels,
            cache: None,
        };
        Ok(Read { document, file })
    }
}

/// Every footnote label `text` has, folded.
pub(crate) fn footnote_labels(text: &str) -> HashSet<String> {
    footnotes(text, 0, &HashSet::new()).1
}

/// The footnotes of `text`, from `start`, that are notes (M3's W4): each
/// label, folded, whose first reference outside a definition and a
/// picture's description is followed, or preceded, by a definition, the
/// first of its label that isn't in another, as one in another is never
/// a note, nor one that shares its first line with another, as their
/// lines are one; with where that definition starts.
/// Those `taken` are none. And every label the file has, folded, which a
/// new note's label mustn't be.
fn footnotes(
    text: &str,
    start: usize,
    taken: &HashSet<String>,
) -> (HashMap<String, usize>, HashSet<String>) {
    let mut labels = HashSet::new();
    if !text[start..].contains("[^") {
        return (HashMap::new(), labels);
    }
    let mut referenced: HashSet<String> = HashSet::new();
    // Each definition: its label, where it starts, the line that starts
    // on, and whether it's in another.
    let mut definitions: Vec<(String, usize, usize, bool)> = Vec::new();
    // The line the last definition started on, found from the one before,
    // so finding lines takes time in the text's length.
    let (mut last, mut line) = (start, start);
    let (mut in_definition, mut in_image) = (0usize, 0usize);
    for (event, range) in Parser::new_ext(&text[start..], OPTIONS).into_offset_iter() {
        match event {
            Event::Start(Tag::FootnoteDefinition(label)) => {
                let label = fold(&label);
                labels.insert(label.clone());
                let at = range.start + start;
                if let Some(i) = text[last..at].rfind(['\n', '\r']) {
                    line = last + i + 1;
                }
                last = at;
                definitions.push((label, at, line, in_definition > 0));
                in_definition += 1;
            }
            Event::End(TagEnd::FootnoteDefinition) => {
                in_definition = in_definition.saturating_sub(1);
            }
            Event::Start(Tag::Image { .. }) => in_image += 1,
            Event::End(TagEnd::Image) => in_image = in_image.saturating_sub(1),
            Event::FootnoteReference(label) => {
                let label = fold(&label);
                labels.insert(label.clone());
                if in_definition == 0 && in_image == 0 {
                    referenced.insert(label);
                }
            }
            _ => {}
        }
    }
    let mut on_line: HashMap<usize, usize> = HashMap::new();
    for (_, _, line, _) in &definitions {
        *on_line.entry(*line).or_default() += 1;
    }
    let mut defined: HashMap<String, usize> = HashMap::new();
    for (label, at, line, nested) in definitions {
        if !nested && on_line[&line] == 1 {
            defined.entry(label).or_insert(at);
        }
    }
    let real = defined
        .into_iter()
        .filter(|(label, _)| referenced.contains(label) && !taken.contains(label))
        .collect();
    (real, labels)
}

/// The front matter at the start of `text`, if it has some: YAML between
/// `---` lines (or ended by `...`), or TOML between `+++` lines, as
/// Jekyll, Hugo and Pandoc write it. Its whole lines.
pub(crate) fn front_matter(text: &str) -> Option<Range<usize>> {
    let first_end = line_end(text, 0);
    let fence = text[..first_end].trim_end();
    if fence != "---" && fence != "+++" {
        return None;
    }
    let mut at = first_end;
    while at < text.len() {
        let end = line_end(text, at);
        let line = text[at..end].trim_end();
        if line == fence || (fence == "---" && line == "...") {
            return Some(0..end);
        }
        at = end;
    }
    None
}

/// The language front matter gives, as `lang: de` in YAML or `lang =
/// "de"` in TOML, at its top level.
fn lang(front: &str) -> Option<String> {
    for line in front.lines() {
        let Some(rest) = line.strip_prefix("lang") else {
            continue;
        };
        let rest = rest.trim_start();
        let Some(value) = rest.strip_prefix(':').or_else(|| rest.strip_prefix('=')) else {
            continue;
        };
        let value = value
            .split(" #")
            .next()
            .unwrap_or("")
            .trim()
            .trim_matches(|c| c == '"' || c == '\'');
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

/// Whether byte `i` of `bytes` ends a line: a line feed, or a carriage
/// return not followed by one, as CommonMark has it.
fn ends_line(bytes: &[u8], i: usize) -> bool {
    bytes[i] == b'\n' || (bytes[i] == b'\r' && bytes.get(i + 1) != Some(&b'\n'))
}

/// Where the line holding byte `at` of `text` starts, wherever in a
/// character `at` is, found by looking back along it, as [`LineIndex`]
/// finds it at once.
#[cfg(test)]
fn line_start(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    (0..at.min(bytes.len()))
        .rev()
        .find(|&i| ends_line(bytes, i))
        .map_or(0, |i| i + 1)
}

/// Where the line holding byte `at` of `text` ends, after its line ending,
/// wherever in a character `at` is.
pub(crate) fn line_end(text: &str, at: usize) -> usize {
    let bytes = text.as_bytes();
    let at = at.min(bytes.len());
    match (at..bytes.len()).find(|&i| ends_line(bytes, i)) {
        Some(i) => i + 1,
        None => bytes.len(),
    }
}

/// `at` back over the line ending of the line it ends, if it ends one.
pub(crate) fn without_ending(text: &str, at: usize) -> usize {
    let s = &text[..at];
    match s.strip_suffix("\r\n") {
        Some(rest) => rest.len(),
        None => s.strip_suffix(['\n', '\r']).unwrap_or(s).len(),
    }
}

/// Where each line of a text starts, for finding the line any byte is on
/// at once, rather than by looking along it for its start or end, which
/// would take time in the line's length each time: a line of containers
/// nested deep is looked at once for each.
struct LineIndex {
    /// Each line's start, in order: 0, and after each line ending.
    starts: Vec<usize>,
    len: usize,
}

impl LineIndex {
    fn new(text: &str) -> LineIndex {
        let bytes = text.as_bytes();
        let mut starts = vec![0];
        starts.extend(
            (0..bytes.len())
                .filter(|&i| ends_line(bytes, i))
                .map(|i| i + 1),
        );
        LineIndex {
            starts,
            len: bytes.len(),
        }
    }

    /// How many lines the text has, counting an empty last one.
    fn count(&self) -> usize {
        self.starts.len()
    }

    /// Where the line holding byte `at` starts, wherever in a character
    /// `at` is.
    fn start(&self, at: usize) -> usize {
        let at = at.min(self.len);
        self.starts[self.starts.partition_point(|&s| s <= at) - 1]
    }

    /// Where the line holding byte `at` ends, after its line ending, as
    /// [`line_end`] finds it.
    fn end(&self, at: usize) -> usize {
        let at = at.min(self.len);
        self.starts
            .get(self.starts.partition_point(|&s| s <= at))
            .copied()
            .unwrap_or(self.len)
    }

    /// The whole lines of `range` of `text`, the text indexed, from its
    /// first line's start to its last's line ending, blank lines at its end
    /// left out.
    fn whole(&self, text: &str, range: &Range<usize>) -> Range<usize> {
        let start = self.start(range.start);
        let end = text[..range.end.min(text.len())]
            .trim_end_matches([' ', '\t', '\r', '\n'])
            .len()
            .max(start);
        let end = if end == start && range.end <= start {
            start
        } else {
            self.end(end.saturating_sub(1).max(start))
        };
        start..end.max(start)
    }
}

/// The whole lines of `range` of `text`, as [`LineIndex::whole`] finds
/// them, by looking along the text.
#[cfg(test)]
fn whole_lines(text: &str, range: &Range<usize>) -> Range<usize> {
    let start = line_start(text, range.start);
    let end = text[..range.end.min(text.len())]
        .trim_end_matches([' ', '\t', '\r', '\n'])
        .len()
        .max(start);
    let end = if end == start && range.end <= start {
        start
    } else {
        line_end(text, end.saturating_sub(1).max(start))
    };
    start..end.max(start)
}

/// What reading made.
struct Built {
    document: Document,
    sources: HashMap<ObjectId, Source>,
    inline: HashMap<ObjectId, InlineHabits>,
    habits: Habits,
    /// The paragraphs that keep link reference definitions and footnotes,
    /// in reading order.
    definitions: Vec<ObjectId>,
    /// The notes read from footnotes, where their definitions were.
    notes: HashMap<ObjectId, NoteSource>,
    /// Every footnote label the file has, folded.
    labels: HashSet<String>,
}

/// What a container being read is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameKind {
    Root,
    List,
    Item,
    Quote,
    Table,
    Row,
    /// A footnote's definition, read as a note's blocks.
    Note,
}

/// A container being read.
struct Frame {
    id: ObjectId,
    kind: FrameKind,
    children: Vec<ObjectId>,
    props: Props,
    /// Its place in the file.
    range: Range<usize>,
    /// Where what's been read of it so far ends.
    cursor: usize,
    /// Where the lines of its last block end.
    last_end: usize,
    /// How wide what a list item puts before each of its lines is.
    width: usize,
    first_of: Items,
    /// Where its line starts.
    line: usize,
    /// The items a block starting on its line as its first would be the
    /// first block of, innermost first: it, if it's an item, and those
    /// around it on its line that it's the first block of
    /// (`Builder::first_of`).
    on_line: Items,
    /// Where what it and the containers around it put at the start of a
    /// line ends, for the line last asked about: the line's start, and the
    /// end, none if the line doesn't have it (`Builder::indent_of`).
    prefix: Option<(usize, Option<usize>)>,
    syntax: Syntax,
    /// A table's columns' alignments.
    aligns: Vec<Alignment>,
    /// A list's items' numbers, and whether any of its items holds a
    /// paragraph apart, as a loose list's do.
    numbers: Vec<u64>,
    loose: bool,
}

/// What a paragraph being read is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParaKind {
    Paragraph,
    Heading,
    Code,
    Html,
    Cell,
}

/// The marks on the text being read.
#[derive(Clone, Debug, Default)]
struct Marks {
    bold: u32,
    italic: u32,
    strike: u32,
    /// Links' targets and titles, innermost last, each with how much text
    /// the paragraph had where it starts and its place in the file.
    links: Vec<(String, String, u32, Range<usize>)>,
}

/// A picture being read: its link and title, and its description's text.
struct Image {
    src: String,
    title: String,
    alt: String,
}

/// A paragraph, heading, code block, HTML block or cell being read.
struct Para {
    id: ObjectId,
    kind: ParaKind,
    props: Props,
    text: String,
    runs: Vec<Run>,
    chars: u32,
    marks: Marks,
    images: Vec<Image>,
    range: Range<usize>,
    /// Whether it's a tight list item's text, which has no paragraph of
    /// its own in pulldown-cmark's events.
    implicit: bool,
    lines: Vec<TextLine>,
    /// Where the line being read starts its text, and its first
    /// character.
    line: Option<(usize, u32)>,
    first_of: Items,
    syntax: Syntax,
    /// How it writes its marks, line breaks and links.
    habits: InlineHabits,
    /// The plain text read since the last mark, line break or other
    /// inline, where GitHub's autolinks are found.
    plain: Plain,
}

/// Plain text being read, a run of text events one after another in the
/// file, outside links and pictures: its characters, whether each is as
/// written rather than from an escape or entity, where it starts in its
/// paragraph's text, the file's character before it, and where it ends in
/// the file.
#[derive(Default)]
struct Plain {
    chars: Vec<char>,
    clean: Vec<bool>,
    start: u32,
    before: Option<char>,
    end: usize,
}

/// How often the file writes things each way, for its habits.
#[derive(Default)]
struct Counts {
    bullets: [usize; 3],
    delimiters: [usize; 2],
    counting: [usize; 2],
    emphasis: [usize; 2],
    strong: [usize; 2],
    fences: [usize; 2],
    padded: [usize; 2],
    /// Paragraphs on more than one line, the longest of their lines, and
    /// the longest paragraph on one line.
    wrapped: usize,
    longest_wrapped: usize,
    longest_single: usize,
}

/// `sheet`'s paragraph style with `role`, or else the first whose property
/// `key` is `value`.
fn style_by(sheet: &[(ObjectId, Object)], role: &str, key: &str, value: Value) -> Option<ObjectId> {
    let styles = || {
        sheet.iter().filter_map(|(id, o)| match o {
            Object::Style(s) if s.kind == doc::StyleKind::Paragraph => Some((*id, s)),
            _ => None,
        })
    };
    styles()
        .find(|(_, s)| s.props.get(keys::ROLE) == Some(&Value::Text(role.to_string())))
        .or_else(|| styles().find(|(_, s)| s.props.get(key) == Some(&value)))
        .map(|(id, _)| id)
}

struct Builder<'a> {
    text: &'a str,
    /// Where its lines start.
    index: LineIndex,
    /// How many quotes are open.
    quotes: usize,
    sheet: &'a [(ObjectId, Object)],
    /// The sheet's styles paragraphs take: body text's, code's, each
    /// heading level's, and a table's header row's, found once.
    body: Option<ObjectId>,
    code: Option<ObjectId>,
    headings: [Option<ObjectId>; 6],
    table_header: Option<ObjectId>,
    language: Option<String>,
    next: u64,
    objects: Vec<(ObjectId, Object)>,
    sources: HashMap<ObjectId, Source>,
    inline: HashMap<ObjectId, InlineHabits>,
    stack: Vec<Frame>,
    para: Option<Para>,
    /// While inside a block kept whole, as a footnote's definition is: how
    /// deep, and the block.
    skip: Option<(usize, ObjectId, Range<usize>)>,
    counts: Counts,
    /// The paragraphs pictures were placed in, which their sizes go into
    /// once they're known ([`Unsized::finish`]), and the pictures' links,
    /// each once, in order.
    pictured: Vec<ObjectId>,
    links: Vec<String>,
    linked: HashSet<String>,
    /// The paragraphs kept as written that are link reference definitions
    /// or footnotes, in the order they're read, which is reading order.
    definitions: Vec<ObjectId>,
    /// What the plain text of the last paragraph read held, emptied, for
    /// the next to fill without making it again.
    spare: Plain,
    /// The footnotes that are notes, by label, folded, with where each's
    /// definition starts ([`footnotes`]); every label the file has; and
    /// each note's ID, by label, made when its mark or definition comes.
    real: HashMap<String, usize>,
    labels: HashSet<String>,
    note_ids: HashMap<String, ObjectId>,
    /// The labels whose marks are placed, each note's mark's paragraph,
    /// and where each note's definition was.
    marked: HashSet<String>,
    note_marks: Vec<(ObjectId, ObjectId)>,
    note_sources: HashMap<ObjectId, NoteSource>,
    /// The style of a note's text, and how many notes are open.
    note_text: Option<ObjectId>,
    in_note: usize,
}

impl<'a> Builder<'a> {
    fn new(
        text: &'a str,
        sheet: &'a [(ObjectId, Object)],
        language: Option<String>,
        start: usize,
    ) -> Builder<'a> {
        let index = LineIndex::new(text);
        // Room for about as many objects as the file has lines, so their
        // lists rarely grow as they're read.
        let lines = index.count();
        let line = index.start(start);
        Builder {
            text,
            index,
            quotes: 0,
            sheet,
            body: story::default_style_id(sheet),
            code: style_by(sheet, "code", keys::CODE, Value::Bool(true)),
            headings: std::array::from_fn(|k| {
                let level = k as i64 + 1;
                style_by(
                    sheet,
                    &format!("heading-{level}"),
                    keys::HEADING,
                    Value::Int(level),
                )
            }),
            table_header: style_by(
                sheet,
                story::TABLE_HEADER,
                keys::ROLE,
                Value::Text(story::TABLE_HEADER.to_string()),
            ),
            language,
            next: sheet
                .iter()
                .map(|(id, _)| id.0 + 1)
                .max()
                .unwrap_or(1)
                .max(1),
            objects: Vec::with_capacity(lines),
            sources: HashMap::with_capacity(lines),
            inline: HashMap::new(),
            stack: vec![Frame {
                id: ObjectId(0),
                kind: FrameKind::Root,
                children: Vec::new(),
                props: Props::new(),
                range: start..text.len(),
                cursor: start,
                last_end: start,
                width: 0,
                first_of: Items::default(),
                line,
                on_line: Items::default(),
                prefix: None,
                syntax: Syntax::Made,
                aligns: Vec::new(),
                numbers: Vec::new(),
                loose: false,
            }],
            para: None,
            skip: None,
            counts: Counts::default(),
            pictured: Vec::new(),
            links: Vec::new(),
            linked: HashSet::new(),
            definitions: Vec::new(),
            spare: Plain::default(),
            real: HashMap::new(),
            labels: HashSet::new(),
            note_ids: HashMap::new(),
            marked: HashSet::new(),
            note_marks: Vec::new(),
            note_sources: HashMap::new(),
            note_text: style_by(
                sheet,
                "note-text",
                keys::ROLE,
                Value::Text("note-text".to_string()),
            ),
            in_note: 0,
        }
    }

    /// The note footnote `label`, folded, is, made when it's first asked.
    fn note_id(&mut self, label: &str) -> ObjectId {
        if let Some(&id) = self.note_ids.get(label) {
            return id;
        }
        let id = self.id();
        self.note_ids.insert(label.to_string(), id);
        id
    }

    fn id(&mut self) -> ObjectId {
        let id = ObjectId(self.next);
        self.next += 1;
        id
    }

    fn top(&mut self) -> &mut Frame {
        self.stack.last_mut().expect("the story is always open")
    }

    /// How far the marker of a list item at `at` is indented, after what
    /// the containers around its list put on its line; none where that
    /// can't be told, as with tabs.
    fn indent_of(&mut self, at: usize) -> Option<usize> {
        let indent = self.indent_kept(at);
        #[cfg(test)]
        assert_eq!(indent, self.indent_by_looking(at), "the indent at {at}");
        indent
    }

    fn indent_kept(&mut self, at: usize) -> Option<usize> {
        let n = self.stack.len();
        let pos = if n >= 3 {
            self.prefix_end(n - 2, self.index.start(at))?
        } else {
            self.index.start(at)
        };
        let before = self.text.get(pos..at)?;
        before.bytes().all(|b| b == b' ').then_some(before.len())
    }

    /// What [`Builder::indent_of`] finds, found by looking along the line
    /// through every container, as it was before containers kept what
    /// they found: for the unit tests to check it by.
    #[cfg(test)]
    fn indent_by_looking(&self, at: usize) -> Option<usize> {
        let text = self.text;
        let mut pos = line_start(text, at);
        let n = self.stack.len();
        for frame in &self.stack[1..n.saturating_sub(1)] {
            match frame.kind {
                FrameKind::Quote => {
                    let rest = text.get(pos..at)?;
                    let lead = rest.len() - rest.trim_start_matches(' ').len();
                    if lead > 3 {
                        return None;
                    }
                    pos += lead;
                    if !text[pos..].starts_with('>') {
                        return None;
                    }
                    pos += 1;
                    if text[pos..].starts_with('\t') {
                        return None;
                    }
                    if text[pos..at].starts_with(' ') {
                        pos += 1;
                    }
                }
                FrameKind::Item => {
                    pos += frame.width;
                    if pos > at || !text.is_char_boundary(pos) {
                        return None;
                    }
                }
                _ => {}
            }
        }
        let before = text.get(pos..at)?;
        before.bytes().all(|b| b == b' ').then_some(before.len())
    }

    /// What [`Builder::first_of`] finds, found by looking through the
    /// containers, as it was before each kept its line's items: for the
    /// unit tests to check it by.
    #[cfg(test)]
    fn first_of_by_looking(&self, at: usize) -> Vec<ObjectId> {
        let line = line_start(self.text, at);
        let mut out = Vec::new();
        for frame in self.stack.iter().rev() {
            if !frame.children.is_empty() || frame.kind == FrameKind::Root {
                break;
            }
            if frame.kind == FrameKind::Item {
                if line_start(self.text, frame.range.start) != line {
                    break;
                }
                out.push(frame.id);
            }
        }
        out
    }

    /// Where what the containers around frame `k`, and it, put at the
    /// start of the line starting at `line` ends, as far as the line has
    /// it: what each quote puts, up to three spaces, its `>` and a space
    /// after it, and each item its width. Each frame keeps its answer for
    /// the line last asked about, so items nested on one line take time in
    /// how many there are, not in its square.
    ///
    /// It needn't know where the item it's asked for starts, which only
    /// stops a prefix short: an item's marker isn't a space, so a prefix
    /// never takes it for one, and one running past it is too long.
    fn prefix_end(&mut self, k: usize, line: usize) -> Option<usize> {
        // Down to the innermost frame that knows, or the story's.
        let mut from = k;
        while from > 0 && self.stack[from].prefix.is_none_or(|(l, _)| l != line) {
            from -= 1;
        }
        let mut pos = match self.stack[from].prefix {
            Some((l, pos)) if from > 0 && l == line => pos,
            _ => Some(line),
        };
        let text = self.text;
        for frame in &mut self.stack[from + 1..=k] {
            pos = pos.and_then(|pos| match frame.kind {
                FrameKind::Quote => {
                    let rest = text.get(pos..)?;
                    let lead = rest.len() - rest.trim_start_matches(' ').len();
                    if lead > 3 || !text[pos + lead..].starts_with('>') {
                        return None;
                    }
                    let pos = pos + lead + 1;
                    if text[pos..].starts_with('\t') {
                        return None;
                    }
                    Some(pos + usize::from(text[pos..].starts_with(' ')))
                }
                FrameKind::Item => {
                    let pos = pos + frame.width;
                    text.is_char_boundary(pos).then_some(pos)
                }
                _ => Some(pos),
            });
            frame.prefix = Some((line, pos));
        }
        pos
    }

    /// The items whose markers are on the first line of a block starting
    /// at `at` in the innermost container: those it's the first block of,
    /// and whose marker is on its line, innermost first. They're the items
    /// on the container's line, if it has no blocks yet and the block
    /// starts on that line: each frame finds its own when it opens, from
    /// those of the frame around it, as that can't change while it's open.
    fn first_of(&self, at: usize) -> Items {
        let top = self.stack.last().expect("the story is always open");
        let items = if top.children.is_empty()
            && top.kind != FrameKind::Root
            && top.line == self.index.start(at)
        {
            top.on_line.clone()
        } else {
            Items::default()
        };
        #[cfg(test)]
        assert!(
            self.first_of_by_looking(at) == items,
            "the items a block at {at} is first of"
        );
        items
    }

    /// The style a heading of `level` takes.
    fn heading_style(&self, level: u8) -> Option<ObjectId> {
        self.headings
            .get(usize::from(level).saturating_sub(1))
            .copied()
            .flatten()
    }

    /// Body text's style: in a note, the sheet's Note Text, if it has one.
    fn body_style(&self) -> Option<ObjectId> {
        if self.in_note > 0 {
            self.note_text.or(self.body)
        } else {
            self.body
        }
    }

    fn code_style(&self) -> Option<ObjectId> {
        self.code
    }

    /// A paragraph's own properties: its style, if it names one, and the
    /// file's language.
    fn para_props(&self, style: Option<ObjectId>) -> Props {
        let mut props = Props::new();
        if let Some(style) = style {
            props.insert(keys::STYLE.to_string(), Value::Ref(style));
        }
        if let Some(language) = &self.language {
            props.insert(keys::LANGUAGE.to_string(), Value::Text(language.clone()));
        }
        props
    }

    /// Starts reading a paragraph-like block of `kind` at `range`.
    fn open(&mut self, kind: ParaKind, style: Option<ObjectId>, range: Range<usize>) {
        let id = self.id();
        let first_of = self.first_of(range.start);
        let props = self.para_props(style);
        self.para = Some(Para {
            id,
            kind,
            props,
            text: String::with_capacity(range.len()),
            runs: Vec::new(),
            chars: 0,
            marks: Marks::default(),
            images: Vec::new(),
            range,
            implicit: false,
            lines: Vec::new(),
            line: None,
            first_of,
            syntax: Syntax::Paragraph(Vec::new()),
            habits: InlineHabits::default(),
            plain: std::mem::take(&mut self.spare),
        });
    }

    /// Adds `object` with `source` to the innermost container, as its
    /// last child.
    fn add(
        &mut self,
        id: ObjectId,
        object: Object,
        lines: Range<usize>,
        first_of: Items,
        syntax: Syntax,
    ) {
        let frame = self.stack.last_mut().expect("the story is always open");
        let prev = frame.children.last().copied();
        let parent = frame.id;
        frame.children.push(id);
        if lines.end > frame.cursor {
            frame.cursor = lines.end;
        }
        frame.last_end = frame.last_end.max(lines.end);
        self.sources.insert(
            id,
            Source {
                lines,
                parent,
                prev,
                first_of,
                syntax,
            },
        );
        self.objects.push((id, object));
    }

    /// A paragraph in the innermost container, kept as it was written: its
    /// whole lines, with `text` as the story shows it.
    fn raw(&mut self, kind: &str, text: String, lines: Range<usize>) {
        let id = self.id();
        // As `write::is_definition` tells them.
        if kind == "definition" || kind == "footnote" {
            self.definitions.push(id);
        }
        let first_of = self.first_of(lines.start);
        let mut props = self.para_props(self.code_style());
        props.insert(keys::SOURCE.to_string(), Value::Text(kind.to_string()));
        let parent = self.stack.last().expect("open").id;
        let text = text
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .replace('\n', "\u{2028}");
        let runs = runs_of(&text);
        let object = Object::Paragraph(Paragraph {
            parent,
            text,
            runs,
            props,
        });
        self.add(id, object, lines, first_of, Syntax::Raw);
    }

    /// Reads what's between the end of what the innermost container has
    /// read and `upto`: blank lines, or Markdown no event shows, such as
    /// link reference definitions, which are kept as they were written,
    /// each run of lines as a block of its own.
    fn gap(&mut self, upto: usize) {
        let frame = self.stack.last().expect("open");
        // A list holds only items: what pulldown-cmark counts as its, after
        // its last, such as link reference definitions, is the next
        // container's to read.
        if matches!(
            frame.kind,
            FrameKind::Table | FrameKind::Row | FrameKind::List
        ) || self.skip.is_some()
        {
            return;
        }
        let from = frame.cursor;
        if upto <= from {
            return;
        }
        let depth = self.quotes;
        let mut at = from;
        let mut run: Option<(usize, usize, String)> = None;
        let mut found: Vec<(Range<usize>, String)> = Vec::new();
        while at < upto {
            let end = self.index.end(at).min(upto);
            let line = &self.text[at..without_ending(self.text, end).max(at)];
            let content = strip_prefixes(line, depth);
            // Blank, or what pulldown-cmark takes for blank, such as a line
            // of vertical tabs.
            if content.trim().is_empty() {
                if let Some((start, last, text)) = run.take() {
                    found.push((self.index.start(start)..last, text));
                }
            } else {
                match &mut run {
                    Some((_, last, text)) => {
                        text.push('\n');
                        text.push_str(content.trim_matches([' ', '\t']));
                        *last = end;
                    }
                    None => run = Some((at, end, content.trim_matches([' ', '\t']).to_string())),
                }
            }
            at = end;
        }
        if let Some((start, last, text)) = run {
            found.push((self.index.start(start)..last, text));
        }
        for (lines, text) in found {
            self.raw("definition", text, lines);
        }
        let frame = self.top();
        if upto > frame.cursor {
            frame.cursor = upto;
        }
    }

    /// Ends the paragraph a tight list item's text makes, if one is open.
    fn close_implicit(&mut self) {
        if self.para.as_ref().is_some_and(|p| p.implicit) {
            self.close();
        }
    }

    /// Opens a tight list item's paragraph for inline content at `range`,
    /// if nothing is open to take it.
    fn inline_at(&mut self, range: &Range<usize>) {
        if self.para.is_none() {
            let top = self.stack.last().expect("open");
            if top.kind != FrameKind::Item {
                return;
            }
            self.gap(
                self.index
                    .start(range.start)
                    .max(self.stack.last().expect("open").cursor),
            );
            let style = self.body_style();
            self.open(ParaKind::Paragraph, style, range.clone());
            if let Some(p) = &mut self.para {
                p.implicit = true;
            }
        }
        if let Some(p) = &mut self.para {
            if p.implicit {
                p.range.end = p.range.end.max(range.end);
            }
            if p.line.is_none() && p.images.is_empty() {
                p.line = Some((range.start, p.chars));
            }
        }
    }

    /// The marks on the text being read, as a run's properties.
    fn marks(&self) -> Props {
        let mut props = Props::new();
        let Some(p) = &self.para else {
            return props;
        };
        if p.marks.bold > 0 {
            props.insert(keys::BOLD.to_string(), Value::Bool(true));
        }
        if p.marks.italic > 0 {
            props.insert(keys::ITALIC.to_string(), Value::Bool(true));
        }
        if p.marks.strike > 0 {
            props.insert(keys::STRIKETHROUGH.to_string(), Value::Bool(true));
        }
        if let Some((url, title, _, _)) = p.marks.links.last() {
            props.insert(keys::LINK.to_string(), Value::Text(url.clone()));
            if !title.is_empty() {
                props.insert(keys::LINK_TITLE.to_string(), Value::Text(title.clone()));
            }
        }
        props
    }

    /// Adds `text` to the paragraph being read, with the marks on it and
    /// `extra`; to the description of a picture, if one's being read.
    fn push(&mut self, text: &str, extra: Props) {
        if text.is_empty() {
            return;
        }
        let mut props = self.marks();
        let Some(p) = &mut self.para else {
            return;
        };
        if let Some(image) = p.images.last_mut() {
            image.alt.push_str(text);
            return;
        }
        props.extend(extra);
        let n = text.chars().count() as u32;
        p.text.push_str(text);
        p.chars += n;
        match p.runs.last_mut() {
            Some(last) if *last.props == props => last.len += n,
            _ => p.runs.push(Run::new(n, props)),
        }
    }

    /// Notes `text`, at `range` in the file, just added to the paragraph
    /// being read from its character `at`, as plain text GitHub's
    /// autolinks may be found in: outside links and pictures, and only
    /// with the text events right before it in the file.
    fn plain_text(&mut self, text: &str, range: &Range<usize>, at: u32) {
        let file = self.text;
        let Some(p) = &mut self.para else {
            return;
        };
        if !p.marks.links.is_empty() || !p.images.is_empty() {
            self.flush_plain();
            return;
        }
        // An escape's backslash is in no event: the text after it goes on
        // from the text before, but isn't as written.
        let escaped = !p.plain.chars.is_empty() && file.get(p.plain.end..range.start) == Some("\\");
        if !p.plain.chars.is_empty() && p.plain.end != range.start && !escaped {
            self.flush_plain();
        }
        let Some(p) = &mut self.para else {
            return;
        };
        if p.plain.chars.is_empty() {
            p.plain.start = at;
            p.plain.before = file[..range.start].chars().next_back();
        }
        // Each character as written, or from an escape or an entity, as
        // the file's text beside it says.
        let mut raw = file.get(range.clone()).unwrap_or("").chars().peekable();
        for (i, c) in text.chars().enumerate() {
            let clean = match raw.peek().copied() {
                Some(x) if x == c => {
                    raw.next();
                    !(escaped && i == 0)
                }
                Some('\\') => {
                    raw.next();
                    if raw.peek() == Some(&c) {
                        raw.next();
                    }
                    false
                }
                Some('&') => {
                    for x in raw.by_ref() {
                        if x == ';' {
                            break;
                        }
                    }
                    false
                }
                _ => false,
            };
            p.plain.chars.push(c);
            p.plain.clean.push(clean);
        }
        p.plain.end = range.end;
    }

    /// Ends the plain text being read, linking the autolinks in it.
    fn flush_plain(&mut self) {
        let Some(p) = &mut self.para else {
            return;
        };
        if p.plain.chars.is_empty() {
            return;
        }
        let plain = &mut p.plain;
        let links = crate::autolink::find(&plain.chars, &plain.clean, plain.before);
        let start = plain.start;
        // Emptied as new, but for the room it took.
        plain.chars.clear();
        plain.clean.clear();
        plain.start = 0;
        plain.before = None;
        plain.end = 0;
        for link in links {
            p.runs = with_prop(
                &p.runs,
                start + link.start as u32,
                start + link.end as u32,
                keys::LINK,
                Value::Text(link.url),
            );
        }
    }

    /// Ends the line of text being read, after a soft or a hard break.
    fn end_line(&mut self, soft: bool) {
        let (text, index) = (self.text, &self.index);
        let Some(p) = &mut self.para else {
            return;
        };
        if let Some((content, first)) = p.line.take() {
            let whole = index.start(content)..without_ending(text, index.end(content));
            p.lines.push(TextLine {
                whole,
                content,
                chars: first..p.chars,
                soft,
            });
        }
    }

    /// Ends the paragraph-like block being read, adding it to its
    /// container.
    fn close(&mut self) {
        self.flush_plain();
        self.end_line(false);
        let Some(mut p) = self.para.take() else {
            return;
        };
        self.spare = std::mem::take(&mut p.plain);
        match p.kind {
            ParaKind::Code | ParaKind::Html => {
                let mut text = p.text.replace("\r\n", "\n").replace('\r', "\n");
                if text.ends_with('\n') {
                    text.pop();
                }
                // Blank lines an HTML block ends in, where it ends with
                // its container, are the blank line after it, which a
                // block written after it has anyway.
                if p.kind == ParaKind::Html {
                    while let Some(end) = text.rfind('\n')
                        && text[end + 1..].trim_matches([' ', '\t']).is_empty()
                    {
                        text.truncate(end);
                    }
                }
                p.text = text.replace('\n', "\u{2028}");
                p.runs = runs_of(&p.text);
            }
            _ => {}
        }
        let lines = self.index.whole(self.text, &p.range);
        if p.kind == ParaKind::Paragraph {
            self.alert(&mut p);
        }
        let syntax = match p.kind {
            ParaKind::Paragraph => {
                if p.lines.len() > 1 {
                    self.counts.wrapped += 1;
                    for line in &p.lines {
                        let n = self.text[line.whole.clone()].chars().count();
                        self.counts.longest_wrapped = self.counts.longest_wrapped.max(n);
                    }
                } else if let Some(line) = p.lines.first() {
                    let n = self.text[line.whole.clone()].chars().count();
                    self.counts.longest_single = self.counts.longest_single.max(n);
                }
                Syntax::Paragraph(std::mem::take(&mut p.lines))
            }
            ParaKind::Cell => Syntax::Paragraph(Vec::new()),
            _ => std::mem::replace(&mut p.syntax, Syntax::Made),
        };
        let parent = self.stack.last().expect("open").id;
        let object = Object::Paragraph(Paragraph {
            parent,
            text: p.text,
            runs: p.runs,
            props: p.props,
        });
        if p.habits != InlineHabits::default() {
            self.inline.insert(p.id, p.habits);
        }
        self.add(p.id, object, lines, p.first_of, syntax);
    }

    /// GitHub's alert, `[!NOTE]` and the like alone on the first line of
    /// a quote's first paragraph, kept as Markdown kept as written
    /// (review jy4a2tx5), as the extensions not taken are: shown as
    /// source, and written back as it was.
    fn alert(&self, p: &mut Para) {
        let Some(frame) = self.stack.last() else {
            return;
        };
        let Some(first) = p.lines.first() else {
            return;
        };
        if frame.kind != FrameKind::Quote
            || !frame.children.is_empty()
            || self.index.start(frame.range.start) != self.index.start(first.content)
        {
            return;
        }
        let line = self.text[first.content.min(first.whole.end)..first.whole.end].trim_end();
        let is_alert = line
            .strip_prefix("[!")
            .and_then(|rest| rest.strip_suffix(']'))
            .is_some_and(|kind| {
                ["note", "tip", "important", "warning", "caution"]
                    .iter()
                    .any(|k| kind.eq_ignore_ascii_case(k))
            });
        if is_alert && p.text.starts_with(line) {
            let n = line.chars().count() as u32;
            p.runs = with_prop(&p.runs, 0, n, keys::SOURCE, Value::Text("alert".into()));
        }
    }

    /// Starts reading a container of `kind` at `range`.
    fn push_frame(&mut self, kind: FrameKind, range: Range<usize>, props: Props, syntax: Syntax) {
        let id = self.id();
        let first_of = self.first_of(range.start);
        let line = self.index.start(range.start);
        let cursor = match kind {
            FrameKind::Item => item_content(self.text, range.start),
            // Not before what the container around it has read: a note's
            // label, where a quote starts on its line.
            _ => {
                let around = self.stack.last().map_or(0, |f| f.cursor);
                line.max(around.min(range.start))
            }
        };
        let on_line = match kind {
            FrameKind::Item => first_of.with(id),
            _ => first_of.clone(),
        };
        if kind == FrameKind::Quote {
            self.quotes += 1;
        }
        self.stack.push(Frame {
            id,
            kind,
            children: Vec::new(),
            props,
            range,
            cursor,
            last_end: cursor,
            width: 0,
            first_of,
            line,
            on_line,
            prefix: None,
            syntax,
            aligns: Vec::new(),
            numbers: Vec::new(),
            loose: false,
        });
    }

    /// Ends the innermost container, adding it to the one around it.
    fn pop_frame(&mut self) {
        self.close_implicit();
        // What's between its last block and its end; a container's end
        // can be part way along the line its next block starts on.
        let end = self.stack.last().expect("open").range.end;
        self.gap(end);
        let mut frame = self.stack.pop().expect("a container to end");
        if frame.kind == FrameKind::Quote {
            self.quotes -= 1;
        }
        if frame.kind == FrameKind::Note {
            self.pop_note(frame);
            return;
        }
        if matches!(frame.kind, FrameKind::Item | FrameKind::Quote) && frame.children.is_empty() {
            // An empty item or quote holds an empty paragraph, to type in.
            let id = self.id();
            let props = self.para_props(self.body_style());
            self.objects.push((
                id,
                Object::Paragraph(Paragraph {
                    parent: frame.id,
                    text: String::new(),
                    runs: Vec::new(),
                    props,
                }),
            ));
            self.sources.insert(
                id,
                Source {
                    lines: frame.cursor..frame.cursor,
                    parent: frame.id,
                    prev: None,
                    first_of: Items::default(),
                    syntax: Syntax::Made,
                },
            );
            frame.children.push(id);
        }
        let kind = match frame.kind {
            FrameKind::List => Kind::List,
            FrameKind::Item => Kind::Item,
            FrameKind::Quote => Kind::Quote,
            FrameKind::Table => Kind::Table,
            FrameKind::Row => Kind::Row,
            FrameKind::Note => Kind::Note,
            FrameKind::Root => unreachable!("the story isn't ended"),
        };
        if frame.kind == FrameKind::List {
            let counting = frame.numbers.len() < 2 || frame.numbers[1] != frame.numbers[0];
            if frame.numbers.len() >= 2 {
                self.counts.counting[usize::from(counting)] += 1;
            }
            if let Syntax::List {
                loose, counting: c, ..
            } = &mut frame.syntax
            {
                *loose = frame.loose;
                *c = counting;
            }
        }
        if let (FrameKind::Table, Syntax::Table { widths, .. }) = (frame.kind, &frame.syntax) {
            self.counts.padded[usize::from(widths.is_some())] += 1;
        }
        // A container's lines are its first and its blocks': where it ends
        // is the line its next block may start on.
        let lines = match frame.kind {
            FrameKind::Table | FrameKind::Row => self.index.whole(self.text, &frame.range),
            FrameKind::List => {
                let start = self.index.start(frame.range.start);
                start..self.index.end(frame.range.start).max(frame.last_end)
            }
            _ => {
                let r = &frame.range;
                let end = if r.end < self.text.len() && !self.text[..r.end].ends_with(['\n', '\r'])
                {
                    self.index.start(r.end).max(r.start)
                } else {
                    r.end
                };
                let lines = self.index.whole(self.text, &(r.start..end));
                lines.start..lines.end.max(frame.last_end).max(self.index.end(r.start))
            }
        };
        let parent = self.stack.last().expect("open").id;
        let object = Object::Block(Block {
            kind,
            parent,
            children: frame.children,
            props: frame.props,
        });
        // A list's looseness is its items' business: an item holding a
        // paragraph apart makes its list loose.
        self.add(frame.id, object, lines, frame.first_of, frame.syntax);
    }

    /// Ends a footnote's definition read as a note: the note, its blocks,
    /// an empty paragraph if it has none, to type in; held by no container
    /// here, but by its mark's paragraph once the story's read
    /// ([`Builder::finish`]); and where its definition was, which the
    /// container it's in has read past.
    fn pop_note(&mut self, mut frame: Frame) {
        self.in_note = self.in_note.saturating_sub(1);
        if frame.children.is_empty() {
            let id = self.id();
            let props = self.para_props(self.note_text.or(self.body));
            self.objects.push((
                id,
                Object::Paragraph(Paragraph {
                    parent: frame.id,
                    text: String::new(),
                    runs: Vec::new(),
                    props,
                }),
            ));
            self.sources.insert(
                id,
                Source {
                    lines: frame.cursor..frame.cursor,
                    parent: frame.id,
                    prev: None,
                    first_of: Items::default(),
                    syntax: Syntax::Made,
                },
            );
            frame.children.push(id);
        }
        let start = self.index.start(frame.range.start);
        let lines = start..frame.last_end.max(self.index.end(frame.range.start));
        let prefix = self.text[start..frame.range.start].to_string();
        self.note_sources.insert(
            frame.id,
            NoteSource {
                lines: lines.clone(),
                prefix,
            },
        );
        let label = match frame.props.get(keys::LABEL) {
            Some(Value::Text(l)) => l.clone(),
            _ => String::new(),
        };
        let mut props = Props::new();
        props.insert(keys::LABEL.to_string(), Value::Text(label));
        self.objects.push((
            frame.id,
            Object::Block(Block {
                kind: Kind::Note,
                parent: ObjectId(0),
                children: frame.children,
                props,
            }),
        ));
        let around = self.top();
        around.cursor = around.cursor.max(lines.end);
        around.last_end = around.last_end.max(lines.end);
    }

    fn event(&mut self, event: Event<'_>, range: Range<usize>) {
        // Plain text, where autolinks are found, runs only from one text
        // event to the next.
        if !matches!(event, Event::Text(_)) {
            self.flush_plain();
        }
        if let Some((depth, id, whole)) = &mut self.skip {
            match event {
                Event::Start(_) => *depth += 1,
                Event::End(_) if *depth == 0 => {
                    let (id, whole) = (*id, whole.clone());
                    self.skip = None;
                    self.end_kept(id, whole);
                }
                Event::End(_) => *depth -= 1,
                _ => {}
            }
            return;
        }
        match event {
            Event::Start(tag) => self.start(tag, range),
            Event::End(tag) => self.end(tag),
            Event::Text(text) => {
                if self
                    .para
                    .as_ref()
                    .is_some_and(|p| matches!(p.kind, ParaKind::Code | ParaKind::Html))
                {
                    if let Some(p) = &mut self.para {
                        p.text.push_str(&text);
                    }
                    return;
                }
                self.inline_at(&range);
                let at = self.para.as_ref().map_or(0, |p| p.chars);
                self.push(&text, Props::new());
                self.plain_text(&text, &range, at);
            }
            Event::Code(text) => {
                self.inline_at(&range);
                self.push(&text, one(keys::CODE, Value::Bool(true)));
            }
            Event::InlineHtml(html) => {
                self.inline_at(&range);
                self.push(&html, one(keys::SOURCE, Value::Text("html".into())));
            }
            Event::Html(html) => {
                if let Some(p) = &mut self.para {
                    p.text.push_str(&html);
                }
            }
            Event::FootnoteReference(label) => {
                // The paragraph it's in first, as a tight list item's,
                // which its first text opens.
                self.inline_at(&range);
                let label = fold(&label);
                let marks = self.in_note == 0
                    && self.real.contains_key(&label)
                    && !self.marked.contains(&label)
                    && self.para.as_ref().is_some_and(|p| {
                        p.images.is_empty()
                            && matches!(
                                p.kind,
                                ParaKind::Paragraph | ParaKind::Heading | ParaKind::Cell
                            )
                    });
                if marks {
                    // A note's mark, at its first reference (M3's W4).
                    let note = self.note_id(&label);
                    self.marked.insert(label);
                    if let Some(p) = &self.para {
                        self.note_marks.push((note, p.id));
                    }
                    self.push(&OBJECT.to_string(), one(keys::NOTE, Value::Ref(note)));
                } else {
                    let source = self.text[range.clone()].to_string();
                    self.push(&source, one(keys::SOURCE, Value::Text("footnote".into())));
                }
            }
            Event::InlineMath(_) | Event::DisplayMath(_) => {
                self.inline_at(&range);
                let source = self.text[range.clone()].to_string();
                self.push(&source, one(keys::SOURCE, Value::Text("math".into())));
            }
            Event::SoftBreak => {
                self.inline_at(&range);
                if self.para.as_ref().is_some_and(|p| !p.images.is_empty()) {
                    self.push(" ", Props::new());
                    return;
                }
                self.end_line(true);
                self.push(" ", Props::new());
            }
            Event::HardBreak => {
                self.inline_at(&range);
                if self.text[range.clone()].starts_with(' ')
                    && let Some(p) = &mut self.para
                {
                    p.habits.spaced_breaks = true;
                }
                if self.para.as_ref().is_some_and(|p| !p.images.is_empty()) {
                    self.push(" ", Props::new());
                    return;
                }
                self.push("\u{2028}", Props::new());
                self.end_line(false);
            }
            Event::Rule => {
                // A thematic break: a rule, a block the story holds
                // (review jy4a2tx5).
                self.block_start(&range);
                let id = self.id();
                let first_of = self.first_of(range.start);
                let parent = self.stack.last().expect("open").id;
                let rule = Object::Block(Block {
                    kind: Kind::Rule,
                    parent,
                    children: Vec::new(),
                    props: Props::new(),
                });
                self.add(
                    id,
                    rule,
                    self.index.whole(self.text, &range),
                    first_of,
                    Syntax::Rule,
                );
            }
            Event::TaskListMarker(done) => {
                if let Some(item) = self
                    .stack
                    .iter_mut()
                    .rev()
                    .find(|f| f.kind == FrameKind::Item)
                {
                    item.props.insert(keys::TASK.to_string(), Value::Bool(done));
                    if let Syntax::Item { task, .. } = &mut item.syntax {
                        *task = Some(range.clone());
                    }
                    item.cursor = item.cursor.max(after_spaces(self.text, range.end));
                }
            }
        }
    }

    /// What starting a block does to what's open: a tight item's text
    /// ends, and what's between the last block and this one is read.
    fn block_start(&mut self, range: &Range<usize>) {
        self.close_implicit();
        let at = self
            .index
            .start(range.start)
            .max(self.stack.last().expect("open").cursor);
        self.gap(at);
    }

    fn start(&mut self, tag: Tag<'_>, range: Range<usize>) {
        match tag {
            Tag::Paragraph => {
                self.block_start(&range);
                // A paragraph of its own in an item makes its list loose.
                let n = self.stack.len();
                if n >= 2
                    && self.stack[n - 1].kind == FrameKind::Item
                    && self.stack[n - 2].kind == FrameKind::List
                {
                    self.stack[n - 2].loose = true;
                }
                let style = self.body_style();
                self.open(ParaKind::Paragraph, style, range);
            }
            Tag::Heading { level, .. } => {
                self.block_start(&range);
                let style = self.heading_style(level as u8);
                let setext = !self.text[range.start..].trim_start().starts_with('#');
                self.open(ParaKind::Heading, style, range.clone());
                let underline = setext
                    .then(|| {
                        let end =
                            without_ending(self.text, self.index.whole(self.text, &range).end);
                        let last = &self.text[self.index.start(end.saturating_sub(1))..end];
                        last.trim().chars().next()
                    })
                    .flatten();
                if let Some(p) = &mut self.para {
                    p.syntax = Syntax::Heading(underline);
                }
            }
            Tag::CodeBlock(kind) => {
                self.block_start(&range);
                let style = self.code_style();
                let fence = match &kind {
                    CodeBlockKind::Fenced(_) => {
                        let rest = &self.text[range.start..];
                        let c = rest.chars().next().unwrap_or('`');
                        let n = rest.chars().take_while(|&x| x == c).count();
                        Some((c, n))
                    }
                    CodeBlockKind::Indented => None,
                };
                self.counts.fences[usize::from(matches!(fence, Some(('~', _))))] +=
                    usize::from(fence.is_some());
                self.open(ParaKind::Code, style, range);
                if let Some(p) = &mut self.para {
                    if let CodeBlockKind::Fenced(info) = kind
                        && !info.trim().is_empty()
                    {
                        p.props
                            .insert(keys::INFO.to_string(), Value::Text(info.trim().to_string()));
                    }
                    p.syntax = Syntax::Code(fence);
                }
            }
            Tag::HtmlBlock => {
                self.block_start(&range);
                let style = self.code_style();
                self.open(ParaKind::Html, style, range);
                if let Some(p) = &mut self.para {
                    p.props
                        .insert(keys::SOURCE.to_string(), Value::Text("html".into()));
                    p.syntax = Syntax::Raw;
                }
            }
            Tag::FootnoteDefinition(label)
                if self.real.get(&fold(&label)) == Some(&range.start) =>
            {
                // A note's blocks, where its mark is (M3's W4).
                self.block_start(&range);
                let note = self.note_id(&fold(&label));
                let mut props = Props::new();
                props.insert(keys::LABEL.to_string(), Value::Text(label.to_string()));
                // Its text starts after its label's colon.
                let after = self.text[range.start..]
                    .find("]:")
                    .map_or(range.start, |i| range.start + i + 2);
                self.push_frame(FrameKind::Note, range, props, Syntax::Made);
                let frame = self.top();
                frame.id = note;
                frame.cursor = after;
                frame.last_end = after;
                self.in_note += 1;
                // The ID push_frame made goes unused: IDs needn't be dense.
            }
            Tag::FootnoteDefinition(_)
            | Tag::MetadataBlock(_)
            | Tag::DefinitionList
            | Tag::DefinitionListTitle
            | Tag::DefinitionListDefinition => {
                self.block_start(&range);
                let id = self.id();
                self.skip = Some((0, id, range));
            }
            Tag::List(start) => {
                self.block_start(&range);
                let marker = item_marker(self.text, range.start);
                let c = self.text[marker.clone()].chars().last().unwrap_or('-');
                match c {
                    '-' => self.counts.bullets[0] += 1,
                    '*' => self.counts.bullets[1] += 1,
                    '+' => self.counts.bullets[2] += 1,
                    '.' => self.counts.delimiters[0] += 1,
                    _ => self.counts.delimiters[1] += 1,
                }
                let mut props = Props::new();
                if let Some(n) = start {
                    props.insert(keys::ORDERED.to_string(), Value::Bool(true));
                    if n != 1 {
                        props.insert(
                            keys::START.to_string(),
                            Value::Int(n.min(i64::MAX as u64) as i64),
                        );
                    }
                }
                self.push_frame(
                    FrameKind::List,
                    range,
                    props,
                    Syntax::List {
                        marker: c,
                        loose: false,
                        counting: true,
                    },
                );
            }
            Tag::Item => {
                self.block_start(&range);
                let marker = item_marker(self.text, range.start);
                let number = self.text[marker.clone()]
                    .trim_end_matches(['.', ')'])
                    .parse::<u64>()
                    .ok();
                if let Some(list) = self.stack.last_mut()
                    && let Some(n) = number
                {
                    list.numbers.push(n);
                }
                let rest =
                    &self.text[marker.end..without_ending(self.text, self.index.end(marker.end))];
                let spaces = rest.chars().take_while(|&c| c == ' ').count();
                let tabbed = rest[spaces..].starts_with('\t');
                // An item whose text starts on the line after its marker is
                // written with one space after it, when it's written anew;
                // one whose text is code after five or more, with one.
                let spaces = if spaces == rest.len() || spaces > 4 {
                    1
                } else {
                    spaces.max(1)
                };
                let indent = self.indent_of(marker.start).filter(|_| !tabbed);
                self.push_frame(
                    FrameKind::Item,
                    range,
                    Props::new(),
                    Syntax::Item {
                        marker: marker.clone(),
                        indent,
                        spaces,
                        task: None,
                    },
                );
                self.top().width = indent.unwrap_or(0) + marker.len() + spaces;
            }
            Tag::BlockQuote(_) => {
                self.block_start(&range);
                let gt = self.text[range.start..]
                    .find('>')
                    .map_or(range.start, |i| range.start + i);
                let after = &self.text[(gt + 1).min(self.text.len())..];
                let prefix = if after.starts_with(' ') {
                    Some("> ".to_string())
                } else if after.starts_with('\t') {
                    None
                } else {
                    Some(">".to_string())
                };
                self.push_frame(
                    FrameKind::Quote,
                    range.clone(),
                    Props::new(),
                    Syntax::Quote(prefix),
                );
            }
            Tag::Table(aligns) => {
                self.block_start(&range);
                let lines = self.index.whole(self.text, &range);
                let header = self.index.end(lines.start);
                let delimiter = header..self.index.end(header);
                let widths = padded_widths(self.text, &lines);
                self.push_frame(
                    FrameKind::Table,
                    range,
                    Props::new(),
                    Syntax::Table { delimiter, widths },
                );
                self.top().aligns = aligns;
            }
            Tag::TableHead | Tag::TableRow => {
                self.push_frame(FrameKind::Row, range, Props::new(), Syntax::Row);
            }
            Tag::TableCell => {
                let column = self.stack.last().map_or(0, |f| f.children.len());
                let table = self.stack.iter().rev().find(|f| f.kind == FrameKind::Table);
                let align = table.and_then(|t| t.aligns.get(column).copied());
                // The header row's cells, the first row's, take the sheet's
                // Table Header, as headings take theirs; the others name
                // no style, so they're in body text's.
                let header = table.is_some_and(|t| t.children.is_empty());
                let style = if header { self.table_header } else { None };
                self.open(ParaKind::Cell, style, range);
                if let Some(p) = &mut self.para {
                    let align = match align {
                        Some(Alignment::Left) => Some("start"),
                        Some(Alignment::Center) => Some("center"),
                        Some(Alignment::Right) => Some("end"),
                        _ => None,
                    };
                    if let Some(align) = align {
                        p.props
                            .insert(keys::ALIGN.to_string(), Value::Text(align.to_string()));
                    }
                }
            }
            Tag::Emphasis | Tag::Strong | Tag::Strikethrough => {
                self.inline_at(&range);
                let c = self.text[range.start..].chars().next().unwrap_or('*');
                let Some(p) = &mut self.para else { return };
                match tag {
                    Tag::Emphasis => {
                        p.marks.italic += 1;
                        p.habits.emphasis.get_or_insert(c);
                        self.counts.emphasis[usize::from(c == '_')] += 1;
                    }
                    Tag::Strong => {
                        p.marks.bold += 1;
                        p.habits.strong.get_or_insert(c);
                        self.counts.strong[usize::from(c == '_')] += 1;
                    }
                    _ => p.marks.strike += 1,
                }
            }
            Tag::Superscript | Tag::Subscript => {
                self.inline_at(&range);
            }
            Tag::Link {
                link_type,
                dest_url,
                title,
                id,
            } => {
                self.inline_at(&range);
                let url = if link_type == LinkType::Email {
                    format!("mailto:{dest_url}")
                } else {
                    dest_url.to_string()
                };
                if let Some(p) = &mut self.para {
                    if matches!(link_type, LinkType::Autolink | LinkType::Email) {
                        p.habits.angled.push(url.clone());
                    }
                    if matches!(
                        link_type,
                        LinkType::Reference | LinkType::Collapsed | LinkType::Shortcut
                    ) {
                        p.habits.references.push(Reference {
                            url: url.clone(),
                            title: title.to_string(),
                            label: id.to_string(),
                            shortcut: link_type != LinkType::Reference,
                        });
                    }
                    p.marks
                        .links
                        .push((url, title.to_string(), p.chars, range.clone()));
                }
            }
            Tag::Image {
                dest_url, title, ..
            } => {
                self.inline_at(&range);
                if let Some(p) = &mut self.para {
                    p.images.push(Image {
                        src: dest_url.to_string(),
                        title: title.to_string(),
                        alt: String::new(),
                    });
                }
            }
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Emphasis => self.mark(|m| m.italic = m.italic.saturating_sub(1)),
            TagEnd::Strong => self.mark(|m| m.bold = m.bold.saturating_sub(1)),
            TagEnd::Strikethrough => self.mark(|m| m.strike = m.strike.saturating_sub(1)),
            TagEnd::Link => {
                let Some(p) = &mut self.para else { return };
                let Some((_, _, chars, range)) = p.marks.links.pop() else {
                    return;
                };
                // A link of no text is kept as it was written.
                if p.chars == chars && p.images.is_empty() {
                    let source = self.text[range].to_string();
                    self.push(&source, one(keys::SOURCE, Value::Text("link".into())));
                }
            }
            TagEnd::Image => {
                let Some(p) = &mut self.para else { return };
                let Some(image) = p.images.pop() else { return };
                match p.images.last_mut() {
                    // A picture in a picture's description gives it its
                    // description.
                    Some(outer) => outer.alt.push_str(&image.alt),
                    None => self.picture(image),
                }
            }
            TagEnd::Paragraph
            | TagEnd::Heading(_)
            | TagEnd::CodeBlock
            | TagEnd::HtmlBlock
            | TagEnd::TableCell => self.close(),
            TagEnd::List(_)
            | TagEnd::Item
            | TagEnd::BlockQuote(_)
            | TagEnd::Table
            | TagEnd::TableHead
            | TagEnd::TableRow => self.pop_frame(),
            TagEnd::FootnoteDefinition
                if self.stack.last().is_some_and(|f| f.kind == FrameKind::Note) =>
            {
                self.pop_frame();
            }
            TagEnd::FootnoteDefinition
            | TagEnd::MetadataBlock(_)
            | TagEnd::DefinitionList
            | TagEnd::DefinitionListTitle
            | TagEnd::DefinitionListDefinition
            | TagEnd::Superscript
            | TagEnd::Subscript => {}
        }
    }

    /// Changes the marks on the text being read.
    fn mark(&mut self, change: impl FnOnce(&mut Marks)) {
        if let Some(p) = &mut self.para {
            change(&mut p.marks);
        }
    }

    /// Adds `image`, read, to the paragraph's text as a picture.
    fn picture(&mut self, image: Image) {
        let mut props = Props::new();
        props.insert(keys::PICTURE.to_string(), Value::Text(image.src.clone()));
        props.insert(
            keys::PICTURE_SRC.to_string(),
            Value::Text(image.src.clone()),
        );
        if !image.alt.is_empty() {
            props.insert(keys::PICTURE_ALT.to_string(), Value::Text(image.alt));
        }
        if !image.title.is_empty() {
            props.insert(keys::PICTURE_TITLE.to_string(), Value::Text(image.title));
        }
        // Its size goes in once it's known (`Builder::finish`): runs of the
        // same picture side by side are one run either way.
        if let Some(p) = &self.para
            && self.pictured.last() != Some(&p.id)
        {
            self.pictured.push(p.id);
        }
        // As the story holds it, a NUL read as U+FFFD (`replace_nul`).
        let link = image.src.replace('\0', "\u{fffd}");
        if self.linked.insert(link.clone()) {
            self.links.push(link);
        }
        self.push(&OBJECT.to_string(), props);
    }

    /// Ends a block kept whole, as a footnote's definition is: its text
    /// without what its containers put before its lines, a list item's
    /// marker on its first line included, so it's written afresh in them
    /// as it was.
    fn end_kept(&mut self, _id: ObjectId, range: Range<usize>) {
        let lines = self.index.whole(self.text, &range);
        // On lines a block kept before it already keeps, as a second
        // definition on the first's line: kept there.
        if lines.end <= self.stack.last().expect("open").cursor {
            return;
        }
        let depth = self.quotes;
        let source = self.text;
        let k = self.stack.len() - 1;
        let mut text: Vec<&str> = Vec::new();
        let mut at = lines.start;
        while at < lines.end {
            let end = self.index.end(at).min(lines.end);
            let stop = without_ending(source, end).max(at);
            let content = if at <= range.start && range.start <= stop {
                &source[range.start..stop]
            } else {
                match self.prefix_end(k, at) {
                    Some(p) if p <= stop => &source[p..stop],
                    // A lazy line: its quotes' marks, if any.
                    _ => strip_prefixes(&source[at..stop], depth),
                }
            };
            text.push(content.trim_end());
            if end <= at {
                break;
            }
            at = end;
        }
        // Blank lines it ends with, as a quote's `>` alone, are what's
        // between it and what follows.
        while text.len() > 1 && text.last().is_some_and(|l| l.is_empty()) {
            text.pop();
        }
        let kind = if self.text[range.start..].starts_with("[^") {
            "footnote"
        } else {
            "metadata"
        };
        self.raw(kind, text.join("\n"), lines);
    }

    /// Ends what's open at the file's end.
    fn end_file(&mut self) {
        if self.skip.is_some() {
            let (_, id, range) = self.skip.take().expect("checked");
            self.end_kept(id, range.start..self.text.len());
        }
        if self.para.is_some() {
            self.close();
        }
        while self.stack.len() > 1 {
            let end = self.text.len();
            self.top().range.end = end;
            self.pop_frame();
        }
        self.gap(self.text.len());
        let has_paragraph = self
            .objects
            .iter()
            .any(|(_, o)| matches!(o, Object::Paragraph(_)));
        if !has_paragraph {
            // A story always has a paragraph.
            let id = self.id();
            let props = self.para_props(self.body_style());
            self.objects.push((
                id,
                Object::Paragraph(Paragraph {
                    parent: ObjectId(0),
                    text: String::new(),
                    runs: Vec::new(),
                    props,
                }),
            ));
            let at = self.text.len();
            self.sources.insert(
                id,
                Source {
                    lines: at..at,
                    parent: ObjectId(0),
                    prev: self.stack[0].children.last().copied(),
                    first_of: Items::default(),
                    syntax: Syntax::Made,
                },
            );
            self.stack[0].children.push(id);
        }
    }

    /// The story read, each picture at the size `sizes` gives its link.
    fn finish(mut self, sizes: &dyn Fn(&str) -> Option<(i64, i64)>) -> Result<Built, ReadError> {
        let root = self.stack.pop().expect("the story");
        let mut objects = self.objects;
        // Each note is held by the paragraph its mark is in. One whose mark
        // went unplaced, which the reading's first look rules out, goes
        // with everything in it, rather than leave the story broken.
        let held: HashMap<ObjectId, ObjectId> = self.note_marks.iter().copied().collect();
        let mut gone: HashSet<ObjectId> = HashSet::new();
        for (id, object) in &mut objects {
            if let Object::Block(b) = object
                && b.kind == Kind::Note
            {
                match held.get(id) {
                    Some(&paragraph) => b.parent = paragraph,
                    None => {
                        gone.insert(*id);
                    }
                }
            }
        }
        if !gone.is_empty() {
            let mut queue: Vec<ObjectId> = gone.iter().copied().collect();
            while let Some(id) = queue.pop() {
                let children: Vec<ObjectId> = objects
                    .iter()
                    .filter(|(_, o)| o.parent() == Some(id))
                    .map(|(c, _)| *c)
                    .collect();
                for c in children {
                    if gone.insert(c) {
                        queue.push(c);
                    }
                }
            }
            objects.retain(|(id, _)| !gone.contains(id));
            for id in &gone {
                self.sources.remove(id);
                self.note_sources.remove(id);
            }
        }
        // And a mark whose note never came is a mark no longer.
        let notes: HashSet<ObjectId> = objects
            .iter()
            .filter(|(_, o)| matches!(o, Object::Block(b) if b.kind == Kind::Note))
            .map(|(id, _)| *id)
            .collect();
        for &(note, paragraph) in &self.note_marks {
            if notes.contains(&note) {
                continue;
            }
            if let Some((_, Object::Paragraph(p))) =
                objects.iter_mut().find(|(id, _)| *id == paragraph)
            {
                for run in &mut p.runs {
                    if doc::mark_of(&run.props) == Some(note) {
                        Arc::make_mut(&mut run.props).remove(keys::NOTE);
                    }
                }
            }
        }
        objects.extend(self.sheet.iter().cloned());
        objects.push((
            ObjectId(0),
            Object::Story(doc::Story {
                blocks: root.children,
            }),
        ));
        objects.sort_by_key(|(id, _)| *id);
        // NUL is read as U+FFFD, as CommonMark requires, so the story holds
        // what its text written afresh reads back as; the file keeps its
        // bytes for what isn't edited.
        for (_, object) in &mut objects {
            if let Object::Paragraph(p) = object {
                replace_nul(p);
            }
        }
        for id in &self.pictured {
            let Ok(k) = objects.binary_search_by_key(id, |(id, _)| *id) else {
                continue;
            };
            let Object::Paragraph(p) = &mut objects[k].1 else {
                continue;
            };
            for run in &mut p.runs {
                let size = match run.props.get(keys::PICTURE_SRC) {
                    Some(Value::Text(src)) => sizes(src),
                    _ => None,
                };
                if let Some((w, h)) = size {
                    let props = Arc::make_mut(&mut run.props);
                    props.insert(keys::PICTURE_WIDTH.to_string(), Value::Int(w));
                    props.insert(keys::PICTURE_HEIGHT.to_string(), Value::Int(h));
                }
            }
        }
        let document = Document::from_snapshot(Snapshot {
            root: ObjectId(0),
            next_id: self.next,
            objects,
        })
        .map_err(|e| ReadError::Story(e.to_string()))?;
        let c = &self.counts;
        let most = |counts: &[usize], chars: &[char], default: char| {
            let best = counts.iter().copied().max().unwrap_or(0);
            if best == 0 {
                return default;
            }
            chars[counts.iter().position(|&n| n == best).unwrap_or(0)]
        };
        let width = (c.wrapped >= 2
            && (40..=120).contains(&c.longest_wrapped)
            && c.longest_single <= c.longest_wrapped)
            .then_some(c.longest_wrapped);
        let habits = Habits {
            bullet: most(&c.bullets, &['-', '*', '+'], '-'),
            delimiter: most(&c.delimiters, &['.', ')'], '.'),
            counting: c.counting[0] <= c.counting[1],
            emphasis: most(&c.emphasis, &['*', '_'], '*'),
            strong: most(&c.strong, &['*', '_'], '*'),
            width,
            fence: most(&c.fences, &['`', '~'], '`'),
            padded: c.padded[1] >= c.padded[0],
        };
        Ok(Built {
            document,
            sources: self.sources,
            inline: self.inline,
            habits,
            definitions: self.definitions,
            notes: self.note_sources,
            labels: self.labels,
        })
    }
}

/// `p` as CommonMark reads it: each U+0000 in its text, and in what its
/// properties and its runs' hold that the file gave, as links' targets
/// and pictures' descriptions, the replacement character U+FFFD ("for
/// security reasons", as CommonMark's section 2.3 says). One character for
/// one, so its runs cover its text as they did. Its language, which front
/// matter gives, is left as it is.
fn replace_nul(p: &mut Paragraph) {
    fn replaced(props: &Props) -> Option<Props> {
        let nul = |(k, v): (&String, &Value)| {
            k != keys::LANGUAGE && matches!(v, Value::Text(t) if t.contains('\0'))
        };
        props.iter().any(nul).then(|| {
            props
                .iter()
                .map(|(k, v)| match v {
                    Value::Text(t) if k != keys::LANGUAGE => {
                        (k.clone(), Value::Text(t.replace('\0', "\u{fffd}")))
                    }
                    _ => (k.clone(), v.clone()),
                })
                .collect()
        })
    }
    if p.text.contains('\0') {
        p.text = p.text.replace('\0', "\u{fffd}");
    }
    if let Some(props) = replaced(&p.props) {
        p.props = props;
    }
    for run in &mut p.runs {
        if let Some(props) = replaced(&run.props) {
            run.props = Arc::new(props);
        }
    }
}

/// Runs covering `text` with no properties.
fn runs_of(text: &str) -> Vec<Run> {
    let n = text.chars().count() as u32;
    if n == 0 {
        Vec::new()
    } else {
        vec![Run::new(n, Props::new())]
    }
}

/// `runs` with `key` set to `value` on characters `from..to`, the runs
/// split where that starts and ends and joined where they come out the
/// same.
pub(crate) fn with_prop(runs: &[Run], from: u32, to: u32, key: &str, value: Value) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::with_capacity(runs.len() + 2);
    let mut push = |len: u32, props: Props| {
        if len == 0 {
            return;
        }
        match out.last_mut() {
            Some(last) if *last.props == props => last.len += len,
            _ => out.push(Run::new(len, props)),
        }
    };
    let mut at = 0;
    for run in runs {
        let (start, end) = (at, at + run.len);
        at = end;
        let (a, b) = (from.clamp(start, end), to.clamp(start, end));
        if a >= b {
            push(run.len, (*run.props).clone());
            continue;
        }
        push(a - start, (*run.props).clone());
        let mut marked = (*run.props).clone();
        marked.insert(key.to_string(), value.clone());
        push(b - a, marked);
        push(end - b, (*run.props).clone());
    }
    out
}

/// Properties of one key.
fn one(key: &str, value: Value) -> Props {
    Props::from([(key.to_string(), value)])
}

/// `line` without what `depth` quotes put before it: spaces, and a `>`
/// with a space after it, each.
pub(crate) fn strip_prefixes(line: &str, depth: usize) -> &str {
    let mut rest = line;
    for _ in 0..depth {
        let trimmed = rest.trim_start_matches([' ', '\t']);
        match trimmed.strip_prefix('>') {
            Some(after) => rest = after.strip_prefix(' ').unwrap_or(after),
            None => break,
        }
    }
    rest
}

/// The marker of the list item at `at`: `-`, `*` or `+`, or a number and
/// `.` or `)`.
pub(crate) fn item_marker(text: &str, at: usize) -> Range<usize> {
    let rest = &text[at..];
    let lead = rest.len() - rest.trim_start_matches(' ').len();
    let start = at + lead;
    let rest = &text[start..];
    let digits = rest.chars().take_while(char::is_ascii_digit).count();
    let end = if digits > 0 {
        start + digits + usize::from(rest[digits..].starts_with(['.', ')']))
    } else {
        start + rest.chars().next().map_or(0, char::len_utf8)
    };
    start..end
}

/// Where the text of the list item at `at` starts: after its marker and
/// the spaces after it, or the line's end.
fn item_content(text: &str, at: usize) -> usize {
    let marker = item_marker(text, at);
    after_spaces(text, marker.end)
}

/// `at` past the spaces and tabs after it, on its line.
fn after_spaces(text: &str, at: usize) -> usize {
    let rest = &text[at.min(text.len())..];
    at + (rest.len() - rest.trim_start_matches([' ', '\t']).len())
}

/// The widths of a table's columns, if its rows' pipes line up: each the
/// width of its delimiter row's cell, less the space either side.
fn padded_widths(text: &str, lines: &Range<usize>) -> Option<Vec<usize>> {
    let rows: Vec<&str> = text[lines.clone()].lines().map(str::trim_end).collect();
    if rows.len() < 2 {
        return None;
    }
    let pipes = |row: &str| -> Vec<usize> {
        let mut out = Vec::new();
        let mut escaped = false;
        for (i, c) in row.chars().enumerate() {
            if c == '|' && !escaped {
                out.push(i);
            }
            escaped = c == '\\' && !escaped;
        }
        out
    };
    let first = pipes(rows[1]);
    if first.len() < 2 || rows.iter().any(|r| pipes(r) != first) {
        return None;
    }
    Some(
        first
            .windows(2)
            .map(|w| (w[1] - w[0]).saturating_sub(3))
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn front_matter_is_found_and_gives_the_language() {
        let text = "---\ntitle: Notes\nlang: nb\n---\n# Notes\n";
        let front = front_matter(text).expect("front matter");
        assert_eq!(&text[front.clone()], "---\ntitle: Notes\nlang: nb\n---\n");
        assert_eq!(lang(&text[front]), Some("nb".to_string()));
        assert_eq!(lang("+++\nlang = \"de\"\n+++\n"), Some("de".to_string()));
        assert_eq!(front_matter("--- \nno end\n"), None);
        assert_eq!(front_matter("# Title\n---\n"), None);
    }

    /// What containers keep, the items on their lines and where their
    /// prefixes end, gives what looking along the line through every
    /// container gave (`Builder::first_of` and `Builder::indent_of` check
    /// it in unit tests): for every CommonMark example, our own files, and
    /// quotes and lists nested on a line and over lines, with lazy lines,
    /// tabs and numbers.
    #[test]
    fn what_containers_keep_is_what_looking_finds() {
        let settings = Settings {
            sheet: &[],
            language: None,
            sizes: &|_| None,
        };
        let mut texts: Vec<String> = testkit::commonmark::load()
            .expect("CommonMark's examples")
            .into_iter()
            .map(|e| e.markdown)
            .collect();
        for (_, bytes) in testkit::spec_bytes("markdown/files", "md").expect("our files") {
            texts.push(String::from_utf8(bytes).expect("UTF-8"));
        }
        texts.extend(
            [
                "- - - - deep\n",
                "> > - > - 1. deep\n  > more\n",
                "- a\n  - b\n    - c\n  - d\n- e\n",
                "1. one\n   > quoted\n   > - item\n   >   - inner\n2. two\n",
                "> - a\n>   - b\n> lazy\n> > - c\n>\t- tabbed\n",
                ">    - code or not\n>  - item\n",
                "- \t- tab after the marker\n-   - three spaces\n",
                "* > > + > deep\n  still\n",
            ]
            .map(str::to_string),
        );
        for text in texts {
            read(text.as_bytes(), &settings).unwrap_or_else(|e| panic!("{text:?}: {e}"));
        }
    }

    /// The index finds each line's start and end, and a range's whole
    /// lines, as looking along the text does, with every line ending.
    #[test]
    fn the_line_index_finds_lines_as_looking_does() {
        for text in [
            "",
            "a",
            "\n",
            "> a\n> b\n\nc",
            "one\r\ntwo\rthree\n\r\n\rfour  \n\t\n",
            "é\r\n€\n",
        ] {
            let index = LineIndex::new(text);
            for at in 0..=text.len() + 2 {
                assert_eq!(index.start(at), line_start(text, at), "{text:?} {at}");
                assert_eq!(index.end(at), line_end(text, at), "{text:?} {at}");
                for end in at..=text.len() {
                    if text.is_char_boundary(end) {
                        let range = at.min(text.len())..end;
                        assert_eq!(index.whole(text, &range), whole_lines(text, &range));
                    }
                }
            }
        }
    }

    #[test]
    fn lines_are_whole() {
        let text = "> a\n> b\n\nc";
        assert_eq!(whole_lines(text, &(2..8)), 0..8);
        assert_eq!(whole_lines(text, &(9..10)), 9..10);
        assert_eq!(item_marker("  12. x", 0), 2..5);
        assert_eq!(item_marker("- x", 0), 0..1);
        assert_eq!(item_content("-   x", 0), 4);
    }

    /// The definitions noted as they're read are the story's paragraphs
    /// that are definitions, in reading order: in the story, in quotes, in
    /// lists' items, and footnotes kept as written, as one no text refers
    /// to is, before and after other blocks. A footnote text refers to is a
    /// note.
    #[test]
    fn definitions_are_noted_in_reading_order() {
        let text = "[a]: https://a.example\n\n# Title [a] [b] [c] [^1]\n\n\
            > [b]: https://b.example\n> Quoted.\n>\n> [c]: <https://c.example> \"C\"\n\n\
            - item\n\n  [d]: /d\n- [e]: /e\n\n\
            [^1]: A footnote.\n\n\
            [^2]: Unreferenced.\n\n\
            Text [d] [e].\n\n[f]: /f\n";
        let settings = Settings {
            sheet: &[],
            language: None,
            sizes: &|_| None,
        };
        let read = read(text.as_bytes(), &settings).expect("it reads");
        let document = &read.document;
        let walked: Vec<ObjectId> = document
            .paragraphs()
            .into_iter()
            .filter(|&id| {
                document
                    .paragraph(id)
                    .is_some_and(crate::write::is_definition)
            })
            .collect();
        assert_eq!(walked.len(), 7, "{}", document.dump());
        let notes: Vec<ObjectId> = document
            .subtree(document.root())
            .into_iter()
            .filter(|&id| document.is_note(id))
            .collect();
        assert_eq!(notes.len(), 1, "{}", document.dump());
        assert_eq!(read.file.definitions, walked);
    }
}
