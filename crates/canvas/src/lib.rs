//! The canvas substrate: pages, masters and the open pasteboard, frames, and
//! automatic pagination (docs/ARCHITECTURE.md, section 4). So far it has
//! M1's first form, grown through M2 and M3's W2 and W4: automatic pages in
//! a chain of page styles, the mode the word processor grows from, a
//! story's laid-out paragraphs poured into them with their footnotes, and
//! drawn.
//!
//! - [`PageStyle`]: a page's size and margins, whether left-hand pages
//!   mirror them, how its pages are numbered and the style that follows
//!   it; [`Chain`] and [`Frame`], a stylesheet's page styles as pouring
//!   takes them.
//! - [`paginate`] and [`paginate_with`]: blocks of lines poured into pages
//!   of a chain of page styles, breaking paragraphs between lines and
//!   starting pages where breaks say ([`PageBreak`]), with the footnotes
//!   their lines' marks name at the pages' feet ([`Footnotes`]): each
//!   page's style, number, pieces and notes ([`Filled`]), and where its
//!   pouring started ([`Start`]). [`blocks`] makes them of a story's
//!   paragraphs, a table's row as one, and of its rules across the text,
//!   Markdown's thematic breaks, a hairline each with room around it;
//!   [`notes`] makes the footnotes. Pouring can be taken up after an edit
//!   from the page it can first reach ([`Resume`], [`resume_page`]).
//! - [`pour`] and [`Setter`]: a story's laid-out paragraphs poured, those
//!   landing on a page of another width set again at that width, and the
//!   marks of footnotes numbered by page given their pages' numbers.
//! - [`paint_page`] and [`draw`]: a page's pieces as display lists, with
//!   list markers and tasks' boxes, quotes' bars, code on its tint, lines
//!   through struck text, tables' rules and rules across the text, and
//!   the pictures in the text ([`Pictures`]), each standing on its line's
//!   baseline with its alternative text. Rules are drawn, not text, so a
//!   PDF has them as artifacts. Each page is labelled with its number as
//!   printed ([`label`]). [`paint_notes`] draws a page's footnotes under
//!   their rule, and a heading set over a block, as endnotes' title, is
//!   drawn above it.
//! - [`structure`]: the story's blocks, nested, for tagged PDF; a
//!   paragraph of one picture alone is a figure, and a note's blocks are
//!   a note's, after the block its mark is in.
//! - [`automatic`] and [`automatic_with`]: a document's story poured into
//!   automatic pages and drawn, page by page, as display lists.
//!
//! The rules where a page breaks, and which page comes next:
//!
//! - A paragraph that doesn't fit breaks between lines, with at least
//!   [`ORPHANS`] of its lines at the foot of a page and [`WIDOWS`] at the
//!   top of the next, where it has that many.
//! - A block that keeps with the next, as headings do, moves to the next
//!   page rather than end a page without the start of the block after it;
//!   a run of such blocks moves together. It never keeps with a block that
//!   starts a page, so a heading never jumps a break.
//! - Space before a block is dropped at the top of a page, and space after
//!   one at the foot.
//! - Where a page is too short to keep those rules, it takes what fits;
//!   a line taller than the page still goes on a page of its own.
//! - A block whose paragraph starts a page ends the page before it, and
//!   its page takes the style and the number its break says, or else the
//!   style the page before names to follow it and the number after its.
//!   The first page takes the chain's first style and the number 1.
//! - Sides go by number, odd on the right: a start that must be on one
//!   side has a blank page before it where its number would put it on the
//!   other, counted and numbered, in the style the chain gives it.
//! - Two-sided pages alternate on paper (project owner, 2026-11-09, review
//!   aaefve79): where a restart would put a page on the side of the page
//!   before it, a blank page numbered on from the page before goes first,
//!   as LaTeX's `\mainmatter` puts one in; at most one blank page goes
//!   before a page, and a start moved on to its side needs none where it
//!   then falls opposite the page before.
//! - Each page's body is its style's; lines are set for its width, so a
//!   block starting on a page of another width than it was laid out for is
//!   set again at that width, and a paragraph crossing onto one is set
//!   again from that page's first line (project owner, 2026-11-01, review
//!   dkvf0b3a). A paragraph's layout then depends on the widths of the
//!   pages it falls on, besides itself, its style and its place.
//! - Footnotes are poured with the text, in one pass (M3's W4; review
//!   dkvf0b3a): a line goes on a page with the notes its marks name, at
//!   the page's foot under the room for a rule, in their marks' order, the
//!   notes taking no more of the body than their series' most. A note
//!   starts on its mark's page; one too long for what's left is split, at
//!   least a line on that page, which then ends, the rest going on first
//!   at the next page's foot. A block moved on to keep with the next takes
//!   its notes with it.
//! - A footnote numbered by page takes its page's number where its mark
//!   lands, and its mark's paragraph is laid out again with it (project
//!   owner, review 65vs1375): a paragraph's layout may depend on its page
//!   for these numbers too, and where its lines change, pages after it are
//!   poured again, a few times at most.
//!
//! # What a caller may rely on
//!
//! - **Pure.** No I/O, threads, clocks or environment (Clippy's
//!   `crates/clippy.toml`), and it builds for WebAssembly (CI). Positions
//!   are layout units, 914 400 to the inch, from a page's top left.
//! - **The rules above hold** (unit tests `what_fits_stays_on_one_page`,
//!   `a_paragraph_breaks_between_lines`, `no_widows_no_orphans`,
//!   `headings_keep_with_what_follows`, `a_heading_at_the_top_of_a_page_stays`,
//!   `space_before_goes_at_the_top_of_a_page`,
//!   `a_line_taller_than_the_page_gets_one`, `a_forced_break_ends_the_page`,
//!   `a_heading_never_jumps_a_break`,
//!   `a_right_hand_start_has_a_blank_page_before_it_where_it_would_fall_left`,
//!   `two_sided_pages_alternate_where_numbers_restart`,
//!   `pages_follow_the_chain_and_breaks_name_their_styles` and
//!   `a_paragraph_crossing_onto_a_narrower_page_is_set_again_from_its_first_line`;
//!   over random chains, breaks and widths, `tests/properties.rs`,
//!   `keep_with_next_never_crosses_a_forced_break`,
//!   `pages_go_by_the_chain_and_the_breaks` and
//!   `two_sided_pages_always_alternate`).
//! - **Every line of every block is placed once, in order,** within its
//!   page's body, as it's set for that page's width, but a line taller
//!   than the page alone on one, and there's always a page, if only an
//!   empty one (`tests/properties.rs`,
//!   `every_line_is_placed_once_in_order_and_fits` and
//!   `lines_on_each_page_are_set_for_its_width`); each page says where its
//!   pouring started (`each_page_says_where_it_starts`).
//! - **Breaks stay put:** where a page breaks depends only on what comes
//!   before the break and the run of kept-together blocks it ends in, so
//!   editing a block leaves every page before that run's page as it was,
//!   its style and number too (`tests/properties.rs`,
//!   `breaks_before_an_edit_stay_put`; `tests/document.rs`,
//!   `an_edit_leaves_the_pages_before_it`). The same blocks always give the
//!   same pages (`the_same_blocks_give_the_same_pages`;
//!   `the_same_document_breaks_the_same_way`). A block's lines set again
//!   for a page's width are kept by the unit and the widths it's set at
//!   ([`Setter`]), so a layout made for one width is never taken for
//!   another.
//! - **Notes go where their series put them:** every line of every
//!   footnote is placed once, in order, at the foot of a page, the notes
//!   in their marks' order, each starting on its mark's page, the text and
//!   the notes within their page and the notes within their most, but for
//!   a line forced onto a page that can't hold it (`tests/notes.rs`,
//!   `notes_go_at_the_foot_of_their_marks_pages` and
//!   `a_long_note_goes_on_at_the_next_pages_foot`); endnotes go after
//!   their section or the document under their title, and every note is
//!   tagged a note (`tests/document.rs`,
//!   `notes_go_where_their_series_put_them_and_are_tagged_notes`), and a
//!   footnote numbered by page takes its page's number
//!   (`notes_numbered_by_page_take_their_pages_numbers`).
//! - **Pouring taken up is pouring afresh:** pouring a page depends on
//!   nothing before it but where it starts ([`Start`]), so pages poured
//!   again after an edit, from the page it can first reach, stopping at
//!   the first page past it that starts as one did, are the pages pouring
//!   afresh gives (`tests/notes.rs`, `pouring_taken_up_is_pouring_afresh`,
//!   over random documents with notes, breaks and widths).
//! - **Pages hold their text:** a document's blocks draw within its
//!   margins, and every glyph run and image points into the structure, so
//!   tagged PDF and screen readers find it (`tests/document.rs`,
//!   `the_sample_fills_pages_within_their_margins` and
//!   `blocks_draw_within_the_margins_and_point_into_the_structure`).
//! - **Blocks draw as the stylesheet says:** a table's row pours as one
//!   block, a quote has its sheet's space above and below, rules are
//!   hairlines across their column, struck text and tasks draw their lines
//!   and boxes (`tests/document.rs`), and pictures are drawn where their
//!   characters stand, a tint where the document's file lacks one
//!   (`tests/pictures.rs`, `pictures_are_drawn_where_their_characters_stand`).
//!   What's drawn matches the approved goldens (`tools/shot/tests/golden.rs`).
//!
//! # What it doesn't promise
//!
//! - Masters, headers and footers, the open pasteboard, frames, threading
//!   stories through them, floats and columns: they come with Write (T1)
//!   and the canvas track.
//! - That a footnote is set at its page's width: it keeps the width of
//!   the body the story was laid out for, as a rule across the text does.
//! - That numbering by page settles in every document: pouring again for
//!   it stops after a few rounds.
//! - That every block is drawn at its page's width: a rule across the
//!   text, and a code block's tint, keep the width of the body their
//!   paragraph was first laid out for, as the paragraph's lines don't.
//! - Optimal page breaks: pages are filled first fit, which keeps breaks
//!   before an edit where they were.

use std::collections::HashMap;
use std::ops::Range;

use doc::{Document, Kind, ObjectId};
use scene::{Color, Item, Page, Point, Role, Structure};
use story::{ParagraphLayout, StyleSheet};
use text::{Decoration, Fonts};

/// A page's size and margins, in layout units: a document's page style,
/// as its stylesheet gives it.
pub use story::PageStyle;

/// Something to pour onto pages: a paragraph's lines, by height, and the
/// space around it; the width they were set at; the page it starts, if
/// its paragraph starts one; and the footnotes its lines' marks name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    /// Its lines' heights, top to bottom. There is at least one.
    pub lines: Vec<i64>,
    /// Space above it, dropped at the top of a page.
    pub space_before: i64,
    /// Space below it, dropped at the foot of a page.
    pub space_after: i64,
    /// Whether it stays on the page where the next block starts.
    pub keep_with_next: bool,
    /// The width of the body its lines were set for. On a page whose body
    /// is another width, they're set again at that width.
    pub width: i64,
    /// The page it starts, if it starts one: the next, or the next on a
    /// side, in a page style, numbered from a number.
    pub page_break: Option<PageBreak>,
    /// The footnotes whose marks its lines hold, as `(line, note)`, line by
    /// line and in each line's order, each note by its index among those
    /// poured ([`Footnotes`]) (M3's W4).
    pub notes: Vec<(usize, usize)>,
    /// The room above it that a heading set over it takes, as endnotes'
    /// title does: kept at the top of a page too, unlike its space before.
    pub title: i64,
}

/// Lines of one block placed on a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// The block's index.
    pub block: usize,
    /// Which of its lines, as they're set for the pages it's on.
    pub lines: Range<usize>,
    /// Where the first of them starts, down from the top of the page's body.
    pub y: i64,
}

/// A page break before a block, as its paragraph's style or the paragraph
/// itself says.
pub use story::{PageBreak, Side};

/// The fewest lines of a paragraph left at the foot of a page.
pub const ORPHANS: usize = 2;
/// The fewest lines of a paragraph carried to the top of a page.
pub const WIDOWS: usize = 2;

/// A footnote to pour at the foot of the page its mark falls on (M3's
/// W4): its lines' heights, top to bottom, the space between its blocks
/// in the heights of the lines after it, and the space below it, before
/// another note. There is at least one line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Note {
    /// Its lines' heights.
    pub lines: Vec<i64>,
    /// The space below it, before the note after it on its page.
    pub space_after: i64,
}

/// The footnotes a story pours, and the room they take at a page's foot:
/// the notes, as blocks' [`Block::notes`] name them, by index; the room
/// above a page's first, its rule's; and the most of a page's body they
/// may take, in thousandths.
#[derive(Clone, Copy, Debug)]
pub struct Footnotes<'a> {
    /// The notes.
    pub notes: &'a [Note],
    /// The room above a page's notes, for the rule over them.
    pub separator: i64,
    /// The most of a page's body its notes may take, in thousandths.
    pub most: u32,
}

impl Footnotes<'_> {
    /// No footnotes.
    pub const NONE: Footnotes<'static> = Footnotes {
        notes: &[],
        separator: 0,
        most: 1000,
    };

    /// The most of a body `height` tall the notes may take.
    fn room(&self, height: i64) -> i64 {
        height.saturating_mul(i64::from(self.most.min(1000))) / 1000
    }
}

