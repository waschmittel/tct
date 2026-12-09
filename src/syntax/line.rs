//! What a single line can be, on its own: the recognizers of the dialect's
//! line syntax. The parser (`parse.rs`) applies them in context (inside code
//! nothing counts, inside a `>>>` quote no table does, …); the editor uses
//! them on the line being typed, with the tree supplying the context.
//!
//! Lengths are in bytes unless a name says otherwise.

use unicode_width::UnicodeWidthStr;

use crate::alert::Alert;

/// Does `line` open or close a fenced code block? Only ```` ``` ```` at the
/// line start: indented fences and `~~~` are no fences (unlike CommonMark).
pub fn is_fence(line: &str) -> bool {
    line.starts_with("```")
}

/// A line that is just `>>>` closes a multiline blockquote (GitLab style).
pub fn closes_quote(line: &str) -> bool {
    line.trim() == ">>>"
}

/// A line that opens or closes a multiline blockquote: `>>>`, or `>>> [!kind]`
/// (which opens an alert).
pub fn is_quote_fence(line: &str) -> bool {
    closes_quote(line) || fence_alert(line).is_some()
}

/// The alert a `>>> [!kind]` line opens.
pub fn fence_alert(line: &str) -> Option<Alert> {
    Alert::parse(line.trim().strip_prefix(">>> ")?)
}

/// The alert a `> [!kind]` line opens (single `>`; the caller checks that it
/// starts a quote).
pub fn quote_alert(line: &str) -> Option<Alert> {
    let trimmed = line.trim_start();
    let marker = citation_marker_len(trimmed)?;
    if trimmed[..marker].matches('>').count() != 1 {
        return None;
    }
    Alert::parse(&trimmed[marker..])
}

/// Length of the citation marker `trimmed` starts with (`> `, `>> `, `> > `):
/// its `>`s and spaces, which end with a space unless the line ends there
/// (`>= 5` is no citation). A quote fence is no citation.
pub fn citation_marker_len(trimmed: &str) -> Option<usize> {
    if !trimmed.starts_with('>') || is_quote_fence(trimmed) {
        return None;
    }
    let len = trimmed.len() - trimmed.trim_start_matches(['>', ' ']).len();
    (len == trimmed.len() || trimmed[..len].ends_with(' ')).then_some(len)
}

/// A list item's marker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListMarker {
    /// `- ` or `* `.
    Bullet(char),
    /// `12. `
    Numbered(u64),
}

/// The list marker `trimmed` starts with (`- `, `* `, `12. `, the space
/// included) and its length.
pub fn list_marker(trimmed: &str) -> Option<(ListMarker, usize)> {
    if let Some(c @ ('-' | '*')) = trimmed.chars().next()
        && trimmed[1..].starts_with(' ')
    {
        return Some((ListMarker::Bullet(c), 2));
    }
    let dot = trimmed.find(". ")?;
    let n = trimmed[..dot].parse::<u64>().ok()?;
    Some((ListMarker::Numbered(n), dot + 2))
}

/// `# ` to `###### ` at the line start: the level and the marker's length
/// (the hashes and one space).
pub fn heading(line: &str) -> Option<(u8, usize)> {
    let hashes = line.len() - line.trim_start_matches('#').len();
    ((1..=6).contains(&hashes) && line[hashes..].starts_with(' '))
        .then(|| (hashes as u8, hashes + 1))
}

/// A blank line: nothing but whitespace.
pub fn is_blank(line: &str) -> bool {
    line.trim().is_empty()
}

fn valid_label(label: &str) -> bool {
    !label.is_empty()
        && !label
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '[' | ']' | '^'))
}

/// A footnote reference `[^label]` at the start of `chars`: its length in
/// chars and the label.
pub fn ref_at(chars: &[char]) -> Option<(usize, String)> {
    if chars.first() != Some(&'[') || chars.get(1) != Some(&'^') {
        return None;
    }
    let end = chars[2..].iter().position(|&c| c == ']')? + 2;
    let label: String = chars[2..end].iter().collect();
    valid_label(&label).then_some((end + 1, label))
}

/// A footnote definition's first line, `[^label]:` behind at most three
/// spaces: the label and the marker's length, indent and colon included.
pub fn footnote_start(line: &str) -> Option<(String, usize)> {
    let indent = line.len() - line.trim_start_matches(' ').len();
    if indent > 3 {
        return None;
    }
    let rest = &line[indent..];
    let label_end = rest.strip_prefix("[^")?.find(']')? + 2;
    let label = &rest[2..label_end];
    (valid_label(label) && rest[label_end + 1..].starts_with(':'))
        .then(|| (label.to_string(), indent + label_end + 2))
}

/// Indented by four spaces: a footnote's paragraph after a blank line.
pub fn is_indented(line: &str) -> bool {
    line.starts_with("    ") || line.starts_with('\t')
}

/// Does this line, unindented, start a block of its own, so that it ends a
/// footnote definition's lazy continuation?
pub fn starts_block(line: &str) -> bool {
    let numbered = line
        .split_once(". ")
        .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    line.starts_with('#')
        || is_fence(line)
        || line.starts_with('>')
        || line.starts_with("- ")
        || line.starts_with("* ")
        || numbered
}

/// Display width of `line`'s leading whitespace — a hanging indent is in
/// columns, and e.g. U+00A0 is two bytes but one column.
pub fn lead_width(line: &str) -> usize {
    line[..line.len() - line.trim_start().len()].width()
}

/// Where wrapped continuations of `line` hang: under the text of a list item
/// or citation, in display columns. Line-local, for the editor's soft wrap,
/// which asks per line.
pub fn hanging_indent(line: &str) -> usize {
    let trimmed = line.trim_start();
    list_marker(trimmed)
        .map(|(_, len)| len)
        .or_else(|| citation_marker_len(trimmed))
        .map_or(0, |marker_len| lead_width(line) + marker_len)
}
