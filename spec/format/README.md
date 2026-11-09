# The `.xw` format

An xWorks document is one file with the extension `.xw`: an SQLite database
(docs/ARCHITECTURE.md, section 6). This is schema 4, M3's since its stage
W4, whose documents hold notes; schema 3 was M2's since its stage 9, whose
documents carry their own stylesheets, schema 2 M2's before it, and schema
1 M1's. A file of an older schema is upgraded when it's opened
("Upgrading").

## Recognizing a file

- **Application ID:** the database header's application ID is `0x78576B73`,
  "xWks" in ASCII. A file without it isn't an xWorks document.
- **Schema:** the header's user version is the schema version, here `4`.
  A reader that finds a version newer than it knows opens the file
  read-only and says so; it never writes to it, and never guesses at what
  it doesn't understand. Version 0 means a file that was never finished.

## Tables

[schema-4.sql](schema-4.sql) creates them; it is the definition, and
`store` runs it as it is. They're schema 2's and 3's tables, and
[schema-3.sql](schema-3.sql), [schema-2.sql](schema-2.sql) and
[schema-1.sql](schema-1.sql) are kept as the records of the schemas
before.

| Table | Holds |
|---|---|
| `meta` | what the document is: its `kind`, `story` |
| `log` | every transaction, in commit order: edits, continuing edits, undos and redos |
| `snapshot` | the whole document after a log entry, from time to time |
| `version` | named versions, as log positions |
| `font` | font files the document carries, by hash |
| `image` | images the document shows, by hash, with their format and the bytes they were placed from (new in schema 2) |

## The document

A snapshot holds every object of the document by ID (`doc::Object`). The
root is a story, a tree of blocks:

- a **paragraph** holds text, runs of character properties along it, and
  properties of its own, such as its style. Headings and code blocks are
  paragraphs, set apart by their style.
- a **container** (`doc::Block`) holds blocks, by kind: a **list** holds
  items, and its properties say whether it's numbered and from what; an
  **item** and a **quote** hold blocks as the story does; a **table**
  holds rows, the first its header; a **row** holds its cells, each a
  paragraph. Containers may be empty. A **rule** across the text,
  Markdown's thematic break, is a block of a kind of its own, new in
  schema 3, the sixth, after schema 2's five, which the story, an item or
  a quote holds and which holds nothing. A reader of schema 2 can't read
  a file with one, and won't try, as the schema is newer than it knows;
  nor can one built before rules came into schema 3: the kind is past
  those it knows, so the snapshot or log entry it's in doesn't read, and
  the file is refused as damaged.

A **note**, a footnote or an endnote, new in schema 4, is a block of the
seventh kind, after schema 3's six: it holds blocks as an item does, but
no notes. It's held by the paragraph whose text has its **mark**, the
character U+FFFC whose run's `note` names it by reference, as a picture's
run names its picture; the paragraph is its parent and lists no
children. Each note is named by exactly one mark, a run of one character,
and lives and dies with it: deleting the mark's text deletes the note
with everything in it, splitting and joining paragraphs carry it to the
paragraph its mark goes to, and nothing else moves it, or moves a block
into or out of it. A note's properties say what it is besides: its
`series`, a reference to the note series it's in (below), the document's
Footnotes where it names none; and `label`, the label a Markdown file's
footnote was written with.

Every object but the root names the container it's in, and is listed by
it exactly once, but a note, named by its mark; there is always a
paragraph. M1's stories were flat: schema 1's story listed paragraphs
only.

