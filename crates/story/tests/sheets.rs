//! A document's own stylesheet (M2 stage 9; docs/ARCHITECTURE.md, section
//! 6): stylesheets as files, made a document's own; styles resolved along
//! chains of any depth, named parts taken for their values, and where each
//! value comes from; marks as character styles; and one document's styles
//! brought into another's, matched by role and name.

use doc::{Document, ObjectId, Op, Props, Value};
use story::styles::{Level, find, valid};
use story::{SheetError, SheetSpec, StyleSheet, keys, props};
use text::units::{MILLIMETRE, POINT};

/// Every stylesheet that comes with xWorks, by name, as `spec/styles.ron`
/// lists them.
fn stylesheets() -> Vec<(String, SheetSpec)> {
    #[derive(serde::Deserialize)]
    struct List {
        stylesheets: Vec<String>,
    }
    let list = testkit::specs("")
        .expect("spec/")
        .into_iter()
        .find(|(n, _)| n == "styles")
        .expect("spec/styles.ron")
        .1;
    let list: List = ron::from_str(&list).expect("a list");
    let files = testkit::specs("styles").expect("spec/styles/");
    list.stylesheets
        .into_iter()
        .map(|name| {
            let text = &files
                .iter()
                .find(|(n, _)| *n == name)
                .unwrap_or_else(|| panic!("spec/styles/{name}.ron"))
                .1;
            let spec = SheetSpec::parse(text).unwrap_or_else(|e| panic!("{name}: {e}"));
            (name, spec)
        })
        .collect()
}

fn neutral() -> SheetSpec {
    stylesheets()
        .into_iter()
        .find(|(n, _)| n == "neutral")
        .expect("Neutral")
        .1
}

/// The ID of `document`'s style or part of `kind` named `name`.
fn named(document: &Document, kind: doc::StyleKind, name: &str) -> ObjectId {
    document
        .styles()
        .iter()
        .copied()
        .find(|&s| {
            let style = document.style(s).unwrap();
            style.kind == kind && style.props.get(keys::NAME) == Some(&Value::Text(name.into()))
        })
        .unwrap_or_else(|| panic!("no {} {name}", kind.name()))
}

/// The ID of `document`'s paragraph style named `name`.
fn id(document: &Document, name: &str) -> ObjectId {
    named(document, doc::StyleKind::Paragraph, name)
}

/// The ID of `document`'s face named `name`.
fn face(document: &Document, name: &str) -> ObjectId {
    named(document, doc::StyleKind::Face, name)
}

#[test]
fn every_stylesheet_reads_and_has_what_documents_need() {
    let sheets = stylesheets();
    assert_eq!(sheets[0].0, "neutral", "new documents take Neutral");
    for (name, spec) in &sheets {
        let sheet = StyleSheet::from_spec(spec);
        // Markdown's styles, by role, and a table's header row's.
        for role in [
            "body",
            "heading-1",
            "heading-2",
            "heading-3",
            "code",
            story::TABLE_HEADER,
        ] {
            assert!(
                sheet.by_role(role).is_some(),
                "{name} has a style for {role}"
            );
        }
        for level in 1..=6 {
            assert!(sheet.heading(level).is_some(), "{name} has Heading {level}");
        }
        assert!(
            sheet.code().is_some_and(|s| s.code),
            "{name}'s code is code"
        );
        // The marks, as character styles.
        for role in ["emphasis", "strong", "code", "link", "strikethrough"] {
            assert!(
                sheet
                    .character
                    .iter()
                    .any(|s| s.role.as_deref() == Some(role)),
                "{name} has a {role} mark"
            );
        }
        // Its faces and colours are parts (project owner, 2026-10-24,
        // review 30dmn1js), and its text names them.
        assert!(sheet.parts.iter().any(|p| p.kind == doc::StyleKind::Face));
        assert!(sheet.parts.iter().any(|p| p.kind == doc::StyleKind::Colour));
        let document = story::new_document(spec);
        let defaults = &document.stylesheet().unwrap().props;
        assert!(
            matches!(defaults.get(keys::FONT), Some(Value::Ref(_))),
            "{name}"
        );
        assert!(
            matches!(defaults.get(keys::COLOR), Some(Value::Ref(_))),
            "{name}"
        );
        assert_eq!(sheet.origin, Some((spec.name.clone(), spec.version)));
        assert!(sheet.page().body_width() > 0 && sheet.page().body_height() > 0);
    }
}

