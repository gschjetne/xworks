//! The pages behind the scenes, as display lists, so PDF output can draw
//! the same ones.

use std::sync::OnceLock;

use scene::{Color, Item, Page, Path, Point, Segment};
use text::units::{INCH, POINT};
use text::{Align, Fonts, Language, Paragraph, Span, Style};

/// The bundled fonts, loaded once.
pub fn fonts() -> &'static Fonts {
    static FONTS: OnceLock<Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut fonts = Fonts::new();
        let files = testkit::fonts::load()
            .expect("the bundled fonts; fetch them with `cargo run -p fetch-fonts`");
        for (name, bytes) in files {
            fonts
                .add(bytes)
                .unwrap_or_else(|e| panic!("loading {name}: {e}"));
        }
        let spec: text::FontSpec =
            ron::from_str(&testkit::fonts::spec().expect("spec/text/fonts.ron"))
                .expect("spec/text/fonts.ron is valid");
        fonts.set_fallbacks(&spec);
        fonts
    })
}

/// A paragraph's stretch: its text and how it differs from the
/// paragraph's style.
struct Part {
    text: &'static str,
    bold: bool,
    italic: bool,
    color: Color,
}

const fn plain(text: &'static str) -> Part {
    Part {
        text,
        bold: false,
        italic: false,
        color: Color::BLACK,
    }
}

/// A paragraph of the text page.
struct Para {
    family: &'static str,
    size: i64,
    language: &'static str,
    parts: &'static [Part],
}

const ACCENT: Color = Color::rgb(160, 30, 40);

const TEXT: &[Para] = &[
    Para {
        family: "Noto Sans",
        size: 18,
        language: "en",
        parts: &[Part {
            text: "xWorks sets text",
            bold: true,
            italic: false,
            color: Color::BLACK,
        }],
    },
    Para {
        family: "Noto Serif",
        size: 11,
        language: "en",
        parts: &[
            plain("Text comes in "),
            Part {
                text: "bold",
                bold: true,
                italic: false,
                color: Color::BLACK,
            },
            plain(", "),
            Part {
                text: "italic",
                bold: false,
                italic: true,
                color: Color::BLACK,
            },
            plain(" and "),
            Part {
                text: "colour",
                bold: false,
                italic: false,
                color: ACCENT,
            },
            plain(
                ", with fine ligatures and kerning: AVATAR, Wolf, office. The quick brown fox jumps over the lazy dog.",
            ),
        ],
    },
    Para {
        family: "Noto Serif",
        size: 11,
        language: "el",
        parts: &[plain(
            "Η γρήγορη καφέ αλεπού πηδάει πάνω από τον τεμπέλη σκύλο.",
        )],
    },
    Para {
        family: "Noto Serif",
        size: 11,
        language: "ru",
        parts: &[plain(
            "Съешь же ещё этих мягких французских булок, да выпей чаю.",
        )],
    },
    Para {
        family: "Noto Serif",
        size: 11,
        language: "ar",
        parts: &[plain(
            "مرحبا بالعالم، هذا نص عربي للاختبار. عام 2026 هو العام.",
        )],
    },
    Para {
        family: "Noto Serif",
        size: 11,
        language: "he",
        parts: &[
            plain("שלום עולם, זהו טקסט "),
            Part {
                text: "נטוי",
                bold: false,
                italic: true,
                color: Color::BLACK,
            },
            plain(" לבדיקה."),
        ],
    },
    Para {
        family: "Noto Serif",
        size: 11,
        language: "ja",
        parts: &[plain("日本語のテキストは単語の間で改行されます。")],
    },
    Para {
        family: "Noto Sans",
        size: 11,
        language: "zh-Hans",
        parts: &[plain("中文排版：标点符号不会出现在行首。")],
    },
    Para {
        family: "Noto Serif",
        size: 11,
        language: "en",
        parts: &[plain("The word שלום means peace, and مرحبا means hello.")],
    },
];

