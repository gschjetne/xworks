//! A document's own stylesheet, edited (M2 stage 9; docs/ARCHITECTURE.md,
//! section 6): direct formatting cleared, styles redefined and made from
//! the selection, a style's values, base and name and the page set from
//! the inspector, the stylesheet chosen for a new document, replaced,
//! kept as one's own and updated when offered, styles pasted between
//! documents, and Markdown files kept in Neutral.

use std::sync::{Arc, OnceLock};

use app::{Editor, Effect, Event, Resources};
use chrome::{Arg, Key, Modifiers};
use doc::{ObjectId, Value};
use story::keys;
use text::units::{MILLIMETRE, POINT};

fn resources() -> &'static Resources {
    static RES: OnceLock<Resources> = OnceLock::new();
    RES.get_or_init(|| {
        let root = testkit::workspace_root();
        Resources::load(&root, root.join("target/scratch/app-unused"), false).expect("resources")
    })
}

/// Resources with documents in a scratch folder of their own, `name`, and
/// the person's own stylesheets in one beside it.
fn res(name: &str) -> Arc<Resources> {
    let mut res = resources().clone();
    res.documents = testkit::scratch_dir(name).expect("a folder");
    res.own = Arc::new(app::OwnSheets::load(res.documents.join("stylesheets")));
    Arc::new(res)
}

fn command(editor: &mut Editor, id: &str) -> Vec<Effect> {
    editor.update(Event::Command(id.to_string()))
}

fn with(editor: &mut Editor, id: &str, args: Vec<Arg>) -> Vec<Effect> {
    editor.update(Event::CommandWith(id.to_string(), args))
}

fn key(editor: &mut Editor, key: Key, primary: bool, shift: bool) {
    editor.update(Event::Key {
        key,
        modifiers: Modifiers {
            primary,
            shift,
            ..Modifiers::default()
        },
    });
}

fn select_all(editor: &mut Editor) {
    command(editor, "select-all");
}

/// The first paragraph's own property `key`.
fn own(editor: &Editor, k: usize, key: &str) -> Option<Value> {
    let document = editor.document();
    let id = document.paragraphs()[k];
    document.paragraph(id).unwrap().props.get(key).cloned()
}

/// Whether any run of paragraph `k` sets `key` itself.
fn runs_set(editor: &Editor, k: usize, key: &str) -> bool {
    let document = editor.document();
    let id = document.paragraphs()[k];
    document
        .paragraph(id)
        .unwrap()
        .runs
        .iter()
        .any(|r| r.props.contains_key(key))
}

/// The ID of the editor's paragraph style named `name`.
fn style(editor: &Editor, name: &str) -> ObjectId {
    editor
        .sheet()
        .paragraph
        .iter()
        .find(|s| s.name == name)
        .and_then(|s| s.id)
        .unwrap_or_else(|| panic!("no style {name}"))
}

fn id_arg(id: ObjectId) -> Arg {
    Arg::Int(id.0 as i64)
}

