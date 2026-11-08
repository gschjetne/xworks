//! The canvas substrate: pages, masters and the open pasteboard, frames, and
//! automatic pagination (docs/ARCHITECTURE.md, section 4). So far it has
//! M1's first form, grown through M2 and M3's W2: automatic pages in a
//! chain of page styles, the mode the word processor grows from, a story's
//! laid-out paragraphs poured into them and drawn.
//!
//! - [`PageStyle`]: a page's size and margins, whether left-hand pages
//!   mirror them, how its pages are numbered and the style that follows
//!   it; [`Chain`] and [`Frame`], a stylesheet's page styles as pouring
//!   takes them.
//! - [`paginate`]: blocks of lines poured into pages of a chain of page
//!   styles, breaking paragraphs between lines and starting pages where
//!   breaks say ([`PageBreak`]): each page's style, number and pieces
//!   ([`Filled`]), and where its pouring started ([`Start`]). [`blocks`]
//!   makes them of a story's paragraphs, a table's row as one, and of its
//!   rules across the text, Markdown's thematic breaks, a hairline each
//!   with room around it.
//! - [`pour`] and [`Setter`]: a story's laid-out paragraphs poured, those
//!   landing on a page of another width set again at that width.
//! - [`paint_page`] and [`draw`]: a page's pieces as display lists, with
//!   list markers and tasks' boxes, quotes' bars, code on its tint, lines
//!   through struck text, tables' rules and rules across the text, and
//!   the pictures in the text ([`Pictures`]), each standing on its line's
//!   baseline with its alternative text. Rules are drawn, not text, so a
//!   PDF has them as artifacts. Each page is labelled with its number as
//!   printed ([`label`]).
//! - [`structure`]: the story's blocks, nested, for tagged PDF; a
//!   paragraph of one picture alone is a figure.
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
//! - Each page's body is its style's; lines are set for its width, so a
//!   block starting on a page of another width than it was laid out for is
//!   set again at that width, and a paragraph crossing onto one is set
//!   again from that page's first line (project owner, 2026-11-01, review
//!   dkvf0b3a). A paragraph's layout then depends on the widths of the
//!   pages it falls on, besides itself, its style and its place.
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
//!   `pages_follow_the_chain_and_breaks_name_their_styles` and
//!   `a_paragraph_crossing_onto_a_narrower_page_is_set_again_from_its_first_line`;
//!   over random chains, breaks and widths, `tests/properties.rs`,
//!   `keep_with_next_never_crosses_a_forced_break` and
//!   `pages_go_by_the_chain_and_the_breaks`).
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
//!   stories through them, floats, footnotes and columns: they come with
//!   Write (T1) and the canvas track.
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
/// space around it; the width they were set at; and the page it starts,
/// if its paragraph starts one.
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
}

impl Chain {
    /// `sheet`'s page styles, each followed by the one it names, from the
    /// first; breaks start pages.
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

/// What pouring asks of a block that lands on a page of another width
/// than it was set for: its lines' heights as a [`Widths`] sets them
/// ([`paginate`]'s `set`).
pub type SetLines<'a> = dyn FnMut(usize, &[(usize, i64)]) -> Vec<i64> + 'a;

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
/// page's style and number aside.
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
}

/// A page as pouring filled it: its page style, its number, whether it's
/// a blank page put in so a start falls on its side, where its pouring
/// started, and the pieces it holds, top to bottom.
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
        }
    }
}

