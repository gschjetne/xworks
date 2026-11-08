//! Properties of the document core, from random documents and random edits
//! (docs/ROADMAP.md, M1 stage 4 and M2 stage 2):
//!
//! - every operation's inverse undoes it, blocks with everything in them
//!   included;
//! - rebasing converges: `a` then `b` rebased over it gives the same
//!   document as `b` then `a` rebased over it, for every pair of kinds;
//! - M1's operations never need the fallback for pairs that can't both
//!   have their way: the rules alone converge;
//! - a snapshot is unchanged by later edits;
//! - a transaction applies all or nothing, and undo and redo are exact;
//! - documents and operations survive serialization;
//! - IDs are never reused;
//! - what changed since an earlier version covers every difference;
//! - styles are never based on themselves, through any chain, whatever
//!   bases are set, alone or concurrently (M2 stage 9);
//! - notes live and die with their marks: inserting and deleting one
//!   inverts, deleting text takes the notes its marks name, splitting and
//!   joining carry them, and notes meet text and each other by the rules
//!   alone (M3 stage W4).
//!
//! Random documents are trees: paragraphs in lists, quotes and tables,
//! nested, with notes' marks in them and notes of blocks, made by applying
//! random operations to a new document, which now and then has a
//! stylesheet of styles based on each other and named parts.

use doc::{
    Block, Document, History, Kind, Object, ObjectId, Op, Paragraph, Props, Run, Sheet, Snapshot,
    Style, StyleKind, Value, conflict, rebase,
};
use proptest::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

/// Characters of one to four bytes, so character offsets and byte offsets
/// differ.
const ALPHABET: &[char] = &['a', 'b', ' ', 'é', 'ж', '中', '😀'];

/// Draws numbers from proptest's choices, cycling if they run out.
struct Choices<'a> {
    values: &'a [u32],
    at: usize,
}

impl Choices<'_> {
    fn next(&mut self) -> u32 {
        let v = self.values[self.at % self.values.len()];
        self.at += 1;
        v
    }

    fn below(&mut self, n: u32) -> u32 {
        if n == 0 { 0 } else { self.next() % n }
    }

    /// An offset in `0..=n`, often at the start, the end or the middle,
    /// so that concurrent operations meet at the same place.
    fn offset(&mut self, n: u32) -> u32 {
        match self.below(4) {
            0 => 0,
            1 => n,
            2 => n / 2,
            _ => self.below(n + 1),
        }
    }

    fn text(&mut self, max: u32) -> String {
        let n = self.below(max + 1);
        (0..n)
            .map(|_| ALPHABET[self.below(ALPHABET.len() as u32) as usize])
            .collect()
    }

    fn props(&mut self) -> Props {
        let mut props = Props::new();
        if self.below(2) == 0 {
            props.insert("bold".into(), Value::Bool(true));
        }
        if self.below(3) == 0 {
            props.insert("size".into(), Value::Int(self.below(4) as i64 * 2 + 10));
        }
        props
    }

    fn value(&mut self, key: &str) -> Option<Value> {
        match (self.below(4), key) {
            (0, _) => None,
            (_, "bold" | "italic" | "ordered") => Some(Value::Bool(self.below(2) == 0)),
            (_, "size" | "start") => Some(Value::Int(self.below(4) as i64 + 9)),
            (v, _) => Some(Value::Text(
                ["Body", "Heading 1", "Quote"][v as usize % 3].into(),
            )),
        }
    }

    /// One of `items`, often the first, so that concurrent operations
    /// meet.
    fn pick<T: Copy>(&mut self, items: &[T]) -> Option<T> {
        if items.is_empty() {
            None
        } else if self.below(3) == 0 {
            Some(items[0])
        } else {
            Some(items[self.below(items.len() as u32) as usize])
        }
    }
}

fn len(doc: &Document, p: ObjectId) -> u32 {
    doc.paragraph(p).unwrap().len()
}

/// Every paragraph, those in notes too, in reading order.
fn every_paragraph(doc: &Document) -> Vec<ObjectId> {
    doc.subtree(doc.root())
        .into_iter()
        .filter(|&id| doc.paragraph(id).is_some())
        .collect()
}

/// A paragraph, often the first, so that concurrent operations meet; now
/// and then one in a note.
fn pick(doc: &Document, c: &mut Choices<'_>) -> ObjectId {
    let all = if c.below(4) == 0 {
        every_paragraph(doc)
    } else {
        doc.paragraphs()
    };
    c.pick(&all).expect("a paragraph")
}

/// Every note, in reading order.
fn notes(doc: &Document) -> Vec<ObjectId> {
    doc.subtree(doc.root())
        .into_iter()
        .filter(|&id| doc.is_note(id))
        .collect()
}

/// A note of a paragraph or two, as `objects` for [`Op::InsertNote`], held
/// by `paragraph`, with IDs from `ids`.
fn note_objects(
    c: &mut Choices<'_>,
    ids: &mut u64,
    paragraph: ObjectId,
) -> Vec<(ObjectId, Object)> {
    let note = fresh(ids);
    let mut children = Vec::new();
    let mut rest = Vec::new();
    for _ in 0..1 + c.below(2) {
        let (child, objects) = block(c, ids, note, Holds::Flow, 1, false);
        children.push(child);
        rest.extend(objects);
    }
    let mut props = Props::new();
    if c.below(3) == 0 {
        props.insert("series".into(), Value::Text("endnotes".into()));
    }
    let mut out = vec![(
        note,
        Object::Block(Block {
            kind: Kind::Note,
            parent: paragraph,
            children,
            props,
        }),
    )];
    out.extend(rest);
    out
}

/// A random operation on notes that's valid on `doc`: one inserted with
/// its mark in a paragraph not in a note, or one deleted.
fn note_op(doc: &Document, ids: &mut u64, c: &mut Choices<'_>) -> Op {
    let existing = notes(doc);
    if !existing.is_empty() && c.below(3) == 0 {
        return Op::DeleteNote {
            note: c.pick(&existing).expect("a note"),
        };
    }
    let outside: Vec<ObjectId> = every_paragraph(doc)
        .into_iter()
        .filter(|&p| doc.note_of(p).is_none())
        .collect();
    let paragraph = c.pick(&outside).expect("a paragraph");
    Op::InsertNote {
        paragraph,
        offset: c.offset(len(doc, paragraph)),
        props: c.props(),
        objects: note_objects(c, ids, paragraph),
    }
}

