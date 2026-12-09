use super::*;
use crate::test_support::{MARKDOWN_VARIANTS, markdown_corpus};

/// The tree as an indented outline: kinds, and the text of leaves.
fn outline(tree: &Tree) -> String {
    fn go(tree: &Tree, id: NodeId, depth: usize, out: &mut String) {
        let kind = format!("{:?}", tree.kind(id));
        let pad = "  ".repeat(depth);
        if tree.children(id).is_empty() {
            out.push_str(&format!("{pad}{kind} {:?}\n", tree.str(id)));
        } else {
            out.push_str(&format!("{pad}{kind}\n"));
        }
        for &child in tree.children(id) {
            go(tree, child, depth + 1, out);
        }
    }
    let mut out = String::new();
    go(tree, tree.root(), 0, &mut out);
    out
}

fn is_line(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Fence
            | Kind::CodeLine
            | Kind::QuoteFence
            | Kind::CitationLine { .. }
            | Kind::Heading { .. }
            | Kind::ListItem(_)
            | Kind::FootnoteStart
            | Kind::Paragraph
            | Kind::Blank
            | Kind::TableRow { .. }
            | Kind::DelimiterRow
    )
}

fn is_container(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::Document
            | Kind::Code
            | Kind::Quote { .. }
            | Kind::Citation { .. }
            | Kind::Table { .. }
            | Kind::Footnote { .. }
    )
}

/// Lossless, gapless, properly nested.
fn assert_well_formed(tree: &Tree) {
    let text = tree.text();
    assert_eq!(tree.span(tree.root()), 0..text.len(), "{text:?}");
    for id in tree.walk() {
        let node = tree.node(id);
        let span = &node.span;
        assert!(span.start <= span.end && span.end <= text.len(), "{text:?}");
        assert!(text.is_char_boundary(span.start) && text.is_char_boundary(span.end));
        for &child in tree.children(id) {
            assert_eq!(tree.parent(child), Some(id));
        }
        let children = tree.children(id);
        if children.is_empty() {
            // Leaves are never empty, except empty lines and texts.
            assert!(
                !span.is_empty()
                    || is_line(&node.kind)
                    || matches!(node.kind, Kind::Text | Kind::Document),
                "empty {:?} in {text:?}",
                node.kind
            );
            continue;
        }
        // Children in order, inside the parent; inside a line they tile it,
        // between a container's lines only line breaks are left.
        let mut at = span.start;
        for &child in children {
            let c = tree.span(child);
            let gap = &text[at..c.start];
            if is_container(&node.kind) {
                assert!(
                    gap.chars().all(|c| c == '\n' || c == '\r'),
                    "{:?} leaves {gap:?} uncovered in {text:?}",
                    node.kind
                );
            } else {
                assert!(gap.is_empty(), "gap {gap:?} in {:?} of {text:?}", node.kind);
            }
            at = c.end;
        }
        let rest = &text[at..span.end];
        if is_container(&node.kind) {
            assert!(rest.chars().all(|c| c == '\n' || c == '\r'), "{text:?}");
        } else {
            assert!(rest.is_empty(), "{:?} ends early in {text:?}", node.kind);
        }
    }
    // One line node per row, spanning it, under a container.
    for row in 0..tree.row_count() {
        let id = tree.row(row);
        assert!(is_line(tree.kind(id)), "{:?}", tree.kind(id));
        assert_eq!(tree.str(id), tree.row_str(row));
        let parent = tree.parent(id).unwrap();
        assert!(is_container(tree.kind(parent)), "{text:?} row {row}");
        assert_eq!(tree.rows_of(id), row..row + 1);
    }
}

