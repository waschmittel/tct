pub(crate) use crate::syntax::line::{
    citation_marker_len, closes_quote, fence_alert, is_quote_fence, lead_width, quote_alert,
};

/// Detect leading list-marker (bullet or numbered) or citation indent so wrapped
/// continuation lines line up under the first character of the item text.
pub(crate) fn detect_list_indent(line: &str) -> usize {
    crate::syntax::line::hanging_indent(line)
}

/// Length of the list marker (`- `, `* `, `12. `) that `trimmed` starts with.
pub(super) fn list_marker_len(trimmed: &str) -> Option<usize> {
    crate::syntax::line::list_marker(trimmed).map(|(_, len)| len)
}