fn insert(doc: &Document, c: &mut Choices<'_>) -> Op {
    let paragraph = pick(doc, c);
    let mut text = c.text(4);
    if text.is_empty() {
        text.push('x');
    }
    let n = text.chars().count() as u32;
    let runs = vec![Run::new(n, c.props())];
    Op::InsertText {
        paragraph,
        offset: c.offset(len(doc, paragraph)),
        text,
        runs,
    }
}

/// A random operation of M1's kinds that's valid on `doc`. New IDs come
/// from `ids`.
fn text_op(doc: &Document, ids: &mut u64, c: &mut Choices<'_>) -> Op {
    let paragraph = pick(doc, c);
    let n = len(doc, paragraph);
    match c.below(6) {
        0 => insert(doc, c),
        1 if n > 0 => {
            // Now and then from a note's mark, or across one.
            let marks = doc.paragraph(paragraph).unwrap().marks();
            let offset = match c.pick(&marks) {
                Some((at, _)) if c.below(2) == 0 => at.saturating_sub(c.below(2)),
                _ => c.offset(n - 1),
            };
            Op::DeleteText {
                paragraph,
                offset,
                len: 1 + c.below(n - offset),
            }
        }
        2 => {
            *ids += 1;
            Op::SplitParagraph {
                paragraph,
                offset: c.offset(n),
                new: ObjectId(*ids),
                new_props: c.props(),
            }
        }
        3 => {
            // Paragraphs followed by a paragraph in the same container.
            let joinable: Vec<(ObjectId, ObjectId)> = doc
                .paragraphs()
                .into_iter()
                .filter_map(|p| {
                    doc.next(p)
                        .filter(|n| doc.paragraph(*n).is_some())
                        .map(|n| (p, n))
                })
                .collect();
            match c.pick(&joinable) {
                Some((p, next)) => Op::JoinParagraphs {
                    paragraph: p,
                    offset: len(doc, p),
                    next,
                },
                None => insert(doc, c),
            }
        }
        4 => {
            let offset = c.offset(n);
            let key = ["bold", "italic", "size"][c.below(3) as usize];
            Op::SetCharProp {
                paragraph,
                offset,
                len: c.below(n - offset + 1),
                key: key.into(),
                value: c.value(key),
            }
        }
        5 => {
            let key = ["style", "align"][c.below(2) as usize];
            Op::SetParaProp {
                paragraph,
                key: key.into(),
                value: c.value(key),
            }
        }
        _ => insert(doc, c),
    }
}

fn fresh(ids: &mut u64) -> ObjectId {
    *ids += 1;
    ObjectId(*ids)
}

fn paragraph(c: &mut Choices<'_>, parent: ObjectId) -> Object {
    let text = c.text(3);
    let n = text.chars().count() as u32;
    Object::Paragraph(Paragraph {
        parent,
        text,
        runs: if n == 0 {
            Vec::new()
        } else {
            vec![Run::new(n, c.props())]
        },
        props: Props::new(),
    })
}

/// A random block for `parent`, a container that holds `holds`: its ID
/// and its objects, it first. `depth` bounds the nesting. Now and then a
/// paragraph has a note's mark, and the note, where `marks` allows.
fn block(
    c: &mut Choices<'_>,
    ids: &mut u64,
    parent: ObjectId,
    holds: Holds,
    depth: u32,
    marks: bool,
) -> (ObjectId, Vec<(ObjectId, Object)>) {
    let id = fresh(ids);
    let kind = match holds {
        Holds::Paragraphs => None,
        Holds::Items => Some(Kind::Item),
        Holds::Rows => Some(Kind::Row),
        Holds::Flow if depth == 0 => None,
        Holds::Flow => [
            None,
            Some(Kind::List),
            Some(Kind::Quote),
            Some(Kind::Table),
            Some(Kind::Rule),
        ][c.below(5) as usize],
    };
    let Some(kind) = kind else {
        let mut objects = vec![(id, paragraph(c, parent))];
        if marks && c.below(5) == 0 {
            let note = note_objects(c, ids, id);
            if let Object::Paragraph(p) = &mut objects[0].1 {
                let at = c.offset(p.len());
                let byte = p
                    .text
                    .char_indices()
                    .nth(at as usize)
                    .map_or(p.text.len(), |(b, _)| b);
                p.text.insert(byte, doc::OBJECT);
                let mut runs = Vec::new();
                let mut pos = 0;
                for run in &p.runs {
                    if pos <= at && at < pos + run.len {
                        runs.push(Run::new(at - pos, (*run.props).clone()));
                        runs.push(Run::new(
                            1,
                            Props::from([(doc::NOTE.to_string(), Value::Ref(note[0].0))]),
                        ));
                        runs.push(Run::new(pos + run.len - at, (*run.props).clone()));
                    } else {
                        runs.push(run.clone());
                    }
                    pos += run.len;
                }
                if at == pos {
                    runs.push(Run::new(
                        1,
                        Props::from([(doc::NOTE.to_string(), Value::Ref(note[0].0))]),
                    ));
                }
                runs.retain(|r| r.len > 0);
                p.runs = runs;
            }
            objects.extend(note);
        }
        return (id, objects);
    };
    let inner = match kind {
        Kind::List => Holds::Items,
        Kind::Table => Holds::Rows,
        Kind::Row | Kind::Rule => Holds::Paragraphs,
        Kind::Item | Kind::Quote | Kind::Note => Holds::Flow,
    };
    // Now and then an empty container, as Markdown's "-" is an empty item;
    // a rule always.
    let count = if kind == Kind::Rule || c.below(8) == 0 {
        0
    } else {
        1 + c.below(2)
    };
    let mut children = Vec::new();
    let mut rest = Vec::new();
    for _ in 0..count {
        let (child, objects) = block(c, ids, id, inner, depth.saturating_sub(1), marks);
        children.push(child);
        rest.extend(objects);
    }
    let mut props = Props::new();
    if kind == Kind::List && c.below(2) == 0 {
        props.insert("ordered".into(), Value::Bool(true));
    }
    let mut out = vec![(
        id,
        Object::Block(Block {
            kind,
            parent,
            children,
            props,
        }),
    )];
    out.extend(rest);
    (id, out)
}

#[derive(Clone, Copy)]
enum Holds {
    Flow,
    Items,
    Rows,
    Paragraphs,
}

fn holds(object: &Object) -> Holds {
    match object {
        Object::Block(b) => match b.kind {
            Kind::List => Holds::Items,
            Kind::Table => Holds::Rows,
            // A rule holds nothing: a paragraph made for it is refused.
            Kind::Row | Kind::Rule => Holds::Paragraphs,
            Kind::Item | Kind::Quote | Kind::Note => Holds::Flow,
        },
        _ => Holds::Flow,
    }
}

