//! A file edited again and again, by property tests: a Markdown file with
//! footnotes, numbered and named, references repeated, definitions
//! unreferenced and repeated, read and then edited in turn as a person
//! edits it (`edits`), written through the one `File` after each edit as
//! the app writes it, is written as a writer that never wrote it before
//! writes it, from the same file: what the writer kept from writing it
//! last, the blocks it made and the notes' labels, is what it would make
//! afresh.

mod edits;

use markdown::{File, Settings};
use proptest::prelude::*;
use story::StyleSheet;

/// Neutral, which Markdown files take, as objects and resolved.
fn neutral() -> &'static (Vec<(doc::ObjectId, doc::Object)>, StyleSheet) {
    static NEUTRAL: std::sync::OnceLock<(Vec<(doc::ObjectId, doc::Object)>, StyleSheet)> =
        std::sync::OnceLock::new();
    NEUTRAL.get_or_init(|| {
        let source = testkit::specs("styles")
            .expect("spec/styles")
            .into_iter()
            .find(|(name, _)| name == "neutral")
            .expect("spec/styles/neutral.ron")
            .1;
        let spec = story::SheetSpec::parse(&source).expect("neutral.ron is a stylesheet");
        (spec.objects(story::SHEET_AT), StyleSheet::from_spec(&spec))
    })
}

/// Labels, numbered and named, two of them the same folded.
const LABELS: [&str; 6] = ["1", "2", "3", "a", "A", "note"];

const WORDS: [&str; 7] = [
    "one", "two", "*three*", "`four`", "five.", "[six](u)", "Seven",
];

/// Text: words, and references to footnotes, some repeated.
fn text() -> impl Strategy<Value = String> {
    let piece = prop_oneof![
        3 => prop::sample::select(&WORDS[..]).prop_map(|w| format!(" {w}")),
        2 => prop::sample::select(&LABELS[..]).prop_map(|l| format!("[^{l}]")),
    ];
    prop::collection::vec(piece, 1..6).prop_map(|p| format!("x{}", p.concat()))
}

/// A footnote's definition, of one paragraph or two.
fn definition() -> impl Strategy<Value = String> {
    (
        prop::sample::select(&LABELS[..]),
        text(),
        prop::option::of(text()),
    )
        .prop_map(|(label, first, more)| match more {
            Some(more) => format!("[^{label}]: {first}\n\n    {more}"),
            None => format!("[^{label}]: {first}"),
        })
}

/// A block of a Markdown file, as its text.
fn block() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => text(),
        3 => definition(),
        1 => text().prop_map(|t| format!("# {t}")),
        1 => text().prop_map(|t| format!("> {t}")),
        1 => definition().prop_map(|d| format!("> {}", d.replace('\n', "\n> "))),
        1 => (text(), text()).prop_map(|(a, b)| format!("- {a}\n- {b}")),
        1 => text().prop_map(|t| format!("| head |\n| ---- |\n| {t} |")),
        1 => Just("```\n[^1] in code\n```".to_string()),
    ]
}

/// A Markdown file with footnotes.
fn file() -> impl Strategy<Value = String> {
    prop::collection::vec(block(), 1..8).prop_map(|blocks| blocks.join("\n\n") + "\n")
}

/// Writes `document` through `file` and as a writer that never wrote,
/// `fresh`, does: what each wrote, or the error.
fn both(file: &mut File, fresh: &File, document: &doc::Document) -> [Result<String, String>; 2] {
    let sheet = &neutral().1;
    let text = |w: Result<Vec<u8>, markdown::Unheld>| {
        w.map(|b| String::from_utf8_lossy(&b).into_owned())
            .map_err(|e| format!("{e:?}"))
    };
    [
        text(file.write(document, sheet)),
        text(fresh.clone().write(document, sheet)),
    ]
}

/// The paragraph of `document` whose text starts with `start`.
fn paragraph(document: &doc::Document, start: &str) -> doc::ObjectId {
    document
        .paragraphs()
        .into_iter()
        .find(|&id| {
            document
                .paragraph(id)
                .is_some_and(|p| p.text.starts_with(start))
        })
        .expect("the paragraph")
}

