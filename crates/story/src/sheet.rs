//! Stylesheets as files: those that come with xWorks (`spec/styles/`) and
//! people's own, kept in their configuration folder (docs/ARCHITECTURE.md,
//! section 6).
//!
//! A file names its faces, colours, tab layouts and list definitions, the
//! named parts its styles refer to; its page style; the defaults every
//! chain of styles ends in; its paragraph and character styles, each based
//! on another of its kind by name, or on none; and what the whole document
//! shares: its default tab stops, and how quotes, code and tables look.
//! [`SheetSpec::objects`] makes it the document's own, styles and parts
//! named by ID; [`SheetSpec::of`] writes a document's back out as a file.
//!
//! A file from outside is never trusted: [`SheetSpec::parse`] checks every
//! limit and every name a style refers to, and never panics.

use std::collections::{BTreeMap, BTreeSet};

use doc::{Document, Object, ObjectId, Props, Sheet, Style, StyleKind, Value};
use serde::{Deserialize, Serialize};
use text::units::{INCH, Length, MILLIMETRE, POINT};
use text::{Align, Ligatures, TabAlign, TabStop};

use crate::{TabStopSpec, format_tabs, keys, parse_tabs};

/// A stylesheet, as a file gives it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SheetSpec {
    /// Its name, as File, New and the inspector show it: "Neutral".
    pub name: String,
    /// Its version: a sheet that comes with xWorks counts up each time it
    /// changes, so a document that copied it can be offered the change.
    pub version: u32,
    /// The faces its styles are set in: font families, by name.
    #[serde(default)]
    pub faces: Vec<FaceSpec>,
    /// Its colours, by name.
    #[serde(default)]
    pub colours: Vec<ColourSpec>,
    /// Its layouts of tab stops, by name.
    #[serde(default)]
    pub tabs: Vec<TabsSpec>,
    /// How its lists are marked and indented, by name.
    #[serde(default)]
    pub lists: Vec<ListSpec>,
    /// Its page style, in a file from before page styles chained, which
    /// held one: its role is "page". A file gives this or `pages`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page: Option<PageSpec>,
    /// Its page styles, in order: a document starts in the first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<PageSpec>,
    /// The values every chain of styles ends in. A face or a family, a
    /// size and a colour must be among them; what else isn't is off, none
    /// or nothing.
    pub defaults: StyleSpec,
    /// Its paragraph styles, the one with the role "body" the default.
    #[serde(default)]
    pub paragraph: Vec<StyleSpec>,
    /// Its character styles, among them those of the marks: "emphasis",
    /// "strong", "code", "link" and "strikethrough".
    #[serde(default)]
    pub character: Vec<StyleSpec>,
    /// Its series of notes, by name: Footnotes and Endnotes (M3's W4);
    /// none in sheets from before notes, which take the program's.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<NotesSpec>,
    /// What the whole document shares.
    pub document: DocumentSpec,
}

/// A series of notes, by a name notes refer to it by: how they're
/// numbered, where they go and how they look (project owner, 2026-10-31,
/// review 65vs1375).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NotesSpec {
    /// Its name: "Footnotes", "Endnotes".
    pub name: String,
    /// What it's for: "footnotes" or "endnotes", by which notes that name
    /// no series, and another sheet's series, match it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// How its notes are numbered: "1", "a", "A", "i", "I", or "*" for
    /// the symbols * † ‡ § ‖ #, then doubled.
    pub numbering: String,
    /// When the count starts again.
    pub restart: Restart,
    /// Where its notes go.
    pub place: NotePlace,
    /// The character style of its marks' numbers, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    /// The paragraph style of its notes' text, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    /// How long the rule above a page's notes is; none if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<Length>,
    /// The most of a page's body its notes may take, in thousandths; all
    /// of it but a line if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most: Option<u32>,
    /// The heading over its notes where they're gathered after a section
    /// or the document: "Notes".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// When a series' count of notes starts again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum Restart {
    /// Never: notes are numbered through the document.
    #[default]
    Document,
    /// At each section, a heading of level 1 and what follows it.
    Section,
    /// On each page, where the notes' marks fall.
    Page,
}

impl Restart {
    /// Its name as a note series holds it: "document", "section", "page".
    pub fn name(self) -> &'static str {
        match self {
            Restart::Document => "document",
            Restart::Section => "section",
            Restart::Page => "page",
        }
    }

    /// The restart [`Restart::name`] names.
    pub fn of(name: &str) -> Option<Restart> {
        [Restart::Document, Restart::Section, Restart::Page]
            .into_iter()
            .find(|r| r.name() == name)
    }
}

/// Where a series' notes go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum NotePlace {
    /// At the foot of the page their marks fall on: footnotes.
    #[default]
    Page,
    /// After the section their marks are in.
    Section,
    /// After the document: endnotes.
    Document,
}

impl NotePlace {
    /// Its name as a note series holds it: "page", "section", "document".
    pub fn name(self) -> &'static str {
        match self {
            NotePlace::Page => "page",
            NotePlace::Section => "section",
            NotePlace::Document => "document",
        }
    }

    /// The place [`NotePlace::name`] names.
    pub fn of(name: &str) -> Option<NotePlace> {
        [NotePlace::Page, NotePlace::Section, NotePlace::Document]
            .into_iter()
            .find(|p| p.name() == name)
    }
}

/// A face: a font family, by a name styles refer to it by.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FaceSpec {
    /// Its name: "Text", "Heading".
    pub name: String,
    /// What it's for, by which another sheet's face matches it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The font family.
    pub family: String,
}

/// A colour, by a name styles refer to it by.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ColourSpec {
    /// Its name: "Ink", "Link".
    pub name: String,
    /// What it's for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The colour, sRGB, as `#rrggbb`.
    pub colour: String,
}

/// A layout of tab stops, by a name styles refer to it by.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TabsSpec {
    /// Its name.
    pub name: String,
    /// What it's for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Its stops.
    pub stops: Vec<TabStopSpec>,
}

/// How a list is marked and indented, by a name.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ListSpec {
    /// Its name: "Bullets", "Numbers".
    pub name: String,
    /// What it's for: "bullets" for lists that aren't numbered, "numbers"
    /// for those that are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The bullets of items, by depth from the outermost, over again
    /// deeper; for a numbered list, those of lists nested in it that
    /// aren't.
    #[serde(default)]
    pub bullets: Vec<String>,
    /// How a number reads, `1` standing for it: "1." or "(1)". Empty for
    /// bullets.
    #[serde(default)]
    pub numbers: String,
    /// How far each level indents its items.
    pub indent: Length,
    /// The room between a marker and its item's text.
    pub gap: Length,
    /// Levels set apart from the rest, each with what it sets of its own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub levels: Vec<LevelSpec>,
}

/// A level of a list definition, set apart: what it sets of its own, over
/// what the definition gives every level.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LevelSpec {
    /// Which level, from 1 for the outermost lists.
    pub level: usize,
    /// "bullet", or how its items are numbered: "1", "a", "A", "i" or
    /// "I".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub marker: Option<String>,
    /// Its bullet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bullet: Option<String>,
    /// How its number reads, `1` standing for it: "(1)".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reads: Option<String>,
    /// The number its items start at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<i64>,
    /// How far it indents its items.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent: Option<Length>,
    /// The room between its markers and its items' text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<Length>,
}