/// Clear Formatting clears everything, marks too, leaving plain text in
/// its paragraph's style (review sjj5ak5a, which changed stage 9's
/// "marks stay"): the text's own formatting, its character style, and its
/// emphasis, strong, code, strikethrough and links, and the paragraph's
/// own paragraph formatting; not its language. One step Undo takes back.
#[test]
fn clear_formatting_takes_away_the_texts_own_formatting_and_its_marks() {
    let res = res("app-styles-clear");
    // Text with every mark, a link with its title, a character style, a
    // size and a language, as a file may hold it.
    let spec = res.stylesheets[0].clone();
    let blank = story::new_document(&spec);
    let emphasis = blank
        .styles()
        .iter()
        .copied()
        .find(|&s| {
            let style = blank.style(s).unwrap();
            style.kind == doc::StyleKind::Character
                && style.props.get(keys::ROLE) == Some(&Value::Text("emphasis".to_string()))
        })
        .expect("Emphasis");
    let marks = story::props(&[
        (keys::BOLD, Value::Bool(true)),
        (keys::ITALIC, Value::Bool(true)),
        (keys::CODE, Value::Bool(true)),
        (keys::STRIKETHROUGH, Value::Bool(true)),
        (keys::LINK, Value::Text("https://example.org".to_string())),
        (keys::LINK_TITLE, Value::Text("Example".to_string())),
        (keys::CHAR_STYLE, Value::Ref(emphasis)),
        (keys::SIZE, Value::Int(16 * POINT)),
        (keys::LANGUAGE, Value::Text("nb".to_string())),
    ]);
    let document = story::document(&spec, &[("Body", vec![("Formatted", marks)])]);
    let path = res.documents.join("Formatted.xw");
    drop(store::Store::create(&path, &document, "story").expect("written"));
    let mut editor = Editor::open(res.clone(), &path).expect("it opens");
    select_all(&mut editor);
    with(&mut editor, "space-before", vec![Arg::Int(12 * POINT)]);
    assert!(editor.state("clear-formatting").enabled);
    command(&mut editor, "clear-formatting");
    for key in [
        keys::SIZE,
        keys::BOLD,
        keys::ITALIC,
        keys::CODE,
        keys::STRIKETHROUGH,
        keys::LINK,
        keys::LINK_TITLE,
        keys::CHAR_STYLE,
    ] {
        assert!(!runs_set(&editor, 0, key), "{key} goes");
    }
    assert!(
        runs_set(&editor, 0, keys::LANGUAGE),
        "a language isn't formatting"
    );
    assert_eq!(own(&editor, 0, keys::SPACE_BEFORE), None);
    assert!(!editor.state("clear-formatting").enabled);
    command(&mut editor, "undo");
    for key in [keys::SIZE, keys::BOLD, keys::LINK, keys::CHAR_STYLE] {
        assert!(runs_set(&editor, 0, key), "{key} is back");
    }
}

/// With nothing selected, Clear Formatting takes the caret's paragraph's
/// formatting and marks away, all of it, and the marks pending at the
/// caret, so what's typed next is plain.
#[test]
fn clear_formatting_at_the_caret_takes_pending_marks_too() {
    let mut editor = Editor::create(res("app-styles-clear-caret")).expect("a document");
    command(&mut editor, "bold");
    editor.update(Event::Text("Bold".to_string()));
    assert!(runs_set(&editor, 0, keys::BOLD));
    command(&mut editor, "clear-formatting");
    assert!(!runs_set(&editor, 0, keys::BOLD), "the paragraph's");
    command(&mut editor, "italic");
    assert!(editor.state("clear-formatting").enabled, "one pending");
    command(&mut editor, "clear-formatting");
    editor.update(Event::Text(" plain".to_string()));
    assert!(!runs_set(&editor, 0, keys::ITALIC));
    assert!(!runs_set(&editor, 0, keys::BOLD));
}

#[test]
fn applying_a_style_replaces_paragraph_formatting_and_keeps_the_texts() {
    let mut editor = Editor::create(res("app-styles-apply")).expect("a document");
    editor.update(Event::Text("Styled".to_string()));
    select_all(&mut editor);
    with(&mut editor, "size", vec![Arg::Int(16 * POINT)]);
    with(&mut editor, "indent-start", vec![Arg::Int(10 * MILLIMETRE)]);
    command(&mut editor, "italic");
    command(&mut editor, "style-heading-2");
    assert_eq!(own(&editor, 0, keys::INDENT_START), None);
    assert!(
        runs_set(&editor, 0, keys::SIZE),
        "its text's own size stays"
    );
    assert!(runs_set(&editor, 0, keys::ITALIC), "and its marks");
    // With "clear", as with Shift held, the text's own formatting goes
    // too, and its marks, as Clear Formatting takes them (review
    // sjj5ak5a).
    let body = style(&editor, "Body");
    with(
        &mut editor,
        "paragraph-style",
        vec![id_arg(body), Arg::Text("clear".to_string())],
    );
    assert!(!runs_set(&editor, 0, keys::SIZE));
    assert!(!runs_set(&editor, 0, keys::ITALIC));
    assert_eq!(
        editor
            .sheet()
            .style_of(
                editor
                    .document()
                    .paragraph(editor.document().paragraphs()[0])
                    .unwrap()
            )
            .name,
        "Body"
    );
}

