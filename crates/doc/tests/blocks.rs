//! The block tree (docs/ROADMAP.md, M2 stage 2): what operations on blocks
//! refuse, how snapshots of trees are checked, that no depth of nesting
//! exhausts the stack, and the tie rules of
//! rebasing blocks (`doc::rebase`'s module comment), which convergence
//! alone can't tell from their mirror images.

use doc::{
    Block, Document, Error, Kind, Object, ObjectId, Op, Paragraph, Props, Run, SnapshotError,
    Value, conflict, rebase,
};

fn para(parent: ObjectId, text: &str) -> Object {
    let n = text.chars().count() as u32;
    Object::Paragraph(Paragraph {
        parent,
        text: text.to_string(),
        runs: if n == 0 {
            Vec::new()
        } else {
            vec![Run::new(n, Props::new())]
        },
        props: Props::new(),
    })
}

fn container(kind: Kind, parent: ObjectId, children: &[u64]) -> Object {
    Object::Block(Block {
        kind,
        parent,
        children: children.iter().map(|&c| ObjectId(c)).collect(),
        props: Props::new(),
    })
}

/// A paragraph inserted after `after` in `parent`.
fn insert_para(parent: ObjectId, after: Option<ObjectId>, id: u64, text: &str) -> Op {
    Op::InsertBlock {
        parent,
        after,
        objects: vec![(ObjectId(id), para(parent, text))],
    }
}

/// A list of one item per text, inserted after `after` in `parent`, with
/// IDs from `id` on: the list, then each item and its paragraph.
fn insert_list(parent: ObjectId, after: Option<ObjectId>, id: u64, texts: &[&str]) -> Op {
    let list = ObjectId(id);
    let items: Vec<u64> = (0..texts.len() as u64).map(|i| id + 1 + 2 * i).collect();
    let mut objects = vec![(list, container(Kind::List, parent, &items))];
    for (i, text) in texts.iter().enumerate() {
        let item = ObjectId(items[i]);
        objects.push((item, container(Kind::Item, list, &[items[i] + 1])));
        objects.push((ObjectId(items[i] + 1), para(item, text)));
    }
    Op::InsertBlock {
        parent,
        after,
        objects,
    }
}

fn texts(doc: &Document) -> Vec<String> {
    doc.paragraphs()
        .iter()
        .map(|p| doc.paragraph(*p).unwrap().text.clone())
        .collect()
}

/// "one", "two", "three" in the story, as #1, #10 and #11.
fn three() -> Document {
    let mut doc = Document::new();
    let root = doc.root();
    let first = doc.paragraphs()[0];
    doc.apply(&Op::InsertText {
        paragraph: first,
        offset: 0,
        text: "one".into(),
        runs: vec![Run::new(3, Props::new())],
    })
    .unwrap();
    doc.apply(&insert_para(root, Some(first), 10, "two"))
        .unwrap();
    doc.apply(&insert_para(root, Some(ObjectId(10)), 11, "three"))
        .unwrap();
    doc
}

/// `first` then `second` rebased over it, both made on `doc`.
fn both(doc: &Document, first: &Op, second: &Op) -> Document {
    let mut d = doc.clone();
    d.apply(first).unwrap();
    d.apply_all(&rebase(doc, second, first, false)).unwrap();
    // The other order agrees.
    let mut e = doc.clone();
    e.apply(second).unwrap();
    e.apply_all(&rebase(doc, first, second, true)).unwrap();
    assert_eq!(d, e, "both orders meet");
    d
}

/// A note of one paragraph saying `text`, its mark at `offset` in
/// `paragraph`: the note `id`, its paragraph `id + 1`.
fn insert_note(paragraph: ObjectId, offset: u32, id: u64, text: &str) -> Op {
    let note = ObjectId(id);
    Op::InsertNote {
        paragraph,
        offset,
        props: Props::new(),
        objects: vec![
            (note, container(Kind::Note, paragraph, &[id + 1])),
            (ObjectId(id + 1), para(note, text)),
        ],
    }
}

