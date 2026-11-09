//! A real document in automatic pages (docs/ROADMAP.md, M1 stage 7): the
//! sample document in M1's styles, poured into A4 pages. Its text stays
//! within the margins, and an edit leaves the pages before it as they were.

use std::sync::OnceLock;

use canvas::{PageStyle, Piece};
use doc::{Document, Op, Props, Run};
use scene::Item;
use story::StyleSheet;
use text::Fonts;

fn spec(dir: &str, name: &str) -> String {
    testkit::specs(dir)
        .expect("spec/")
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("spec/{dir}/{name}.ron"))
        .1
}

/// Neutral, the stylesheet documents take unless the person chooses.
fn neutral() -> story::SheetSpec {
    story::SheetSpec::parse(&spec("styles", "neutral")).expect("a stylesheet")
}

/// Neutral resolved, as a document made in it has it, and its page.
fn styles() -> (StyleSheet, PageStyle) {
    let sheet = StyleSheet::from_spec(&neutral());
    let page = sheet.page();
    (sheet, page)
}

fn sample() -> Document {
    let paragraphs: Vec<(String, Vec<(String, Props)>)> =
        ron::from_str(&spec("documents", "m1-sample")).expect("a document");
    story::document(&neutral(), &paragraphs)
}

/// The sample twice over: several pages in any of the bundled fonts. The
/// sample alone fills two in Source Serif 4.
fn long_sample() -> Document {
    let mut paragraphs: Vec<(String, Vec<(String, Props)>)> =
        ron::from_str(&spec("documents", "m1-sample")).expect("a document");
    paragraphs.extend(paragraphs.clone());
    story::document(&neutral(), &paragraphs)
}

fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut fonts = Fonts::new();
        for (name, bytes) in testkit::fonts::load().expect("the bundled fonts") {
            fonts.add(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let spec: text::FontSpec =
            ron::from_str(&testkit::fonts::spec().expect("fonts.ron")).expect("valid");
        fonts.set_fallbacks(&spec);
        fonts
    })
}

/// Where `document`'s pages break: its pieces, page by page.
fn breaks(document: &Document) -> Vec<Vec<Piece>> {
    let (sheet, page) = styles();
    let paragraphs = story::lay_out(document, &sheet, fonts(), page.body_width());
    canvas::paginate(
        &canvas::Chain::of(&sheet),
        &canvas::blocks(&paragraphs, &sheet.blocks),
        &mut |_, _| panic!("Neutral's pages are one width"),
    )
    .into_iter()
    .map(|p| p.pieces)
    .collect()
}

#[test]
fn the_sample_fills_pages_within_their_margins() {
    let (sheet, style) = styles();
    let pages = canvas::automatic(&long_sample(), &sheet, fonts()).pages;
    assert!(pages.len() >= 3, "{} pages", pages.len());
    for (n, page) in pages.iter().enumerate() {
        assert_eq!((page.width, page.height), (style.width, style.height));
        for item in &page.items {
            let Item::Glyphs(run) = item else { continue };
            assert!(
                run.baseline > style.top && run.baseline <= style.height - style.bottom,
                "page {n}: a baseline at {} is outside the margins",
                run.baseline
            );
            for glyph in &run.glyphs {
                // Spaces at a line's end may hang into the margin; letters
                // stay within it.
                let space = run.text[glyph.text.clone()].trim().is_empty();
                assert!(
                    glyph.at.x >= style.left - 1
                        && (space || glyph.at.x < style.width - style.right),
                    "page {n}: {:?} at {} is outside the margins",
                    &run.text[glyph.text.clone()],
                    glyph.at.x
                );
            }
        }
    }
}