/// A page style: its pages' size and margins, whether left-hand pages
/// mirror them, how they're numbered, and the page style that follows
/// it. It sets only what differs from the page style it's based on; along
/// that chain, it gives its size and margins whole.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PageSpec {
    /// Its name.
    #[serde(default = "page_name")]
    pub name: String,
    /// What it's for, by which another sheet's matches it: "page" for the
    /// pages most of a document is on, "first-page", "chapter-opening".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The page style it's based on, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub based_on: Option<String>,
    /// The page style the page after one of its pages takes, by name;
    /// itself if it's left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
    /// How its pages are numbered: "1", "i", "I", "a" or "A".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbers: Option<String>,
    /// Whether left-hand pages mirror its margins, its left the inside.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrored: Option<bool>,
    /// Its width.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<Length>,
    /// Its height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<Length>,
    /// The margin at the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<Length>,
    /// The margin at the bottom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bottom: Option<Length>,
    /// The margin at the left: the inside where it's mirrored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub left: Option<Length>,
    /// The margin at the right: the outside where it's mirrored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub right: Option<Length>,
}

fn page_name() -> String {
    "Page".to_string()
}

impl PageSpec {
    /// Its size and margins as keys and lengths, those it sets.
    fn lengths(&self) -> [(&'static str, Option<Length>); 6] {
        [
            (keys::PAGE_WIDTH, self.width),
            (keys::PAGE_HEIGHT, self.height),
            (keys::MARGIN_TOP, self.top),
            (keys::MARGIN_BOTTOM, self.bottom),
            (keys::MARGIN_LEFT, self.left),
            (keys::MARGIN_RIGHT, self.right),
        ]
    }
}

/// Whether a paragraph style's paragraphs start a page, as a file gives
/// it: the next page, the next on a side, or, over a style it's based
/// on, none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub enum PageBreakSpec {
    /// The next page.
    Page,
    /// The next right-hand page.
    Right,
    /// The next left-hand page.
    Left,
    /// No page of its own.
    Off,
}

impl PageBreakSpec {
    /// Its name as [`keys::PAGE_BREAK`] holds it.
    fn code(self) -> &'static str {
        match self {
            PageBreakSpec::Page => "page",
            PageBreakSpec::Right => "right",
            PageBreakSpec::Left => "left",
            PageBreakSpec::Off => "none",
        }
    }

    /// The one [`keys::PAGE_BREAK`]'s `code` names.
    fn of(code: &str) -> Option<PageBreakSpec> {
        [
            PageBreakSpec::Page,
            PageBreakSpec::Right,
            PageBreakSpec::Left,
            PageBreakSpec::Off,
        ]
        .into_iter()
        .find(|b| b.code() == code)
    }
}

/// A style, as a file gives it, or the defaults: each value it sets, the
/// rest left to the style it's based on. Lengths are lengths; a line
/// height is in thousandths of the largest font on the line.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct StyleSpec {
    /// Its name, which paragraphs show and another sheet's matches.
    pub name: String,
    /// What it's for, by which another sheet's style matches it: "body",
    /// "heading-1", "code".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// The style of its kind it's based on, by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub based_on: Option<String>,
    /// A face its text is set in, by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
    /// A font family its text is set in, where it names no face.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub family: Option<String>,
    /// Its text's size.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<Length>,
    /// Whether its text is bold.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bold: Option<bool>,
    /// Whether its text is italic.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub italic: Option<bool>,
    /// Its text's colour: a colour by name, or `#rrggbb`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    /// Whether its text is underlined.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub underline: Option<bool>,
    /// Whether its text is struck through.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strikethrough: Option<bool>,
    /// Which classes of ligature its text is set with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ligatures: Option<Ligatures>,
    /// How its lines are aligned.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<Align>,
    /// The space above it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before: Option<Length>,
    /// The space below it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after: Option<Length>,
    /// How tall its lines are, in thousandths of their largest font; 0 as
    /// tall as their fonts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_height: Option<u32>,
    /// Its indent from the start edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_start: Option<Length>,
    /// Its indent from the end edge.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_end: Option<Length>,
    /// How much further its first line is indented; less than none hangs
    /// it out.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_first: Option<Length>,
    /// Its tab stops: a layout of them, by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tabs: Option<String>,
    /// Its tab stops themselves, where it names no layout.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stops: Option<Vec<TabStopSpec>>,
    /// Whether it stays on the page where the next paragraph starts.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keep_with_next: Option<bool>,
    /// Its level as a heading, 1 to 6; 0 for none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading: Option<u8>,
    /// Whether its words are hyphenated; where nothing says, they are
    /// where its lines are justified.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hyphenate: Option<bool>,
    /// Whether it's a code block's: Enter breaks its lines, and it's drawn
    /// on a tint.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<bool>,
    /// Whether it's numbered, as headings are in a technical document:
    /// "1.2" for the second heading of its level after the first above it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbered: Option<bool>,
    /// Whether its paragraphs start a page, and which: as a book's
    /// chapters start on a right-hand page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_break: Option<PageBreakSpec>,
    /// The page style the page they start takes, by name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_break_style: Option<String>,
    /// The number that page takes, 1 to 9 999; 0 continues the numbers.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page_break_number: Option<u32>,
    /// How large a note's mark is, in thousandths of the size of the text
    /// it's in, 250 to 1 000: only a character style sets it, and only
    /// where a note series marks its notes' numbers in it, or in a style
    /// based on it (M3's W4; project owner, 2026-11-09, review n10tc38g).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark_size: Option<u32>,
}

/// What the whole document shares, as a file gives it.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DocumentSpec {
    /// The distance between default tab stops.
    pub tab_interval: Length,
    /// The tab stops every paragraph has besides its style's, a layout by
    /// name; none if it's left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tabs: Option<String>,
    /// How far a quote indents its blocks, its bar included.
    pub quote_indent: Length,
    /// How wide a quote's bar is.
    pub quote_bar: Length,
    /// The colour of a quote's bar: a colour by name, or `#rrggbb`.
    pub quote_colour: String,
    /// The space above and below a quote, as a table has its own: added
    /// to the space its first block has above it and its last below. None
    /// where it's left out, as in sheets from before it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_space: Option<Length>,
    /// The tint behind code.
    pub code_tint: String,
    /// How far a code block's tint reaches around its text.
    pub code_padding: Length,
    /// The space above and below a table.
    pub table_space: Length,
    /// The room around a cell's text.
    pub cell_padding: Length,
    /// The width of a table's rules above and below it, and under its
    /// header.
    pub rule: Length,
    /// The width of the rules between its rows.
    pub hairline: Length,
    /// The colour of a table's rules.
    pub rule_colour: String,
    /// The colour of the rules between its rows.
    pub hairline_colour: String,
    /// The room above and below a rule across the text, Markdown's
    /// thematic break, drawn a hairline wide in the rules' colour; the
    /// program's where it's left out, as in sheets from before rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule_space: Option<Length>,
    /// The colour drawn where a picture can't be.
    pub missing_picture: String,
}

/// Why a stylesheet file can't be used.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SheetError {
    /// It isn't a stylesheet's RON.
    #[error("it isn't a stylesheet: {0}")]
    Syntax(String),
    /// It is, but something in it doesn't hold together or is past a
    /// limit.
    #[error("{0}")]
    Invalid(String),
}

/// The most styles of each kind, and parts of each kind, a sheet may have.
pub const MOST_STYLES: usize = 512;
/// The most characters a name, a role or a family may have.
const MOST_NAME: usize = 100;
/// The longest a stylesheet file may be, in bytes.
pub const MOST_BYTES: usize = 1 << 20;

/// The most a paragraph's space above or below, or an indent, may be.
const MOST_SPACE: i64 = 10 * INCH;
/// The most a tab stop's position may be.
const MOST_TAB: i64 = 100 * INCH;

fn invalid<T>(why: impl Into<String>) -> Result<T, SheetError> {
    Err(SheetError::Invalid(why.into()))
}

/// The options stylesheet files are read and written with: `Some` may be
/// left out around a value set.
fn options() -> ron::Options {
    ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
}