/// A note is a block its paragraph holds, named by a mark in its text
/// (review 65vs1375): inserted and deleted with its mark, carried by
/// splits and joins, taken by deleting the text its mark is in, and never
/// otherwise made, moved or deleted as a block; all of it undone exactly.
#[test]
fn a_note_lives_and_dies_with_its_mark() {
    let mut doc = three();
    let (one, two) = (ObjectId(1), ObjectId(10));
    let before = doc.clone();
    let inverse = doc.apply(&insert_note(one, 2, 50, "A note.")).unwrap();
    assert_eq!(texts(&doc), ["on\u{fffc}e", "two", "three"]);
    assert_eq!(doc.notes(one), [ObjectId(50)]);
    assert_eq!(doc.mark(ObjectId(50)), Some((one, 2)));
    assert_eq!(doc.parent(ObjectId(50)), Some(one));
    assert_eq!(doc.note_of(ObjectId(51)), Some(ObjectId(50)));
    assert_eq!(doc.subtree(one), [one, ObjectId(50), ObjectId(51)]);
    assert!(doc.dump().contains("#50 note in #1 [#51] {}"));
    // Its paragraph isn't the story's, in reading order.
    assert_eq!(doc.paragraphs(), [one, two, ObjectId(11)]);
    let with = doc.clone();
    doc.apply_all(&inverse).unwrap();
    assert_eq!(doc, before);
    doc = with.clone();

    // A split carries it to the paragraph its mark goes to, and the join
    // back.
    let split = Op::SplitParagraph {
        paragraph: one,
        offset: 1,
        new: ObjectId(60),
        new_props: Props::new(),
    };
    let undo = doc.apply(&split).unwrap();
    assert_eq!(doc.mark(ObjectId(50)), Some((ObjectId(60), 1)));
    assert_eq!(doc.parent(ObjectId(50)), Some(ObjectId(60)));
    doc.apply_all(&undo).unwrap();
    assert_eq!(doc, with);
    // A join carries the next paragraph's notes to the one it joins.
    doc.apply(&insert_note(two, 3, 70, "Another.")).unwrap();
    let two_notes = doc.clone();
    let undo = doc
        .apply(&Op::JoinParagraphs {
            paragraph: one,
            offset: 4,
            next: two,
        })
        .unwrap();
    assert_eq!(doc.notes(one), [ObjectId(50), ObjectId(70)]);
    assert_eq!(doc.mark(ObjectId(70)), Some((one, 7)));
    doc.apply_all(&undo).unwrap();
    assert_eq!(doc, two_notes);

    // Deleting text takes the notes its marks name, and undoing brings
    // them back, the text around them as it was.
    doc.apply(&Op::SetCharProp {
        paragraph: one,
        offset: 0,
        len: 4,
        key: "bold".into(),
        value: Some(Value::Bool(true)),
    })
    .unwrap();
    let bold = doc.clone();
    let undo = doc
        .apply(&Op::DeleteText {
            paragraph: one,
            offset: 1,
            len: 3,
        })
        .unwrap();
    assert_eq!(texts(&doc), ["o", "two\u{fffc}", "three"]);
    assert!(doc.object(ObjectId(50)).is_none() && doc.object(ObjectId(51)).is_none());
    assert!(matches!(
        undo.as_slice(),
        [
            Op::InsertText { .. },
            Op::InsertNote { .. },
            Op::InsertText { .. }
        ]
    ));
    doc.apply_all(&undo).unwrap();
    assert_eq!(doc, bold);

    // Deleting a paragraph takes its notes; deleting the note alone takes
    // its mark; both undo.
    let undo = doc.apply(&Op::DeleteBlock { block: two }).unwrap();
    assert!(doc.object(ObjectId(70)).is_none() && doc.object(ObjectId(71)).is_none());
    doc.apply_all(&undo).unwrap();
    assert_eq!(doc, bold);
    let undo = doc.apply(&Op::DeleteNote { note: ObjectId(50) }).unwrap();
    assert_eq!(texts(&doc), ["one", "two\u{fffc}", "three"]);
    assert!(doc.object(ObjectId(51)).is_none());
    doc.apply_all(&undo).unwrap();
    assert_eq!(doc, bold);
}