/// Opens the page after `pages`' last, starting at `start`, as the chain
/// gives it, or as `page_break` says: its page style the one the page
/// before names to follow it, or the break's; its number one on, or the
/// break's. Where a break wants a side the number doesn't give it, a blank
/// page goes first, the chain's, numbered so (project owner, 2026-10-31,
/// review 65vs1375).
fn open(pages: &mut Vec<Filled>, chain: &Chain, page_break: Option<&PageBreak>, start: Start) {
    let (mut style, mut number) = match pages.last() {
        Some(p) => (chain.frame(p.style).next, p.number.saturating_add(1)),
        None => (chain.first, 1),
    };
    if let Some(b) = page_break {
        number = b.number.unwrap_or(number);
        let wrong = match b.side {
            Side::Next => false,
            Side::Right => !story::right_hand(number),
            Side::Left => story::right_hand(number),
        };
        if wrong {
            pages.push(Filled::empty(style, number, true, start.clone()));
            style = chain.frame(style).next;
            number = number.saturating_add(1);
        }
        style = b.style.filter(|&s| s < chain.frames.len()).unwrap_or(style);
    }
    pages.push(Filled::empty(style, number, false, start));
}

/// `blocks` poured into pages of `chain`'s page styles, top to bottom:
/// each page's style, number and pieces. There is always at least one
/// page.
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
///   dkvf0b3a). `set(block, set)` gives a block's lines' heights as `set`
///   says, from each line in it on at its width, the lines before the
///   first kept as they were, and at least one more; it's asked only for
///   blocks that land on another width.
pub fn paginate(chain: &Chain, blocks: &[Block], set: &mut SetLines<'_>) -> Vec<Filled> {
    let mut pages: Vec<Filled> = Vec::new();
    open(&mut pages, chain, None, Start::default());
    let mut y = 0;
    let mut b = 0;
    let mut first = 0;
    // The block whose break started the page it's on, so it starts one
    // once, however often it's looked at.
    let mut broke: Option<usize> = None;
    // The block being poured, how its lines are set, and its lines so set.
    let mut setting: (usize, Widths, std::borrow::Cow<'_, [i64]>) =
        (usize::MAX, Vec::new(), std::borrow::Cow::Borrowed(&[]));
    while let Some(block) = blocks.get(b) {
        // A block that starts a page: it ends the page before it, or, at
        // a page's top already, makes that the page its break says.
        if first == 0
            && chain.breaks
            && broke != Some(b)
            && let Some(page_break) = &block.page_break
        {
            broke = Some(b);
            let start = Start {
                block: b,
                line: 0,
                set: Vec::new(),
            };
            if pages
                .last()
                .is_some_and(|p| p.pieces.is_empty() && !p.blank)
            {
                pages.pop();
            }
            open(&mut pages, chain, Some(page_break), start);
            y = 0;
            continue;
        }
        let frame = chain.frame(pages.last().expect("a page").style);
        // Its lines, as set for this page's body: set again where they
        // were set for another width, from its start or from this page's
        // first line.
        // How the block's lines are set, where not as they came: none, as
        // for every block landing on its own width, needs nothing made.
        if first == 0 {
            let set_for = match setting.1.as_slice() {
                [] => block.width,
                [(0, w)] => *w,
                _ => -1,
            };
            if setting.0 != b || set_for != frame.width {
                setting = if block.width == frame.width {
                    (
                        b,
                        Vec::new(),
                        std::borrow::Cow::Borrowed(block.lines.as_slice()),
                    )
                } else {
                    let how = vec![(0, frame.width)];
                    let lines = set(b, &how);
                    (b, how, std::borrow::Cow::Owned(lines))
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
            if lines.len() > first {
                setting = (b, how, std::borrow::Cow::Owned(lines));
            }
        }
        let lines: &[i64] = &setting.2;
        let n = lines.len();
        let page = pages.last_mut().expect("a page");
        let at_top = page.pieces.is_empty();
        let before = if first == 0 && !at_top {
            block.space_before
        } else {
            0
        };

        // The lines that fit, and how many to take of them.
        let mut fit = 0;
        let mut height_of = before;
        while first + fit < n && y + height_of + lines[first + fit] <= frame.height {
            height_of += lines[first + fit];
            fit += 1;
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
                    set(b + 1, &[(0, frame.width)]).iter().take(ORPHANS).sum()
                };
                if y + height_of + block.space_after + next.space_before + start > frame.height {
                    take = 0;
                }
            }
        }

        if take == 0 && !at_top {
            // This block starts on the next page, and so do the blocks at
            // the foot of this one that keep with it, unless one of them
            // already starts this page. Each ends on this page, as the
            // block after it starts here: one that starts here too is
            // whole on it.
            let mut restart = b;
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
                } else {
                    break;
                }
            }
            if restart != b {
                first = 0;
            }
            b = restart;
            open(
                &mut pages,
                chain,
                None,
                Start {
                    block: b,
                    line: 0,
                    set: Vec::new(),
                },
            );
            y = 0;
            continue;
        }
        // At the top of a page, moving on wouldn't help: if the rules left
        // nothing, the page takes what fits, and at least one line, however
        // tall.
        let take = if take == 0 { fit.max(1) } else { take }.min(left);
        let lines_height: i64 = lines[first..first + take].iter().sum();
        page.pieces.push(Piece {
            block: b,
            lines: first..first + take,
            y: y + before,
        });
        y += before + lines_height;
        first += take;
        if first == n {
            y += block.space_after;
            b += 1;
            first = 0;
        } else {
            let start = Start {
                block: b,
                line: first,
                set: if setting.1.is_empty() {
                    vec![(0, block.width)]
                } else {
                    setting.1.clone()
                },
            };
            open(&mut pages, chain, None, start);
            y = 0;
        }
    }
    pages
}

