//! Notes in a story (M3's W4; review 65vs1375): marks numbered as they're
//! read, never stored, each series counting on its own and starting again
//! where it says; a mark laid out as its number, small and raised, as wide
//! as it; and a note's blocks laid out as an inset under the paragraph
//! whose mark names it.

use std::sync::OnceLock;

use doc::{Document, ObjectId, Value};
use story::{BlockSpec, SheetSpec, StyleSheet, keys, props};
use text::Fonts;

const WIDTH: i64 = 6 * text::units::INCH;

fn sheet_spec(name: &str) -> SheetSpec {
    let source = testkit::specs("styles")
        .expect("spec/styles")
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("spec/styles/{name}.ron"))
        .1;
    SheetSpec::parse(&source).expect("a stylesheet")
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

fn h1(text: &str) -> BlockSpec {
    BlockSpec::Paragraph("Heading 1".into(), vec![(text.into(), props(&[]))])
}

/// A paragraph of `text`, whose `¤`s are marks of notes saying `notes`,
/// in turn; with `end`, endnotes'.
fn noted(text: &str, notes: &[&str], end: bool) -> BlockSpec {
    let series = if end {
        props(&[(keys::SERIES, Value::Text("endnotes".into()))])
    } else {
        props(&[])
    };
    let runs = text
        .split_inclusive('¤')
        .flat_map(|piece| match piece.strip_suffix('¤') {
            Some(before) => vec![
                (before.to_string(), props(&[])),
                ("\u{fffc}".to_string(), series.clone()),
            ],
            None => vec![(piece.to_string(), props(&[]))],
        })
        .filter(|(t, _)| !t.is_empty())
        .collect();
    BlockSpec::Noted(
        "Body".into(),
        runs,
        notes
            .iter()
            .map(|n| {
                vec![BlockSpec::Paragraph(
                    "Note Text".into(),
                    vec![(n.to_string(), props(&[]))],
                )]
            })
            .collect(),
    )
}

