//! Edits to a story as a person makes them, each made from four bytes:
//! typing, in a paragraph without marks, in a mark's and in a note, text
//! that may look like a footnote's reference or definition; a note
//! inserted or deleted; a paragraph holding marks split or joined; and a
//! stretch of text holding a mark deleted. The property tests in
//! `edited.rs` and the fuzz target `markdown_file` apply them.

use doc::{Document, ObjectId, Op, Props, Run};

/// What's typed: a letter, a space, and text a footnote's reference or
/// definition starts or ends with, or is: numbers a new note may take
/// too.
const TYPED: [&str; 10] = [
    "x", " ", "[^", "]", "^", "[^1]", "[^4]", "[^5]", "[^a]: y", "[^new]",
];

/// What a note deleted by its mark alone is called.
pub(crate) const NOTE_DELETED: &str = "a note deleted";

/// Applies the edit `bytes` make to `document`: what it was, or none if
/// the story has nothing it can be made to, or it doesn't apply.
pub(crate) fn apply(document: &mut Document, bytes: [u8; 4]) -> Option<&'static str> {
    let [kind, which, at, text] = bytes;
    let which = usize::from(which);
    let paragraphs: Vec<ObjectId> = document
        .subtree(document.root())
        .into_iter()
        .filter(|&id| document.paragraph(id).is_some())
        .collect();
    let len = |id: ObjectId| document.paragraph(id).map_or(0, |p| p.len());
    let marked = |id: ObjectId| document.paragraph(id).is_some_and(|p| p.has_marks());
    let in_note = |id: ObjectId| document.note_of(id).is_some();
    let pick = |list: Vec<ObjectId>| (!list.is_empty()).then(|| list[which % list.len()]);
    let offset = |id: ObjectId| u32::from(at) % (len(id) + 1);
    let typing = |id: ObjectId| {
        let typed = TYPED[usize::from(text) % TYPED.len()];
        Op::InsertText {
            paragraph: id,
            offset: offset(id),
            text: typed.to_string(),
            runs: vec![Run::new(typed.chars().count() as u32, Props::new())],
        }
    };
    // Every mark: its paragraph and where it is.
    let marks: Vec<(ObjectId, u32)> = paragraphs
        .iter()
        .flat_map(|&id| {
            let p = document.paragraph(id).expect("a paragraph");
            p.marks().into_iter().map(move |(at, _)| (id, at))
        })
        .collect();
    let (what, op) = match kind % 8 {
        0 => {
            let plain = paragraphs
                .iter()
                .copied()
                .filter(|&id| !marked(id) && !in_note(id));
            (
                "typing where there's no note",
                typing(pick(plain.collect())?),
            )
        }
        1 => {
            let with_marks = paragraphs.iter().copied().filter(|&id| marked(id));
            (
                "typing in a mark's paragraph",
                typing(pick(with_marks.collect())?),
            )
        }
        2 => {
            let in_notes = paragraphs.iter().copied().filter(|&id| in_note(id));
            ("typing in a note", typing(pick(in_notes.collect())?))
        }
        3 => {
            let outside = paragraphs.iter().copied().filter(|&id| !in_note(id));
            let id = pick(outside.collect())?;
            let at = offset(id);
            let op = story::note_op(document, id, at, Props::new(), None, None, "New.");
            ("a note inserted", op)
        }
        4 => {
            let (id, at) = *marks.get(which % marks.len().max(1))?;
            let op = Op::DeleteText {
                paragraph: id,
                offset: at,
                len: 1,
            };
            (NOTE_DELETED, op)
        }
        5 => {
            let with_marks = paragraphs.iter().copied().filter(|&id| marked(id));
            let id = pick(with_marks.collect())?;
            let (at, new_props) = (offset(id), document.paragraph(id)?.props.clone());
            let op = Op::SplitParagraph {
                paragraph: id,
                offset: at,
                new: document.new_id(),
                new_props,
            };
            ("a paragraph holding marks split", op)
        }
        6 => {
            let joined = paragraphs.iter().copied().filter_map(|id| {
                let next = document
                    .next(id)
                    .filter(|&n| document.paragraph(n).is_some())?;
                (marked(id) || marked(next)).then_some(id)
            });
            let id = pick(joined.collect())?;
            let op = Op::JoinParagraphs {
                paragraph: id,
                offset: len(id),
                next: document.next(id)?,
            };
            ("paragraphs holding marks joined", op)
        }
        _ => {
            let (id, mark) = *marks.get(which % marks.len().max(1))?;
            let start = u32::from(at) % (mark + 1);
            let end = mark + 1 + u32::from(text) % (len(id) - mark);
            let op = Op::DeleteText {
                paragraph: id,
                offset: start,
                len: end - start,
            };
            ("text holding a mark deleted", op)
        }
    };
    document.apply(&op).ok().map(|_| what)
}
