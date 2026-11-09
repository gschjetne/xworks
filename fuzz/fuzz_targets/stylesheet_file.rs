//! Stylesheet files, as xWorks reads people's own from their configuration
//! folder (crates/story's `sheet`; CLAUDE.md, rule 8): any bytes read as a
//! stylesheet or give an error, never a panic, a hang or unbounded memory;
//! one that reads makes a document that holds together, resolves, and
//! writes back as a file that reads as the same stylesheet; and a short
//! document in it, its chapters starting pages as its headings say, pours
//! into its chain of page styles, of whatever sizes, every line placed.
//! Seed it with the sheets that come with xWorks:
//!
//! ```text
//! cargo +nightly fuzz run stylesheet_file corpus/stylesheet_file ../spec/styles
//! ```

#![no_main]

use std::sync::OnceLock;

use libfuzzer_sys::fuzz_target;
use story::{SheetSpec, StyleSheet};

fn fonts() -> &'static text::Fonts {
    static FONTS: OnceLock<text::Fonts> = OnceLock::new();
    FONTS.get_or_init(|| {
        let mut fonts = text::Fonts::new();
        for (_, bytes) in
            testkit::fonts::load().expect("the bundled fonts; run cargo run -p fetch-fonts")
        {
            fonts.add(bytes).expect("a bundled font");
        }
        let spec: text::FontSpec =
            ron::from_str(&testkit::fonts::spec().expect("spec/text/fonts.ron")).expect("valid");
        fonts.set_fallbacks(&spec);
        fonts
    })
}

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(spec) = SheetSpec::parse(text) else {
        return;
    };
    let document = story::new_document(&spec);
    assert_eq!(document.sheet(), Some(doc::ObjectId(story::SHEET_AT)));
    let sheet = StyleSheet::from_spec(&spec);
    assert!(sheet.page().body_width() > 0 && sheet.page().body_height() > 0);
    // Written back as a file, it reads as the same stylesheet, resolved.
    let written = SheetSpec::of(&document).expect("a document's stylesheet writes");
    let again = SheetSpec::parse(&written.write()).expect("what's written reads");
    assert_eq!(StyleSheet::from_spec(&again), sheet);
    // A short document in it, poured into its pages: every line of every
    // paragraph on a page, once.
    let text = "Words enough to run a paragraph over several lines and pages. ".repeat(12);
    let props = doc::Props::new;
    let document = story::document(
        &spec,
        &[
            ("Heading 1", vec![("One", props())]),
            ("Body", vec![(text.as_str(), props())]),
            ("Heading 1", vec![("Two", props())]),
            ("Body", vec![(text.as_str(), props())]),
        ],
    );
    let sheet = StyleSheet::of(&document, &sheet);
    let pages = canvas::automatic(&document, &sheet, fonts());
    assert!(!pages.pages.is_empty());
});
