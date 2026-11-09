//! Pagination over random documents (docs/ROADMAP.md, M1 stage 7; M3's
//! W2): every line placed once, in order, within its page; page breaks
//! that stay put when nothing before them changes; and, along chains of
//! page styles whose bodies differ in size, with breaks that start pages
//! on a side, in a style and from a number, each page's style, number and
//! side as the chain and the breaks say, a heading never kept over a
//! break, and a paragraph's lines on each page set for that page's width.

use canvas::{Block, Chain, Filled, Frame, PageBreak, Side, paginate};
use proptest::prelude::*;

/// How a test block's text sets: so many characters, in lines this tall,
/// as many to a line as its width holds.
#[derive(Clone, Debug)]
struct Text {
    chars: usize,
    height: i64,
}

/// The widths frames and blocks are drawn from, so blocks often land on
/// their own and often on another.
const WIDTHS: [i64; 3] = [80, 100, 130];

/// How many characters a line `width` wide holds.
fn per_line(width: i64) -> usize {
    (width / 10).max(1) as usize
}

/// `text`'s lines' heights as `set` sets them: from each line in it on,
/// at its width, as many characters to a line as that width holds, to
/// the text's end.
fn lines_of(text: &Text, set: &[(usize, i64)]) -> Vec<i64> {
    let mut lines = 0;
    let mut at = 0;
    for (i, &(_, width)) in set.iter().enumerate() {
        let until = set.get(i + 1).map(|s| s.0);
        while until != Some(lines) && (at < text.chars || lines == 0) {
            at += per_line(width);
            lines += 1;
        }
    }
    vec![text.height; lines.max(1)]
}

fn side() -> impl Strategy<Value = Side> {
    prop_oneof![Just(Side::Next), Just(Side::Right), Just(Side::Left)]
}

