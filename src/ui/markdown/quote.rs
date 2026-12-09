pub(crate) use crate::syntax::line::{
    citation_marker_len, closes_quote, is_quote_fence, quote_alert,
};

/// Detect leading list-marker (bullet or numbered) or citation indent so wrapped
/// continuation lines line up under the first character of the item text.
pub(crate) fn detect_list_indent(line: &str) -> usize {
    crate::syntax::line::hanging_indent(line)
}