/// What would make a mark without its note, a note without its mark, or a
/// note in a note, is refused, and changes nothing.
#[test]
fn notes_are_refused_where_they_cant_be() {
    let mut doc = three();
    let (one, two) = (ObjectId(1), ObjectId(10));
    doc.apply(&insert_note(one, 2, 50, "A note.")).unwrap();
    let before = doc.clone();
    let mark = Props::from([("note".to_string(), Value::Ref(ObjectId(50)))]);
    for (op, error) in [
        // A mark typed, or set, without its note.
        (
            Op::InsertText {
                paragraph: two,
                offset: 0,
                text: "\u{fffc}".into(),
                runs: vec![Run::new(1, mark.clone())],
            },
            Error::Mark(two),
        ),
        (
            Op::SetCharProp {
                paragraph: two,
                offset: 0,
                len: 1,
                key: "note".into(),
                value: Some(Value::Ref(ObjectId(50))),
            },
            Error::Mark(two),
        ),
        (
            Op::SetCharProp {
                paragraph: one,
                offset: 2,
                len: 1,
                key: "note".into(),
                value: None,
            },
            Error::Mark(one),
        ),
        // A note deleted or moved as a block.
        (
            Op::DeleteBlock {
                block: ObjectId(50),
            },
            Error::Note(ObjectId(50)),
        ),
        (
            Op::MoveBlock {
                block: ObjectId(50),
                parent: doc.root(),
                after: None,
            },
            Error::WrongKind {
                parent: doc.root(),
                child: ObjectId(50),
            },
        ),
        // A block moved into a note, or out of one.
        (
            Op::MoveBlock {
                block: two,
                parent: ObjectId(50),
                after: None,
            },
            Error::AcrossNote {
                block: two,
                parent: ObjectId(50),
            },
        ),
        (
            Op::MoveBlock {
                block: ObjectId(51),
                parent: doc.root(),
                after: None,
            },
            Error::AcrossNote {
                block: ObjectId(51),
                parent: doc.root(),
            },
        ),
        // A note in a note, by its mark or in a block put in one.
        (
            insert_note(ObjectId(51), 0, 80, "Inner."),
            Error::NoteInNote(ObjectId(51)),
        ),
        (
            Op::InsertBlock {
                parent: ObjectId(50),
                after: None,
                objects: vec![
                    (
                        ObjectId(80),
                        Object::Paragraph(Paragraph {
                            parent: ObjectId(50),
                            text: "\u{fffc}".into(),
                            runs: vec![Run::new(
                                1,
                                Props::from([("note".to_string(), Value::Ref(ObjectId(81)))]),
                            )],
                            props: Props::new(),
                        }),
                    ),
                    (ObjectId(81), container(Kind::Note, ObjectId(80), &[82])),
                    (ObjectId(82), para(ObjectId(81), "Inner.")),
                ],
            },
            Error::NoteInNote(ObjectId(80)),
        ),
        // A note put as a block, rather than with its mark.
        (
            Op::InsertBlock {
                parent: doc.root(),
                after: None,
                objects: vec![(ObjectId(80), container(Kind::Note, doc.root(), &[]))],
            },
            Error::WrongKind {
                parent: doc.root(),
                child: ObjectId(80),
            },
        ),
        // A paragraph inserted with a mark whose note isn't with it.
        (
            Op::InsertBlock {
                parent: doc.root(),
                after: None,
                objects: vec![(
                    ObjectId(80),
                    Object::Paragraph(Paragraph {
                        parent: doc.root(),
                        text: "\u{fffc}".into(),
                        runs: vec![Run::new(1, mark.clone())],
                        props: Props::new(),
                    }),
                )],
            },
            Error::Mark(ObjectId(80)),
        ),
        (
            Op::DeleteNote { note: ObjectId(51) },
            Error::NoSuchBlock(ObjectId(51)),
        ),
    ] {
        assert_eq!(doc.apply(&op), Err(error), "{op:?}");
        assert_eq!(doc, before);
    }
    // A note that isn't one, or names its mark itself.
    let mut bad = insert_note(two, 0, 80, "x");
    if let Op::InsertNote { props, .. } = &mut bad {
        props.insert("note".into(), Value::Ref(ObjectId(80)));
    }
    assert_eq!(doc.apply(&bad), Err(Error::Malformed(ObjectId(80))));
    let mut bad = insert_note(two, 0, 80, "x");
    if let Op::InsertNote { objects, .. } = &mut bad {
        objects[0].1 = container(Kind::Quote, two, &[81]);
    }
    assert_eq!(doc.apply(&bad), Err(Error::Malformed(ObjectId(80))));
    assert_eq!(doc, before);
    // Blocks move inside a note, and paragraphs with notes outside them.
    let moved = Op::MoveBlock {
        block: one,
        parent: doc.root(),
        after: Some(ObjectId(11)),
    };
    assert!(doc.clone().apply(&moved).is_ok());
}

/// A snapshot whose marks and notes don't hold together is refused.
#[test]
fn snapshots_of_notes_are_checked() {
    let mut doc = three();
    doc.apply(&insert_note(ObjectId(1), 2, 50, "A note."))
        .unwrap();
    let good = doc.to_snapshot();
    assert!(Document::from_snapshot(good.clone()).is_ok());
    type Objects = Vec<(ObjectId, Object)>;
    let edit = |f: &dyn Fn(&mut Objects)| {
        let mut s = good.clone();
        s.next_id = 100;
        f(&mut s.objects);
        Document::from_snapshot(s)
    };
    let with_mark = |objects: &mut Objects, id: u64, run: Run, text: &str| {
        if let Object::Paragraph(p) = &mut objects.iter_mut().find(|(i, _)| i.0 == id).unwrap().1 {
            p.text = text.into();
            p.runs = vec![run];
        }
    };
    let names = |n: u64| Props::from([("note".to_string(), Value::Ref(ObjectId(n)))]);
    // The mark gone: the note is stray.
    assert_eq!(
        edit(&|o| with_mark(o, 1, Run::new(3, Props::new()), "one")),
        Err(SnapshotError::Stray(ObjectId(50)))
    );
    // A mark that isn't OBJECT, or longer than one character.
    assert_eq!(
        edit(&|o| with_mark(o, 1, Run::new(1, names(50)), "x")),
        Err(SnapshotError::BadMark(ObjectId(1)))
    );
    assert_eq!(
        edit(&|o| with_mark(o, 1, Run::new(2, names(50)), "\u{fffc}\u{fffc}")),
        Err(SnapshotError::BadMark(ObjectId(1)))
    );
    // A second mark of the same note, in another paragraph.
    assert_eq!(
        edit(&|o| with_mark(o, 10, Run::new(1, names(50)), "\u{fffc}")),
        Err(SnapshotError::BadMark(ObjectId(10)))
    );
    // A note in a note.
    let nested = edit(&|o| {
        with_mark(o, 51, Run::new(1, names(90)), "\u{fffc}");
        o.push((ObjectId(90), container(Kind::Note, ObjectId(51), &[91])));
        o.push((ObjectId(91), para(ObjectId(90), "Inner.")));
    });
    assert_eq!(nested, Err(SnapshotError::NoteInNote(ObjectId(90))));
}