#[test]
fn a_style_is_redefined_and_made_from_the_selection_and_renamed_in_one_edit() {
    let mut editor = Editor::create(res("app-styles-redefine")).expect("a document");
    editor.update(Event::Text("One".to_string()));
    key(&mut editor, Key::Enter, false, false);
    editor.update(Event::Text("Two".to_string()));
    with(&mut editor, "space-before", vec![Arg::Int(12 * POINT)]);
    command(&mut editor, "redefine-style");
    let body = editor.sheet().default_style().clone();
    assert_eq!(
        body.space_before,
        12 * POINT,
        "Body takes the selection's space"
    );
    assert_eq!(
        own(&editor, 1, keys::SPACE_BEFORE),
        None,
        "which the paragraph no longer sets"
    );
    let laid = editor.pages();
    assert!(!laid.pages.is_empty());
    // A new style from the selection, based on Body.
    with(&mut editor, "indent-first", vec![Arg::Int(5 * MILLIMETRE)]);
    command(&mut editor, "new-style");
    let new = style(&editor, "New Style");
    let made = editor.sheet().paragraph_style(Some(new)).clone();
    assert_eq!(made.base, body.id);
    assert_eq!(made.indents.first, 5 * MILLIMETRE);
    assert_eq!(own(&editor, 1, keys::STYLE), Some(Value::Ref(new)));
    assert_eq!(own(&editor, 1, keys::INDENT_FIRST), None);
    // Renamed: the paragraph still names it by ID.
    let before = editor
        .document()
        .paragraph(editor.document().paragraphs()[1])
        .unwrap()
        .clone();
    with(
        &mut editor,
        "style-rename",
        vec![id_arg(new), Arg::Text("Epigraph".to_string())],
    );
    assert_eq!(editor.sheet().paragraph_style(Some(new)).name, "Epigraph");
    assert_eq!(
        editor
            .document()
            .paragraph(editor.document().paragraphs()[1])
            .unwrap(),
        &before
    );
    // A name another style has is refused.
    with(
        &mut editor,
        "style-rename",
        vec![id_arg(new), Arg::Text("Body".to_string())],
    );
    assert_eq!(editor.sheet().paragraph_style(Some(new)).name, "Epigraph");
}

#[test]
fn a_style_edited_in_the_inspector_restyles_every_paragraph_and_undoes() {
    let mut editor = Editor::create(res("app-styles-edit")).expect("a document");
    editor.update(Event::Text("Body text".to_string()));
    let body = style(&editor, "Body");
    let size = |editor: &Editor| editor.sheet().default_style().size;
    with(
        &mut editor,
        "style-set",
        vec![
            id_arg(body),
            Arg::Text(keys::SIZE.to_string()),
            Arg::Int(14 * POINT),
        ],
    );
    assert_eq!(size(&editor), 14 * POINT);
    assert!(editor.status().contains("14 pt"), "{}", editor.status());
    with(
        &mut editor,
        "style-reset",
        vec![id_arg(body), Arg::Text(keys::SIZE.to_string())],
    );
    assert_eq!(size(&editor), 11 * POINT, "from the defaults again");
    command(&mut editor, "undo");
    assert_eq!(size(&editor), 14 * POINT);
    command(&mut editor, "undo");
    assert_eq!(size(&editor), 11 * POINT);
    // A face, by its part: every style that names it follows.
    let heading = editor
        .sheet()
        .parts
        .iter()
        .find(|p| p.name == "Heading" && p.kind == doc::StyleKind::Face)
        .unwrap()
        .id;
    with(
        &mut editor,
        "style-set",
        vec![
            id_arg(body),
            Arg::Text(keys::FONT.to_string()),
            id_arg(heading),
        ],
    );
    assert_eq!(editor.sheet().default_style().family, "Inter");
    // A base that would loop is refused.
    let h1 = style(&editor, "Heading 1");
    let base = style(&editor, "Heading");
    with(&mut editor, "style-base", vec![id_arg(base), id_arg(h1)]);
    assert_eq!(editor.sheet().paragraph_style(Some(base)).base, None);
    assert!(
        editor.message().contains("based on itself"),
        "{}",
        editor.message()
    );
}