/// A footnote's lines placed at the foot of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotePiece {
    /// The note's index.
    pub note: usize,
    /// Which of its lines.
    pub lines: Range<usize>,
    /// Where the first of them starts, down from the top of the page's
    /// notes, the rule's room above them first.
    pub y: i64,
    /// The block whose line holds its mark, if the note starts here; none
    /// for one going on from the page before.
    pub block: Option<usize>,
}

/// A page style as pouring takes it: the size of its pages' bodies, which
/// lines are set to and stack in, and the page style that follows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Frame {
    /// The body's width.
    pub width: i64,
    /// The body's height.
    pub height: i64,
    /// The page style the page after one of its pages takes, unless a
    /// break names another: by its place in the chain's frames.
    pub next: usize,
}

/// The page styles a story is poured into: each one's frame, the one the
/// first page takes, and whether breaks start pages, as they do on pages
/// and don't in a draft's one long column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chain {
    /// The page styles' frames, by their places in the stylesheet's
    /// pages. There's at least one.
    pub frames: Vec<Frame>,
    /// The frame the first page takes.
    pub first: usize,
    /// Whether a block's page break starts a page.
    pub breaks: bool,
    /// Whether its pages are printed on both sides of the paper, so they
    /// alternate there, right-hand and left-hand: then numbers restarting
    /// never put two pages of one side together (project owner,
    /// 2026-11-09, review aaefve79).
    pub two_sided: bool,
}

impl Chain {
    /// `sheet`'s page styles, each followed by the one it names, from the
    /// first; breaks start pages. It's two-sided where any of them is
    /// mirrored.
    pub fn of(sheet: &StyleSheet) -> Chain {
        Chain {
            frames: sheet
                .pages
                .iter()
                .map(|p| Frame {
                    width: p.body_width(),
                    height: p.body_height(),
                    next: p.next,
                })
                .collect(),
            first: 0,
            breaks: true,
            two_sided: sheet.pages.iter().any(|p| p.mirrored),
        }
    }

    /// A draft's column, `width` wide: one page as tall as it needs, on
    /// which breaks start nothing.
    pub fn column(width: i64) -> Chain {
        Chain {
            frames: vec![Frame {
                width,
                height: i64::MAX / 8,
                next: 0,
            }],
            first: 0,
            breaks: false,
            two_sided: false,
        }
    }

    /// Frame `k`, or the first where there's no such frame.
    pub fn frame(&self, k: usize) -> Frame {
        self.frames
            .get(k)
            .or(self.frames.first())
            .copied()
            .unwrap_or(Frame {
                width: i64::MAX / 8,
                height: i64::MAX / 8,
                next: 0,
            })
    }
}

/// How a block's lines are set: from each line in it on, at a width, the
/// first from line 0, each line set at the width of the last before it.
pub type Widths = Vec<(usize, i64)>;

/// A block's lines as they're set again: their heights, and the
/// footnotes their marks name, as [`Block::notes`] has them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lines {
    /// The lines' heights, top to bottom.
    pub heights: Vec<i64>,
    /// The notes whose marks they hold, as `(line, note)`.
    pub notes: Vec<(usize, usize)>,
}

impl From<Vec<i64>> for Lines {
    fn from(heights: Vec<i64>) -> Lines {
        Lines {
            heights,
            notes: Vec::new(),
        }
    }
}

/// What pouring asks of a block that lands on a page of another width
/// than it was set for: its lines as a [`Widths`] sets them
/// ([`paginate`]'s `set`).
pub type SetLines<'a> = dyn FnMut(usize, &[(usize, i64)]) -> Lines + 'a;

/// A unit of a story's paragraphs set again for a page of another width
/// than it was laid out for, as it was laid out: its block and paragraphs,
/// to put back before it's poured again.
#[derive(Clone, Debug)]
pub struct Reset {
    /// The unit, by its index among the [`units`].
    pub unit: usize,
    /// Its block as it was.
    pub block: Block,
    /// Its paragraphs as they were.
    pub paragraphs: Vec<ParagraphLayout>,
}

/// Where pouring a page starts: what it needs to go on from there, the
/// page's style and number aside. Pouring a page depends on nothing else
/// of the pages before it, so a page that starts as it did before an edit
/// past the edit pours as it did ([`Resume`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Start {
    /// The block it starts with, or, for a page holding none, as a blank
    /// one, the block the page after it starts with.
    pub block: usize,
    /// That block's first line on it.
    pub line: usize,
    /// Where it starts partway through a block, how the block's lines
    /// were set before it: from each line on, at a width (as
    /// [`paginate`]'s `set` takes them). Empty where it starts a block.
    pub set: Widths,
    /// The footnotes going on from the page before, each from a line, in
    /// order (M3's W4).
    pub notes: Vec<(usize, usize)>,
    /// Whether its first block's page break started it, or a page
    /// before it, so that it starts none.
    pub broke: bool,
}

/// A page as pouring filled it: its page style, its number, whether it's
/// a blank page put in so a start falls on its side, where its pouring
/// started, the pieces it holds, top to bottom, and the footnotes at its
/// foot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filled {
    /// Its page style, by its place in the chain's frames.
    pub style: usize,
    /// Its number, as counted from 1 and as breaks restart it: odd on the
    /// right (story::right_hand).
    pub number: i64,
    /// Whether it's a blank page, which shows nothing.
    pub blank: bool,
    /// Where its pouring started.
    pub start: Start,
    /// Its pieces.
    pub pieces: Vec<Piece>,
    /// The footnotes' lines at its foot, top to bottom.
    pub notes: Vec<NotePiece>,
    /// How tall its notes are, the rule's room above them included: as
    /// far up from its body's foot as they reach. None, nothing.
    pub notes_height: i64,
}

impl Filled {
    /// A page of `style` numbered `number`, empty, starting at `start`.
    fn empty(style: usize, number: i64, blank: bool, start: Start) -> Filled {
        Filled {
            style,
            number,
            blank,
            start,
            pieces: Vec::new(),
            notes: Vec::new(),
            notes_height: 0,
        }
    }
}

/// Opens the page after `pages`' last, starting at `start`, as the chain
/// gives it, or as `page_break` says: its page style the one the page
/// before names to follow it, or the break's; its number one on, or the
/// break's. Sides go by number, odd on the right. Where a break wants a
/// side the number doesn't give it, the page takes the next number, and a
/// blank page goes first, the chain's, numbered as the page would have
/// been (project owner, 2026-10-31, review 65vs1375).
///
/// On two-sided pages, which alternate on paper, no page has the side of
/// the page before it (project owner, 2026-11-09, review aaefve79). Where
/// a restart would give a page the side of the page before, a blank page
/// goes first, numbered on from the page before, as LaTeX's `\mainmatter`
/// puts one in: front matter ending on page v is followed by a blank page
/// vi, and chapter one starts on page 1, on the right. A page moved on to
/// its side has the blank page numbered as it would have been before it
/// only where that blank page falls opposite the page before; where the
/// page moved on falls opposite it, it needs none. So at most one blank
/// page goes before a page.
fn open(pages: &mut Vec<Filled>, chain: &Chain, page_break: Option<&PageBreak>, start: Start) {
    let before = pages.last().map(|p| p.number);
    let (mut style, mut number) = match pages.last() {
        Some(p) => (chain.frame(p.style).next, p.number.saturating_add(1)),
        None => (chain.first, 1),
    };
    if let Some(b) = page_break {
        let asked = b.number.unwrap_or(number);
        let wrong = match b.side {
            Side::Next => false,
            Side::Right => !story::right_hand(asked),
            Side::Left => story::right_hand(asked),
        };
        number = if wrong {
            asked.saturating_add(1)
        } else {
            asked
        };
        // The blank page that goes first, if one does, by its number.
        let blank = match before {
            Some(p) if chain.two_sided => (story::right_hand(p) == story::right_hand(number))
                .then(|| if wrong { asked } else { p.saturating_add(1) }),
            _ => wrong.then_some(asked),
        };
        if let Some(n) = blank {
            pages.push(Filled::empty(style, n, true, start.clone()));
            style = chain.frame(style).next;
        }
        style = b.style.filter(|&s| s < chain.frames.len()).unwrap_or(style);
    }
    pages.push(Filled::empty(style, number, false, start));
}

/// Pages poured before an edit, to take pouring up from ([`paginate_with`]):
/// from page `from` of `before`, which the edit leaves as it was, on;
/// with the blocks and the footnotes the edit changed, each as `(start,
/// end before, end now)`: those before `start` as they were, those from
/// `end before` as they were then from `end now` on. A block whose
/// footnote changed counts as changed.
#[derive(Clone, Copy, Debug)]
pub struct Resume<'a> {
    /// The pages poured before.
    pub before: &'a [Filled],
    /// The page to take up pouring from.
    pub from: usize,
    /// The blocks changed.
    pub blocks: (usize, usize, usize),
    /// The footnotes changed.
    pub notes: (usize, usize, usize),
}

/// Index `i` from before an edit that changed `(start, end before, end
/// now)`, as it is now, if the edit left it.
fn shifted((start, was, now): (usize, usize, usize), i: usize) -> Option<usize> {
    if i < start {
        Some(i)
    } else if i >= was {
        Some(i - was + now)
    } else {
        None
    }
}

impl Resume<'_> {
    /// Page `page` of those before, as it is now: its blocks and notes
    /// numbered as now, if the edit left them all.
    fn page(&self, page: &Filled) -> Option<Filled> {
        let block = |b: usize| shifted(self.blocks, b);
        let note = |n: usize| shifted(self.notes, n);
        let mut out = page.clone();
        out.start.block = if page.start.block >= self.blocks.1 {
            block(page.start.block)?
        } else {
            return None;
        };
        for (n, _) in &mut out.start.notes {
            *n = note(*n)?;
        }
        for piece in &mut out.pieces {
            piece.block = block(piece.block)?;
        }
        for piece in &mut out.notes {
            piece.note = note(piece.note)?;
            if let Some(b) = &mut piece.block {
                *b = block(*b)?;
            }
        }
        Some(out)
    }
}

/// The page to take pouring up from after an edit to `blocks`, the blocks
/// poured into `before`, from block `first` on: the last page, not a blank
/// one, that starts before the run of blocks keeping with the next that
/// ends at `first`, as the edit can move that run; none if no page does,
/// and pouring starts afresh.
pub fn resume_page(before: &[Filled], blocks: &[Block], first: usize) -> Option<usize> {
    let mut run = first.min(blocks.len());
    while run > 0 && blocks[run - 1].keep_with_next {
        run -= 1;
    }
    before
        .iter()
        .rposition(|page| page.start.block < run && !page.blank)
}

/// `blocks` poured into pages of `chain`'s page styles, top to bottom:
/// each page's style, number and pieces, without footnotes, as
/// [`paginate_with`] pours them.
pub fn paginate(chain: &Chain, blocks: &[Block], set: &mut SetLines<'_>) -> Vec<Filled> {
    paginate_with(chain, blocks, &Footnotes::NONE, set, None)
}

/// What pouring has done so far: the pages, and where it is on the last.
struct Pouring<'a> {
    chain: &'a Chain,
    footnotes: &'a Footnotes<'a>,
    pages: Vec<Filled>,
    /// How far down the last page's body its pieces reach.
    y: i64,
    /// The block being poured, and its first line not yet placed.
    b: usize,
    first: usize,
    /// The block whose break started the page it's on, so it starts one
    /// once, however often it's looked at.
    broke: Option<usize>,
    /// The footnotes going on to the next page, each from a line.
    carry: Vec<(usize, usize)>,
    /// Whether a note going on from the page before didn't end on this
    /// one, so that none starts here: they'd come before its end.
    blocked: bool,
}

impl Pouring<'_> {
    fn page(&mut self) -> &mut Filled {
        self.pages.last_mut().expect("a page")
    }

    /// The room above note `note`'s lines on the last page: the rule's,
    /// if it's the page's first, or else the space below the note before.
    fn above(&self, page: &Filled) -> i64 {
        match page.notes.last() {
            None => self.footnotes.separator,
            Some(last) => self.footnotes.notes[last.note].space_after,
        }
    }

    /// Places lines `lines` of note `note` at the last page's foot, as its
    /// mark's block `block` brings it.
    fn place_note(&mut self, note: usize, lines: Range<usize>, block: Option<usize>) {
        let height: i64 = self.footnotes.notes[note].lines[lines.clone()].iter().sum();
        let page = self.pages.last().expect("a page");
        let y = page.notes_height + self.above(page);
        let page = self.page();
        page.notes.push(NotePiece {
            note,
            lines,
            y,
            block,
        });
        page.notes_height = y + height;
    }

    /// Places the notes the last page's start carries on from the page
    /// before, first at its foot: as many lines as the most it gives notes
    /// holds, and at least one.
    fn place_carried(&mut self) {
        self.blocked = false;
        let frame = self.chain.frame(self.pages.last().expect("a page").style);
        let room = self.footnotes.room(frame.height);
        let carried = self.pages.last().expect("a page").start.notes.clone();
        for (note, from) in carried {
            if self.blocked {
                self.carry.push((note, from));
                continue;
            }
            let lines = &self.footnotes.notes[note].lines;
            let page = self.pages.last().expect("a page");
            let base = page.notes_height + self.above(page);
            let mut take = 0;
            let mut height = 0;
            while from + take < lines.len() && base + height + lines[from + take] <= room {
                height += lines[from + take];
                take += 1;
            }
            if take == 0 && page.notes.is_empty() {
                take = 1;
            }
            if take > 0 {
                self.place_note(note, from..from + take, None);
            }
            if from + take < lines.len() {
                self.carry.push((note, from + take));
                self.blocked = true;
            }
        }
    }
}