/// Every container, the story first.
fn containers(doc: &Document) -> Vec<ObjectId> {
    doc.subtree(doc.root())
        .into_iter()
        .filter(|&id| doc.object(id).is_some_and(Object::is_container))
        .collect()
}

/// A place in `parent`: after one of its children, or first.
fn place(doc: &Document, parent: ObjectId, c: &mut Choices<'_>) -> Option<ObjectId> {
    let children = doc.children(parent);
    match c.below(children.len() as u32 + 1) {
        0 => None,
        i => Some(children[i as usize - 1]),
    }
}

/// A random operation on blocks, valid or not on `doc`.
fn block_op_candidate(doc: &Document, ids: &mut u64, c: &mut Choices<'_>) -> Op {
    let all = doc.subtree(doc.root());
    match c.below(4) {
        0 => {
            let parent = c.pick(&containers(doc)).expect("the story");
            let marks = doc.note_of(parent).is_none();
            let (_, objects) = block(c, ids, parent, holds(doc.object(parent).unwrap()), 2, marks);
            Op::InsertBlock {
                parent,
                after: place(doc, parent, c),
                objects,
            }
        }
        1 => Op::DeleteBlock {
            block: c.pick(&all[1..]).unwrap_or(all[0]),
        },
        2 => {
            let block = c.pick(&all[1..]).unwrap_or(all[0]);
            let parent = c.pick(&containers(doc)).expect("the story");
            Op::MoveBlock {
                block,
                parent,
                after: place(doc, parent, c),
            }
        }
        _ => {
            let blocks: Vec<ObjectId> = all
                .iter()
                .copied()
                .filter(|&id| doc.block(id).is_some())
                .collect();
            let key = ["ordered", "start"][c.below(2) as usize];
            Op::SetBlockProp {
                block: c.pick(&blocks).unwrap_or(all[0]),
                key: key.into(),
                value: c.value(key),
            }
        }
    }
}

/// A random operation on blocks that's valid on `doc`, or text typed if
/// none comes up.
fn block_op(doc: &Document, ids: &mut u64, c: &mut Choices<'_>) -> Op {
    for _ in 0..8 {
        let op = block_op_candidate(doc, ids, c);
        if doc.clone().apply(&op).is_ok() {
            return op;
        }
    }
    insert(doc, c)
}

/// A random operation of any kind that's valid on `doc`.
fn op(doc: &Document, ids: &mut u64, c: &mut Choices<'_>) -> Op {
    if doc.sheet().is_some() && c.below(3) == 0 {
        return style_op(doc, ids, c);
    }
    match c.below(6) {
        0 | 1 => block_op(doc, ids, c),
        2 => note_op(doc, ids, c),
        _ => text_op(doc, ids, c),
    }
}

const KINDS: [StyleKind; 7] = [
    StyleKind::Paragraph,
    StyleKind::Character,
    StyleKind::Paragraph,
    StyleKind::Face,
    StyleKind::Colour,
    StyleKind::Page,
    StyleKind::Tabs,
];

/// A style's properties: its name, and a value or two, a face by ID among
/// them, where `faces` has one.
fn style_props(c: &mut Choices<'_>, n: u64, faces: &[ObjectId]) -> Props {
    let mut props = Props::new();
    props.insert("name".into(), Value::Text(format!("Style {n}")));
    if c.below(2) == 0 {
        props.insert("size".into(), Value::Int(c.below(4) as i64 + 9));
    }
    if let Some(face) = c.pick(faces) {
        props.insert("font".into(), Value::Ref(face));
    }
    props
}

/// The styles of `kind` among `styles`.
fn of_kind(styles: &[(ObjectId, Style)], kind: StyleKind) -> Vec<ObjectId> {
    styles
        .iter()
        .filter(|(_, s)| s.kind == kind)
        .map(|(id, _)| *id)
        .collect()
}

/// A new document with a stylesheet of a few styles and parts, each style
/// based on one before it of its kind, or none.
fn styled(c: &mut Choices<'_>) -> Document {
    let (root, first, sheet) = (ObjectId(0), ObjectId(1), ObjectId(2));
    let mut objects = vec![
        (
            root,
            Object::Story(doc::Story {
                blocks: vec![first],
            }),
        ),
        (
            first,
            Object::Paragraph(Paragraph {
                parent: root,
                text: String::new(),
                runs: Vec::new(),
                props: Props::new(),
            }),
        ),
    ];
    let count = 1 + c.below(7) as u64;
    let mut styles: Vec<(ObjectId, Style)> = Vec::new();
    for n in 0..count {
        let id = ObjectId(3 + n);
        let kind = KINDS[c.below(KINDS.len() as u32) as usize];
        let base = if kind.is_part() || c.below(3) == 0 {
            None
        } else {
            c.pick(&of_kind(&styles, kind))
        };
        let props = style_props(c, n, &of_kind(&styles, StyleKind::Face));
        styles.push((
            id,
            Style {
                sheet,
                kind,
                base,
                props,
            },
        ));
    }
    let mut defaults = Props::new();
    defaults.insert("size".into(), Value::Int(11));
    objects.push((
        sheet,
        Object::Sheet(Sheet {
            styles: styles.iter().map(|(id, _)| *id).collect(),
            props: defaults,
        }),
    ));
    objects.extend(styles.into_iter().map(|(id, s)| (id, Object::Style(s))));
    Document::from_snapshot(Snapshot {
        root,
        next_id: 3 + count,
        objects,
    })
    .expect("a styled document holds together")
}

/// A random operation on styles, valid or not on `doc`, which has a
/// stylesheet.
fn style_op_candidate(doc: &Document, ids: &mut u64, c: &mut Choices<'_>) -> Op {
    let sheet = doc.sheet().expect("a stylesheet");
    let styles = doc.styles().to_vec();
    let faces: Vec<ObjectId> = styles
        .iter()
        .copied()
        .filter(|&s| doc.style(s).is_some_and(|s| s.kind == StyleKind::Face))
        .collect();
    match c.below(6) {
        0 => {
            let id = fresh(ids);
            let kind = KINDS[c.below(KINDS.len() as u32) as usize];
            let after = match c.below(styles.len() as u32 + 1) {
                0 => None,
                i => Some(styles[i as usize - 1]),
            };
            let base = if c.below(2) == 0 {
                c.pick(&styles)
            } else {
                None
            };
            Op::InsertStyle {
                sheet,
                after,
                id,
                style: Style {
                    sheet,
                    kind,
                    base,
                    props: style_props(c, id.0, &faces),
                },
            }
        }
        1 => Op::DeleteStyle {
            style: c.pick(&styles).unwrap_or(sheet),
        },
        2 | 3 => {
            let style = c.pick(&styles).unwrap_or(sheet);
            let base = if c.below(4) > 0 {
                c.pick(&styles)
            } else {
                None
            };
            Op::SetBase { style, base }
        }
        4 => {
            let target = if c.below(4) == 0 {
                sheet
            } else {
                c.pick(&styles).unwrap_or(sheet)
            };
            let key = ["size", "name", "font"][c.below(3) as usize];
            let value = match key {
                "font" => c.pick(&faces).map(Value::Ref),
                _ => c.value(key),
            };
            Op::SetStyleProp {
                style: target,
                key: key.into(),
                value,
            }
        }
        _ => Op::SetParaProp {
            paragraph: pick(doc, c),
            key: "style".into(),
            value: c.pick(&styles).map(Value::Ref),
        },
    }
}