/// A page of paragraphs in every M1 script, 5 by 6 inches.
pub fn text_page() -> Page {
    let fonts = fonts();
    let mut page = Page::new(5 * INCH, 6 * INCH);
    page.fill_background(Color::WHITE);
    let margin = INCH / 2;
    let width = page.width - 2 * margin;
    let mut y = margin;
    for para in TEXT {
        let text: String = para.parts.iter().map(|p| p.text).collect();
        let spans: Vec<Span> = para
            .parts
            .iter()
            .map(|p| Span {
                len: p.text.len(),
                style: Style {
                    family: para.family.to_string(),
                    size: para.size * POINT,
                    weight: if p.bold { 700 } else { 400 },
                    italic: p.italic,
                    language: Language::parse(para.language).expect("a language tag"),
                    ligatures: text::Ligatures::default(),
                },
            })
            .collect();
        let layout = text::layout(
            fonts,
            &Paragraph {
                text: &text,
                spans: &spans,
                direction: None,
                align: Align::Start,
                width,
            },
        );
        page.items
            .extend(layout.paint(fonts, Point::new(margin, y), None, |span| {
                para.parts[span].color
            }));
        y += layout.height + 6 * POINT;
    }
    page
}

/// A page of shapes, 4 by 3 inches: fills, strokes, curves, and
/// transparent colours over each other.
pub fn shapes_page() -> Page {
    let u = INCH / 8;
    let p = |x: i64, y: i64| Point::new(x * u, y * u);
    let mut page = Page::new(32 * u, 24 * u);
    page.fill_background(Color::WHITE);
    page.items.push(Item::Fill {
        path: Path::rect(2 * u, 2 * u, 10 * u, 6 * u),
        color: Color::rgb(32, 48, 96),
    });
    // A circle from four cubic arcs.
    let k = 552; // 0.552 of the radius: the usual cubic circle.
    let (cx, cy, r) = (20 * u, 6 * u, 4 * u);
    let c = |dx: i64, dy: i64| Point::new(cx + dx, cy + dy);
    let kr = r * k / 1000;
    page.items.push(Item::Fill {
        path: Path(vec![
            Segment::MoveTo(c(r, 0)),
            Segment::CubicTo(c(r, kr), c(kr, r), c(0, r)),
            Segment::CubicTo(c(-kr, r), c(-r, kr), c(-r, 0)),
            Segment::CubicTo(c(-r, -kr), c(-kr, -r), c(0, -r)),
            Segment::CubicTo(c(kr, -r), c(r, -kr), c(r, 0)),
            Segment::Close,
        ]),
        color: Color::rgb(220, 120, 40),
    });
    page.items.push(Item::Fill {
        path: Path::rect(16 * u, 4 * u, 12 * u, 6 * u),
        color: Color {
            r: 40,
            g: 120,
            b: 220,
            a: 128,
        },
    });
    page.items.push(Item::Stroke {
        path: Path(vec![
            Segment::MoveTo(p(2, 20)),
            Segment::LineTo(p(8, 12)),
            Segment::QuadTo(p(14, 4), p(18, 18)),
            Segment::LineTo(p(30, 14)),
        ]),
        width: 4 * POINT,
        color: Color::rgb(30, 130, 60),
    });
    page.items.push(Item::Stroke {
        path: Path::rect(u, u, 30 * u, 22 * u),
        width: POINT,
        color: Color::BLACK,
    });
    page
}

/// The sample document (`spec/documents/m1-sample.ron`) in M1's styles,
/// its automatic pages side by side on a grey sheet.
pub fn document_sheet() -> Page {
    sheet(&document_pages().pages)
}

/// `pages` side by side on a grey sheet, a quarter of an inch apart.
pub(crate) fn sheet(pages: &[Page]) -> Page {
    let width = pages.first().map_or(0, |p| p.width);
    let height = pages.first().map_or(0, |p| p.height);
    let gap = INCH / 4;
    let count = pages.len() as i64;
    let mut out = Page::new(count * width + (count + 1) * gap, height + 2 * gap);
    out.fill_background(Color::rgb(160, 160, 160));
    for (i, page) in pages.iter().enumerate() {
        out.place(page, Point::new(gap + i as i64 * (width + gap), gap));
    }
    out
}

