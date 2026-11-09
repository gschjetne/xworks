//! Pages of a chain of page styles in the window (M3's W2; docs/
//! ARCHITECTURE.md, section 6, "Write's pages, notes and fields"): a
//! paragraph's break set and taken away from the Page tab, and kept by
//! what isn't about breaks; the page style the tab edits; page styles in
//! the Style tab; a click on a blank page; and pages of different widths,
//! laid out as they're edited as they are afresh.

use std::sync::{Arc, OnceLock};

use app::{Editor, Event, Resources};
use chrome::{Arg, Key, Modifiers};
use doc::{Document, ObjectId, StyleKind, Value};
use story::keys;
use text::units::MILLIMETRE;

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
    res.documents = testkit::scratch_dir(name).expect("a folder");
    Arc::new(res)
}

fn with(editor: &mut Editor, id: &str, args: Vec<Arg>) {
    editor.update(Event::CommandWith(id.to_string(), args));
}

fn key(editor: &mut Editor, key: Key, primary: bool) {
    editor.update(Event::Key {
        key,
        modifiers: Modifiers {
            primary,
            ..Modifiers::default()
        },
    });
}

/// Paragraph `k`'s own property `key`.
fn own(editor: &Editor, k: usize, key: &str) -> Option<Value> {
    let document = editor.document();
    let id = document.paragraphs()[k];
    document.paragraph(id).unwrap().props.get(key).cloned()
}

/// What the status bar says of where the caret is.
fn page(editor: &Editor) -> String {
    editor
        .status()
        .split("   ·   ")
        .next()
        .unwrap_or_default()
        .to_string()
}

/// `document`, written as `name` in `res`'s documents folder, open.
fn open(res: &Arc<Resources>, name: &str, document: &Document) -> Editor {
    let path = res.documents.join(format!("{name}.xw"));
    drop(store::Store::create(&path, document, "story").expect("the file"));
    Editor::open(res.clone(), &path).expect("it opens")
}

/// The stylesheet `spec/styles/{name}.ron`.
fn stylesheet(name: &str) -> story::SheetSpec {
    let text = testkit::specs("styles")
        .expect("spec/styles/")
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("spec/styles/{name}.ron"))
        .1;
    story::SheetSpec::parse(&text).expect("a stylesheet")
}

/// The ID of `editor`'s document's page style named `name`.
fn page_style(editor: &Editor, name: &str) -> ObjectId {
    let document = editor.document();
    document
        .styles()
        .iter()
        .copied()
        .find(|&s| {
            document.style(s).is_some_and(|s| {
                s.kind == StyleKind::Page
                    && s.props.get(keys::NAME) == Some(&Value::Text(name.into()))
            })
        })
        .unwrap_or_else(|| panic!("no page style {name}"))
}

#[test]
fn a_paragraphs_break_is_set_from_the_page_tab_and_kept_but_by_enter() {
    let mut editor = Editor::create(res("app-pages-break")).expect("a document");
    editor.update(Event::Text("One".into()));
    key(&mut editor, Key::Enter, false);
    editor.update(Event::Text("Two".into()));
    assert_eq!(page(&editor), "Page 1 of 1");
    // A right-hand page: page 2 would be a left-hand one, so a blank page
    // comes first, counted and numbered.
    with(
        &mut editor,
        "page-break-side",
        vec![Arg::Text("right".into())],
    );
    assert_eq!(
        own(&editor, 1, keys::PAGE_BREAK),
        Some(Value::Text("right".into()))
    );
    assert_eq!(page(&editor), "Page 3 of 3");
    let printed = editor.pages().pages;
    assert_eq!(printed.len(), 3);
    assert_eq!(
        printed
            .iter()
            .map(|p| p.label.as_ref().map(|l| l.text.clone()))
            .collect::<Vec<_>>(),
        [Some("1".into()), Some("2".into()), Some("3".into())]
    );
    // Restarted at 1, it's a right-hand page by its number.
    with(
        &mut editor,
        "page-break-numbers",
        vec![Arg::Text("restart".into())],
    );
    assert_eq!(page(&editor), "Page 1 of 1");
    with(
        &mut editor,
        "page-break-number",
        vec![Arg::Text("7".into())],
    );
    assert_eq!(
        own(&editor, 1, keys::PAGE_BREAK_NUMBER),
        Some(Value::Int(7))
    );
    assert_eq!(page(&editor), "Page 7 of 7");
    with(
        &mut editor,
        "page-break-number",
        vec![Arg::Text("seven".into())],
    );
    assert_eq!(
        own(&editor, 1, keys::PAGE_BREAK_NUMBER),
        Some(Value::Int(7))
    );
    // Clear Formatting and a style applied leave it: it isn't formatting.
    editor.update(Event::Command("clear-formatting".into()));
    editor.update(Event::Command("style-heading-2".into()));
    assert_eq!(page(&editor), "Page 7 of 7");
    // Enter doesn't pass it on.
    key(&mut editor, Key::End, false);
    key(&mut editor, Key::Enter, false);
    editor.update(Event::Text("Three".into()));
    assert_eq!(own(&editor, 2, keys::PAGE_BREAK), None);
    assert_eq!(own(&editor, 2, keys::PAGE_BREAK_NUMBER), None);
    assert_eq!(page(&editor), "Page 7 of 7");
    // Taken away for its style's, which starts none.
    key(&mut editor, Key::Up, false);
    with(
        &mut editor,
        "page-break-side",
        vec![Arg::Text("style".into())],
    );
    assert_eq!(own(&editor, 1, keys::PAGE_BREAK), None);
    assert_eq!(own(&editor, 1, keys::PAGE_BREAK_NUMBER), None);
    assert_eq!(page(&editor), "Page 1 of 1");
}

