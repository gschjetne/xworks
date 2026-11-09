//! The story's tree as a reading-order list of paragraphs, each with its
//! place: how far it's indented, the marker of the list item it starts or
//! the number of the numbered heading it is, the quotes it's in and
//! whether it starts or ends one, the table cell it is, the containers
//! around it, and the rules across the text that come before it.

use doc::{Document, Kind, Object, ObjectId, Value};

use crate::{Numbering, StyleSheet, keys};

/// A container around a paragraph, for the document's structure.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Ancestor {
    /// The container.
    pub id: ObjectId,
    /// What it is.
    pub kind: Kind,
    /// For a list, whether it's numbered.
    pub ordered: bool,
}

/// A paragraph that's a table's cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Cell {
    /// The table.
    pub table: ObjectId,
    /// The row.
    pub row: ObjectId,
    /// The row's place in the table: 0 is the header.
    pub index: u32,
    /// Whether the row is the table's last.
    pub last: bool,
    /// The cell's column.
    pub column: u32,
    /// The table's columns: the most cells of any of its rows.
    pub columns: u32,
    /// Where the cell's left edge is, across from the body's start edge.
    pub x: i64,
    /// The cell's width.
    pub width: i64,
}

/// A rule across the text, Markdown's thematic break, in its place: drawn
/// across its column, in the quotes it's in, before the paragraph it's
/// placed with, or after the story's last paragraph if none follows it.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Rule {
    /// The rule.
    pub id: ObjectId,
    /// Where it starts, across from the body's start edge.
    pub indent: i64,
    /// How wide it is.
    pub width: i64,
    /// The quotes it's in, outermost first, as [`Place::quotes`] has them.
    pub quotes: Vec<(ObjectId, i64)>,
    /// Whether a quote starts with it, as [`Place::quote_above`] says.
    pub quote_above: bool,
    /// Whether a quote ends with it, as [`Place::quote_below`] says.
    pub quote_below: bool,
}

/// Where a paragraph sits in the story's tree, as laying it out and drawing
/// it need. Lengths are in layout units.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Place {
    /// Where its text starts, across from the body's start edge.
    pub indent: i64,
    /// How wide its text is.
    pub width: i64,
    /// The marker before its first line, if it starts a list item: a
    /// bullet, or the item's number; or a numbered heading's number.
    pub marker: Option<String>,
    /// The room between its marker and its text.
    pub gap: i64,
    /// The box before its first line, if it starts a task's item, in place
    /// of a bullet: whether it's checked.
    pub task: Option<bool>,
    /// Where the marker ends, across from the body's start edge: where its
    /// item's blocks start.
    pub gutter: i64,
    /// The quotes it's in, outermost first: each one, and where its bar
    /// is, across from the body's start edge.
    pub quotes: Vec<(ObjectId, i64)>,
    /// Whether a quote starts with it, in reading order: one it's in that
    /// what comes before it, a paragraph or a rule, isn't. The quote's
    /// space goes above it, once, however many start there.
    pub quote_above: bool,
    /// Whether a quote ends with it: one it's in that what comes after it
    /// isn't. The quote's space goes below it, once.
    pub quote_below: bool,
    /// The table cell it is, if it's one.
    pub cell: Option<Cell>,
    /// The containers it's in, outermost first.
    pub path: Vec<Ancestor>,
    /// The rules across the text right before it in reading order, which
    /// it's placed with, in order.
    pub rules: Vec<Rule>,
    /// The rules after it, if it's the story's last paragraph and rules
    /// end the story.
    pub rules_after: Vec<Rule>,
    /// How wide the body is that it's placed in: a page's, between its
    /// margins, or a draft's column. Its lines are set to fit it, so a
    /// layout kept for its place is kept for the width it was set at.
    pub body: i64,
    /// The note it's in, if it's in one.
    pub note: Option<ObjectId>,
    /// Whether it's poured at the foot of the page its note's mark is on,
    /// as a footnote's paragraphs are on pages, rather than with the story
    /// (M3's W4).
    pub foot: bool,
    /// A heading set over it, and its level: endnotes' title, over the
    /// first of them after their section or the document (M3's W4).
    pub title: Option<(String, u8)>,
    /// The numbers of the notes its text's marks name, each with its
    /// note, in the text's order: counted, never stored (M3's W4), so a
    /// mark's width, which its number's makes, is laid out again where its
    /// number changes.
    pub marks: Vec<(ObjectId, String)>,
}