#[test]
fn an_edit_leaves_the_pages_before_it() {
    let document = sample();
    let before = breaks(&document);
    let ids = document.paragraphs().to_vec();
    for k in [ids.len() - 1, ids.len() / 2, 3] {
        let mut edited = document.clone();
        let text = " And another sentence, to make it longer.".repeat(6);
        let len = text.chars().count() as u32;
        let end = edited.paragraph(ids[k]).expect("a paragraph").len();
        edited
            .apply(&Op::InsertText {
                paragraph: ids[k],
                offset: end,
                text,
                runs: vec![Run::new(len, Props::new())],
            })
            .expect("the edit applies");
        let after = breaks(&edited);
        assert_ne!(before, after, "editing paragraph {k} changes something");
        // Headings before it move with it, so its page is where the
        // headings above it start.
        let (sheet, _) = styles();
        let mut start = k;
        while start > 0 {
            let style = edited
                .paragraph(ids[start - 1])
                .is_some_and(|p| sheet.style_of(p).keep_with_next);
            if !style {
                break;
            }
            start -= 1;
        }
        let page = before
            .iter()
            .position(|p| p.iter().any(|q| q.block == start))
            .expect("the paragraph is on a page");
        assert_eq!(before[..page], after[..page], "editing paragraph {k}");
    }
}

#[test]
fn the_same_document_breaks_the_same_way() {
    assert_eq!(breaks(&sample()), breaks(&sample()));
}

/// The document with every kind of block (spec/documents/m2-blocks.ron).
fn blocks_document() -> Document {
    let blocks: Vec<story::BlockSpec> =
        ron::from_str(&spec("documents", "m2-blocks")).expect("a document");
    story::build(&neutral(), &blocks)
}

/// Lists, quotes, code and tables stay within the margins, and every
/// glyph run, markers' included, points at a block of the structure
/// that holds text.
#[test]
fn blocks_draw_within_the_margins_and_point_into_the_structure() {
    use scene::Role;
    let (sheet, style) = styles();
    let pages = canvas::automatic(&blocks_document(), &sheet, fonts());
    let roles = &pages.structure.blocks;
    for role in [
        Role::List { ordered: false },
        Role::List { ordered: true },
        Role::ListItem,
        Role::Label,
        Role::ListBody,
        Role::Quote,
        Role::Code,
        Role::Table,
        Role::Row,
        Role::Cell { header: true },
        Role::Cell { header: false },
    ] {
        assert!(roles.contains(&role), "{role:?}");
    }
    let mut labels = 0;
    for page in &pages.pages {
        for item in &page.items {
            let Item::Glyphs(run) = item else { continue };
            for glyph in &run.glyphs {
                let space = run.text[glyph.text.clone()].trim().is_empty();
                assert!(
                    glyph.at.x >= style.left - 1
                        && (space || glyph.at.x < style.width - style.right),
                    "{:?} at {} is outside the margins",
                    run.text,
                    glyph.at.x
                );
            }
            let block = run.source.expect("a source").block as usize;
            assert!(
                matches!(
                    roles[block],
                    Role::Paragraph
                        | Role::Heading(_)
                        | Role::Code
                        | Role::Cell { .. }
                        | Role::Label
                ),
                "{:?} points at {:?}",
                run.text,
                roles[block]
            );
            labels += usize::from(roles[block] == Role::Label);
        }
    }
    // Every item has its marker: 3 + 2 bulleted, 3 numbered, 2 quoted.
    assert_eq!(labels, 10);
}

/// A table's row pours as one block, as tall as its tallest cell and the
/// room around it; its header keeps with the row after it.
#[test]
fn a_tables_row_pours_as_one_block() {
    let (sheet, page) = styles();
    let laid = story::lay_out(&blocks_document(), &sheet, fonts(), page.body_width());
    let units = canvas::units(&laid);
    let blocks = canvas::blocks(&laid, &sheet.blocks);
    assert_eq!(units.len(), blocks.len());
    let rows: Vec<usize> = (0..units.len())
        .filter(|&u| laid[units[u].start].place.cell.is_some())
        .collect();
    assert_eq!(rows.len(), 5);
    let pad = sheet.blocks.cell_padding;
    for &u in &rows {
        assert_eq!(units[u].len(), 3, "three cells a row");
        let tallest = laid[units[u].clone()]
            .iter()
            .map(|c| c.layout.height)
            .max()
            .unwrap();
        assert_eq!(blocks[u].lines, [tallest + 2 * pad]);
    }
    assert!(blocks[rows[0]].keep_with_next);
    assert_eq!(blocks[rows[0]].space_before, sheet.blocks.table_space);
    assert_eq!(blocks[rows[4]].space_after, sheet.blocks.table_space);
    // Everything else is a paragraph of its own.
    assert_eq!(units.len(), laid.len() - 5 * 2);
}