/// Every sheet that comes with xWorks has its notes (M3's W4): Footnotes,
/// at the foot of the page, and Endnotes, after the document, each a named
/// part setting its notes' text in Note Text and its marks' numbers in
/// Note Reference; notes that name no series are footnotes; and a sheet
/// from before notes takes the program's series, but for their text's
/// style, which is the program's sheet's.
#[test]
fn every_stylesheet_has_footnotes_and_endnotes() {
    use story::{NoteNumbering, NotePlace, Numbering};
    for (name, spec) in stylesheets() {
        let document = story::new_document(&spec);
        let sheet = StyleSheet::from_spec(&spec);
        let text = Some(id(&document, "Note Text"));
        let foot = sheet.footnotes();
        assert_eq!(
            foot.id,
            Some(named(&document, doc::StyleKind::Notes, "Footnotes")),
            "{name}"
        );
        assert_eq!(foot.place, NotePlace::Page, "{name}");
        assert_eq!(foot.text, text, "{name}");
        // Its marks are small, a share of the text's size, which their
        // style sets rather than a size of its own (review n10tc38g).
        let reference = named(&document, doc::StyleKind::Character, "Note Reference");
        assert_eq!(foot.reference_style, Some(reference), "{name}");
        assert!(
            (600..=700).contains(&foot.mark_size),
            "{name}'s marks are small"
        );
        assert_eq!(foot.reference.size, None, "{name}");
        let end = sheet.endnotes();
        assert_eq!(end.mark_size, foot.mark_size, "{name}");
        assert_eq!(end.place, NotePlace::Document, "{name}");
        assert_eq!(end.text, text, "{name}");
        assert_eq!(end.title, "Notes");
        // A note names its series, or takes the footnotes.
        let endnotes = Props::from([(keys::SERIES.to_string(), Value::Ref(end.id.unwrap()))]);
        assert_eq!(sheet.series_of(&endnotes), end);
        assert_eq!(sheet.series_of(&Props::new()), foot);
        // The parts and their styles write back as a file as they read.
        assert_eq!(
            SheetSpec::of(&document).unwrap().notes,
            spec.notes,
            "{name}"
        );
    }
    // Numbers, letters, Roman numerals, or symbols doubled past six.
    let symbols = NoteNumbering::of("*").unwrap();
    let marks: Vec<String> = [1, 2, 6, 7, 13].map(|n| symbols.number(n)).into();
    assert_eq!(marks, ["*", "†", "#", "**", "***"]);
    assert_eq!(
        NoteNumbering::of("i"),
        Some(NoteNumbering::Numbers(Numbering::LowerRoman))
    );
    assert_eq!(NoteNumbering::of("bullet"), None);
    // Neutral's version 3, from before notes: the program's series.
    let older = SheetSpec::parse(
        &testkit::specs("styles/versions")
            .expect("spec/styles/versions")
            .into_iter()
            .find(|(name, _)| name == "neutral-3")
            .expect("neutral-3.ron")
            .1,
    )
    .expect("a stylesheet");
    let document = story::new_document(&older);
    let program = StyleSheet::from_spec(&neutral());
    let sheet = StyleSheet::of(&document, &program);
    assert!(sheet.notes.is_empty());
    assert_eq!(sheet.footnotes().id, None);
    assert_eq!(sheet.footnotes().text, None);
    assert_eq!(sheet.footnotes().reference, program.footnotes().reference);
    assert_eq!(sheet.footnotes().reference_style, None);
    assert_eq!(sheet.footnotes().mark_size, program.footnotes().mark_size);
    assert_eq!(sheet.endnotes().numbering, program.endnotes().numbering);
}

/// A note's mark is sized by the text it's in, the one value relative to
/// another (project owner, 2026-11-09, review n10tc38g): its reference
/// style's share, or one up its chain, or else the program's, whatever
/// size the style sets itself; and only a character style sets it.
#[test]
fn a_marks_size_is_its_reference_styles_share() {
    let program = StyleSheet::from_spec(&neutral());
    assert_eq!(program.footnotes().mark_size, 650);
    let mut spec = neutral();
    fn reference(s: &mut SheetSpec) -> &mut story::sheet::StyleSpec {
        s.character
            .iter_mut()
            .find(|c| c.name == "Note Reference")
            .expect("Note Reference")
    }
    // Set up the chain, and a size of its own, which marks don't take.
    let mut base = reference(&mut spec).clone();
    base.name = "Small".to_string();
    base.role = None;
    base.mark_size = Some(500);
    spec.character.push(base);
    let r = reference(&mut spec);
    r.mark_size = None;
    r.based_on = Some("Small".to_string());
    r.size = Some(text::units::Length::Pt(30.0));
    let spec = SheetSpec::parse(&spec.write()).expect("it reads");
    let document = story::new_document(&spec);
    let sheet = StyleSheet::of(&document, &program);
    assert_eq!(sheet.footnotes().mark_size, 500);
    assert_eq!(sheet.endnotes().mark_size, 500);
    // Said nowhere along it, the program's.
    let mut unsaid = spec.clone();
    for c in &mut unsaid.character {
        c.mark_size = None;
    }
    let document = story::new_document(&unsaid);
    assert_eq!(
        StyleSheet::of(&document, &program).footnotes().mark_size,
        650
    );
    assert_eq!(StyleSheet::from_spec(&unsaid).footnotes().mark_size, 1000);
    // Written back as it reads.
    assert_eq!(
        SheetSpec::of(&story::new_document(&spec))
            .unwrap()
            .character,
        spec.character
    );
    // Past its limits, or on what isn't a character style, it's refused.
    for (what, change) in [
        (
            "too small",
            (|s: &mut SheetSpec| s.character[0].mark_size = Some(249)) as fn(&mut SheetSpec),
        ),
        ("too large", |s| s.character[0].mark_size = Some(1001)),
        ("a paragraph style", |s| {
            s.paragraph[0].mark_size = Some(650)
        }),
        ("the defaults", |s| s.defaults.mark_size = Some(650)),
    ] {
        let mut bad = neutral();
        change(&mut bad);
        assert!(
            matches!(SheetSpec::parse(&bad.write()), Err(SheetError::Invalid(_))),
            "{what}"
        );
    }
}