/// A random operation on styles that's valid on `doc`, or text typed if
/// none comes up.
fn style_op(doc: &Document, ids: &mut u64, c: &mut Choices<'_>) -> Op {
    for _ in 0..8 {
        let op = style_op_candidate(doc, ids, c);
        if doc.clone().apply(&op).is_ok() {
            return op;
        }
    }
    insert(doc, c)
}

/// Whether every style's chain of bases ends.
fn chains_end(doc: &Document) -> bool {
    doc.styles()
        .iter()
        .all(|&s| doc.chain(s).len() <= doc.styles().len())
}

/// A random document: paragraphs of formatted text in many scripts, in
/// lists, quotes and tables, made by applying random operations to a new
/// one, which now and then has a stylesheet.
fn document(c: &mut Choices<'_>, ids: &mut u64) -> Document {
    let mut doc = if c.below(3) == 0 {
        styled(c)
    } else {
        Document::new()
    };
    let steps = 4 + c.below(16);
    for _ in 0..steps {
        let op = if doc.paragraphs().len() >= 8 && c.below(2) == 0 {
            insert(&doc, c)
        } else {
            op(&doc, ids, c)
        };
        doc.apply(&op).expect("a generated operation applies");
    }
    doc
}

fn choices() -> impl Strategy<Value = Vec<u32>> {
    prop::collection::vec(any::<u32>(), 64..256)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(2000))]

    #[test]
    fn inverses_restore_the_document(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let original = document(c, &mut ids);
        let mut doc = original.clone();
        let mut inverses = Vec::new();
        for _ in 0..1 + c.below(8) {
            let op = op(&doc, &mut ids, c);
            let before = doc.clone();
            let inverse = doc.apply(&op).expect("a generated operation applies");
            let mut undone = doc.clone();
            undone.apply_all(&inverse).expect("an inverse applies");
            prop_assert_eq!(&undone, &before, "{:?} undone by {:?}", op, inverse);
            inverses.push(inverse);
        }
        for inverse in inverses.iter().rev() {
            doc.apply_all(inverse).expect("an inverse applies");
        }
        prop_assert_eq!(doc, original);
    }

    #[test]
    fn rebasing_converges(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let doc = document(c, &mut ids);
        let a = op(&doc, &mut ids, c);
        let b = op(&doc, &mut ids, c);

        let mut left = doc.clone();
        left.apply(&a).expect("a applies");
        let b_over_a = rebase(&doc, &b, &a, false);
        for x in &b_over_a {
            left.apply(x).map_err(|e| TestCaseError::fail(format!("b over a: {x:?}: {e}\na {a:?}\nb {b:?}\n{doc:?}")))?;
        }

        let mut right = doc.clone();
        right.apply(&b).expect("b applies");
        let a_over_b = rebase(&doc, &a, &b, true);
        for x in &a_over_b {
            right.apply(x).map_err(|e| TestCaseError::fail(format!("a over b: {x:?}: {e}\na {a:?}\nb {b:?}\n{doc:?}")))?;
        }

        prop_assert_eq!(&left, &right, "a {:?}\nb {:?}\nb over a {:?}\na over b {:?}\nfrom\n{:?}", a, b, b_over_a, a_over_b, doc);
    }

    /// M1's operations, on any document, meet by the rules alone: neither
    /// is ever dropped for the other.
    #[test]
    fn m1s_operations_never_conflict(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let doc = document(c, &mut ids);
        let a = text_op(&doc, &mut ids, c);
        let b = text_op(&doc, &mut ids, c);
        prop_assert!(!conflict(&doc, &a, &b), "a {:?}\nb {:?}\nfrom\n{:?}", a, b, doc);
    }

    /// Only deletions and moves of blocks ever conflict: two deletions
    /// that together would leave the story no paragraph, and moves that
    /// together would put a block inside itself, or swap two blocks.
    /// Everything else meets by the rules.
    #[test]
    fn only_deletions_and_moves_conflict(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let doc = document(c, &mut ids);
        let a = op(&doc, &mut ids, c);
        let b = op(&doc, &mut ids, c);
        if !conflict(&doc, &a, &b) {
            return Ok(());
        }
        let why = format!("a {a:?}\nb {b:?}\nfrom\n{doc:?}");
        match (&a, &b) {
            (Op::DeleteBlock { block: x }, Op::DeleteBlock { block: y }) => {
                let gone: std::collections::BTreeSet<ObjectId> =
                    doc.subtree(*x).into_iter().chain(doc.subtree(*y)).collect();
                prop_assert!(doc.paragraphs().iter().all(|p| gone.contains(p)), "{}", why);
            }
            (Op::MoveBlock { .. }, Op::MoveBlock { .. }) => {}
            // Bases that together would loop, and a base on, or a style
            // based on, one deleted meanwhile.
            (Op::SetBase { .. }, Op::SetBase { .. })
            | (Op::SetBase { .. } | Op::InsertStyle { .. }, Op::DeleteStyle { .. })
            | (Op::DeleteStyle { .. }, Op::SetBase { .. } | Op::InsertStyle { .. }) => {}
            _ => prop_assert!(false, "{}", why),
        }
    }

    /// A note's mark deleted, by deleting text or the note, takes with it
    /// every edit made meanwhile inside the note, and the two orders meet.
    #[test]
    fn a_deleted_mark_takes_the_edits_in_its_note(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let mut doc = document(c, &mut ids);
        let insert = loop {
            if let op @ Op::InsertNote { .. } = note_op(&doc, &mut ids, c) {
                break op;
            }
        };
        doc.apply(&insert).expect("it applies");
        let Op::InsertNote { paragraph, objects, .. } = &insert else { unreachable!() };
        let note = objects[0].0;
        let (_, at) = doc.mark(note).expect("its mark");
        let a = if c.below(2) == 0 {
            Op::DeleteNote { note }
        } else {
            let start = at.saturating_sub(c.below(2));
            let end = (at + 1 + c.below(2)).min(len(&doc, *paragraph));
            Op::DeleteText { paragraph: *paragraph, offset: start, len: end - start }
        };
        // An edit inside the note: text in one of its paragraphs, or a
        // block put in it, or deleted from it.
        let inside: Vec<ObjectId> = doc.subtree(note).into_iter().filter(|&id| doc.paragraph(id).is_some()).collect();
        let b = match (c.below(3), c.pick(&inside)) {
            (0, Some(p)) => Op::InsertText { paragraph: p, offset: 0, text: "x".into(), runs: vec![Run::new(1, Props::new())] },
            (1, Some(p)) if doc.children(note).len() > 1 => Op::DeleteBlock { block: p },
            _ => {
                let (_, objects) = block(c, &mut ids, note, Holds::Flow, 1, false);
                Op::InsertBlock { parent: note, after: None, objects }
            }
        };
        prop_assert!(doc.clone().apply(&b).is_ok(), "{:?}", b);
        prop_assert!(rebase(&doc, &b, &a, false).is_empty(), "b over a is dropped");
        for (x, y) in [(&a, &b), (&b, &a)] {
            prop_assert!(!conflict(&doc, x, y));
        }
        let mut left = doc.clone();
        left.apply(&a).unwrap();
        left.apply_all(&rebase(&doc, &b, &a, false)).unwrap();
        let mut right = doc.clone();
        right.apply(&b).unwrap();
        right.apply_all(&rebase(&doc, &a, &b, true)).unwrap();
        prop_assert_eq!(&left, &right);
        prop_assert!(left.object(note).is_none());
    }

    /// Notes and text meet by the rules alone: an operation on notes and
    /// another on notes or text, M1's, are never dropped for each other.
    #[test]
    fn notes_and_text_never_conflict(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let doc = document(c, &mut ids);
        let a = note_op(&doc, &mut ids, c);
        let b = if c.below(2) == 0 { note_op(&doc, &mut ids, c) } else { text_op(&doc, &mut ids, c) };
        for (x, y) in [(&a, &b), (&b, &a)] {
            prop_assert!(!conflict(&doc, x, y), "a {:?}\nb {:?}\nfrom\n{:?}", x, y, doc);
        }
    }

    /// Deleting text takes the notes whose marks are in it, with
    /// everything in them, and leaves every other note as it was; its
    /// inverse brings them back exactly.
    #[test]
    fn deleting_text_takes_the_notes_its_marks_name(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let mut doc = document(c, &mut ids);
        for _ in 0..1 + c.below(3) {
            let op = note_op(&doc, &mut ids, c);
            doc.apply(&op).expect("a generated operation applies");
        }
        let marked: Vec<ObjectId> = every_paragraph(&doc)
            .into_iter()
            .filter(|&p| doc.paragraph(p).is_some_and(|p| p.has_marks()))
            .collect();
        let Some(paragraph) = c.pick(&marked) else {
            return Ok(());
        };
        let n = len(&doc, paragraph);
        let offset = c.offset(n - 1);
        let delete = Op::DeleteText { paragraph, offset, len: 1 + c.below(n - offset) };
        let before = doc.clone();
        let inverse = doc.apply(&delete).expect("it applies");
        for note in notes(&before) {
            let (p, at) = before.mark(note).expect("a mark");
            let gone = p == paragraph && at >= offset && at < offset + (len(&before, p) - len(&doc, p));
            if gone {
                prop_assert!(before.subtree(note).iter().all(|&id| doc.object(id).is_none()), "{} went whole", note);
            } else {
                prop_assert_eq!(
                    before.subtree(note).iter().map(|&id| before.object(id)).collect::<Vec<_>>(),
                    doc.subtree(note).iter().map(|&id| doc.object(id)).collect::<Vec<_>>(),
                    "{} stays as it was", note
                );
            }
        }
        prop_assert!(Document::from_snapshot(doc.to_snapshot()).is_ok());
        doc.apply_all(&inverse).expect("the inverse applies");
        prop_assert_eq!(doc, before);
    }

    /// Whatever edits are made, every note is held by the paragraph whose
    /// mark names it, and the document reads back from its snapshot.
    #[test]
    fn notes_stay_with_their_marks(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let mut doc = document(c, &mut ids);
        for _ in 0..1 + c.below(12) {
            let op = op(&doc, &mut ids, c);
            doc.apply(&op).expect("a generated operation applies");
            for note in notes(&doc) {
                let (p, _) = doc.mark(note).expect("a note has its mark");
                prop_assert_eq!(doc.parent(note), Some(p));
                prop_assert!(doc.note_of(p).is_none(), "{} is in a note", note);
            }
            prop_assert!(Document::from_snapshot(doc.to_snapshot()).is_ok(), "after {:?}", op);
        }
    }

    /// Whatever bases are set, valid or not, one after another, no style
    /// is ever based on itself, a refused one changes nothing, and the
    /// document always reads back from its snapshot.
    #[test]
    fn bases_never_loop(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let mut doc = styled(c);
        for _ in 0..24 {
            let op = style_op_candidate(&doc, &mut ids, c);
            let before = doc.clone();
            if doc.apply(&op).is_err() {
                prop_assert_eq!(&doc, &before, "a refused {:?} changed nothing", op);
            }
            prop_assert!(chains_end(&doc), "after {:?}\n{:?}", op, doc);
        }
        prop_assert!(Document::from_snapshot(doc.to_snapshot()).is_ok());
    }

    /// Two concurrent operations on styles, each valid alone, never make
    /// a style based on itself together, in either order.
    #[test]
    fn concurrent_bases_never_loop(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let doc = styled(c);
        let a = style_op(&doc, &mut ids, c);
        let b = style_op(&doc, &mut ids, c);
        for (first, second) in [(&a, &b), (&b, &a)] {
            let mut d = doc.clone();
            d.apply(first).expect("the first applies");
            d.apply_all(&rebase(&doc, second, first, false)).expect("the second over it applies");
            prop_assert!(chains_end(&d), "a {:?}\nb {:?}\n{:?}", a, b, d);
            prop_assert!(Document::from_snapshot(d.to_snapshot()).is_ok());
        }
    }

    #[test]
    fn snapshots_never_change(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let mut doc = document(c, &mut ids);
        let snapshot = doc.clone();
        let dump = snapshot.dump();
        for _ in 0..1 + c.below(8) {
            let op = op(&doc, &mut ids, c);
            doc.apply(&op).expect("a generated operation applies");
        }
        prop_assert_eq!(snapshot.dump(), dump);
    }

    #[test]
    fn documents_survive_storing_as_snapshots(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let mut doc = document(c, &mut ids);
        for _ in 0..c.below(6) {
            let op = op(&doc, &mut ids, c);
            doc.apply(&op).expect("a generated operation applies");
        }
        let text = ron::to_string(&doc.to_snapshot()).expect("a snapshot serializes");
        let back: Snapshot = ron::from_str(&text).expect("and reads back");
        let restored = Document::from_snapshot(back).expect("a snapshot of a document is valid");
        prop_assert_eq!(restored.dump(), doc.dump());
        prop_assert_eq!(&restored, &doc);
        prop_assert_eq!(restored.paragraphs(), doc.paragraphs());
        // IDs given out after it don't collide with the stored ones.
        let mut again = restored.clone();
        let mut original = doc.clone();
        prop_assert_eq!(again.new_id(), original.new_id());
    }

    #[test]
    fn transactions_are_all_or_nothing_and_undo_exactly(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let original = document(c, &mut ids);
        let mut doc = original.clone();
        let mut history = History::new();
        let mut states = vec![doc.clone()];
        for _ in 0..1 + c.below(5) {
            let mut scratch = doc.clone();
            let mut ops = Vec::new();
            for _ in 0..1 + c.below(4) {
                let op = op(&scratch, &mut ids, c);
                scratch.apply(&op).expect("a generated operation applies");
                ops.push(op);
            }
            // A transaction ending in an impossible operation changes nothing.
            let mut bad = ops.clone();
            bad.push(Op::DeleteText { paragraph: ObjectId(u64::MAX), offset: 0, len: 1 });
            let before = doc.clone();
            prop_assert!(doc.transact("Bad", bad).is_err());
            prop_assert_eq!(&doc, &before);

            history.push(doc.transact("Edit", ops).expect("generated operations apply"));
            prop_assert_eq!(&doc, &scratch);
            states.push(doc.clone());
        }
        for state in states.iter().rev().skip(1) {
            prop_assert_eq!(history.undo(&mut doc).unwrap().map(|t| t.name.as_str()), Some("Edit"));
            prop_assert_eq!(&doc, state);
        }
        prop_assert!(history.undo(&mut doc).unwrap().is_none());
        for state in states.iter().skip(1) {
            history.redo(&mut doc).unwrap();
            prop_assert_eq!(&doc, state);
        }
        prop_assert!(history.redo(&mut doc).unwrap().is_none());
    }

    #[test]
    fn operations_survive_serialization(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let doc = document(c, &mut ids);
        let op = op(&doc, &mut ids, c);
        let text = ron::to_string(&op).unwrap();
        prop_assert_eq!(ron::from_str::<Op>(&text).unwrap(), op);
    }

    /// IDs are never reused: whatever a document goes through, edits and
    /// their undoing, and storing as a snapshot, an ID it gives out is
    /// none it ever held, deleted ones included.
    #[test]
    fn new_ids_are_never_ones_the_document_held(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let mut doc = document(c, &mut ids);
        let mut held = BTreeSet::new();
        let note = |doc: &Document, held: &mut BTreeSet<ObjectId>| {
            held.extend(doc.to_snapshot().objects.into_iter().map(|(id, _)| id));
        };
        note(&doc, &mut held);
        let mut inverses = Vec::new();
        for _ in 0..1 + c.below(8) {
            let op = op(&doc, &mut ids, c);
            inverses.push(doc.apply(&op).expect("a generated operation applies"));
            note(&doc, &mut held);
        }
        for inverse in inverses.iter().rev().take(c.below(8) as usize) {
            doc.apply_all(inverse).expect("an inverse applies");
            note(&doc, &mut held);
        }
        let mut stored = Document::from_snapshot(doc.to_snapshot()).expect("it holds together");
        for doc in [&mut doc, &mut stored] {
            for _ in 0..4 {
                let id = doc.new_id();
                prop_assert!(!held.contains(&id), "{} was held", id);
            }
        }
    }

    /// What a document says changed since an earlier version of it covers
    /// every object that differs, as the Markdown writer relies on to find
    /// what was edited; nothing changed since itself.
    #[test]
    fn changes_since_cover_every_difference(values in choices()) {
        let c = &mut Choices { values: &values, at: 0 };
        let mut ids = 1000;
        let before = document(c, &mut ids);
        let mut doc = before.clone();
        for _ in 0..1 + c.below(8) {
            let op = op(&doc, &mut ids, c);
            doc.apply(&op).expect("a generated operation applies");
        }
        let changed: BTreeSet<ObjectId> = doc.changed_since(&before).into_iter().collect();
        let old: BTreeMap<ObjectId, Object> = before.to_snapshot().objects.into_iter().collect();
        let new: BTreeMap<ObjectId, Object> = doc.to_snapshot().objects.into_iter().collect();
        for id in old.keys().chain(new.keys()) {
            if old.get(id) != new.get(id) {
                prop_assert!(changed.contains(id), "{} differs", id);
            }
        }
        prop_assert!(before.changed_since(&before).is_empty());
    }
}