#[test]
fn the_page_is_the_documents_own_and_kept() {
    let mut editor = Editor::create(res("app-styles-page")).expect("a document");
    editor.update(Event::Text("Paged".to_string()));
    with(&mut editor, "page-size", vec![Arg::Text("A5".to_string())]);
    with(
        &mut editor,
        "page-margin",
        vec![Arg::Text("left".to_string()), Arg::Int(30 * MILLIMETRE)],
    );
    let page = editor.sheet().page();
    assert_eq!(
        (page.width, page.height, page.left),
        (148 * MILLIMETRE, 210 * MILLIMETRE, 30 * MILLIMETRE)
    );
    assert_eq!(editor.pages().pages[0].width, 148 * MILLIMETRE);
    // Margins that leave no room are refused.
    with(
        &mut editor,
        "page-margin",
        vec![Arg::Text("right".to_string()), Arg::Int(120 * MILLIMETRE)],
    );
    assert_eq!(editor.sheet().page().right, 25 * MILLIMETRE);
    let path = editor.path().to_path_buf();
    drop(editor);
    let reopened = Editor::open(resources().clone().into(), &path).expect("it opens");
    assert_eq!(reopened.sheet().page().width, 148 * MILLIMETRE);
}

/// The version of stylesheet `name` that comes with xWorks.
fn version(res: &Resources, name: &str) -> u32 {
    res.stylesheets
        .iter()
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("{name}"))
        .version
}

/// The version of Neutral that comes with xWorks.
fn neutral_version(res: &Resources) -> u32 {
    version(res, "Neutral")
}

#[test]
fn a_new_document_copies_the_stylesheet_chosen_and_can_take_another() {
    let res = res("app-styles-new");
    let mut editor = Editor::create(res.clone()).expect("a document");
    assert_eq!(
        editor.sheet().origin,
        Some(("Neutral".to_string(), neutral_version(&res)))
    );
    let effects = with(
        &mut editor,
        "new-with-stylesheet",
        vec![Arg::Text("app:Book".to_string())],
    );
    let Some(Effect::Open(Some(path))) = effects.first() else {
        panic!("a new document to open: {effects:?}");
    };
    let mut book = Editor::open(res.clone(), path).expect("it opens");
    assert_eq!(
        book.sheet().origin,
        Some(("Book".to_string(), version(&res, "Book")))
    );
    assert_eq!(book.sheet().default_style().family, "EB Garamond");
    // Replaced by Modern: matched by role, so Body is still Body, and a
    // style of the document's own stays.
    book.update(Event::Text("Kept".to_string()));
    command(&mut book, "new-style");
    with(
        &mut book,
        "replace-stylesheet",
        vec![Arg::Text("app:Modern".to_string())],
    );
    assert_eq!(book.sheet().default_style().family, "Inter");
    assert_eq!(
        book.sheet().origin,
        Some(("Modern".to_string(), version(&res, "Modern")))
    );
    assert!(book.sheet().paragraph.iter().any(|s| s.name == "New Style"));
    command(&mut book, "undo");
    assert_eq!(book.sheet().default_style().family, "EB Garamond");
}

#[test]
fn a_stylesheet_kept_as_ones_own_is_offered_for_new_documents() {
    let res = res("app-styles-own");
    let mut editor = Editor::create(res.clone()).expect("a document");
    let body = style(&editor, "Body");
    with(
        &mut editor,
        "style-set",
        vec![
            id_arg(body),
            Arg::Text(keys::SIZE.to_string()),
            Arg::Int(13 * POINT),
        ],
    );
    assert!(editor.state("save-stylesheet").enabled);
    command(&mut editor, "save-stylesheet");
    assert!(
        editor.message().contains("My Neutral"),
        "{}",
        editor.message()
    );
    let (own, bad) = res.own.list();
    assert!(bad.is_empty(), "{bad:?}");
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].spec.name, "My Neutral");
    assert_eq!(editor.sheet().origin, Some(("My Neutral".to_string(), 1)));
    let effects = with(
        &mut editor,
        "new-with-stylesheet",
        vec![Arg::Text("own:My Neutral".to_string())],
    );
    let Some(Effect::Open(Some(path))) = effects.first() else {
        panic!("a new document to open: {effects:?}");
    };
    let made = Editor::open(res.clone(), path).expect("it opens");
    assert_eq!(made.sheet().default_style().size, 13 * POINT);
    // A file in the folder that isn't a stylesheet is left out, and said.
    std::fs::write(res.documents.join("stylesheets/Broken.ron"), "(name: ").unwrap();
    let (own, bad) = res.own.list();
    assert_eq!((own.len(), bad.len()), (1, 1));
}