#[test]
fn the_page_tab_edits_the_caret_pages_style_or_one_chosen() {
    let res = res("app-pages-tab");
    let mut editor = open(
        &res,
        "Chapter",
        &story::document(
            &stylesheet("book"),
            &[
                ("Title", vec![("A title", Default::default())]),
                ("Heading 1", vec![("One", Default::default())]),
            ],
        ),
    );
    // The caret's page is the title page: the tab edits its style.
    assert_eq!(
        editor.page_tab_style(),
        Some(page_style(&editor, "Title page"))
    );
    with(
        &mut editor,
        "page-margin",
        vec![Arg::Text("top".into()), Arg::Int(80 * MILLIMETRE)],
    );
    let title = page_style(&editor, "Title page");
    let index = editor.sheet().page_index(title).unwrap();
    assert_eq!(editor.sheet().pages[index].top, 80 * MILLIMETRE);
    // On the chapter's page, its opening's.
    key(&mut editor, Key::Down, false);
    assert_eq!(
        editor.page_tab_style(),
        Some(page_style(&editor, "Chapter opening"))
    );
    // Another chosen, by name, which the tab keeps until it's told to
    // follow the caret again; margins that leave no room are refused.
    with(
        &mut editor,
        "page-tab-style",
        vec![Arg::Text("Front matter".into())],
    );
    let front = page_style(&editor, "Front matter");
    assert_eq!(editor.page_tab_style(), Some(front));
    key(&mut editor, Key::Up, false);
    assert_eq!(editor.page_tab_style(), Some(front));
    with(
        &mut editor,
        "page-margin",
        vec![Arg::Text("left".into()), Arg::Int(140 * MILLIMETRE)],
    );
    assert!(editor.message().contains("no room"), "{}", editor.message());
    with(&mut editor, "page-tab-style", vec![Arg::Int(0)]);
    assert_eq!(editor.page_tab_style(), Some(title));
    // A size or a margin set from the Style tab is refused alike.
    with(
        &mut editor,
        "style-set",
        vec![
            Arg::Int(front.0 as i64),
            Arg::Text(keys::MARGIN_RIGHT.into()),
            Arg::Int(140 * MILLIMETRE),
        ],
    );
    assert!(editor.message().contains("no room"), "{}", editor.message());
}

#[test]
fn page_styles_are_in_the_style_tab_with_their_chains() {
    let res = res("app-pages-style-tab");
    let mut editor = open(
        &res,
        "Styles",
        &story::document(
            &stylesheet("book"),
            &[("Body", vec![("Text.", Default::default())])],
        ),
    );
    editor.choose_kind(StyleKind::Page);
    let (kind, shown) = editor.style_screen();
    assert_eq!(kind, StyleKind::Page);
    let title = page_style(&editor, "Title page");
    assert_eq!(shown, Some(title));
    // A new one is based on the one shown, so it gives a whole page.
    with(
        &mut editor,
        "style-new",
        vec![Arg::Text("page".into()), Arg::Int(title.0 as i64)],
    );
    let new = page_style(&editor, "New Page Style");
    assert_eq!(editor.document().style(new).unwrap().base, Some(title));
    assert!(editor.sheet().page_index(new).is_some());
    // What follows it is its own: set, it's the one after.
    let chapter = page_style(&editor, "Chapter pages");
    with(
        &mut editor,
        "style-set",
        vec![
            Arg::Int(new.0 as i64),
            Arg::Text(keys::NEXT_PAGE.into()),
            Arg::Int(chapter.0 as i64),
        ],
    );
    let sheet = editor.sheet();
    let at = sheet.page_index(new).unwrap();
    assert_eq!(sheet.pages[at].next, sheet.page_index(chapter).unwrap());
    // Deleted, nothing names it, and pages are as before.
    with(&mut editor, "style-delete", vec![Arg::Int(new.0 as i64)]);
    assert!(editor.sheet().page_index(new).is_none());
}