/// What may contain what.
fn assert_nesting(tree: &Tree) {
    for id in tree.walk() {
        let kinds: Vec<&Kind> = tree.children(id).iter().map(|&c| tree.kind(c)).collect();
        match tree.kind(id) {
            Kind::Code => assert!(
                kinds
                    .iter()
                    .all(|k| matches!(k, Kind::Fence | Kind::CodeLine))
            ),
            Kind::Quote { .. } => {
                assert_eq!(kinds[0], &Kind::QuoteFence);
                for &c in tree.children(id) {
                    for d in tree.descendants(c) {
                        let k = tree.kind(d);
                        assert!(
                            !matches!(k, Kind::Table { .. } | Kind::Quote { .. }),
                            "{k:?}"
                        );
                        assert!(!matches!(k, Kind::Citation { alert: Some(_) }), "{k:?}");
                    }
                }
            }
            Kind::Citation { .. } => {
                assert!(kinds.iter().all(|k| matches!(k, Kind::CitationLine { .. })))
            }
            Kind::Table { .. } => {
                assert!(matches!(kinds[0], Kind::TableRow { header: true }));
                assert_eq!(kinds[1], &Kind::DelimiterRow);
                assert!(
                    kinds[2..]
                        .iter()
                        .all(|k| matches!(k, Kind::TableRow { header: false }))
                );
            }
            Kind::Footnote { .. } => {
                assert_eq!(kinds[0], &Kind::FootnoteStart);
                assert!(!tree.in_footnote(id), "no definition inside a definition");
                assert!(!matches!(kinds.last(), Some(Kind::Blank)), "ends on text");
            }
            Kind::Span(Mark::Code) => assert_eq!(kinds, [&Kind::Delim, &Kind::Plain, &Kind::Delim]),
            Kind::Span(_) => {
                assert_eq!(kinds.first(), Some(&&Kind::Delim));
                assert_eq!(kinds.last(), Some(&&Kind::Delim));
                assert!(
                    kinds[1..kinds.len() - 1]
                        .iter()
                        .all(|k| matches!(k, Kind::Plain | Kind::FootnoteRef { .. }))
                );
            }
            _ => {}
        }
    }
}

#[test]
fn every_document_is_lossless_and_well_nested() {
    let mut docs = markdown_corpus();
    docs.push(MARKDOWN_VARIANTS.to_string());
    docs.extend(["", "\n", "\n\n", "a\r\nb\r\n", "```", ">>>", "|\n|-|"].map(String::from));
    for doc in &docs {
        let tree = Tree::parse(doc);
        assert_eq!(tree.row_count(), doc.lines().count());
        assert_well_formed(&tree);
        assert_nesting(&tree);
        let lines: Vec<&str> = doc.split('\n').collect();
        let tree = Tree::from_lines(&lines);
        assert_eq!(tree.row_count(), lines.len());
        assert_well_formed(&tree);
    }
}

#[test]
fn parsing_the_same_lines_gives_the_same_tree() {
    // The read view parses the text, the editor its buffer of lines.
    for doc in markdown_corpus().iter().filter(|d| !d.contains('\r')) {
        let lines: Vec<&str> = doc.lines().collect();
        assert_eq!(
            outline(&Tree::parse(doc)),
            outline(&Tree::from_lines(&lines)),
            "{doc:?}"
        );
    }
}

#[test]
fn the_variants_fixture_parses_into_this_tree() {
    insta::assert_snapshot!(outline(&Tree::parse(MARKDOWN_VARIANTS)));
}

/// The kind of every row's line node, with its parent's.
fn rows(text: &str) -> Vec<String> {
    let tree = Tree::parse(text);
    (0..tree.row_count())
        .map(|r| {
            let id = tree.row(r);
            let parent = tree.parent(id).unwrap();
            format!("{:?} in {:?}", tree.kind(id), tree.kind(parent))
        })
        .collect()
}

#[test]
fn only_backtick_fences_at_the_line_start_count() {
    assert!(line::is_fence("```"));
    assert!(line::is_fence("```rust"));
    assert!(!line::is_fence("  ```"));
    assert!(!line::is_fence("~~~"));
    assert!(!line::is_fence("``"));
}

#[test]
fn code_fences_win_over_everything_and_run_to_the_end_unclosed() {
    let tree = Tree::parse("```\n>>>\n| a |\n|---|\n# x\n```\n> y\n```\n[^1]: z");
    assert_eq!(
        tree.code_rows(),
        [true, true, true, true, true, true, false, true, true]
    );
    // Only ``` at the line start: indented fences and ~~~ are text.
    let tree = Tree::parse("  ```\n~~~\nx");
    assert_eq!(tree.code_rows(), [false; 3]);
}