/// A quote has the space its stylesheet gives it above and below
/// (review sjj5ak5a), as a table has: added to the space its first block
/// has above it and its last below, outside its bar. A sheet without it,
/// as Neutral is, sets quotes off with none.
#[test]
fn a_quote_has_its_sheets_space_above_and_below() {
    use story::{BlockSpec, props};
    let p = |text: &str| BlockSpec::Paragraph("Body".into(), vec![(text.into(), props(&[]))]);
    let cell = |text: &str| vec![(text.to_string(), props(&[]))];
    let story = [
        p("Above"),
        BlockSpec::Quote(vec![p("One"), p("Two")]),
        p("Between"),
        BlockSpec::Quote(vec![BlockSpec::Table(
            vec![String::new()],
            vec![vec![cell("Head")], vec![cell("Row")]],
        )]),
        p("Below"),
    ];
    let mut spaced = neutral();
    let space = 7 * text::units::POINT;
    spaced.document.quote_space = Some(text::units::Length::Pt(7.0));
    let poured = |spec: &story::SheetSpec| {
        let document = story::build(spec, &story);
        let sheet = StyleSheet::from_spec(spec);
        let laid = story::lay_out(&document, &sheet, fonts(), sheet.page().body_width());
        let blocks = canvas::blocks(&laid, &sheet.blocks);
        let pages = canvas::automatic(&document, &sheet, fonts());
        (blocks, pages)
    };
    let (plain, plain_pages) = poured(&neutral());
    let (with, pages) = poured(&spaced);
    let spacing = |b: &canvas::Block| (b.space_before, b.space_after);
    assert_eq!(plain.len(), 7);
    let more = [
        (0, 0),
        (space, 0),
        (0, space),
        (0, 0),
        (space, 0),
        (0, space),
        (0, 0),
    ];
    for (k, (before, after)) in more.iter().enumerate() {
        let (a, b) = spacing(&plain[k]);
        assert_eq!(spacing(&with[k]), (a + before, b + after), "block {k}");
    }
    // The table's own space is kept, the quote's added to it.
    let look = &StyleSheet::from_spec(&neutral()).blocks;
    assert_eq!(spacing(&plain[4]).0, look.table_space);
    // The bars are as tall as before, moved down by the space above them.
    let bar = scene::Color::rgb(look.quote_color.0, look.quote_color.1, look.quote_color.2);
    let bars = |pages: &canvas::Pages| -> Vec<scene::Rect> {
        pages.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Fill { path, color } if *color == bar => Some(bounds(path)),
                _ => None,
            })
            .collect()
    };
    let (a, b) = (bars(&plain_pages), bars(&pages));
    assert_eq!(a.len(), 2);
    assert_eq!(b[0].height, a[0].height);
    assert_eq!(b[0].y, a[0].y + space);
}

/// The rectangle a path of straight lines takes up.
fn bounds(path: &scene::Path) -> scene::Rect {
    let points: Vec<scene::Point> = path
        .0
        .iter()
        .filter_map(|s| match s {
            scene::Segment::MoveTo(p) | scene::Segment::LineTo(p) => Some(*p),
            _ => None,
        })
        .collect();
    let (x0, x1) = (
        points.iter().map(|p| p.x).min().unwrap_or(0),
        points.iter().map(|p| p.x).max().unwrap_or(0),
    );
    let (y0, y1) = (
        points.iter().map(|p| p.y).min().unwrap_or(0),
        points.iter().map(|p| p.y).max().unwrap_or(0),
    );
    scene::Rect::new(x0, y0, x1 - x0, y1 - y0)
}