/// What each block to pour holds of a story's laid-out paragraphs, by
/// their indices: one paragraph, or the cells of a table's row, which
/// pour together, side by side; or none, for a rule across the text
/// ([`story::Rule`]): `k..k` for one before paragraph `k`, and `n..n`,
/// past the last of the `n`, for one that ends the story.
pub fn units(paragraphs: &[ParagraphLayout]) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = Vec::with_capacity(paragraphs.len());
    for (k, p) in paragraphs.iter().enumerate() {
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
    if let Some(last) = paragraphs.last() {
        let n = paragraphs.len();
        out.extend(last.place.rules_after.iter().map(|_| n..n));
    }
    out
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
        None => paragraphs.last()?.place.rules_after.get(nth),
    }
}

/// A story's laid-out paragraphs as blocks to pour, a block for each of
/// its [`units`]: a paragraph's lines, or a table row as one line, as
/// tall as its tallest cell, with room around the cells as `look` says,
/// or a rule's hairline with room around it. A table's header keeps with
/// the row after it. A quote has its space above the block it starts
/// with and below the one it ends with, besides theirs.
pub fn blocks(paragraphs: &[ParagraphLayout], look: &story::Blocks) -> Vec<Block> {
    let units = units(paragraphs);
    (0..units.len())
        .map(|u| block(paragraphs, &units, u, look))
        .collect()
}

