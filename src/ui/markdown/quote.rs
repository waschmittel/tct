pub(crate) use crate::syntax::line::{
    citation_marker_len, closes_quote, fence_alert, is_quote_fence, quote_alert,
};

/// Detect leading list-marker (bullet or numbered) or citation indent so wrapped
/// continuation lines line up under the first character of the item text.
pub(crate) fn detect_list_indent(line: &str) -> usize {
    crate::syntax::line::hanging_indent(line)
}

/// Number of lines of the pipe table starting at the first line (header,
/// delimiter row, body rows), or `None` when no table starts there.
pub(crate) fn table_block_len(lines: &[&str]) -> Option<usize> {
    use crate::syntax::table::{delimiter_aligns, is_table_line};
    lines.get(1).filter(|l| delimiter_aligns(l).is_some())?;
    Some(lines.iter().take_while(|l| is_table_line(l)).count())
}