/// A colour as `#rrggbb` reads, if it is one.
pub fn parse_colour(text: &str) -> Option<(u8, u8, u8)> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some((byte(0)?, byte(2)?, byte(4)?))
}

/// A colour written as `#rrggbb`.
pub fn format_colour((r, g, b): (u8, u8, u8)) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// `units` as a length in the plainest unit that holds it exactly: whole
/// inches, tenths of a millimetre, tenths of a point, or else points.
pub fn length_of(units: i64) -> Length {
    if units != 0 && units % INCH == 0 {
        Length::In((units / INCH) as f64)
    } else if units % (MILLIMETRE / 10) == 0 && units % (POINT / 10) != 0 {
        Length::Mm(units as f64 / MILLIMETRE as f64)
    } else {
        Length::Pt(units as f64 / POINT as f64)
    }
}

/// Ligatures as [`keys::LIGATURES`] holds them: the classes that are on,
/// by name, separated by spaces.
pub fn format_ligatures(l: Ligatures) -> String {
    [
        (l.standard, "standard"),
        (l.contextual, "contextual"),
        (l.discretionary, "discretionary"),
        (l.historical, "historical"),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, name)| *name)
    .collect::<Vec<_>>()
    .join(" ")
}

/// The ligatures [`format_ligatures`] wrote; classes it doesn't know are
/// left off.
pub fn parse_ligatures(text: &str) -> Ligatures {
    let on = |name: &str| text.split_whitespace().any(|w| w == name);
    Ligatures {
        standard: on("standard"),
        contextual: on("contextual"),
        discretionary: on("discretionary"),
        historical: on("historical"),
    }
}

/// Alignment as [`keys::ALIGN`] holds it.
pub fn align_name(align: Align) -> &'static str {
    match align {
        Align::Start => "start",
        Align::Center => "center",
        Align::End => "end",
        Align::Justify => "justify",
    }
}

/// The alignment [`align_name`] names.
pub fn align_of(name: &str) -> Option<Align> {
    match name {
        "start" => Some(Align::Start),
        "center" => Some(Align::Center),
        "end" => Some(Align::End),
        "justify" => Some(Align::Justify),
        _ => None,
    }
}

/// Checks a name, a role or a family: some text, not too long.
fn check_name(what: &str, name: &str) -> Result<(), SheetError> {
    let n = name.chars().count();
    if n == 0 || n > MOST_NAME || name.chars().any(char::is_control) {
        return invalid(format!(
            "{what} {name:?} must be 1 to {MOST_NAME} characters"
        ));
    }
    Ok(())
}

fn check_length(
    what: &str,
    length: Length,
    range: std::ops::RangeInclusive<i64>,
) -> Result<i64, SheetError> {
    let n = match length {
        Length::Pt(n) | Length::Mm(n) | Length::In(n) | Length::Px(n) => n,
    };
    let units = length.units();
    if !n.is_finite() || !range.contains(&units) {
        return invalid(format!("{what} is out of range"));
    }
    Ok(units)
}

/// Checks that names are unique, each a good name, and that there aren't
/// too many; returns them.
fn names<'a>(
    what: &str,
    items: impl Iterator<Item = (&'a str, Option<&'a str>)>,
) -> Result<BTreeSet<&'a str>, SheetError> {
    let mut seen = BTreeSet::new();
    let mut roles = BTreeSet::new();
    for (name, role) in items {
        check_name(what, name)?;
        if !seen.insert(name) {
            return invalid(format!("two {what}s are called {name:?}"));
        }
        if let Some(role) = role {
            check_name("a role", role)?;
            if !roles.insert(role) {
                return invalid(format!("two {what}s have the role {role:?}"));
            }
        }
        if seen.len() > MOST_STYLES {
            return invalid(format!("more than {MOST_STYLES} {what}s"));
        }
    }
    Ok(seen)
}

impl SheetSpec {
    /// The stylesheet file `text`, if it is one and holds together: every
    /// name a style refers to is there, no style is based on itself, and
    /// every value is within its limits.
    pub fn parse(text: &str) -> Result<SheetSpec, SheetError> {
        if text.len() > MOST_BYTES {
            return invalid("the file is larger than a megabyte");
        }
        let spec: SheetSpec = options()
            .from_str(text)
            .map_err(|e| SheetError::Syntax(e.to_string()))?;
        spec.check()?;
        Ok(spec)
    }

    /// The stylesheet as a file, which [`SheetSpec::parse`] reads back.
    pub fn write(&self) -> String {
        let config = ron::ser::PrettyConfig::new()
            .extensions(ron::extensions::Extensions::IMPLICIT_SOME)
            .struct_names(false);
        options().to_string_pretty(self, config).unwrap_or_default()
    }

    /// Its page styles, in order: `pages`, or the one `page` gives in a
    /// file from before they chained, whose role, if it says none, is
    /// "page".
    pub fn page_specs(&self) -> Vec<PageSpec> {
        match &self.page {
            Some(page) if self.pages.is_empty() => vec![PageSpec {
                role: page.role.clone().or_else(|| Some("page".to_string())),
                ..page.clone()
            }],
            _ => self.pages.clone(),
        }
    }