/// Documents and what changes them go between threads, as layout, saving
/// and drawing take snapshots to workers (docs/ARCHITECTURE.md, section
/// 5); the compiler checks it.
#[test]
fn documents_go_between_threads() {
    fn shared<T: Send + Sync + 'static>() {}
    shared::<Document>();
    shared::<Snapshot>();
    shared::<Op>();
    shared::<doc::Transaction>();
    shared::<History>();
}

#[test]
fn a_new_document_is_one_empty_paragraph() {
    let doc = Document::new();
    assert_eq!(doc.paragraphs().len(), 1);
    assert!(doc.paragraph(doc.paragraphs()[0]).unwrap().is_empty());
}

#[test]
fn invalid_operations_are_refused_and_change_nothing() {
    let mut doc = Document::new();
    let p = doc.paragraphs()[0];
    let before = doc.clone();
    for op in [
        Op::DeleteText {
            paragraph: p,
            offset: 0,
            len: 1,
        },
        Op::InsertText {
            paragraph: p,
            offset: 1,
            text: "x".into(),
            runs: vec![Run::new(1, Props::new())],
        },
        Op::InsertText {
            paragraph: p,
            offset: 0,
            text: "xy".into(),
            runs: vec![Run::new(1, Props::new())],
        },
        Op::JoinParagraphs {
            paragraph: p,
            offset: 0,
            next: ObjectId(99),
        },
        Op::SplitParagraph {
            paragraph: p,
            offset: 0,
            new: p,
            new_props: Props::new(),
        },
        Op::SetParaProp {
            paragraph: ObjectId(99),
            key: "style".into(),
            value: None,
        },
    ] {
        assert!(doc.apply(&op).is_err(), "{op:?}");
        assert_eq!(doc, before);
    }
}