#[test]
fn blocks_nest_and_read_in_order() {
    let mut doc = three();
    let root = doc.root();
    doc.apply(&insert_list(root, Some(ObjectId(10)), 20, &["a", "b"]))
        .unwrap();
    assert_eq!(texts(&doc), ["one", "two", "a", "b", "three"]);
    assert_eq!(doc.children(root).len(), 4);
    let item = ObjectId(23);
    assert_eq!(doc.parent(ObjectId(24)), Some(item));
    assert!(doc.contains(ObjectId(20), ObjectId(24)));
    assert!(!doc.contains(ObjectId(24), ObjectId(20)));
    assert_eq!(doc.previous(item), Some(ObjectId(21)));
    assert_eq!(doc.next(ObjectId(21)), Some(item));
    // Splitting a paragraph in an item keeps both halves in it.
    doc.apply(&Op::SplitParagraph {
        paragraph: ObjectId(24),
        offset: 0,
        new: ObjectId(30),
        new_props: Props::new(),
    })
    .unwrap();
    assert_eq!(doc.children(item), [ObjectId(24), ObjectId(30)]);
    assert!(doc.dump().contains("#20 list in #0 [#21, #23] {}"));
}

/// A rule, Markdown's thematic break (review jy4a2tx5), is a block the
/// story, an item or a quote holds, and it holds nothing. It's inserted,
/// deleted, moved and undone as other blocks are, and rebased as they
/// are; and a story of rules alone still needs a paragraph.
#[test]
fn a_rule_is_a_block_that_holds_nothing() {
    let mut doc = three();
    let root = doc.root();
    let rule = |parent: ObjectId| container(Kind::Rule, parent, &[]);
    let before = doc.clone();
    let insert = Op::InsertBlock {
        parent: root,
        after: Some(ObjectId(10)),
        objects: vec![(ObjectId(20), rule(root))],
    };
    let undo = doc.apply(&insert).unwrap();
    assert_eq!(
        doc.children(root),
        [ObjectId(1), ObjectId(10), ObjectId(20), ObjectId(11)]
    );
    assert_eq!(texts(&doc), ["one", "two", "three"]);
    assert!(doc.dump().contains("#20 rule in #0 [] {}"));
    // Nothing goes in it.
    assert_eq!(
        doc.apply(&insert_para(ObjectId(20), None, 30, "in")),
        Err(Error::WrongKind {
            parent: ObjectId(20),
            child: ObjectId(30)
        })
    );
    assert!(
        doc.apply(&Op::MoveBlock {
            block: ObjectId(11),
            parent: ObjectId(20),
            after: None
        })
        .is_err()
    );
    // It moves into a quote, and back.
    doc.apply(&Op::InsertBlock {
        parent: root,
        after: None,
        objects: vec![(ObjectId(21), container(Kind::Quote, root, &[]))],
    })
    .unwrap();
    let moved = doc
        .apply(&Op::MoveBlock {
            block: ObjectId(20),
            parent: ObjectId(21),
            after: None,
        })
        .unwrap();
    assert_eq!(doc.parent(ObjectId(20)), Some(ObjectId(21)));
    doc.apply_all(&moved).unwrap();
    assert_eq!(doc.parent(ObjectId(20)), Some(root));
    // Deleted and undone.
    let mut deleted = doc.clone();
    let back = deleted
        .apply(&Op::DeleteBlock {
            block: ObjectId(20),
        })
        .unwrap();
    assert!(deleted.block(ObjectId(20)).is_none());
    deleted.apply_all(&back).unwrap();
    assert_eq!(deleted, doc);
    // Undoing the insertion takes it away.
    let mut undone = before.clone();
    undone.apply(&insert).unwrap();
    undone.apply_all(&undo).unwrap();
    assert_eq!(undone, before);
    // Two put in one place keep the first one's first.
    let other = Op::InsertBlock {
        parent: root,
        after: Some(ObjectId(10)),
        objects: vec![(ObjectId(40), rule(root))],
    };
    let met = both(&before, &insert, &other);
    assert_eq!(
        met.children(root),
        [
            ObjectId(1),
            ObjectId(10),
            ObjectId(20),
            ObjectId(40),
            ObjectId(11)
        ]
    );
    // A list item holds one too; a list or a row doesn't.
    let list = Object::Block(Block {
        kind: Kind::List,
        parent: root,
        children: vec![ObjectId(51)],
        props: Props::new(),
    });
    assert!(!list.holds(&rule(root)));
    assert!(container(Kind::Item, root, &[]).holds(&rule(root)));
    assert!(!container(Kind::Row, root, &[]).holds(&rule(root)));
    assert!(!rule(root).holds(&rule(root)));
    assert!(!rule(root).holds(&para(root, "x")));
    // A story of a rule alone isn't one.
    let snapshot = doc::Snapshot {
        root,
        next_id: 3,
        objects: vec![
            (
                root,
                Object::Story(doc::Story {
                    blocks: vec![ObjectId(2)],
                }),
            ),
            (ObjectId(2), rule(root)),
        ],
    };
    assert_eq!(
        Document::from_snapshot(snapshot).err(),
        Some(SnapshotError::EmptyStory(root))
    );
}

