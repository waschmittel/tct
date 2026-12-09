//! GitHub/GitLab-style footnotes: a reference `text[^label]` and a definition
//! `[^label]: note` anywhere in the text. Shared by the editor (`Ctrl+N`), the
//! read view (styling) and the PDF export (numbering, same-page placement).
//!
//! The syntax tree (`crate::syntax`, ADR-0032) finds them: a definition is a
//! line starting with `[^label]:` plus the lines that continue it (lazy
//! lines that start no other block, and paragraphs indented by four spaces
//! after a blank line); references are found in text, never in code. This
//! module numbers, renumbers and names them.

use crate::syntax::{Kind, NodeId, Tree};

/// Wrap a footnote number in the text handed to the inline parser (private-use
/// characters, stripped from user text first so they cannot be forged).
pub const OPEN: char = '\u{E000}';
pub const CLOSE: char = '\u{E001}';

/// A definition line: the label, the length in chars of the `[^label]:` marker
/// including its indent, and the note text after it.
#[cfg(test)]
pub fn def_start(line: &str) -> Option<(String, usize, String)> {
    let (label, marker) = crate::syntax::line::footnote_start(line)?;
    let chars = line[..marker].chars().count();
    Some((label, chars, line[marker..].trim().to_string()))
}

/// A reference: where it starts (row, char column), its length in chars,
/// its label.
type Ref = ((usize, usize), usize, String);

/// The references of `tree` in document order, definitions included.
fn refs_of(tree: &Tree) -> Vec<Ref> {
    tree.references()
        .map(|(id, label)| {
            let at = tree.position(tree.span(id).start);
            (at, tree.str(id).chars().count(), label.to_string())
        })
        .collect()
}

/// References in a line as (start col in chars, length in chars, label),
/// skipping code spans and the label of a definition line.
pub fn refs(line: &str) -> Vec<(usize, usize, String)> {
    refs_of(&Tree::parse(line))
        .into_iter()
        .map(|((_, col), len, label)| (col, len, label))
        .collect()
}

/// A definition and the rows it spans (inclusive).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Def {
    pub label: String,
    pub start: usize,
    pub end: usize,
    /// Note text, one entry per source line (empty for a paragraph break).
    pub lines: Vec<String>,
}

/// A definition's note text, one entry per source line (empty for a
/// paragraph break), trimmed.
pub fn note_lines(tree: &Tree, def: NodeId) -> Vec<String> {
    let rows = tree.rows_of(def);
    let start = tree.row(rows.start);
    let text = tree
        .children(start)
        .iter()
        .copied()
        .find(|&c| tree.kind(c) == &Kind::Text)
        .map_or("", |t| tree.str(t));
    std::iter::once(text.trim().to_string())
        .chain(rows.skip(1).map(|r| tree.row_str(r).trim().to_string()))
        .collect()
}

fn defs_of(tree: &Tree) -> Vec<Def> {
    tree.footnotes()
        .map(|(id, label)| {
            let rows = tree.rows_of(id);
            Def {
                label: label.to_string(),
                start: rows.start,
                end: rows.end - 1,
                lines: note_lines(tree, id),
            }
        })
        .collect()
}

pub fn definitions<S: AsRef<str>>(lines: &[S]) -> Vec<Def> {
    defs_of(&Tree::from_lines(lines))
}

/// The definition containing `row`.
pub fn definition_at<S: AsRef<str>>(lines: &[S], row: usize) -> Option<Def> {
    definitions(lines)
        .into_iter()
        .find(|d| (d.start..=d.end).contains(&row))
}

/// Position of the first reference to `label`, preferring text outside
/// definitions.
pub fn first_ref<S: AsRef<str>>(lines: &[S], label: &str) -> Option<(usize, usize)> {
    let tree = Tree::from_lines(lines);
    let find = |outside: bool| {
        tree.references()
            .find(|&(id, l)| l == label && tree.in_footnote(id) != outside)
            .map(|(id, _)| tree.position(tree.span(id).start))
    };
    find(true).or_else(|| find(false))
}

/// The number a new footnote gets: one above the highest numeric label in use.
pub fn next_number<S: AsRef<str>>(lines: &[S]) -> u64 {
    let tree = Tree::from_lines(lines);
    tree.references()
        .chain(tree.footnotes())
        .filter_map(|(_, label)| label.parse::<u64>().ok())
        .max()
        .map_or(1, |m| m + 1)
}

/// Numbered footnotes have an all-digit label; others are named.
pub fn is_numbered(label: &str) -> bool {
    !label.is_empty() && label.chars().all(|c| c.is_ascii_digit())
}