    /// Checks everything [`SheetSpec::parse`] promises.
    pub fn check(&self) -> Result<(), SheetError> {
        check_name("the stylesheet's name", &self.name)?;
        if self.version == 0 {
            return invalid("the version must be 1 or more");
        }
        let faces = names(
            "face",
            self.faces.iter().map(|f| (&*f.name, f.role.as_deref())),
        )?;
        for face in &self.faces {
            check_name("a family", &face.family)?;
        }
        let colours = names(
            "colour",
            self.colours.iter().map(|c| (&*c.name, c.role.as_deref())),
        )?;
        for colour in &self.colours {
            if colour.name.starts_with('#') {
                return invalid(format!(
                    "a colour's name can't start with #: {:?}",
                    colour.name
                ));
            }
            if parse_colour(&colour.colour).is_none() {
                return invalid(format!("{:?} isn't a colour", colour.colour));
            }
        }
        let tabs = names(
            "tab layout",
            self.tabs.iter().map(|t| (&*t.name, t.role.as_deref())),
        )?;
        for layout in &self.tabs {
            check_stops(&layout.stops)?;
        }
        names(
            "list",
            self.lists.iter().map(|l| (&*l.name, l.role.as_deref())),
        )?;
        for list in &self.lists {
            if list.bullets.len() > 8
                || list.bullets.iter().any(|b| {
                    b.is_empty() || b.chars().count() > 8 || b.chars().any(char::is_whitespace)
                })
            {
                return invalid(format!(
                    "{:?}'s bullets must be 8 at most, each a few characters",
                    list.name
                ));
            }
            if list.numbers.chars().count() > 16
                || (!list.numbers.is_empty() && !list.numbers.contains('1'))
            {
                return invalid(format!(
                    "{:?}'s numbers must hold a 1 for the number",
                    list.name
                ));
            }
            check_length("a list's indent", list.indent, 0..=INCH * 4)?;
            check_length("a list's gap", list.gap, 0..=INCH * 2)?;
            let mut seen = BTreeSet::new();
            for level in &list.levels {
                if !(1..=keys::LEVELS).contains(&level.level) || !seen.insert(level.level) {
                    return invalid(format!(
                        "{:?}'s levels must be 1 to {}, each once",
                        list.name,
                        keys::LEVELS
                    ));
                }
                if level
                    .marker
                    .as_deref()
                    .is_some_and(|m| crate::Numbering::of(m).is_none())
                {
                    return invalid(format!(
                        "{:?}'s level {} marker must be \"bullet\", \"1\", \"a\", \"A\", \"i\" or \"I\"",
                        list.name, level.level
                    ));
                }
                if level
                    .bullet
                    .as_deref()
                    .is_some_and(|b| !crate::styles::valid_bullet(b))
                    || level
                        .reads
                        .as_deref()
                        .is_some_and(|r| !crate::styles::valid_reads(r))
                    || level
                        .start
                        .is_some_and(|s| !(0..=crate::styles::MOST_START).contains(&s))
                {
                    return invalid(format!(
                        "{:?}'s level {} must have a bullet of a few characters, a number \
                         that reads with a 1 for it, and a start from 0 to {}",
                        list.name,
                        level.level,
                        crate::styles::MOST_START
                    ));
                }
                for length in [level.indent, level.gap].into_iter().flatten() {
                    check_length("a list level's indent or gap", length, 0..=INCH)?;
                }
            }
        }
        let pages = self.page_specs();
        if pages.is_empty() || (self.page.is_some() && !self.pages.is_empty()) {
            return invalid("a stylesheet gives its page styles as pages, or one as page");
        }
        let page_names = names(
            "page style",
            pages.iter().map(|p| (&*p.name, p.role.as_deref())),
        )?;
        for page in &pages {
            for (what, name) in [("based on", &page.based_on), ("followed by", &page.next)] {
                if let Some(name) = name
                    && !page_names.contains(name.as_str())
                {
                    return invalid(format!(
                        "{:?} is {what} {name:?}, which isn't a page style",
                        page.name
                    ));
                }
            }
            if let Some(numbers) = &page.numbers
                && !crate::Numbering::of(numbers).is_some_and(|n| n != crate::Numbering::Bullet)
            {
                return invalid(format!(
                    "{:?}'s numbers must be \"1\", \"i\", \"I\", \"a\" or \"A\"",
                    page.name
                ));
            }
            // Its size and margins, along its chain.
            let mut values: [Option<Length>; 6] = [None; 6];
            let mut at = Some(page);
            let mut steps = 0;
            while let Some(p) = at {
                steps += 1;
                if steps > pages.len() {
                    return invalid(format!("{:?} is based on itself", page.name));
                }
                for (value, (_, set)) in values.iter_mut().zip(p.lengths()) {
                    *value = value.or(set);
                }
                at = p
                    .based_on
                    .as_deref()
                    .and_then(|b| pages.iter().find(|q| q.name == b));
            }
            let [
                Some(width),
                Some(height),
                Some(top),
                Some(bottom),
                Some(left),
                Some(right),
            ] = values
            else {
                return invalid(format!(
                    "{:?} must give, or take from a page style it's based on, a width, a \
                     height and four margins",
                    page.name
                ));
            };
            let size = 10 * MILLIMETRE..=2000 * MILLIMETRE;
            let width = check_length("a page's width", width, size.clone())?;
            let height = check_length("a page's height", height, size)?;
            let top = check_length("the top margin", top, 0..=height / 2)?;
            let bottom = check_length("the bottom margin", bottom, 0..=height / 2)?;
            let left = check_length("the left margin", left, 0..=width / 2)?;
            let right = check_length("the right margin", right, 0..=width / 2)?;
            if top + bottom >= height || left + right >= width {
                return invalid(format!(
                    "{:?}'s margins leave no room on the page",
                    page.name
                ));
            }
        }
        let refs = Names {
            faces: &faces,
            colours: &colours,
            tabs: &tabs,
            pages: &page_names,
        };
        refs.check_style(&self.defaults)?;
        if self.defaults.face.is_none() && self.defaults.family.is_none() {
            return invalid("the defaults must name a face or a family");
        }
        if self.defaults.size.is_none() || self.defaults.colour.is_none() {
            return invalid("the defaults must give a size and a colour");
        }
        // Only a mark is sized by its text (review n10tc38g).
        if let Some(s) = self
            .paragraph
            .iter()
            .chain([&self.defaults])
            .find(|s| s.mark_size.is_some())
        {
            return invalid(format!(
                "{:?} sizes notes' marks, which only a character style does",
                s.name
            ));
        }
        for (what, styles) in [
            ("paragraph style", &self.paragraph),
            ("character style", &self.character),
        ] {
            let all = names(what, styles.iter().map(|s| (&*s.name, s.role.as_deref())))?;
            for style in styles {
                refs.check_style(style)?;
                if let Some(base) = &style.based_on
                    && !all.contains(base.as_str())
                {
                    return invalid(format!(
                        "{:?} is based on {base:?}, which isn't a {what}",
                        style.name
                    ));
                }
            }
            // No chain comes back on itself.
            for style in styles {
                let mut at = style.based_on.as_deref();
                let mut steps = 0;
                while let Some(base) = at {
                    steps += 1;
                    if steps > styles.len() {
                        return invalid(format!("{:?} is based on itself", style.name));
                    }
                    at = styles
                        .iter()
                        .find(|s| s.name == base)
                        .and_then(|s| s.based_on.as_deref());
                }
            }
        }
        // Note series: each its numbering, and the styles it names there.
        names(
            "note series",
            self.notes.iter().map(|n| (&*n.name, n.role.as_deref())),
        )?;
        for series in &self.notes {
            if crate::NoteNumbering::of(&series.numbering).is_none() {
                return invalid(format!(
                    "{:?} must number its notes \"1\", \"a\", \"A\", \"i\", \"I\" or \"*\"",
                    series.name
                ));
            }
            for (name, styles, what) in [
                (&series.reference, &self.character, "character style"),
                (&series.text, &self.paragraph, "paragraph style"),
            ] {
                if let Some(name) = name
                    && !styles.iter().any(|s| s.name == *name)
                {
                    return invalid(format!(
                        "{:?} names {name:?}, which isn't a {what}",
                        series.name
                    ));
                }
            }
            if let Some(separator) = series.separator {
                check_length("a separator", separator, 0..=2000 * MILLIMETRE)?;
            }
            if series.most.is_some_and(|m| m > 1000) {
                return invalid("the most of a page notes may take is at most 1000 thousandths");
            }
            if let Some(title) = &series.title {
                check_name("a note series' title", title)?;
            }
        }
        let d = &self.document;
        check_length("the tab interval", d.tab_interval, MILLIMETRE..=MOST_TAB)?;
        if let Some(t) = &d.tabs
            && !tabs.contains(t.as_str())
        {
            return invalid(format!(
                "the document's tab stops name {t:?}, which isn't a layout"
            ));
        }
        for (what, length) in [
            ("a quote's indent", d.quote_indent),
            ("a quote's bar", d.quote_bar),
            ("code's padding", d.code_padding),
            ("a table's space", d.table_space),
            ("a cell's padding", d.cell_padding),
            ("a rule", d.rule),
            ("a hairline", d.hairline),
        ] {
            check_length(what, length, 0..=INCH)?;
        }
        if let Some(space) = d.rule_space {
            check_length("a rule's space", space, 0..=INCH)?;
        }
        if let Some(space) = d.quote_space {
            check_length("a quote's space", space, 0..=INCH)?;
        }
        for colour in [
            &d.quote_colour,
            &d.code_tint,
            &d.rule_colour,
            &d.hairline_colour,
            &d.missing_picture,
        ] {
            refs.check_colour(colour)?;
        }
        Ok(())
    }
}

/// Checks tab stops: in order, within limits.
fn check_stops(stops: &[TabStopSpec]) -> Result<(), SheetError> {
    if stops.len() > 64 {
        return invalid("more than 64 tab stops");
    }
    for stop in stops {
        check_length("a tab stop", stop.at, 0..=MOST_TAB)?;
        if let TabAlign::Decimal(c) = stop.align
            && c.is_control()
        {
            return invalid("a decimal tab stop on a control character");
        }
        if stop.leader.is_some_and(|c| !crate::valid_leader(c)) {
            return invalid("a tab stop's leader must be a character that shows");
        }
    }
    Ok(())
}

