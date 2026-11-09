//! Markdown files as outside input: a file that isn't UTF-8 is an error;
//! blocks nested deeper than any stack could recurse through are read,
//! written back byte for byte, edited and read back on a small stack, as
//! nothing walks the story by recursion; what Markdown can't hold is
//! refused rather than written away; and reading takes time in a file's
//! size, not in how deep its blocks nest.

#![allow(
    clippy::disallowed_methods,
    clippy::disallowed_types,
    reason = "the pure-crate rule is for markdown itself: its tests give it a small stack of its own, and time it"
)]

use std::time::{Duration, Instant};

use doc::{Op, Props, Run};
use markdown::{ReadError, Settings, shape};
use story::StyleSheet;

/// Neutral, the program's stylesheet, which Markdown files take.
fn neutral() -> story::SheetSpec {
    let source = testkit::specs("styles")
        .expect("spec/styles")
        .into_iter()
        .find(|(name, _)| name == "neutral")
        .expect("spec/styles/neutral.ron")
        .1;
    story::SheetSpec::parse(&source).expect("neutral.ron is a stylesheet")
}

fn read(bytes: &[u8]) -> Result<markdown::Read, ReadError> {
    let objects = neutral().objects(story::SHEET_AT);
    let settings = Settings {
        sheet: &objects,
        language: Some("en-US"),
        sizes: &|_| None,
    };
    markdown::read(bytes, &settings)
}

