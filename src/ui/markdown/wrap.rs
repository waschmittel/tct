use ratatui::style::Style;
use ratatui::text::{Line, Span};
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

#[cfg(test)]
pub(super) fn wrap_spans(spans: Vec<Span<'static>>, max_width: usize) -> Vec<Line<'static>> {
    wrap_spans_with_indent(spans, max_width, 0)
}

/// Word-wraps `spans` at `max_width` display columns (wide chars take two,
/// like in the editor); continuation lines get a hanging `indent`.
pub(in crate::ui) fn wrap_spans_with_indent(
    spans: Vec<Span<'static>>,
    max_width: usize,
    indent: usize,
) -> Vec<Line<'static>> {
    if max_width == 0 {
        return vec![Line::from(spans)];
    }

    // Cap the hanging indent so continuation lines always keep room for text;
    // an indent >= the width would otherwise never fit and overflow the view.
    let indent = indent.min(max_width / 2);
    let width_for = |first_line: bool| {
        if first_line {
            max_width
        } else {
            max_width - indent
        }
    };

    let mut out = Wrapped::default();
    for span in spans {
        let style = span.style;
        let mut remaining: &str = &span.content;
        if out.width + remaining.width() <= width_for(out.on_first_line()) {
            out.push(remaining, style);
            continue;
        }

        while !remaining.is_empty() {
            // Recomputed every iteration: the first break inside a span moves
            // us onto an indented continuation line with a narrower budget.
            let budget = width_for(out.on_first_line()).saturating_sub(out.width);
            if budget == 0 {
                out.break_line();
                continue;
            }
            if remaining.width() <= budget {
                out.push(remaining, style);
                break;
            }

            let fits = match fitting_prefix(remaining, budget) {
                0 if out.width > 0 => {
                    out.break_line();
                    continue;
                }
                // Not even the first char fits an empty line: take it anyway
                // (wider than the row) so wrapping ends.
                0 => remaining.chars().next().map_or(0, char::len_utf8),
                n => n,
            };
            let break_at = match remaining[..fits].rfind(' ') {
                Some(pos) if pos > 0 => pos,
                _ => {
                    // No space to break at. If the line already has text and the
                    // next word fits on a fresh line, move it there whole instead
                    // of splitting it mid-word.
                    let next_word = remaining.split(' ').next().unwrap_or("");
                    if out.width > 0
                        && !remaining.starts_with(' ')
                        && next_word.width() <= width_for(false)
                    {
                        out.break_line();
                        continue;
                    }
                    fits
                }
            };

            let (chunk, rest) = remaining.split_at(break_at);
            if !chunk.is_empty() {
                out.push(chunk, style);
            }
            out.break_line();
            remaining = rest.strip_prefix(' ').unwrap_or(rest);
        }
    }

    let mut lines = out.finish();
    if indent > 0 {
        let indent = " ".repeat(indent);
        for line in lines.iter_mut().skip(1) {
            line.spans.insert(0, Span::raw(indent.clone()));
        }
    }
    lines
}

/// Byte length of the longest prefix of `text` at most `budget` columns wide.
fn fitting_prefix(text: &str, budget: usize) -> usize {
    let mut used = 0;
    text.char_indices()
        .take_while(|&(_, c)| {
            used += c.width().unwrap_or(0);
            used <= budget
        })
        .last()
        .map_or(0, |(i, c)| i + c.len_utf8())
}

/// The finished lines and the one being filled.
#[derive(Default)]
struct Wrapped {
    lines: Vec<Line<'static>>,
    current: Vec<Span<'static>>,
    /// Display width of `current`.
    width: usize,
}

impl Wrapped {
    /// The first line has the full width; the others lose the indent.
    fn on_first_line(&self) -> bool {
        self.lines.is_empty()
    }

    fn push(&mut self, text: &str, style: Style) {
        self.width += text.width();
        self.current.push(Span::styled(text.to_string(), style));
    }

    fn break_line(&mut self) {
        self.lines
            .push(Line::from(std::mem::take(&mut self.current)));
        self.width = 0;
    }

    /// All lines; at least one, even for no text.
    fn finish(mut self) -> Vec<Line<'static>> {
        if !self.current.is_empty() || self.lines.is_empty() {
            self.break_line();
        }
        self.lines
    }
}