/// `blocks` poured into pages of `chain`'s page styles, top to bottom:
/// each page's style, number and pieces, and the `footnotes` at each
/// page's foot. There is always at least one page.
///
/// - Each page's body is its style's, along the chain: the page after one
///   takes the style it names, unless a break names another.
/// - A block whose paragraph starts a page, where the chain keeps breaks,
///   ends the page before it and starts the next, as its break says; a
///   block that keeps with the next never keeps with one that does, so a
///   heading never jumps a break.
/// - Lines are set for the body they're on: a block starting on a page
///   whose body is wider or narrower than it was set for is set again at
///   that width, and one crossing onto such a page is set again from
///   that page's first line (project owner, 2026-11-01, review
///   dkvf0b3a). `set(block, set)` gives a block's lines as `set` says,
///   from each line in it on at its width, the lines before the first
///   kept as they were, and at least one more; it's asked only for blocks
///   that land on another width.
/// - Footnotes are poured with the text, in one pass (M3's W4; review
///   dkvf0b3a): a line goes on a page with the notes its marks name, at
///   the page's foot, under the room for a rule, in the order of their
///   marks, taking no more of the body than the footnotes' most. A note
///   starts on its mark's page; a long one is split, at least a line on
///   that page, which then ends, and the rest goes on first at the next
///   page's foot, and the next's, as far as it needs. A block moved to the
///   next page to keep with the next takes its notes with it.
/// - Given `resume`, pouring takes up from page `resume.from` of the
///   pages before an edit, and stops at the first page past the edit that
///   starts as one did before, the pages from there on as they were: as
///   pouring a page depends on nothing before it but where it starts, the
///   pages are those pouring afresh gives.
pub fn paginate_with(
    chain: &Chain,
    blocks: &[Block],
    footnotes: &Footnotes<'_>,
    set: &mut SetLines<'_>,
    resume: Option<&Resume<'_>>,
) -> Vec<Filled> {
    let mut pour = Pouring {
        chain,
        footnotes,
        pages: Vec::new(),
        y: 0,
        b: 0,
        first: 0,
        broke: None,
        carry: Vec::new(),
        blocked: false,
    };
    // The block being poured, how its lines are set, and its lines and
    // notes so set.
    type Setting<'b> = (
        usize,
        Widths,
        std::borrow::Cow<'b, [i64]>,
        std::borrow::Cow<'b, [(usize, usize)]>,
    );
    let plain = |b: usize| -> Setting<'_> {
        (
            b,
            Vec::new(),
            std::borrow::Cow::Borrowed(blocks[b].lines.as_slice()),
            std::borrow::Cow::Borrowed(blocks[b].notes.as_slice()),
        )
    };
    let mut setting: Setting<'_> = (
        usize::MAX,
        Vec::new(),
        std::borrow::Cow::Borrowed(&[]),
        std::borrow::Cow::Borrowed(&[]),
    );
    // Taking up the pages before an edit: those before page `from` as
    // they were, and that page opened as it was, its notes going on from
    // the page before at its foot.
    let resume = resume.filter(|r| r.from < r.before.len() && !r.before[r.from].blank);
    match resume {
        Some(r) => {
            pour.pages = r.before[..r.from].to_vec();
            let page = &r.before[r.from];
            pour.pages.push(Filled::empty(
                page.style,
                page.number,
                false,
                page.start.clone(),
            ));
            pour.b = page.start.block;
            pour.first = page.start.line;
            pour.broke = page.start.broke.then_some(page.start.block);
            if pour.first > 0 && pour.b < blocks.len() {
                let block = &blocks[pour.b];
                setting = if page.start.set.is_empty() || page.start.set == [(0, block.width)] {
                    plain(pour.b)
                } else {
                    let lines = set(pour.b, &page.start.set);
                    (
                        pour.b,
                        page.start.set.clone(),
                        std::borrow::Cow::Owned(lines.heights),
                        std::borrow::Cow::Owned(lines.notes),
                    )
                };
            }
            pour.place_carried();
        }
        None => {
            open(&mut pour.pages, chain, None, Start::default());
            pour.place_carried();
        }
    }
    // The pages from before the edit a page past it may start as: those
    // from `from` on, by where they start, in order, looked at in turn.
    let mut next_candidate = resume.map_or(0, |r| r.from);
    // Whether the pages from `from` on start as pages before the edit
    // did: if so, those pages from there on are the rest.
    let mut matched = |pages: &mut Vec<Filled>, from: usize| -> bool {
        let (Some(r), Some(page)) = (resume, pages.get(from)) else {
            return false;
        };
        // Where a page before the edit started, as now, if the edit left
        // it and it's past the edit.
        let start = |p: &Filled| -> Option<Start> {
            if p.start.block < r.blocks.1 {
                return None;
            }
            let mut start = p.start.clone();
            start.block = shifted(r.blocks, start.block)?;
            for (n, _) in &mut start.notes {
                *n = shifted(r.notes, *n)?;
            }
            Some(start)
        };
        let key = |s: &Start| (s.block, s.line);
        while let Some(c) = r.before.get(next_candidate) {
            match start(c) {
                Some(s) if key(&s) >= key(&page.start) => break,
                _ => next_candidate += 1,
            }
        }
        let Some(c) = r.before.get(next_candidate) else {
            return false;
        };
        if start(c).as_ref() != Some(&page.start)
            || c.style != page.style
            || c.number != page.number
            || c.blank != page.blank
        {
            return false;
        }
        let rest: Option<Vec<Filled>> = r.before[next_candidate..]
            .iter()
            .map(|p| r.page(p))
            .collect();
        match rest {
            Some(rest) => {
                pages.truncate(from);
                pages.extend(rest);
                true
            }
            None => false,
        }
    };
    // Opens the next page, unless it starts as one before the edit did,
    // when the pages are done.
    macro_rules! next_page {
        ($page_break:expr, $start:expr) => {{
            let from = pour.pages.len();
            let mut start: Start = $start;
            start.notes = std::mem::take(&mut pour.carry);
            start.broke = pour.broke == Some(start.block);
            open(&mut pour.pages, chain, $page_break, start);
            pour.y = 0;
            if matched(&mut pour.pages, from) {
                return pour.pages;
            }
            pour.place_carried();
        }};
    }
    while let Some(block) = blocks.get(pour.b) {
        let (b, first) = (pour.b, pour.first);
        // A block that starts a page: it ends the page before it, or, at
        // a page's top already, makes that the page its break says.
        if first == 0
            && chain.breaks
            && pour.broke != Some(b)
            && let Some(page_break) = &block.page_break
        {
            pour.broke = Some(b);
            let start = Start {
                block: b,
                line: 0,
                set: Vec::new(),
                notes: Vec::new(),
                broke: true,
            };
            if pour
                .pages
                .last()
                .is_some_and(|p| p.pieces.is_empty() && p.notes.is_empty() && !p.blank)
            {
                pour.pages.pop();
            }
            next_page!(Some(page_break), start);
            continue;
        }
        let frame = chain.frame(pour.page().style);
        // Its lines, as set for this page's body: set again where they
        // were set for another width, from its start or from this page's
        // first line. How the block's lines are set, where not as they
        // came: none, as for every block landing on its own width, needs
        // nothing made.
        if first == 0 {
            let set_for = match setting.1.as_slice() {
                [] => block.width,
                [(0, w)] => *w,
                _ => -1,
            };
            if setting.0 != b || set_for != frame.width {
                setting = if block.width == frame.width {
                    plain(b)
                } else {
                    let how = vec![(0, frame.width)];
                    let lines = set(b, &how);
                    (
                        b,
                        how,
                        std::borrow::Cow::Owned(lines.heights),
                        std::borrow::Cow::Owned(lines.notes),
                    )
                };
            }
        } else if setting.1.last().map_or(block.width, |&(_, w)| w) != frame.width {
            let mut how = if setting.1.is_empty() {
                vec![(0, block.width)]
            } else {
                setting.1.clone()
            };
            how.push((first, frame.width));
            let lines = set(b, &how);
            if lines.heights.len() > first {
                setting = (
                    b,
                    how,
                    std::borrow::Cow::Owned(lines.heights),
                    std::borrow::Cow::Owned(lines.notes),
                );
            }
        }
        let lines: &[i64] = &setting.2;
        let marks: &[(usize, usize)] = &setting.3;
        let n = lines.len();
        let note_lines = |note: usize| -> &[i64] { &footnotes.notes[note].lines };
        let note_height = |note: usize| -> i64 { note_lines(note).iter().sum() };
        // The notes whose marks line `l` holds.
        let notes_of = |l: usize| -> &[(usize, usize)] {
            let a = marks.partition_point(|&(line, _)| line < l);
            let z = marks.partition_point(|&(line, _)| line <= l);
            &marks[a..z]
        };
        let page = pour.pages.last().expect("a page");
        let at_top = page.pieces.is_empty();
        let before = if first == 0 && !at_top {
            block.space_before
        } else {
            0
        } + if first == 0 { block.title } else { 0 };
        let room = footnotes.room(frame.height);
        // How tall the page's notes are with note `note` after them, from
        // a page's notes `area` tall whose last is `last`.
        let after = |area: i64, last: Option<usize>, note: usize| -> i64 {
            let above = match last {
                None => footnotes.separator,
                Some(l) => footnotes.notes[l].space_after,
            };
            area + above + note_height(note)
        };

        // The lines that fit, with their notes, and how many to take of
        // them; the notes' height with theirs; and, where the last that fits
        // does only with its last note split, how many of that note's lines.
        let mut fit = 0;
        let mut height_of = before;
        let mut area = page.notes_height;
        let mut last_note = page.notes.last().map(|p| p.note);
        let mut split: Option<(usize, usize)> = None;
        while first + fit < n {
            let l = first + fit;
            let here = notes_of(l);
            if !here.is_empty() && pour.blocked {
                break;
            }
            let (mut a, mut last) = (area, last_note);
            for &(_, note) in here {
                a = after(a, last, note);
                last = Some(note);
            }
            if pour.y + height_of + lines[l] + a <= frame.height && (here.is_empty() || a <= room) {
                height_of += lines[l];
                (area, last_note) = (a, last);
                fit += 1;
                continue;
            }
            // Its last note split: the notes before it whole, and as many
            // of its lines as fit, at least one, but not all.
            if let Some((&(_, note), whole)) = here.split_last() {
                let (mut a, mut last) = (area, last_note);
                for &(_, w) in whole {
                    a = after(a, last, w);
                    last = Some(w);
                }
                let above = match last {
                    None => footnotes.separator,
                    Some(l) => footnotes.notes[l].space_after,
                };
                let limit = (frame.height - pour.y - height_of - lines[l]).min(room);
                let mut take = 0;
                let mut h = a + above;
                for &line in note_lines(note) {
                    if h + line > limit {
                        break;
                    }
                    h += line;
                    take += 1;
                }
                if take > 0 && take < note_lines(note).len() {
                    height_of += lines[l];
                    area = h;
                    last_note = Some(note);
                    fit += 1;
                    split = Some((note, take));
                }
            }
            break;
        }
        let left = n - first;
        let mut take = fit;
        if take < left {
            if left - take < WIDOWS {
                take = take.saturating_sub(WIDOWS - (left - take));
            }
            if first == 0 && take < ORPHANS.min(n) {
                take = 0;
            }
        } else if block.keep_with_next && !at_top {
            // All of it fits: does the start of the next block, too? Not
            // one that starts a page of its own.
            if let Some(next) = blocks.get(b + 1)
                && !(chain.breaks && next.page_break.is_some())
            {
                let start: i64 = if next.width == frame.width {
                    next.lines.iter().take(ORPHANS).sum()
                } else {
                    set(b + 1, &[(0, frame.width)])
                        .heights
                        .iter()
                        .take(ORPHANS)
                        .sum()
                };
                let notes = area;
                if pour.y
                    + height_of
                    + notes
                    + block.space_after
                    + next.space_before
                    + next.title
                    + start
                    > frame.height
                {
                    take = 0;
                }
            }
        }

        if take == 0 && !at_top {
            // This block starts on the next page, and so do the blocks at
            // the foot of this one that keep with it, unless one of them
            // already starts this page. Each ends on this page, as the
            // block after it starts here: one that starts here too is
            // whole on it. Their notes go with them.
            let mut restart = b;
            let page = pour.page();
            while page.pieces.len() > 1 {
                let last = page.pieces.last().expect("a piece");
                let kept = &blocks[last.block];
                if last.block + 1 == restart
                    && kept.keep_with_next
                    && !(chain.breaks && blocks[restart].page_break.is_some())
                    && last.lines.start == 0
                {
                    restart = last.block;
                    page.pieces.pop();
                    page.notes.retain(|q| q.block != Some(restart));
                } else {
                    break;
                }
            }
            page.notes_height = page.notes.last().map_or(0, |q| {
                q.y + footnotes.notes[q.note].lines[q.lines.clone()]
                    .iter()
                    .sum::<i64>()
            });
            if restart != b {
                pour.first = 0;
            }
            pour.b = restart;
            next_page!(
                None,
                Start {
                    block: restart,
                    line: 0,
                    set: Vec::new(),
                    notes: Vec::new(),
                    broke: false,
                }
            );
            continue;
        }
        if take == 0 && !pour.pages.last().expect("a page").notes.is_empty() {
            // At the top of a page whose foot notes from the page before
            // take, a line that doesn't fit goes on the next, where fewer
            // of them, or none, go on.
            next_page!(
                None,
                Start {
                    block: b,
                    line: first,
                    set: if first == 0 {
                        Vec::new()
                    } else if setting.1.is_empty() {
                        vec![(0, block.width)]
                    } else {
                        setting.1.clone()
                    },
                    notes: Vec::new(),
                    broke: false,
                }
            );
            continue;
        }
        // At the top of a page, moving on wouldn't help: if the rules left
        // nothing, the page takes what fits, and at least one line, however
        // tall, with its notes, at least a line of each.
        let forced = take == 0;
        let take = if forced { fit.max(1) } else { take }.min(left);
        // The split goes with the last line that fits, if that's taken.
        if take < fit {
            split = None;
        }
        if forced && fit == 0 {
            // The one line forced on, with its notes in order: each whole
            // where it fits, or else as many lines as fit, at least one,
            // the rest going on at the next page's foot; once one goes
            // on, those after it start here with a line.
            let limit = (frame.height - pour.y - before - lines[first]).min(room);
            for &(_, note) in notes_of(first) {
                let page = pour.pages.last().expect("a page");
                let mut h = page.notes_height + pour.above(page);
                let mut k = 0;
                for &line in note_lines(note) {
                    if h + line > limit || (k > 0 && !pour.carry.is_empty()) {
                        break;
                    }
                    h += line;
                    k += 1;
                }
                let k = k.max(1);
                pour.place_note(note, 0..k, Some(b));
                if k < note_lines(note).len() {
                    split = Some((note, k));
                    pour.carry.push((note, k));
                }
            }
        } else {
            for l in first..first + take {
                for &(_, note) in notes_of(l) {
                    match split {
                        Some((s, k)) if s == note && l + 1 == first + take => {
                            pour.place_note(note, 0..k, Some(b));
                            pour.carry.push((note, k));
                        }
                        _ => pour.place_note(note, 0..note_lines(note).len(), Some(b)),
                    }
                }
            }
        }
        let lines_height: i64 = lines[first..first + take].iter().sum();
        let y = pour.y;
        pour.page().pieces.push(Piece {
            block: b,
            lines: first..first + take,
            y: y + before,
        });
        pour.y += before + lines_height;
        pour.first += take;
        if pour.first == n {
            pour.y += block.space_after;
            pour.b += 1;
            pour.first = 0;
            if split.is_some() {
                // A note split ends its page.
                next_page!(
                    None,
                    Start {
                        block: pour.b,
                        line: 0,
                        set: Vec::new(),
                        notes: Vec::new(),
                        broke: false,
                    }
                );
            }
        } else {
            let start = Start {
                block: b,
                line: pour.first,
                set: if setting.1.is_empty() {
                    vec![(0, block.width)]
                } else {
                    setting.1.clone()
                },
                notes: Vec::new(),
                broke: false,
            };
            next_page!(None, start);
        }
    }
    // Notes going on past the story's end go on pages of their own.
    while !pour.carry.is_empty() {
        let start = Start {
            block: blocks.len(),
            line: 0,
            set: Vec::new(),
            notes: Vec::new(),
            broke: false,
        };
        next_page!(None, start);
    }
    pour.pages
}

