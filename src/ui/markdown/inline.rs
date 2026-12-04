use ratatui::style::{Color, Modifier, Style};

use super::*;

const MARKER: Style = Style::new().fg(Color::DarkGray);

/// The runs of a line outside code blocks, quotes and tables: headings,
/// footnote definitions, citations, list markers, then inline markup.
pub(super) fn line_runs(line: &str, accent: Color) -> Vec<Run> {
    let len = line.len();
    if line.starts_with("```") {
        return vec![Run::text(0..len, MARKER)];
    }

    let mut runs = Vec::new();
    if let Some((_, marker, _)) = crate::footnote::def_start(line) {
        let head = line.char_indices().nth(marker).map_or(len, |(i, _)| i);
        runs.push(Run::text(0..head, footnote_style()));
        inline_runs(line, head, &mut runs);
        return runs;
    }

    for prefix in ["# ", "## ", "### ", "#### ", "##### ", "###### "] {
        if line.starts_with(prefix) {
            let p = prefix.len();
            let title = Style::default().fg(accent).add_modifier(Modifier::BOLD);
            return vec![Run::text(0..p, MARKER), Run::text(p..len, title)];
        }
    }

    let trimmed = line.trim_start();
    let indent = len - trimmed.len();
    let blank = Run::glyph(0..indent, Style::default(), Glyph::Blank);

    if let Some(marker_len) = citation_marker_len(trimmed) {
        if indent > 0 {
            runs.push(blank);
        }
        let quote = Style::default().fg(Color::Yellow);
        let text = indent + marker_len;
        runs.push(Run::text(indent..text, quote));
        runs.push(Run::text(text..len, quote.add_modifier(Modifier::ITALIC)));
        return runs;
    }

    let marker_end = if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
        Some(indent + 2)
    } else {
        trimmed
            .find(". ")
            .filter(|&dot| trimmed[..dot].parse::<u64>().is_ok())
            .map(|dot| indent + dot + 2)
    };
    if let Some(end) = marker_end {
        runs.push(blank);
        runs.push(Run::text(indent..end, Style::default().fg(accent)));
        inline_runs(line, end, &mut runs);
        return runs;
    }

    inline_runs(line, 0, &mut runs);
    runs
}

/// Footnote references and definition labels; the text itself stays as typed.
pub(super) fn footnote_style() -> Style {
    Style::default().fg(Color::Magenta)
}

/// Inline markup in `line[start..]`: footnote references, `***`, `**`, `~~`,
/// `*`, and code spans; unmarked text becomes unstyled runs.
pub(super) fn inline_runs(line: &str, start: usize, runs: &mut Vec<Run>) {
    let text = &line[start..];
    let chars: Vec<char> = text.chars().collect();
    // Byte offset in `line` of every char, plus the end.
    let at: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| start + i)
        .chain([line.len()])
        .collect();
    let mut plain = 0; // first char of the pending unmarked text
    let mut i = 0;

    let flush = |runs: &mut Vec<Run>, from: usize, to: usize| {
        if from < to {
            runs.push(Run::text(at[from]..at[to], Style::default()));
        }
    };

    while i < chars.len() {
        if chars[i] == '['
            && let Some((len, _)) = crate::footnote::ref_at(&chars[i..])
        {
            flush(runs, plain, i);
            runs.push(Run::text(at[i]..at[i + len], footnote_style()));
            i += len;
            plain = i;
            continue;
        }

        let Some((delim, end, style)) = delimited(&chars, i) else {
            i += 1;
            continue;
        };
        flush(runs, plain, i);
        runs.push(Run::text(at[i]..at[i + delim], MARKER));
        runs.push(Run::text(at[i + delim]..at[end], style));
        runs.push(Run::text(at[end]..at[end + delim], MARKER));
        i = end + delim;
        plain = i;
    }
    flush(runs, plain, chars.len());
}

/// A delimited span opening at `chars[i]`: delimiter length, index of the
/// closing delimiter, and the content style.
fn delimited(chars: &[char], i: usize) -> Option<(usize, usize, Style)> {
    let at = |j: usize| chars.get(i + j).copied();
    let plain = Style::default();
    if (at(0), at(1), at(2)) == (Some('*'), Some('*'), Some('*'))
        && let Some(end) = find_closing_triple(chars, i + 3)
    {
        return Some((
            3,
            end,
            plain.add_modifier(Modifier::BOLD | Modifier::ITALIC),
        ));
    }
    if (at(0), at(1)) == (Some('*'), Some('*'))
        && let Some(end) = find_closing(chars, i + 2, &['*', '*'])
    {
        return Some((2, end, plain.add_modifier(Modifier::BOLD)));
    }
    if (at(0), at(1)) == (Some('~'), Some('~'))
        && let Some(end) = find_closing(chars, i + 2, &['~', '~'])
    {
        return Some((2, end, plain.add_modifier(Modifier::CROSSED_OUT)));
    }
    if at(0) == Some('*')
        && at(1) != Some('*')
        && let Some(end) = find_closing_single(chars, i + 1, '*')
    {
        return Some((1, end, plain.add_modifier(Modifier::ITALIC)));
    }
    if at(0) == Some('`')
        && let Some(end) = find_closing_single(chars, i + 1, '`')
    {
        return Some((1, end, plain.fg(Color::Green).bg(Color::Rgb(40, 40, 40))));
    }
    None
}

pub(super) fn find_closing(chars: &[char], start: usize, pattern: &[char]) -> Option<usize> {
    if pattern.len() != 2 {
        return None;
    }
    (start..chars.len().saturating_sub(1))
        .find(|&i| chars[i] == pattern[0] && chars[i + 1] == pattern[1])
}

pub(super) fn find_closing_triple(chars: &[char], start: usize) -> Option<usize> {
    (start + 1..chars.len().saturating_sub(2)).find(|&i| chars[i..i + 3] == ['*', '*', '*'])
}

pub(super) fn find_closing_single(chars: &[char], start: usize, ch: char) -> Option<usize> {
    chars
        .iter()
        .enumerate()
        .skip(start)
        .find(|(_, c)| **c == ch)
        .map(|(i, _)| i)
}
