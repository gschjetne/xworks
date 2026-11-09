//! Notes in the editor (M3's W4; review 65vs1375): Insert Footnote and
//! Insert Endnote put a note's mark at the caret and the caret in the
//! note; Enter on a mark goes into its note and Escape comes back out;
//! Delete, Backspace and the arrow keys never cross a note's edge, nor a
//! selection; deleting a mark deletes its note, and Undo brings both
//! back; a note converts between the series; in a draft a note opens as
//! an inset under its paragraph, from its mark, and Show All Notes opens
//! them all; and copying and pasting carry notes, numbered afresh where
//! they land.

use std::sync::{Arc, OnceLock};

use app::session::{Chrome, Start};
use app::{Editor, Effect, Event, Resources};
use chrome::{Key, Modifiers};
use doc::{Document, ObjectId, Props, Value};
use story::{BlockSpec, keys};

fn resources() -> &'static Resources {
    static RES: OnceLock<Resources> = OnceLock::new();
    RES.get_or_init(|| {
        let root = testkit::workspace_root();
        Resources::load(&root, root.join("target/scratch/app-unused"), false).expect("resources")
    })
}

/// Resources with documents in a scratch folder of their own, `name`.
fn res(name: &str) -> Arc<Resources> {
    let mut res = resources().clone();
    res.documents = testkit::scratch_dir(&format!("app-notes-{name}")).expect("a folder");
    res.locks = Some(testkit::scratch_dir(&format!("app-notes-{name}-locks")).expect("a folder"));
    Arc::new(res)
}

fn body(text: &str) -> BlockSpec {
    BlockSpec::Paragraph("Body".into(), vec![(text.into(), Props::new())])
}

/// The paragraph of `document`'s story whose text is `text`.
fn paragraph(document: &Document, text: &str) -> ObjectId {
    document
        .subtree(document.root())
        .into_iter()
        .find(|&id| document.paragraph(id).is_some_and(|p| p.text == text))
        .unwrap_or_else(|| panic!("no paragraph {text:?}"))
}

/// An editor on a new document of `blocks` in `spec`, Neutral if none,
/// the caret at `at`, a paragraph's text and an offset in it; as a draft
/// with `draft`.
fn editor_in(
    res: &Arc<Resources>,
    spec: Option<&story::SheetSpec>,
    blocks: &[BlockSpec],
    at: (&str, u32),
    draft: bool,
) -> Editor {
    let spec = spec.unwrap_or(&res.stylesheets[0]);
    let document = story::build(spec, blocks);
    let caret = (paragraph(&document, at.0).0, at.1, at.1 > 0);
    let start = Start {
        document: document.to_snapshot(),
        undo: Vec::new(),
        redo: Vec::new(),
        anchor: caret,
        focus: caret,
        scroll: 0,
        goal: None,
        typing: false,
        pending: Props::new(),
        chrome: draft.then(|| Chrome {
            draft: true,
            ..Chrome::default()
        }),
    };
    Editor::resume(res.clone(), &start, (900.0, 700.0)).expect("a document")
}

fn editor(res: &Arc<Resources>, blocks: &[BlockSpec], at: (&str, u32), draft: bool) -> Editor {
    editor_in(res, None, blocks, at, draft)
}

fn command(editor: &mut Editor, id: &str) -> Vec<Effect> {
    editor.update(Event::Command(id.to_string()))
}

fn key(editor: &mut Editor, key: Key, shift: bool) {
    editor.update(Event::Key {
        key,
        modifiers: Modifiers {
            shift,
            ..Modifiers::default()
        },
    });
}

fn type_in(editor: &mut Editor, text: &str) {
    editor.update(Event::Text(text.to_string()));
}

/// The text of the caret's paragraph and the caret's offset in it, and
/// whether it's in a note.
fn caret(editor: &Editor) -> (String, u32, bool) {
    let (_, focus) = editor.selection();
    let document = editor.document();
    (
        document.paragraph(focus.paragraph).unwrap().text.clone(),
        focus.offset,
        document.note_of(focus.paragraph).is_some(),
    )
}