/// Quotes nested `quotes` deep, and lists nested `lists` deep on one
/// line, each around one paragraph.
fn nested(quotes: usize, lists: usize) -> [(&'static str, Vec<u8>); 2] {
    [
        (
            "quotes",
            format!("{}deep\n", "> ".repeat(quotes)).into_bytes(),
        ),
        (
            "lists",
            format!("{}deep\n", "- ".repeat(lists)).into_bytes(),
        ),
    ]
}

#[test]
fn a_file_that_isnt_utf8_is_an_error() {
    assert_eq!(
        read(b"# Heading\n\nText, then \xff.\n").err(),
        Some(ReadError::NotUtf8(22))
    );
    // A byte order mark counts in where it isn't.
    assert_eq!(
        read(b"\xef\xbb\xbfAb\xc3").err(),
        Some(ReadError::NotUtf8(5))
    );
    assert!(read(b"").is_ok());
}

/// On a stack of 256 KiB, an eighth of a test's own, quotes and lists
/// nested 2 000 deep, which recursion of a few hundred bytes a level would
/// overflow, are read, written back as they were, edited in their deepest
/// paragraph, written and read back as edited.
#[test]
fn nesting_never_exhausts_the_stack() {
    let work = || {
        let sheet = StyleSheet::from_spec(&neutral());
        for (what, bytes) in nested(2000, 2000) {
            let mut read = read(&bytes).unwrap_or_else(|e| panic!("{what}: {e}"));
            let written = read.file.write(&read.document, &sheet).expect("it writes");
            assert!(written == bytes, "{what} are written back as they were");
            let deepest = *read.document.paragraphs().last().expect("a paragraph");
            let mut edited = read.document.clone();
            edited
                .apply(&Op::InsertText {
                    paragraph: deepest,
                    offset: 4,
                    text: "er".to_string(),
                    runs: vec![Run::new(2, Props::new())],
                })
                .expect("it applies");
            let written = read.file.write(&edited, &sheet).expect("it writes");
            let back = self::read(&written).expect("it reads back");
            assert_eq!(
                shape(&back.document, &sheet),
                shape(&edited, &sheet),
                "{what} edited read back as edited"
            );
        }
    };
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(work)
        .expect("a thread")
        .join()
        .expect("it reads, writes and edits on a small stack");
}

/// A file a few kilobytes long reads in well under a second however deep
/// it nests (docs/ARCHITECTURE.md, section 11: outside input never hangs),
/// in a debug build too. It took time in the square of the depth for
/// quotes, and in its cube for lists, so 4 KB of `- - - …` took a minute
/// and a half, as each container looked along its line for the line's
/// start, and found the items on it by looking through those around it,
/// each looking for its own line's start too.
#[test]
fn reading_takes_time_in_the_size_not_the_depth() {
    for (what, bytes) in nested(1000, 1000) {
        let start = Instant::now();
        read(&bytes).unwrap_or_else(|e| panic!("{what}: {e}"));
        let took = start.elapsed();
        assert!(
            took < Duration::from_secs(1),
            "{} bytes of {what} took {took:?}",
            bytes.len()
        );
    }
}

/// What Markdown can't hold is refused, never written away: a font or a
/// size set on text, or a paragraph's own spacing, indents or line height,
/// each says what it is and which block has it.
#[test]
fn what_markdown_cant_hold_is_refused() {
    use doc::Value;
    use markdown::What;
    use story::keys;
    let sheet = StyleSheet::from_spec(&neutral());
    let mut read = read(b"# A heading\n\nA paragraph of text.\n").expect("it reads");
    let paragraph = read.document.paragraphs()[1];
    let on_text = |key: &str, value: Value| Op::SetCharProp {
        paragraph,
        offset: 2,
        len: 9,
        key: key.to_string(),
        value: Some(value),
    };
    let on_paragraph = |key: &str, value: Value| Op::SetParaProp {
        paragraph,
        key: key.to_string(),
        value: Some(value),
    };
    for (op, what) in [
        (on_text(keys::FONT, Value::Text("Inter".into())), What::Font),
        (on_text(keys::SIZE, Value::Int(14 * 12_700)), What::Size),
        (
            on_paragraph(keys::SPACE_BEFORE, Value::Int(0)),
            What::Spacing,
        ),
        (
            on_paragraph(keys::INDENT_START, Value::Int(9_525)),
            What::Indents,
        ),
        (
            on_paragraph(keys::LINE_HEIGHT, Value::Int(1500)),
            What::LineHeight,
        ),
    ] {
        let mut edited = read.document.clone();
        edited.apply(&op).expect("it applies");
        let refused = read.file.write(&edited, &sheet).expect_err("it's refused");
        assert_eq!((refused.what, refused.block), (what, paragraph));
    }
    // Without the edit, the file is as it was.
    let written = read.file.write(&read.document, &sheet).expect("it writes");
    assert_eq!(written, b"# A heading\n\nA paragraph of text.\n");
}

/// A NUL is read as U+FFFD, as CommonMark requires ("for security
/// reasons", its section 2.3), in text, code and what links and pictures
/// hold, so a line that has one can be edited: untouched, a line is
/// written back byte for byte, NUL and all, and edited, with U+FFFD, which
/// reads back as the story has it.
#[test]
fn a_nul_reads_as_the_replacement_character() {
    use doc::Value;
    use story::keys;
    let sheet = StyleSheet::from_spec(&neutral());
    let file: &[u8] = b"A first line with a \0 in it,\nand a second line with \0 too.\n\n\
        A [li\0nk](</a\0b> \"ti\0tle\") and ![pi\0cture](<p\0.png>), and `co\0de`.\n\n\
        ```\nco\0de\n```\n";
    let first_read = read(file).expect("it reads");
    let document = &first_read.document;
    let texts: Vec<String> = document
        .paragraphs()
        .into_iter()
        .map(|id| document.paragraph(id).unwrap().text.clone())
        .collect();
    assert_eq!(
        texts,
        [
            "A first line with a \u{fffd} in it, and a second line with \u{fffd} too.",
            "A li\u{fffd}nk and \u{fffc}, and co\u{fffd}de.",
            "co\u{fffd}de",
        ]
    );
    let second = document.paragraphs()[1];
    let values: Vec<Value> = document
        .paragraph(second)
        .unwrap()
        .runs
        .iter()
        .flat_map(|r| {
            [
                keys::LINK,
                keys::LINK_TITLE,
                keys::PICTURE_ALT,
                keys::PICTURE_SRC,
            ]
            .iter()
            .filter_map(|k| r.props.get(*k).cloned())
            .collect::<Vec<_>>()
        })
        .collect();
    assert_eq!(
        values,
        [
            Value::Text("/a\u{fffd}b".into()),
            Value::Text("ti\u{fffd}tle".into()),
            Value::Text("pi\u{fffd}cture".into()),
            Value::Text("p\u{fffd}.png".into()),
        ]
    );
    assert_eq!(markdown::links(file), ["p\u{fffd}.png"]);
    // Untouched, byte for byte.
    let mut written_file = first_read.file.clone();
    assert_eq!(
        written_file.write(document, &sheet).expect("it writes"),
        file
    );
    // Each paragraph edited after its NUL: the lines before the edit as
    // they were, and those edited with U+FFFD.
    let first = document.paragraphs()[0];
    let mut edited = document.clone();
    for (id, at) in [(first, 33), (second, 1), (document.paragraphs()[2], 0)] {
        edited
            .apply(&Op::InsertText {
                paragraph: id,
                offset: at,
                text: "Q".into(),
                runs: vec![Run::new(1, Props::new())],
            })
            .expect("it types");
    }
    let written = written_file.write(&edited, &sheet).expect("it writes");
    let written = String::from_utf8(written).expect("UTF-8");
    assert_eq!(
        written,
        "A first line with a \0 in it,\nand Qa second line with \u{fffd} too.\n\n\
         AQ [li\u{fffd}nk](/a\u{fffd}b \"ti\u{fffd}tle\") and ![pi\u{fffd}cture](p\u{fffd}.png), and `co\u{fffd}de`.\n\n\
         ```\nQco\u{fffd}de\n```\n"
    );
    let again = read(written.as_bytes()).expect("it reads");
    assert_eq!(
        shape(&again.document, &sheet),
        shape(&edited, &sheet),
        "it reads back as edited"
    );
}
