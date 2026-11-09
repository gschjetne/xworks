//! Markdown's footnotes as real notes (M3's W4; review dkvf0b3a): a
//! reference with its definition is a note's mark, the definition the
//! note's blocks, the label kept; a file untouched is written back byte for
//! byte; a note edited is its definition rewritten in place, its mark's
//! paragraph as it was; a note deleted takes its definition with it; a new
//! note's definition goes after the others, at the end; a repeated
//! reference, and unreferenced and duplicate definitions, stay as written;
//! and an endnote, which Markdown can't hold, is refused.

use doc::{Document, ObjectId, Op, Props, Run, Value};
use markdown::{Read, Settings, What, shape};
use story::{StyleSheet, keys};

fn neutral() -> story::SheetSpec {
    let source = testkit::specs("styles")
        .expect("spec/styles")
        .into_iter()
        .find(|(name, _)| name == "neutral")
        .expect("spec/styles/neutral.ron")
        .1;
    story::SheetSpec::parse(&source).expect("neutral.ron is a stylesheet")
}

fn objects() -> &'static [(ObjectId, doc::Object)] {
    static OBJECTS: std::sync::OnceLock<Vec<(ObjectId, doc::Object)>> = std::sync::OnceLock::new();
    OBJECTS.get_or_init(|| neutral().objects(story::SHEET_AT))
}

fn sheet() -> StyleSheet {
    StyleSheet::from_spec(&neutral())
}

fn read(text: &str) -> Read {
    let settings = Settings {
        sheet: objects(),
        language: None,
        sizes: &|_| None,
    };
    markdown::read(text.as_bytes(), &settings).expect("it reads")
}

fn write(read: &mut Read, document: &Document) -> Result<String, markdown::Unheld> {
    read.file
        .write(document, &sheet())
        .map(|bytes| String::from_utf8(bytes).expect("UTF-8"))
}

fn file() -> String {
    let bytes = testkit::spec_bytes("markdown/files", "md")
        .expect("spec/markdown/files")
        .into_iter()
        .find(|(n, _)| n == "footnotes.md")
        .expect("footnotes.md")
        .1;
    String::from_utf8(bytes).expect("UTF-8")
}

/// The notes of `document`, in its marks' order: each one's label and the
/// text of its paragraphs.
fn notes(document: &Document) -> Vec<(String, Vec<String>)> {
    document
        .subtree(document.root())
        .into_iter()
        .filter(|&id| document.is_note(id))
        .map(|note| {
            let label = match document.block(note).unwrap().props.get(keys::LABEL) {
                Some(Value::Text(l)) => l.clone(),
                _ => String::new(),
            };
            let texts = document
                .subtree(note)
                .into_iter()
                .filter_map(|id| document.paragraph(id).map(|p| p.text.clone()))
                .collect();
            (label, texts)
        })
        .collect()
}

fn note_labelled(document: &Document, label: &str) -> ObjectId {
    document
        .subtree(document.root())
        .into_iter()
        .find(|&id| {
            document.block(id).is_some_and(|b| {
                b.kind == doc::Kind::Note
                    && b.props.get(keys::LABEL) == Some(&Value::Text(label.into()))
            })
        })
        .unwrap_or_else(|| panic!("no note {label}"))
}