#[test]
fn a_newer_version_of_the_stylesheet_is_offered_never_applied() {
    let res = res("app-styles-update");
    let mut editor = Editor::create(res.clone()).expect("a document");
    editor.update(Event::Text("Offered".to_string()));
    let path = editor.path().to_path_buf();
    drop(editor);
    // A newer Neutral, whose body is a point larger; the one it replaces
    // kept, as a new version of xWorks keeps it.
    let mut newer = (*res).clone();
    let mut neutral = newer.stylesheets[0].clone();
    let mut kept = (*newer.kept).clone();
    kept.push(neutral.clone());
    newer.kept = Arc::new(kept);
    neutral.version += 1;
    neutral.paragraph[0].size = Some(text::units::Length::Pt(12.0));
    let mut sheets = (*newer.stylesheets).clone();
    sheets[0] = neutral;
    newer.stylesheets = Arc::new(sheets);
    let mut editor = Editor::open(Arc::new(newer), &path).expect("it opens");
    assert!(
        editor.message().contains("Neutral has a newer version"),
        "{}",
        editor.message()
    );
    assert_eq!(
        editor.sheet().default_style().size,
        11 * POINT,
        "nothing changes by itself"
    );
    assert!(editor.state("update-stylesheet").enabled);
    command(&mut editor, "update-stylesheet");
    let (title, rows, _) = editor.panel().expect("what changed");
    assert!(title.contains("Neutral has changed"), "{title}");
    assert!(
        rows.iter()
            .any(|r| r.contains("Body") && r.contains("size 12 pt")),
        "{rows:?}"
    );
    key(&mut editor, Key::Enter, false, false);
    assert_eq!(editor.sheet().default_style().size, 12 * POINT);
    assert_eq!(
        editor.sheet().origin,
        Some(("Neutral".to_string(), neutral_version(&res) + 1))
    );
    assert!(!editor.state("update-stylesheet").enabled);
}

/// A document copied from stylesheet `spec`, holding `text`, written as
/// `name` in the documents folder.
fn written(res: &Resources, spec: &story::SheetSpec, name: &str, text: &str) -> std::path::PathBuf {
    let document = story::document(spec, &[("Body", vec![(text, doc::Props::new())])]);
    let path = res.documents.join(name);
    drop(store::Store::create(&path, &document, "story").expect("written"));
    path
}

/// The kept version `version` of the stylesheet named `name`.
fn kept(res: &Resources, name: &str, version: u32) -> story::SheetSpec {
    res.kept
        .iter()
        .find(|s| s.name == name && s.version == version)
        .unwrap_or_else(|| panic!("{name} {version} is kept"))
        .clone()
}

/// The panel's rows, as text.
fn rows(editor: &Editor) -> Vec<String> {
    editor.panel().expect("a panel").1.to_vec()
}

/// A document copied from Book 1, its Body changed, takes the current Book
/// three-way (review sjj5ak5a): the panel shows only what Book changed
/// since, Table Header and the quote's space among it, and taking it keeps
/// the Body change; Undo takes the update back whole.
#[test]
fn an_update_takes_only_what_the_newer_version_changed() {
    let res = res("app-styles-three-way");
    let path = written(&res, &kept(&res, "Book", 1), "Old Book.xw", "Booked");
    let mut editor = Editor::open(res.clone(), &path).expect("it opens");
    let body = style(&editor, "Body");
    with(
        &mut editor,
        "style-set",
        vec![
            id_arg(body),
            Arg::Text(keys::SIZE.to_string()),
            Arg::Int(12 * POINT),
        ],
    );
    let before = editor.document().to_snapshot().objects;
    command(&mut editor, "update-stylesheet");
    let shown = rows(&editor);
    assert!(
        shown
            .iter()
            .any(|r| r.contains("Table Header: a new paragraph style")),
        "{shown:?}"
    );
    assert!(
        shown
            .iter()
            .any(|r| r.contains("Defaults: quote-space 7.2 pt")),
        "{shown:?}"
    );
    assert!(!shown.iter().any(|r| r.contains("Body")), "{shown:?}");
    assert!(
        !shown.iter().any(|r| r.contains("can't be found")),
        "{shown:?}"
    );
    // And what later versions add: notes (M3's W4).
    assert!(
        shown
            .iter()
            .any(|r| r.contains("Note Text: a new paragraph style")),
        "{shown:?}"
    );
    key(&mut editor, Key::Enter, false, false);
    let sheet = editor.sheet();
    assert_eq!(
        sheet.origin,
        Some(("Book".to_string(), version(&res, "Book")))
    );
    assert_eq!(sheet.footnotes().text, Some(style(&editor, "Note Text")));
    assert!(sheet.table_header().is_some_and(|s| s.italic));
    assert_eq!(sheet.blocks.quote_space, 7 * POINT + POINT / 5);
    assert_eq!(sheet.default_style().size, 12 * POINT, "its own change");
    // One step, which Undo takes back whole.
    command(&mut editor, "undo");
    assert_eq!(editor.document().to_snapshot().objects, before);
    assert_eq!(editor.sheet().origin, Some(("Book".to_string(), 1)));
    assert!(editor.sheet().table_header().is_none());
}

