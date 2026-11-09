//! Footnotes poured with the text, and pouring taken up after an edit,
//! over random documents (M3's W4; review dkvf0b3a): every note line
//! placed once, in order; each note starting on its mark's page, the
//! notes in their marks' order; the text and the notes fitting their page,
//! the notes no more of it than their most; and pages poured again from
//! before an edit, stopping where a page starts as one did before, the
//! same as pouring afresh.

use canvas::{
    Block, Chain, Filled, Footnotes, Frame, Lines, Note, PageBreak, Resume, Side, paginate_with,
    resume_page,
};
use proptest::prelude::*;

/// How a test block's text sets: so many characters, in lines this tall,
/// as many to a line as its width holds, with marks at characters naming
/// the notes from `first` on, in order.
#[derive(Clone, Debug)]
struct Text {
    chars: usize,
    height: i64,
    marks: Vec<usize>,
    first: usize,
}

const WIDTHS: [i64; 3] = [80, 100, 130];

fn per_line(width: i64) -> usize {
    (width / 10).max(1) as usize
}

/// `text`'s lines as `set` sets them: from each line in it on, at its
/// width, as many characters to a line as that width holds; and the notes
/// its marks name, on the lines their characters are on.
fn lines_of(text: &Text, set: &[(usize, i64)]) -> Lines {
    let mut lines = 0;
    let mut at = 0;
    let mut notes = Vec::new();
    let mut mark = 0;
    for (i, &(_, width)) in set.iter().enumerate() {
        let until = set.get(i + 1).map(|s| s.0);
        while until != Some(lines) && (at < text.chars || lines == 0) {
            let end = at + per_line(width);
            while mark < text.marks.len() && text.marks[mark] < end {
                notes.push((lines, text.first + mark));
                mark += 1;
            }
            at = end;
            lines += 1;
        }
    }
    // Marks past the text's end, as on an empty line, are on its last.
    while mark < text.marks.len() {
        notes.push((lines.max(1) - 1, text.first + mark));
        mark += 1;
    }
    Lines {
        heights: vec![text.height; lines.max(1)],
        notes,
    }
}

fn page_break() -> impl Strategy<Value = Option<PageBreak>> {
    prop::option::weighted(
        0.1,
        (
            prop_oneof![Just(Side::Next), Just(Side::Right), Just(Side::Left)],
            prop::option::of(0..4usize),
            prop::option::weighted(0.3, 1..20i64),
        )
            .prop_map(|(side, style, number)| PageBreak {
                side,
                style,
                number,
            }),
    )
}

/// A block, its text, and the notes its marks name: each so many lines
/// so tall, and the space after it.
type Noted = (Block, Text, Vec<Note>);

fn block() -> impl Strategy<Value = Noted> {
    (
        1..120usize,
        5..30i64,
        0..15i64,
        0..15i64,
        prop::bool::weighted(0.25),
        prop::sample::select(WIDTHS.to_vec()),
        page_break(),
        prop::collection::vec((0..120usize, 1..12usize, 2..9i64, 0..4i64), 0..4),
    )
        .prop_map(
            |(
                chars,
                height,
                space_before,
                space_after,
                keep_with_next,
                width,
                page_break,
                marks,
            )| {
                let mut marks: Vec<(usize, usize, i64, i64)> = marks;
                marks.sort_by_key(|m| m.0);
                let notes = marks
                    .iter()
                    .map(|&(_, lines, height, after)| Note {
                        lines: vec![height; lines],
                        space_after: after,
                    })
                    .collect();
                let text = Text {
                    chars,
                    height,
                    marks: marks.iter().map(|m| m.0).collect(),
                    first: 0,
                };
                (
                    Block {
                        lines: Vec::new(),
                        space_before,
                        space_after,
                        keep_with_next,
                        width,
                        page_break,
                        notes: Vec::new(),
                        title: 0,
                    },
                    text,
                    notes,
                )
            },
        )
}

/// `blocks` numbered: each block's notes after those of the blocks before
/// it, its lines and notes set at its width. Returns the blocks, their
/// texts, and every note in order.
fn number(blocks: &[Noted]) -> (Vec<Block>, Vec<Text>, Vec<Note>) {
    let mut out = (Vec::new(), Vec::new(), Vec::new());
    for (block, text, notes) in blocks {
        let mut text = text.clone();
        text.first = out.2.len();
        let set = lines_of(&text, &[(0, block.width)]);
        let mut block = block.clone();
        block.lines = set.heights;
        block.notes = set.notes;
        out.0.push(block);
        out.1.push(text);
        out.2.extend(notes.iter().cloned());
    }
    out
}

