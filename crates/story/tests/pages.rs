//! Page styles and breaks (M3's W2; docs/ARCHITECTURE.md, section 6,
//! "Write's pages, notes and fields"): page styles chain, each naming the
//! one that follows it, based on each other as other styles are, with
//! their sides and numbering; stylesheet files hold them all; and a
//! paragraph starts a page as it or its style says, its own break over its
//! style's, key by key.

use doc::{Document, ObjectId, Op, Props, StyleKind, Value};
use story::sheet::{PageBreakSpec, PageSpec};
use story::{Numbering, PageBreak, SheetSpec, Side, StyleSheet, keys};
use text::units::{Length, MILLIMETRE};

fn neutral() -> SheetSpec {
    let text = testkit::specs("styles")
        .expect("spec/styles/")
        .into_iter()
        .find(|(n, _)| n == "neutral")
        .expect("spec/styles/neutral.ron")
        .1;
    SheetSpec::parse(&text).expect("Neutral reads")
}

/// A page style of this name and role, setting nothing else.
fn page(name: &str, role: &str) -> PageSpec {
    PageSpec {
        name: name.to_string(),
        role: Some(role.to_string()),
        ..PageSpec::default()
    }
}

/// Neutral with a book's chain of page styles: a title page followed by
/// front matter numbered in Roman numerals, which follows itself; chapter
/// pages, two-sided; and a chapter opening based on them, lower, followed
/// by them. Heading 1 starts a right-hand chapter opening.
fn book() -> SheetSpec {
    let mut spec = neutral();
    let mm = Length::Mm;
    spec.page = None;
    spec.pages = vec![
        PageSpec {
            next: Some("Front matter".to_string()),
            numbers: Some("i".to_string()),
            based_on: Some("Chapter pages".to_string()),
            ..page("Title page", "first-page")
        },
        PageSpec {
            numbers: Some("i".to_string()),
            based_on: Some("Chapter pages".to_string()),
            ..page("Front matter", "front-matter")
        },
        PageSpec {
            next: Some("Chapter pages".to_string()),
            top: Some(mm(60.0)),
            based_on: Some("Chapter pages".to_string()),
            ..page("Chapter opening", "chapter-opening")
        },
        PageSpec {
            mirrored: Some(true),
            width: Some(mm(148.0)),
            height: Some(mm(210.0)),
            top: Some(mm(17.0)),
            bottom: Some(mm(23.0)),
            left: Some(mm(20.0)),
            right: Some(mm(14.0)),
            ..page("Chapter pages", "page")
        },
    ];
    let heading = spec
        .paragraph
        .iter_mut()
        .find(|s| s.name == "Heading 1")
        .expect("Heading 1");
    heading.page_break = Some(PageBreakSpec::Right);
    heading.page_break_style = Some("Chapter opening".to_string());
    spec
}