/// A reference with its definition is a note's mark at the reference, the
/// definition its blocks in Note Text, its label kept; a repeated
/// reference and a definition nothing refers to stay as written.
#[test]
fn footnotes_read_as_notes() {
    let read = read(&file());
    let document = &read.document;
    let notes = notes(document);
    let labels: Vec<&str> = notes.iter().map(|(l, _)| l.as_str()).collect();
    assert_eq!(labels, ["1", "label", "long", "q", "cell", "case"]);
    assert_eq!(
        notes[2].1,
        [
            "A definition of blocks, its first paragraph on the label's line, and the rest indented under it.",
            "a list,",
            "in a note.",
        ]
    );
    assert_eq!(notes[3].1, ["Defined in the quote."]);
    // Its paragraphs in Note Text.
    let sheet = StyleSheet::of(document, &sheet());
    let long = note_labelled(document, "long");
    let first = document.children(long)[0];
    assert_eq!(
        sheet.style_of(document.paragraph(first).unwrap()).name,
        "Note Text"
    );
    // The mark is in its paragraph, the repeat kept as written.
    let text: Vec<String> = document
        .paragraphs()
        .into_iter()
        .map(|id| document.paragraph(id).unwrap().text.clone())
        .collect();
    assert!(text.iter().any(|t| t == "Markdown's footnotes are notes in xWorks.\u{fffc} A note keeps its label, whatever it is,\u{fffc} and its definition may say more than a line.\u{fffc}"));
    assert!(
        text.iter().any(|t| t.contains("a reference repeated[^1]")),
        "{text:?}"
    );
    assert!(text.iter().any(|t| t.starts_with("[^unused]: ")));
    assert!(Document::from_snapshot(document.to_snapshot()).is_ok());
}

/// Untouched, written back byte for byte; and read back, the same story,
/// notes and all.
#[test]
fn untouched_footnotes_are_written_back_byte_for_byte() {
    let text = file();
    let mut read = markdown_read(&text);
    let document = read.document.clone();
    assert_eq!(write(&mut read, &document).unwrap(), text);
    for text in [
        "One[^1].\n\n[^1]: Note.\n",
        "[^1]: Before its reference.\n\nOne[^1].\n",
        "One[^a] two[^b].\n\n[^a]: A.\n\n[^b]: B.\n\nAfter.\n",
        "One[^1].\n\n[^1]:\n",
        "One[^1].\n[^1]: Duplicate first.\n[^1]: Duplicate second.\n",
        "- An item[^1]\n\n  [^1]: In the item.\n",
        "Crlf[^1].\r\n\r\n[^1]: Note.\r\n",
        // Labels pulldown-cmark reads, with a space or a control
        // character (the fuzz target found one).
        "One[^a b].\n\n[^a b]: Spaced.\n",
        "One[^a\u{1}b].\n\n[^a\u{1}b]: Odd.\n",
        // Two definitions on a line, neither a note's.
        "[^q]:[^label]: Two on a line.\n\nAfter.\n",
        "One[^a].\n\n> [^q]:[^a]: Two on a line.\n",
        // A label matched as pulldown-cmark makes it, its whitespace one
        // space and none at its ends (the fuzz target found it).
        "One[^a\u{c}].\n\n[^a\u{c}]: Fed.\n\n[^a\u{c}]: Kept, a repeat.\n",
        // A quote or a list starting on the label's line (the fuzz target
        // found one).
        "One[^a].\n\n[^a]: > Quoted\n> on.\n",
        "One[^a].\n\n[^a]: - an item\n",
        // A definition before HTML left open at the end, where it was
        // (the fuzz target found it).
        "One[^1].\n\n[^1]: First.\n   \n\n \n<!-- left open\n\n",
        // A last line of what's blank but not a space (the fuzz target
        // found it).
        "One[^1].\n\n[^1]: First.\n\u{b}\u{b}",
        "#\u{b}x\n\u{b}\u{b}",
        // Two lists a definition keeps apart (the fuzz target found it).
        "1. One[^1]\n\n[^1]: Between two lists.\n\n1. Two\n",
        "- One[^1]\n\n[^1]: Between.\n\n- Two\n",
    ] {
        let mut read = markdown_read(text);
        let document = read.document.clone();
        assert_eq!(write(&mut read, &document).unwrap(), text, "{text:?}");
    }
}