impl Place {
    /// The place of a paragraph straight in the story, in a body `width`
    /// wide.
    pub fn top(width: i64) -> Place {
        Place {
            width,
            body: width,
            ..Place::default()
        }
    }
}

/// A paragraph of the story, in reading order, and its place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The paragraph.
    pub id: ObjectId,
    /// Its place.
    pub place: Place,
}

/// The deepest nesting of containers that lays out as nesting: deeper
/// ones lay out as if they weren't there, so a file nested a million deep
/// lays out in time linear in its size.
pub const DEEPEST: usize = 32;

/// A story's paragraphs in reading order, each in its place, and the
/// containers that placed them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Flow {
    /// The paragraphs, in reading order, with their places.
    pub entries: Vec<Entry>,
    /// Every container in the story, the story first: while none of them
    /// changes, nor does the flow.
    pub containers: Vec<ObjectId>,
    /// The notes the story's marks name, in the order of their marks.
    pub notes: Vec<Numbered>,
}

/// A note, as the story's marks number it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Numbered {
    /// The note.
    pub note: ObjectId,
    /// The paragraph its mark is in.
    pub paragraph: ObjectId,
    /// Its number, as its series writes it: "3", "iv", "†".
    pub number: String,
}

/// Every paragraph of `document`'s story, in reading order, with its
/// place, for a body `width` wide. It walks the tree without recursion,
/// so a deeply nested document can't exhaust the stack.
pub fn flow(document: &Document, sheet: &StyleSheet, width: i64) -> Flow {
    let mut flow = walk(
        document,
        sheet,
        vec![(document.root(), Place::top(width))],
        true,
    );
    quote_edges(&mut flow.entries);
    flow
}

/// Note `note`'s blocks, in reading order, each in its place, as an inset
/// under `base`, the place of the paragraph whose mark names it: indented
/// by a quote's indent from its text's start, a bar at its edge as a
/// quote has, and its number, `number` as its series writes it, as the
/// marker of its first paragraph. Its paragraphs' places name the note.
pub fn note_flow(
    document: &Document,
    sheet: &StyleSheet,
    note: ObjectId,
    base: &Place,
    number: &str,
) -> Flow {
    let indent = sheet.blocks.quote_indent;
    // Under a table's cell, under the whole table.
    let (x, width) = match &base.cell {
        Some(cell) => (
            cell.x - i64::from(cell.column) * cell.width,
            i64::from(cell.columns) * cell.width,
        ),
        None => (base.indent, base.width),
    };
    let series = document
        .block(note)
        .map_or_else(|| sheet.footnotes(), |b| sheet.series_of(&b.props));
    let place = Place {
        indent: x + indent,
        width: (width - indent).max(1),
        marker: Some(series.marker(number)),
        gap: sheet.list(true, None).gap,
        gutter: x + indent,
        quotes: {
            let mut quotes = base.quotes.clone();
            quotes.push((note, x));
            quotes
        },
        path: base.path.clone(),
        body: base.body,
        note: Some(note),
        ..Place::default()
    };
    let mut flow = walk(document, sheet, vec![(note, place)], false);
    quote_edges(&mut flow.entries);
    flow
}

/// Note `note`'s blocks, in reading order, each in its place, poured at
/// the foot of the page its mark is on (M3's W4): across a body `width`
/// wide from its start edge, indented as a numbered list's items are, its
/// number, `number` as its series writes it, hanging before its first
/// paragraph as their numbers do. Its paragraphs' places name the note
/// and say they're poured at the foot.
pub fn foot_flow(
    document: &Document,
    sheet: &StyleSheet,
    note: ObjectId,
    width: i64,
    number: &str,
) -> Flow {
    numbered_flow(document, sheet, note, width, number, true)
}