/// The names of a sheet's parts and page styles, which its styles refer
/// to.
struct Names<'a> {
    faces: &'a BTreeSet<&'a str>,
    colours: &'a BTreeSet<&'a str>,
    tabs: &'a BTreeSet<&'a str>,
    pages: &'a BTreeSet<&'a str>,
}

impl Names<'_> {
    fn check_colour(&self, colour: &str) -> Result<(), SheetError> {
        if parse_colour(colour).is_none() && !self.colours.contains(colour) {
            return invalid(format!("{colour:?} isn't a colour, nor the name of one"));
        }
        Ok(())
    }

    fn check_style(&self, s: &StyleSpec) -> Result<(), SheetError> {
        if let Some(face) = &s.face
            && !self.faces.contains(face.as_str())
        {
            return invalid(format!(
                "{:?} names the face {face:?}, which isn't there",
                s.name
            ));
        }
        if let Some(family) = &s.family {
            check_name("a family", family)?;
        }
        if let Some(colour) = &s.colour {
            self.check_colour(colour)?;
        }
        if let Some(tabs) = &s.tabs
            && !self.tabs.contains(tabs.as_str())
        {
            return invalid(format!(
                "{:?} names the tab layout {tabs:?}, which isn't there",
                s.name
            ));
        }
        if let Some(stops) = &s.stops {
            check_stops(stops)?;
        }
        if let Some(size) = s.size {
            check_length("a size", size, POINT..=1000 * POINT)?;
        }
        for (what, length) in [
            ("space above", s.space_before),
            ("space below", s.space_after),
        ] {
            if let Some(length) = length {
                check_length(what, length, 0..=MOST_SPACE)?;
            }
        }
        for length in [s.indent_start, s.indent_end, s.indent_first]
            .into_iter()
            .flatten()
        {
            check_length("an indent", length, -MOST_SPACE..=MOST_SPACE)?;
        }
        if let Some(h) = s.line_height
            && h != 0
            && !(250..=10_000).contains(&h)
        {
            return invalid("a line height must be from 250 to 10 000 thousandths, or 0");
        }
        let sizes = crate::styles::MARK_SIZES;
        if s.mark_size.is_some_and(|m| !sizes.contains(&i64::from(m))) {
            return invalid(format!(
                "a mark's size must be from {} to {} thousandths of its text's",
                sizes.start(),
                sizes.end()
            ));
        }
        if s.heading.is_some_and(|h| h > 6) {
            return invalid("a heading's level must be 1 to 6, or 0");
        }
        if let Some(page) = &s.page_break_style
            && !self.pages.contains(page.as_str())
        {
            return invalid(format!(
                "{:?} starts pages in {page:?}, which isn't a page style",
                s.name
            ));
        }
        if s.page_break_number
            .is_some_and(|n| i64::from(n) > crate::styles::MOST_PAGE_NUMBER)
        {
            return invalid(format!(
                "{:?}'s pages restart at a number from 1 to {}, or 0",
                s.name,
                crate::styles::MOST_PAGE_NUMBER
            ));
        }
        Ok(())
    }
}

/// What a stylesheet's objects are made from: IDs by name, kind by kind.
struct Ids {
    faces: BTreeMap<String, ObjectId>,
    colours: BTreeMap<String, ObjectId>,
    tabs: BTreeMap<String, ObjectId>,
    pages: BTreeMap<String, ObjectId>,
}

impl Ids {
    fn colour(&self, colour: &str) -> Value {
        match self.colours.get(colour) {
            Some(&id) => Value::Ref(id),
            None => Value::Text(colour.to_string()),
        }
    }

    /// A style's values as properties.
    fn values(&self, s: &StyleSpec) -> Props {
        let mut props = Props::new();
        let mut put = |key: &str, value: Value| {
            props.insert(key.to_string(), value);
        };
        if let Some(face) = s.face.as_ref().and_then(|f| self.faces.get(f)) {
            put(keys::FONT, Value::Ref(*face));
        } else if let Some(family) = &s.family {
            put(keys::FONT, Value::Text(family.clone()));
        }
        if let Some(size) = s.size {
            put(keys::SIZE, Value::Int(size.units()));
        }
        for (key, on) in [
            (keys::BOLD, s.bold),
            (keys::ITALIC, s.italic),
            (keys::UNDERLINE, s.underline),
            (keys::STRIKETHROUGH, s.strikethrough),
            (keys::KEEP_WITH_NEXT, s.keep_with_next),
            (keys::HYPHENATE, s.hyphenate),
            (keys::CODE, s.code),
            (keys::NUMBERED, s.numbered),
        ] {
            if let Some(on) = on {
                put(key, Value::Bool(on));
            }
        }
        if let Some(colour) = &s.colour {
            put(keys::COLOR, self.colour(colour));
        }
        if let Some(l) = s.ligatures {
            put(keys::LIGATURES, Value::Text(format_ligatures(l)));
        }
        if let Some(align) = s.align {
            put(keys::ALIGN, Value::Text(align_name(align).to_string()));
        }
        for (key, length) in [
            (keys::SPACE_BEFORE, s.space_before),
            (keys::SPACE_AFTER, s.space_after),
            (keys::INDENT_START, s.indent_start),
            (keys::INDENT_END, s.indent_end),
            (keys::INDENT_FIRST, s.indent_first),
        ] {
            if let Some(length) = length {
                put(key, Value::Int(length.units()));
            }
        }
        if let Some(h) = s.line_height {
            put(keys::LINE_HEIGHT, Value::Int(i64::from(h)));
        }
        if let Some(m) = s.mark_size {
            put(keys::MARK_SIZE, Value::Int(i64::from(m)));
        }
        if let Some(tabs) = s.tabs.as_ref().and_then(|t| self.tabs.get(t)) {
            put(keys::TABS, Value::Ref(*tabs));
        } else if let Some(stops) = &s.stops {
            put(keys::TABS, Value::Text(format_tabs(&stops_of(stops))));
        }
        if let Some(h) = s.heading {
            put(keys::HEADING, Value::Int(i64::from(h)));
        }
        if let Some(b) = s.page_break {
            put(keys::PAGE_BREAK, Value::Text(b.code().to_string()));
        }
        if let Some(page) = s.page_break_style.as_ref().and_then(|p| self.pages.get(p)) {
            put(keys::PAGE_BREAK_STYLE, Value::Ref(*page));
        }
        if let Some(n) = s.page_break_number {
            put(keys::PAGE_BREAK_NUMBER, Value::Int(i64::from(n)));
        }
        props
    }
}

/// The values a stylesheet's defaults take where its file leaves them
/// out: off, none or nothing.
fn zeros() -> Vec<(&'static str, Value)> {
    let off = |key| (key, Value::Bool(false));
    let none = |key| (key, Value::Int(0));
    vec![
        off(keys::BOLD),
        off(keys::ITALIC),
        off(keys::UNDERLINE),
        off(keys::STRIKETHROUGH),
        off(keys::KEEP_WITH_NEXT),
        off(keys::CODE),
        off(keys::NUMBERED),
        (
            keys::ALIGN,
            Value::Text(align_name(Align::Start).to_string()),
        ),
        none(keys::SPACE_BEFORE),
        none(keys::SPACE_AFTER),
        none(keys::LINE_HEIGHT),
        none(keys::INDENT_START),
        none(keys::INDENT_END),
        none(keys::INDENT_FIRST),
        none(keys::HEADING),
        (keys::TABS, Value::Text(String::new())),
        (
            keys::LIGATURES,
            Value::Text(format_ligatures(Ligatures::default())),
        ),
    ]
}

fn stops_of(stops: &[TabStopSpec]) -> Vec<TabStop> {
    stops
        .iter()
        .map(|s| TabStop {
            position: s.at.units(),
            align: s.align,
            leader: s.leader,
        })
        .collect()
}