/// The notes of `document`, in its marks' order, each its number and
/// its text.
fn notes(editor: &Editor) -> Vec<(String, String)> {
    let document = editor.document();
    story::flow(document, editor.sheet(), 4_000_000)
        .notes
        .iter()
        .map(|n| {
            let text: Vec<String> = document
                .subtree(n.note)
                .into_iter()
                .filter_map(|id| document.paragraph(id).map(|p| p.text.clone()))
                .collect();
            (n.number.clone(), text.join("|"))
        })
        .collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

/// Insert Footnote puts a mark at the caret and the caret in the note, in
/// Note Text; what's typed goes in the note; Escape comes back out, after
/// the mark; the status bar counts the text's words, leaving the note's
/// out; Undo takes the typing and the note back, the caret in the story.
#[test]
fn insert_footnote_puts_the_caret_in_its_note() {
    let res = res("insert");
    let mut editor = editor(&res, &[body("Hello world.")], ("Hello world.", 5), false);
    command(&mut editor, "insert-footnote");
    assert_eq!(caret(&editor), (String::new(), 0, true));
    let p = editor
        .document()
        .paragraph(editor.selection().1.paragraph)
        .unwrap();
    assert_eq!(editor.sheet().style_of(p).name, "Note Text");
    type_in(&mut editor, "A note.");
    assert_eq!(notes(&editor), pairs(&[("1", "A note.")]));
    // The text's words only, as Word counts them (review n10tc38g).
    assert!(
        editor.status().ends_with("   2 words"),
        "{}",
        editor.status()
    );
    // Notes don't hold notes.
    assert!(!editor.state("insert-footnote").enabled);
    key(&mut editor, Key::Escape, false);
    assert_eq!(
        caret(&editor),
        ("Hello\u{fffc} world.".to_string(), 6, false)
    );
    type_in(&mut editor, "!");
    assert_eq!(caret(&editor).0, "Hello\u{fffc}! world.");
    command(&mut editor, "undo");
    command(&mut editor, "undo");
    command(&mut editor, "undo");
    assert_eq!(caret(&editor).0, "Hello world.");
    assert!(notes(&editor).is_empty());
    assert!(editor.status().ends_with("2 words"), "{}", editor.status());
}

/// Delete, Backspace and the arrow keys stop at a note's edges, and a
/// selection made with Shift stays in the note.
#[test]
fn a_notes_edges_hold() {
    let res = res("edges");
    let mut editor = editor(
        &res,
        &[body("Before."), body("Marked here."), body("After.")],
        ("Marked here.", 6),
        false,
    );
    command(&mut editor, "insert-footnote");
    type_in(&mut editor, "One");
    key(&mut editor, Key::Enter, false);
    type_in(&mut editor, "Two");
    let inside = editor.document().clone();
    key(&mut editor, Key::Delete, false);
    assert_eq!(editor.document(), &inside, "Delete at its end");
    key(&mut editor, Key::Right, false);
    assert_eq!(caret(&editor), ("Two".to_string(), 3, true));
    key(&mut editor, Key::Down, false);
    assert_eq!(caret(&editor), ("Two".to_string(), 3, true));
    key(&mut editor, Key::Up, false);
    key(&mut editor, Key::Home, false);
    assert_eq!(caret(&editor), ("One".to_string(), 0, true));
    key(&mut editor, Key::Backspace, false);
    assert_eq!(editor.document(), &inside, "Backspace at its start");
    key(&mut editor, Key::Left, false);
    key(&mut editor, Key::Up, false);
    assert_eq!(caret(&editor), ("One".to_string(), 0, true));
    // Selecting to the end selects to the note's.
    editor.update(Event::Key {
        key: Key::End,
        modifiers: Modifiers {
            primary: true,
            shift: true,
            ..Modifiers::default()
        },
    });
    assert_eq!(caret(&editor), ("Two".to_string(), 3, true));
    let (anchor, _) = editor.selection();
    assert_eq!(
        editor.document().paragraph(anchor.paragraph).unwrap().text,
        "One"
    );
    key(&mut editor, Key::Escape, false);
    assert_eq!(
        caret(&editor),
        ("Marked\u{fffc} here.".to_string(), 7, false)
    );
    // In the story, Down goes past the note to the paragraph after.
    key(&mut editor, Key::Down, false);
    assert_eq!(caret(&editor).0, "After.");
}

/// Deleting a mark deletes its note, one step Undo takes back; Enter on a
/// mark selected goes into its note.
#[test]
fn a_mark_deleted_takes_its_note() {
    let res = res("delete");
    let mut editor = editor(&res, &[body("Text.")], ("Text.", 4), false);
    command(&mut editor, "insert-footnote");
    type_in(&mut editor, "Gone soon.");
    key(&mut editor, Key::Escape, false);
    let with = editor.document().clone();
    key(&mut editor, Key::Backspace, false);
    assert_eq!(caret(&editor), ("Text.".to_string(), 4, false));
    assert!(notes(&editor).is_empty());
    command(&mut editor, "undo");
    assert_eq!(editor.document(), &with);
    // The mark selected, Enter goes into its note.
    key(&mut editor, Key::Left, false);
    key(&mut editor, Key::Right, true);
    key(&mut editor, Key::Enter, false);
    assert_eq!(caret(&editor), ("Gone soon.".to_string(), 0, true));
    assert_eq!(editor.document(), &with, "Enter on a mark changes nothing");
}

/// A note converts to an endnote, numbered in the endnotes' Roman
/// numerals, and back; an endnote's made by Insert Endnote too.
#[test]
fn a_note_converts_between_the_series() {
    let res = res("convert");
    let mut editor = editor(
        &res,
        &[body("One two three.")],
        ("One two three.", 3),
        false,
    );
    command(&mut editor, "insert-footnote");
    type_in(&mut editor, "first");
    key(&mut editor, Key::Escape, false);
    key(&mut editor, Key::End, false);
    command(&mut editor, "insert-endnote");
    type_in(&mut editor, "last");
    assert_eq!(notes(&editor), pairs(&[("1", "first"), ("i", "last")]));
    command(&mut editor, "convert-note");
    assert_eq!(notes(&editor), pairs(&[("1", "first"), ("2", "last")]));
    assert_eq!(caret(&editor), ("last".to_string(), 4, true));
    command(&mut editor, "convert-note");
    assert_eq!(notes(&editor), pairs(&[("1", "first"), ("i", "last")]));
    let note = editor
        .document()
        .note_of(editor.selection().1.paragraph)
        .unwrap();
    assert!(matches!(
        editor
            .document()
            .block(note)
            .unwrap()
            .props
            .get(keys::SERIES),
        Some(Value::Ref(_))
    ));
    command(&mut editor, "undo");
    assert_eq!(notes(&editor), pairs(&[("1", "first"), ("2", "last")]));
}

/// In a draft, a note opens as an inset under its paragraph while the
/// caret is in it, and Show All Notes opens them all; on pages every note
/// shows.
#[test]
fn in_a_draft_a_note_opens_under_its_paragraph() {
    let res = res("draft");
    let mut editor = editor(
        &res,
        &[body("First."), body("Second.")],
        ("First.", 5),
        true,
    );
    command(&mut editor, "insert-footnote");
    type_in(&mut editor, "Under the first.");
    let shown = |editor: &Editor| editor.text().0.contains("Under the first.");
    assert!(shown(&editor), "{:?}", editor.text().0);
    // In reading order, under its paragraph and before the next.
    let text = editor.text().0;
    assert!(text.find("Under the first.").unwrap() < text.find("Second.").unwrap());
    key(&mut editor, Key::Escape, false);
    assert!(!shown(&editor));
    command(&mut editor, "show-notes");
    assert!(editor.state("show-notes").checked);
    assert!(shown(&editor));
    command(&mut editor, "show-notes");
    assert!(!shown(&editor));
    command(&mut editor, "view-pages");
    assert!(shown(&editor));
}

/// Copy and paste carry notes: a paragraph with a note pasted brings a
/// copy of the note, numbered afresh where it lands; a stretch with a mark
/// in it, pasted into a paragraph, brings its note too; pasted into a
/// note, which can't hold notes, the marks are left out.
#[test]
fn copy_and_paste_carry_notes() {
    let res = res("paste");
    let mut editor = editor(&res, &[body("Cited."), body("Then.")], ("Cited.", 5), false);
    command(&mut editor, "insert-footnote");
    type_in(&mut editor, "Source.");
    key(&mut editor, Key::Escape, false);
    // The whole first paragraph.
    key(&mut editor, Key::Home, false);
    key(&mut editor, Key::End, true);
    let copied = match command(&mut editor, "copy").as_slice() {
        [Effect::Copy(text)] => text.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(copied, "Cited.", "the clipboard's text hasn't the mark");
    key(&mut editor, Key::Down, false);
    key(&mut editor, Key::End, false);
    editor.update(Event::Pasted(copied.clone()));
    assert_eq!(notes(&editor), pairs(&[("1", "Source."), ("2", "Source.")]));
    let [a, b]: [ObjectId; 2] = story::flow(editor.document(), editor.sheet(), 4_000_000)
        .notes
        .iter()
        .map(|n| n.note)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    assert_ne!(a, b, "a copy, not the same note");
    assert!(Document::from_snapshot(editor.document().to_snapshot()).is_ok());
    // Into a note: the text, without the mark.
    command(&mut editor, "undo");
    key(&mut editor, Key::Up, false);
    key(&mut editor, Key::End, false);
    key(&mut editor, Key::Left, false);
    key(&mut editor, Key::Left, true);
    key(&mut editor, Key::Enter, false);
    assert_eq!(caret(&editor), ("Source.".to_string(), 0, true));
    // A whole paragraph, before the note's first, as at any paragraph's
    // start, its mark left out.
    editor.update(Event::Pasted(copied));
    assert_eq!(caret(&editor), ("Cited.".to_string(), 6, true));
    assert_eq!(notes(&editor), pairs(&[("1", "Cited.|Source.")]));
}

/// A document whose stylesheet is from before notes takes the program's
/// series, with their styles, the first time it's given one.
#[test]
fn a_sheet_from_before_notes_takes_the_programs_series() {
    let res = res("older");
    let older = res
        .kept
        .iter()
        .find(|s| s.name == "Neutral" && s.version == 3)
        .expect("Neutral 3 is kept")
        .clone();
    let mut editor = editor_in(&res, Some(&older), &[body("Old.")], ("Old.", 3), false);
    assert!(editor.sheet().notes.is_empty());
    command(&mut editor, "insert-endnote");
    type_in(&mut editor, "New.");
    let sheet = editor.sheet();
    assert_eq!(sheet.endnotes().title, "Notes");
    assert!(sheet.endnotes().id.is_some());
    assert!(sheet.by_role("note-text").is_some());
    let p = editor
        .document()
        .paragraph(editor.selection().1.paragraph)
        .unwrap();
    assert_eq!(editor.sheet().style_of(p).name, "Note Text");
    assert_eq!(notes(&editor), pairs(&[("i", "New.")]));
    // One step.
    command(&mut editor, "undo");
    command(&mut editor, "undo");
    assert!(editor.sheet().notes.is_empty());
}

/// What `editor`'s pages draw, page by page, and its structure: as text,
/// to compare.
fn drawn(editor: &Editor) -> (Vec<String>, String) {
    let pages = editor.pages();
    (
        pages
            .pages
            .iter()
            .map(|p| format!("{:?} {:?} {:?}", p.width, p.height, p.items))
            .collect(),
        format!("{:?}", pages.structure),
    )
}

/// On pages, footnotes go at the foot of their marks' pages, and the
/// pages an edit pours again from the page it can first reach are those
/// pouring the document afresh gives: typing, a note put in early that
/// numbers every one after it again, a note's text grown long enough to
/// go on at the next page's foot, and a mark deleted with its note.
#[test]
fn pages_poured_again_after_edits_are_pages_poured_afresh() {
    let res = res("pages-afresh");
    let sample: Vec<BlockSpec> = ron::from_str(
        &std::fs::read_to_string(
            testkit::workspace_root().join("spec/documents/m3-notes-pages.ron"),
        )
        .expect("the sample"),
    )
    .expect("a document");
    let mut blocks: Vec<BlockSpec> = sample
        .iter()
        .cycle()
        .take(sample.len() * 3)
        .cloned()
        .collect();
    blocks.insert(sample.len() * 2 + 1, body("Deep in the document."));
    // Early in the document, and late, on a page pouring is taken up from.
    for at in [
        ("How much of a page notes may take", 4),
        ("Deep in the document.", 4),
    ] {
        edits_pour_as_afresh(&res, &blocks, at);
    }
}

/// A mark is sized by its text (project owner, 2026-11-09, review
/// n10tc38g), so a style change that resizes text lays the marks in it
/// out again: a heading's mark grows with the heading, and Note
/// Reference's share changes every mark; the pages are those laid out
/// afresh after each.
#[test]
fn a_style_resizing_text_lays_its_marks_out_again() {
    use chrome::Arg;
    let res = res("restyled");
    let heading = BlockSpec::Paragraph(
        "Heading 1".into(),
        vec![("A heading".to_string(), Props::new())],
    );
    let mut editor = editor(
        &res,
        &[heading, body("Body text.")],
        ("A heading", 9),
        false,
    );
    command(&mut editor, "insert-footnote");
    type_in(&mut editor, "A note.");
    key(&mut editor, Key::Escape, false);
    let style = |editor: &Editor, kind: doc::StyleKind, name: &str| {
        let document = editor.document();
        let id = document
            .styles()
            .iter()
            .copied()
            .find(|&s| {
                let style = document.style(s).unwrap();
                style.kind == kind && style.props.get(keys::NAME) == Some(&Value::Text(name.into()))
            })
            .unwrap_or_else(|| panic!("no {name}"));
        Arg::Int(id.0 as i64)
    };
    let set = |editor: &mut Editor, style: Arg, key: &str, value: i64| {
        editor.update(Event::CommandWith(
            "style-set".to_string(),
            vec![style, Arg::Text(key.to_string()), Arg::Int(value)],
        ));
    };
    let before = drawn(&editor);
    let heading_1 = style(&editor, doc::StyleKind::Paragraph, "Heading 1");
    set(&mut editor, heading_1, keys::SIZE, 32 * text::units::POINT);
    let grown = drawn(&editor);
    assert_ne!(grown, before);
    assert_eq!(grown, afresh(&res, &editor), "after Heading 1 grown");
    let reference = style(&editor, doc::StyleKind::Character, "Note Reference");
    set(&mut editor, reference, keys::MARK_SIZE, 1000);
    assert_ne!(drawn(&editor), grown);
    assert_eq!(drawn(&editor), afresh(&res, &editor), "after its share");
}

/// What `editor`'s document draws laid out afresh, in an editor of its
/// own.
fn afresh(res: &Arc<Resources>, editor: &Editor) -> (Vec<String>, String) {
    let start = Start {
        document: editor.document().to_snapshot(),
        undo: Vec::new(),
        redo: Vec::new(),
        anchor: (editor.document().paragraphs()[0].0, 0, false),
        focus: (editor.document().paragraphs()[0].0, 0, false),
        scroll: 0,
        goal: None,
        typing: false,
        pending: Props::new(),
        chrome: None,
    };
    drawn(&Editor::resume(res.clone(), &start, (900.0, 700.0)).expect("a document"))
}

/// `blocks` edited at `at`, on pages: after each edit, pages as pouring
/// afresh gives them.
fn edits_pour_as_afresh(res: &Arc<Resources>, blocks: &[BlockSpec], at: (&str, u32)) {
    let mut editor = editor(res, blocks, at, false);
    let afresh = |editor: &Editor| afresh(res, editor);
    assert!(editor.pages().pages.len() >= 5, "pages enough");
    type_in(&mut editor, "typed in ");
    assert_eq!(drawn(&editor), afresh(&editor), "after typing");
    command(&mut editor, "insert-footnote");
    type_in(&mut editor, "A note put in early.");
    key(&mut editor, Key::Escape, false);
    assert_eq!(drawn(&editor), afresh(&editor), "after a note put in");
    // Into that note again, and its text grown long.
    key(&mut editor, Key::Left, true);
    key(&mut editor, Key::Enter, false);
    for _ in 0..12 {
        type_in(
            &mut editor,
            " A sentence more of the note, which grows until it goes on at the next page's foot.",
        );
    }
    key(&mut editor, Key::Escape, false);
    assert_eq!(drawn(&editor), afresh(&editor), "after a note grown");
    // The mark deleted, with its note.
    key(&mut editor, Key::Backspace, false);
    assert_eq!(drawn(&editor), afresh(&editor), "after a mark deleted");
}