/// The notes sample for pages (`spec/documents/m3-notes-pages.ron`) in
/// Neutral, in its automatic pages: footnotes at the foot of the pages
/// their marks fall on, one going on at the next page's foot, and the
/// endnotes after the text under their title (M3's W4).
pub(crate) fn notes_pages() -> canvas::Pages {
    let blocks: Vec<story::BlockSpec> =
        ron::from_str(&spec("documents", "m3-notes-pages")).expect("a document");
    let document = story::build(&neutral(), &blocks);
    let sheet = story::StyleSheet::of(&document, &story::StyleSheet::from_spec(&neutral()));
    canvas::automatic(&document, &sheet, fonts())
}

/// The notes sample's pages side by side on a grey sheet.
pub(crate) fn notes_sheet() -> Page {
    sheet(&notes_pages().pages)
}

/// The sample document (`spec/documents/m1-sample.ron`) in M1's styles,
/// in automatic pages.
pub fn document_pages() -> canvas::Pages {
    document_in(&page_style())
}

/// The stylesheet `spec/styles/{name}.ron`.
pub(crate) fn stylesheet(name: &str) -> story::SheetSpec {
    story::SheetSpec::parse(&spec("styles", name)).expect("a stylesheet")
}

/// Neutral, the stylesheet new documents take, M2's look.
pub(crate) fn neutral() -> story::SheetSpec {
    stylesheet("neutral")
}

/// Neutral's page style.
pub(crate) fn page_style() -> canvas::PageStyle {
    story::StyleSheet::from_spec(&neutral()).page()
}

/// The sample document in M1's paragraph styles, in automatic pages of
/// `style`.
pub(crate) fn document_in(style: &canvas::PageStyle) -> canvas::Pages {
    document_with(style, "Noto Serif", "Noto Sans")
}

/// The sample document as [`document_in`] sets it, but with M1's serif
/// in `serif` and its sans in `sans`.
pub(crate) fn document_with(style: &canvas::PageStyle, serif: &str, sans: &str) -> canvas::Pages {
    let mut sheet = story::StyleSheet::from_spec(&neutral());
    for paragraph in &mut sheet.paragraph {
        paragraph.family = match paragraph.family.as_str() {
            "Noto Serif" => serif.to_string(),
            "Noto Sans" => sans.to_string(),
            other => other.to_string(),
        };
    }
    let paragraphs: Vec<(String, Vec<(String, doc::Props)>)> =
        ron::from_str(&spec("documents", "m1-sample")).expect("a document");
    let document = story::document(&neutral(), &paragraphs);
    // Its pages are all of `style`.
    sheet.pages = vec![canvas::PageStyle {
        id: None,
        next: 0,
        ..*style
    }];
    canvas::automatic(&document, &sheet, fonts())
}

/// The document with every kind of block (`spec/documents/m2-blocks.ron`)
/// in M2's styles, its automatic pages side by side on a grey sheet.
pub fn blocks_sheet() -> Page {
    sheet(&blocks_pages().pages)
}

/// The document with every kind of block in M2's styles, in automatic
/// pages.
pub fn blocks_pages() -> canvas::Pages {
    let sheet = story::StyleSheet::from_spec(&neutral());
    let blocks: Vec<story::BlockSpec> =
        ron::from_str(&spec("documents", "m2-blocks")).expect("a document");
    let document = story::build(&neutral(), &blocks);
    canvas::automatic(&document, &sheet, fonts())
}

/// The document with pictures, side by side on a grey sheet.
pub fn pictures_sheet() -> Page {
    sheet(&pictures_pages().pages)
}