/// A sheet's note series must number its notes in a numbering there is,
/// and name styles the sheet has.
#[test]
fn a_bad_note_series_is_refused() {
    let good = neutral();
    for (what, change) in [
        (
            "numbering",
            (|s: &mut SheetSpec| s.notes[0].numbering = "bullet".into()) as fn(&mut SheetSpec),
        ),
        ("reference", |s| {
            s.notes[0].reference = Some("Nothing".into())
        }),
        ("text", |s| s.notes[1].text = Some("Strong".into())),
        ("most", |s| s.notes[0].most = Some(1001)),
        ("name", |s| s.notes[1].name = s.notes[0].name.clone()),
    ] {
        let mut spec = good.clone();
        change(&mut spec);
        assert!(
            matches!(SheetSpec::parse(&spec.write()), Err(SheetError::Invalid(_))),
            "{what}"
        );
    }
}

/// Every earlier version of the stylesheets that come with xWorks is kept,
/// frozen, in `spec/styles/versions/` as NAME-VERSION.ron (review
/// sjj5ak5a), so a document that copied one takes a newer three-way: each
/// reads and passes the checks, is a version of a sheet that comes with
/// xWorks, older than its current file, and every version before the
/// current one is there.
#[test]
fn every_earlier_version_is_kept_and_older() {
    let current = stylesheets();
    let kept = testkit::specs("styles/versions").expect("spec/styles/versions/");
    let mut seen: Vec<(String, u32)> = Vec::new();
    for (file, text) in &kept {
        let spec = SheetSpec::parse(text).unwrap_or_else(|e| panic!("{file}: {e}"));
        let (stem, version) = file
            .rsplit_once('-')
            .unwrap_or_else(|| panic!("{file} isn't NAME-VERSION"));
        assert_eq!(version, spec.version.to_string(), "{file}");
        let (_, now) = current
            .iter()
            .find(|(n, _)| n == stem)
            .unwrap_or_else(|| panic!("{file} is a version of no sheet"));
        assert_eq!(spec.name, now.name, "{file}");
        assert!(
            spec.version < now.version,
            "{file} is older than {stem}.ron, at {}",
            now.version
        );
        seen.push((stem.to_string(), spec.version));
    }
    for (stem, spec) in &current {
        for version in 1..spec.version {
            assert!(
                seen.contains(&(stem.clone(), version)),
                "spec/styles/versions/{stem}-{version}.ron is kept"
            );
        }
    }
}

/// Every style and part of every sheet that comes with xWorks has a role,
/// one of its kind's own, so a document's copy is matched by it however
/// the person renames it (review sjj5ak5a). Kept versions are as they
/// were.
#[test]
fn every_style_and_part_has_a_role_of_its_own() {
    for (name, spec) in stylesheets() {
        let document = story::new_document(&spec);
        let mut seen = std::collections::BTreeSet::new();
        for &id in document.styles() {
            let style = document.style(id).unwrap();
            let Some(Value::Text(role)) = style.props.get(keys::ROLE) else {
                panic!("{name}: {:?} has no role", style.props.get(keys::NAME));
            };
            assert!(
                seen.insert((style.kind, role.clone())),
                "{name}: two of a kind have the role {role}"
            );
        }
    }
}

/// Neutral is M2's look from before documents held their own styles.
#[test]
fn neutral_is_m2s_look() {
    let sheet = StyleSheet::from_spec(&neutral());
    let body = sheet.default_style();
    assert_eq!(body.name, "Body");
    assert_eq!(
        (body.family.as_str(), body.size, body.space_after, body.bold),
        ("Source Serif 4", 11 * POINT, 6 * POINT, false)
    );
    let h1 = sheet.heading(1).unwrap();
    assert_eq!(
        (
            h1.family.as_str(),
            h1.size,
            h1.bold,
            h1.space_before,
            h1.space_after,
            h1.keep_with_next
        ),
        ("Inter", 20 * POINT, true, 18 * POINT, 6 * POINT, true)
    );
    let h4 = sheet.heading(4).unwrap();
    assert_eq!((h4.size, h4.space_before), (11 * POINT, 8 * POINT));
    let h6 = sheet.heading(6).unwrap();
    assert_eq!(
        (h6.size, h6.italic, h6.bold, h6.heading),
        (10 * POINT, true, true, Some(6))
    );
    // A table's header row as header rows were by their place: the body's
    // text, bold.
    let header = sheet.table_header().unwrap();
    assert_eq!(header.name, "Table Header");
    assert_eq!(header.base, body.id);
    assert_eq!(
        story::ParagraphStyle {
            bold: false,
            ..header.clone()
        },
        story::ParagraphStyle {
            id: header.id,
            name: header.name.clone(),
            role: header.role.clone(),
            base: header.base,
            ..body.clone()
        }
    );
    assert!(header.bold);
    let code = sheet.code().unwrap();
    assert_eq!(
        (code.family.as_str(), code.size, code.ligatures),
        ("JetBrains Mono", 19 * POINT / 2, text::Ligatures::NONE)
    );
    assert_eq!(
        (sheet.page().width, sheet.page().height, sheet.page().left),
        (210 * MILLIMETRE, 297 * MILLIMETRE, 25 * MILLIMETRE)
    );
    assert_eq!(sheet.tabs.interval, 25 * MILLIMETRE / 2);
    let bullets = sheet.list(false, None);
    assert_eq!(
        (bullets.bullets.clone(), bullets.indent),
        (vec!["•".to_string(), "–".to_string()], 18 * POINT)
    );
    assert_eq!(sheet.list(true, None).number(3), "3.");
    assert_eq!(sheet.blocks.code_tint, (243, 243, 240));
    assert_eq!(sheet.blocks.quote_color, (196, 196, 196));
    // Links in their colour, and inline code in the code face with no
    // ligatures, from the marks' character styles.
    let link = story::styles::MARKS
        .iter()
        .position(|(k, _)| *k == keys::LINK)
        .unwrap();
    assert_eq!(sheet.mark(link).color, Some((25, 80, 170)));
    let code = story::styles::MARKS
        .iter()
        .position(|(k, _)| *k == keys::CODE)
        .unwrap();
    assert_eq!(sheet.mark(code).family.as_deref(), Some("JetBrains Mono"));
}

