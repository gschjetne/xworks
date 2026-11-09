//! Book's chain of page styles (M3's W2; project owner, 2026-10-31,
//! review 65vs1375): a short book (`spec/documents/w2-book.ron`) on its
//! pages, each captioned with its page style and its number as printed; the
//! same book as a draft, its page breaks marked with labelled lines; and
//! the inspector on a chapter's heading, its Page tab saying where the
//! chapter starts and its Style tab showing the page styles, with their
//! chains.

use std::sync::Arc;

use app::{Event, Window};
use chrome::Arg;
use scene::{Color, Page, Point};
use text::units::{INCH, POINT};

use crate::pages::{fonts, spec, stylesheet};

/// The short book, made in Book, as an importer would make it.
fn book() -> doc::Document {
    let blocks: Vec<story::BlockSpec> =
        ron::from_str(&spec("documents", "w2-book")).expect("a document");
    story::build(&stylesheet("book"), &blocks)
}

/// The short book laid out and poured into Book's pages, and drawn: its
/// pages, each page's caption, and its structure.
fn poured() -> (canvas::Pages, Vec<String>) {
    let document = book();
    let program = story::StyleSheet::from_spec(&stylesheet("neutral"));
    let sheet = story::StyleSheet::of(&document, &program);
    let hyphenation = text::Hyphenation::new();
    let width = sheet.settled_page().body_width();
    let mut paragraphs = story::lay_out_paged(&document, &sheet, fonts(), width);
    let units = canvas::units(&paragraphs);
    let mut blocks = canvas::blocks(&paragraphs, &sheet.blocks);
    let notes = canvas::notes(&paragraphs, &sheet.blocks);
    let chain = canvas::Chain::of(&sheet);
    let (filled, _) = canvas::pour(
        &document,
        &sheet,
        fonts(),
        &hyphenation,
        &chain,
        &mut paragraphs,
        &units,
        &mut blocks,
        &notes,
        None,
    );
    let captions = filled
        .iter()
        .enumerate()
        .map(|(n, page)| {
            let style = sheet
                .pages
                .get(page.style)
                .and_then(|p| p.id)
                .and_then(|id| document.style(id))
                .and_then(|s| match s.props.get(story::keys::NAME) {
                    Some(doc::Value::Text(name)) => Some(name.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            let number = canvas::label(&sheet.pages, &filled, n);
            if page.blank {
                format!("{number}, blank · {style}")
            } else {
                format!("{number} · {style}")
            }
        })
        .collect();
    let pages = canvas::Pages {
        pages: canvas::draw(
            &sheet,
            &paragraphs,
            &filled,
            fonts(),
            &canvas::Pictures::new(),
        ),
        structure: canvas::structure(&paragraphs),
    };
    (pages, captions)
}

/// The short book's pages, for PDF.
pub(crate) fn book_pages() -> canvas::Pages {
    poured().0
}

/// The short book's pages in rows of five on a grey sheet, each captioned
/// under it with its number as printed and its page style.
pub(crate) fn book_sheet() -> Page {
    let (pages, captions) = poured();
    let pages = pages.pages;
    let per_row = 5;
    let gap = INCH / 4;
    let caption = 22 * POINT;
    let width = pages.iter().map(|p| p.width).max().unwrap_or(0);
    let height = pages.iter().map(|p| p.height).max().unwrap_or(0);
    let rows = pages.len().div_ceil(per_row) as i64;
    let mut out = Page::new(
        per_row as i64 * (width + gap) + gap,
        rows * (height + caption + gap) + gap,
    );
    out.fill_background(Color::rgb(160, 160, 160));
    for (n, (page, text)) in pages.iter().zip(&captions).enumerate() {
        let (column, row) = ((n % per_row) as i64, (n / per_row) as i64);
        let at = Point::new(
            gap + column * (width + gap),
            gap + row * (height + caption + gap),
        );
        out.place(page, at);
        let style = text::Style {
            family: "Inter".to_string(),
            size: 11 * POINT,
            weight: 400,
            italic: false,
            language: text::Language::und(),
            ligatures: text::Ligatures::default(),
        };
        let layout = text::layout(
            fonts(),
            &text::Paragraph {
                text,
                spans: &[text::Span {
                    len: text.len(),
                    style,
                }],
                direction: None,
                align: text::Align::Center,
                width,
            },
        );
        out.items.extend(layout.paint(
            fonts(),
            Point::new(at.x, at.y + height + 5 * POINT),
            None,
            |_| Color::rgb(30, 30, 30),
        ));
    }
    out
}

/// A window on `document`, saved as `name` in a folder of its own, 1280
/// by 800.
fn window(name: &str, document: &doc::Document) -> Window {
    static DRAWN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = DRAWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let documents =
        testkit::scratch_dir(&format!("shot-book-{}-{n}", std::process::id())).expect("a folder");
    let root = testkit::workspace_root();
    let res = Arc::new(app::Resources::load(&root, documents.clone(), false).expect("resources"));
    let path = documents.join(format!("{name}.xw"));
    drop(store::Store::create(&path, document, "story").expect("the file"));
    let mut window = Window::open(res, &path).expect("it opens");
    window.update(Event::Resize {
        width: 1280.0,
        height: 800.0,
    });
    window
}

/// The short book as a draft, its page breaks each a thin line across
/// the column saying what kind of page starts there, in what page style
/// and from what number.
pub(crate) fn draft_breaks() -> Page {
    let mut window = window("The Shape of a Page", &book());
    window.update(Event::Command("view-draft".to_string()));
    window.update(Event::Scroll(160.0));
    window.view()
}

/// A chapter's first pages in Book: its heading, which starts a
/// right-hand chapter opening and restarts the numbers at 1, and its text.
fn chapter() -> doc::Document {
    let blocks: Vec<story::BlockSpec> =
        ron::from_str(&spec("documents", "w2-book")).expect("a document");
    let from = blocks
        .iter()
        .position(|b| matches!(b, story::BlockSpec::Styled(style, ..) if style == "Heading 1"))
        .expect("the first chapter");
    story::build(&stylesheet("book"), &blocks[from..])
}

/// Opens `window`'s inspector on its tab `n` of three: Text, Style, Page.
fn open_tab(window: &mut Window, n: usize) {
    window.update(Event::Command("toggle-inspector".to_string()));
    let x = [1040.0, 1130.0, 1219.0][n];
    for event in [
        Event::Press {
            x,
            y: 66.0,
            shift: false,
            count: 1,
        },
        Event::Release,
    ] {
        window.update(event);
    }
}

/// The Page tab, the caret in a chapter's heading: it starts a right-hand
/// page in Chapter opening, as Heading 1 says, and restarts the numbers at
/// 1, its own; and the page style of its page, Chapter opening.
pub(crate) fn page_tab() -> Page {
    let mut window = window("One", &chapter());
    open_tab(&mut window, 2);
    window.view()
}

/// The Style tab showing Book's page styles: Chapter opening, based on
/// Chapter pages, from which it takes all but its top margin, and followed
/// by them, with the list of page styles open.
pub(crate) fn style_pages() -> Page {
    let mut window = window("One", &chapter());
    open_tab(&mut window, 1);
    window.update(Event::CommandWith(
        "style-kind".to_string(),
        vec![Arg::Text("page".into())],
    ));
    let document = window.editor().document();
    let opening = document
        .styles()
        .iter()
        .copied()
        .find(|&s| {
            document.style(s).is_some_and(|s| {
                s.props.get(story::keys::NAME) == Some(&doc::Value::Text("Chapter opening".into()))
            })
        })
        .expect("Chapter opening");
    window.update(Event::CommandWith(
        "style-show".to_string(),
        vec![Arg::Int(opening.0 as i64)],
    ));
    // The list of page styles: the head's second row.
    for event in [
        Event::Press {
            x: 1160.0,
            y: 170.0,
            shift: false,
            count: 1,
        },
        Event::Release,
    ] {
        window.update(event);
    }
    window.view()
}
