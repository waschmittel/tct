//! `Ctrl+N` in the description editor: insert a footnote reference and its
//! definition (ADR-0017). The footnote syntax itself is `crate::footnote`.

use tui_textarea::TextArea;

use crate::footnote;
use crate::insert::table_edit;
use crate::insert::text_area_input::jump;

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
    let named = selected.and_then(|((row, col), text)| {
        let label = footnote::label_from(&text)?;
        jump(ta, row, col);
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
        let end = ta.lines()[def.end].chars().count();
        jump(ta, def.end, end);
        return;
    }

    if !place_numbered_definition(ta, &label) {
        append_definition(ta, &label);
    }
}

/// The selection's end and its text, lines joined by spaces.
fn selection_end_and_text(ta: &TextArea<'static>) -> Option<((usize, usize), String)> {
    let (start, end) = ta.selection_range()?;
    let lines = ta.lines();
    let text = if start.0 == end.0 {
        lines[start.0]
            .chars()
            .skip(start.1)
            .take(end.1 - start.1)
            .collect()
    } else {
        let first: String = lines[start.0].chars().skip(start.1).collect();
        let last: String = lines[end.0].chars().take(end.1).collect();
        let middle = lines[start.0 + 1..end.0].join(" ");
        format!("{first} {middle} {last}")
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
        // Trailing blank lines make way for the definition.
        let chars: usize = lines[last + 1..]
            .iter()
            .map(|l| l.chars().count() + 1)
            .sum();
        let end = lines[last].chars().count();
        jump(ta, last, end);
        ta.delete_str(chars);
    }
    let lines = ta.lines();
    let last = lines.len() - 1;
    let in_defs = footnote::definitions(lines)
        .last()
        .is_some_and(|d| d.end == last);
    jump(ta, last, lines[last].chars().count());
    let gap = if in_defs { "\n" } else { "\n\n" };
    ta.insert_str(format!("{gap}[^{label}]: "));
}

/// A cursor inside an existing `[^x]` would split it: move behind it.
fn leave_reference(ta: &mut TextArea<'static>) {
    let (row, col) = ta.cursor();
    let inside = footnote::refs(&ta.lines()[row])
        .into_iter()
        .find(|(start, len, _)| *start < col && col < start + len);
    if let Some((start, len, _)) = inside {
        jump(ta, row, start + len);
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
        let end = ta.lines()[def.end].chars().count();
        jump(ta, def.end, end);
        ta.insert_str(format!("\n{marker}"));
    } else if let Some((_, def)) = after {
        jump(ta, def.start, 0);
        ta.insert_str(format!("{marker}\n"));
        jump(ta, def.start, marker.chars().count());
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
    let (row, col) = ta.cursor();
    let old = ta.lines().to_vec();
    let renumbered = footnote::renumbered(&old, Some(&placeholder));
    let label = renumbered.label(&placeholder);
    let prefix: String = old[row].chars().take(col).collect();
    let new_col = renumbered.relabel(&prefix).chars().count();
    for (r, (was, now)) in old.iter().zip(&renumbered.lines).enumerate() {
        if was != now {
            jump(ta, r, 0);
            ta.delete_str(was.chars().count());
            ta.insert_str(now);
        }
    }
    jump(ta, row, new_col);
    table_edit::reformat_at_cursor(ta);
    label
}