/// The document with pictures (`spec/documents/m2-pictures.ron`) in M2's
/// styles, in automatic pages: the photograph and the heart drawing's
/// pictures as they're named, and one it lacks.
pub fn pictures_pages() -> canvas::Pages {
    let sheet = story::StyleSheet::from_spec(&neutral());
    let blocks: Vec<story::BlockSpec> =
        ron::from_str(&spec("documents", "m2-pictures")).expect("a document");
    let document = story::build(&neutral(), &blocks);
    let mut pictures = canvas::Pictures::new();
    pictures.insert(
        "landscape".to_string(),
        crate::drawing::photograph().clone(),
    );
    pictures.insert("heart".to_string(), crate::drawing::icon());
    canvas::automatic_with(&document, &sheet, fonts(), &pictures)
}

/// The spec `spec/{dir}/{name}.ron`.
pub(crate) fn spec(dir: &str, name: &str) -> String {
    testkit::specs(dir)
        .expect("spec/")
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("spec/{dir}/{name}.ron"))
        .1
}

/// The editor's window after the tour session (`spec/sessions/tour.ron`),
/// with the menu open whose access key `menu` is, as Alt and the key open
/// it, as a display list.
fn editor_after_tour(menu: Option<char>) -> Page {
    let mut session = session("tour");
    if let Some(key) = menu {
        session
            .events
            .push(app::session::Step::Key(format!("Alt+{key}")));
    }
    play(&session).window.view()
}

/// The pages of the document M1's exit session types
/// (`spec/sessions/exit.ron`), side by side.
pub fn exit_sheet() -> Page {
    sheet(&exit_pages().pages)
}

/// The pages of the document M1's exit session types, undoes, redoes and
/// opens again.
pub fn exit_pages() -> canvas::Pages {
    play(&session("exit")).editor().pages()
}

/// The pages of the two documents M2's exit session writes, opens again
/// and prints (`spec/sessions/exit-m2.ron`): the document with pictures,
/// in Book on A5, then the Markdown file, on A4, side by side and lined
/// up at their tops on a grey sheet.
pub fn exit_m2_sheet() -> Page {
    let played = play(&session("exit-m2"));
    let mut pages: Vec<Page> = played.editor().pages().pages;
    for window in &played.behind {
        if window.editor().is_markdown() {
            pages.extend(window.editor().pages().pages);
        }
    }
    let gap = INCH / 4;
    let width = pages.iter().map(|p| p.width + gap).sum::<i64>() + gap;
    let height = pages.iter().map(|p| p.height).max().unwrap_or(0) + 2 * gap;
    let mut out = Page::new(width, height);
    out.fill_background(Color::rgb(160, 160, 160));
    let mut x = gap;
    for page in &pages {
        out.place(page, Point::new(x, gap));
        x += page.width + gap;
    }
    out
}

/// The session `spec/sessions/{name}.ron`.
fn session(name: &str) -> app::session::Session {
    let source = testkit::specs("sessions")
        .expect("spec/sessions")
        .into_iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("spec/sessions/{name}.ron"))
        .1;
    app::session::read(&source).expect("a session")
}

/// `session` played into a new document, in a folder of its own.
fn play(session: &app::session::Session) -> app::session::Played {
    let root = testkit::workspace_root();
    // A folder of its own: tests draw scenes in several processes at once.
    static DRAWN: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = DRAWN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let documents =
        testkit::scratch_dir(&format!("shot-editor-{}-{n}", std::process::id())).expect("a folder");
    let res = app::Resources::load(&root, documents, false).expect("resources");
    app::session::play(std::sync::Arc::new(res), session).expect("the session plays")
}

/// The editor after the tour.
pub fn editor_page() -> Page {
    editor_after_tour(None)
}

/// The editor after the lists session (`spec/sessions/lists.ron`): lists
/// typed, nested, numbered, closed and opened again.
pub fn editor_lists_page() -> Page {
    play(&session("lists")).window.view()
}

/// The editor after the tour, with the Format menu open from the keyboard.
pub fn editor_menu_page() -> Page {
    editor_after_tour(Some('o'))
}