#[test]
fn a_deletion_undoes_with_everything_in_it() {
    let mut doc = three();
    let root = doc.root();
    doc.apply(&insert_list(root, None, 20, &["a", "b"]))
        .unwrap();
    doc.apply(&Op::SetCharProp {
        paragraph: ObjectId(24),
        offset: 0,
        len: 1,
        key: "bold".into(),
        value: Some(Value::Bool(true)),
    })
    .unwrap();
    let before = doc.clone();
    let inverse = doc
        .apply(&Op::DeleteBlock {
            block: ObjectId(20),
        })
        .unwrap();
    assert_eq!(texts(&doc), ["one", "two", "three"]);
    assert!(doc.object(ObjectId(24)).is_none());
    let Op::InsertBlock { objects, .. } = &inverse[0] else {
        panic!("an insertion");
    };
    assert_eq!(objects.len(), 5, "the list, its items and their paragraphs");
    doc.apply_all(&inverse).unwrap();
    assert_eq!(doc, before);
}

#[test]
fn moves_carry_blocks_and_undo() {
    let mut doc = three();
    let root = doc.root();
    doc.apply(&insert_list(root, None, 20, &["a"])).unwrap();
    let before = doc.clone();
    // "three" into the list's item, after its paragraph.
    let inverse = doc
        .apply(&Op::MoveBlock {
            block: ObjectId(11),
            parent: ObjectId(21),
            after: Some(ObjectId(22)),
        })
        .unwrap();
    assert_eq!(texts(&doc), ["a", "three", "one", "two"]);
    assert_eq!(doc.parent(ObjectId(11)), Some(ObjectId(21)));
    doc.apply_all(&inverse).unwrap();
    assert_eq!(doc, before);
}

#[test]
fn invalid_block_operations_are_refused_and_change_nothing() {
    let mut doc = three();
    let root = doc.root();
    doc.apply(&insert_list(root, None, 20, &["a"])).unwrap();
    let before = doc.clone();
    let cases = [
        // A paragraph straight into a list, and an item into the story.
        (
            insert_para(ObjectId(20), None, 50, "x"),
            Error::WrongKind {
                parent: ObjectId(20),
                child: ObjectId(50),
            },
        ),
        (
            Op::MoveBlock {
                block: ObjectId(21),
                parent: root,
                after: None,
            },
            Error::WrongKind {
                parent: root,
                child: ObjectId(21),
            },
        ),
        // An ID in use, and a place after something elsewhere.
        (
            insert_para(root, None, 10, "x"),
            Error::IdInUse(ObjectId(10)),
        ),
        (
            insert_para(root, Some(ObjectId(22)), 50, "x"),
            Error::NotAChild {
                parent: root,
                child: ObjectId(22),
            },
        ),
        // Objects that don't make one block.
        (
            Op::InsertBlock {
                parent: root,
                after: None,
                objects: vec![
                    (ObjectId(50), container(Kind::Quote, root, &[])),
                    (ObjectId(51), para(ObjectId(50), "loose")),
                ],
            },
            Error::Malformed(ObjectId(50)),
        ),
        (
            Op::InsertBlock {
                parent: root,
                after: None,
                objects: vec![(ObjectId(50), para(ObjectId(20), "elsewhere"))],
            },
            Error::Malformed(ObjectId(50)),
        ),
        // A block into itself, the root, and the last paragraph.
        (
            Op::MoveBlock {
                block: ObjectId(20),
                parent: ObjectId(21),
                after: None,
            },
            Error::Cycle {
                block: ObjectId(20),
                parent: ObjectId(21),
            },
        ),
        (Op::DeleteBlock { block: root }, Error::Root(root)),
        (
            Op::DeleteBlock {
                block: ObjectId(77),
            },
            Error::NoSuchBlock(ObjectId(77)),
        ),
        (
            Op::SetBlockProp {
                block: ObjectId(10),
                key: "ordered".into(),
                value: None,
            },
            Error::NoSuchBlock(ObjectId(10)),
        ),
    ];
    for (op, error) in cases {
        assert_eq!(doc.apply(&op), Err(error), "{op:?}");
        assert_eq!(doc, before);
    }
    let mut alone = Document::new();
    let only = alone.paragraphs()[0];
    assert_eq!(
        alone.apply(&Op::DeleteBlock { block: only }),
        Err(Error::LastParagraph(only))
    );
}