/// What each block to pour holds of a story's laid-out paragraphs, by
/// their indices: one paragraph, or the cells of a table's row, which
/// pour together, side by side; or none, for a rule across the text
/// ([`story::Rule`]): `k..k` for one before paragraph `k`, and `n..n`,
/// past the last of the `n`, for one that ends the story. Footnotes'
/// paragraphs, poured at the foot of pages, are no block's ([`notes`]).
pub fn units(paragraphs: &[ParagraphLayout]) -> Vec<Range<usize>> {
    units_of(paragraphs, |p| !p.place.foot)
}

/// The story's last paragraph not poured at the foot of a page, whose
/// place has the rules that end the story.
fn last_of_story(paragraphs: &[ParagraphLayout]) -> Option<&ParagraphLayout> {
    paragraphs.iter().rev().find(|p| !p.place.foot)
}

/// The [`units`] of those of `paragraphs` that `poured` takes.
fn units_of(
    paragraphs: &[ParagraphLayout],
    poured: impl Fn(&ParagraphLayout) -> bool,
) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::with_capacity(paragraphs.len());
    for (k, p) in paragraphs.iter().enumerate() {
        if !poured(p) {
            continue;
        }
        out.extend(p.place.rules.iter().map(|_| k..k));
        let row = p.place.cell.map(|c| c.row);
        match out.last_mut() {
            Some(last)
                if row.is_some()
                    && last.start != last.end
                    && paragraphs[last.start].place.cell.map(|c| c.row) == row =>
            {
                last.end = k + 1;
            }
            _ => out.push(k..k + 1),
        }
    }
    if let Some(last) = paragraphs.iter().rev().find(|p| poured(p)) {
        let n = paragraphs.len();
        out.extend(last.place.rules_after.iter().map(|_| n..n));
    }
    out
}

/// A footnote laid out, as pouring and drawing take it (M3's W4): its
/// paragraphs, by their indices among the story's laid out, in its blocks
/// ([`units`]), the blocks as [`blocks`] makes them, and the note to pour
/// of them, the space between its blocks in the first line of each after
/// the first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LaidNote {
    /// The note.
    pub id: ObjectId,
    /// What each of its blocks holds of the story's paragraphs.
    pub units: Vec<Range<usize>>,
    /// Its blocks.
    pub blocks: Vec<Block>,
    /// Where each block's lines start among the note's.
    pub starts: Vec<usize>,
    /// The space above each block, in its first line's height.
    pub spaces: Vec<i64>,
    /// The note to pour.
    pub note: Note,
}

/// A story's footnotes laid out: each, in the order their paragraphs come,
/// and each one's index by its ID.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// The notes.
    pub notes: Vec<LaidNote>,
    /// Each note's index, by its ID.
    pub index: HashMap<ObjectId, usize>,
}

impl Notes {
    /// The notes to pour, in order.
    pub fn poured(&self) -> Vec<Note> {
        self.notes.iter().map(|n| n.note.clone()).collect()
    }
}

impl Notes {
    /// Lays out again the notes holding paragraphs `changed` of
    /// `paragraphs`, whose places the notes keep, as `look` makes blocks.
    pub fn update(
        &mut self,
        paragraphs: &[ParagraphLayout],
        look: &story::Blocks,
        changed: &[usize],
    ) {
        for &k in changed {
            let Some(p) = paragraphs.get(k).filter(|p| p.place.foot) else {
                continue;
            };
            let Some(&n) = p.place.note.and_then(|id| self.index.get(&id)) else {
                continue;
            };
            let laid = &self.notes[n];
            let range = laid.units.first().map_or(k, |u| u.start)
                ..laid.units.last().map_or(k + 1, |u| u.end);
            self.notes[n] = laid_note(paragraphs, look, laid.id, range);
        }
    }
}

/// The footnotes among a story's laid-out `paragraphs`, those poured at
/// the foot of pages, each a note of its paragraphs, which come together,
/// in blocks as `look` makes them.
pub fn notes(paragraphs: &[ParagraphLayout], look: &story::Blocks) -> Notes {
    let mut out = Notes::default();
    let mut k = 0;
    while k < paragraphs.len() {
        let p = &paragraphs[k];
        let Some(id) = p.place.note.filter(|_| p.place.foot) else {
            k += 1;
            continue;
        };
        let end = k + paragraphs[k..]
            .iter()
            .take_while(|q| q.place.foot && q.place.note == Some(id))
            .count();
        out.index.insert(id, out.notes.len());
        out.notes.push(laid_note(paragraphs, look, id, k..end));
        k = end;
    }
    out
}

/// Note `id`, whose paragraphs are `range` of `paragraphs`, laid out as
/// [`notes`] lays it out.
fn laid_note(
    paragraphs: &[ParagraphLayout],
    look: &story::Blocks,
    id: ObjectId,
    range: Range<usize>,
) -> LaidNote {
    let k = range.start;
    let units: Vec<Range<usize>> = units_of(&paragraphs[range], |_| true)
        .into_iter()
        .map(|u| u.start + k..u.end + k)
        .collect();
    let none = HashMap::new();
    let blocks: Vec<Block> = (0..units.len())
        .map(|u| block(paragraphs, &units, u, look, &none))
        .collect();
    let mut lines = Vec::new();
    let mut starts = Vec::with_capacity(blocks.len());
    let mut spaces = Vec::with_capacity(blocks.len());
    let mut below = 0;
    for (i, b) in blocks.iter().enumerate() {
        let space = if i == 0 { 0 } else { below + b.space_before };
        starts.push(lines.len());
        spaces.push(space);
        lines.extend(b.lines.iter().copied());
        if let Some(first) = lines.get_mut(starts[i]) {
            *first += space;
        }
        below = b.space_after;
    }
    if lines.is_empty() {
        lines.push(0);
    }
    LaidNote {
        id,
        units,
        blocks,
        starts,
        spaces,
        note: Note {
            lines,
            space_after: below,
        },
    }
}

/// The footnotes whose marks the lines of `paragraphs`' unit `unit` hold,
/// as [`Block::notes`] has them, by their indices in `index`: a table's
/// row's all on its one line.
fn marks_of(
    paragraphs: &[ParagraphLayout],
    unit: &Range<usize>,
    index: &HashMap<ObjectId, usize>,
) -> Vec<(usize, usize)> {
    if index.is_empty() {
        return Vec::new();
    }
    let row = unit.len() > 1
        || paragraphs
            .get(unit.start)
            .is_some_and(|p| p.place.cell.is_some());
    let mut out = Vec::new();
    for p in &paragraphs[unit.clone()] {
        for mark in &p.marks {
            let Some(&note) = index.get(&mark.note) else {
                continue;
            };
            let line = if row {
                0
            } else {
                let lines = &p.layout.lines;
                lines
                    .partition_point(|l| l.range.end <= mark.offset)
                    .min(lines.len().saturating_sub(1))
            };
            out.push((line, note));
        }
    }
    out.sort_by_key(|&(line, _)| line);
    out
}

/// The footnotes poured with a story's text, `notes`, as pouring takes
/// them, their room and most as `sheet` gives them: the room above a
/// page's notes is a rule's across the text, its hairline between the
/// room above and below.
pub fn footnotes<'a>(sheet: &StyleSheet, notes: &'a [Note]) -> Footnotes<'a> {
    let look = &sheet.blocks;
    Footnotes {
        notes,
        separator: 2 * look.rule_space + look.hairline.max(1),
        most: u32::try_from(sheet.footnotes().most.clamp(0, 1000)).unwrap_or(1000),
    }
}

/// The rule across the text that unit `u` of `units`, the [`units`] of
/// `paragraphs`, is, if it's one.
pub fn rule_at<'a>(
    paragraphs: &'a [ParagraphLayout],
    units: &[Range<usize>],
    u: usize,
) -> Option<&'a story::Rule> {
    let unit = units.get(u)?;
    if !unit.is_empty() {
        return None;
    }
    // Which of the rules in its place it is: as many come before it.
    let nth = units[..u]
        .iter()
        .rev()
        .take_while(|r| r.is_empty() && r.start == unit.start)
        .count();
    match paragraphs.get(unit.start) {
        Some(p) => p.place.rules.get(nth),
        None => last_of_story(paragraphs)?.place.rules_after.get(nth),
    }
}

/// A story's laid-out paragraphs as blocks to pour, a block for each of
/// its [`units`]: a paragraph's lines, or a table row as one line, as
/// tall as its tallest cell, with room around the cells as `look` says,
/// or a rule's hairline with room around it. A table's header keeps with
/// the row after it. A quote has its space above the block it starts
/// with and below the one it ends with, besides theirs. Each block names
/// the footnotes its lines' marks name ([`notes`]).
pub fn blocks(paragraphs: &[ParagraphLayout], look: &story::Blocks) -> Vec<Block> {
    let units = units(paragraphs);
    let index = notes(paragraphs, look).index;
    (0..units.len())
        .map(|u| block(paragraphs, &units, u, look, &index))
        .collect()
}