Beside the story is the document's **stylesheet** (`doc::Sheet`), new in
schema 3: a second root, listing its styles and named parts, each by ID,
in order, with properties of its own: the defaults every chain of styles
ends in (`font`, `size`, `color` and the rest), what the document shares
(`tab-interval`, `document-tabs`, and how quotes, code and tables look:
`quote-indent`, `quote-bar`, `quote-color`, `code-tint`, `code-padding`,
`table-space`, `cell-padding`, `rule`, `hairline`, `rule-color`,
`hairline-color`, `missing-picture`, `rule-space`, the room around a
rule across the text, which a sheet from before rules may lack, and
`quote-space`, the space above and below a quote, which a sheet may
lack, setting quotes off with none), and where it came from (`origin`,
the stylesheet's name, and `origin-version`, its version). A document
may have none, as a new `doc::Document` has none; one xWorks makes always
has one.

- A **style** (`doc::Style`) is of a kind (`doc::StyleKind`): a paragraph
  style, a character style or a page style, or a **named part** styles
  refer to: a face (`family`), a colour (`color`, `#rrggbb`), a layout of
  tab stops (`tabs`: each stop its kind, its position and, if it has
  one, its leader's character, `"start 1260000; end 4950000 ."`, as a
  paragraph's own stops are) or a list definition (`bullets`, `numbers`,
  `list-indent`, `marker-gap`, and for each level `k` it sets apart,
  from 1, `level-k-marker`, "bullet" or a numbering, "1", "a", "A", "i"
  or "I", `level-k-bullet`, `level-k-reads`, its number with `1` for it,
  `level-k-start`, `level-k-indent` and `level-k-gap`, each optional,
  over the definition's own) or, new in schema 4, a note series
  (`numbering`, `restart`, `place`, `reference-style`, `text-style`,
  `separator`, `most`, below). A style may be based on another of its
  kind, and sets only what differs from it; parts are based on nothing.
  No chain of bases comes back to where it started. Its `name` and `role`
  are among its properties: its name is what people see and is unique to
  nothing, its role (`body`, `heading-1`, `code`, `emphasis`, `text`,
  `page` …) what another sheet's style matches it by.
- A value naming another object is a **reference** (`doc::Value::Ref`): a
  paragraph's `style`, a run's `char-style`, or a style's `font`, `color`
  or `tabs` naming a part, whose value it then takes; or a page style
  named as the page style that follows another (`next-page`) or the one a
  break starts (`page-break-style`). A reference to nothing, or to an
  object of the wrong kind, is as if unset.
- A **page style** (M3's W2, review dkvf0b3a) holds `page-width`,
  `page-height` and `margin-top`, `margin-bottom`, `margin-left` and
  `margin-right`, each taken, where it sets none, from the page style it's
  based on, which must give it a whole page; `mirrored` (on or off), on
  for left-hand pages, the even-numbered, to have its margins the other
  way round, `margin-left` then the inside one; `page-numbers`, how its
  pages are numbered, "1", "i", "I", "a" or "A", "1" if unset; and
  `next-page`, the page style the page after one of its pages takes, its
  own, never its base's, itself if unset. The document's first page takes
  the stylesheet's first page style; each page after takes the one the
  page before names, unless a break names another. A sheet's page styles
  may number several, each with its own `role` (`page` for the pages most
  of a document is on, `first-page`, `front-matter`, `chapter-opening`);
  before W2 a sheet had one, of the role `page`.
- A paragraph, or a paragraph style, may hold a **page break**:
  `page-break`, "page" for the next page, "right" or "left" for the next
  on that side, a blank page put in where its number would put it on the
  other, or "none"; `page-break-style`, the page style that page takes, a
  reference; and `page-break-number`, the number it takes, 1 to 9 999, or
  0 to go on numbering. A paragraph's own value goes over its style's,
  key by key; where neither says, a paragraph starts no page. A table's
  cell starts none. These are properties only, which schema 3 held as it
  was.
- A **note series**, new in schema 4, is a named part notes name by their
  `series`; its role, `footnotes` or `endnotes`, is what notes naming
  none, or another sheet, take it by. It holds how its notes are numbered
  (`numbering`: "1", "a", "A", "i", "I", or "*" for the symbols \* † ‡ §
  ‖ # and then doubled), when the count starts again (`restart`:
  "document", "section", at each heading of level 1, or "page"), where its
  notes go (`place`: "page", at the foot of their marks' pages, or
  "section" or "document", after the section or the document), the
  character style of its marks' numbers (`reference-style`) and the
  paragraph style of its notes' text (`text-style`), each a reference,
  the length of the rule above a page's notes (`separator`, none if 0),
  the most of a page's body its notes may take (`most`, in thousandths),
  and the heading over notes gathered after a section or the document
  (`title`). The character style it names for its marks, or one up that
  style's chain, holds how large the marks are (`mark-size`), in
  thousandths of the size of the text each mark is in, 250 to 1 000: the
  one value relative to another (project owner, 2026-11-09, review
  n10tc38g), which no other style reads. Where none says, the program's
  sheet's is taken. It's a property, so schema 4 holds it as it was.
- Lengths are in layout units, 914 400 to the inch, as everywhere.

A **picture** is in a paragraph's text: the character U+FFFC, whose run
has the properties `picture`, the picture's ID in the `image` table
(text), `picture-alt`, what it shows in words (text), and
`picture-width` and `picture-height`, the size it's placed at in layout
units (numbers). A paragraph of one picture alone is a figure. Pictures
are kept for good, as undoing may bring back one taken out; one a file
lacks is drawn as a tint.

## Encoding

Operations and snapshots are binary (project owner, 2026-10-22, review
dfx97ttt): `doc::Op` lists and `doc::Snapshot` values, as serde writes
them in [postcard](https://postcard.jamesmunns.com/wire-format)'s wire
format 1. Integers are variable-length, strings and lists carry their
length, text is UTF-8, and text offsets count Unicode scalar values.

postcard writes an enum's variant as its position, so the order of
variants in `doc::Op`, `doc::Object`, `doc::Kind`, `doc::StyleKind` and
`doc::Value` is part of the format: new variants go at the end, and
reordering or removing one is a new schema. Schema 2 added operations on
blocks after M1's six, and containers after stories and paragraphs, so
every schema 1 value means the same in schema 2. Schema 3 added the
stylesheet and styles after containers, references after text, and four
operations after schema 2's ten: `InsertStyle`, `DeleteStyle`,
`SetStyleProp` (on a style, a part or the stylesheet) and `SetBase`; so a
schema 2 value decodes as schema 3's types, and what it says changes only
by the upgrade. Schema 4 added a note, a kind of block after schema 3's
six, a note series, a kind of style after schema 3's seven, and two
operations after schema 3's fourteen, `InsertNote`, which makes a note
with its mark, and `DeleteNote`, which unmakes one; so a schema 3 value
decodes as schema 4's types and says what it said. Tests in `store` pin
the bytes of known values.

## Opening

0. Lock the document's lock file (below), or open it read-only if
   another program holds it.
1. Check the application ID and the schema version; upgrade an older
   schema.
2. Read the latest snapshot.
3. Apply the operations of every log entry after it, in order.
4. Rebuild undo and redo from the whole log: an edit pushes onto Undo
   and clears Redo; a continuing edit joins the last edit on Undo, so they
   undo together, and clears Redo; an undo moves the last edit to Redo; a
   redo moves it back.

A snapshot or an operation that doesn't hold together is an error; the
reader never opens a document it can't vouch for.

## Upgrading

Opening a file of an older schema upgrades it in one SQLite transaction,
so it's upgraded whole or not at all:

- **From schema 1:** [upgrade-1.sql](upgrade-1.sql) adds the `image`
  table, and every snapshot and every log entry is read with schema 1's
  types, kept frozen in `store`; then it's upgraded as a schema 2 file is.
- **From schema 2:** every snapshot gains the stylesheet schema 2's
  documents were laid out in, Neutral as it was at version 1, with a
  Table Header that looks as header rows did by their place, the body's
  text in bold, frozen as objects in [upgrade-2.ron](upgrade-2.ron), at
  IDs above every ID the file has ever given out, in a snapshot or an
  operation; every snapshot's next ID goes past them. In every snapshot
  and every log entry, applied or undoing, a paragraph's `style`, which
  named its style by its name, names it by ID; a name the sheet hasn't,
  which laid out as the default style, is unset. A paragraph that's ever
  a cell of a table's first row, its header, in a snapshot or a table an
  operation inserts, names Table Header wherever its style is set to
  none or to the default style, as it laid out bold in that; schema 2's
  tables keep their shape, so that's the same in every snapshot as
  replaying the log makes it. Everything is written in schema 3's
  encoding, and the user version becomes 3. Named versions replay from the snapshots before
  them, and undo and redo take back what they did. What doesn't decode
  leaves the file as it was, and opening it is an error. Then it's
  upgraded as a schema 3 file is.
- **From schema 3:** every snapshot and every log entry is read with
  schema 4's types, which read schema 3's bytes as they were, and nothing
  is written again; the user version becomes 4. What doesn't decode
  leaves the file as it was, and opening it is an error.

Each step runs in the same SQLite transaction, so a file is upgraded from
whatever schema it was to today's whole, or not at all.

[fixtures/](fixtures/) holds files older xWorks wrote, which every later
one must open with the same text and history.

## Writing

- A new file is written whole, beside its final name, and renamed into
  place, so a file under that name is always a finished one.
- Every transaction is appended to `log` in an SQLite transaction of its
  own as it's committed: nothing is ever rewritten.
- Every 100 log entries, a snapshot is written with the entry, so opening
  never replays more than 100.
- The database runs in write-ahead-log mode with `synchronous = NORMAL`.
  A crash of the program loses nothing committed; a power cut can lose
  the last few transactions, never the file.
- A picture is written to `image` before the transaction that places it,
  so a log entry never names a picture the file lacks.
- A named version copied out is a new file of its own: the document as
  the version was, as its snapshot 0, with no log, the fonts and the
  pictures it shows.

## One writer at a time

A program writes to a document only while it holds the lock of the file
beside it named as the document is, hidden, with a dot before and
`-lock` after (`Report.xw` and `.Report.xw-lock`; on Windows the file is
hidden too), taken with the system's own advisory lock on the
whole file (`flock`, or `LockFileEx` on Windows). The holder writes a
line saying who it is ("xWorks, process 4120 on studio"), deletes the
file when it closes the document, and takes it along, still held, if it
renames or moves the document. Another program finding it locked opens
the document read-only. The system lets a lock go when its program ends,
so a lock file left by a crash holds nothing. The lock file is not part
of the document: copying a document leaves it behind.