fn chain() -> impl Strategy<Value = Chain> {
    (
        prop::collection::vec(
            (prop::sample::select(WIDTHS.to_vec()), 80..300i64, 0..4usize),
            1..4,
        ),
        0..4usize,
        any::<bool>(),
    )
        .prop_map(|(frames, first, two_sided)| {
            let n = frames.len();
            Chain {
                frames: frames
                    .into_iter()
                    .map(|(width, height, next)| Frame {
                        width,
                        height,
                        next: next % n,
                    })
                    .collect(),
                first: first % n,
                breaks: true,
                two_sided,
            }
        })
}

/// A chain, blocks with their notes, and the notes' room and most.
fn document() -> impl Strategy<Value = (Chain, Vec<Noted>, i64, u32)> {
    (
        chain(),
        prop::collection::vec(block(), 0..25),
        0..8i64,
        300..1001u32,
    )
        .prop_map(|(chain, mut blocks, separator, most)| {
            let n = chain.frames.len();
            for (block, _, _) in &mut blocks {
                if let Some(b) = &mut block.page_break {
                    b.style = b.style.map(|s| s % n);
                }
            }
            (chain, blocks, separator, most)
        })
}

/// `blocks` and their notes poured along `chain`, taking up `resume` if
/// given.
fn pour(
    chain: &Chain,
    blocks: &[Block],
    texts: &[Text],
    notes: &[Note],
    (separator, most): (i64, u32),
    resume: Option<&Resume<'_>>,
) -> Vec<Filled> {
    let footnotes = Footnotes {
        notes,
        separator,
        most,
    };
    paginate_with(
        chain,
        blocks,
        &footnotes,
        &mut |b, set| lines_of(&texts[b], set),
        resume,
    )
}

/// Each block's notes as its lines are set where they're poured: the
/// note, and the page its mark's line is on.
fn marks_placed(chain: &Chain, pages: &[Filled], texts: &[Text]) -> Vec<(usize, usize)> {
    // How each block's lines are set: from where each of its pieces
    // starts, at its page's width, where that differs.
    let mut sets: Vec<Vec<(usize, i64)>> = vec![Vec::new(); texts.len()];
    for page in pages {
        let width = chain.frame(page.style).width;
        for piece in &page.pieces {
            let set = &mut sets[piece.block];
            if set.last().is_none_or(|&(_, w)| w != width) {
                set.push((piece.lines.start, width));
            }
        }
    }
    let mut out = Vec::new();
    for (n, page) in pages.iter().enumerate() {
        for piece in &page.pieces {
            let lines = lines_of(&texts[piece.block], &sets[piece.block]);
            for &(line, note) in &lines.notes {
                if piece.lines.contains(&line) {
                    out.push((note, n));
                }
            }
        }
    }
    out
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(1500))]

    /// Every line of every note is placed once, in order, at the foot of
    /// a page, the notes in their marks' order, each starting on the page
    /// its mark is on; and the text and the notes fit their page, the
    /// notes in no more of it than their most.
    #[test]
    fn notes_go_at_the_foot_of_their_marks_pages(
        (chain, blocks, separator, most) in document(),
    ) {
        let (blocks, texts, notes) = number(&blocks);
        let pages = pour(&chain, &blocks, &texts, &notes, (separator, most), None);
        // Each note's lines, in order, page by page.
        let mut next = vec![0usize; notes.len()];
        let mut first_page = vec![usize::MAX; notes.len()];
        let mut order = Vec::new();
        for (n, page) in pages.iter().enumerate() {
            let frame = chain.frame(page.style);
            let mut bottom = 0;
            for piece in &page.notes {
                prop_assert_eq!(piece.lines.start, next[piece.note], "note {} goes on in order", piece.note);
                prop_assert!(piece.lines.start < piece.lines.end);
                prop_assert!(piece.y >= bottom, "notes overlap");
                if piece.lines.start == 0 {
                    first_page[piece.note] = n;
                    order.push(piece.note);
                }
                next[piece.note] = piece.lines.end;
                bottom = piece.y
                    + notes[piece.note].lines[piece.lines.clone()].iter().sum::<i64>();
            }
            prop_assert_eq!(bottom, page.notes_height);
            // The text and the notes fit, but where a line taller than the
            // page goes alone; and the notes take no more than their most,
            // but a line of them at least.
            let text = page.pieces.last().map_or(0, |q| {
                q.y + blocks[q.block].lines.first().copied().unwrap_or(0) * (q.lines.len() as i64)
            });
            let alone = page.pieces.len() == 1
                && page.pieces[0].lines.len() == 1
                && blocks[page.pieces[0].block].lines[0] > frame.height;
            // A note's line forced onto a page, where nothing more fits.
            let forced = page.notes.iter().any(|q| q.lines.len() == 1);
            prop_assert!(
                text + page.notes_height <= frame.height || alone || forced,
                "page {}: text to {} and notes {} tall in {}", n, text, page.notes_height, frame.height
            );
            let room = frame.height * i64::from(most) / 1000;
            prop_assert!(
                page.notes_height <= room || forced || alone,
                "page {}: notes {} tall, the most {}", n, page.notes_height, room
            );
        }
        for (note, lines) in next.iter().enumerate() {
            prop_assert_eq!(*lines, notes[note].lines.len(), "note {} is placed whole", note);
        }
        let sorted: Vec<usize> = (0..notes.len()).collect();
        prop_assert_eq!(order, sorted, "notes in their marks' order");
        for (note, page) in marks_placed(&chain, &pages, &texts) {
            prop_assert_eq!(first_page[note], page, "note {} starts on its mark's page", note);
        }
    }

    /// Pouring taken up after an edit, from the page the edit can first
    /// reach, gives the pages pouring afresh does.
    #[test]
    fn pouring_taken_up_is_pouring_afresh(
        (chain, blocks, separator, most) in document(),
        at in any::<prop::sample::Index>(),
        edit in prop::collection::vec(block(), 0..3),
        remove in 0..3usize,
    ) {
        let k = if blocks.is_empty() { 0 } else { at.index(blocks.len() + 1) };
        let remove = remove.min(blocks.len() - k.min(blocks.len()));
        let mut edited = blocks.clone();
        edited.splice(k..k + remove, edit.iter().cloned());
        let (old, old_texts, old_notes) = number(&blocks);
        let (new, new_texts, new_notes) = number(&edited);
        let look = (separator, most);
        let before = pour(&chain, &old, &old_texts, &old_notes, look, None);
        let afresh = pour(&chain, &new, &new_texts, &new_notes, look, None);
        let notes_before: usize = blocks[..k].iter().map(|b| b.2.len()).sum();
        let notes_removed: usize = blocks[k..k + remove].iter().map(|b| b.2.len()).sum();
        let notes_added: usize = edit.iter().map(|b| b.2.len()).sum();
        let taken_up = match resume_page(&before, &old, k) {
            Some(from) => {
                let resume = Resume {
                    before: &before,
                    from,
                    blocks: (k, k + remove, k + edit.len()),
                    notes: (
                        notes_before,
                        notes_before + notes_removed,
                        notes_before + notes_added,
                    ),
                };
                pour(&chain, &new, &new_texts, &new_notes, look, Some(&resume))
            }
            None => pour(&chain, &new, &new_texts, &new_notes, look, None),
        };
        prop_assert_eq!(taken_up, afresh);
    }
}