/// The tie rules rebasing documents (`doc::rebase`'s module comment), which
/// convergence alone can't tell from their mirror images.
mod ties {
    use super::*;

    fn plain(text: &str) -> Vec<Run> {
        vec![Run::new(text.chars().count() as u32, Props::new())]
    }

    fn insert(p: ObjectId, offset: u32, text: &str) -> Op {
        Op::InsertText {
            paragraph: p,
            offset,
            text: text.into(),
            runs: plain(text),
        }
    }

    /// "hello" in one paragraph.
    fn hello() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let p = doc.paragraphs()[0];
        doc.apply(&insert(p, 0, "hello")).unwrap();
        (doc, p)
    }

    /// `first` then `second` rebased over it.
    fn both(doc: &Document, first: &Op, second: &Op) -> Document {
        let mut d = doc.clone();
        d.apply(first).unwrap();
        d.apply_all(&rebase(doc, second, first, false)).unwrap();
        d
    }

    fn texts(doc: &Document) -> Vec<String> {
        doc.paragraphs()
            .iter()
            .map(|p| doc.paragraph(*p).unwrap().text.clone())
            .collect()
    }

    #[test]
    fn inserts_at_one_offset_put_the_first_text_first() {
        let (doc, p) = hello();
        let d = both(&doc, &insert(p, 2, "AB"), &insert(p, 2, "xy"));
        assert_eq!(texts(&d), ["heABxyllo"]);
    }

    #[test]
    fn an_insert_at_a_split_point_ends_the_first_paragraph() {
        let (doc, p) = hello();
        let split = Op::SplitParagraph {
            paragraph: p,
            offset: 2,
            new: ObjectId(50),
            new_props: Props::new(),
        };
        assert_eq!(
            texts(&both(&doc, &split, &insert(p, 2, "XY"))),
            ["heXY", "llo"]
        );
        assert_eq!(
            texts(&both(&doc, &insert(p, 2, "XY"), &split)),
            ["heXY", "llo"]
        );
    }

    #[test]
    fn a_deletion_leaves_text_inserted_where_it_starts_or_inside_it() {
        let (doc, p) = hello();
        let delete = Op::DeleteText {
            paragraph: p,
            offset: 1,
            len: 3,
        };
        assert_eq!(texts(&both(&doc, &insert(p, 1, "XY"), &delete)), ["hXYo"]);
        assert_eq!(texts(&both(&doc, &insert(p, 2, "XY"), &delete)), ["hXYo"]);
        assert_eq!(texts(&both(&doc, &insert(p, 4, "XY"), &delete)), ["hXYo"]);
    }

    /// A note of one paragraph saying `text`, its mark at `offset` in `p`,
    /// the note `id` and its paragraph the next ID.
    fn note(p: ObjectId, offset: u32, id: u64, text: &str) -> Op {
        let n = ObjectId(id);
        Op::InsertNote {
            paragraph: p,
            offset,
            props: Props::new(),
            objects: vec![
                (
                    n,
                    Object::Block(Block {
                        kind: Kind::Note,
                        parent: p,
                        children: vec![ObjectId(id + 1)],
                        props: Props::new(),
                    }),
                ),
                (
                    ObjectId(id + 1),
                    Object::Paragraph(Paragraph {
                        parent: n,
                        text: text.into(),
                        runs: plain(text),
                        props: Props::new(),
                    }),
                ),
            ],
        }
    }

    /// A note's mark inserted inside a stretch deleted meanwhile stays, as
    /// text would, with its note.
    #[test]
    fn a_mark_inserted_inside_a_deletion_stays() {
        let (doc, p) = hello();
        let delete = Op::DeleteText {
            paragraph: p,
            offset: 1,
            len: 3,
        };
        let insert = note(p, 2, 50, "A note.");
        for d in [both(&doc, &insert, &delete), both(&doc, &delete, &insert)] {
            assert_eq!(texts(&d), ["h\u{fffc}o"]);
            assert_eq!(d.mark(ObjectId(50)), Some((p, 1)));
            assert_eq!(d.paragraph(ObjectId(51)).unwrap().text, "A note.");
        }
    }

    /// A mark deleted twice, by deleting text and its note, goes once,
    /// with its note, and the rest of the text with it.
    #[test]
    fn a_mark_deleted_twice_goes_once() {
        let (mut doc, p) = hello();
        doc.apply(&note(p, 2, 50, "A note.")).unwrap();
        let text = Op::DeleteText {
            paragraph: p,
            offset: 1,
            len: 3,
        };
        let gone = Op::DeleteNote { note: ObjectId(50) };
        for d in [both(&doc, &text, &gone), both(&doc, &gone, &text)] {
            assert_eq!(texts(&d), ["hlo"]);
            assert!(d.object(ObjectId(50)).is_none() && d.object(ObjectId(51)).is_none());
        }
    }

    /// An edit inside a note whose mark is deleted meanwhile goes with it.
    #[test]
    fn a_deleted_mark_takes_the_edits_in_its_note() {
        let (mut doc, p) = hello();
        doc.apply(&note(p, 2, 50, "A note.")).unwrap();
        let typed = insert(ObjectId(51), 0, "Still ");
        let text = Op::DeleteText {
            paragraph: p,
            offset: 2,
            len: 1,
        };
        for d in [both(&doc, &text, &typed), both(&doc, &typed, &text)] {
            assert_eq!(texts(&d), ["hello"]);
            assert!(d.object(ObjectId(51)).is_none());
        }
        // Its inverse brings the note back as it was.
        let mut d = doc.clone();
        let inverse = d.apply(&text).unwrap();
        d.apply_all(&inverse).unwrap();
        assert_eq!(d, doc);
    }

    #[test]
    fn splits_at_one_offset_put_the_first_new_paragraph_first_and_empty() {
        let (doc, p) = hello();
        let one = Op::SplitParagraph {
            paragraph: p,
            offset: 2,
            new: ObjectId(50),
            new_props: Props::new(),
        };
        let two = Op::SplitParagraph {
            paragraph: p,
            offset: 2,
            new: ObjectId(51),
            new_props: Props::new(),
        };
        let d = both(&doc, &one, &two);
        assert_eq!(d.paragraphs(), [p, ObjectId(50), ObjectId(51)]);
        assert_eq!(texts(&d), ["he", "", "llo"]);
    }

    #[test]
    fn the_later_of_two_settings_wins_where_they_overlap() {
        let (doc, p) = hello();
        let set = |offset, len, size| Op::SetCharProp {
            paragraph: p,
            offset,
            len,
            key: "size".into(),
            value: Some(Value::Int(size)),
        };
        let d = both(&doc, &set(0, 3, 10), &set(2, 3, 20));
        let sizes: Vec<_> = d
            .paragraph(p)
            .unwrap()
            .runs
            .iter()
            .map(|r| (r.len, r.props.get("size").cloned()))
            .collect();
        assert_eq!(
            sizes,
            [(2, Some(Value::Int(10))), (3, Some(Value::Int(20)))]
        );
        let para = |v: &str| Op::SetParaProp {
            paragraph: p,
            key: "style".into(),
            value: Some(Value::Text(v.into())),
        };
        let d = both(&doc, &para("Body"), &para("Quote"));
        assert_eq!(
            d.paragraph(p).unwrap().props.get("style"),
            Some(&Value::Text("Quote".into()))
        );
    }
}

