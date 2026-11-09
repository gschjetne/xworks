//! Markdown files, as xWorks opens them (crates/markdown; CLAUDE.md, rule
//! 8): any bytes read as a story or give an error, never a panic, a hang
//! or unbounded memory; a story read is written back untouched as the
//! same bytes; and written afresh, as a new file, it reads back as the
//! same story, its footnotes' notes too (M3's W4), each a definition
//! after the rest.
//!
//! The bytes after the input's last NUL, if it has one, are edits, four
//! bytes each, at most eight (crates/markdown/tests/edits): each made in
//! turn and written through the file that wrote the story untouched, as
//! typing writes, which writes what a writer that never wrote it does;
//! and a note deleted by its mark never has a story written refused, but
//! for what its mark's line has that can't be written afresh, as typing a
//! letter where the mark was shows.
//!
//! Seed it with spec/markdown/files/, whose footnotes.md has notes in
//! paragraphs, quotes and tables' cells:
//!
//! ```text
//! cargo +nightly fuzz run markdown_file corpus/markdown_file ../spec/markdown/files
//! ```

#![no_main]

use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use markdown::{File, Settings, What};
use story::{SheetSpec, StyleSheet};

#[path = "../../crates/markdown/tests/edits/mod.rs"]
mod edits;

/// Neutral, which Markdown files take, as objects and resolved.
fn neutral() -> &'static (Vec<(doc::ObjectId, doc::Object)>, StyleSheet) {
    static NEUTRAL: OnceLock<(Vec<(doc::ObjectId, doc::Object)>, StyleSheet)> = OnceLock::new();
    NEUTRAL.get_or_init(|| {
        let spec = SheetSpec::parse(include_str!("../../spec/styles/neutral.ron")).expect("neutral.ron");
        (spec.objects(story::SHEET_AT), StyleSheet::from_spec(&spec))
    })
}

fuzz_target!(|input: &[u8]| {
    let (data, script) = match input.iter().rposition(|&b| b == 0) {
        Some(at) => (&input[..at], &input[at + 1..]),
        None => (input, &[][..]),
    };
    let (objects, sheet) = neutral();
    let settings = Settings {
        sheet: objects,
        language: Some("en-US"),
        sizes: &|_| Some((9525 * 64, 9525 * 48)),
    };
    let Ok(read) = markdown::read(data, &settings) else {
        return;
    };
    let mut file = read.file.clone();
    let written = file
        .write(&read.document, sheet)
        .expect("a story read writes back");
    assert!(
        written == data,
        "a story read untouched writes back as it was"
    );
    let mut document = read.document.clone();
    let mut held = true;
    for edit in script.chunks_exact(4).take(8) {
        let edit = [edit[0], edit[1], edit[2], edit[3]];
        let before = document.clone();
        let Some(what) = edits::apply(&mut document, edit) else {
            continue;
        };
        let written = file.write(&document, sheet);
        assert_eq!(
            written,
            read.file.clone().write(&document, sheet),
            "an edit written through the file is written as afresh"
        );
        if held && what == edits::NOTE_DELETED && written.is_err() {
            // Typed in where its mark was instead, written afresh.
            let mut typed = before.clone();
            for id in document.changed_since(&before) {
                let Some(p) = before.paragraph(id) else {
                    continue;
                };
                for (at, note) in p.marks() {
                    if !document.is_note(note) {
                        let op = doc::Op::InsertText {
                            paragraph: id,
                            offset: at,
                            text: "x".into(),
                            runs: vec![doc::Run::new(1, doc::Props::new())],
                        };
                        typed.apply(&op).expect("it types");
                    }
                }
            }
            assert!(
                read.file.clone().write(&typed, sheet).is_err(),
                "a note deleted has the story refused: {written:?}"
            );
        }
        held = written.is_ok();
    }
    // What pulldown-cmark reads as nothing is kept as it was written, but
    // where it's written afresh it may read as something: only stories
    // without it are checked to read back the same.
    let kept_nothing = read.document.paragraphs().into_iter().any(|id| {
        read.document.paragraph(id).is_some_and(|p| {
            p.props.get(story::keys::SOURCE) == Some(&doc::Value::Text("definition".to_string()))
                && !p.text.trim_start().starts_with('[')
        })
    });
    // Nor are files with lines ended by carriage returns alone, which
    // pulldown-cmark takes for blank inside HTML blocks and nowhere else.
    let lone_cr = data.windows(2).any(|w| w[0] == b'\r' && w[1] != b'\n') || data.ends_with(b"\r");
    // Nor are those with a line separator in Markdown kept as written: the
    // story shows it as a line's end, and as one it's written afresh, which
    // may end an HTML block sooner.
    let separator = data.windows(3).any(|w| w == "\u{2028}".as_bytes())
        && read.document.paragraphs().into_iter().any(|id| {
            read.document
                .paragraph(id)
                .is_some_and(|p| p.props.contains_key(story::keys::SOURCE))
        });
    if kept_nothing || lone_cr || separator {
        return;
    }
    let fresh = match File::empty(read.file.language()).write(&read.document, sheet) {
        Ok(fresh) => fresh,
        // Marks no Markdown writes there, as emphasis starting with
        // punctuation inside a word, which nothing read has.
        Err(e) if e.what == What::Marks => return,
        Err(e) => panic!("a story read can be written afresh: {e:?}"),
    };
    let again = markdown::read(&fresh, &settings).expect("what's written reads");
    assert_eq!(
        markdown::shape(&read.document, sheet),
        markdown::shape(&again.document, sheet),
        "what's written afresh reads back as the same story"
    );
});