/// A click on a blank page goes to the start of the next page's text: a
/// second chapter, which opens on a right-hand page after one.
#[test]
fn a_click_on_a_blank_page_goes_to_the_next_pages_start() {
    let res = res("app-pages-blank");
    let long: String = "A line of a chapter long enough to fill pages. ".repeat(140);
    let mut editor = open(
        &res,
        "Blank",
        &story::document(
            &stylesheet("book"),
            &[
                ("Heading 1", vec![("One", Default::default())]),
                ("Body", vec![(long.as_str(), Default::default())]),
                ("Heading 1", vec![("Two", Default::default())]),
            ],
        ),
    );
    editor.update(Event::Resize {
        width: 1000.0,
        height: 800.0,
    });
    let pages = editor.pages().pages;
    let blank = pages
        .iter()
        .position(|p| p.items.len() == 1)
        .expect("a blank page, its background alone");
    assert!(blank > 0 && blank + 1 < pages.len());
    // Pages are A5, 210 mm, below a gap of 22 pixels and 16 between.
    let a5 = 210.0 * 96.0 / 25.4;
    let top = 22.0 + blank as f64 * (a5 + 16.0);
    editor.update(Event::Scroll(top));
    editor.update(Event::Press {
        x: 500.0,
        y: a5 / 2.0,
        shift: false,
        count: 1,
    });
    editor.update(Event::Release);
    let (_, focus) = editor.selection();
    let two = editor.document().paragraphs()[2];
    assert_eq!((focus.paragraph, focus.offset), (two, 0));
}

/// A document whose first page's body is narrower than the pages after
/// it: a paragraph crossing from it is set again from the next page's
/// first line at that page's width, and edited, every page is drawn as
/// the document laid out afresh draws it.
#[test]
fn pages_of_different_widths_lay_out_as_edited_as_afresh() {
    let res = res("app-pages-widths");
    let mut spec = stylesheet("neutral");
    let mut pages = spec.page_specs();
    let mut first = pages[0].clone();
    first.name = "First page".into();
    first.role = Some("first-page".into());
    first.left = Some(text::units::Length::Mm(70.0));
    first.next = Some(pages[0].name.clone());
    pages.insert(0, first);
    spec.page = None;
    spec.pages = pages;
    let text: String = "Words to fill a paragraph across the first page's foot. ".repeat(24);
    let paragraphs: Vec<(&str, Vec<(String, doc::Props)>)> = (0..6)
        .map(|_| ("Body", vec![(text.clone(), doc::Props::new())]))
        .collect();
    let mut editor = open(&res, "Widths", &story::document(&spec, &paragraphs));
    // Each page's lines are within its own margins.
    let within = |editor: &Editor| {
        let sheet = editor.sheet();
        for (n, page) in editor.pages().pages.iter().enumerate() {
            let style = if n == 0 {
                sheet.pages[0]
            } else {
                sheet.pages[1]
            };
            for item in &page.items {
                let scene::Item::Glyphs(run) = item else {
                    continue;
                };
                for glyph in &run.glyphs {
                    let space = run.text[glyph.text.clone()].trim().is_empty();
                    assert!(
                        glyph.at.x >= style.left - 1
                            && (space || glyph.at.x < style.width - style.right),
                        "page {n}: a glyph at {} is outside its margins",
                        glyph.at.x
                    );
                }
            }
        }
    };
    within(&editor);
    // Edits on the first page, which move what crosses onto the second.
    for _ in 0..3 {
        editor.update(Event::Text("More words, typed at the start. ".into()));
    }
    key(&mut editor, Key::Enter, false);
    editor.update(Event::Text("A paragraph of its own.".into()));
    within(&editor);
    let pages = editor.pages();
    let path = editor.path().to_path_buf();
    drop(editor);
    let fresh = Editor::open(res, &path).expect("it opens").pages();
    let renders = |pages: &canvas::Pages| -> Vec<Vec<u8>> {
        pages
            .pages
            .iter()
            .map(|p| render_cpu::render(p, 48.0, render_cpu::Level::Portable).pixels)
            .collect()
    };
    assert_eq!(pages.structure, fresh.structure);
    assert!(renders(&pages) == renders(&fresh), "drawn otherwise afresh");
}