/// A word edited in a note rewrites its definition in place, and nothing
/// else; a word edited in its mark's paragraph rewrites that paragraph's
/// line, its mark as it was written, and not the note.
#[test]
fn an_edit_changes_only_what_it_edited() {
    let text = file();
    let mut read = markdown_read(&text);
    let mut document = read.document.clone();
    let note = note_labelled(&document, "1");
    let p = document.children(note)[0];
    document
        .apply(&Op::InsertText {
            paragraph: p,
            offset: 4,
            text: "very ".into(),
            runs: vec![Run::new(5, Props::new())],
        })
        .unwrap();
    let written = write(&mut read, &document).unwrap();
    assert_eq!(
        written,
        text.replace(
            "[^1]: The first footnote.",
            "[^1]: The very first footnote."
        )
    );
    // The paragraph with the mark, edited: its line, the mark as written.
    let mut read = markdown_read(&text);
    let mut document = read.document.clone();
    let (id, _) = paragraph_with(&document, "Markdown's footnotes");
    document
        .apply(&Op::InsertText {
            paragraph: id,
            offset: 0,
            text: "All ".into(),
            runs: vec![Run::new(4, Props::new())],
        })
        .unwrap();
    let written = write(&mut read, &document).unwrap();
    assert_eq!(
        written,
        text.replace(
            "Markdown's footnotes are notes",
            "All Markdown's footnotes are notes"
        )
    );
    // The long note's list, edited: the definition rewritten whole, in
    // place, in the file's way.
    let mut read = markdown_read(&text);
    let mut document = read.document.clone();
    let long = note_labelled(&document, "long");
    let item = document.subtree(long)[5];
    let item_p = document.children(item)[0];
    let len = document.paragraph(item_p).unwrap().len();
    document
        .apply(&Op::InsertText {
            paragraph: item_p,
            offset: len - 1,
            text: " of two".into(),
            runs: vec![Run::new(7, Props::new())],
        })
        .unwrap();
    let written = write(&mut read, &document).unwrap();
    assert_eq!(
        written,
        text.replace("    - in a note.", "    - in a note of two.")
    );
    let again = markdown_read(&written);
    assert_eq!(shape(&again.document, &sheet()), shape(&document, &sheet()));
}

fn markdown_read(text: &str) -> Read {
    read(text)
}

fn paragraph_with(document: &Document, start: &str) -> (ObjectId, String) {
    document
        .paragraphs()
        .into_iter()
        .find_map(|id| {
            let p = document.paragraph(id)?;
            p.text.starts_with(start).then(|| (id, p.text.clone()))
        })
        .unwrap_or_else(|| panic!("no paragraph {start:?}"))
}

/// A mark deleted takes its note, and its definition goes from the file,
/// with a blank line; a new note's definition goes at the end, after the
/// others, its label the smallest number the file hasn't.
#[test]
fn notes_deleted_and_added() {
    let text = "One[^1] two[^2].\n\n[^1]: First.\n\n[^2]: Second.\n";
    let mut read = markdown_read(text);
    let mut document = read.document.clone();
    let (id, p) = paragraph_with(&document, "One");
    let at = p.chars().position(|c| c == '\u{fffc}').unwrap() as u32;
    document
        .apply(&Op::DeleteText {
            paragraph: id,
            offset: at,
            len: 1,
        })
        .unwrap();
    assert_eq!(
        write(&mut read, &document).unwrap(),
        "One two[^2].\n\n[^2]: Second.\n"
    );
    // A new note, after the others; numbered past those the file has.
    let mut read = markdown_read(text);
    let mut document = read.document.clone();
    let (id, p) = paragraph_with(&document, "One");
    let len = p.chars().count() as u32;
    let op = story::note_op(
        &mut document,
        id,
        len - 1,
        Props::new(),
        None,
        None,
        "Third.",
    );
    document.apply(&op).unwrap();
    let written = write(&mut read, &document).unwrap();
    assert_eq!(
        written,
        "One[^1] two[^2][^3].\n\n[^1]: First.\n\n[^2]: Second.\n\n[^3]: Third.\n"
    );
    let again = markdown_read(&written);
    assert_eq!(shape(&again.document, &sheet()), shape(&document, &sheet()));
}