#[test]
fn snapshots_of_trees_are_checked() {
    let mut doc = three();
    let root = doc.root();
    doc.apply(&insert_list(root, None, 20, &["a"])).unwrap();
    let good = doc.to_snapshot();
    assert_eq!(Document::from_snapshot(good.clone()).unwrap(), doc);
    let set = |s: &mut doc::Snapshot, id: u64, object: Object| {
        s.objects.iter_mut().find(|(i, _)| i.0 == id).unwrap().1 = object;
    };
    // A list holding a paragraph.
    let mut s = good.clone();
    set(&mut s, 20, container(Kind::List, root, &[22]));
    set(&mut s, 22, para(ObjectId(20), "a"));
    set(&mut s, 21, container(Kind::Item, ObjectId(20), &[]));
    assert!(matches!(
        Document::from_snapshot(s),
        Err(SnapshotError::WrongKind { .. }) | Err(SnapshotError::Stray(_))
    ));
    // Two quotes holding each other, apart from the story.
    let mut s = good.clone();
    s.next_id = 100;
    s.objects
        .push((ObjectId(90), container(Kind::Quote, ObjectId(91), &[91])));
    s.objects
        .push((ObjectId(91), container(Kind::Quote, ObjectId(90), &[90])));
    assert!(matches!(
        Document::from_snapshot(s),
        Err(SnapshotError::Stray(_))
    ));
    // The same far beyond the document's IDs, where they're too sparse to
    // be checked as the document's are; and one of them twice.
    let mut s = good.clone();
    let far = 1 << 40;
    s.next_id = far + 2;
    s.objects.push((
        ObjectId(far),
        container(Kind::Quote, ObjectId(far + 1), &[far + 1]),
    ));
    s.objects.push((
        ObjectId(far + 1),
        container(Kind::Quote, ObjectId(far), &[far]),
    ));
    assert_eq!(
        Document::from_snapshot(s.clone()),
        Err(SnapshotError::Stray(ObjectId(far)))
    );
    s.objects.push((ObjectId(far), para(ObjectId(20), "")));
    assert_eq!(
        Document::from_snapshot(s),
        Err(SnapshotError::Duplicate(ObjectId(far)))
    );
    // A story whose only blocks are empty containers has no paragraph.
    let mut s = doc::Snapshot {
        root,
        next_id: 3,
        objects: vec![
            (
                root,
                Object::Story(doc::Story {
                    blocks: vec![ObjectId(2)],
                }),
            ),
            (ObjectId(2), container(Kind::Quote, root, &[])),
        ],
    };
    assert_eq!(
        Document::from_snapshot(s.clone()),
        Err(SnapshotError::EmptyStory(root))
    );
    s.objects.push((ObjectId(1), para(ObjectId(2), "")));
    s.objects[1].1 = container(Kind::Quote, root, &[1]);
    assert!(Document::from_snapshot(s).is_ok());
}

