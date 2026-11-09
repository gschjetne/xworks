//! Notes in the editor (M3's W4; review 65vs1375): Insert Footnote and
//! Insert Endnote put a note's mark at the caret and the caret in the note;
//! the editor has levels, the story and each note, and the caret is always
//! in one, which its paragraph says ([`Editor::level`]). Enter on a mark,
//! or a click on it, goes into its note, and Escape comes back out, after
//! the mark; Delete, Backspace and the arrow keys never cross a note's
//! edge, and a selection never spans the story and a note. W3's headers
//! and footers will be levels of their own the same way.
//!
//! In a draft, notes are shown as insets under the paragraphs whose marks
//! name them ([`weave`], `story::note_flow`): the one the caret is in, or
//! all of them with Show All Notes. On pages, footnotes go at the foot of
//! the pages their marks are on ([`paged`], `story::foot_flow`), edited
//! there.

use std::collections::{BTreeSet, HashMap};

use doc::{ObjectId, Op, Props, Value};
use story::{Entry, Numbered, Place, StyleSheet, keys};
use text::units::PIXEL;

use super::{Editor, Position, View};

/// The story's laid-out entries, `main`, with each note in `shown` woven
/// in after the unit that holds its mark, a paragraph or a table's row:
/// its blocks as an inset under that paragraph, numbered as `notes` number
/// them. Returns the entries and the notes' containers. Rules after the
/// story's last paragraph go after whatever ends it now.
pub(super) fn weave(
    document: &doc::Document,
    sheet: &StyleSheet,
    main: &[Entry],
    notes: &[Numbered],
    shown: &[ObjectId],
) -> (Vec<Entry>, Vec<ObjectId>) {
    let mut by_paragraph: HashMap<ObjectId, Vec<&Numbered>> = HashMap::new();
    for n in notes.iter().filter(|n| shown.contains(&n.note)) {
        by_paragraph.entry(n.paragraph).or_default().push(n);
    }
    let mut out: Vec<Entry> = Vec::with_capacity(main.len());
    let mut containers = Vec::new();
    let mut pending: Vec<(&Numbered, Place)> = Vec::new();
    let mut last_main = None;
    for (i, entry) in main.iter().enumerate() {
        last_main = Some(out.len());
        out.push(entry.clone());
        if let Some(list) = by_paragraph.get(&entry.id) {
            pending.extend(list.iter().map(|&n| (n, entry.place.clone())));
        }
        // A table's row pours as one block: its cells' notes after it.
        let row = entry.place.cell.map(|c| c.row);
        if row.is_some() && main.get(i + 1).and_then(|e| e.place.cell.map(|c| c.row)) == row {
            continue;
        }
        for (n, base) in pending.drain(..) {
            let flow = story::note_flow(document, sheet, n.note, &base, &n.number);
            out.extend(flow.entries);
            containers.extend(flow.containers);
        }
    }
    if let Some(k) = last_main
        && k + 1 < out.len()
    {
        let rules = std::mem::take(&mut out[k].place.rules_after);
        if let Some(last) = out.last_mut() {
            last.place.rules_after = rules;
        }
    }
    (out, containers)
}

/// The story's laid-out entries, `main`, as pages pour them: each
/// footnote among `notes` after the unit that holds its mark, to go at the
/// foot of its page, across a body `width` wide ([`story::paged`]).
/// Returns the entries and the notes' containers.
pub(super) fn paged(
    document: &doc::Document,
    sheet: &StyleSheet,
    main: &[Entry],
    notes: &[Numbered],
    width: i64,
) -> (Vec<Entry>, Vec<ObjectId>) {
    let flow = story::Flow {
        entries: main.to_vec(),
        containers: Vec::new(),
        notes: notes.to_vec(),
    };
    let paged = story::paged(document, sheet, &flow, width);
    (paged.entries, paged.containers)
}

/// The keys a note's mark doesn't take from the text it's typed into: a
/// picture's, and what makes text a link, code or Markdown kept as
/// written, which a mark isn't part of.
const NOT_ON_MARKS: [&str; 5] = [
    keys::NOTE,
    keys::LINK,
    keys::LINK_TITLE,
    keys::CODE,
    keys::SOURCE,
];

impl Editor {
    /// The level the caret is in: the note its paragraph is in, or none
    /// for the story.
    pub(super) fn level(&self) -> Option<ObjectId> {
        self.level_of(self.focus.paragraph)
    }

    /// The level paragraph `id` is in.
    pub(super) fn level_of(&self, id: ObjectId) -> Option<ObjectId> {
        self.document.note_of(id)
    }

    /// The notes to show among the story's, `notes`, in their marks'
    /// order: on pages, all of them; in a draft, the one the caret is in,
    /// or all of them with Show All Notes.
    pub(super) fn notes_shown(&self, notes: &[Numbered]) -> Vec<ObjectId> {
        let open = self.level();
        notes
            .iter()
            .map(|n| n.note)
            .filter(|&n| self.view == View::Pages || self.show_notes || Some(n) == open)
            .collect()
    }

    /// Whether the notes shown aren't the ones that should be, as when the
    /// caret went into a note or out of one in a draft.
    pub(super) fn shown_changed(&self) -> bool {
        self.notes_shown(&self.laid.notes) != self.laid.shown
    }

    /// The note the selection is, if it's exactly one note's mark.
    pub(super) fn selected_mark(&self) -> Option<ObjectId> {
        let (start, end) = self.ordered();
        if start.paragraph != end.paragraph || end.offset != start.offset + 1 {
            return None;
        }
        self.paragraph(start.paragraph)
            .marks()
            .into_iter()
            .find(|&(at, _)| at == start.offset)
            .map(|(_, note)| note)
    }