/// A note deleted whose label another reference still uses, a repeat kept
/// as written, is one reference deleted, not the footnote (W4's
/// coordinator, 2026-11-09, for the owner's review): its definition
/// stays, byte for byte where it was, which the repeat, read again,
/// refers to, and nothing is asked. Typed in, the repeat's paragraph is written afresh, still
/// naming it; undone, the file is as it was. Text deleted that holds the
/// mark keeps the definition alike; once no repeat uses it, it goes.
#[test]
fn a_note_deleted_keeps_its_definition_while_a_repeat_uses_it() {
    let text = "# One[^2]\n\n- Two[^2]\n\n[^2]: Note.\n";
    let mut read = markdown_read(text);
    let mut document = read.document.clone();
    let (one, _) = paragraph_with(&document, "One");
    let mut undo = document
        .apply(&Op::DeleteText {
            paragraph: one,
            offset: 3,
            len: 1,
        })
        .unwrap();
    assert!(notes(&document).is_empty());
    let written = write(&mut read, &document).unwrap();
    assert_eq!(written, "# One\n\n- Two[^2]\n\n[^2]: Note.\n");
    let again = markdown_read(&written);
    assert_eq!(
        notes(&again.document),
        [("2".to_string(), vec!["Note.".to_string()])]
    );
    let (two, _) = paragraph_with(&document, "Two");
    let typed = document
        .apply(&Op::InsertText {
            paragraph: two,
            offset: 3,
            text: " more".into(),
            runs: vec![Run::new(5, Props::new())],
        })
        .unwrap();
    assert_eq!(
        write(&mut read, &document).unwrap(),
        "# One\n\n- Two more[^2]\n\n[^2]: Note.\n"
    );
    undo.splice(0..0, typed);
    document.apply_all(&undo).unwrap();
    assert_eq!(write(&mut read, &document).unwrap(), text);
    // Text holding the mark deleted.
    let text = "Before[^2] after.\n\n- Two[^2]\n\n[^2]: Note.\n";
    let mut read = markdown_read(text);
    let mut document = read.document.clone();
    let (before, _) = paragraph_with(&document, "Before");
    document
        .apply(&Op::DeleteText {
            paragraph: before,
            offset: 5,
            len: 4,
        })
        .unwrap();
    assert_eq!(
        write(&mut read, &document).unwrap(),
        "Beforfter.\n\n- Two[^2]\n\n[^2]: Note.\n"
    );
    // Repeats side by side, one run kept as written, whose labels are
    // each found (the property test found it).
    let text = "One[^2][^2][^2].\n\n[^2]: Note.\n";
    let mut read2 = markdown_read(text);
    let mut doc2 = read2.document.clone();
    let (one, _) = paragraph_with(&doc2, "One");
    doc2.apply(&Op::DeleteText {
        paragraph: one,
        offset: 3,
        len: 1,
    })
    .unwrap();
    assert_eq!(
        write(&mut read2, &doc2).unwrap(),
        "One[^2][^2].\n\n[^2]: Note.\n"
    );
    // The repeat deleted too: nothing uses the definition, which goes.
    let (two, _) = paragraph_with(&document, "Two");
    document
        .apply(&Op::DeleteText {
            paragraph: two,
            offset: 3,
            len: 4,
        })
        .unwrap();
    assert_eq!(
        write(&mut read, &document).unwrap(),
        "Beforfter.\n\n- Two\n"
    );
}

/// A reference that starts a tight list item, before any text opens its
/// paragraph, is a mark as anywhere else, and its definition the note's:
/// written back untouched byte for byte, where it was once lost, the
/// definition taken away with a note no mark held (found by the
/// `markdown_file` fuzz target).
#[test]
fn a_reference_starting_a_list_item_is_a_mark() {
    for text in [
        "- [^2]\n\n[^2]: Defined.\n",
        "- One\n- [^a] two\n\n[^a]: A.\n",
    ] {
        let mut read = markdown_read(text);
        let document = read.document.clone();
        assert_eq!(notes(&document).len(), 1, "{text:?}");
        let marked = document
            .paragraphs()
            .into_iter()
            .any(|id| document.paragraph(id).unwrap().has_marks());
        assert!(marked, "{text:?}");
        assert_eq!(write(&mut read, &document).unwrap(), text);
    }
}