/// A rule across the text, Markdown's thematic break (review jy4a2tx5),
/// pours as a hairline with room above and below, and is drawn across its
/// column in the rules' colour, in a quote between the quote's indent and
/// under its bar; and it's nothing in the structure, only drawn, so a PDF
/// has it as an artifact, not text. One that ends the story comes after
/// the last paragraph.
#[test]
fn rules_are_hairlines_across_their_column() {
    use story::{BlockSpec, props};
    let (sheet, style) = styles();
    let look = &sheet.blocks;
    let p = |text: &str| BlockSpec::Paragraph("Body".into(), vec![(text.into(), props(&[]))]);
    let with = story::build(
        &neutral(),
        &[
            p("Above"),
            BlockSpec::Rule,
            BlockSpec::Quote(vec![p("Quoted"), BlockSpec::Rule]),
            p("Below"),
            BlockSpec::Rule,
        ],
    );
    let without = story::build(
        &neutral(),
        &[p("Above"), BlockSpec::Quote(vec![p("Quoted")]), p("Below")],
    );
    let laid = story::lay_out(&with, &sheet, fonts(), style.body_width());
    let units = canvas::units(&laid);
    assert_eq!(units, [0..1, 1..1, 1..2, 2..2, 2..3, 3..3]);
    let blocks = canvas::blocks(&laid, look);
    let space = look.rule_space;
    for u in [1, 3, 5] {
        assert_eq!(blocks[u].lines, [look.hairline]);
        assert_eq!(
            (blocks[u].space_before, blocks[u].space_after),
            (space, space)
        );
        assert!(canvas::rule_at(&laid, &units, u).is_some(), "unit {u}");
    }
    assert!(canvas::rule_at(&laid, &units, 0).is_none());

    let pages = canvas::automatic(&with, &sheet, fonts());
    let plain = canvas::automatic(&without, &sheet, fonts());
    assert_eq!(pages.structure, plain.structure, "rules aren't in it");
    let color = scene::Color::rgb(look.rule_color.0, look.rule_color.1, look.rule_color.2);
    let rules: Vec<scene::Rect> = pages.pages[0]
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Fill { path, color: c } if *c == color => Some(bounds(path)),
            _ => None,
        })
        .collect();
    assert_eq!(rules.len(), 3, "{rules:?}");
    let indent = look.quote_indent;
    assert_eq!(
        (rules[0].x, rules[0].width),
        (style.left, style.body_width())
    );
    assert_eq!(
        (rules[1].x, rules[1].width),
        (style.left + indent, style.body_width() - indent)
    );
    assert_eq!(
        (rules[2].x, rules[2].width),
        (style.left, style.body_width())
    );
    assert!(rules[0].y < rules[1].y && rules[1].y < rules[2].y);
    // The quote's bar reaches down to its rule.
    let bar = scene::Color::rgb(look.quote_color.0, look.quote_color.1, look.quote_color.2);
    let bars: Vec<scene::Rect> = pages.pages[0]
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Fill { path, color: c } if *c == bar => Some(bounds(path)),
            _ => None,
        })
        .collect();
    assert_eq!(bars.len(), 1);
    assert_eq!(bars[0].y + bars[0].height, rules[1].y + rules[1].height);
    // No text: the glyphs are those of the story without rules.
    let glyphs = |pages: &canvas::Pages| -> String {
        pages.pages[0]
            .items
            .iter()
            .filter_map(|item| match item {
                Item::Glyphs(g) => Some(g.text.clone()),
                _ => None,
            })
            .collect()
    };
    assert_eq!(glyphs(&pages), glyphs(&plain));
}