/// A style sets only what differs from the style it's based on, so a
/// change to a base reaches every style based on it, at any depth.
#[test]
fn a_change_to_a_base_reaches_every_style_up_the_chain() {
    let spec = neutral();
    let mut document = story::new_document(&spec);
    let heading = id(&document, "Heading");
    document
        .apply(&Op::SetStyleProp {
            style: heading,
            key: keys::FONT.to_string(),
            value: Some(Value::Text("Noto Serif".to_string())),
        })
        .unwrap();
    let program = StyleSheet::from_spec(&spec);
    let sheet = StyleSheet::of(&document, &program);
    for level in 1..=6 {
        assert_eq!(
            sheet.heading(level).unwrap().family,
            "Noto Serif",
            "Heading {level}"
        );
    }
    // Heading 6 is based on Heading 5, which is based on Heading: a chain
    // of three, and Heading 5's size reaches Heading 6.
    let h5 = id(&document, "Heading 5");
    document
        .apply(&Op::SetStyleProp {
            style: h5,
            key: keys::SIZE.to_string(),
            value: Some(Value::Int(13 * POINT)),
        })
        .unwrap();
    let sheet = StyleSheet::of(&document, &program);
    assert_eq!(sheet.heading(6).unwrap().size, 13 * POINT);
    assert_eq!(sheet.default_style().family, "Source Serif 4");
}

/// Changing a part, such as the Text face, changes every style that uses
/// it, in one place, without basing every style on Body.
#[test]
fn a_part_changes_every_style_that_names_it() {
    let spec = neutral();
    let mut document = story::new_document(&spec);
    let text = face(&document, "Text");
    let link = named(&document, doc::StyleKind::Colour, "Link");
    document
        .apply_all(&[
            Op::SetStyleProp {
                style: text,
                key: keys::FAMILY.to_string(),
                value: Some(Value::Text("Noto Serif".to_string())),
            },
            Op::SetStyleProp {
                style: link,
                key: keys::COLOR.to_string(),
                value: Some(Value::Text("#aa0000".to_string())),
            },
        ])
        .unwrap();
    let sheet = StyleSheet::of(&document, &StyleSheet::from_spec(&spec));
    assert_eq!(sheet.default_style().family, "Noto Serif");
    assert_eq!(sheet.defaults.family, "Noto Serif");
    assert_eq!(
        sheet.heading(1).unwrap().family,
        "Inter",
        "headings have a face of their own"
    );
    let k = story::styles::MARKS
        .iter()
        .position(|(k, _)| *k == keys::LINK)
        .unwrap();
    assert_eq!(sheet.mark(k).color, Some((0xaa, 0, 0)));
}

/// Where each value comes from: the style itself, one up its chain, a part
/// it names, or the defaults.
#[test]
fn each_value_says_where_it_comes_from() {
    let document = story::new_document(&neutral());
    let h1 = id(&document, "Heading 1");
    let heading = id(&document, "Heading");
    let body = id(&document, "Body");
    let get = |style, key: &str| {
        find(&document, Some(style), key, true, &valid(key))
            .unwrap()
            .1
    };
    assert_eq!(get(h1, keys::SIZE).level, Level::Style(h1));
    assert_eq!(get(h1, keys::BOLD).level, Level::Style(heading));
    let face = get(h1, keys::FONT);
    assert_eq!(face.level, Level::Style(heading));
    assert_eq!(face.part, Some(self::face(&document, "Heading")));
    let from_defaults = get(body, keys::FONT);
    assert_eq!(from_defaults.level, Level::Defaults);
    assert_eq!(from_defaults.part, Some(self::face(&document, "Text")));
    assert_eq!(get(body, keys::SPACE_AFTER).level, Level::Style(body));
}