/// Markdown can't hold an endnote, nor a note's property it hasn't, and
/// asks rather than lose it.
#[test]
fn an_endnote_is_refused() {
    let text = "One[^1].\n\n[^1]: First.\n";
    let mut read = markdown_read(text);
    let mut document = read.document.clone();
    let note = note_labelled(&document, "1");
    document
        .apply(&Op::SetBlockProp {
            block: note,
            key: keys::SERIES.into(),
            value: Some(Value::Ref(ObjectId(999_999))),
        })
        .unwrap();
    let error = write(&mut read, &document).unwrap_err();
    assert_eq!(error.what, What::Endnote);
}

/// pulldown-cmark's own examples of footnotes, fetched by hash with
/// CommonMark's (spec/markdown/commonmark.ron): each read, written back
/// untouched byte for byte, written afresh as a new file would be, and
/// with each of its paragraphs edited in turn, notes' too, and each read
/// back as the same story.
#[test]
fn pulldown_cmarks_footnote_examples_are_read_and_written_back() {
    let sheet = sheet();
    let examples = testkit::commonmark::footnotes().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(examples.len(), 26);
    let mut failures = Vec::new();
    let (mut noted, mut edits) = (0, 0);
    for e in &examples {
        let text = &e.markdown;
        let read = read(text);
        noted += notes(&read.document).len();
        let mut file = read.file.clone();
        match file.write(&read.document, &sheet) {
            Ok(bytes) if bytes == text.as_bytes() => {}
            Ok(bytes) => failures.push(format!(
                "example {}: {text:?} written back as {:?}",
                e.number,
                String::from_utf8_lossy(&bytes)
            )),
            Err(err) => failures.push(format!("example {}: {err}", e.number)),
        }
        let mut written = vec![(
            "afresh".to_string(),
            read.document.clone(),
            markdown::File::empty(None).write(&read.document, &sheet),
        )];
        for id in read.document.paragraphs() {
            let p = read.document.paragraph(id).expect("a paragraph");
            if p.props.contains_key(keys::SOURCE) {
                continue;
            }
            let mut document = read.document.clone();
            document
                .apply(&Op::InsertText {
                    paragraph: id,
                    offset: p.len(),
                    text: " more".into(),
                    runs: vec![Run::new(5, Props::new())],
                })
                .expect("it applies");
            edits += 1;
            let bytes = read.file.clone().write(&document, &sheet);
            written.push((format!("{id} edited"), document, bytes));
        }
        for (what, document, bytes) in written {
            let bytes = match bytes {
                Ok(bytes) => bytes,
                Err(err) => {
                    failures.push(format!("example {}, {what}: {err}: {text:?}", e.number));
                    continue;
                }
            };
            let again = read_bytes(&bytes);
            let (want, got) = (shape(&document, &sheet), shape(&again.document, &sheet));
            if want != got {
                failures.push(format!(
                    "example {}, {what}: {text:?} written as {:?}\n  want {want:?}\n  got  {got:?}",
                    e.number,
                    String::from_utf8_lossy(&bytes)
                ));
            }
        }
    }
    assert!(noted >= 30, "only {noted} notes");
    assert!(edits >= 50, "only {edits} edits");
    assert!(
        failures.is_empty(),
        "{} failures:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn read_bytes(bytes: &[u8]) -> Read {
    let settings = Settings {
        sheet: objects(),
        language: None,
        sizes: &|_| None,
    };
    markdown::read(bytes, &settings).expect("what's written reads")
}

/// Written afresh, as a new file, a note's definition goes before any
/// kept as written that repeats its label, so the note's is still the
/// first (the fuzz target found it); a definition inside another never
/// is a note's; and a new note's label is none that text kept as written
/// has.
#[test]
fn notes_written_afresh_read_back_the_same() {
    let sheet = sheet();
    for text in [
        "One[^1].\n\n[^1]: First.\n\nMore.\n\n[^1]: Repeated.\n\nEnd.\n",
        "> One[^1].\n>\n> [^1]: First.\n\n> [^1]: Repeated, in a quote.\n",
        "- One[^1].\n\n  [^1]: First.\n\n- [^1]: Repeated, in an item.\n",
        "[^a]: A, with one inside.\n\n    [^b]: Inside.\n\nOne[^a] two[^b].\n\n[^b]: B.\n",
        // A definition kept in a quote, a blank line after it.
        "> One.\n>\n> [^x]: Kept, and\nlazy.\n>\n> Two[^1].\n>\n> [^1]: First.\n",
        "One[^a\u{1}b] two[^a\u{1}b].\n\n[^a\u{1}b]: Odd, repeated.\n",
        "One[^a\u{c}].\n\n[^a\u{c}]: Fed.\n\n[^a\u{c}]: Kept, a repeat.\n",
        // Two definitions on a line, neither a note's (the fuzz target
        // found it).
        "[^q]:[^label]: Two on a line.\n\nAfter.\n",
        "One[^a].\n\n> [^q]:[^a]: Two on a line.\n",
        "One[^a].\n\n[^a]: > Quoted\n> on.\n",
        "One[^a] two[^b].\n\n[^a]: - an item\n\n[^b]: >\n> [^q]: In a quote.\n",
        // HTML left open at the end, which would take a definition after it
        // in.
        "One[^1].\n\n[^1]: First.\n\n<!-- left open\n\nto the end\n",
    ] {
        let read = markdown_read(text);
        let written = markdown::File::empty(None)
            .write(&read.document, &sheet)
            .unwrap();
        let again = read_bytes(&written);
        assert_eq!(
            shape(&again.document, &sheet),
            shape(&read.document, &sheet),
            "{text:?} written as {:?}",
            String::from_utf8_lossy(&written)
        );
    }
    // A new note in a file that ends in HTML left open, written in place.
    let mut read = markdown_read("One.\n\n<!-- left open\n");
    let mut document = read.document.clone();
    let (id, _) = paragraph_with(&document, "One");
    let op = story::note_op(&mut document, id, 3, Props::new(), None, None, "New.");
    document.apply(&op).unwrap();
    assert_eq!(
        write(&mut read, &document).unwrap(),
        "One[^1].\n\n[^1]: New.\n\n<!-- left open\n"
    );
    let read = markdown_read(
        "[^b]: Inside.\n\nOne[^a] two[^b].\n\n[^a]: A, with one inside.\n\n    [^b]: Inside.\n\n[^b]: B.\n",
    );
    assert_eq!(notes(&read.document).len(), 2);
    // A new note, its label past the `[^2]` a definition keeps.
    let mut read = markdown_read("One[^1].\n\n[^1]: First, see[^2].\n\n[^2]: Second.\n");
    let mut document = read.document.clone();
    let (id, p) = paragraph_with(&document, "One");
    let len = p.chars().count() as u32;
    let op = story::note_op(&mut document, id, len, Props::new(), None, None, "New.");
    document.apply(&op).unwrap();
    for written in [
        markdown::File::empty(None)
            .write(&document, &sheet)
            .unwrap(),
        write(&mut read, &document).unwrap().into_bytes(),
    ] {
        let written = String::from_utf8(written).unwrap();
        assert!(written.contains("One[^1].[^3]"), "{written:?}");
        let again = read_bytes(written.as_bytes());
        assert_eq!(shape(&again.document, &sheet), shape(&document, &sheet));
    }
}