#[test]
fn code_inside_a_multiline_quote_runs_through_its_fence() {
    let r = rows(">>>\n```\n>>>\n```\n>>>\nafter");
    assert_eq!(r[1], "Fence in Code");
    assert_eq!(r[2], "CodeLine in Code");
    assert_eq!(r[4], "QuoteFence in Quote { alert: None }");
    assert_eq!(r[5], "Paragraph in Document");
    let tree = Tree::parse(">>>\n```\n>>>\n```\n>>>\nafter");
    let code = tree.parent(tree.row(1)).unwrap();
    assert!(matches!(
        tree.kind(tree.parent(code).unwrap()),
        Kind::Quote { .. }
    ));
}

#[test]
fn multiline_quotes_open_with_a_fence_and_close_with_a_bare_one() {
    let r = rows(">>> [!tip]\n>>> [!note]\n| a |\n|---|\n> c\n>>>\nx\n>>>");
    assert_eq!(r[0], "QuoteFence in Quote { alert: Some(Tip) }");
    // Inside: an alert fence is text, tables are text, citations no alerts.
    assert_eq!(r[1], "Paragraph in Quote { alert: Some(Tip) }");
    assert_eq!(r[2], "Paragraph in Quote { alert: Some(Tip) }");
    assert_eq!(
        r[4],
        "CitationLine { depth: 1 } in Citation { alert: None }"
    );
    assert_eq!(r[5], "QuoteFence in Quote { alert: Some(Tip) }");
    // An unclosed quote runs to the end.
    assert_eq!(r[7], "QuoteFence in Quote { alert: None }");
    let tree = Tree::parse("  >>>  \nx");
    assert!(tree.in_quote(1));
}

#[test]
fn citation_runs_are_alerts_by_their_first_line_only() {
    let r = rows("> [!note]\n> one\n>\n> - item\nafter\n> text\n> [!tip]\n>> [!tip]");
    assert_eq!(
        r[0],
        "CitationLine { depth: 1 } in Citation { alert: Some(Note) }"
    );
    assert_eq!(
        r[3],
        "CitationLine { depth: 1 } in Citation { alert: Some(Note) }"
    );
    assert_eq!(r[4], "Paragraph in Document");
    assert_eq!(
        r[6],
        "CitationLine { depth: 1 } in Citation { alert: None }"
    );
    assert_eq!(
        r[7],
        "CitationLine { depth: 2 } in Citation { alert: None }"
    );
    // Code ends a run: the next `>` line starts a new one, so it can be an alert.
    let r = rows("> a\n```\nx\n```\n> [!note]\n> b");
    assert_eq!(
        r[4],
        "CitationLine { depth: 1 } in Citation { alert: Some(Note) }"
    );
    // Nested citation starts are no alerts; `>=` is no citation.
    assert_eq!(
        rows(">> [!note]")[0],
        "CitationLine { depth: 2 } in Citation { alert: None }"
    );
    assert_eq!(rows(">= 5")[0], "Paragraph in Document");
}

#[test]
fn a_citation_holds_its_title_tag_or_its_rest_as_a_line() {
    let tree = Tree::parse("  > [!warning] \n> - item\n> # head\n>");
    let kinds = |row: usize| -> Vec<Kind> {
        let id = tree.row(row);
        tree.children(id)
            .iter()
            .map(|&c| tree.kind(c).clone())
            .collect()
    };
    assert_eq!(
        kinds(0),
        [Kind::Indent, Kind::Marker, Kind::AlertTag(Alert::Warning)]
    );
    assert_eq!(tree.str(tree.children(tree.row(0))[2]), "[!warning] ");
    let body = tree.children(tree.row(1))[1];
    assert_eq!(tree.kind(body), &Kind::ListItem(ListMarker::Bullet('-')));
    let body = tree.children(tree.row(2))[1];
    assert_eq!(tree.kind(body), &Kind::Heading { level: 1 });
    assert_eq!(kinds(3), [Kind::Marker]);
}