/// The block to pour of unit `u` of `units`, the [`units`] of
/// `paragraphs`, as [`blocks`] makes it, its lines naming the footnotes
/// `index` numbers.
pub fn block(
    paragraphs: &[ParagraphLayout],
    units: &[Range<usize>],
    u: usize,
    look: &story::Blocks,
    index: &HashMap<ObjectId, usize>,
) -> Block {
    let unit = units[u].clone();
    // A quote's space, where one starts or ends with the unit: as a
    // table's, it adds to the space its blocks have themselves.
    let quote = |edge: bool| if edge { look.quote_space } else { 0 };
    if unit.is_empty() {
        // A rule: its hairline, and room around it, in the body of the
        // paragraph it goes with.
        let space = look.rule_space;
        let (above, below) = rule_at(paragraphs, units, u)
            .map_or((false, false), |r| (r.quote_above, r.quote_below));
        let width = paragraphs
            .get(unit.start)
            .or(last_of_story(paragraphs))
            .map_or(0, |p| p.place.body);
        return Block {
            lines: vec![look.hairline.max(1)],
            space_before: space + quote(above),
            space_after: space + quote(below),
            keep_with_next: false,
            width,
            page_break: None,
            notes: Vec::new(),
            title: 0,
        };
    }
    let notes = marks_of(paragraphs, &unit, index);
    let cells = &paragraphs[unit.clone()];
    let above = quote(cells.iter().any(|p| p.place.quote_above));
    let below = quote(cells.iter().any(|p| p.place.quote_below));
    let p = &paragraphs[unit.start];
    match p.place.cell {
        None => Block {
            lines: p.layout.lines.iter().map(|l| l.height).collect(),
            space_before: p.space_before + above + p.title.as_ref().map_or(0, |t| t.space_before),
            space_after: p.space_after + below,
            keep_with_next: p.keep_with_next,
            width: p.place.body,
            page_break: p.page_break,
            notes,
            title: p
                .title
                .as_ref()
                .map_or(0, |t| t.layout.height + t.space_after),
        },
        Some(cell) => {
            let space = look.table_space;
            let tallest = cells.iter().map(|c| c.layout.height).max().unwrap_or(0);
            Block {
                lines: vec![tallest + 2 * look.cell_padding],
                space_before: if cell.index == 0 { space } else { 0 } + above,
                space_after: if cell.last { space } else { 0 } + below,
                keep_with_next: cell.index == 0 && !cell.last,
                width: p.place.body,
                page_break: None,
                notes,
                title: 0,
            }
        }
    }
}

/// Lays out again, at other widths, the units of a story's paragraphs
/// that pouring puts on pages whose bodies are wider or narrower than
/// they were laid out for (project owner, 2026-11-01, review dkvf0b3a):
/// a unit starting on such a page at that width, a paragraph crossing
/// onto one from that page's first line. What it lays out it keeps, by
/// the unit and how it's set, for pouring to ask again; a block that
/// lands on its own width is never asked about.
pub struct Setter<'a> {
    document: &'a Document,
    sheet: &'a StyleSheet,
    fonts: &'a Fonts,
    hyphenation: &'a text::Hyphenation,
    /// The story's places at each width asked for, by paragraph.
    flows: HashMap<i64, HashMap<ObjectId, story::Place>>,
    /// The footnotes poured, by their IDs: the notes the lines of a unit
    /// set again name.
    index: HashMap<ObjectId, usize>,
    /// What each unit was set as, by the unit and how: its paragraphs.
    made: HashMap<(usize, Widths), Vec<ParagraphLayout>>,
}

impl<'a> Setter<'a> {
    /// A setter of `document`'s story in `sheet`, laid out in `fonts`,
    /// hyphenated by `hyphenation`, as its paragraphs were.
    pub fn new(
        document: &'a Document,
        sheet: &'a StyleSheet,
        fonts: &'a Fonts,
        hyphenation: &'a text::Hyphenation,
    ) -> Setter<'a> {
        Setter {
            document,
            sheet,
            fonts,
            hyphenation,
            flows: HashMap::new(),
            made: HashMap::new(),
            index: HashMap::new(),
        }
    }

    /// The setter, the footnotes poured being those `index` numbers.
    pub fn with_notes(mut self, index: HashMap<ObjectId, usize>) -> Setter<'a> {
        self.index = index;
        self
    }

    /// Unit `u` of `units`, the [`units`] of `paragraphs`, set as `set`
    /// says: from each line in it on, at its width; the first from 0. Its
    /// paragraphs, laid out so, as a table's row's cells, a paragraph's
    /// lines spliced, or a rule's paragraph as it was.
    fn unit(
        &mut self,
        paragraphs: &[ParagraphLayout],
        units: &[Range<usize>],
        u: usize,
        set: &[(usize, i64)],
    ) -> &[ParagraphLayout] {
        let key = (u, set.to_vec());
        if !self.made.contains_key(&key) {
            let made = self.lay_out(paragraphs, &units[u], set);
            self.made.insert(key.clone(), made);
        }
        &self.made[&key]
    }

    /// The paragraphs of `unit` laid out as `set` says.
    fn lay_out(
        &mut self,
        paragraphs: &[ParagraphLayout],
        unit: &Range<usize>,
        set: &[(usize, i64)],
    ) -> Vec<ParagraphLayout> {
        let (document, sheet, fonts, hyphenation) =
            (self.document, self.sheet, self.fonts, self.hyphenation);
        let mut out: Vec<ParagraphLayout> = Vec::with_capacity(unit.len());
        for k in unit.clone() {
            let original = &paragraphs[k];
            let mut laid: Option<ParagraphLayout> = None;
            for &(line, width) in set {
                // Set from its start at the width it was laid out for, it's
                // as it was laid out, as pouring took its lines.
                if laid.is_none() && width == original.place.body {
                    laid = Some(original.clone());
                    continue;
                }
                // A footnote's paragraph keeps the width it was laid out at.
                if original.place.foot {
                    continue;
                }
                let places = self.flows.entry(width).or_insert_with(|| {
                    story::flow(document, sheet, width)
                        .entries
                        .into_iter()
                        .map(|e| (e.id, e.place))
                        .collect()
                });
                let Some(place) = places.get(&original.id) else {
                    continue;
                };
                let mut place = place.clone();
                // Rules go with the paragraph after them, as they were laid
                // out, on the page that's theirs.
                place.rules = original.place.rules.clone();
                place.rules_after = original.place.rules_after.clone();
                laid = Some(match laid {
                    None => {
                        story::lay_out_at(document, original.id, &place, sheet, fonts, hyphenation)
                    }
                    Some(mut before) => {
                        let from = before
                            .layout
                            .lines
                            .get(line)
                            .map_or(usize::MAX, |l| l.range.start);
                        let rest = story::lay_out_from(
                            document,
                            original.id,
                            &place,
                            sheet,
                            fonts,
                            hyphenation,
                            from,
                        );
                        if rest.layout.lines.first().map(|l| l.range.start) == Some(from) {
                            before.splice(line, rest);
                        }
                        before
                    }
                });
            }
            out.push(laid.unwrap_or_else(|| original.clone()));
        }
        out
    }

    /// The lines of unit `u` of `units`, the [`units`] of `paragraphs`, as
    /// `set` sets them, by height, and the footnotes they name: as
    /// [`paginate`]'s `set` asks.
    pub fn lines(
        &mut self,
        paragraphs: &[ParagraphLayout],
        units: &[Range<usize>],
        u: usize,
        set: &[(usize, i64)],
    ) -> Lines {
        if units[u].is_empty() {
            // A rule is as tall at any width.
            return vec![self.sheet.blocks.hairline.max(1)].into();
        }
        let look = &self.sheet.blocks;
        let laid = self.unit(paragraphs, units, u, set).to_vec();
        let block = block(
            &laid,
            std::slice::from_ref(&(0..laid.len())),
            0,
            look,
            &self.index,
        );
        Lines {
            heights: block.lines,
            notes: block.notes,
        }
    }

    /// `paragraphs` and their `blocks` as `pages` poured them: each unit
    /// of `units` that's on a page of another width than it was laid out
    /// for set as it is there, page by page, as pouring set it. Returns
    /// each unit so set, with its block and its paragraphs as they were,
    /// so they can be put back.
    pub fn settle(
        &mut self,
        chain: &Chain,
        pages: &[Filled],
        paragraphs: &mut [ParagraphLayout],
        units: &[Range<usize>],
        blocks: &mut [Block],
    ) -> Vec<Reset> {
        // How each unit's lines are set on the pages it's on, for those
        // set other than as they came: the block followed, the width of
        // the page it starts on, and where that changes after.
        let mut sets: Vec<(usize, Widths)> = Vec::new();
        let mut following: (usize, i64, Widths) = (usize::MAX, 0, Vec::new());
        let mut done = |(u, first, changes): (usize, i64, Widths)| {
            if u < blocks.len() && (first != blocks[u].width || !changes.is_empty()) {
                let mut set = vec![(0, first)];
                set.extend(changes);
                sets.push((u, set));
            }
        };
        for page in pages {
            let width = chain.frame(page.style).width;
            for piece in &page.pieces {
                if following.0 == piece.block {
                    let last = following.2.last().map_or(following.1, |&(_, w)| w);
                    if last != width {
                        following.2.push((piece.lines.start, width));
                    }
                } else {
                    done(std::mem::replace(
                        &mut following,
                        (piece.block, width, Vec::new()),
                    ));
                }
            }
        }
        done(following);
        let mut out = Vec::new();
        for (u, set) in sets {
            if units[u].is_empty() {
                continue;
            }
            let laid = self.unit(paragraphs, units, u, &set).to_vec();
            let unit = units[u].clone();
            let whole = 0..laid.len();
            let units_of = std::slice::from_ref(&whole);
            let mut block = block(&laid, units_of, 0, &self.sheet.blocks, &self.index);
            // It stays the block it was, but for its lines.
            block.width = blocks[u].width;
            let was = paragraphs[unit.clone()].to_vec();
            paragraphs[unit].clone_from_slice(&laid);
            out.push(Reset {
                unit: u,
                block: std::mem::replace(&mut blocks[u], block),
                paragraphs: was,
            });
        }
        out
    }
}

/// `paragraphs`, laid out in `document`'s story in `sheet`, and their
/// `blocks`, poured into pages of `sheet`'s page styles along `chain`,
/// the footnotes among them, `notes`, at the foot of the pages their marks
/// fall on: those that fall on a page of another width than they were
/// laid out for are set again there, and `paragraphs` and `blocks` hold
/// them as they're poured. Given `resume`, pouring takes up the pages
/// before an edit ([`paginate_with`]). Returns the pages, and each unit
/// set again with its block and paragraphs as they were, to put back
/// before pouring again.
#[allow(
    clippy::too_many_arguments,
    reason = "a story, laid out, and its pages"
)]
pub fn pour(
    document: &Document,
    sheet: &StyleSheet,
    fonts: &Fonts,
    hyphenation: &text::Hyphenation,
    chain: &Chain,
    paragraphs: &mut [ParagraphLayout],
    units: &[Range<usize>],
    blocks: &mut [Block],
    notes: &Notes,
    resume: Option<&Resume<'_>>,
) -> (Vec<Filled>, Vec<Reset>) {
    let mut setter =
        Setter::new(document, sheet, fonts, hyphenation).with_notes(notes.index.clone());
    let poured = notes.poured();
    let footnotes = footnotes(sheet, &poured);
    let mut pages = paginate_with(
        chain,
        blocks,
        &footnotes,
        &mut |u, set| setter.lines(paragraphs, units, u, set),
        resume,
    );
    // Footnotes numbered by page take their pages' numbers, and the
    // paragraphs whose marks' numbers change are laid out again with
    // them; where that changes their lines, the pages are poured again,
    // a few times at most, from the page the first is on.
    for _ in 0..PAGE_NUMBERING_ROUNDS {
        let Some(first) = numbered_by_page(
            document,
            sheet,
            fonts,
            hyphenation,
            &pages,
            paragraphs,
            units,
            blocks,
            notes,
        ) else {
            break;
        };
        let before = pages.clone();
        let from = resume_page(&before, blocks, first);
        let again = from.map(|from| Resume {
            before: &before,
            from,
            blocks: (first, blocks.len(), blocks.len()),
            notes: (0, 0, 0),
        });
        pages = paginate_with(
            chain,
            blocks,
            &footnotes,
            &mut |u, set| setter.lines(paragraphs, units, u, set),
            again.as_ref(),
        );
    }
    let was = setter.settle(chain, &pages, paragraphs, units, blocks);
    (pages, was)
}

/// How many times pouring is done again at most for footnotes numbered
/// by page whose marks' new numbers change their paragraphs' lines.
const PAGE_NUMBERING_ROUNDS: usize = 3;