/// Note `note`'s blocks as [`foot_flow`] places them, poured with the
/// story, as endnotes are, where `foot` is false.
fn numbered_flow(
    document: &Document,
    sheet: &StyleSheet,
    note: ObjectId,
    width: i64,
    number: &str,
    foot: bool,
) -> Flow {
    let series = document
        .block(note)
        .map_or_else(|| sheet.footnotes(), |b| sheet.series_of(&b.props));
    let list = sheet.list(true, None).level(0);
    let place = Place {
        indent: list.indent,
        width: (width - list.indent).max(1),
        marker: Some(series.marker(number)),
        gap: list.gap,
        gutter: list.indent,
        body: width,
        note: Some(note),
        foot,
        ..Place::default()
    };
    let mut flow = walk(document, sheet, vec![(note, place)], false);
    quote_edges(&mut flow.entries);
    flow
}

/// The story's paragraphs as pages pour them (M3's W4): its `flow`, for a
/// body `width` wide, with the blocks of each note its marks name woven
/// in where its series puts them. A footnote goes after the paragraph, or
/// the table's row, its mark is in, to be poured at the foot of its page
/// ([`foot_flow`]). Endnotes go after their section, before the next
/// heading of level 1, or after the document, under their series' title
/// as a heading of level 2 or 1, each numbered as a footnote is but
/// poured with the story. Rules that end the story go before the
/// endnotes after it.
pub fn paged(document: &Document, sheet: &StyleSheet, flow: &Flow, width: i64) -> Flow {
    use crate::NotePlace;
    let mut by_paragraph: std::collections::HashMap<ObjectId, Vec<(&Numbered, NotePlace)>> =
        std::collections::HashMap::new();
    for n in &flow.notes {
        let series = document
            .block(n.note)
            .map_or_else(|| sheet.footnotes(), |b| sheet.series_of(&b.props));
        by_paragraph
            .entry(n.paragraph)
            .or_default()
            .push((n, series.place));
    }
    let mut out = Flow {
        entries: Vec::with_capacity(flow.entries.len()),
        containers: flow.containers.clone(),
        notes: flow.notes.clone(),
    };
    // Endnotes, each with its series' title, by their marks' order.
    let title_of = |note: ObjectId| {
        document
            .block(note)
            .map_or_else(|| sheet.endnotes(), |b| sheet.series_of(&b.props))
            .title
            .clone()
    };
    let mut section: Vec<&Numbered> = Vec::new();
    let mut end: Vec<&Numbered> = Vec::new();
    // Endnotes under their title, the first of each series' run headed.
    let gathered = |out: &mut Flow, notes: &mut Vec<&Numbered>, level: u8| {
        let mut last: Option<String> = None;
        for n in notes.drain(..) {
            let mut notes = numbered_flow(document, sheet, n.note, width, &n.number, false);
            let title = title_of(n.note);
            if last.as_ref() != Some(&title) {
                if let Some(first) = notes.entries.first_mut() {
                    first.place.title = Some((title.clone(), level));
                }
                last = Some(title);
            }
            out.entries.extend(notes.entries);
            out.containers.extend(notes.containers);
        }
    };
    let mut pending: Vec<&Numbered> = Vec::new();
    for (i, entry) in flow.entries.iter().enumerate() {
        // A section ends where a heading of level 1 starts the next.
        let heading = document
            .paragraph(entry.id)
            .and_then(|p| sheet.style_of(p).heading);
        if heading == Some(1) && !section.is_empty() && entry.place.note.is_none() {
            gathered(&mut out, &mut section, 2);
        }
        out.entries.push(entry.clone());
        for &(n, place) in by_paragraph.get(&entry.id).into_iter().flatten() {
            match place {
                NotePlace::Page => pending.push(n),
                NotePlace::Section => section.push(n),
                NotePlace::Document => end.push(n),
            }
        }
        // A table's row pours as one block: its cells' notes after it.
        let row = entry.place.cell.map(|c| c.row);
        if row.is_some()
            && flow
                .entries
                .get(i + 1)
                .and_then(|e| e.place.cell.map(|c| c.row))
                == row
        {
            continue;
        }
        for n in pending.drain(..) {
            let notes = foot_flow(document, sheet, n.note, width, &n.number);
            out.entries.extend(notes.entries);
            out.containers.extend(notes.containers);
        }
    }
    if !section.is_empty() || !end.is_empty() {
        // The rules that end the story go before the endnotes after it.
        let rules = out
            .entries
            .iter_mut()
            .rev()
            .find(|e| !e.place.foot)
            .map(|e| std::mem::take(&mut e.place.rules_after))
            .unwrap_or_default();
        let at = out.entries.len();
        gathered(&mut out, &mut section, 2);
        gathered(&mut out, &mut end, 1);
        if let Some(first) = out.entries.get_mut(at) {
            first.place.rules = rules;
        }
    }
    out
}