/// Struck text is drawn with a line through it, as long as its glyphs; a
/// task's box is drawn in its bullet's place, with a tick if it's done.
/// Both are strokes and fills outside the reading order.
#[test]
fn struck_text_and_tasks_draw_their_lines_and_boxes() {
    use story::{BlockSpec, keys, props};
    let (sheet, _) = styles();
    let p = |text: &str| BlockSpec::Paragraph("Body".into(), vec![(text.into(), props(&[]))]);
    let mut document = story::build(
        &neutral(),
        &[
            BlockSpec::Paragraph(
                "Body".into(),
                vec![
                    ("Kept and ".into(), props(&[])),
                    (
                        "struck".into(),
                        props(&[(keys::STRIKETHROUGH, doc::Value::Bool(true))]),
                    ),
                ],
            ),
            BlockSpec::List(false, vec![vec![p("to do")], vec![p("done")]]),
        ],
    );
    let list = document.children(document.root())[1];
    for (item, done) in document
        .children(list)
        .to_vec()
        .into_iter()
        .zip([false, true])
    {
        document
            .apply(&Op::SetBlockProp {
                block: item,
                key: keys::TASK.to_string(),
                value: Some(doc::Value::Bool(done)),
            })
            .expect("it applies");
    }
    let plain = canvas::automatic(
        &story::build(&neutral(), &[p("Kept and struck")]),
        &sheet,
        fonts(),
    );
    let pages = canvas::automatic(&document, &sheet, fonts());
    let fills = |pages: &canvas::Pages| {
        pages.pages[0]
            .items
            .iter()
            .filter(|i| matches!(i, Item::Fill { .. }))
            .count()
    };
    assert_eq!(fills(&pages), fills(&plain) + 1, "a line through the text");
    let strokes: Vec<usize> = pages.pages[0]
        .items
        .iter()
        .filter_map(|i| match i {
            Item::Stroke { path, .. } => Some(path.0.len()),
            _ => None,
        })
        .collect();
    // Two boxes, and a tick in the second.
    assert_eq!(strokes, [5, 5, 3]);
    // No bullets: the boxes take their place.
    let bullets = pages.pages[0]
        .items
        .iter()
        .filter(|i| matches!(i, Item::Glyphs(g) if g.text == "•"))
        .count();
    assert_eq!(bullets, 0);
}

/// The notes sample for pages (spec/documents/m3-notes-pages.ron), in
/// Neutral's pages: each glyph run's page, its baseline down the page,
/// its text and the role of the block it points into.
fn notes_runs() -> (canvas::Pages, Vec<(usize, i64, String, scene::Role)>) {
    let blocks: Vec<story::BlockSpec> =
        ron::from_str(&spec("documents", "m3-notes-pages")).expect("a document");
    let document = story::build(&neutral(), &blocks);
    let sheet = StyleSheet::of(&document, &StyleSheet::from_spec(&neutral()));
    let pages = canvas::automatic(&document, &sheet, fonts());
    let mut runs = Vec::new();
    for (n, page) in pages.pages.iter().enumerate() {
        for item in &page.items {
            let Item::Glyphs(run) = item else { continue };
            let block = run.source.expect("a source").block as usize;
            runs.push((
                n,
                run.baseline,
                run.text.clone(),
                pages.structure.blocks[block],
            ));
        }
    }
    (pages, runs)
}