fn page_break() -> impl Strategy<Value = Option<PageBreak>> {
    prop::option::weighted(
        0.15,
        (
            side(),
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

fn block() -> impl Strategy<Value = (Block, Text)> {
    (
        1..120usize,
        5..40i64,
        0..20i64,
        0..20i64,
        prop::bool::weighted(0.25),
        prop::sample::select(WIDTHS.to_vec()),
        page_break(),
    )
        .prop_map(
            |(chars, height, space_before, space_after, keep_with_next, width, page_break)| {
                let text = Text { chars, height };
                (
                    Block {
                        lines: lines_of(&text, &[(0, width)]),
                        space_before,
                        space_after,
                        keep_with_next,
                        width,
                        page_break,
                        notes: Vec::new(),
                        title: 0,
                    },
                    text,
                )
            },
        )
}

fn frame() -> impl Strategy<Value = Frame> {
    (prop::sample::select(WIDTHS.to_vec()), 60..300i64, 0..4usize).prop_map(
        |(width, height, next)| Frame {
            width,
            height,
            next,
        },
    )
}

/// A chain of one to four page styles, each followed by any of them.
fn chain() -> impl Strategy<Value = Chain> {
    (prop::collection::vec(frame(), 1..5), 0..4usize).prop_map(|(mut frames, first)| {
        let n = frames.len();
        for f in &mut frames {
            f.next %= n;
        }
        Chain {
            frames,
            first: first % n,
            breaks: true,
        }
    })
}

fn document() -> impl Strategy<Value = (Chain, Vec<(Block, Text)>)> {
    (chain(), prop::collection::vec(block(), 0..30)).prop_map(|(chain, mut blocks)| {
        // Breaks name styles the chain has.
        let n = chain.frames.len();
        for (block, _) in &mut blocks {
            if let Some(b) = &mut block.page_break {
                b.style = b.style.map(|s| s % n);
            }
        }
        (chain, blocks)
    })
}

/// `blocks` poured along `chain`, each set again from its text where it
/// lands on another width.
fn pour(chain: &Chain, blocks: &[(Block, Text)]) -> Vec<Filled> {
    let plain: Vec<Block> = blocks.iter().map(|(b, _)| b.clone()).collect();
    paginate(chain, &plain, &mut |b, set| {
        lines_of(&blocks[b].1, set).into()
    })
}

/// Each block's lines as the pages set them: from where each of its
/// pieces starts, at its page's width, where that differs from the
/// width before.
fn sets(chain: &Chain, pages: &[Filled], count: usize) -> Vec<Vec<(usize, i64)>> {
    let mut out: Vec<Vec<(usize, i64)>> = vec![Vec::new(); count];
    for page in pages {
        let width = chain.frame(page.style).width;
        for piece in &page.pieces {
            let set = &mut out[piece.block];
            if set.last().is_none_or(|&(_, w)| w != width) {
                set.push((piece.lines.start, width));
            }
        }
    }
    out
}

/// The page holding the first line of block `b`.
fn page_of(pages: &[Filled], b: usize) -> usize {
    pages
        .iter()
        .position(|p| p.pieces.iter().any(|q| q.block == b && q.lines.start == 0))
        .expect("every block starts somewhere")
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn every_line_is_placed_once_in_order_and_fits((chain, blocks) in document()) {
        let pages = pour(&chain, &blocks);
        prop_assert!(!pages.is_empty());
        let sets = sets(&chain, &pages, blocks.len());
        let lines: Vec<Vec<i64>> = blocks
            .iter()
            .zip(&sets)
            .map(|((block, text), set)| {
                if set.is_empty() { block.lines.clone() } else { lines_of(text, set) }
            })
            .collect();
        let mut next = (0, 0);
        for page in &pages {
            let frame = chain.frame(page.style);
            prop_assert!(!page.blank || page.pieces.is_empty(), "a blank page holds nothing");
            let mut bottom = 0;
            for (i, piece) in page.pieces.iter().enumerate() {
                prop_assert_eq!((piece.block, piece.lines.start), next);
                prop_assert!(piece.lines.start < piece.lines.end);
                prop_assert!(piece.y >= bottom, "pieces overlap");
                let block = &lines[piece.block];
                prop_assert!(piece.lines.end <= block.len());
                let end = piece.y + block[piece.lines.clone()].iter().sum::<i64>();
                // Only a page that can't hold even its first line overflows.
                let alone = i == 0 && piece.lines.len() == 1 && block[piece.lines.start] > frame.height;
                prop_assert!(end <= frame.height || alone, "a piece ends at {} of {}", end, frame.height);
                bottom = end;
                next = if piece.lines.end == block.len() {
                    (piece.block + 1, 0)
                } else {
                    (piece.block, piece.lines.end)
                };
            }
        }
        prop_assert_eq!(next, (blocks.len(), 0));
    }

    /// A paragraph's lines on each page are set for that page's width:
    /// where a page's width differs from the one before, its lines are set
    /// again from the first on it; where they're the same, they go on as
    /// set; and a block landing on its own width is never set again.
    #[test]
    fn lines_on_each_page_are_set_for_its_width((chain, blocks) in document()) {
        let plain: Vec<Block> = blocks.iter().map(|(b, _)| b.clone()).collect();
        let mut asked: Vec<(usize, Vec<(usize, i64)>)> = Vec::new();
        let pages = paginate(&chain, &plain, &mut |b, set| {
            asked.push((b, set.to_vec()));
            lines_of(&blocks[b].1, set).into()
        });
        for (b, set) in &asked {
            prop_assert!(set.windows(2).all(|w| w[0].1 != w[1].1 && w[0].0 < w[1].0));
            prop_assert!(*set != [(0, blocks[*b].0.width)], "block {} asked for at its own width", b);
        }
        // Every set pages end up with was asked for, and so poured.
        for (b, set) in sets(&chain, &pages, blocks.len()).into_iter().enumerate() {
            if !set.is_empty() && set != [(0, blocks[b].0.width)] {
                prop_assert!(asked.contains(&(b, set.clone())), "block {} set as {:?}", b, set);
            }
        }
    }

    #[test]
    fn breaks_before_an_edit_stay_put(
        (chain, blocks) in document(),
        at in any::<prop::sample::Index>(),
        edit in block(),
    ) {
        prop_assume!(!blocks.is_empty());
        let k = at.index(blocks.len());
        let mut edited = blocks.clone();
        edited[k] = edit;
        // A run of blocks that keep with the next moves with the block
        // after it, so the edit can reach back to the run's start, but
        // never past a block that starts a page.
        let mut start = k;
        while start > 0
            && blocks[start - 1].0.keep_with_next
            && (blocks[start].0.page_break.is_none() || edited[start].0.page_break.is_none())
        {
            start -= 1;
        }
        let before = pour(&chain, &blocks);
        let after = pour(&chain, &edited);
        let p = page_of(&before, start).min(page_of(&after, start));
        // A blank page before the run's page is put there for it.
        let p = if p > 0 && (before[p - 1].blank || after[p - 1].blank) { p - 1 } else { p };
        prop_assert_eq!(&before[..p], &after[..p]);
    }

    /// A block that starts a page starts one, at its top, and a block that
    /// keeps with the next never keeps with it: a heading never jumps a
    /// break.
    #[test]
    fn keep_with_next_never_crosses_a_forced_break((chain, blocks) in document()) {
        let pages = pour(&chain, &blocks);
        for (b, (block, _)) in blocks.iter().enumerate() {
            if block.page_break.is_none() {
                continue;
            }
            let p = page_of(&pages, b);
            prop_assert!(!pages[p].blank);
            prop_assert_eq!(pages[p].pieces[0].block, b, "block {} starts its page", b);
            if b > 0 {
                let last = pages
                    .iter()
                    .rposition(|page| page.pieces.iter().any(|q| q.block == b - 1))
                    .expect("the block before is somewhere");
                prop_assert!(last < p, "block {} ends on its break's page", b - 1);
            }
        }
    }

    /// Each page takes the style the page before names to follow it, and
    /// the number after its; a break gives the page it starts its style
    /// and number, if it says, and its side, odd on the right, with a
    /// blank page before it where the number would put it on the other.
    #[test]
    fn pages_go_by_the_chain_and_the_breaks((chain, blocks) in document()) {
        let pages = pour(&chain, &blocks);
        for (i, page) in pages.iter().enumerate() {
            let (natural_style, natural_number) = match i.checked_sub(1) {
                Some(j) => (chain.frame(pages[j].style).next, pages[j].number + 1),
                None => (chain.first, 1),
            };
            // The break this page starts, past a blank page put in for it.
            let starts = |page: &Filled| {
                page.pieces
                    .first()
                    .filter(|q| q.lines.start == 0)
                    .and_then(|q| blocks[q.block].0.page_break)
            };
            if page.blank {
                let next = pages.get(i + 1).expect("a page after a blank one");
                let b = starts(next).expect("a blank page goes before a break");
                let number = b.number.unwrap_or(natural_number);
                prop_assert_eq!(page.number, number);
                prop_assert_eq!(page.style, natural_style);
                prop_assert!(b.side != Side::Next);
                prop_assert_eq!(story::right_hand(number), b.side == Side::Left, "it's on the wrong side");
                continue;
            }
            let after_blank = i > 0 && pages[i - 1].blank;
            match starts(page) {
                Some(b) => {
                    let number = if after_blank { natural_number } else { b.number.unwrap_or(natural_number) };
                    prop_assert_eq!(page.number, number);
                    prop_assert_eq!(page.style, b.style.unwrap_or(natural_style));
                    match b.side {
                        Side::Next => prop_assert!(!after_blank),
                        Side::Right => prop_assert!(story::right_hand(page.number)),
                        Side::Left => prop_assert!(!story::right_hand(page.number)),
                    }
                }
                None => {
                    prop_assert!(!after_blank);
                    prop_assert_eq!((page.style, page.number), (natural_style, natural_number));
                }
            }
        }
    }

    #[test]
    fn the_same_blocks_give_the_same_pages((chain, blocks) in document()) {
        prop_assert_eq!(pour(&chain, &blocks), pour(&chain, &blocks));
    }

    /// Each page's start says where pouring it began: the block and line
    /// of its first piece, or for a blank page, the next page's.
    #[test]
    fn each_page_says_where_it_starts((chain, blocks) in document()) {
        let pages = pour(&chain, &blocks);
        for (i, page) in pages.iter().enumerate() {
            let first = page
                .pieces
                .first()
                .or_else(|| pages.get(i + 1).and_then(|p| p.pieces.first()));
            if let Some(first) = first {
                prop_assert_eq!((page.start.block, page.start.line), (first.block, first.lines.start));
                prop_assert_eq!(page.start.set.is_empty(), first.lines.start == 0);
            }
        }
    }
}