/// A value the document and the newer version both changed, differently,
/// stays as the document has it, and the panel says so; a style the newer
/// version removes goes where nothing uses it.
#[test]
fn an_update_keeps_what_both_changed_and_says_so() {
    let res = res("app-styles-conflict");
    let path = written(&res, &kept(&res, "Book", 1), "Conflict.xw", "Kept");
    let mut editor = Editor::open(res.clone(), &path).expect("it opens");
    let h6 = style(&editor, "Heading 6");
    with(
        &mut editor,
        "style-set",
        vec![
            id_arg(h6),
            Arg::Text(keys::SIZE.to_string()),
            Arg::Int(9 * POINT),
        ],
    );
    drop(editor);
    // A newer Book whose Heading 6 is larger, and whose Heading 4 is gone.
    let mut newer = (*res).clone();
    let mut sheets = (*newer.stylesheets).clone();
    let book = sheets.iter_mut().find(|s| s.name == "Book").unwrap();
    book.version += 1;
    book.paragraph
        .iter_mut()
        .find(|s| s.name == "Heading 6")
        .unwrap()
        .size = Some(text::units::Length::Pt(12.0));
    book.paragraph.retain(|s| s.name != "Heading 4");
    newer.stylesheets = Arc::new(sheets);
    let mut kept_all = (*newer.kept).clone();
    kept_all.push(
        res.stylesheets
            .iter()
            .find(|s| s.name == "Book")
            .unwrap()
            .clone(),
    );
    newer.kept = Arc::new(kept_all);
    let newer = Arc::new(newer);
    let mut editor = Editor::open(newer.clone(), &path).expect("it opens");
    command(&mut editor, "update-stylesheet");
    let shown = rows(&editor);
    let kept_at = shown
        .iter()
        .position(|r| r.contains("Kept as the document has them"))
        .unwrap_or_else(|| panic!("{shown:?}"));
    assert!(
        shown[kept_at..]
            .iter()
            .any(|r| r.contains("Heading 6: size 9 pt, kept as the document has it")),
        "{shown:?}"
    );
    assert!(
        shown.iter().any(|r| r.contains("Heading 4: removed")),
        "{shown:?}"
    );
    key(&mut editor, Key::Enter, false, false);
    assert_eq!(
        editor.sheet().paragraph_style(Some(h6)).size,
        9 * POINT,
        "the document's stays"
    );
    assert!(
        !editor
            .sheet()
            .paragraph
            .iter()
            .any(|s| s.name == "Heading 4")
    );
    assert!(
        editor.message().contains("keeping 1"),
        "{}",
        editor.message()
    );
}

/// Where the version the document copied can't be found, the update
/// compares the document's sheet with the newer one alone, and the panel
/// says so.
#[test]
fn an_update_without_its_base_says_so() {
    let res = res("app-styles-no-base");
    let path = written(&res, &kept(&res, "Book", 1), "Lost.xw", "Lost");
    let mut lost = (*res).clone();
    lost.kept = Arc::new(Vec::new());
    let mut editor = Editor::open(Arc::new(lost), &path).expect("it opens");
    command(&mut editor, "update-stylesheet");
    let shown = rows(&editor);
    assert!(
        shown
            .iter()
            .any(|r| r.contains("Book's version 1, which the document copied, can't be found")),
        "{shown:?}"
    );
}