/// The result of [`renumbered`]: the new lines and the label mapping.
pub struct Renumbered {
    pub lines: Vec<String>,
    map: Vec<(String, String)>,
}

impl Renumbered {
    /// The new label for `old` (named and unknown labels stay).
    pub fn label(&self, old: &str) -> String {
        self.map
            .iter()
            .find(|(o, _)| o == old)
            .map_or_else(|| old.to_string(), |(_, n)| n.clone())
    }

    /// Relabel the references (and the definition label) of `text`.
    fn relabel_tree(&self, tree: &Tree) -> String {
        let text = tree.text();
        let mut labels: Vec<(std::ops::Range<usize>, &str)> = tree
            .references()
            .map(|(id, label)| (tree.span(id), label))
            .chain(tree.footnotes().map(|(id, label)| {
                // The marker is `[^label]:` behind the indent.
                let marker = tree.span(tree.children(tree.row(tree.rows_of(id).start))[0]);
                let start = marker.start + text[marker.clone()].find("[^").expect("a marker");
                (start..marker.end - 1, label)
            }))
            .collect();
        labels.sort_by_key(|(span, _)| span.start);
        let mut out = String::new();
        let mut at = 0;
        for (span, label) in labels {
            out.push_str(&text[at..span.start]);
            out.push_str(&format!("[^{}]", self.label(label)));
            at = span.end;
        }
        out.push_str(&text[at..]);
        out
    }

    /// Relabel the references (and the definition label) of one line.
    pub fn relabel(&self, line: &str) -> String {
        self.relabel_tree(&Tree::parse(line))
    }
}

/// A label made from highlighted text: whitespace runs become `-`, brackets
/// and carets go, at most 32 chars. `None` if nothing is left or the result
/// would be a number (those are assigned, not chosen).
pub fn label_from(text: &str) -> Option<String> {
    let cleaned: String = text
        .split_whitespace()
        .map(|w| w.replace(['[', ']', '^'], ""))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let label: String = cleaned.chars().take(32).collect();
    let label = label.trim_end_matches('-').to_string();
    (!label.is_empty() && !is_numbered(&label)).then_some(label)
}

/// Renumber the numbered footnotes of `lines` so that they ascend in the
/// order of their first reference. Only footnotes that form a pair — a label
/// with a reference *and* a definition (`new_label` counts as defined, for a
/// definition about to be added) — are renumbered, consistently in every
/// reference and definition of the label. Dangling references and unreferenced
/// definitions keep their label, and the new numbers skip those labels, so no
/// reference ever starts resolving to another footnote's definition. Named
/// labels and code stay untouched.
pub fn renumbered(lines: &[String], new_label: Option<&str>) -> Renumbered {
    fn push_new(labels: &mut Vec<String>, label: &str) {
        if !labels.iter().any(|l| l == label) {
            labels.push(label.to_string());
        }
    }

    let tree = Tree::from_lines(lines);
    // Numbered labels: referenced ones in order of first reference, and all.
    let mut referenced: Vec<String> = Vec::new();
    let mut numbered: Vec<String> = Vec::new();
    let mut defined: Vec<String> = new_label.map(String::from).into_iter().collect();
    for (_, label) in tree.references().filter(|(_, l)| is_numbered(l)) {
        push_new(&mut referenced, label);
        push_new(&mut numbered, label);
    }
    for (_, label) in tree.footnotes() {
        if is_numbered(label) {
            push_new(&mut numbered, label);
        }
        defined.push(label.to_string());
    }
    let paired: Vec<&String> = referenced.iter().filter(|l| defined.contains(l)).collect();
    // Labels left alone keep their meaning: new numbers must not land on them.
    let reserved: Vec<&String> = numbered.iter().filter(|l| !paired.contains(l)).collect();
    let mut free_numbers = (1_u64..)
        .map(|n| n.to_string())
        .filter(|n| !reserved.contains(&n));
    let map = paired
        .into_iter()
        .map(|old| (old.clone(), free_numbers.next().expect("unbounded")))
        .collect();
    let mut result = Renumbered {
        lines: Vec::new(),
        map,
    };
    let text = result.relabel_tree(&tree);
    // References never span lines, so the rows stay the rows.
    result.lines = text.split('\n').map(String::from).collect();
    result
}