/// Gives the marks of footnotes numbered by page in `paragraphs`, poured
/// into `pages`, their pages' numbers, each counting from the first on
/// its page, as their series writes numbers, and the notes' own numbers
/// before their text the same: the paragraphs whose numbers change are
/// laid out again with them, and their blocks made again (M3's W4;
/// project owner, review 65vs1375). Returns the first block whose lines
/// changed, if one did, for pouring again.
#[allow(
    clippy::too_many_arguments,
    reason = "a story, laid out, and its pages"
)]
fn numbered_by_page(
    document: &Document,
    sheet: &StyleSheet,
    fonts: &Fonts,
    hyphenation: &text::Hyphenation,
    pages: &[Filled],
    paragraphs: &mut [ParagraphLayout],
    units: &[Range<usize>],
    blocks: &mut [Block],
    notes: &Notes,
) -> Option<usize> {
    let by_page = |s: &story::NoteSeries| s.restart == story::Restart::Page;
    if notes.notes.is_empty() || !(by_page(sheet.footnotes()) || sheet.notes.iter().any(by_page)) {
        return None;
    }
    // Each footnote numbered by page, and its number on its mark's page.
    let mut numbers: HashMap<ObjectId, String> = HashMap::new();
    for page in pages {
        let mut counts: Vec<((Option<ObjectId>, String), i64)> = Vec::new();
        for piece in page.notes.iter().filter(|q| q.lines.start == 0) {
            let Some(laid) = notes.notes.get(piece.note) else {
                continue;
            };
            let series = document
                .block(laid.id)
                .map_or_else(|| sheet.footnotes(), |b| sheet.series_of(&b.props));
            if series.restart != story::Restart::Page {
                continue;
            }
            let key = (series.id, series.name.clone());
            let n = match counts.iter_mut().find(|c| c.0 == key) {
                Some(c) => {
                    c.1 += 1;
                    c.1
                }
                None => {
                    counts.push((key, 1));
                    1
                }
            };
            numbers.insert(laid.id, series.numbering.number(n));
        }
    }
    if numbers.is_empty() {
        return None;
    }
    let mut first: Option<usize> = None;
    for k in 0..paragraphs.len() {
        let p = &paragraphs[k];
        let mut place = p.place.clone();
        if p.place.foot {
            // A note's number before its first paragraph.
            let Some(note) = p.place.note.filter(|_| p.marker.is_some()) else {
                continue;
            };
            let Some(number) = numbers.get(&note) else {
                continue;
            };
            let series = document
                .block(note)
                .map_or_else(|| sheet.footnotes(), |b| sheet.series_of(&b.props));
            let marker = series.marker(number);
            if place.marker.as_ref() == Some(&marker) {
                continue;
            }
            place.marker = Some(marker);
        } else {
            let mut changed = false;
            for (note, number) in &mut place.marks {
                if let Some(now) = numbers.get(note)
                    && now != number
                {
                    number.clone_from(now);
                    changed = true;
                }
            }
            if !changed {
                continue;
            }
        }
        let laid = story::lay_out_at(document, p.id, &place, sheet, fonts, hyphenation);
        let heights =
            |p: &ParagraphLayout| -> Vec<i64> { p.layout.lines.iter().map(|l| l.height).collect() };
        let moved = heights(p) != heights(&laid);
        let main = !p.place.foot;
        paragraphs[k] = laid;
        if main {
            let u = units.partition_point(|r| r.end <= k);
            if u < units.len() && units[u].contains(&k) {
                let mut block = block(paragraphs, units, u, &sheet.blocks, &notes.index);
                block.width = blocks[u].width;
                block.space_before = blocks[u].space_before;
                blocks[u] = block;
                if moved {
                    first = Some(first.map_or(u, |f| f.min(u)));
                }
            }
        }
    }
    first
}

/// Where each laid-out paragraph's text, its list item's marker, and the
/// heading set over it belong in the document's [`Structure`], by block
/// index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// Each paragraph's block.
    pub text: Vec<u32>,
    /// Each paragraph's marker's block, if it has a marker.
    pub marker: Vec<Option<u32>>,
    /// The block of the heading set over each paragraph, if one is.
    pub title: Vec<Option<u32>>,
}

fn rgb((r, g, b): (u8, u8, u8)) -> Color {
    Color::rgb(r, g, b)
}

/// The top and bottom of what `piece` shows, down from the page body's
/// top: where its first line starts and its last ends.
fn extent(piece: &Piece, blocks: &[Block]) -> (i64, i64) {
    let lines = &blocks[piece.block].lines;
    (
        piece.y,
        piece.y + lines[piece.lines.clone()].iter().sum::<i64>(),
    )
}

/// The pictures a document shows, decoded, by their IDs in its file, for
/// drawing where its text places them.
pub type Pictures = HashMap<String, scene::Image>;

/// A story's laid-out paragraphs as they're poured: the paragraphs, what
/// each block poured holds of them ([`units`]), the blocks ([`blocks`]),
/// and the pictures their text shows.
#[derive(Clone, Copy, Debug)]
pub struct Poured<'a> {
    /// The paragraphs, in reading order.
    pub paragraphs: &'a [ParagraphLayout],
    /// What each block holds of them.
    pub units: &'a [Range<usize>],
    /// The blocks.
    pub blocks: &'a [Block],
    /// The pictures, by ID; one that isn't here is drawn as a tint the
    /// look gives.
    pub pictures: &'a Pictures,
}

/// The pictures on `lines` of paragraph `p`, drawn with the first line's
/// top left at `origin`, as its text is: each standing on its line's
/// baseline, with its alternative text, in the document's structure in
/// `block`, where its character is. A picture that isn't in `pictures` is
/// a tint, as `look` says.
fn paint_pictures(
    p: &ParagraphLayout,
    lines: Range<usize>,
    origin: Point,
    block: Option<u32>,
    pictures: &Pictures,
    look: &story::Blocks,
) -> Vec<Item> {
    let mut items = Vec::new();
    let Some(top) = p.layout.lines.get(lines.start).map(|l| l.top) else {
        return items;
    };
    for line in &p.layout.lines[lines] {
        for placed in &line.objects {
            let Some(picture) = p.pictures.iter().find(|q| q.offset == placed.offset) else {
                continue;
            };
            let rect = scene::Rect::new(
                origin.x + placed.x,
                origin.y + line.baseline - top - placed.height,
                placed.width,
                placed.height,
            );
            items.push(match pictures.get(&picture.id) {
                Some(image) => Item::Image {
                    image: image.clone(),
                    rect,
                    alt: picture.alt.clone(),
                    source: block.map(|block| scene::Source {
                        block,
                        offset: placed.offset,
                    }),
                },
                None => Item::Fill {
                    path: scene::Path::rect(rect.x, rect.y, rect.width, rect.height),
                    color: rgb(look.missing_picture),
                },
            });
        }
    }
    items
}

/// The numbers of the notes' marks on `lines` of paragraph `p`, drawn with
/// the first line's top left at `origin`, as its text is: each where its
/// character stands, raised above the line's baseline, its glyphs in the
/// document's structure in `block`.
fn paint_marks(
    p: &ParagraphLayout,
    lines: Range<usize>,
    origin: Point,
    block: Option<u32>,
    fonts: &Fonts,
) -> Vec<Item> {
    let mut items = Vec::new();
    if p.marks.is_empty() {
        return items;
    }
    let Some(top) = p.layout.lines.get(lines.start).map(|l| l.top) else {
        return items;
    };
    for line in &p.layout.lines[lines] {
        for placed in &line.objects {
            let Some(mark) = p.marks.iter().find(|m| m.offset == placed.offset) else {
                continue;
            };
            let Some(first) = mark.number.lines.first() else {
                continue;
            };
            let at = Point::new(
                origin.x + placed.x,
                origin.y + line.baseline - top - mark.rise - first.baseline,
            );
            let color = rgb(mark.color);
            items.extend(mark.number.paint(fonts, at, block, |_| color));
        }
    }
    items
}

/// The lines through `lines` of `p`'s text where its spans are struck
/// through, in their text's colour, with the first line's top left at
/// `at`.
fn decorations(p: &ParagraphLayout, lines: Range<usize>, at: Point, fonts: &Fonts) -> Vec<Item> {
    if p.decorations.iter().all(|d| *d == Decoration::NONE) {
        return Vec::new();
    }
    p.layout.decorations(
        fonts,
        lines,
        at,
        |span| p.decorations.get(span).copied().unwrap_or(Decoration::NONE),
        |span| p.colors.get(span).map_or(Color::BLACK, |c| rgb(*c)),
    )
}

/// How wide a task's box is, by a line `ascent` tall above its baseline.
fn task_side(ascent: i64) -> i64 {
    (ascent * 7 / 10).max(1)
}

/// A task's box, checked if it's `done`, its right edge and the baseline of
/// a line `ascent` tall at `at`: a square outline sitting on the baseline,
/// as tall as a small letter is and a little more, with a tick in it when
/// it's done. Both are decoration, outside the reading order.
fn task_box(at: Point, ascent: i64, done: bool) -> Vec<Item> {
    use scene::Segment;
    let side = task_side(ascent);
    let (x, y) = (at.x - side, at.y - side + side / 10);
    let mut items = vec![Item::Stroke {
        path: scene::Path::rect(x, y, side, side),
        width: (side / 10).max(1),
        color: Color::BLACK,
    }];
    if done {
        let p = |fx: i64, fy: i64| Point::new(x + side * fx / 100, y + side * fy / 100);
        items.push(Item::Stroke {
            path: scene::Path(vec![
                Segment::MoveTo(p(22, 52)),
                Segment::LineTo(p(42, 74)),
                Segment::LineTo(p(78, 28)),
            ]),
            width: (side / 8).max(1),
            color: Color::BLACK,
        });
    }
    items
}

/// The pieces of one page, `pieces`, drawn with the page body's top left
/// at `origin`: each paragraph's lines, with their list markers, the bars
/// of quotes, the tints of code and the rules of tables, as `look` says.
/// Glyph runs point into the document's structure where `sources` says.
pub fn paint_page(
    look: &story::Blocks,
    poured: Poured<'_>,
    pieces: &[Piece],
    origin: Point,
    fonts: &Fonts,
    sources: Option<&Sources>,
) -> Vec<Item> {
    let Poured {
        paragraphs,
        units,
        blocks,
        pictures,
    } = poured;
    let mut back = Vec::new();
    let mut front = Vec::new();
    let fill = |x: i64, y: i64, w: i64, h: i64, color: Color| Item::Fill {
        path: scene::Path::rect(origin.x + x, origin.y + y, w, h),
        color,
    };
    // Quotes' bars, each from its first piece on the page to its last.
    let mut bars: Vec<(ObjectId, i64, i64, i64)> = Vec::new();
    for piece in pieces {
        let unit = &units[piece.block];
        let (top, bottom) = extent(piece, blocks);
        let quotes = match rule_at(paragraphs, units, piece.block) {
            Some(rule) => &rule.quotes,
            None if unit.is_empty() => continue,
            None => &paragraphs[unit.start].place.quotes,
        };
        for &(quote, x) in quotes {
            match bars.iter_mut().find(|b| b.0 == quote) {
                Some(bar) => bar.3 = bar.3.max(bottom),
                None => bars.push((quote, x, top, bottom)),
            }
        }
    }
    let bar = look.quote_bar;
    for (_, x, top, bottom) in bars {
        back.push(fill(x, top, bar, bottom - top, rgb(look.quote_color)));
    }
    let color = |p: &ParagraphLayout| {
        let colors = p.colors.clone();
        move |span: usize| colors.get(span).map_or(Color::BLACK, |c| rgb(*c))
    };
    let tint = rgb(look.code_tint);
    for piece in pieces {
        let unit = units[piece.block].clone();
        if unit.is_empty() {
            // A rule across the text: a hairline across its column, in
            // the colour of a table's rules.
            if let Some(rule) = rule_at(paragraphs, units, piece.block) {
                let height = blocks[piece.block].lines[0];
                back.push(fill(
                    rule.indent,
                    piece.y,
                    rule.width,
                    height,
                    rgb(look.rule_color),
                ));
            }
            continue;
        }
        let first = &paragraphs[unit.start];
        if let Some(cell) = first.place.cell {
            // A table's row: its cells side by side, and its rules.
            let height = blocks[piece.block].lines[0];
            let pad = look.cell_padding;
            let left = cell.x - i64::from(cell.column) * cell.width;
            let width = i64::from(cell.columns) * cell.width;
            let rule = look.rule;
            let rule_at = |y: i64, w: i64, c| fill(left, y - w / 2, width, w.max(1), c);
            if cell.index == 0 {
                back.push(rule_at(piece.y, rule, rgb(look.rule_color)));
                back.push(rule_at(piece.y + height, rule / 2, rgb(look.rule_color)));
            } else if cell.last {
                back.push(rule_at(piece.y + height, rule, rgb(look.rule_color)));
            } else {
                back.push(rule_at(
                    piece.y + height,
                    look.hairline,
                    rgb(look.hairline_color),
                ));
            }
            for k in unit {
                let p = &paragraphs[k];
                let at = Point::new(origin.x + p.x(), origin.y + piece.y + pad);
                let block = sources.map(|s| s.text[k]);
                front.extend(p.layout.paint(fonts, at, block, color(p)));
                front.extend(decorations(p, 0..p.layout.lines.len(), at, fonts));
                front.extend(paint_pictures(
                    p,
                    0..p.layout.lines.len(),
                    at,
                    block,
                    pictures,
                    look,
                ));
                front.extend(paint_marks(p, 0..p.layout.lines.len(), at, block, fonts));
            }
            continue;
        }
        let k = unit.start;
        let p = first;
        let lines = &p.layout.lines;
        let top = lines[piece.lines.start].top;
        let (y0, y1) = extent(piece, blocks);
        if p.code {
            let pad = p.inset;
            let above = if piece.lines.start == 0 { pad } else { 0 };
            let below = if piece.lines.end == lines.len() {
                pad
            } else {
                0
            };
            back.push(fill(
                p.place.indent,
                y0 - above,
                p.place.width,
                y1 - y0 + above + below,
                tint,
            ));
        }
        // Code in runs, on the same tint.
        for range in &p.inline_code {
            for rect in p.layout.selection(range.clone()) {
                let Some(line) = lines.iter().position(|l| l.top == rect.y) else {
                    continue;
                };
                if !piece.lines.contains(&line) {
                    continue;
                }
                back.push(fill(
                    p.x() + rect.x,
                    piece.y + rect.y - top,
                    rect.width,
                    rect.height,
                    tint,
                ));
            }
        }
        // A task's box, before its marker if it has one too.
        let mut gutter = p.place.gutter - p.place.gap;
        if let Some(done) = p.place.task
            && piece.lines.start == 0
            && let Some(l) = lines.first()
        {
            let baseline = Point::new(origin.x + gutter, origin.y + piece.y + l.baseline);
            front.extend(task_box(baseline, l.ascent, done));
            gutter -= task_side(l.ascent) + p.place.gap;
        }
        if let Some(marker) = &p.marker
            && piece.lines.start == 0
            && let (Some(m), Some(l)) = (marker.lines.first(), lines.first())
        {
            let x = gutter - m.width;
            let y = piece.y + l.baseline - m.baseline;
            front.extend(marker.paint(
                fonts,
                Point::new(origin.x + x, origin.y + y),
                sources.and_then(|s| s.marker[k]),
                |_| Color::BLACK,
            ));
        }
        // A heading set over it, across the body above its first line.
        if let Some(title) = &p.title
            && piece.lines.start == 0
        {
            let room = blocks[piece.block].title;
            let at = Point::new(origin.x, origin.y + piece.y - room);
            let color = rgb(title.color);
            front.extend(title.layout.paint(
                fonts,
                at,
                sources.and_then(|s| s.title[k]),
                move |_| color,
            ));
        }
        let at = Point::new(origin.x + p.x(), origin.y + piece.y);
        let block = sources.map(|s| s.text[k]);
        front.extend(
            p.layout
                .paint_lines(fonts, piece.lines.clone(), at, block, color(p)),
        );
        front.extend(decorations(p, piece.lines.clone(), at, fonts));
        front.extend(paint_pictures(
            p,
            piece.lines.clone(),
            at,
            block,
            pictures,
            look,
        ));
        front.extend(paint_marks(p, piece.lines.clone(), at, block, fonts));
    }
    back.extend(front);
    back
}