/// The person's own stylesheet, kept again, keeps the version it replaces
/// beside it, so a document that copied that version takes the newer one
/// three-way, keeping its own changes; a kept version that doesn't read
/// is as if it weren't there.
#[test]
fn ones_own_stylesheet_keeps_its_versions_and_updates_three_way() {
    let res = res("app-styles-own-versions");
    let mut first = Editor::create(res.clone()).expect("a document");
    command(&mut first, "save-stylesheet");
    assert_eq!(first.sheet().origin, Some(("My Neutral".to_string(), 1)));
    // A second document, from My Neutral 1, changes Heading 1 itself.
    let effects = with(
        &mut first,
        "new-with-stylesheet",
        vec![Arg::Text("own:My Neutral".to_string())],
    );
    let Some(Effect::Open(Some(second))) = effects.first().cloned() else {
        panic!("a new document: {effects:?}");
    };
    let mut other = Editor::open(res.clone(), &second).expect("it opens");
    let h1 = style(&other, "Heading 1");
    with(
        &mut other,
        "style-set",
        vec![
            id_arg(h1),
            Arg::Text(keys::SIZE.to_string()),
            Arg::Int(30 * POINT),
        ],
    );
    drop(other);
    // The first changes Body, and keeps the sheet again: My Neutral 2.
    let body = style(&first, "Body");
    with(
        &mut first,
        "style-set",
        vec![
            id_arg(body),
            Arg::Text(keys::SIZE.to_string()),
            Arg::Int(13 * POINT),
        ],
    );
    command(&mut first, "save-stylesheet");
    assert_eq!(first.sheet().origin, Some(("My Neutral".to_string(), 2)));
    let versions = res.documents.join("stylesheets/versions");
    assert!(versions.join("My Neutral-1.ron").is_file());
    assert_eq!(res.own.version("My Neutral", 1).map(|s| s.version), Some(1));
    let (own, bad) = res.own.list();
    assert_eq!(
        (own.len(), bad.len()),
        (1, 0),
        "a kept version isn't listed"
    );
    // The second takes it: Body from version 2, its own Heading 1 kept.
    let mut other = Editor::open(res.clone(), &second).expect("it opens");
    command(&mut other, "update-stylesheet");
    let shown = rows(&other);
    assert!(
        shown.iter().any(|r| r.contains("Body: size 13 pt")),
        "{shown:?}"
    );
    assert!(!shown.iter().any(|r| r.contains("Heading 1")), "{shown:?}");
    key(&mut other, Key::Enter, false, false);
    assert_eq!(other.sheet().default_style().size, 13 * POINT);
    assert_eq!(other.sheet().paragraph_style(Some(h1)).size, 30 * POINT);
    command(&mut other, "undo");
    // A kept version that doesn't read: two-way, said.
    std::fs::write(versions.join("My Neutral-1.ron"), "(name: ").unwrap();
    assert!(res.own.version("My Neutral", 1).is_none());
    command(&mut other, "update-stylesheet");
    assert!(
        rows(&other).iter().any(|r| r.contains("can't be found")),
        "{:?}",
        rows(&other)
    );
}

#[test]
fn pasting_from_another_document_brings_its_styles_matched() {
    let res = res("app-styles-paste");
    let mut from = Editor::create(res.clone()).expect("a document");
    from.update(Event::Text("Captioned".to_string()));
    command(&mut from, "new-style");
    let caption = style(&from, "New Style");
    with(
        &mut from,
        "style-rename",
        vec![id_arg(caption), Arg::Text("Caption".to_string())],
    );
    with(
        &mut from,
        "style-set",
        vec![
            id_arg(caption),
            Arg::Text(keys::ITALIC.to_string()),
            Arg::Int(1),
        ],
    );
    select_all(&mut from);
    let effects = command(&mut from, "copy");
    let Some(Effect::Copy(text)) = effects.first() else {
        panic!("copied: {effects:?}");
    };
    let mut to = Editor::create(res.clone()).expect("another document");
    to.update(Event::Text("Before. ".to_string()));
    to.update(Event::Pasted(text.clone()));
    let caption = style(&to, "Caption");
    // The paragraph, copied whole, comes as a paragraph, in Caption, after
    // the one the caret was at the end of, which keeps its style.
    assert_eq!(to.document().paragraphs().len(), 2);
    assert_eq!(
        own(&to, 0, keys::STYLE),
        Some(Value::Ref(style(&to, "Body")))
    );
    assert_eq!(own(&to, 1, keys::STYLE), Some(Value::Ref(caption)));
    let pasted = to.document().paragraphs()[1];
    assert_eq!(to.document().paragraph(pasted).unwrap().text, "Captioned");
    let made = to.sheet().paragraph_style(Some(caption)).clone();
    assert!(made.italic);
    assert_eq!(
        made.base,
        Some(style(&to, "Body")),
        "based on the destination's Body"
    );
    assert_eq!(
        to.sheet()
            .paragraph
            .iter()
            .filter(|s| s.name == "Body")
            .count(),
        1
    );
    // Text pasted from elsewhere is text.
    to.update(Event::Pasted("Plain".to_string()));
    assert_eq!(
        to.sheet()
            .paragraph
            .iter()
            .filter(|s| s.name == "Caption")
            .count(),
        1
    );
}