/// The paragraphs from `stack`, its last first, in reading order, with
/// their places, and the containers that placed them; and with `count`,
/// the numbers of the notes their marks name.
fn walk(
    document: &Document,
    sheet: &StyleSheet,
    mut stack: Vec<(ObjectId, Place)>,
    count: bool,
) -> Flow {
    let blocks = &sheet.blocks;
    let quote_indent = blocks.quote_indent;
    let padding = blocks.cell_padding;
    // How a numbered heading's number reads: as the list definition with
    // the role "headings" writes numbers, or as numbered lists do.
    let headings = sheet
        .lists
        .iter()
        .find(|l| l.role.as_deref() == Some("headings"))
        .unwrap_or_else(|| sheet.list(true, None));
    // How many numbered headings of each level there have been since the
    // last of a level above it, counted from the number before the one
    // its level of the definition starts at.
    let first = |k: usize| headings.level(k).start.saturating_sub(1);
    let mut counters: [i64; 6] = std::array::from_fn(first);
    let mut out: Vec<Entry> = Vec::new();
    let mut containers = Vec::new();
    let mut notes: Vec<Numbered> = Vec::new();
    // How many notes of each series, by its ID and name, there have been
    // since it last started counting again.
    let mut counts: Vec<((Option<ObjectId>, String), i64)> = Vec::new();
    // The rules met since the last paragraph, which go with the next.
    let mut rules: Vec<Rule> = Vec::new();
    while let Some((id, place)) = stack.pop() {
        let Some(object) = document.object(id) else {
            continue;
        };
        if object.is_container() {
            containers.push(id);
        }
        let block = match object {
            Object::Paragraph(p) => {
                let mut place = place;
                place.rules = std::mem::take(&mut rules);
                let style = sheet.style_of(p);
                if let Some(level) = style.heading.filter(|l| (1..=6).contains(l)) {
                    let level = usize::from(level);
                    if style.numbered {
                        counters[level - 1] = counters[level - 1].saturating_add(1);
                        for (k, counter) in counters.iter_mut().enumerate().skip(level) {
                            *counter = first(k);
                        }
                        // Each level's count in its level's numbering,
                        // read as the heading's level reads numbers.
                        let number: Vec<String> = counters[..level]
                            .iter()
                            .enumerate()
                            .map(|(k, n)| headings.level(k).numbering(true).number(*n))
                            .collect();
                        let own = headings.level(level - 1);
                        if place.marker.is_none() {
                            place.marker = Some(own.reads(&number.join(".")));
                            place.gutter = place.indent;
                            place.gap = own.gap;
                        }
                    }
                    // A section starts: the series that count by section
                    // count again.
                    if level == 1 {
                        counts.retain(|((series, name), _)| {
                            series_named(sheet, *series, name)
                                .is_none_or(|n| n.restart != crate::Restart::Section)
                        });
                    }
                }
                if count && p.has_marks() {
                    for (_, note) in p.marks() {
                        let series = document
                            .block(note)
                            .map_or_else(|| sheet.footnotes(), |b| sheet.series_of(&b.props));
                        let key = (series.id, series.name.clone());
                        let n = match counts.iter_mut().find(|c| c.0 == key) {
                            Some(c) => {
                                c.1 += 1;
                                c.1
                            }
                            None => {
                                counts.push((key, 1));
                                1
                            }
                        };
                        let number = series.numbering.number(n);
                        place.marks.push((note, number.clone()));
                        notes.push(Numbered {
                            note,
                            paragraph: id,
                            number,
                        });
                    }
                }
                out.push(Entry { id, place });
                continue;
            }
            Object::Block(block) if block.kind == Kind::Rule => {
                rules.push(Rule {
                    id,
                    indent: place.indent,
                    width: place.width,
                    quotes: place.quotes.clone(),
                    quote_above: false,
                    quote_below: false,
                });
                continue;
            }
            Object::Story(story) => {
                stack.extend(story.blocks.iter().rev().map(|&c| (c, place.clone())));
                continue;
            }
            Object::Block(block) if place.path.len() >= DEEPEST => {
                stack.extend(block.children.iter().rev().map(|&c| (c, place.clone())));
                continue;
            }
            Object::Block(block) => block,
            // The stylesheet isn't in the story.
            Object::Sheet(_) | Object::Style(_) => continue,
        };
        let mut inner = place.clone();
        let ordered = matches!(block.props.get(keys::ORDERED), Some(Value::Bool(true)));
        inner.path.push(crate::flow::Ancestor {
            id,
            kind: block.kind,
            ordered,
        });
        // What a container passes on: the marker only to its first child.
        let mut children: Vec<(ObjectId, Place)> = Vec::with_capacity(block.children.len());
        match block.kind {
            Kind::List => {
                let depth = place.path.iter().filter(|a| a.kind == Kind::List).count();
                let own = match block.props.get(keys::LIST) {
                    Some(Value::Ref(id)) => Some(*id),
                    _ => None,
                };
                // The level of its definition its depth takes: its marker,
                // where it starts counting, and where it sits.
                let level = sheet.list(ordered, own).level(depth);
                let start = match block.props.get(keys::START) {
                    Some(Value::Int(n)) => *n,
                    _ => level.start,
                };
                let bullet = if level.bullet.is_empty() {
                    sheet.list(false, None).level(depth).bullet
                } else {
                    level.bullet.clone()
                };
                let numbering = level.numbering(ordered);
                inner.indent = place.indent + level.indent;
                inner.gutter = inner.indent;
                inner.gap = level.gap;
                inner.width = place.width - level.indent;
                for (i, &item) in block.children.iter().enumerate() {
                    let mut p = inner.clone();
                    // A task's box takes a bullet's place, but not a
                    // number's.
                    let task = match document.block(item).and_then(|b| b.props.get(keys::TASK)) {
                        Some(Value::Bool(done)) => Some(*done),
                        _ => None,
                    };
                    p.task = task;
                    p.marker = if numbering != Numbering::Bullet {
                        Some(level.marker(ordered, start.saturating_add(i as i64)))
                    } else if task.is_some() {
                        None
                    } else {
                        Some(bullet.clone())
                    };
                    children.push((item, p));
                }
            }
            Kind::Quote => {
                inner.quotes.push((id, place.indent));
                inner.indent = place.indent + quote_indent;
                inner.width = place.width - quote_indent;
                for (i, &c) in block.children.iter().enumerate() {
                    let mut p = inner.clone();
                    if i > 0 {
                        p.marker = None;
                        p.task = None;
                    }
                    children.push((c, p));
                }
            }
            Kind::Table => {
                inner.marker = None;
                inner.task = None;
                let rows = &block.children;
                let columns = rows
                    .iter()
                    .map(|&r| document.children(r).len())
                    .max()
                    .unwrap_or(0)
                    .max(1) as u32;
                let column_width = place.width / i64::from(columns);
                containers.extend(rows);
                for (index, &row) in rows.iter().enumerate() {
                    for (column, &cell) in document.children(row).iter().enumerate() {
                        let x = place.indent + column as i64 * column_width;
                        let mut p = inner.clone();
                        p.path.push(crate::flow::Ancestor {
                            id: row,
                            kind: Kind::Row,
                            ordered: false,
                        });
                        p.indent = x + padding;
                        p.width = (column_width - 2 * padding).max(1);
                        p.cell = Some(Cell {
                            table: id,
                            row,
                            index: index as u32,
                            last: index + 1 == rows.len(),
                            column: column as u32,
                            columns,
                            x,
                            width: column_width,
                        });
                        children.push((cell, p));
                    }
                }
            }
            // An item hands its marker on to its first block; a row out of
            // a table can't be, as rows are only ever in tables; and a rule
            // holds nothing.
            Kind::Item | Kind::Row | Kind::Rule | Kind::Note => {
                for (i, &c) in block.children.iter().enumerate() {
                    let mut p = inner.clone();
                    if i > 0 {
                        p.marker = None;
                        p.task = None;
                    }
                    children.push((c, p));
                }
            }
        }
        stack.extend(children.into_iter().rev());
    }
    if let Some(last) = out.last_mut() {
        last.place.rules_after = rules;
    }
    Flow {
        entries: out,
        containers,
        notes,
    }
}