/// Marks are character styles: emphasis and strong look as the sheet
/// says, absolutely, so strong in a bold heading is bold, not undone.
#[test]
fn marks_are_character_styles() {
    let spec = neutral();
    let mut document = story::document(
        &spec,
        &[
            (
                "Heading 1",
                vec![
                    ("bold ", props(&[])),
                    ("strong", props(&[(keys::BOLD, Value::Bool(true))])),
                ],
            ),
            (
                "Body",
                vec![("emphasis", props(&[(keys::ITALIC, Value::Bool(true))]))],
            ),
        ],
    );
    let program = StyleSheet::from_spec(&spec);
    let spans = |document: &Document| -> Vec<(u16, bool)> {
        let sheet = StyleSheet::of(document, &program);
        document
            .paragraphs()
            .iter()
            .flat_map(|&p| story::spans(document.paragraph(p).unwrap(), &sheet))
            .map(|s| (s.style.weight, s.style.italic))
            .collect()
    };
    assert_eq!(spans(&document), [(700, false), (700, false), (400, true)]);
    // Emphasis made bold and upright instead: a value, not a toggle.
    let emphasis = document
        .styles()
        .iter()
        .copied()
        .find(|&s| {
            document.style(s).unwrap().props.get(keys::ROLE)
                == Some(&Value::Text("emphasis".into()))
        })
        .unwrap();
    document
        .apply_all(&[
            Op::SetStyleProp {
                style: emphasis,
                key: keys::ITALIC.to_string(),
                value: Some(Value::Bool(false)),
            },
            Op::SetStyleProp {
                style: emphasis,
                key: keys::BOLD.to_string(),
                value: Some(Value::Bool(true)),
            },
        ])
        .unwrap();
    assert_eq!(spans(&document), [(700, false), (700, false), (700, false)]);
}

/// A document's stylesheet written as a file reads back as the same
/// stylesheet, for every one that comes with xWorks.
#[test]
fn a_stylesheet_written_reads_back_the_same() {
    for (name, spec) in stylesheets() {
        let document = story::new_document(&spec);
        let written = SheetSpec::of(&document).expect("it writes").write();
        let again = SheetSpec::parse(&written).unwrap_or_else(|e| panic!("{name}: {e}\n{written}"));
        assert_eq!(
            StyleSheet::from_spec(&again),
            StyleSheet::from_spec(&spec),
            "{name}"
        );
    }
}

/// A quote's space above and below is its sheet's (review sjj5ak5a), kept
/// as the document's and written back as the sheet's; a sheet without it
/// sets quotes off with none, not with the program's.
#[test]
fn a_quotes_space_is_its_sheets_or_none() {
    let mut spec = neutral();
    assert_eq!(spec.document.quote_space, None, "Neutral has none");
    assert_eq!(StyleSheet::from_spec(&spec).blocks.quote_space, 0);
    spec.document.quote_space = Some(text::units::Length::Pt(7.0));
    let program = StyleSheet::from_spec(&spec);
    assert_eq!(program.blocks.quote_space, 7 * POINT);
    let document = story::new_document(&spec);
    assert_eq!(
        document.stylesheet().unwrap().props.get(keys::QUOTE_SPACE),
        Some(&Value::Int(7 * POINT))
    );
    let written = SheetSpec::of(&document).expect("it writes");
    assert_eq!(
        written.document.quote_space,
        Some(text::units::Length::Pt(7.0))
    );
    assert_eq!(SheetSpec::parse(&written.write()).unwrap(), written);
    // A document whose sheet lacks it, with a program's that has it.
    let without = story::new_document(&neutral());
    assert_eq!(StyleSheet::of(&without, &program).blocks.quote_space, 0);
}

/// A file from outside is checked: what doesn't hold together, or is past
/// a limit, is refused, and nothing panics.
#[test]
fn a_bad_stylesheet_is_refused() {
    let good = neutral().write();
    let refused = |text: &str| SheetSpec::parse(text).is_err();
    assert!(refused(""));
    assert!(refused("not RON at all"));
    assert!(refused("()"));
    let swap = |from: &str, to: &str| {
        assert!(good.contains(from), "{from}");
        good.replacen(from, to, 1)
    };
    // A style based on one that isn't there, or on itself.
    assert!(refused(&swap(
        "based_on: \"Heading 5\"",
        "based_on: \"Heading 9\""
    )));
    let mut looping = neutral();
    looping
        .paragraph
        .iter_mut()
        .find(|s| s.name == "Heading")
        .unwrap()
        .based_on = Some("Heading 1".to_string());
    assert!(matches!(looping.check(), Err(SheetError::Invalid(_))));
    // A face or a colour that isn't there; a colour that isn't one.
    assert!(refused(&swap("face: \"Code\"", "face: \"Mono\"")));
    assert!(refused(&swap("colour: \"#1950aa\"", "colour: \"blue\"")));
    // Sizes and margins past their limits.
    assert!(refused(&swap("size: Pt(11.0)", "size: Pt(100000.0)")));
    assert!(refused(&swap("left: Mm(25.0)", "left: Mm(500.0)")));
    let mut many = neutral();
    let body = many.paragraph[0].clone();
    for n in 0..600 {
        let mut s = body.clone();
        s.name = format!("Style {n}");
        s.role = None;
        many.paragraph.push(s);
    }
    assert!(many.check().is_err());
    // A quote's space past an inch.
    let mut spaced = neutral();
    spaced.document.quote_space = Some(text::units::Length::Pt(100.0));
    assert!(spaced.check().is_err());
    // Too large to read.
    assert!(refused(&" ".repeat(story::sheet::MOST_BYTES + 1)));
    // Bytes of any kind give an error or a stylesheet, never a panic.
    for cut in (0..good.len()).step_by(97) {
        if good.is_char_boundary(cut) {
            let _ = SheetSpec::parse(&good[..cut]);
        }
    }
}