/// A part's or a style's identity: its name, and its role if it has one.
fn identity(name: &str, role: Option<&str>) -> Props {
    let mut props = Props::new();
    props.insert(keys::NAME.to_string(), Value::Text(name.to_string()));
    if let Some(role) = role {
        props.insert(keys::ROLE.to_string(), Value::Text(role.to_string()));
    }
    props
}

impl SheetSpec {
    /// The stylesheet as a document's objects, the sheet itself first at
    /// `first`, then its parts, its page style, and its paragraph and
    /// character styles, at the IDs after it, in order. It records the
    /// sheet's name and version, which it came from. The spec must hold
    /// together ([`SheetSpec::check`]); names it doesn't know are left
    /// out.
    pub fn objects(&self, first: u64) -> Vec<(ObjectId, Object)> {
        let sheet = ObjectId(first);
        let mut next = first + 1;
        let mut id = || {
            let id = ObjectId(next);
            next += 1;
            id
        };
        let mut styles: Vec<(ObjectId, Style)> = Vec::new();
        let mut part = |kind: StyleKind, props: Props, id: ObjectId| {
            styles.push((
                id,
                Style {
                    sheet,
                    kind,
                    base: None,
                    props,
                },
            ));
            id
        };
        let mut ids = Ids {
            faces: BTreeMap::new(),
            colours: BTreeMap::new(),
            tabs: BTreeMap::new(),
            pages: BTreeMap::new(),
        };
        for face in &self.faces {
            let mut props = identity(&face.name, face.role.as_deref());
            props.insert(keys::FAMILY.to_string(), Value::Text(face.family.clone()));
            let made = part(StyleKind::Face, props, id());
            ids.faces.insert(face.name.clone(), made);
        }
        for colour in &self.colours {
            let mut props = identity(&colour.name, colour.role.as_deref());
            let rgb = parse_colour(&colour.colour).unwrap_or_default();
            props.insert(keys::COLOR.to_string(), Value::Text(format_colour(rgb)));
            let made = part(StyleKind::Colour, props, id());
            ids.colours.insert(colour.name.clone(), made);
        }
        for layout in &self.tabs {
            let mut props = identity(&layout.name, layout.role.as_deref());
            props.insert(
                keys::TABS.to_string(),
                Value::Text(format_tabs(&stops_of(&layout.stops))),
            );
            let made = part(StyleKind::Tabs, props, id());
            ids.tabs.insert(layout.name.clone(), made);
        }
        for list in &self.lists {
            let mut props = identity(&list.name, list.role.as_deref());
            props.insert(
                keys::BULLETS.to_string(),
                Value::Text(list.bullets.join(" ")),
            );
            props.insert(keys::NUMBERS.to_string(), Value::Text(list.numbers.clone()));
            props.insert(
                keys::LIST_INDENT.to_string(),
                Value::Int(list.indent.units()),
            );
            props.insert(keys::MARKER_GAP.to_string(), Value::Int(list.gap.units()));
            for level in &list.levels {
                let k = level.level;
                let mut put = |what: &str, value: Option<Value>| {
                    if let Some(value) = value {
                        props.insert(keys::level(k, what), value);
                    }
                };
                put(keys::LEVEL_MARKER, level.marker.clone().map(Value::Text));
                put(keys::LEVEL_BULLET, level.bullet.clone().map(Value::Text));
                put(keys::LEVEL_READS, level.reads.clone().map(Value::Text));
                put(keys::LEVEL_START, level.start.map(Value::Int));
                put(
                    keys::LEVEL_INDENT,
                    level.indent.map(|l| Value::Int(l.units())),
                );
                put(keys::LEVEL_GAP, level.gap.map(|l| Value::Int(l.units())));
            }
            part(StyleKind::List, props, id());
        }
        // Page styles: IDs first, so bases and those that follow can be
        // further on.
        let pages = self.page_specs();
        for page in &pages {
            let at = id();
            ids.pages.insert(page.name.clone(), at);
        }
        for page in &pages {
            let mut props = identity(&page.name, page.role.as_deref());
            for (key, length) in page.lengths() {
                if let Some(length) = length {
                    props.insert(key.to_string(), Value::Int(length.units()));
                }
            }
            if let Some(numbers) = &page.numbers {
                props.insert(keys::PAGE_NUMBERS.to_string(), Value::Text(numbers.clone()));
            }
            if let Some(mirrored) = page.mirrored {
                props.insert(keys::MIRRORED.to_string(), Value::Bool(mirrored));
            }
            if let Some(next) = page.next.as_ref().and_then(|n| ids.pages.get(n)) {
                props.insert(keys::NEXT_PAGE.to_string(), Value::Ref(*next));
            }
            let at = ids.pages[&page.name];
            let base = page
                .based_on
                .as_ref()
                .and_then(|b| ids.pages.get(b))
                .copied();
            styles.push((
                at,
                Style {
                    sheet,
                    kind: StyleKind::Page,
                    base,
                    props,
                },
            ));
        }
        // Styles: IDs first, so bases can name styles further on.
        let kinds = [
            (StyleKind::Paragraph, &self.paragraph),
            (StyleKind::Character, &self.character),
        ];
        let mut by_name: BTreeMap<(StyleKind, &str), ObjectId> = BTreeMap::new();
        let mut made = Vec::new();
        for (kind, specs) in kinds {
            for s in specs {
                let at = id();
                by_name.insert((kind, s.name.as_str()), at);
                made.push((at, kind, s));
            }
        }
        for (at, kind, s) in made {
            let mut props = identity(&s.name, s.role.as_deref());
            props.extend(ids.values(s));
            let base = s
                .based_on
                .as_deref()
                .and_then(|b| by_name.get(&(kind, b)).copied());
            styles.push((
                at,
                Style {
                    sheet,
                    kind,
                    base,
                    props,
                },
            ));
        }
        // Note series, after the styles they name.
        for series in &self.notes {
            let mut props = identity(&series.name, series.role.as_deref());
            let mut put = |key: &str, value: Value| {
                props.insert(key.to_string(), value);
            };
            put(keys::NUMBERING, Value::Text(series.numbering.clone()));
            put(
                keys::RESTART,
                Value::Text(series.restart.name().to_string()),
            );
            put(
                keys::NOTE_PLACE,
                Value::Text(series.place.name().to_string()),
            );
            for (key, kind, name) in [
                (
                    keys::REFERENCE_STYLE,
                    StyleKind::Character,
                    &series.reference,
                ),
                (keys::TEXT_STYLE, StyleKind::Paragraph, &series.text),
            ] {
                if let Some(id) = name
                    .as_deref()
                    .and_then(|n| by_name.get(&(kind, n)).copied())
                {
                    put(key, Value::Ref(id));
                }
            }
            if let Some(separator) = series.separator {
                put(keys::SEPARATOR, Value::Int(separator.units()));
            }
            if let Some(most) = series.most {
                put(keys::MOST, Value::Int(i64::from(most)));
            }
            if let Some(title) = &series.title {
                put(keys::TITLE, Value::Text(title.clone()));
            }
            styles.push((
                id(),
                Style {
                    sheet,
                    kind: StyleKind::Notes,
                    base: None,
                    props,
                },
            ));
        }
        // The sheet: its defaults, complete, so every chain ends in a value
        // and says it does; where it came from; and what the document
        // shares. A value the file leaves out of its defaults is off, none
        // or nothing; hyphenation alone is left to the alignment.
        let mut props = ids.values(&self.defaults);
        props.remove(keys::NAME);
        for (key, zero) in zeros() {
            props.entry(key.to_string()).or_insert(zero);
        }
        props.insert(keys::ORIGIN.to_string(), Value::Text(self.name.clone()));
        props.insert(
            keys::ORIGIN_VERSION.to_string(),
            Value::Int(i64::from(self.version)),
        );
        let d = &self.document;
        if let Some(tabs) = d.tabs.as_ref().and_then(|t| ids.tabs.get(t)) {
            props.insert(keys::DOCUMENT_TABS.to_string(), Value::Ref(*tabs));
        }
        for (key, length) in [
            (keys::TAB_INTERVAL, d.tab_interval),
            (keys::QUOTE_INDENT, d.quote_indent),
            (keys::QUOTE_BAR, d.quote_bar),
            (keys::CODE_PADDING, d.code_padding),
            (keys::TABLE_SPACE, d.table_space),
            (keys::CELL_PADDING, d.cell_padding),
            (keys::RULE, d.rule),
            (keys::HAIRLINE, d.hairline),
        ] {
            props.insert(key.to_string(), Value::Int(length.units()));
        }
        if let Some(space) = d.rule_space {
            props.insert(keys::RULE_SPACE.to_string(), Value::Int(space.units()));
        }
        if let Some(space) = d.quote_space {
            props.insert(keys::QUOTE_SPACE.to_string(), Value::Int(space.units()));
        }
        for (key, colour) in [
            (keys::QUOTE_COLOR, &d.quote_colour),
            (keys::CODE_TINT, &d.code_tint),
            (keys::RULE_COLOR, &d.rule_colour),
            (keys::HAIRLINE_COLOR, &d.hairline_colour),
            (keys::MISSING_PICTURE, &d.missing_picture),
        ] {
            props.insert(key.to_string(), ids.colour(colour));
        }
        let mut out = vec![(
            sheet,
            Object::Sheet(Sheet {
                styles: styles.iter().map(|(id, _)| *id).collect(),
                props,
            }),
        )];
        out.extend(styles.into_iter().map(|(id, s)| (id, Object::Style(s))));
        out
    }