/// Nothing walks the tree by recursion, so no file can nest blocks deep
/// enough to exhaust the stack: quotes in quotes, 100 000 deep, on a
/// test's own small stack, are read from a snapshot, checked, written
/// back, edited, rebased and undone.
#[test]
fn a_story_nested_deep_is_walked_without_recursion() {
    const DEPTH: u64 = 100_000;
    let root = ObjectId(0);
    // #1 is a paragraph in the story, #2 the outermost quote, each quote
    // holds the next, and the innermost holds the paragraph `deepest`.
    let mut objects = vec![
        (
            root,
            Object::Story(doc::Story {
                blocks: vec![ObjectId(1), ObjectId(2)],
            }),
        ),
        (ObjectId(1), para(root, "top")),
    ];
    for id in 2..2 + DEPTH {
        let parent = if id == 2 { root } else { ObjectId(id - 1) };
        objects.push((ObjectId(id), container(Kind::Quote, parent, &[id + 1])));
    }
    let deepest = ObjectId(2 + DEPTH);
    objects.push((deepest, para(ObjectId(1 + DEPTH), "deep")));
    let snapshot = doc::Snapshot {
        root,
        next_id: 3 + DEPTH,
        objects,
    };
    let mut doc = Document::from_snapshot(snapshot.clone()).expect("a deep tree holds together");
    assert_eq!(doc.to_snapshot(), snapshot);
    assert_eq!(texts(&doc), ["top", "deep"]);
    assert!(doc.contains(ObjectId(2), deepest));
    assert_eq!(doc.subtree(ObjectId(2)).len() as u64, DEPTH + 1);
    assert!(doc.dump().lines().count() as u64 > DEPTH);

    // Typing in the deepest paragraph while the outermost quote goes.
    let typing = Op::InsertText {
        paragraph: deepest,
        offset: 4,
        text: "er".into(),
        runs: vec![Run::new(2, Props::new())],
    };
    let delete = Op::DeleteBlock { block: ObjectId(2) };
    assert_eq!(texts(&both(&doc, &typing, &delete)), ["top"]);

    // Moving the deepest paragraph out, and deleting the outermost quote,
    // each undone exactly.
    let before = doc.clone();
    let inverse = doc
        .apply(&Op::MoveBlock {
            block: deepest,
            parent: root,
            after: None,
        })
        .unwrap();
    assert_eq!(texts(&doc), ["deep", "top"]);
    doc.apply_all(&inverse).unwrap();
    assert_eq!(doc, before);
    let inverse = doc.apply(&delete).unwrap();
    assert_eq!(texts(&doc), ["top"]);
    doc.apply_all(&inverse).unwrap();
    assert_eq!(doc, before);
}

mod ties {
    use super::*;

    #[test]
    fn blocks_put_in_one_place_put_the_first_first() {
        let doc = three();
        let root = doc.root();
        let d = both(
            &doc,
            &insert_para(root, Some(ObjectId(10)), 50, "A"),
            &insert_para(root, Some(ObjectId(10)), 60, "B"),
        );
        assert_eq!(texts(&d), ["one", "two", "A", "B", "three"]);
        let d = both(
            &doc,
            &Op::MoveBlock {
                block: ObjectId(1),
                parent: root,
                after: Some(ObjectId(11)),
            },
            &insert_para(root, Some(ObjectId(11)), 60, "B"),
        );
        assert_eq!(texts(&d), ["two", "three", "one", "B"]);
    }

    #[test]
    fn a_place_after_a_deleted_or_moved_block_is_after_the_one_before() {
        let doc = three();
        let root = doc.root();
        let after_two = insert_para(root, Some(ObjectId(10)), 50, "X");
        let d = both(
            &doc,
            &Op::DeleteBlock {
                block: ObjectId(10),
            },
            &after_two,
        );
        assert_eq!(texts(&d), ["one", "X", "three"]);
        let d = both(
            &doc,
            &Op::MoveBlock {
                block: ObjectId(10),
                parent: root,
                after: Some(ObjectId(11)),
            },
            &after_two,
        );
        assert_eq!(texts(&d), ["one", "X", "three", "two"]);
    }

    #[test]
    fn a_place_after_a_split_paragraph_is_after_its_second_half() {
        let doc = three();
        let root = doc.root();
        let split = Op::SplitParagraph {
            paragraph: ObjectId(10),
            offset: 1,
            new: ObjectId(40),
            new_props: Props::new(),
        };
        let d = both(
            &doc,
            &split,
            &insert_para(root, Some(ObjectId(10)), 50, "X"),
        );
        assert_eq!(texts(&d), ["one", "t", "wo", "X", "three"]);
    }

    #[test]
    fn a_deleted_block_takes_the_changes_inside_it() {
        let mut doc = three();
        let root = doc.root();
        doc.apply(&insert_list(root, None, 20, &["a", "b"]))
            .unwrap();
        let delete = Op::DeleteBlock {
            block: ObjectId(20),
        };
        let typing = Op::InsertText {
            paragraph: ObjectId(22),
            offset: 1,
            text: "!".into(),
            runs: vec![Run::new(1, Props::new())],
        };
        assert_eq!(
            texts(&both(&doc, &delete, &typing)),
            ["one", "two", "three"]
        );
        assert_eq!(
            texts(&both(&doc, &typing, &delete)),
            ["one", "two", "three"]
        );
        // A block moved into it stays where it was; one moved out of it
        // goes with it all the same.
        let into = Op::MoveBlock {
            block: ObjectId(11),
            parent: ObjectId(21),
            after: None,
        };
        assert_eq!(texts(&both(&doc, &delete, &into)), ["one", "two", "three"]);
        assert_eq!(texts(&both(&doc, &into, &delete)), ["one", "two", "three"]);
        let out = Op::MoveBlock {
            block: ObjectId(22),
            parent: root,
            after: None,
        };
        assert_eq!(texts(&both(&doc, &delete, &out)), ["one", "two", "three"]);
        assert_eq!(texts(&both(&doc, &out, &delete)), ["one", "two", "three"]);
    }