/// The destination's styles win as pasting brings another document's in,
/// matched by role and name; those it lacks come along with their chains;
/// nothing is renamed "Body 2".
#[test]
fn merging_matches_by_role_and_name_and_brings_what_is_missing() {
    let spec = neutral();
    let mut theirs = story::new_document(&spec);
    let their_body = id(&theirs, "Body");
    let new_style = theirs.new_id();
    let deeper = theirs.new_id();
    let sheet = theirs.sheet().unwrap();
    let style = |base, name: &str| doc::Style {
        sheet,
        kind: doc::StyleKind::Paragraph,
        base: Some(base),
        props: Props::from([
            (keys::NAME.to_string(), Value::Text(name.to_string())),
            (keys::SIZE.to_string(), Value::Int(9 * POINT)),
        ]),
    };
    theirs
        .apply_all(&[
            Op::SetStyleProp {
                style: their_body,
                key: keys::SIZE.to_string(),
                value: Some(Value::Int(14 * POINT)),
            },
            Op::InsertStyle {
                sheet,
                after: None,
                id: new_style,
                style: style(their_body, "Caption"),
            },
            Op::InsertStyle {
                sheet,
                after: None,
                id: deeper,
                style: style(new_style, "Small Caption"),
            },
        ])
        .unwrap();
    let ours = story::new_document(&spec);
    let mut pasted = ours.clone();
    let (ops, map) = story::merge(&mut pasted, &theirs, false);
    // Body matched ours, which keeps its size; Caption and Small Caption
    // came along, Caption based on our Body.
    assert_eq!(map[&their_body], id(&ours, "Body"));
    let caption = map[&new_style];
    assert_eq!(pasted.style(caption).unwrap().base, Some(id(&ours, "Body")));
    assert_eq!(pasted.style(map[&deeper]).unwrap().base, Some(caption));
    let program = StyleSheet::from_spec(&spec);
    assert_eq!(
        StyleSheet::of(&pasted, &program).default_style().size,
        11 * POINT
    );
    let mut names: Vec<(doc::StyleKind, &Value)> = pasted
        .styles()
        .iter()
        .filter_map(|&s| {
            let style = pasted.style(s).unwrap();
            Some((style.kind, style.props.get(keys::NAME)?))
        })
        .collect();
    let all = names.len();
    names.sort_by_key(|(k, n)| (*k, format!("{n:?}")));
    names.dedup();
    assert_eq!(names.len(), all, "no style is there twice, nor renamed");
    // The operations make the same change to the document as it was.
    let mut again = ours.clone();
    again.apply_all(&ops).unwrap();
    assert_eq!(again, pasted);
    // Pasting again brings nothing new: everything matches now.
    let (more, _) = story::merge(&mut pasted, &theirs, false);
    assert!(more.is_empty());

    // Replacing the stylesheet: theirs wins, and our own styles stay.
    let mut replaced = ours.clone();
    story::merge(&mut replaced, &theirs, true);
    let sheet = StyleSheet::of(&replaced, &program);
    assert_eq!(sheet.default_style().size, 14 * POINT);
    assert!(sheet.paragraph.iter().any(|s| s.name == "Small Caption"));
    let changes = story::changes(&ours, &theirs);
    assert!(
        changes
            .iter()
            .any(|c| c.style == "Body" && c.what.contains("size 14 pt"))
    );
    assert!(
        changes
            .iter()
            .any(|c| c.style == "Caption" && c.what.starts_with("a new"))
    );
    assert!(story::changes(&replaced, &theirs).is_empty());
}