/// Footnotes go at the foot of the pages their marks fall on, below the
/// text, a long one going on at the next page's foot; endnotes go after
/// the text, under their title; and each note is tagged a Note, after
/// the block its mark is in, its paragraphs inside it (M3's W4).
#[test]
fn notes_go_where_their_series_put_them_and_are_tagged_notes() {
    use scene::Role;
    let (pages, runs) = notes_runs();
    let structure = &pages.structure;
    let notes: Vec<usize> = (0..structure.blocks.len())
        .filter(|&b| structure.blocks[b] == Role::Note)
        .collect();
    assert_eq!(notes.len(), 5, "three footnotes and two endnotes");
    for &note in &notes {
        // A paragraph is inside it.
        let inside = (note + 1..structure.blocks.len())
            .take_while(|&b| {
                let mut at = structure.parents[b];
                while let Some(p) = at {
                    if p as usize == note {
                        return true;
                    }
                    at = structure.parents[p as usize];
                }
                false
            })
            .count();
        assert!(inside >= 1, "note {note} holds its paragraphs");
    }
    let find = |text: &str| {
        runs.iter()
            .find(|r| r.2.contains(text))
            .unwrap_or_else(|| panic!("{text:?} drawn"))
    };
    // The first footnote at the foot of the first page, below its text.
    let note = find("The Chicago Manual");
    let text = find("That's only right");
    assert_eq!((note.0, text.0), (0, 0));
    assert!(note.1 > text.1, "the note is below the text");
    assert_eq!(note.3, Role::Paragraph);
    // The long note goes on at the second page's foot, below the text.
    let first = find("A note may be long");
    let rest = find("None of this is stored");
    assert_eq!((first.0, rest.0), (0, 1));
    let endnote = find("In Neutral they take");
    assert!(rest.1 > endnote.1, "the note's rest at the foot");
    // The endnotes after the text, under their title, a heading.
    let title = runs
        .iter()
        .find(|r| r.2.trim() == "Notes")
        .expect("the title");
    assert_eq!(title.3, Role::Heading(1));
    assert!(endnote.0 == title.0 && endnote.1 > title.1);
}

/// Footnotes numbered by page take their page's numbers where their
/// marks land (M3's W4; review 65vs1375): in Literary, whose footnotes
/// take symbols afresh on each page, two chapters on pages of their own,
/// each with a footnote, mark both "*", in the text and before the note,
/// where counting through the document would make the second "†".
#[test]
fn notes_numbered_by_page_take_their_pages_numbers() {
    let literary = story::SheetSpec::parse(&spec("styles", "literary")).expect("a stylesheet");
    let chapter = |n: &str| {
        [
            story::BlockSpec::Paragraph(
                "Heading 1".into(),
                vec![(format!("Chapter {n}"), Props::new())],
            ),
            story::BlockSpec::Noted(
                "Body".into(),
                vec![
                    ("A sentence with a note".into(), Props::new()),
                    ("\u{fffc}".into(), Props::new()),
                    (".".into(), Props::new()),
                ],
                vec![vec![story::BlockSpec::Paragraph(
                    "Note Text".into(),
                    vec![(format!("The note of chapter {n}."), Props::new())],
                )]],
            ),
        ]
    };
    let blocks: Vec<story::BlockSpec> = chapter("one").into_iter().chain(chapter("two")).collect();
    let document = story::build(&literary, &blocks);
    let program = StyleSheet::from_spec(&neutral());
    let sheet = StyleSheet::of(&document, &program);
    let pages = canvas::automatic(&document, &sheet, fonts());
    let symbols: Vec<(usize, String)> = pages
        .pages
        .iter()
        .enumerate()
        .flat_map(|(n, page)| {
            page.items.iter().filter_map(move |item| match item {
                Item::Glyphs(run) if matches!(run.text.as_str(), "*" | "†") => {
                    Some((n, run.text.clone()))
                }
                _ => None,
            })
        })
        .collect();
    let starred = |n: usize| symbols.iter().filter(|s| s.0 == n && s.1 == "*").count();
    assert!(symbols.iter().all(|s| s.1 == "*"), "{symbols:?}");
    let first = symbols.first().map(|s| s.0).expect("a mark");
    let last = symbols.last().map(|s| s.0).expect("a mark");
    assert!(last > first, "the chapters are on pages of their own");
    assert_eq!((starred(first), starred(last)), (2, 2), "{symbols:?}");
}