/// Page `n` of `pages`, as it's printed, in `styles`, the sheet's: its
/// number in its style's numbering.
pub fn label(styles: &[PageStyle], pages: &[Filled], n: usize) -> String {
    let page = &pages[n];
    page_style(styles, page.style).number(page.number)
}

/// The page style `k` of `styles`, or the first, or A4.
fn page_style(styles: &[PageStyle], k: usize) -> PageStyle {
    styles
        .get(k)
        .or(styles.first())
        .copied()
        .unwrap_or_else(|| {
            let mm = text::units::MILLIMETRE;
            PageStyle::new(210 * mm, 297 * mm, 0, 0, 0, 0)
        })
}

/// The lines of footnote `laid` that `piece` places, the page's notes
/// starting `top` down its body: as pieces of the note's blocks, each down
/// from the body's top.
pub fn note_pieces(laid: &LaidNote, piece: &NotePiece, top: i64) -> Vec<Piece> {
    let mut y = top + piece.y;
    let mut pieces = Vec::new();
    for (u, block) in laid.blocks.iter().enumerate() {
        let start = laid.starts[u];
        let end = start + block.lines.len();
        let (a, z) = (piece.lines.start.max(start), piece.lines.end.min(end));
        if a >= z {
            continue;
        }
        let space = if a == start { laid.spaces[u] } else { 0 };
        pieces.push(Piece {
            block: u,
            lines: a - start..z - start,
            y: y + space,
        });
        y += laid.note.lines[a..z].iter().sum::<i64>();
    }
    pieces
}

/// The footnotes at page `filled`'s foot, drawn as [`paint_page`] draws a
/// story, the body's top left at `origin`, in a body `height` tall: the
/// rule over them, a hairline `rule` long at the start edge in the middle
/// of its room, and their lines, each note's blocks as `notes` has them.
#[allow(
    clippy::too_many_arguments,
    reason = "a page's notes, laid out, and where they're drawn"
)]
pub fn paint_notes(
    look: &story::Blocks,
    paragraphs: &[ParagraphLayout],
    notes: &Notes,
    filled: &Filled,
    origin: Point,
    height: i64,
    rule: i64,
    fonts: &Fonts,
    pictures: &Pictures,
    sources: Option<&Sources>,
) -> Vec<Item> {
    let mut items = Vec::new();
    if filled.notes.is_empty() {
        return items;
    }
    let top = height - filled.notes_height;
    if rule > 0 {
        items.push(Item::Fill {
            path: scene::Path::rect(
                origin.x,
                origin.y + top + look.rule_space,
                rule,
                look.hairline.max(1),
            ),
            color: rgb(look.rule_color),
        });
    }
    for piece in &filled.notes {
        let Some(laid) = notes.notes.get(piece.note) else {
            continue;
        };
        let pieces = note_pieces(laid, piece, top);
        items.extend(paint_page(
            look,
            Poured {
                paragraphs,
                units: &laid.units,
                blocks: &laid.blocks,
                pictures,
            },
            &pieces,
            origin,
            fonts,
            sources,
        ));
    }
    items
}

/// `pages` of `paragraphs`, as [`paginate`] poured their [`blocks`] and
/// [`notes`], drawn on white pages of their styles among `sheet`'s: each
/// its style's size, its body within its margins, mirrored on a
/// left-hand page where its style mirrors them, and labelled with its
/// number as its style writes numbers, for a PDF reader to show. A blank
/// page shows nothing. Blocks look as the sheet says, pictures are drawn
/// where their text shows them, and footnotes at the foot of their pages
/// under a rule as long as their series says.
pub fn draw(
    sheet: &StyleSheet,
    paragraphs: &[ParagraphLayout],
    pages: &[Filled],
    fonts: &Fonts,
    pictures: &Pictures,
) -> Vec<Page> {
    let (styles, look) = (&sheet.pages, &sheet.blocks);
    let units = units(paragraphs);
    let blocks = blocks(paragraphs, look);
    let notes = notes(paragraphs, look);
    let rule = sheet.footnotes().separator;
    let (_, sources) = tagged(paragraphs);
    pages
        .iter()
        .map(|filled| {
            let style = page_style(styles, filled.style);
            let mut page = Page::new(style.width, style.height);
            page.label = Some(scene::PageLabel {
                text: style.number(filled.number),
                number: filled.number,
                form: match style.numbers {
                    story::Numbering::LowerRoman => scene::NumberForm::LowerRoman,
                    story::Numbering::UpperRoman => scene::NumberForm::UpperRoman,
                    story::Numbering::LowerAlpha => scene::NumberForm::LowerAlpha,
                    story::Numbering::UpperAlpha => scene::NumberForm::UpperAlpha,
                    story::Numbering::Decimal | story::Numbering::Bullet => {
                        scene::NumberForm::Decimal
                    }
                },
            });
            page.fill_background(Color::WHITE);
            page.items.extend(paint_page(
                look,
                Poured {
                    paragraphs,
                    units: &units,
                    blocks: &blocks,
                    pictures,
                },
                &filled.pieces,
                Point::new(style.left_of(filled.number), style.top),
                fonts,
                Some(&sources),
            ));
            page.items.extend(paint_notes(
                look,
                paragraphs,
                &notes,
                filled,
                Point::new(style.left_of(filled.number), style.top),
                style.body_height(),
                rule,
                fonts,
                pictures,
                Some(&sources),
            ));
            page
        })
        .collect()
}

/// The structure of `paragraphs`: each a paragraph, a heading, code or a
/// table's cell, in order, nested in the lists, quotes and tables around
/// it.
pub fn structure(paragraphs: &[ParagraphLayout]) -> Structure {
    tagged(paragraphs).0
}

/// The structure of `paragraphs`, and where each one's text and marker go
/// in it. A list item is its label, its marker, and its body; a table's
/// cells are in its rows.
pub fn tagged(paragraphs: &[ParagraphLayout]) -> (Structure, Sources) {
    fn push(structure: &mut Structure, role: Role, parent: Option<u32>) -> u32 {
        structure.blocks.push(role);
        structure.parents.push(parent);
        structure.blocks.len() as u32 - 1
    }
    let mut structure = Structure::default();
    let mut sources = Sources::default();
    // The containers open, outermost first: each with the block what's in
    // it goes into.
    let mut open: Vec<(ObjectId, u32)> = Vec::new();
    for p in paragraphs {
        let path = &p.place.path;
        let common = open
            .iter()
            .zip(path)
            .take_while(|(o, a)| o.0 == a.id)
            .count();
        open.truncate(common);
        let innermost_item = path.iter().rposition(|a| a.kind == Kind::Item);
        let mut label = None;
        for (i, a) in path.iter().enumerate().skip(common) {
            let parent = open.last().map(|o| o.1);
            let into = match a.kind {
                Kind::List => push(&mut structure, Role::List { ordered: a.ordered }, parent),
                Kind::Item => {
                    let item = push(&mut structure, Role::ListItem, parent);
                    if Some(i) == innermost_item && p.marker.is_some() {
                        label = Some(push(&mut structure, Role::Label, Some(item)));
                    }
                    push(&mut structure, Role::ListBody, Some(item))
                }
                Kind::Quote => push(&mut structure, Role::Quote, parent),
                Kind::Table => push(&mut structure, Role::Table, parent),
                Kind::Row => push(&mut structure, Role::Row, parent),
                Kind::Note => push(&mut structure, Role::Note, parent),
                // A rule holds nothing, so is around nothing.
                Kind::Rule => continue,
            };
            open.push((a.id, into));
        }
        let role = match (p.place.cell, p.heading) {
            (Some(cell), _) => Role::Cell {
                header: cell.index == 0,
            },
            (None, _) if p.code => Role::Code,
            (None, _) if p.figure => Role::Figure,
            (None, Some(level)) => Role::Heading(level),
            (None, None) => Role::Paragraph,
        };
        let parent = open.last().map(|o| o.1);
        // A note's number, hanging before its first paragraph, is the
        // note's label.
        if label.is_none() && p.marker.is_some() && p.place.note.is_some() {
            label = Some(push(&mut structure, Role::Label, parent));
        }
        // A heading set over it, before it.
        let title = p
            .place
            .title
            .as_ref()
            .map(|&(_, level)| push(&mut structure, Role::Heading(level), parent));
        sources.title.push(title);
        sources.text.push(push(&mut structure, role, parent));
        sources.marker.push(label);
    }
    (structure, sources)
}

/// A document drawn in pages, and its structure, which the pages' glyph
/// runs point into.
#[derive(Clone, Debug)]
pub struct Pages {
    /// The pages.
    pub pages: Vec<Page>,
    /// The document's blocks in reading order.
    pub structure: Structure,
}

/// `document`'s story in automatic pages of its sheet's page styles:
/// laid out, poured and drawn, its pictures as the tint for those
/// missing.
pub fn automatic(document: &Document, sheet: &StyleSheet, fonts: &Fonts) -> Pages {
    automatic_with(document, sheet, fonts, &Pictures::new())
}

