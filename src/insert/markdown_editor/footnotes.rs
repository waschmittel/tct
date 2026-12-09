//! `Ctrl+N` in the description editor: insert a footnote reference and its
//! definition (ADR-0017). The footnote syntax itself is `crate::footnote`.

use tui_textarea::TextArea;

use crate::footnote;
use crate::insert::table_edit;
use crate::text_units::{CharCol, Cursor, Pos};

/// Insert a footnote reference and add its empty definition, with the cursor
/// behind it: a numbered one among the numbered definitions by its number, any
/// other at the very bottom. Without a selection the reference is the next
/// number (numbered footnotes are renumbered to ascend by first reference);
/// highlighted text stays and is named after instead (`[^two-words]`, inserted
/// behind it). A name that is already defined just jumps to that definition.
/// Definitions form one block at the end; anything else gets a blank line first.
pub(super) fn insert_footnote(ta: &mut TextArea<'static>) {
    let selected = selection_end_and_text(ta);
    ta.cancel_selection();
    let named = selected.and_then(|(end, text)| {
        let label = footnote::label_from(&text)?;
        ta.jump(end);
        Some(label)
    });

    let label = match named {
        Some(label) => {
            leave_reference(ta);
            ta.insert_str(format!("[^{label}]"));
            table_edit::reformat_at_cursor(ta);
            label
        }
        None => insert_numbered_reference(ta),
    };

    if let Some(def) = footnote::definitions(ta.lines())
        .into_iter()
        .find(|d| d.label == label)
    {
        ta.jump(Pos::new(def.end, ta.line_end(def.end)));
        return;
    }

    if !place_numbered_definition(ta, &label) {
        append_definition(ta, &label);
    }
}

/// The selection's end and its text, lines joined by spaces.
fn selection_end_and_text(ta: &TextArea<'static>) -> Option<(Pos, String)> {
    let (start, end) = ta.selection()?;
    let lines = ta.lines();
    let (first, last) = (&lines[start.row], &lines[end.row]);
    let text = if start.row == end.row {
        first[start.col.byte_in(first)..end.col.byte_in(first)].to_string()
    } else {
        let middle = lines[start.row + 1..end.row].join(" ");
        format!(
            "{} {middle} {}",
            &first[start.col.byte_in(first)..],
            &last[..end.col.byte_in(last)]
        )
    };
    Some((end, text))
}

/// Add the empty definition `[^label]: ` at the very end, cursor behind it:
/// trailing blank lines go, and a blank line separates it from text above
/// (not from definitions, which form one block).
fn append_definition(ta: &mut TextArea<'static>, label: &str) {
    let lines = ta.lines();
    let last = lines
        .iter()
        .rposition(|l| !l.trim().is_empty())
        .unwrap_or(0);
    if last + 1 < lines.len() {
        // Trailing blank lines make way for the definition (and their breaks).
        let chars = lines[last + 1..]
            .iter()
            .map(|l| CharCol::count(l) + CharCol::new(1))
            .sum();
        ta.jump(Pos::new(last, ta.line_end(last)));
        ta.delete_chars(chars);
    }
    let lines = ta.lines();
    let last = lines.len() - 1;
    let in_defs = footnote::definitions(lines)
        .last()
        .is_some_and(|d| d.end == last);
    ta.jump(Pos::new(last, ta.line_end(last)));
    let gap = if in_defs { "\n" } else { "\n\n" };
    ta.insert_str(format!("{gap}[^{label}]: "));
}

/// A cursor inside an existing `[^x]` would split it: move behind it.
fn leave_reference(ta: &mut TextArea<'static>) {
    let Pos { row, col } = ta.pos();
    let inside = footnote::refs(&ta.lines()[row])
        .into_iter()
        .find(|&(start, len, _)| start < col && col < start + len);
    if let Some((start, len, _)) = inside {
        ta.jump(Pos::new(row, start + len));
    }
}

/// Put the empty definition of a numbered footnote among the other numbered
/// definitions, where its number belongs: right behind the definition with the
/// highest smaller number, else in front of the one with the lowest larger
/// number. Cursor behind the new `[^n]: `. Returns false (nothing done) for a
/// named footnote or when there is no numbered definition to line up with.
fn place_numbered_definition(ta: &mut TextArea<'static>, label: &str) -> bool {
    let Ok(n) = label.parse::<u64>() else {
        return false;
    };
    let numbered: Vec<(u64, footnote::Def)> = footnote::definitions(ta.lines())
        .into_iter()
        .filter_map(|d| Some((d.label.parse::<u64>().ok()?, d)))
        .collect();
    let before = numbered
        .iter()
        .filter(|(m, _)| *m < n)
        .max_by_key(|(m, d)| (*m, d.start));
    let after = numbered
        .iter()
        .filter(|(m, _)| *m > n)
        .min_by_key(|(m, d)| (*m, d.start));
    let marker = format!("[^{label}]: ");
    if let Some((_, def)) = before {
        ta.jump(Pos::new(def.end, ta.line_end(def.end)));
        ta.insert_str(format!("\n{marker}"));
    } else if let Some((_, def)) = after {
        ta.jump(Pos::line_start(def.start));
        ta.insert_str(format!("{marker}\n"));
        ta.jump(Pos::new(def.start, CharCol::count(&marker)));
    } else {
        return false;
    }
    true
}

/// Insert `[^n]` at the cursor and renumber the numbered footnotes so they
/// ascend in the order of their references; returns the label it got.
fn insert_numbered_reference(ta: &mut TextArea<'static>) -> String {
    let placeholder = footnote::next_number(ta.lines()).to_string();
    leave_reference(ta);
    ta.insert_str(format!("[^{placeholder}]"));
    let Pos { row, col } = ta.pos();
    let old = ta.lines().to_vec();
    let renumbered = footnote::renumbered(&old, Some(&placeholder));
    let label = renumbered.label(&placeholder);
    let prefix = &old[row][..col.byte_in(&old[row])];
    let new_col = CharCol::count(&renumbered.relabel(prefix));
    for (r, (was, now)) in old.iter().zip(&renumbered.lines).enumerate() {
        if was != now {
            ta.jump(Pos::line_start(r));
            ta.delete_chars(CharCol::count(was));
            ta.insert_str(now);
        }
    }
    ta.jump(Pos::new(row, new_col));
    table_edit::reformat_at_cursor(ta);
    label
}