/// The block to pour of unit `u` of `units`, the [`units`] of
/// `paragraphs`, as [`blocks`] makes it.
pub fn block(
    paragraphs: &[ParagraphLayout],
    units: &[Range<usize>],
    u: usize,
    look: &story::Blocks,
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
            .or(paragraphs.last())
            .map_or(0, |p| p.place.body);
        return Block {
            lines: vec![look.hairline.max(1)],
            space_before: space + quote(above),
            space_after: space + quote(below),
            keep_with_next: false,
            width,
            page_break: None,
        };
    }
    let cells = &paragraphs[unit.clone()];
    let above = quote(cells.iter().any(|p| p.place.quote_above));
    let below = quote(cells.iter().any(|p| p.place.quote_below));
    let p = &paragraphs[unit.start];
    match p.place.cell {
        None => Block {
            lines: p.layout.lines.iter().map(|l| l.height).collect(),
            space_before: p.space_before + above,
            space_after: p.space_after + below,
            keep_with_next: p.keep_with_next,
            width: p.place.body,
            page_break: p.page_break,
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
    /// The story's places at each width asked for.
    flows: HashMap<i64, Vec<story::Entry>>,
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
        }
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
                let entries = self
                    .flows
                    .entry(width)
                    .or_insert_with(|| story::flow(document, sheet, width).entries);
                let Some(entry) = entries.get(k).filter(|e| e.id == original.id) else {
                    continue;
                };
                let mut place = entry.place.clone();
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
    /// `set` sets them, by height: as [`paginate`]'s `set` asks.
    pub fn lines(
        &mut self,
        paragraphs: &[ParagraphLayout],
        units: &[Range<usize>],
        u: usize,
        set: &[(usize, i64)],
    ) -> Vec<i64> {
        if units[u].is_empty() {
            // A rule is as tall at any width.
            return vec![self.sheet.blocks.hairline.max(1)];
        }
        let look = &self.sheet.blocks;
        let laid = self.unit(paragraphs, units, u, set).to_vec();
        block(&laid, std::slice::from_ref(&(0..laid.len())), 0, look).lines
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
            let mut block = block(&laid, units_of, 0, &self.sheet.blocks);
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
/// `blocks`, poured into pages of `sheet`'s page styles along `chain`:
/// those that fall on a page of another width than they were laid out for
/// are set again there, and `paragraphs` and `blocks` hold them as
/// they're poured. Returns the pages, and each unit set again with its
/// block and paragraphs as they were, to put back before pouring again.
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
) -> (Vec<Filled>, Vec<Reset>) {
    let mut setter = Setter::new(document, sheet, fonts, hyphenation);
    let pages = paginate(chain, blocks, &mut |u, set| {
        setter.lines(paragraphs, units, u, set)
    });
    let was = setter.settle(chain, &pages, paragraphs, units, blocks);
    (pages, was)
}

/// Where each laid-out paragraph's text, and its list item's marker,
/// belong in the document's [`Structure`], by block index.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// Each paragraph's block.
    pub text: Vec<u32>,
    /// Each paragraph's marker's block, if it has a marker.
    pub marker: Vec<Option<u32>>,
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

/// `pages` of `paragraphs`, as [`paginate`] poured their [`blocks`],
/// drawn on white pages of their styles among `styles`, the sheet's: each
/// its style's size, its body within its margins, mirrored on a
/// left-hand page where its style mirrors them, and labelled with its
/// number as its style writes numbers, for a PDF reader to show. A blank
/// page shows nothing. Blocks look as `look` says, and pictures are drawn
/// where their text shows them.
pub fn draw(
    styles: &[PageStyle],
    look: &story::Blocks,
    paragraphs: &[ParagraphLayout],
    pages: &[Filled],
    fonts: &Fonts,
    pictures: &Pictures,
) -> Vec<Page> {
    let units = units(paragraphs);
    let blocks = blocks(paragraphs, look);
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
                // A rule holds nothing, so is around nothing; a note's
                // blocks are the note's own (W4's Part 2 tags them).
                Kind::Rule | Kind::Note => continue,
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
    let mut paragraphs = story::lay_out(document, sheet, fonts, width);
    let units = units(&paragraphs);
    let mut blocks = blocks(&paragraphs, &sheet.blocks);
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
    );
    Pages {
        pages: draw(
            &sheet.pages,
            &sheet.blocks,
            &paragraphs,
            &pages,
            fonts,
            pictures,
        ),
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
        }
    }

    /// The pieces of a page: their blocks and lines.
    type Lines = Vec<(usize, usize, usize)>;

    /// Each page's style, number, whether it's blank, and its pieces.
    fn pages_of(pages: &[Filled]) -> Vec<(usize, i64, bool, Lines)> {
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
    fn one_width(_: usize, _: &[(usize, i64)]) -> Vec<i64> {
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
            vec![10; lines]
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
