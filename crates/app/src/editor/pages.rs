//! The inspector's Page tab (M3's W2; docs/ARCHITECTURE.md, section 6,
//! "Write's pages, notes and fields"): where the caret's paragraph starts
//! a page, as its own break or its style's says, its own shown as its
//! own, as direct formatting is; and the page style the tab edits, the
//! one the caret's page has unless another is chosen there: its size, its
//! sides, how its pages are numbered, the style that follows it, and its
//! margins.

use chrome::{Arg, Choice, Control, ControlKind, InspectorTab, Length, Row, Section};
use doc::{ObjectId, Op, Value};
use story::{Numbering, Side, keys};
use text::units::MILLIMETRE;

use super::{Editor, View};

/// The ways a paragraph starts a page, as the inspector offers them: each
/// as [`keys::PAGE_BREAK`] holds it, and what it's called.
pub(super) const STARTS: [(&str, &str); 4] = [
    ("none", "No new page"),
    ("page", "The next page"),
    ("right", "A right-hand page"),
    ("left", "A left-hand page"),
];

/// The ways a page style numbers its pages, as the inspector offers them.
pub(super) const NUMBERINGS: [Numbering; 5] = [
    Numbering::Decimal,
    Numbering::LowerRoman,
    Numbering::UpperRoman,
    Numbering::LowerAlpha,
    Numbering::UpperAlpha,
];

/// How numbering `n` reads, as the inspector shows it: "i, ii, iii".
pub(super) fn numbering_label(n: Numbering) -> String {
    (1..=3).map(|i| n.number(i)).collect::<Vec<_>>().join(", ")
}

fn control(command: &str, args: Vec<Arg>, enabled: bool, kind: ControlKind) -> Control {
    Control {
        command: command.to_string(),
        args,
        enabled,
        name: None,
        kind,
    }
}

fn row(label: &str, controls: Vec<Control>) -> Row {
    Row {
        label: label.to_string(),
        controls,
    }
}

fn note(text: &str) -> Control {
    control(
        "",
        Vec::new(),
        true,
        ControlKind::Note {
            text: text.to_string(),
        },
    )
}

fn choice(choices: Vec<Choice>, selected: Option<usize>) -> ControlKind {
    ControlKind::Choice {
        choices,
        selected,
        plain: false,
    }
}

fn id_arg(id: ObjectId) -> Arg {
    Arg::Int(id.0 as i64)
}

impl Editor {
    /// The page style of the page the caret is on, if the window shows
    /// pages; a draft's caret is on none.
    fn caret_page_style(&self) -> Option<ObjectId> {
        if self.view != View::Pages {
            return None;
        }
        let page = self.laid.pages.get(self.caret_page())?;
        self.sheet.pages.get(page.style)?.id
    }

    /// The page style the Page tab edits: the one chosen there, while
    /// it's one of the document's; otherwise the caret's page's, or in a
    /// draft the one most pages take; or the first.
    pub(crate) fn page_tab_style(&self) -> Option<ObjectId> {
        self.page_tab
            .filter(|&id| self.sheet.page_index(id).is_some())
            .or_else(|| self.caret_page_style())
            .or_else(|| self.sheet.settled_page().id)
            .or_else(|| self.sheet.page().id)
    }

    /// A page style's name.
    fn page_name(&self, id: ObjectId) -> String {
        match self
            .document
            .style(id)
            .and_then(|s| s.props.get(keys::NAME))
        {
            Some(Value::Text(name)) => name.clone(),
            _ => String::new(),
        }
    }

    /// The document's page styles that resolve, in order: each one's ID
    /// and name.
    fn page_styles(&self) -> Vec<(ObjectId, String)> {
        self.sheet
            .pages
            .iter()
            .filter_map(|p| p.id)
            .map(|id| (id, self.page_name(id)))
            .collect()
    }