/// The series of `sheet`'s, or the program's it takes, with this ID and
/// name.
fn series_named<'a>(
    sheet: &'a StyleSheet,
    id: Option<ObjectId>,
    name: &str,
) -> Option<&'a crate::NoteSeries> {
    sheet
        .notes
        .iter()
        .chain([sheet.footnotes(), sheet.endnotes()])
        .find(|n| n.id == id && n.name == name)
}

/// Where in `entries`, in reading order, a paragraph or a rule is: rule
/// `r` before entry `k`, entry `k` itself, or rule `r` after the last.
#[derive(Clone, Copy)]
enum At {
    Rule(usize, usize),
    Paragraph(usize),
    After(usize),
}

/// Marks where quotes start and end among `entries` and their rules, in
/// reading order: each paragraph or rule in a quote that what comes
/// before it isn't in starts it, and each in one that what comes after it
/// isn't in ends it.
fn quote_edges(entries: &mut [Entry]) {
    let mut order: Vec<At> = Vec::with_capacity(entries.len());
    for (k, e) in entries.iter().enumerate() {
        order.extend((0..e.place.rules.len()).map(|r| At::Rule(k, r)));
        order.push(At::Paragraph(k));
    }
    if let Some(last) = entries.last() {
        order.extend((0..last.place.rules_after.len()).map(At::After));
    }
    let quotes = |entries: &[Entry], at: At| -> Vec<ObjectId> {
        let list = match at {
            At::Rule(k, r) => &entries[k].place.rules[r].quotes,
            At::Paragraph(k) => &entries[k].place.quotes,
            At::After(r) => &entries[entries.len() - 1].place.rules_after[r].quotes,
        };
        list.iter().map(|q| q.0).collect()
    };
    // Whether `a` is in a quote `b` isn't in.
    let outside = |a: &[ObjectId], b: &[ObjectId]| a.iter().any(|q| !b.contains(q));
    let mut before: Vec<ObjectId> = Vec::new();
    let mut here = order
        .first()
        .map_or_else(Vec::new, |&at| quotes(entries, at));
    for i in 0..order.len() {
        let after = order
            .get(i + 1)
            .map_or_else(Vec::new, |&at| quotes(entries, at));
        let (above, below) = (outside(&here, &before), outside(&here, &after));
        match order[i] {
            At::Rule(k, r) => {
                let rule = &mut entries[k].place.rules[r];
                (rule.quote_above, rule.quote_below) = (above, below);
            }
            At::Paragraph(k) => {
                let place = &mut entries[k].place;
                (place.quote_above, place.quote_below) = (above, below);
            }
            At::After(r) => {
                let last = entries.len() - 1;
                let rule = &mut entries[last].place.rules_after[r];
                (rule.quote_above, rule.quote_below) = (above, below);
            }
        }
        before = std::mem::replace(&mut here, after);
    }
}