mod snapshots {
    use std::sync::Arc;

    use doc::{Document, Object, ObjectId, Op, Props, Run, Snapshot, SnapshotError};

    fn two_paragraphs() -> Snapshot {
        let mut doc = Document::new();
        let first = doc.paragraphs()[0];
        doc.apply(&Op::InsertText {
            paragraph: first,
            offset: 0,
            text: "ab".to_string(),
            runs: vec![Run::new(2, Props::new())],
        })
        .unwrap();
        let new = doc.new_id();
        doc.apply(&Op::SplitParagraph {
            paragraph: first,
            offset: 1,
            new,
            new_props: Props::new(),
        })
        .unwrap();
        doc.to_snapshot()
    }

    fn paragraph_mut(s: &mut Snapshot, id: ObjectId) -> &mut doc::Paragraph {
        match &mut s.objects.iter_mut().find(|(i, _)| *i == id).unwrap().1 {
            Object::Paragraph(p) => p,
            _ => panic!("a paragraph"),
        }
    }

    #[test]
    fn broken_snapshots_are_refused() {
        let good = two_paragraphs();
        assert!(Document::from_snapshot(good.clone()).is_ok());
        let (root, p1, p2) = (good.root, good.objects[1].0, good.objects[2].0);

        let mut s = good.clone();
        s.objects.push(s.objects[1].clone());
        assert_eq!(
            Document::from_snapshot(s),
            Err(SnapshotError::Duplicate(p1))
        );

        let mut s = good.clone();
        s.next_id = p2.0;
        assert_eq!(
            Document::from_snapshot(s),
            Err(SnapshotError::IdTooHigh(p2))
        );

        let mut s = good.clone();
        s.root = p1;
        assert_eq!(
            Document::from_snapshot(s),
            Err(SnapshotError::RootNotAStory(p1))
        );

        let mut s = good.clone();
        s.objects[0].1 = Object::Story(doc::Story { blocks: vec![] });
        assert_eq!(
            Document::from_snapshot(s),
            Err(SnapshotError::EmptyStory(root))
        );

        let mut s = good.clone();
        s.objects[0].1 = Object::Story(doc::Story {
            blocks: vec![p1, ObjectId(99)],
        });
        assert_eq!(
            Document::from_snapshot(s),
            Err(SnapshotError::NotItsParagraph {
                story: root,
                paragraph: ObjectId(99)
            })
        );

        let mut s = good.clone();
        s.objects[0].1 = Object::Story(doc::Story {
            blocks: vec![p1, p1],
        });
        assert_eq!(Document::from_snapshot(s), Err(SnapshotError::Stray(p1)));

        let mut s = good.clone();
        s.objects[0].1 = Object::Story(doc::Story { blocks: vec![p1] });
        assert_eq!(Document::from_snapshot(s), Err(SnapshotError::Stray(p2)));

        let mut s = good.clone();
        paragraph_mut(&mut s, p1).text.push('x');
        assert_eq!(
            Document::from_snapshot(s),
            Err(SnapshotError::RunsMismatch(p1))
        );
    }