/// A note deleted whose label a paragraph written afresh repeats, kept as
/// written: that paragraph is written afresh again, as what it reads back
/// as changed with the note, here refused, as a fresh writer refuses it.
#[test]
fn a_note_deleted_has_its_label_repeated_written_afresh() {
    let (objects, _) = neutral();
    let settings = Settings {
        sheet: objects,
        language: None,
        sizes: &|_| None,
    };
    let read =
        markdown::read(b"# One[^2]\n\n- Two[^2]\n\n[^2]: Note.\n", &settings).expect("it reads");
    let mut file = read.file.clone();
    let mut document = read.document.clone();
    let two = paragraph(&document, "Two");
    let end = document.paragraph(two).expect("a paragraph").len();
    document
        .apply(&doc::Op::InsertText {
            paragraph: two,
            offset: end,
            text: "x".into(),
            runs: vec![doc::Run::new(1, doc::Props::new())],
        })
        .expect("it types");
    let [written, afresh] = both(&mut file, &read.file, &document);
    assert_eq!(written, afresh);
    let one = paragraph(&document, "One");
    document
        .apply(&doc::Op::DeleteText {
            paragraph: one,
            offset: 3,
            len: 1,
        })
        .expect("the mark and its note go");
    let [written, afresh] = both(&mut file, &read.file, &document);
    assert_eq!(written, afresh);
}

/// A number typed into text kept as written, a definition nothing refers
/// to, which a new note was numbered with: the note is numbered again,
/// past it, as a fresh writer numbers it.
#[test]
fn a_new_notes_number_typed_in_text_kept_as_written() {
    let (objects, _) = neutral();
    let settings = Settings {
        sheet: objects,
        language: None,
        sizes: &|_| None,
    };
    let read = markdown::read(b"One[^1].\n\n[^1]: First.\n\n[^3]: Unused.\n", &settings)
        .expect("it reads");
    let mut file = read.file.clone();
    let mut document = read.document.clone();
    let one = paragraph(&document, "One");
    let op = story::note_op(&mut document, one, 4, doc::Props::new(), None, None, "New.");
    document.apply(&op).expect("a new note");
    let [written, afresh] = both(&mut file, &read.file, &document);
    assert_eq!(written, afresh);
    assert!(
        written.as_ref().is_ok_and(|w| w.contains("One[^1][^2].")),
        "{written:?}"
    );
    let unused = paragraph(&document, "[^3]");
    document
        .apply(&doc::Op::InsertText {
            paragraph: unused,
            offset: 0,
            text: "[^2]".into(),
            runs: vec![doc::Run::new(4, doc::Props::new())],
        })
        .expect("it types");
    let [written, afresh] = both(&mut file, &read.file, &document);
    assert_eq!(written, afresh);
    assert!(
        written.as_ref().is_ok_and(|w| !w.contains("One[^1][^2].")),
        "{written:?}"
    );
}

proptest! {
    #![proptest_config(ProptestConfig { max_shrink_iters: 2000, ..ProptestConfig::default() })]

    /// Each edit written through one file, as typing writes it, is written
    /// as a fresh writer writes it, or refused alike. An edit whose first
    /// byte has its top bit set isn't written before the next, as edits
    /// made at once aren't.
    #[test]
    fn edits_written_through_one_file_are_written_as_afresh(
        text in file(),
        edits in prop::collection::vec(any::<[u8; 4]>(), 1..16),
    ) {
        let (objects, sheet) = neutral();
        let settings = Settings { sheet: objects, language: None, sizes: &|_| None };
        let read = markdown::read(text.as_bytes(), &settings).expect("it reads");
        let fresh: &File = &read.file;
        let mut file = read.file.clone();
        let mut document = read.document.clone();
        let mut done = Vec::new();
        for (n, edit) in edits.iter().enumerate() {
            let Some(what) = edits::apply(&mut document, *edit) else {
                continue;
            };
            done.push(what);
            if edit[0] & 0x80 != 0 && n + 1 < edits.len() {
                continue;
            }
            let written = file.write(&document, sheet);
            let afresh = fresh.clone().write(&document, sheet);
            prop_assert_eq!(
                written.as_ref().map(|b| String::from_utf8_lossy(b).into_owned()),
                afresh.as_ref().map(|b| String::from_utf8_lossy(b).into_owned()),
                "{:?} edited by {:?}",
                text,
                done
            );
        }
    }
}