/// Pasting brings only the styles the pasted text uses, with what they
/// need: their chains, and the parts their values name. Book's First
/// Paragraph comes along into Neutral, based on Neutral's Body; Book's
/// other styles match Neutral's, or don't come at all.
#[test]
fn pasting_brings_only_the_styles_used() {
    let sheets = stylesheets();
    let spec = |name: &str| sheets.iter().find(|(n, _)| n == name).unwrap().1.clone();
    let book = story::new_document(&spec("book"));
    let ours = story::new_document(&spec("neutral"));
    let first = id(&book, "First Paragraph");
    // A style of Book's own that names a part: a colour of its own.
    let mut theirs = book.clone();
    let sheet = theirs.sheet().unwrap();
    let (colour, caption) = (theirs.new_id(), theirs.new_id());
    theirs
        .apply_all(&[
            Op::InsertStyle {
                sheet,
                after: None,
                id: colour,
                style: doc::Style {
                    sheet,
                    kind: doc::StyleKind::Colour,
                    base: None,
                    props: Props::from([
                        (keys::NAME.to_string(), Value::Text("Rust".into())),
                        (keys::COLOR.to_string(), Value::Text("#a04020".into())),
                    ]),
                },
            },
            Op::InsertStyle {
                sheet,
                after: None,
                id: caption,
                style: doc::Style {
                    sheet,
                    kind: doc::StyleKind::Paragraph,
                    base: Some(first),
                    props: Props::from([
                        (keys::NAME.to_string(), Value::Text("Caption".into())),
                        (keys::COLOR.to_string(), Value::Ref(colour)),
                    ]),
                },
            },
        ])
        .unwrap();
    // Body alone: nothing comes, as Neutral has a Body.
    let mut pasted = ours.clone();
    let (ops, map) = story::merge_used(&mut pasted, &theirs, &[id(&book, "Body")].into());
    assert!(ops.is_empty(), "{ops:?}");
    assert_eq!(map[&id(&book, "Body")], id(&ours, "Body"));
    // Caption: it, First Paragraph up its chain, and the colour it names,
    // and nothing else.
    let mut pasted = ours.clone();
    let (ops, map) = story::merge_used(&mut pasted, &theirs, &[caption].into());
    let added: Vec<ObjectId> = ops
        .iter()
        .filter_map(|op| match op {
            Op::InsertStyle { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(added.len(), 3, "{ops:?}");
    let style = pasted.style(map[&caption]).unwrap();
    assert_eq!(style.base, Some(map[&first]));
    assert_eq!(
        style.props.get(keys::COLOR),
        Some(&Value::Ref(map[&colour]))
    );
    assert_eq!(
        pasted.style(map[&first]).unwrap().base,
        Some(id(&ours, "Body"))
    );
    assert_eq!(map.get(&id(&book, "Table Header")), None, "not used");
    let mut again = ours.clone();
    again.apply_all(&ops).unwrap();
    assert_eq!(again, pasted);
}

/// A technical document's headings are numbered: counted by level, a
/// heading starting its level's count again under each above it.
#[test]
fn numbered_headings_are_counted_by_level() {
    let spec = neutral();
    let mut document = story::document(
        &spec,
        &[
            ("Heading 1", vec![("One", props(&[]))]),
            ("Heading 2", vec![("One one", props(&[]))]),
            ("Heading 2", vec![("One two", props(&[]))]),
            ("Body", vec![("Text", props(&[]))]),
            ("Heading 1", vec![("Two", props(&[]))]),
            ("Heading 2", vec![("Two one", props(&[]))]),
        ],
    );
    let heading = id(&document, "Heading");
    document
        .apply(&Op::SetStyleProp {
            style: heading,
            key: keys::NUMBERED.to_string(),
            value: Some(Value::Bool(true)),
        })
        .unwrap();
    let sheet = StyleSheet::of(&document, &StyleSheet::from_spec(&spec));
    let markers: Vec<Option<String>> = story::flow(&document, &sheet, 100 * MILLIMETRE)
        .entries
        .iter()
        .map(|e| e.place.marker.clone())
        .collect();
    assert_eq!(
        markers,
        [
            Some("1.".to_string()),
            Some("1.1.".to_string()),
            Some("1.2.".to_string()),
            None,
            Some("2.".to_string()),
            Some("2.1.".to_string()),
        ]
    );
}

/// The markers and places of a document's story's paragraphs, in `spec`:
/// each one's marker, indent and gap.
fn markers(document: &Document, spec: &SheetSpec) -> Vec<(Option<String>, i64, i64)> {
    let sheet = StyleSheet::of(document, &StyleSheet::from_spec(spec));
    story::flow(document, &sheet, 100 * MILLIMETRE)
        .entries
        .iter()
        .map(|e| (e.place.marker.clone(), e.place.indent, e.place.gap))
        .collect()
}

/// Sets `list`'s level `k`'s `what` to `value`.
fn set_level(document: &mut Document, list: ObjectId, k: usize, what: &str, value: Value) {
    document
        .apply(&Op::SetStyleProp {
            style: list,
            key: keys::level(k, what),
            value: Some(value),
        })
        .unwrap();
}

/// A list definition's levels (project owner, 2026-10-26, review
/// sjj5ak5a): each level's marker, a bullet or numbering (1, a, A, i, I)
/// with the text around the number, the number it starts at, its indent
/// and the room after its marker. A definition that sets none numbers
/// every level alike and bullets them by depth, as before; and the levels
/// are kept when the sheet is written as a file.
#[test]
fn a_list_definitions_levels_mark_and_place_their_items() {
    use story::BlockSpec;
    let spec = neutral();
    let p = |t: &str| BlockSpec::Paragraph("Body".into(), vec![(t.into(), props(&[]))]);
    let blocks = [BlockSpec::List(
        true,
        vec![
            vec![
                p("one"),
                BlockSpec::List(
                    true,
                    vec![
                        vec![p("one.a")],
                        vec![p("one.b"), BlockSpec::List(true, vec![vec![p("deep")]])],
                    ],
                ),
            ],
            vec![p("two")],
        ],
    )];
    let mut document = story::build(&spec, &blocks);
    let (indent, gap) = (18 * POINT, 6 * POINT);
    let m = |s: &str| Some(s.to_string());
    assert_eq!(
        markers(&document, &spec),
        [
            (m("1."), indent, gap),
            (m("1."), 2 * indent, gap),
            (m("2."), 2 * indent, gap),
            (m("1."), 3 * indent, gap),
            (m("2."), indent, gap),
        ]
    );
    // Level 2 lettered in brackets from c; level 3 in small roman,
    // indented less, its marker closer.
    let numbers = named(&document, doc::StyleKind::List, "Numbers");
    set_level(
        &mut document,
        numbers,
        2,
        keys::LEVEL_MARKER,
        Value::Text("a".into()),
    );
    set_level(
        &mut document,
        numbers,
        2,
        keys::LEVEL_READS,
        Value::Text("(1)".into()),
    );
    set_level(&mut document, numbers, 2, keys::LEVEL_START, Value::Int(3));
    set_level(
        &mut document,
        numbers,
        3,
        keys::LEVEL_MARKER,
        Value::Text("i".into()),
    );
    set_level(
        &mut document,
        numbers,
        3,
        keys::LEVEL_INDENT,
        Value::Int(9 * POINT),
    );
    set_level(
        &mut document,
        numbers,
        3,
        keys::LEVEL_GAP,
        Value::Int(3 * POINT),
    );
    assert_eq!(
        markers(&document, &spec),
        [
            (m("1."), indent, gap),
            (m("(c)"), 2 * indent, gap),
            (m("(d)"), 2 * indent, gap),
            (m("i."), 2 * indent + 9 * POINT, 3 * POINT),
            (m("2."), indent, gap),
        ]
    );
    // A bulleted level of a numbered list, and a bullet of its own.
    set_level(
        &mut document,
        numbers,
        1,
        keys::LEVEL_MARKER,
        Value::Text("bullet".into()),
    );
    set_level(
        &mut document,
        numbers,
        1,
        keys::LEVEL_BULLET,
        Value::Text("▸".into()),
    );
    assert_eq!(markers(&document, &spec)[0].0, m("▸"));
    // Kept as a file, and read back.
    let written = SheetSpec::of(&document).expect("it writes").write();
    let again = SheetSpec::parse(&written).unwrap_or_else(|e| panic!("{e}\n{written}"));
    let mine = StyleSheet::of(&document, &StyleSheet::from_spec(&spec));
    let read = StyleSheet::from_spec(&again);
    assert_eq!(read.lists, mine.lists);
}

/// Numbers in each numbering, as lists and headings write them: letters
/// on past z as spreadsheets' columns go, and Roman numerals up to 3999,
/// past which, as for nought, they're written in figures.
#[test]
fn numbers_are_written_in_each_numbering() {
    use story::Numbering;
    let n = |numbering: Numbering, n: i64| numbering.number(n);
    assert_eq!(n(Numbering::Decimal, 12), "12");
    assert_eq!(n(Numbering::LowerAlpha, 1), "a");
    assert_eq!(n(Numbering::LowerAlpha, 26), "z");
    assert_eq!(n(Numbering::LowerAlpha, 27), "aa");
    assert_eq!(n(Numbering::UpperAlpha, 28), "AB");
    assert_eq!(n(Numbering::LowerRoman, 1994), "mcmxciv");
    assert_eq!(n(Numbering::UpperRoman, 4), "IV");
    assert_eq!(n(Numbering::UpperRoman, 4000), "4000");
    assert_eq!(n(Numbering::LowerAlpha, 0), "0");
    for code in ["1", "a", "A", "i", "I", "bullet"] {
        assert_eq!(Numbering::of(code).map(Numbering::code), Some(code));
    }
    assert_eq!(Numbering::of("x"), None);
}

/// Technical's headings are numbered as its Headings list definition
/// says: its first level made Roman numerals renumbers them (review
/// sjj5ak5a).
#[test]
fn heading_numbers_follow_their_list_definition() {
    let spec = stylesheets()
        .into_iter()
        .find(|(n, _)| n == "technical")
        .expect("Technical")
        .1;
    let mut document = story::document(
        &spec,
        &[
            ("Heading 1", vec![("One", props(&[]))]),
            ("Heading 2", vec![("One one", props(&[]))]),
            ("Heading 1", vec![("Two", props(&[]))]),
        ],
    );
    let numbers = |document: &Document| -> Vec<Option<String>> {
        markers(document, &spec).into_iter().map(|m| m.0).collect()
    };
    let m = |s: &str| Some(s.to_string());
    assert_eq!(numbers(&document), [m("1"), m("1.1"), m("2")]);
    let headings = named(&document, doc::StyleKind::List, "Headings");
    set_level(
        &mut document,
        headings,
        1,
        keys::LEVEL_MARKER,
        Value::Text("I".into()),
    );
    set_level(
        &mut document,
        headings,
        2,
        keys::LEVEL_MARKER,
        Value::Text("a".into()),
    );
    assert_eq!(numbers(&document), [m("I"), m("I.a"), m("II")]);
    // Counted from where a level starts.
    set_level(&mut document, headings, 1, keys::LEVEL_START, Value::Int(0));
    assert_eq!(numbers(&document), [m("0"), m("0.a"), m("I")]);
}

/// Containers lend geometry: in a sheet whose body text is justified and
/// indented, as Book's is, a table's cells sit at the start of their
/// columns without the indent, and an item's first line starts at its
/// marker; a paragraph in neither keeps both.
#[test]
fn containers_lend_their_geometry() {
    let book = stylesheets()
        .into_iter()
        .find(|(n, _)| n == "book")
        .expect("Book")
        .1;
    let body =
        |text: &str| story::BlockSpec::Paragraph("Body".into(), vec![(text.into(), Props::new())]);
    let document = story::build(
        &book,
        &[
            body("Plain"),
            story::BlockSpec::List(false, vec![vec![body("Item")]]),
            story::BlockSpec::Table(
                vec![String::new()],
                vec![vec![vec![("Cell".into(), Props::new())]]],
            ),
        ],
    );
    let sheet = StyleSheet::from_spec(&book);
    let flow = story::flow(&document, &sheet, 100 * MILLIMETRE);
    let at = |k: usize| {
        let entry = &flow.entries[k];
        let p = document.paragraph(entry.id).unwrap();
        (
            story::indents_at(p, &sheet, &entry.place).first,
            story::align_at(p, &sheet, &entry.place),
        )
    };
    let indent = sheet.default_style().indents.first;
    assert!(indent > 0);
    assert_eq!(at(0), (indent, text::Align::Justify));
    assert_eq!(at(1), (0, text::Align::Justify));
    assert_eq!(at(2), (0, text::Align::Start));
}