    /// Sets the selected paragraphs' own `key` to `value`, as one step
    /// named `name`: those that aren't a table's cells, which start no
    /// page.
    fn set_breaks(&mut self, name: &str, key: &str, value: Option<Value>) {
        let ops: Vec<Op> = self
            .selected_paragraphs()
            .into_iter()
            .filter(|&p| !crate::blocks::is_cell(&self.document, p))
            .filter(|&p| self.paragraph(p).props.get(key) != value.as_ref())
            .map(|paragraph| Op::SetParaProp {
                paragraph,
                key: key.to_string(),
                value: value.clone(),
            })
            .collect();
        if ops.is_empty() && !self.selected_paragraphs().is_empty() {
            let caret = self.focus.paragraph;
            if crate::blocks::is_cell(&self.document, caret) {
                self.message = "A table's cell can't start a page".to_string();
            }
        }
        self.commit(name, ops, false);
    }

    /// Runs one of the Page tab's commands with `args`; false if `id`
    /// isn't one. The selected paragraphs' own break: whether they start a
    /// page and which, or "style" to take their style's whole; its page
    /// style, by ID or name, 0 for the chain's; whether the numbers
    /// continue or restart, and from what, typed. And the page style the
    /// tab edits, by ID or name, 0 for the caret's page's.
    pub(super) fn page_command(&mut self, id: &str, args: &[Arg]) -> bool {
        let text = |i: usize| args.get(i).and_then(Arg::text).map(str::to_string);
        // A page style by ID, or by name, as a script may give it.
        let page = |i: usize| match args.get(i) {
            Some(Arg::Text(name)) => self
                .page_styles()
                .into_iter()
                .find(|(_, n)| n == name)
                .map(|(id, _)| id),
            other => other
                .and_then(Arg::int)
                .and_then(|n| u64::try_from(n).ok())
                .filter(|&n| n > 0)
                .map(ObjectId),
        };
        match id {
            "page-tab-style" => self.page_tab = page(0),
            "page-break-side" => {
                let Some(code) = text(0) else { return true };
                if code == "style" {
                    self.take_style_break();
                    return true;
                }
                if code != "none" && Side::of(&code).is_none() {
                    return true;
                }
                self.set_breaks("Page Break", keys::PAGE_BREAK, Some(Value::Text(code)));
            }
            "page-break-style" => {
                let value = page(0)
                    .filter(|&s| self.sheet.page_index(s).is_some())
                    .map(Value::Ref);
                self.set_breaks("Page Break", keys::PAGE_BREAK_STYLE, value);
            }
            "page-break-numbers" => {
                let p = self.paragraph(self.focus.paragraph);
                let style = self.sheet.style_of(p).page_break_number;
                let value = match text(0).as_deref() {
                    // Continuing, over a style that restarts them, is 0.
                    Some("continue") => style.map(|_| Value::Int(0)),
                    Some("restart") => Some(Value::Int(style.unwrap_or(1))),
                    _ => return true,
                };
                self.set_breaks("Page Numbers", keys::PAGE_BREAK_NUMBER, value);
            }
            "page-break-number" => {
                let typed = text(0).unwrap_or_default();
                match typed.trim().parse::<i64>() {
                    Ok(n) if (1..=story::styles::MOST_PAGE_NUMBER).contains(&n) => {
                        self.set_breaks(
                            "Page Numbers",
                            keys::PAGE_BREAK_NUMBER,
                            Some(Value::Int(n)),
                        );
                    }
                    _ => {
                        self.message = format!(
                            "Pages restart at a number from 1 to {}",
                            story::styles::MOST_PAGE_NUMBER
                        );
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// Takes the selected paragraphs' own break away, every part of it,
    /// so they start a page as their style says, if it does.
    fn take_style_break(&mut self) {
        let ops: Vec<Op> = self
            .selected_paragraphs()
            .into_iter()
            .flat_map(|paragraph| {
                let p = self.paragraph(paragraph);
                keys::PAGE_BREAKS
                    .iter()
                    .filter(|k| p.props.contains_key(**k))
                    .map(move |k| Op::SetParaProp {
                        paragraph,
                        key: k.to_string(),
                        value: None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        self.commit("Page Break", ops, false);
    }

    /// The Page tab: where the caret's paragraph starts a page, and the
    /// page style the tab edits, with its margins.
    pub(super) fn page_tab(&self) -> InspectorTab {
        let mut sections = vec![self.break_section()];
        sections.extend(self.page_style_sections());
        InspectorTab {
            title: "Page".to_string(),
            sections,
        }
    }

    /// Where the caret's paragraph starts a page: whether it does and
    /// which, in what page style, and its numbers, as its own break or its
    /// style's says; and whose they are, its own to take away.
    fn break_section(&self) -> Section {
        let writable = self.writable();
        let id = self.focus.paragraph;
        let title = "Page break".to_string();
        if crate::blocks::is_cell(&self.document, id) {
            return Section {
                title,
                rows: vec![row("", vec![note("A table's cell starts no page")])],
            };
        }
        let p = self.paragraph(id);
        let style = self.sheet.style_of(p);
        let resolved = story::page_break(p, &self.sheet);
        let side = resolved.map_or("none", |b| b.side.code());
        let mut rows = vec![row(
            "Starts",
            vec![control(
                "page-break-side",
                Vec::new(),
                writable,
                choice(
                    STARTS
                        .iter()
                        .map(|(code, label)| Choice::new(Arg::Text(code.to_string()), *label))
                        .collect(),
                    STARTS.iter().position(|(code, _)| *code == side),
                ),
            )],
        )];
        if let Some(b) = resolved {
            let pages = self.page_styles();
            let mut styles = vec![Choice::new(Arg::Int(0), "Next style")];
            styles.extend(
                pages
                    .iter()
                    .map(|(id, name)| Choice::new(id_arg(*id), name.clone())),
            );
            let named = b
                .style
                .and_then(|s| self.sheet.pages.get(s))
                .and_then(|s| s.id);
            rows.push(row(
                "In",
                vec![control(
                    "page-break-style",
                    Vec::new(),
                    writable,
                    choice(
                        styles,
                        match named {
                            None => Some(0),
                            Some(n) => pages.iter().position(|(id, _)| *id == n).map(|i| i + 1),
                        },
                    ),
                )],
            ));
            rows.push(row(
                "Numbers",
                vec![control(
                    "page-break-numbers",
                    Vec::new(),
                    writable,
                    choice(
                        vec![
                            Choice::new(Arg::Text("continue".to_string()), "Go on"),
                            Choice::new(Arg::Text("restart".to_string()), "Restart"),
                        ],
                        Some(usize::from(b.number.is_some())),
                    ),
                )],
            ));
            if let Some(n) = b.number {
                rows.push(row(
                    "From",
                    vec![control(
                        "page-break-number",
                        Vec::new(),
                        writable,
                        ControlKind::Text {
                            value: n.to_string(),
                        },
                    )],
                ));
            }
        }
        // Whose it is: the paragraph's own, shown as its own, as direct
        // formatting is, to take away for its style's; or its style's.
        let own = keys::PAGE_BREAKS.iter().any(|k| p.props.contains_key(*k));
        if own {
            rows.push(row(
                "Its own",
                vec![
                    note("this paragraph's"),
                    control(
                        "page-break-side",
                        vec![Arg::Text("style".to_string())],
                        writable,
                        ControlKind::Button {
                            label: format!("Take {}'s", style.name),
                            icon: Some("x".to_string()),
                        },
                    ),
                ],
            ));
        } else if resolved.is_some() {
            rows.push(row(
                "From",
                vec![note(&format!("{}, its style", style.name))],
            ));
        }
        Section { title, rows }
    }

    /// The page style the tab edits: which, chosen from the document's;
    /// its size, sides, numbers and the style that follows it; and its
    /// margins, inside and outside where it mirrors them.
    fn page_style_sections(&self) -> Vec<Section> {
        let unit = self.res.settings.units();
        let edited = self.page_tab_style();
        let writable = self.writable() && edited.is_some();
        let page = edited
            .and_then(|id| self.sheet.page_index(id))
            .and_then(|k| self.sheet.pages.get(k).copied())
            .unwrap_or_else(|| self.sheet.page());
        let pages = self.page_styles();
        let style_row = vec![control(
            "page-tab-style",
            Vec::new(),
            !pages.is_empty(),
            choice(
                pages
                    .iter()
                    .map(|(id, name)| Choice::new(id_arg(*id), name.clone()))
                    .collect(),
                pages.iter().position(|(id, _)| Some(*id) == edited),
            ),
        )];
        // Whether it's the caret's page's, and the way back to it if not.
        let caret = self.caret_page_style();
        let whose = if caret.is_some() && edited == caret {
            row("", vec![note("The style of the caret's page")])
        } else {
            row(
                "",
                vec![control(
                    "page-tab-style",
                    vec![Arg::Int(0)],
                    caret.is_some(),
                    ControlKind::Button {
                        label: "Back to the caret's page's".to_string(),
                        icon: None,
                    },
                )],
            )
        };
        let sizes = super::styling::PAGE_SIZES;
        let size = sizes.iter().position(|(_, w, h)| {
            (w - page.width).abs() < MILLIMETRE && (h - page.height).abs() < MILLIMETRE
        });
        let with = |key: &str| {
            let mut args: Vec<Arg> = edited.map(id_arg).into_iter().collect();
            args.push(Arg::Text(key.to_string()));
            args
        };
        let next = pages
            .iter()
            .position(|(id, _)| self.sheet.pages.get(page.next).and_then(|p| p.id) == Some(*id));
        let style = Section {
            title: "Page style".to_string(),
            rows: vec![
                row("Style", style_row),
                whose,
                row(
                    "Size",
                    vec![control(
                        "page-size",
                        Vec::new(),
                        writable,
                        choice(
                            sizes
                                .iter()
                                .map(|(name, ..)| Choice::new(Arg::Text(name.to_string()), *name))
                                .collect(),
                            size,
                        ),
                    )],
                ),
                row(
                    "Sides",
                    vec![control(
                        "style-option",
                        with(keys::MIRRORED),
                        writable,
                        choice(
                            vec![
                                Choice::new(Arg::Text("off".to_string()), "Alike"),
                                Choice::new(Arg::Text("on".to_string()), "Mirrored"),
                            ],
                            Some(usize::from(page.mirrored)),
                        ),
                    )],
                ),
                row(
                    "Numbers",
                    vec![control(
                        "style-set",
                        with(keys::PAGE_NUMBERS),
                        writable,
                        choice(
                            NUMBERINGS
                                .iter()
                                .map(|n| {
                                    Choice::new(
                                        Arg::Text(n.code().to_string()),
                                        numbering_label(*n),
                                    )
                                })
                                .collect(),
                            NUMBERINGS.iter().position(|n| *n == page.numbers),
                        ),
                    )],
                ),
                row(
                    "Then",
                    vec![control(
                        "style-set",
                        with(keys::NEXT_PAGE),
                        writable,
                        choice(
                            pages
                                .iter()
                                .map(|(id, name)| Choice::new(id_arg(*id), name.clone()))
                                .collect(),
                            next,
                        ),
                    )],
                ),
            ],
        };
        let margin = |label: &str, side: &str, value: i64| {
            control(
                "page-margin",
                vec![Arg::Text(side.to_string())],
                writable,
                ControlKind::Length {
                    value: Some(Length { value, unit }),
                    prefix: label.to_string(),
                    plain: false,
                },
            )
        };
        let mut rows = vec![row(
            "Top",
            vec![
                margin("↑", "top", page.top),
                margin("↓", "bottom", page.bottom),
            ],
        )];
        if page.mirrored {
            rows.push(row("Inside", vec![margin("", "left", page.left)]));
            rows.push(row("Outside", vec![margin("", "right", page.right)]));
        } else {
            rows.push(row(
                "Sides",
                vec![
                    margin("←", "left", page.left),
                    margin("→", "right", page.right),
                ],
            ));
        }
        vec![
            style,
            Section {
                title: "Margins".to_string(),
                rows,
            },
        ]
    }
}