/// `document`'s story in automatic pages of its sheet's page styles, as
/// [`automatic`] draws it, with `pictures`.
pub fn automatic_with(
    document: &Document,
    sheet: &StyleSheet,
    fonts: &Fonts,
    pictures: &Pictures,
) -> Pages {
    let hyphenation = text::Hyphenation::new();
    let width = sheet.settled_page().body_width();
    let mut paragraphs = story::lay_out_paged(document, sheet, fonts, width);
    let units = units(&paragraphs);
    let mut blocks = blocks(&paragraphs, &sheet.blocks);
    let notes = notes(&paragraphs, &sheet.blocks);
    let chain = Chain::of(sheet);
    let (pages, _) = pour(
        document,
        sheet,
        fonts,
        &hyphenation,
        &chain,
        &mut paragraphs,
        &units,
        &mut blocks,
        &notes,
        None,
    );
    Pages {
        pages: draw(sheet, &paragraphs, &pages, fonts, pictures),
        structure: structure(&paragraphs),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The width the tests' blocks are set at, and their pages' bodies are.
    const WIDTH: i64 = 100;

    fn para(lines: usize) -> Block {
        Block {
            lines: vec![10; lines],
            space_before: 0,
            space_after: 0,
            keep_with_next: false,
            width: WIDTH,
            page_break: None,
            notes: Vec::new(),
            title: 0,
        }
    }

    fn heading() -> Block {
        Block {
            lines: vec![20],
            space_before: 5,
            space_after: 5,
            keep_with_next: true,
            ..para(1)
        }
    }

    /// `blocks` poured into pages of one style, whose bodies are `height`
    /// tall: each page's pieces.
    fn paginate(height: i64, blocks: &[Block]) -> Vec<Vec<Piece>> {
        let chain = Chain {
            frames: vec![Frame {
                width: WIDTH,
                height,
                next: 0,
            }],
            first: 0,
            breaks: true,
            two_sided: false,
        };
        super::paginate(&chain, blocks, &mut |_, _| panic!("set at its width"))
            .into_iter()
            .map(|p| p.pieces)
            .collect()
    }

    /// Each page's pieces as (block, first line, end line, y).
    fn shape(pages: &[Vec<Piece>]) -> Vec<Vec<(usize, usize, usize, i64)>> {
        pages
            .iter()
            .map(|p| {
                p.iter()
                    .map(|q| (q.block, q.lines.start, q.lines.end, q.y))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn what_fits_stays_on_one_page() {
        let pages = paginate(100, &[para(3), para(4)]);
        assert_eq!(shape(&pages), [vec![(0, 0, 3, 0), (1, 0, 4, 30)]]);
        assert_eq!(shape(&paginate(100, &[])), [Vec::new()]);
    }

    #[test]
    fn a_paragraph_breaks_between_lines() {
        // Ten lines on a page that holds six.
        let pages = paginate(60, &[para(10)]);
        assert_eq!(shape(&pages), [vec![(0, 0, 6, 0)], vec![(0, 6, 10, 0)]]);
    }

    #[test]
    fn no_widows_no_orphans() {
        // A page that holds five: three lines used, two left. A paragraph
        // of three would leave one line for the next page: it all moves.
        let pages = paginate(50, &[para(3), para(3)]);
        assert_eq!(shape(&pages), [vec![(0, 0, 3, 0)], vec![(1, 0, 3, 0)]]);
        // Four lines used, one left: a paragraph never starts with one line
        // at the foot of a page.
        let pages = paginate(50, &[para(4), para(4)]);
        assert_eq!(shape(&pages), [vec![(0, 0, 4, 0)], vec![(1, 0, 4, 0)]]);
        // A paragraph of six on a page that holds five: four and two, not
        // five and one.
        let pages = paginate(50, &[para(6)]);
        assert_eq!(shape(&pages), [vec![(0, 0, 4, 0)], vec![(0, 4, 6, 0)]]);
    }

    #[test]
    fn headings_keep_with_what_follows() {
        // Six lines used of eight; the heading would fit, but nothing of
        // the paragraph after it would.
        let pages = paginate(80, &[para(6), heading(), para(4)]);
        assert_eq!(
            shape(&pages),
            [vec![(0, 0, 6, 0)], vec![(1, 0, 1, 0), (2, 0, 4, 25)]]
        );
        // Two headings in a row move together: both fit, but the second
        // would end the page.
        let pages = paginate(100, &[para(4), heading(), heading(), para(4)]);
        assert_eq!(
            shape(&pages),
            [
                vec![(0, 0, 4, 0)],
                vec![(1, 0, 1, 0), (2, 0, 1, 30), (3, 0, 4, 55)]
            ]
        );
    }

    #[test]
    fn a_heading_at_the_top_of_a_page_stays() {
        // Nothing of what follows fits after it, but moving it on wouldn't
        // help: it already starts its page. And a paragraph of three on
        // pages of two can't keep both rules: it fills the page.
        let pages = paginate(20, &[heading(), para(3)]);
        assert_eq!(
            shape(&pages),
            [vec![(0, 0, 1, 0)], vec![(1, 0, 2, 0)], vec![(1, 2, 3, 0)]]
        );
    }

    #[test]
    fn space_before_goes_at_the_top_of_a_page() {
        let spaced = Block {
            space_before: 15,
            ..para(2)
        };
        let pages = paginate(40, &[para(2), spaced.clone(), spaced]);
        assert_eq!(
            shape(&pages),
            [vec![(0, 0, 2, 0)], vec![(1, 0, 2, 0)], vec![(2, 0, 2, 0)]]
        );
    }

    #[test]
    fn a_line_taller_than_the_page_gets_one() {
        let tall = Block {
            lines: vec![500],
            ..para(1)
        };
        let pages = paginate(100, &[para(2), tall, para(1)]);
        assert_eq!(
            shape(&pages),
            [vec![(0, 0, 2, 0)], vec![(1, 0, 1, 0)], vec![(2, 0, 1, 0)]]
        );
    }

    /// A block that starts a page, as its break says.
    fn breaking(lines: usize, side: Side, style: Option<usize>, number: Option<i64>) -> Block {
        Block {
            page_break: Some(PageBreak {
                side,
                style,
                number,
            }),
            ..para(lines)
        }
    }

    /// `frames`, as (width, height, next), from the first.
    fn chain(frames: &[(i64, i64, usize)]) -> Chain {
        Chain {
            frames: frames
                .iter()
                .map(|&(width, height, next)| Frame {
                    width,
                    height,
                    next,
                })
                .collect(),
            first: 0,
            breaks: true,
            two_sided: false,
        }
    }

    /// The pieces of a page: their blocks and lines.
    type PieceLines = Vec<(usize, usize, usize)>;

    /// Each page's style, number, whether it's blank, and its pieces.
    fn pages_of(pages: &[Filled]) -> Vec<(usize, i64, bool, PieceLines)> {
        pages
            .iter()
            .map(|p| {
                (
                    p.style,
                    p.number,
                    p.blank,
                    p.pieces
                        .iter()
                        .map(|q| (q.block, q.lines.start, q.lines.end))
                        .collect(),
                )
            })
            .collect()
    }

    /// Pages of one width: nothing is set again.
    fn one_width(_: usize, _: &[(usize, i64)]) -> super::Lines {
        panic!("every page is one width")
    }

    #[test]
    fn a_forced_break_ends_the_page() {
        let blocks = [para(2), breaking(2, Side::Next, None, None)];
        assert_eq!(
            shape(&paginate(100, &blocks)),
            [vec![(0, 0, 2, 0)], vec![(1, 0, 2, 0)]]
        );
        // At a page's top already, it starts no other: its page is the one
        // it's at the top of.
        let blocks = [para(10), breaking(2, Side::Next, None, None)];
        assert_eq!(
            shape(&paginate(100, &blocks)),
            [vec![(0, 0, 10, 0)], vec![(1, 0, 2, 0)]]
        );
        // The first paragraph's break starts the first page.
        let blocks = [breaking(2, Side::Next, None, None)];
        assert_eq!(shape(&paginate(100, &blocks)), [vec![(0, 0, 2, 0)]]);
    }

    #[test]
    fn a_heading_never_jumps_a_break() {
        // Six lines used of ten; the heading fits, but the paragraph after
        // it wouldn't. It starts a page, so the heading stays.
        let blocks = [para(6), heading(), breaking(4, Side::Next, None, None)];
        assert_eq!(
            shape(&paginate(100, &blocks)),
            [vec![(0, 0, 6, 0), (1, 0, 1, 65)], vec![(2, 0, 4, 0)]]
        );
    }

    #[test]
    fn a_right_hand_start_has_a_blank_page_before_it_where_it_would_fall_left() {
        let one = chain(&[(WIDTH, 100, 0)]);
        // Page 2 would be a left-hand page: a blank one, numbered, goes
        // before the start, on page 3.
        let blocks = [para(2), breaking(2, Side::Right, None, None)];
        assert_eq!(
            pages_of(&super::paginate(&one, &blocks, &mut one_width)),
            [
                (0, 1, false, vec![(0, 0, 2)]),
                (0, 2, true, vec![]),
                (0, 3, false, vec![(1, 0, 2)]),
            ]
        );
        // A left-hand start after page 1 needs none.
        let blocks = [para(2), breaking(2, Side::Left, None, None)];
        assert_eq!(
            pages_of(&super::paginate(&one, &blocks, &mut one_width)),
            [
                (0, 1, false, vec![(0, 0, 2)]),
                (0, 2, false, vec![(1, 0, 2)]),
            ]
        );
        // Sides go by number: restarted at 1, a right-hand start needs no
        // blank page, and restarted at 2, it has one numbered 2.
        let blocks = [para(2), breaking(2, Side::Right, None, Some(1))];
        assert_eq!(
            pages_of(&super::paginate(&one, &blocks, &mut one_width)),
            [
                (0, 1, false, vec![(0, 0, 2)]),
                (0, 1, false, vec![(1, 0, 2)]),
            ]
        );
        let blocks = [para(2), breaking(2, Side::Right, None, Some(2))];
        assert_eq!(
            pages_of(&super::paginate(&one, &blocks, &mut one_width)),
            [
                (0, 1, false, vec![(0, 0, 2)]),
                (0, 2, true, vec![]),
                (0, 3, false, vec![(1, 0, 2)]),
            ]
        );
    }

    /// On two-sided pages, which alternate on paper, no page has the side
    /// of the page before (project owner, 2026-11-09, review aaefve79): a
    /// restart that would give it one has a blank page before it numbered
    /// on from the page before, and one page moved on to its side has the
    /// blank page numbered as it would have been before it only where that
    /// falls opposite the page before; never two blank pages.
    #[test]
    fn two_sided_pages_alternate_where_numbers_restart() {
        let one_sided = chain(&[(WIDTH, 100, 0)]);
        let two_sided = Chain {
            two_sided: true,
            ..one_sided.clone()
        };
        // Each page's number, and whether it's blank.
        let numbers = |chain: &Chain, blocks: &[Block]| -> Vec<(i64, bool)> {
            super::paginate(chain, blocks, &mut one_width)
                .iter()
                .map(|p| (p.number, p.blank))
                .collect()
        };
        let front = |n: i64| (1..=n).map(|k| (k, false)).collect::<Vec<_>>();
        let then = |mut pages: Vec<(i64, bool)>, more: &[(i64, bool)]| {
            pages.extend_from_slice(more);
            pages
        };
        // Five pages of front matter, i to v, and chapter one restarting
        // at 1 on the right: a blank page vi, so 1 is on the right on
        // paper too. One-sided, none.
        let chapter = [para(50), breaking(2, Side::Right, None, Some(1))];
        assert_eq!(
            numbers(&two_sided, &chapter),
            then(front(5), &[(6, true), (1, false)])
        );
        assert_eq!(numbers(&one_sided, &chapter), then(front(5), &[(1, false)]));
        // Four, as `book-pages` has: none.
        let chapter = [para(40), breaking(2, Side::Right, None, Some(1))];
        assert_eq!(numbers(&two_sided, &chapter), then(front(4), &[(1, false)]));
        // A restart to an even number after an even page, with no side
        // asked for, or on the left: a blank page 5 first.
        for side in [Side::Next, Side::Left] {
            let blocks = [para(40), breaking(2, side, None, Some(2))];
            assert_eq!(
                numbers(&two_sided, &blocks),
                then(front(4), &[(5, true), (2, false)]),
                "{side:?}"
            );
        }
        // A plain new page restarting at 1 after page 1.
        let blocks = [para(2), breaking(2, Side::Next, None, Some(1))];
        assert_eq!(
            numbers(&two_sided, &blocks),
            [(1, false), (2, true), (1, false)]
        );
        // A right-hand start restarting at 2, moved on to 3: after page 3,
        // the blank page 2 goes first, as on one-sided pages; after page
        // 4, page 3 falls on the right as it is, with none.
        let blocks = [para(30), breaking(2, Side::Right, None, Some(2))];
        assert_eq!(
            numbers(&two_sided, &blocks),
            then(front(3), &[(2, true), (3, false)])
        );
        let blocks = [para(40), breaking(2, Side::Right, None, Some(2))];
        assert_eq!(numbers(&two_sided, &blocks), then(front(4), &[(3, false)]));
        assert_eq!(
            numbers(&one_sided, &blocks),
            then(front(4), &[(2, true), (3, false)])
        );
        // Numbers going on need nothing new: a right-hand start after page
        // 1 has its blank page 2, as before.
        let blocks = [para(2), breaking(2, Side::Right, None, None)];
        assert_eq!(
            numbers(&two_sided, &blocks),
            [(1, false), (2, true), (3, false)]
        );
    }

    #[test]
    fn pages_follow_the_chain_and_breaks_name_their_styles() {
        // A title page followed by front matter, which follows itself; a
        // chapter opening, which chapter pages follow.
        let book = chain(&[
            (WIDTH, 30, 1),
            (WIDTH, 30, 1),
            (WIDTH, 30, 3),
            (WIDTH, 30, 3),
        ]);
        let blocks = [para(3), para(5), breaking(5, Side::Right, Some(2), Some(1))];
        assert_eq!(
            pages_of(&super::paginate(&book, &blocks, &mut one_width)),
            [
                (0, 1, false, vec![(0, 0, 3)]),
                (1, 2, false, vec![(1, 0, 3)]),
                (1, 3, false, vec![(1, 3, 5)]),
                (2, 1, false, vec![(2, 0, 3)]),
                (3, 2, false, vec![(2, 3, 5)]),
            ]
        );
    }

    #[test]
    fn a_paragraph_crossing_onto_a_narrower_page_is_set_again_from_its_first_line() {
        // A first page twice as wide as the pages after it: a paragraph
        // of 12 lines there is 24 on them, so what's left after its first
        // three lines, nine, is set again as eighteen.
        let frames = chain(&[(200, 30, 1), (100, 30, 1)]);
        let wide = Block {
            width: 200,
            ..para(12)
        };
        let mut asked = Vec::new();
        let pages = super::paginate(&frames, &[wide], &mut |b, set| {
            asked.push((b, set.to_vec()));
            let lines = match set.get(1) {
                Some(&(from, _)) => from + (12 - from) * 2,
                None if set[0].1 == 200 => 12,
                None => 24,
            };
            vec![10; lines].into()
        });
        assert_eq!(asked, [(0, vec![(0, 200), (3, 100)])]);
        assert_eq!(
            pages_of(&pages)
                .into_iter()
                .map(|p| p.3)
                .collect::<Vec<_>>(),
            [
                vec![(0, 0, 3)],
                vec![(0, 3, 6)],
                vec![(0, 6, 9)],
                vec![(0, 9, 12)],
                vec![(0, 12, 15)],
                vec![(0, 15, 18)],
                vec![(0, 18, 21)],
            ]
        );
        assert_eq!(pages[3].start.set, [(0, 200), (3, 100)]);
    }
}