    #[test]
    fn a_paragraph_split_or_joined_while_it_goes() {
        let doc = three();
        let split = Op::SplitParagraph {
            paragraph: ObjectId(10),
            offset: 1,
            new: ObjectId(40),
            new_props: Props::new(),
        };
        let delete = Op::DeleteBlock {
            block: ObjectId(10),
        };
        assert_eq!(texts(&both(&doc, &split, &delete)), ["one", "three"]);
        assert_eq!(texts(&both(&doc, &delete, &split)), ["one", "three"]);
        let join = Op::JoinParagraphs {
            paragraph: ObjectId(1),
            offset: 3,
            next: ObjectId(10),
        };
        let delete_next = Op::DeleteBlock {
            block: ObjectId(10),
        };
        assert_eq!(texts(&both(&doc, &join, &delete_next)), ["one", "three"]);
        let delete_first = Op::DeleteBlock { block: ObjectId(1) };
        assert_eq!(texts(&both(&doc, &join, &delete_first)), ["two", "three"]);
        // A block put between two paragraphs joining goes after them.
        let between = insert_para(doc.root(), Some(ObjectId(1)), 50, "X");
        assert_eq!(
            texts(&both(&doc, &join, &between)),
            ["onetwo", "X", "three"]
        );
    }

    #[test]
    fn moves_that_would_nest_a_block_in_itself_keep_the_first() {
        let mut doc = Document::new();
        let root = doc.root();
        doc.apply(&Op::InsertBlock {
            parent: root,
            after: None,
            objects: vec![
                (ObjectId(10), container(Kind::Quote, root, &[11])),
                (ObjectId(11), para(ObjectId(10), "x")),
            ],
        })
        .unwrap();
        doc.apply(&Op::InsertBlock {
            parent: root,
            after: Some(ObjectId(10)),
            objects: vec![
                (ObjectId(20), container(Kind::Quote, root, &[21])),
                (ObjectId(21), para(ObjectId(20), "y")),
            ],
        })
        .unwrap();
        let ten_in_twenty = Op::MoveBlock {
            block: ObjectId(10),
            parent: ObjectId(20),
            after: None,
        };
        let twenty_in_ten = Op::MoveBlock {
            block: ObjectId(20),
            parent: ObjectId(10),
            after: None,
        };
        // Each alone is fine; together they'd be a ring, which only the
        // tree shows.
        assert!(conflict(&doc, &ten_in_twenty, &twenty_in_ten));
        let d = both(&doc, &ten_in_twenty, &twenty_in_ten);
        assert_eq!(d.parent(ObjectId(10)), Some(ObjectId(20)));
        assert_eq!(d.parent(ObjectId(20)), Some(root));
        let d = both(&doc, &twenty_in_ten, &ten_in_twenty);
        assert_eq!(d.parent(ObjectId(20)), Some(ObjectId(10)));
        // The same block moved twice: the first move wins.
        let ten_last = Op::MoveBlock {
            block: ObjectId(10),
            parent: root,
            after: Some(ObjectId(20)),
        };
        let d = both(&doc, &ten_in_twenty, &ten_last);
        assert_eq!(d.parent(ObjectId(10)), Some(ObjectId(20)));
    }

    #[test]
    fn deletions_that_would_leave_no_paragraph_keep_the_first() {
        let mut doc = Document::new();
        let root = doc.root();
        let first = doc.paragraphs()[0];
        doc.apply(&insert_para(root, Some(first), 10, "two"))
            .unwrap();
        let one = Op::DeleteBlock { block: first };
        let two = Op::DeleteBlock {
            block: ObjectId(10),
        };
        assert!(conflict(&doc, &one, &two));
        assert_eq!(texts(&both(&doc, &one, &two)), ["two"]);
        assert_eq!(texts(&both(&doc, &two, &one)), [""]);
    }

    #[test]
    fn the_later_of_two_settings_of_a_block_wins() {
        let mut doc = three();
        doc.apply(&insert_list(doc.root(), None, 20, &["a"]))
            .unwrap();
        let set = |v| Op::SetBlockProp {
            block: ObjectId(20),
            key: "ordered".into(),
            value: Some(Value::Bool(v)),
        };
        let d = both(&doc, &set(true), &set(false));
        assert_eq!(
            d.block(ObjectId(20)).unwrap().props.get("ordered"),
            Some(&Value::Bool(false))
        );
    }
}