/// The ID of `document`'s style of `kind` named `name`.
fn named(document: &Document, kind: StyleKind, name: &str) -> ObjectId {
    document
        .styles()
        .iter()
        .copied()
        .find(|&s| {
            let style = document.style(s).unwrap();
            style.kind == kind && style.props.get(keys::NAME) == Some(&Value::Text(name.into()))
        })
        .unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn page_styles_chain_and_take_from_their_bases() {
    let spec = book();
    spec.check().expect("the chain holds together");
    let sheet = StyleSheet::from_spec(&spec);
    let pages = &sheet.pages;
    assert_eq!(pages.len(), 4);
    // Each followed by the one it names, or by itself.
    assert_eq!(
        pages.iter().map(|p| p.next).collect::<Vec<_>>(),
        [1, 1, 3, 3]
    );
    assert_eq!(
        pages.iter().map(|p| p.numbers).collect::<Vec<_>>(),
        [
            Numbering::LowerRoman,
            Numbering::LowerRoman,
            Numbering::Decimal,
            Numbering::Decimal
        ]
    );
    // What a page style doesn't set comes from the one it's based on.
    for p in pages {
        assert_eq!((p.width, p.height), (148 * MILLIMETRE, 210 * MILLIMETRE));
        assert!(p.mirrored);
        assert_eq!(p.body_width(), 114 * MILLIMETRE);
    }
    assert_eq!(pages[2].top, 60 * MILLIMETRE);
    assert_eq!(pages[3].top, 17 * MILLIMETRE);
    // The first is the document's start; the chain settles in front
    // matter, whose width paragraphs are laid out to.
    assert_eq!(sheet.page(), pages[0]);
    assert_eq!(sheet.settled_page(), pages[1]);
    // Mirrored on a left-hand page, even-numbered.
    assert_eq!(pages[3].left_of(1), 20 * MILLIMETRE);
    assert_eq!(pages[3].left_of(2), 14 * MILLIMETRE);
    assert!(story::right_hand(3) && !story::right_hand(4) && story::right_hand(-1));
}

#[test]
fn every_page_style_is_written_back() {
    let spec = book();
    let document = story::new_document(&spec);
    let written = SheetSpec::of(&document).expect("it writes");
    assert_eq!(written.pages.len(), 4, "{:?}", written.pages);
    assert_eq!(written.page, None);
    let again = SheetSpec::parse(&written.write()).expect("it reads back");
    assert_eq!(StyleSheet::from_spec(&again), StyleSheet::from_spec(&spec));
    let heading = again
        .paragraph
        .iter()
        .find(|s| s.name == "Heading 1")
        .unwrap();
    assert_eq!(heading.page_break, Some(PageBreakSpec::Right));
    assert_eq!(heading.page_break_style.as_deref(), Some("Chapter opening"));
}

#[test]
fn a_file_from_before_chains_has_one_page_style_for_pages() {
    let mut spec = neutral();
    if spec.page.is_none() {
        // Written as one style of the role "page", as before chains.
        let mut first = spec.pages.remove(0);
        first.role = None;
        spec.pages.clear();
        spec.page = Some(first);
    }
    let document = story::new_document(&spec);
    let pages: Vec<_> = document
        .styles()
        .iter()
        .filter_map(|&id| document.style(id))
        .filter(|s| s.kind == StyleKind::Page)
        .collect();
    assert_eq!(pages.len(), 1);
    assert_eq!(
        pages[0].props.get(keys::ROLE),
        Some(&Value::Text("page".into()))
    );
}

#[test]
fn a_bad_chain_is_refused() {
    let refused = |change: &dyn Fn(&mut SheetSpec)| {
        let mut spec = book();
        change(&mut spec);
        spec.check().is_err()
    };
    assert!(refused(&|s| s.pages[0].next = Some("Nowhere".into())));
    assert!(refused(&|s| s.pages[0].based_on = Some("Nowhere".into())));
    assert!(refused(&|s| s.pages[3].based_on = Some("Title page".into())));
    assert!(refused(&|s| s.pages[1].numbers = Some("bullet".into())));
    assert!(refused(&|s| s.pages[3].width = None));
    assert!(refused(&|s| s.pages[2].top = Some(Length::Mm(200.0))));
    assert!(refused(&|s| s.pages[1].role = Some("page".into())));
    assert!(refused(&|s| s.pages[1].name = "Chapter pages".into()));
    assert!(refused(&|s| s.pages.clear()));
    assert!(refused(&|s| s.page = Some(s.pages[3].clone())));
    assert!(refused(&|s| {
        s.paragraph[0].page_break_style = Some("Nowhere".into());
    }));
    assert!(refused(&|s| s.paragraph[0].page_break_number = Some(10_000)));
    // In a file, a break written wrongly doesn't read.
    let text = book().write();
    assert!(text.contains("page_break: Right"), "{text}");
    assert!(SheetSpec::parse(&text.replacen("page_break: Right", "page_break: Up", 1)).is_err());
}

/// A document in [`book`] of a heading and a paragraph.
fn chapter() -> Document {
    story::document(
        &book(),
        &[
            ("Heading 1", vec![("One", Props::new())]),
            ("Body", vec![("Text.", Props::new())]),
        ],
    )
}

fn set(document: &mut Document, paragraph: ObjectId, key: &str, value: Option<Value>) {
    document
        .apply(&Op::SetParaProp {
            paragraph,
            key: key.to_string(),
            value,
        })
        .expect("it applies");
}

#[test]
fn a_paragraphs_own_break_goes_over_its_styles() {
    let mut document = chapter();
    let sheet = StyleSheet::from_spec(&book());
    let sheet = StyleSheet::of(&document, &sheet);
    let ids = document.paragraphs().to_vec();
    let opening = sheet.page_index(named(&document, StyleKind::Page, "Chapter opening"));
    let front = named(&document, StyleKind::Page, "Front matter");
    let break_of = |document: &Document, k: usize| {
        story::page_break(document.paragraph(ids[k]).unwrap(), &sheet)
    };
    // A heading starts a right-hand chapter opening, as its style says;
    // body text starts nothing.
    assert_eq!(
        break_of(&document, 0),
        Some(PageBreak {
            side: Side::Right,
            style: opening,
            number: None
        })
    );
    assert_eq!(break_of(&document, 1), None);
    // Its own number restarts the pages, its style's side and page style
    // kept; its own page style names another.
    set(
        &mut document,
        ids[0],
        keys::PAGE_BREAK_NUMBER,
        Some(Value::Int(1)),
    );
    set(
        &mut document,
        ids[0],
        keys::PAGE_BREAK_STYLE,
        Some(Value::Ref(front)),
    );
    assert_eq!(
        break_of(&document, 0),
        Some(PageBreak {
            side: Side::Right,
            style: sheet.page_index(front),
            number: Some(1)
        })
    );
    // Its own "none" starts none, whatever its style says; a value past
    // its limits is as if unset.
    set(
        &mut document,
        ids[0],
        keys::PAGE_BREAK,
        Some(Value::Text("none".into())),
    );
    assert_eq!(break_of(&document, 0), None);
    set(
        &mut document,
        ids[0],
        keys::PAGE_BREAK,
        Some(Value::Text("sideways".into())),
    );
    assert_eq!(break_of(&document, 0).map(|b| b.side), Some(Side::Right));
    // Body text given a break of its own starts the next page, in the
    // page style the chain gives it.
    set(
        &mut document,
        ids[1],
        keys::PAGE_BREAK,
        Some(Value::Text("page".into())),
    );
    assert_eq!(
        break_of(&document, 1),
        Some(PageBreak {
            side: Side::Next,
            style: None,
            number: None
        })
    );
    assert!(story::own_page_break(document.paragraph(ids[1]).unwrap()));
    // Laid out, a paragraph carries its break, but a table's cell never.
    let laid = story::lay_out(&document, &sheet, fonts(), 100 * MILLIMETRE);
    assert!(laid[1].page_break.is_some());
    let cell = |text: &str| vec![(text.to_string(), Props::new())];
    let mut table = story::build(
        &book(),
        &[story::BlockSpec::Table(
            vec![String::new()],
            vec![vec![cell("Head")], vec![cell("Cell")]],
        )],
    );
    let ids = table.paragraphs().to_vec();
    for &id in &ids {
        set(
            &mut table,
            id,
            keys::PAGE_BREAK,
            Some(Value::Text("page".into())),
        );
    }
    let sheet = StyleSheet::of(&table, &sheet);
    let laid = story::lay_out(&table, &sheet, fonts(), 100 * MILLIMETRE);
    assert!(laid.iter().all(|p| p.page_break.is_none()));
}

fn fonts() -> &'static text::Fonts {
    static FONTS: std::sync::OnceLock<text::Fonts> = std::sync::OnceLock::new();
    FONTS.get_or_init(|| {
        let mut fonts = text::Fonts::new();
        for (name, bytes) in testkit::fonts::load().expect("the bundled fonts") {
            fonts.add(bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        let spec: text::FontSpec =
            ron::from_str(&testkit::fonts::spec().expect("fonts.ron")).expect("valid");
        fonts.set_fallbacks(&spec);
        fonts
    })
}

/// A paragraph set again from one of its lines at another width, as a
/// page of that width does where it crosses onto it, and spliced after
/// the lines before, covers its text, and its later lines fit the new
/// width, drawn from the same left edge.
#[test]
fn a_paragraph_set_again_at_another_width_is_spliced_whole() {
    let text = "A paragraph long enough to run over several lines at either \
                width, so that setting it again from one of its middle lines \
                at a narrower width gives it more lines than it had."
        .repeat(2);
    let document = story::document(&neutral(), &[("Body", vec![(text.as_str(), Props::new())])]);
    let sheet = StyleSheet::from_spec(&neutral());
    let id = document.paragraphs()[0];
    let hyphenation = text::Hyphenation::new();
    let (wide, narrow) = (120 * MILLIMETRE, 70 * MILLIMETRE);
    let at = |width| story::Place::top(width);
    let mut laid = story::lay_out_at(&document, id, &at(wide), &sheet, fonts(), &hyphenation);
    let before = laid.layout.lines.len();
    assert!(before >= 4, "{before} lines");
    let from = laid.layout.lines[2].range.start;
    let rest = story::lay_out_from(
        &document,
        id,
        &at(narrow),
        &sheet,
        fonts(),
        &hyphenation,
        from,
    );
    assert_eq!(rest.layout.lines[0].range.start, from);
    laid.splice(2, rest);
    let lines = &laid.layout.lines;
    assert!(lines.len() > before, "narrower, it has more lines");
    let mut end = 0;
    let mut top = 0;
    for (k, line) in lines.iter().enumerate() {
        assert_eq!((line.range.start, line.top), (end, top), "line {k}");
        if k >= 2 {
            assert!(line.width <= narrow, "line {k} fits the narrower width");
        }
        end = line.range.end;
        top += line.height;
    }
    assert_eq!(end, text.len());
}