/// Insert, Table makes a table whose header row's cells are in Table
/// Header, as headings are in theirs (review sjj5ak5a), and whose other
/// cells name no style; a copied table pastes as a table, its header row
/// still in Table Header (stage 9's follow-up, which had its cells paste
/// as paragraphs before).
#[test]
fn a_tables_header_row_is_in_table_header() {
    let res = res("app-styles-table");
    let mut editor = Editor::create(res.clone()).expect("a document");
    editor.update(Event::Text("Before".to_string()));
    command(&mut editor, "insert-table");
    for (k, text) in ["Name", "Size", "Pear"].into_iter().enumerate() {
        if k > 0 {
            key(&mut editor, Key::Tab, false, false);
        }
        editor.update(Event::Text(text.to_string()));
    }
    let header = style(&editor, "Table Header");
    assert_eq!(own(&editor, 1, keys::STYLE), Some(Value::Ref(header)));
    assert_eq!(own(&editor, 2, keys::STYLE), Some(Value::Ref(header)));
    assert_eq!(own(&editor, 3, keys::STYLE), None);
    select_all(&mut editor);
    let effects = command(&mut editor, "copy");
    let Some(Effect::Copy(text)) = effects.first() else {
        panic!("copied: {effects:?}");
    };
    let mut to = Editor::create(res.clone()).expect("another document");
    to.update(Event::Text("Here: ".to_string()));
    to.update(Event::Pasted(text.clone()));
    assert_eq!(
        story::outline(to.document(), to.sheet()),
        [
            "Body: Here: ",
            "Body: Before",
            "table",
            "  row",
            "    Table Header: Name",
            "    Table Header: Size",
            "  row",
            "    Body: Pear",
            "    Body: ",
        ]
    );
}

#[test]
fn a_markdown_file_keeps_neutral_and_asks_before_a_style_changes() {
    let res = res("app-styles-markdown");
    let path = res.documents.join("Notes.md");
    std::fs::write(&path, "# Notes\n\nA line.\n").unwrap();
    let mut editor = Editor::open(res.clone(), &path).expect("it opens");
    assert_eq!(
        editor.sheet().origin,
        Some(("Neutral".to_string(), neutral_version(&res)))
    );
    let body = style(&editor, "Body");
    with(
        &mut editor,
        "style-set",
        vec![
            id_arg(body),
            Arg::Text(keys::SIZE.to_string()),
            Arg::Int(14 * POINT),
        ],
    );
    assert!(editor.panel().is_some(), "it asks first");
    assert_eq!(
        editor.sheet().default_style().size,
        11 * POINT,
        "and doesn't change"
    );
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "# Notes\n\nA line.\n"
    );
}

#[test]
fn direct_formatting_is_tinted_only_when_asked() {
    let mut editor = Editor::create(res("app-styles-tint")).expect("a document");
    editor.update(Event::Text("Tinted".to_string()));
    select_all(&mut editor);
    with(&mut editor, "size", vec![Arg::Int(16 * POINT)]);
    let tint = resources().light.formatting;
    let tinted = |editor: &Editor| {
        editor
            .view()
            .items
            .iter()
            .any(|item| matches!(item, scene::Item::Fill { color, .. } if *color == tint))
    };
    assert!(!editor.state("show-formatting").checked);
    assert!(!tinted(&editor));
    command(&mut editor, "show-formatting");
    assert!(editor.state("show-formatting").checked);
    assert!(tinted(&editor));
}