#[test]
fn tables_need_a_delimiter_row_and_end_at_the_first_other_line() {
    let r = rows("| a | b |\n|---|--:|\n| 1 | 2 |\nafter\n| no |\n| rule |");
    assert_eq!(r[0], "TableRow { header: true } in Table { matrix: false }");
    assert_eq!(r[1], "DelimiterRow in Table { matrix: false }");
    assert_eq!(
        r[2],
        "TableRow { header: false } in Table { matrix: false }"
    );
    assert_eq!(r[3], "Paragraph in Document");
    assert_eq!(r[4], "Paragraph in Document");
    // The header is the line above the first delimiter row.
    let r = rows("| x |\n| a |\n|---|");
    assert_eq!(r[0], "Paragraph in Document");
    assert_eq!(r[1], "TableRow { header: true } in Table { matrix: false }");
    assert_eq!(
        rows("|  | x |\n|---|---|")[0],
        "TableRow { header: true } in Table { matrix: true }"
    );
}

#[test]
fn table_rows_are_pipes_and_cells_parsed_on_their_own() {
    let tree = Tree::parse("  | **a | b** | c \\| d |\n|---|---|---|");
    let row = tree.row(0);
    let parts: Vec<(String, &str)> = tree
        .children(row)
        .iter()
        .map(|&c| (format!("{:?}", tree.kind(c)), tree.str(c)))
        .collect();
    assert_eq!(
        parts,
        [
            ("Indent".into(), "  "),
            ("Pipe".into(), "|"),
            ("Cell".into(), " **a "),
            ("Pipe".into(), "|"),
            ("Cell".into(), " b** "),
            ("Pipe".into(), "|"),
            ("Cell".into(), " c \\| d "),
            ("Pipe".into(), "|"),
        ]
    );
    // Emphasis does not reach across a pipe.
    assert!(
        tree.walk()
            .all(|id| !matches!(tree.kind(id), Kind::Span(_)))
    );
}

#[test]
fn footnote_definitions_continue_lazily_and_with_indented_paragraphs() {
    let text = "[^a]: one\nlazy\n  - indented item\n\n    para\n\nafter\n[^b]: two\n# head";
    let tree = Tree::parse(text);
    let defs: Vec<(&str, Range<usize>)> = tree
        .footnotes()
        .map(|(id, label)| (label, tree.rows_of(id)))
        .collect();
    assert_eq!(defs, [("a", 0..5), ("b", 7..8)]);
    let r = rows(text);
    assert_eq!(r[2], "ListItem(Bullet('-')) in Footnote { label: \"a\" }");
    assert_eq!(r[3], "Blank in Footnote { label: \"a\" }");
    assert_eq!(r[5], "Blank in Document");
    assert_eq!(r[8], "Heading { level: 1 } in Document");
}

#[test]
fn footnote_definitions_end_at_block_starts_fences_and_other_definitions() {
    for (text, rows) in [
        ("[^a]: x\n[^b]: y", 0..1),
        ("[^a]: x\n```\ncode", 0..1),
        ("[^a]: x\n> quote", 0..1),
        ("[^a]: x\n- item", 0..1),
        ("[^a]: x\n1. item", 0..1),
        ("[^a]: x\n#tag", 0..1),
        ("[^a]: x\n  >>>\nq", 0..1),
        ("[^a]: x\n\nnot indented", 0..1),
        ("[^a]: x\n  > lazy quote", 0..2),
        ("[^a]: x\n| a |\n|---|", 0..3),
    ] {
        let tree = Tree::parse(text);
        let (id, _) = tree.footnotes().next().unwrap();
        assert_eq!(tree.rows_of(id), rows, "{text:?}");
    }
    // Inside a quote, the quote's end ends the definition too.
    let tree = Tree::parse(">>>\n[^a]: x\n    >>>\nafter");
    let (id, _) = tree.footnotes().next().unwrap();
    assert_eq!(tree.rows_of(id), 1..2);
    assert!(!tree.in_quote(3));
    // No definitions in code; four spaces make it a lazy line, not a definition.
    assert_eq!(Tree::parse("```\n[^a]: x\n```").footnotes().count(), 0);
    assert_eq!(Tree::parse("    [^a]: x").footnotes().count(), 0);
}