    /// The note whose mark is drawn at (`x`, `y`) in the window, if one
    /// is.
    pub(super) fn mark_at(&self, x: i64, y: i64) -> Option<ObjectId> {
        let slack = PIXEL;
        for (k, p) in self.laid.paragraphs.iter().enumerate() {
            if p.marks.is_empty() {
                continue;
            }
            for (l, line) in p.layout.lines.iter().enumerate() {
                // The paragraph's layout's top left, as this line places it.
                let (left, top) = self.line_origin(k, l);
                let baseline = top + line.baseline;
                for placed in &line.objects {
                    let Some(mark) = p.marks.iter().find(|m| m.offset == placed.offset) else {
                        continue;
                    };
                    let x0 = left + placed.x;
                    if (x0 - slack..x0 + placed.width + slack).contains(&x)
                        && (baseline - placed.height - slack..baseline + slack).contains(&y)
                    {
                        return Some(mark.note);
                    }
                }
            }
        }
        None
    }

    /// Goes into note `note`: the caret to its first paragraph's start.
    pub(super) fn enter_note(&mut self, note: ObjectId) {
        let first = self
            .document
            .subtree(note)
            .into_iter()
            .find(|&id| self.document.paragraph(id).is_some());
        if let Some(first) = first {
            self.go(
                Position {
                    paragraph: first,
                    offset: 0,
                    upstream: false,
                },
                false,
            );
        }
    }

    /// Comes out of the note the caret is in, to just after its mark;
    /// false if it's in none.
    pub(super) fn leave_note(&mut self) -> bool {
        let Some((paragraph, offset)) = self.level().and_then(|n| self.document.mark(n)) else {
            return false;
        };
        self.go(
            Position {
                paragraph,
                offset: offset + 1,
                upstream: true,
            },
            false,
        );
        true
    }

    /// The series a new note or a converted one goes in, footnotes or
    /// with `end` endnotes, and its text's style: the document's; or, where
    /// its stylesheet is from before notes, the program's, brought into it
    /// by the operations it adds to `ops`, applied to `scratch`.
    fn series_for(
        &self,
        end: bool,
        scratch: &mut doc::Document,
        ops: &mut Vec<Op>,
    ) -> (Option<ObjectId>, Option<ObjectId>) {
        let series = if end {
            self.sheet.endnotes()
        } else {
            self.sheet.footnotes()
        };
        if let Some(id) = series.id {
            return (Some(id), series.text);
        }
        let Some(spec) = self.res.stylesheets.first() else {
            return (None, None);
        };
        let program = story::new_document(spec);
        let theirs = StyleSheet::from_spec(spec);
        let theirs = if end {
            theirs.endnotes()
        } else {
            theirs.footnotes()
        };
        let Some(id) = theirs.id else {
            return (None, None);
        };
        let (more, map) = story::merge_used(scratch, &program, &BTreeSet::from([id]));
        ops.extend(more);
        (
            map.get(&id).copied(),
            theirs.text.and_then(|t| map.get(&t).copied()),
        )
    }

    /// Insert Footnote, or with `end` Insert Endnote: a note's mark at the
    /// selection's end, and the note, of one empty paragraph in its
    /// series' Note Text, the caret in it. A footnote names no series, as
    /// notes that name none are footnotes; an endnote names the sheet's
    /// Endnotes.
    pub(super) fn insert_note(&mut self, end: bool) {
        if self.unwritable() {
            return;
        }
        if self.level().is_some() {
            self.message = "A note can't hold a note".to_string();
            return;
        }
        let at = self.ordered().1;
        let mut mark: Props = self.typing_props(at);
        for key in NOT_ON_MARKS {
            mark.remove(key);
        }
        let mut scratch = self.document.clone();
        let mut ops = Vec::new();
        let (series, style) = self.series_for(end, &mut scratch, &mut ops);
        let op = story::note_op(
            &mut scratch,
            at.paragraph,
            at.offset,
            mark,
            series.filter(|_| end),
            style,
            "",
        );
        let first = match &op {
            Op::InsertNote { objects, .. } => objects.get(1).map(|o| o.0),
            _ => None,
        };
        ops.push(op);
        let name = if end { "Endnote" } else { "Footnote" };
        if self.commit(name, ops, false)
            && let Some(first) = first
        {
            self.go(
                Position {
                    paragraph: first,
                    offset: 0,
                    upstream: false,
                },
                false,
            );
        }
    }

    /// Converts the note the caret is in to an endnote, or an endnote to a
    /// footnote: its series changes (review 65vs1375), and with it where
    /// it goes and how it's numbered.
    pub(super) fn convert_note(&mut self) {
        let Some(note) = self.level() else {
            return;
        };
        if self.unwritable() {
            return;
        }
        let props = self.document.block(note).map(|b| b.props.clone());
        let is_end = props
            .as_ref()
            .is_some_and(|p| self.sheet.series_of(p).place != story::NotePlace::Page);
        let mut scratch = self.document.clone();
        let mut ops = Vec::new();
        let value = if is_end {
            None
        } else {
            self.series_for(true, &mut scratch, &mut ops)
                .0
                .map(Value::Ref)
        };
        ops.push(Op::SetBlockProp {
            block: note,
            key: keys::SERIES.to_string(),
            value,
        });
        let name = if is_end {
            "Convert to Footnote"
        } else {
            "Convert to Endnote"
        };
        let focus = self.focus;
        if self.commit(name, ops, false) {
            self.go(focus, false);
        }
    }

    /// Show All Notes, in a draft: every note open as an inset under its
    /// paragraph, or only the one the caret is in.
    pub(super) fn toggle_notes(&mut self) {
        self.show_notes = !self.show_notes;
        self.relayout(false);
    }
}