    /// The stylesheet `document` holds, as a file would give it, if it has
    /// one: to keep as one's own. Values that don't read as a file writes
    /// them are left out, and a part whose name another of its kind has
    /// already is left out too.
    pub fn of(document: &Document) -> Option<SheetSpec> {
        let sheet = document.stylesheet()?;
        let name_of = |id: ObjectId| -> Option<String> {
            match document.style(id)?.props.get(keys::NAME) {
                Some(Value::Text(name)) => Some(name.clone()),
                _ => None,
            }
        };
        let text = |props: &Props, key: &str| match props.get(key) {
            Some(Value::Text(t)) => Some(t.clone()),
            _ => None,
        };
        let int = |props: &Props, key: &str| match props.get(key) {
            Some(Value::Int(n)) => Some(*n),
            _ => None,
        };
        let role = |props: &Props| text(props, keys::ROLE);
        // Its page styles, every one that gives its page whole along its
        // chain, each once by name, with what refers to one left out
        // taken as unset; there must be one.
        let mut page_names: BTreeMap<ObjectId, String> = BTreeMap::new();
        for &id in &sheet.styles {
            if document
                .style(id)
                .is_some_and(|s| s.kind == StyleKind::Page)
                && crate::styles::page_style(document, id).is_some()
                && let Some(name) = name_of(id)
                && !page_names.values().any(|n| *n == name)
            {
                page_names.insert(id, name);
            }
        }
        let pages: Vec<PageSpec> = sheet
            .styles
            .iter()
            .filter_map(|&id| {
                let name = page_names.get(&id)?.clone();
                let props = &document.style(id)?.props;
                let named = |key: &str| match props.get(key) {
                    Some(Value::Ref(r)) => page_names.get(r).cloned(),
                    _ => None,
                };
                let get = |key: &str| {
                    int(props, key)
                        .filter(|n| crate::styles::valid(key)(&Value::Int(*n)))
                        .map(length_of)
                };
                Some(PageSpec {
                    name,
                    role: role(props),
                    based_on: document
                        .style(id)?
                        .base
                        .and_then(|b| page_names.get(&b).cloned()),
                    next: named(keys::NEXT_PAGE),
                    numbers: text(props, keys::PAGE_NUMBERS).filter(|n| {
                        crate::styles::valid(keys::PAGE_NUMBERS)(&Value::Text(n.clone()))
                    }),
                    mirrored: match props.get(keys::MIRRORED) {
                        Some(Value::Bool(b)) => Some(*b),
                        _ => None,
                    },
                    width: get(keys::PAGE_WIDTH),
                    height: get(keys::PAGE_HEIGHT),
                    top: get(keys::MARGIN_TOP),
                    bottom: get(keys::MARGIN_BOTTOM),
                    left: get(keys::MARGIN_LEFT),
                    right: get(keys::MARGIN_RIGHT),
                })
            })
            .collect();
        if pages.is_empty() {
            return None;
        }
        let colour = |key: &str| -> String {
            match sheet.props.get(key) {
                Some(Value::Ref(id)) => name_of(*id).unwrap_or_default(),
                Some(Value::Text(t)) => t.clone(),
                _ => String::new(),
            }
        };
        let length = |key: &str| int(&sheet.props, key).map(length_of);
        let document_spec = DocumentSpec {
            tab_interval: length(keys::TAB_INTERVAL)?,
            tabs: match sheet.props.get(keys::DOCUMENT_TABS) {
                Some(Value::Ref(id)) => name_of(*id),
                _ => None,
            },
            quote_indent: length(keys::QUOTE_INDENT)?,
            quote_bar: length(keys::QUOTE_BAR)?,
            quote_colour: colour(keys::QUOTE_COLOR),
            quote_space: int(&sheet.props, keys::QUOTE_SPACE).map(length_of),
            code_tint: colour(keys::CODE_TINT),
            code_padding: length(keys::CODE_PADDING)?,
            table_space: length(keys::TABLE_SPACE)?,
            cell_padding: length(keys::CELL_PADDING)?,
            rule: length(keys::RULE)?,
            hairline: length(keys::HAIRLINE)?,
            rule_colour: colour(keys::RULE_COLOR),
            hairline_colour: colour(keys::HAIRLINE_COLOR),
            rule_space: int(&sheet.props, keys::RULE_SPACE).map(length_of),
            missing_picture: colour(keys::MISSING_PICTURE),
        };
        let mut spec = SheetSpec {
            name: text(&sheet.props, keys::ORIGIN).unwrap_or_else(|| "Untitled".to_string()),
            version: int(&sheet.props, keys::ORIGIN_VERSION)
                .and_then(|v| u32::try_from(v).ok())
                .filter(|&v| v > 0)
                .unwrap_or(1),
            faces: Vec::new(),
            colours: Vec::new(),
            tabs: Vec::new(),
            lists: Vec::new(),
            page: None,
            pages,
            defaults: StyleSpec {
                mark_size: None,
                ..spec_values(document, &sheet.props)
            },
            paragraph: Vec::new(),
            character: Vec::new(),
            notes: Vec::new(),
            document: document_spec,
        };
        let mut seen: BTreeSet<(StyleKind, String)> = BTreeSet::new();
        for &id in &sheet.styles {
            let Some(style) = document.style(id) else {
                continue;
            };
            let Some(name) = name_of(id) else {
                continue;
            };
            if !seen.insert((style.kind, name.clone())) {
                continue;
            }
            let props = &style.props;
            match style.kind {
                StyleKind::Face => {
                    if let Some(family) = text(props, keys::FAMILY) {
                        spec.faces.push(FaceSpec {
                            name,
                            role: role(props),
                            family,
                        });
                    }
                }
                StyleKind::Colour => {
                    if let Some(colour) =
                        text(props, keys::COLOR).filter(|c| parse_colour(c).is_some())
                    {
                        spec.colours.push(ColourSpec {
                            name,
                            role: role(props),
                            colour,
                        });
                    }
                }
                StyleKind::Tabs => spec.tabs.push(TabsSpec {
                    name,
                    role: role(props),
                    stops: text(props, keys::TABS)
                        .and_then(|t| parse_tabs(&t))
                        .unwrap_or_default()
                        .iter()
                        .map(|s| TabStopSpec {
                            at: length_of(s.position),
                            align: s.align,
                            leader: s.leader,
                        })
                        .collect(),
                }),
                StyleKind::List => spec.lists.push(ListSpec {
                    name,
                    role: role(props),
                    bullets: text(props, keys::BULLETS)
                        .unwrap_or_default()
                        .split_whitespace()
                        .map(str::to_string)
                        .collect(),
                    numbers: text(props, keys::NUMBERS).unwrap_or_default(),
                    indent: length_of(int(props, keys::LIST_INDENT).unwrap_or(0)),
                    gap: length_of(int(props, keys::MARKER_GAP).unwrap_or(0)),
                    // What each level sets of its own, where it holds: so
                    // the file reads back.
                    levels: (1..=keys::LEVELS)
                        .map(|k| {
                            let text = |what: &str| text(props, &keys::level(k, what));
                            let int = |what: &str| int(props, &keys::level(k, what));
                            let length = |what: &str| {
                                int(what).filter(|n| (0..=INCH).contains(n)).map(length_of)
                            };
                            LevelSpec {
                                level: k,
                                marker: text(keys::LEVEL_MARKER)
                                    .filter(|m| crate::Numbering::of(m).is_some()),
                                bullet: text(keys::LEVEL_BULLET)
                                    .filter(|b| crate::styles::valid_bullet(b)),
                                reads: text(keys::LEVEL_READS)
                                    .filter(|r| crate::styles::valid_reads(r)),
                                start: int(keys::LEVEL_START)
                                    .filter(|s| (0..=crate::styles::MOST_START).contains(s)),
                                indent: length(keys::LEVEL_INDENT),
                                gap: length(keys::LEVEL_GAP),
                            }
                        })
                        .filter(|l| {
                            *l != LevelSpec {
                                level: l.level,
                                ..LevelSpec::default()
                            }
                        })
                        .collect(),
                }),
                StyleKind::Page => {}
                StyleKind::Notes => {
                    let style_name = |key: &str, kind: StyleKind| match props.get(key) {
                        Some(Value::Ref(id))
                            if document.style(*id).is_some_and(|s| s.kind == kind) =>
                        {
                            name_of(*id)
                        }
                        _ => None,
                    };
                    spec.notes.push(NotesSpec {
                        name,
                        role: role(props),
                        numbering: text(props, keys::NUMBERING)
                            .filter(|n| crate::NoteNumbering::of(n).is_some())
                            .unwrap_or_else(|| "1".to_string()),
                        restart: text(props, keys::RESTART)
                            .and_then(|r| Restart::of(&r))
                            .unwrap_or_default(),
                        place: text(props, keys::NOTE_PLACE)
                            .and_then(|p| NotePlace::of(&p))
                            .unwrap_or_default(),
                        reference: style_name(keys::REFERENCE_STYLE, StyleKind::Character),
                        text: style_name(keys::TEXT_STYLE, StyleKind::Paragraph),
                        separator: int(props, keys::SEPARATOR)
                            .filter(|n| (0..=2000 * MILLIMETRE).contains(n))
                            .map(length_of),
                        most: int(props, keys::MOST)
                            .and_then(|n| u32::try_from(n).ok())
                            .filter(|&n| n <= 1000),
                        title: text(props, keys::TITLE)
                            .filter(|t| !t.is_empty() && t.chars().count() <= MOST_NAME),
                    });
                }
                StyleKind::Paragraph | StyleKind::Character => {
                    let mut s = spec_values(document, props);
                    s.name = name;
                    s.role = role(props);
                    s.based_on = style.base.and_then(name_of);
                    if style.kind == StyleKind::Paragraph {
                        // Only a character style sizes marks.
                        s.mark_size = None;
                        spec.paragraph.push(s);
                    } else {
                        spec.character.push(s);
                    }
                }
            }
        }
        Some(spec)
    }
}