#[test]
fn lines_are_headings_list_items_blanks_or_paragraphs() {
    let r = rows("# h\n####### seven\n#tag\n- a\n* b\n  12. c\n+1. odd\n-x\n \n");
    assert_eq!(r[0], "Heading { level: 1 } in Document");
    assert_eq!(r[1], "Paragraph in Document");
    assert_eq!(r[2], "Paragraph in Document");
    assert_eq!(r[3], "ListItem(Bullet('-')) in Document");
    assert_eq!(r[4], "ListItem(Bullet('*')) in Document");
    assert_eq!(r[5], "ListItem(Numbered(12)) in Document");
    // `u64` parsing takes a sign, as it always has.
    assert_eq!(r[6], "ListItem(Numbered(1)) in Document");
    assert_eq!(r[7], "Paragraph in Document");
    assert_eq!(r[8], "Blank in Document");
}

/// `(kind, text)` of the inline leaves and spans under row 0's text.
fn inline_of(text: &str) -> Vec<String> {
    let tree = Tree::parse(text);
    tree.descendants(tree.row(0))
        .filter(|&id| {
            matches!(
                tree.kind(id),
                Kind::Span(_) | Kind::FootnoteRef { .. } | Kind::Plain
            )
        })
        .map(|id| format!("{:?} {:?}", tree.kind(id), tree.str(id)))
        .collect()
}

#[test]
fn references_count_in_text_and_emphasis_but_not_in_code() {
    assert_eq!(
        inline_of("a[^1] **b[^2]** `c[^3]` [^bad ref]"),
        [
            "Plain \"a\"",
            "FootnoteRef { label: \"1\" } \"[^1]\"",
            "Plain \" \"",
            "Span(Bold) \"**b[^2]**\"",
            "Plain \"b\"",
            "FootnoteRef { label: \"2\" } \"[^2]\"",
            "Plain \" \"",
            "Span(Code) \"`c[^3]`\"",
            "Plain \"c[^3]\"",
            "Plain \" [^bad ref]\"",
        ]
    );
    // A code span inside emphasis hides its reference; an unpaired backtick does not.
    let refs = |text: &str| Tree::parse(text).references().count();
    assert_eq!(refs("*a `[^1]` b*"), 0);
    assert_eq!(refs("a ` [^1]"), 1);
    // A definition's label is no reference; references in its note are.
    assert_eq!(refs("[^1]: see[^2]"), 1);
}

#[test]
fn positions_are_rows_and_char_columns() {
    let tree = Tree::parse("é[^é]\n日本\n");
    let at = |row, col| Pos::new(row, CharCol::new(col));
    assert_eq!(tree.position(0), at(0, 0));
    assert_eq!(tree.position(2), at(0, 1));
    assert_eq!(tree.position(tree.text().find('本').unwrap()), at(1, 1));
    let (r, _) = tree.references().next().unwrap();
    assert_eq!(tree.position(tree.span(r).start), at(0, 1));
}

#[test]
fn every_char_boundary_of_a_line_maps_to_its_position_and_back() {
    for doc in markdown_corpus() {
        let tree = Tree::parse(&doc);
        let mut last = Pos::default();
        for row in 0..tree.row_count() {
            let line = tree.row_str(row);
            let start = line.as_ptr() as usize - doc.as_ptr() as usize;
            let ends = line.char_indices().map(|(i, _)| i).chain([line.len()]);
            for at in ends {
                let pos = tree.position(start + at);
                assert_eq!(pos.row, row, "{doc:?}");
                assert_eq!(pos.col.byte_in(line), at, "{doc:?}");
                assert!(pos >= last, "{doc:?}: byte {at} of row {row} went back");
                last = pos;
            }
        }
    }
}

#[test]
fn the_editor_buffer_keeps_its_empty_lines() {
    let tree = Tree::from_lines(&["- a", ""]);
    assert_eq!(tree.row_count(), 2);
    assert_eq!(tree.kind(tree.row(1)), &Kind::Blank);
    let tree = Tree::from_lines(&[""]);
    assert_eq!(tree.row_count(), 1);
    assert_eq!(Tree::parse("").row_count(), 0);
}