/// The numbers the story's marks give their notes, each with its note's
/// text, in reading order.
fn numbers(document: &Document, sheet: &StyleSheet) -> Vec<(String, String)> {
    story::flow(document, sheet, WIDTH)
        .notes
        .iter()
        .map(|n| {
            let first = document.children(n.note)[0];
            (
                n.number.clone(),
                document.paragraph(first).unwrap().text.clone(),
            )
        })
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// Marks are numbered in reading order, each series counting on its own:
/// Neutral's footnotes in figures, its endnotes in Roman numerals.
#[test]
fn marks_are_numbered_as_they_are_read() {
    let spec = sheet_spec("neutral");
    let document = story::build(
        &spec,
        &[
            noted("One¤ and two¤.", &["first", "second"], false),
            BlockSpec::List(false, vec![vec![noted("An item¤.", &["third"], false)]]),
            noted("Late¤ and later¤.", &["i", "ii"], true),
            noted("Last¤.", &["fourth"], false),
        ],
    );
    let sheet = StyleSheet::of(&document, &StyleSheet::from_spec(&spec));
    assert_eq!(
        numbers(&document, &sheet),
        pairs(&[
            ("1", "first"),
            ("2", "second"),
            ("3", "third"),
            ("i", "i"),
            ("ii", "ii"),
            ("4", "fourth"),
        ])
    );
    // Each paragraph's place has its marks' numbers, in its text's order.
    let flow = story::flow(&document, &sheet, WIDTH);
    let marks: Vec<Vec<String>> = flow
        .entries
        .iter()
        .map(|e| e.place.marks.iter().map(|(_, n)| n.clone()).collect())
        .collect();
    assert_eq!(
        marks,
        [vec!["1", "2"], vec!["3"], vec!["i", "ii"], vec!["4"]]
    );
    // And the outline shows each note under its paragraph.
    let outline = story::outline(&document, &sheet);
    assert_eq!(outline[0], "Body: One\u{fffc} and two\u{fffc}.");
    assert!(outline[1].starts_with("  note"));
    assert_eq!(outline[2], "    Note Text: first");
}

/// Book numbers its notes afresh in each chapter, at each heading of level
/// 1; Literary marks its with symbols.
#[test]
fn a_series_counts_again_where_it_says() {
    let book = sheet_spec("book");
    let document = story::build(
        &book,
        &[
            h1("One"),
            noted("A¤ b¤.", &["a", "b"], false),
            h1("Two"),
            noted("C¤.", &["c"], false),
        ],
    );
    let sheet = StyleSheet::of(&document, &StyleSheet::from_spec(&book));
    assert_eq!(
        numbers(&document, &sheet),
        pairs(&[("1", "a"), ("2", "b"), ("1", "c")])
    );
    let literary = sheet_spec("literary");
    let document = story::build(&literary, &[noted("A¤ b¤ c¤.", &["a", "b", "c"], false)]);
    let sheet = StyleSheet::of(&document, &StyleSheet::from_spec(&literary));
    assert_eq!(
        numbers(&document, &sheet),
        pairs(&[("*", "a"), ("†", "b"), ("‡", "c")])
    );
}

/// A mark is laid out as its number, as wide as its number set in Note
/// Reference, which is smaller than the text, and raised; its paragraph is
/// laid out again only where its number changes, as its place holds it.
#[test]
fn a_mark_is_its_number_small_and_raised() {
    let spec = sheet_spec("neutral");
    let mut document = story::build(&spec, &[noted("Text¤ more.", &["a note"], false)]);
    let sheet = StyleSheet::of(&document, &StyleSheet::from_spec(&spec));
    let hyphenation = text::Hyphenation::new();
    let lay_out = |document: &Document| {
        let flow = story::flow(document, &sheet, WIDTH);
        let entry = flow.entries[0].clone();
        let laid = story::lay_out_at(
            document,
            entry.id,
            &entry.place,
            &sheet,
            fonts(),
            &hyphenation,
        );
        (entry, laid)
    };
    let (entry, laid) = lay_out(&document);
    assert_eq!(laid.marks.len(), 1);
    let mark = &laid.marks[0];
    assert_eq!(mark.offset, "Text".len());
    let size = |l: &text::Layout| l.lines[0].runs[0].size;
    assert!(
        size(&mark.number) < size(&laid.layout),
        "smaller than the text"
    );
    assert!(mark.rise > 0, "raised");
    let placed = laid.layout.lines[0].objects[0];
    assert_eq!(placed.offset, mark.offset);
    assert_eq!(placed.width, mark.number.lines[0].width);
    // A note before it makes it 2: its place, and so its layout, differ.
    let first = entry.id;
    let op = story::note_op(
        &mut document,
        first,
        0,
        doc::Props::new(),
        None,
        None,
        "before",
    );
    document.apply(&op).unwrap();
    let (again, laid) = lay_out(&document);
    assert_ne!(again.place, entry.place);
    assert_eq!(
        again
            .place
            .marks
            .iter()
            .map(|(_, n)| n.as_str())
            .collect::<Vec<_>>(),
        ["1", "2"]
    );
    assert_eq!(laid.marks.len(), 2);
}

/// A mark is sized by the text it's in, as a superscript is (project
/// owner, 2026-11-09, review n10tc38g): its series' share of the text's
/// size, so a mark in a heading is larger than one in the body, and one
/// in text set larger is larger too; each sheet's share is its own.
#[test]
fn a_mark_is_sized_by_the_text_its_in() {
    let size = |l: &text::Layout| l.lines[0].runs[0].size;
    for name in ["neutral", "book", "technical"] {
        let spec = sheet_spec(name);
        let heading = match noted("Heading¤", &["a"], false) {
            BlockSpec::Noted(_, runs, notes) => BlockSpec::Noted("Heading 1".into(), runs, notes),
            _ => unreachable!(),
        };
        let mut large = noted("Large¤", &["c"], false);
        if let BlockSpec::Noted(_, runs, _) = &mut large {
            for (_, props) in runs.iter_mut() {
                props.insert(keys::SIZE.to_string(), Value::Int(24 * text::units::POINT));
            }
        }
        let document = story::build(
            &spec,
            &[heading, noted("Body¤ text.", &["b"], false), large],
        );
        let sheet = StyleSheet::of(&document, &StyleSheet::from_spec(&spec));
        let share = sheet.footnotes().mark_size;
        let laid = story::lay_out(&document, &sheet, fonts(), WIDTH);
        let marks: Vec<(i64, i64)> = laid
            .iter()
            .filter(|p| p.place.note.is_none())
            .map(|p| (size(&p.layout), size(&p.marks[0].number)))
            .collect();
        assert_eq!(marks.len(), 3, "{name}");
        for &(text, mark) in &marks {
            assert_eq!(mark, text * share / 1000, "{name}: {share} of {text}");
        }
        assert!(marks[0].1 > marks[1].1, "{name}: larger in the heading");
        assert!(marks[2].1 > marks[1].1, "{name}: larger in larger text");
    }
    assert_eq!(
        StyleSheet::from_spec(&sheet_spec("neutral"))
            .footnotes()
            .mark_size,
        650
    );
    assert_eq!(
        StyleSheet::from_spec(&sheet_spec("book"))
            .footnotes()
            .mark_size,
        700
    );
}

/// A note's blocks are laid out as an inset under the paragraph whose
/// mark names it: further in, its number its first paragraph's marker, a
/// bar at its edge, and each place naming the note.
#[test]
fn a_notes_blocks_are_an_inset_under_its_paragraph() {
    let spec = sheet_spec("neutral");
    let document = story::build(
        &spec,
        &[BlockSpec::Noted(
            "Body".into(),
            vec![("Said".into(), props(&[])), ("\u{fffc}".into(), props(&[]))],
            vec![vec![
                BlockSpec::Paragraph("Note Text".into(), vec![("One.".into(), props(&[]))]),
                BlockSpec::List(
                    false,
                    vec![vec![BlockSpec::Paragraph(
                        "Note Text".into(),
                        vec![("Two.".into(), props(&[]))],
                    )]],
                ),
            ]],
        )],
    );
    let sheet = StyleSheet::of(&document, &StyleSheet::from_spec(&spec));
    let flow = story::flow(&document, &sheet, WIDTH);
    let numbered = &flow.notes[0];
    let base = &flow.entries[0].place;
    let inset = story::note_flow(&document, &sheet, numbered.note, base, &numbered.number);
    assert_eq!(inset.entries.len(), 2);
    assert!(inset.containers.contains(&numbered.note));
    let first = &inset.entries[0].place;
    assert_eq!(first.note, Some(numbered.note));
    assert_eq!(first.marker.as_deref(), Some("1."));
    assert_eq!(first.indent, base.indent + sheet.blocks.quote_indent);
    assert_eq!(first.quotes.last(), Some(&(numbered.note, base.indent)));
    let second = &inset.entries[1].place;
    assert_eq!(second.note, Some(numbered.note));
    assert!(second.indent > first.indent, "its list indents it further");
    // Laid out, a note's paragraph is in Note Text, smaller than Body.
    let laid = story::lay_out_at(
        &document,
        inset.entries[0].id,
        first,
        &sheet,
        fonts(),
        &text::Hyphenation::new(),
    );
    let body = sheet.default_style().size;
    assert!(laid.layout.lines[0].runs[0].size < body);
    let _: ObjectId = numbered.paragraph;
}