/// A note too long for the rest of its mark's page is split, a line of
/// it there, which then ends, the rest first at the next page's foot.
#[test]
fn a_long_note_goes_on_at_the_next_pages_foot() {
    let chain = Chain {
        frames: vec![Frame {
            width: 100,
            height: 100,
            next: 0,
        }],
        first: 0,
        breaks: true,
        two_sided: false,
    };
    // Eight lines of ten; a mark on the fifth naming a note of six lines
    // of ten, and a paragraph after.
    let text = Text {
        chars: 80,
        height: 10,
        marks: vec![45],
        first: 0,
    };
    let after = Text {
        chars: 20,
        height: 10,
        marks: Vec::new(),
        first: 1,
    };
    let plain = |text: &Text| {
        let lines = lines_of(text, &[(0, 100)]);
        Block {
            lines: lines.heights,
            space_before: 0,
            space_after: 0,
            keep_with_next: false,
            width: 100,
            page_break: None,
            notes: lines.notes,
            title: 0,
        }
    };
    let blocks = [plain(&text), plain(&after)];
    let notes = [Note {
        lines: vec![10; 6],
        space_after: 0,
    }];
    let pages = pour(&chain, &blocks, &[text, after], &notes, (5, 1000), None);
    // Each page's pieces, and its notes' lines and where they start.
    type Shape = (Vec<(usize, usize, usize)>, Vec<(usize, usize, usize, i64)>);
    let shape: Vec<Shape> = pages
        .iter()
        .map(|p| {
            (
                p.pieces
                    .iter()
                    .map(|q| (q.block, q.lines.start, q.lines.end))
                    .collect(),
                p.notes
                    .iter()
                    .map(|q| (q.note, q.lines.start, q.lines.end, q.y))
                    .collect(),
            )
        })
        .collect();
    // Five lines and four of the note under the rule's room fill the
    // first page, which then ends; the rest of the note goes first at the
    // next page's foot, with the rest of the text above it.
    assert_eq!(
        shape,
        [
            (vec![(0, 0, 5)], vec![(0, 0, 4, 5)]),
            (vec![(0, 5, 8), (1, 0, 2)], vec![(0, 4, 6, 5)]),
        ]
    );
}