    #[test]
    fn runs_read_back_normalized() {
        let mut s = two_paragraphs();
        let p1 = s.objects[1].0;
        let p = paragraph_mut(&mut s, p1);
        p.text = "xyz".to_string();
        p.runs = vec![
            Run::new(1, Props::new()),
            Run::new(0, Props::new()),
            Run::new(2, Props::new()),
        ];
        let doc = Document::from_snapshot(s).unwrap();
        assert_eq!(
            doc.paragraph(p1).unwrap().runs,
            vec![Run {
                len: 3,
                props: Arc::new(Props::new())
            }]
        );
    }

    #[test]
    fn a_continued_transaction_undoes_with_the_one_before() {
        let mut doc = Document::new();
        let p = doc.paragraphs()[0];
        let mut history = doc::History::new();
        let typed = |doc: &mut Document, offset: u32, text: &str| {
            doc.transact(
                "Typing",
                vec![Op::InsertText {
                    paragraph: p,
                    offset,
                    text: text.to_string(),
                    runs: vec![Run::new(text.chars().count() as u32, Props::new())],
                }],
            )
            .unwrap()
        };
        let empty = doc.clone();
        assert!(!history.continue_last(typed(&mut doc.clone(), 0, "x")));
        let t = typed(&mut doc, 0, "a");
        history.push(t);
        let t = typed(&mut doc, 1, "b");
        assert!(history.continue_last(t));
        let t = typed(&mut doc, 2, "c");
        assert!(history.continue_last(t));
        assert_eq!(doc.paragraph(p).unwrap().text, "abc");
        let undone = history.undo(&mut doc).unwrap().unwrap().name.clone();
        assert_eq!(undone, "Typing");
        assert_eq!(doc, empty);
        assert!(history.undo(&mut doc).unwrap().is_none());
        history.redo(&mut doc).unwrap();
        assert_eq!(doc.paragraph(p).unwrap().text, "abc");
    }

    #[test]
    fn history_rebuilds_from_a_record_without_applying() {
        let mut history = doc::History::new();
        let t = |name: &str| doc::Transaction {
            name: name.to_string(),
            ops: vec![],
            inverse: vec![],
        };
        history.push(t("Typing"));
        history.push(t("Bold"));
        assert!(history.replay_undo());
        assert_eq!(
            (history.undo_name(), history.redo_name()),
            (Some("Typing"), Some("Bold"))
        );
        assert!(history.replay_redo());
        assert_eq!(
            (history.undo_name(), history.redo_name()),
            (Some("Bold"), None)
        );
        assert!(!history.replay_redo());
    }
}
