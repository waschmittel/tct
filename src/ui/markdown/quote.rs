use unicode_width::UnicodeWidthStr;

use crate::alert::Alert;

/// Detect leading list-marker (bullet or numbered) or citation indent so wrapped
/// continuation lines line up under the first character of the item text.
pub(crate) fn detect_list_indent(line: &str) -> usize {
    let trimmed = line.trim_start();
    list_marker_len(trimmed)
        .or_else(|| citation_marker_len(trimmed))
        .map_or(0, |marker_len| lead_width(line) + marker_len)
}

/// Display width of `line`'s leading whitespace — a hanging indent is in
/// columns, and e.g. U+00A0 is two bytes but one column.
pub(super) fn lead_width(line: &str) -> usize {
    line[..line.len() - line.trim_start().len()].width()
}

/// Length of the list marker (`- `, `* `, `12. `) that `trimmed` starts with.
pub(super) fn list_marker_len(trimmed: &str) -> Option<usize> {
    if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
        return Some(2);
    }
    let dot = trimmed.find(". ")?;
    trimmed[..dot].parse::<u64>().is_ok().then_some(dot + 2)
}

/// A line that is just `>>>` closes a multiline blockquote (GitLab style).
pub(crate) fn closes_quote(line: &str) -> bool {
    line.trim() == ">>>"
}

/// A line that opens or closes a multiline blockquote: `>>>`, or `>>> [!kind]`
/// (which opens an alert).
pub(crate) fn is_quote_fence(line: &str) -> bool {
    closes_quote(line) || fence_alert(line).is_some()
}

/// The alert a `>>> [!kind]` line opens.
pub(crate) fn fence_alert(line: &str) -> Option<Alert> {
    Alert::parse(line.trim().strip_prefix(">>> ")?)
}

/// The alert a `> [!kind]` line opens (single `>`; the caller checks that it
/// starts a quote).
pub(crate) fn quote_alert(line: &str) -> Option<Alert> {
    let trimmed = line.trim_start();
    let marker = citation_marker_len(trimmed)?;
    if trimmed[..marker].matches('>').count() != 1 {
        return None;
    }
    Alert::parse(&trimmed[marker..])
}

/// Length of the citation/blockquote marker `trimmed` starts with (`> `,
/// `>> `, `> > `): its `>`s and spaces, which end with a space unless the line
/// ends there (`>= 5` is no citation).
pub(crate) fn citation_marker_len(trimmed: &str) -> Option<usize> {
    if !trimmed.starts_with('>') || is_quote_fence(trimmed) {
        return None;
    }
    let len = trimmed.len() - trimmed.trim_start_matches(['>', ' ']).len();
    (len == trimmed.len() || trimmed[..len].ends_with(' ')).then_some(len)
}