/// The values a style's or the defaults' properties hold, as a file
/// writes them, parts by name.
fn spec_values(document: &Document, props: &Props) -> StyleSpec {
    let name_of = |id: &ObjectId| match document.style(*id).and_then(|s| s.props.get(keys::NAME)) {
        Some(Value::Text(name)) => Some(name.clone()),
        _ => None,
    };
    let flag = |key: &str| match props.get(key) {
        Some(Value::Bool(b)) => Some(*b),
        _ => None,
    };
    let length = |key: &str| match props.get(key) {
        Some(Value::Int(n)) => Some(length_of(*n)),
        _ => None,
    };
    let mut s = StyleSpec::default();
    match props.get(keys::FONT) {
        Some(Value::Ref(id)) => s.face = name_of(id),
        Some(Value::Text(family)) => s.family = Some(family.clone()),
        _ => {}
    }
    s.size = length(keys::SIZE);
    s.bold = flag(keys::BOLD);
    s.italic = flag(keys::ITALIC);
    s.colour = match props.get(keys::COLOR) {
        Some(Value::Ref(id)) => name_of(id),
        Some(Value::Text(c)) if parse_colour(c).is_some() => Some(c.clone()),
        _ => None,
    };
    s.underline = flag(keys::UNDERLINE);
    s.strikethrough = flag(keys::STRIKETHROUGH);
    s.ligatures = match props.get(keys::LIGATURES) {
        Some(Value::Text(t)) => Some(parse_ligatures(t)),
        _ => None,
    };
    s.align = match props.get(keys::ALIGN) {
        Some(Value::Text(a)) => align_of(a),
        _ => None,
    };
    s.space_before = length(keys::SPACE_BEFORE);
    s.space_after = length(keys::SPACE_AFTER);
    s.line_height = match props.get(keys::LINE_HEIGHT) {
        Some(Value::Int(n)) => u32::try_from(*n).ok(),
        _ => None,
    };
    s.indent_start = length(keys::INDENT_START);
    s.indent_end = length(keys::INDENT_END);
    s.indent_first = length(keys::INDENT_FIRST);
    match props.get(keys::TABS) {
        Some(Value::Ref(id)) => s.tabs = name_of(id),
        Some(Value::Text(t)) => {
            s.stops = parse_tabs(t).map(|stops| {
                stops
                    .iter()
                    .map(|st| TabStopSpec {
                        at: length_of(st.position),
                        align: st.align,
                        leader: st.leader,
                    })
                    .collect()
            });
        }
        _ => {}
    }
    s.keep_with_next = flag(keys::KEEP_WITH_NEXT);
    s.heading = match props.get(keys::HEADING) {
        Some(Value::Int(n)) => u8::try_from(*n).ok(),
        _ => None,
    };
    s.hyphenate = flag(keys::HYPHENATE);
    s.code = flag(keys::CODE);
    s.numbered = flag(keys::NUMBERED);
    s.page_break = match props.get(keys::PAGE_BREAK) {
        Some(Value::Text(t)) => PageBreakSpec::of(t),
        _ => None,
    };
    s.page_break_style = match props.get(keys::PAGE_BREAK_STYLE) {
        Some(Value::Ref(id)) => name_of(id),
        _ => None,
    };
    s.page_break_number = match props.get(keys::PAGE_BREAK_NUMBER) {
        Some(Value::Int(n)) if (0..=crate::styles::MOST_PAGE_NUMBER).contains(n) => {
            u32::try_from(*n).ok()
        }
        _ => None,
    };
    s.mark_size = match props.get(keys::MARK_SIZE) {
        Some(Value::Int(n)) if crate::styles::MARK_SIZES.contains(n) => u32::try_from(*n).ok(),
        _ => None,
    };
    s
}