/// What each reference of `lines` resolves to: the row of the definition it
/// points at (`None` if dangling). Lets tests prove that an
/// edit left every reference pointing at the same footnote.
#[cfg(test)]
pub fn resolved(lines: &[String]) -> Vec<Option<usize>> {
    let tree = Tree::from_lines(lines);
    let defs = defs_of(&tree);
    refs_of(&tree)
        .into_iter()
        .map(|(_, _, label)| defs.iter().find(|d| d.label == label).map(|d| d.start))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Vec<String> {
        text.lines().map(String::from).collect()
    }

    #[test]
    fn references_need_a_valid_label_and_skip_code() {
        let found = |s: &str| -> Vec<String> { refs(s).into_iter().map(|r| r.2).collect() };
        assert_eq!(found("a[^1] b[^my-note]."), ["1", "my-note"]);
        assert_eq!(found("`x[^1]` y[^2]"), ["2"]);
        assert!(found("[^] [^a b] [^a[b] [^^] [ ^1]").is_empty());
        assert_eq!(refs("é[^é]")[0], (1, 4, "é".into()));
    }

    #[test]
    fn references_are_code_free_as_the_read_view_sees_it() {
        let found = |s: &str| -> Vec<String> { refs(s).into_iter().map(|r| r.2).collect() };
        // An unpaired backtick opens no code span; emphasis hides nothing.
        assert_eq!(found("a ` b[^1]"), ["1"]);
        assert_eq!(found("**see[^2]** and *[^3]*"), ["2", "3"]);
        assert!(found("*a `[^4]` b*").is_empty());
        assert_eq!(
            renumbered_text("**b[^5]**\n\n[^5]: x", None),
            "**b[^1]**\n\n[^1]: x"
        );
    }

    #[test]
    fn definition_lines() {
        assert_eq!(
            def_start("[^1]: Note"),
            Some(("1".into(), 5, "Note".into()))
        );
        assert_eq!(def_start("   [^a]:x").unwrap().2, "x");
        assert_eq!(def_start("[^a]:").unwrap().2, "");
        assert!(def_start("    [^a]: code").is_none());
        assert!(def_start("[^a] no colon").is_none());
        assert!(def_start("text [^a]: x").is_none());
        // The label of a definition is not a reference; refs in its text are.
        assert_eq!(refs("[^1]: see[^2]").len(), 1);
    }

    #[test]
    fn multi_line_definitions_end_at_blank_lines_and_other_blocks() {
        let lines = v("[^a]: one  \nsecond\n\nbody\n[^b]: two\n# Head\n[^c]: three\n- item");
        let d = definitions(&lines);
        assert_eq!(d.len(), 3);
        assert_eq!((d[0].start, d[0].end), (0, 1));
        assert_eq!(d[0].lines, ["one", "second"]);
        assert_eq!((d[1].start, d[1].end), (4, 4));
        assert_eq!((d[2].start, d[2].end), (6, 6));
    }

    #[test]
    fn indented_paragraphs_continue_a_definition_across_blank_lines() {
        let lines = v("[^a]: one\n\n    para two\n\nafter");
        let d = definitions(&lines);
        assert_eq!((d[0].start, d[0].end), (0, 2));
        assert_eq!(d[0].lines, ["one", "", "para two"]);
    }

    #[test]
    fn consecutive_definitions_and_fenced_code() {
        let lines = v("[^a]: x\n[^b]: y\n```\n[^c]: z\n```");
        let labels: Vec<_> = definitions(&lines).into_iter().map(|d| d.label).collect();
        assert_eq!(labels, ["a", "b"]);
    }

    #[test]
    fn definition_at_and_first_ref() {
        let lines = v("a[^1] b\n[^2]: n\ncont\nc[^2] d[^1]\n[^1]: m");
        assert_eq!(definition_at(&lines, 2).unwrap().label, "2");
        assert!(definition_at(&lines, 0).is_none());
        assert_eq!(first_ref(&lines, "1"), Some((0, 1)));
        assert_eq!(first_ref(&lines, "2"), Some((3, 1)));
        assert_eq!(first_ref(&lines, "9"), None);
        // Only referenced from another definition: fall back to it.
        assert_eq!(first_ref(&v("[^a]: x[^b]\n[^b]: y"), "b"), Some((0, 7)));
    }

    #[test]
    fn next_number_counts_up_from_numeric_labels_only() {
        assert_eq!(next_number(&v("plain")), 1);
        assert_eq!(next_number(&v("a[^1] b[^7]\n[^3]: x\n[^name]: y")), 8);
        assert_eq!(next_number(&v("[^note]: only names")), 1);
        assert_eq!(next_number(&v("```\n[^9]\n```")), 1);
    }

    #[test]
    fn labels_from_highlighted_text() {
        assert_eq!(label_from("hello"), Some("hello".into()));
        assert_eq!(
            label_from("  two  words\n next "),
            Some("two-words-next".into())
        );
        assert_eq!(label_from("a[b]^c"), Some("abc".into()));
        assert_eq!(label_from("[^]"), None);
        assert_eq!(label_from("   "), None);
        assert_eq!(label_from("42"), None);
        let long = label_from(&"word ".repeat(20)).unwrap();
        assert_eq!(long.chars().count(), 32);
        assert!(!long.ends_with('-'));
        assert!(refs(&format!("[^{long}]")).len() == 1);
        assert_eq!(label_from("äöü ß"), Some("äöü-ß".into()));
    }

    #[test]
    fn renumbering_follows_first_reference_and_spares_names_and_code() {
        let r = |t: &str| renumbered(&v(t), None).lines.join("\n");
        assert_eq!(
            r("a[^5] b[^name] c[^2]\n[^2]: two\n[^5]: five\n[^name]: n"),
            "a[^1] b[^name] c[^2]\n[^2]: two\n[^1]: five\n[^name]: n"
        );
        assert_eq!(
            r("x[^9]\n[^9]: n\n```\n[^9]\n```"),
            "x[^1]\n[^1]: n\n```\n[^9]\n```"
        );
        assert_eq!(r("plain"), "plain");
        assert_eq!(r("  [^3]: x[^3]"), "  [^1]: x[^1]");
    }

    fn renumbered_text(text: &str, new_label: Option<&str>) -> String {
        renumbered(&v(text), new_label).lines.join("\n")
    }

    #[test]
    fn dangling_references_and_orphan_definitions_keep_their_label() {
        assert_eq!(
            renumbered_text("a[^5] b[^9]\n[^5]: five\n[^3]: orphan", None),
            "a[^1] b[^9]\n[^1]: five\n[^3]: orphan"
        );
        // Nothing paired, nothing to do.
        let t = "a[^4] b[^2]\n[^7]: x";
        assert_eq!(renumbered_text(t, None), t);
    }

    #[test]
    fn new_numbers_skip_labels_that_were_left_alone() {
        // [^1] dangles: [^5] must not become [^1], or the dangling reference
        // would suddenly point at its definition.
        assert_eq!(
            renumbered_text("a[^5] b[^1]\n[^5]: five", None),
            "a[^2] b[^1]\n[^2]: five"
        );
        assert_eq!(
            renumbered_text("a[^9] b[^1] c[^3]\n[^9]: nine\n[^2]: orphan", None),
            "a[^4] b[^1] c[^3]\n[^4]: nine\n[^2]: orphan"
        );
    }

    #[test]
    fn a_label_about_to_be_defined_counts_as_paired() {
        assert_eq!(
            renumbered_text("a[^7] b[^1]\n[^1]: one", Some("7")),
            "a[^1] b[^2]\n[^2]: one"
        );
    }

    #[test]
    fn renumbering_never_changes_what_a_reference_resolves_to() {
        let cases = [
            // More references than definitions, and the other way round.
            "a[^3] b[^1] c[^2]\n\n[^2]: two",
            "a[^2]\n\n[^1]: one\n[^2]: two\n[^3]: three\n[^4]: four",
            // Several references to one footnote, repeated and nested ones.
            "a[^2] b[^2] c[^1] d[^2]\n\n[^1]: one[^2]\n[^2]: two",
            // Duplicate definitions, leading zeros, names and code mixed in.
            "a[^02] b[^2] c[^n] `d[^2]`\n```\n[^2]: code\n```\n[^02]: zz\n[^2]: two\n[^2]: dup\n[^n]: name",
            // Collisions: the new numbers would land on dangling ones.
            "a[^4] b[^1] c[^2] d[^3]\n[^4]: four\n[^3]: three",
            "a[^9] b[^8] c[^7]\n[^7]: seven\n[^9]: nine",
            // Multi-line definitions.
            "a[^6] b[^5]\n\n[^5]: five  \nmore\n\n    para\n[^6]: six",
        ];
        for case in cases {
            let before = v(case);
            for new_label in [None, Some("99")] {
                let after = renumbered(&before, new_label).lines;
                assert_eq!(
                    resolved(&before),
                    resolved(&after),
                    "{case:?} {new_label:?}"
                );
            }
        }
    }

    #[test]
    fn renumbering_is_stable_when_applied_twice() {
        for case in [
            "a[^3] b[^1] c[^2]\n\n[^2]: two",
            "a[^4] b[^1]\n[^4]: four\n[^1]: one\n[^6]: o",
        ] {
            let once = renumbered(&v(case), None).lines;
            let twice = renumbered(&once, None).lines;
            assert_eq!(once, twice, "{case:?}");
        }
    }
}
