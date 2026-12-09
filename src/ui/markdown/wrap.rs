use ratatui::style::Style;
use ratatui::text::{Line, Span};

use crate::text_units::{DisplayCol, next_cluster};

#[cfg(test)]
pub(super) fn wrap_spans(spans: Vec<Span<'static>>, max_width: usize) -> Vec<Line<'static>> {
    wrap_spans_with_indent(spans, DisplayCol::new(max_width), DisplayCol::ZERO)
}

/// Word-wraps `spans` at `max_width` (measured per grapheme cluster as
/// drawn); continuation lines get a hanging `indent`. For checklist items and
/// card titles: a description breaks where the editor does (`super::layout`).
pub(in crate::ui) fn wrap_spans_with_indent(
    spans: Vec<Span<'static>>,
    max_width: DisplayCol,
    indent: DisplayCol,
) -> Vec<Line<'static>> {
    if max_width == DisplayCol::ZERO {
        return vec![Line::from(spans)];
    }

    // Cap the hanging indent so continuation lines always keep room for text;
    // an indent >= the width would otherwise never fit and overflow the view.
    let indent = indent.min(DisplayCol::new(max_width.get() / 2));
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
        if out.width + DisplayCol::of(remaining) <= width_for(out.on_first_line()) {
            out.push(remaining, style);
            continue;
        }

        while !remaining.is_empty() {
            // Recomputed every iteration: the first break inside a span moves
            // us onto an indented continuation line with a narrower budget.
            let budget = width_for(out.on_first_line()).saturating_sub(out.width);
            if budget == DisplayCol::ZERO {
                out.break_line();
                continue;
            }
            if DisplayCol::of(remaining) <= budget {
                out.push(remaining, style);
                break;
            }

            let fits = match budget.fitting_prefix(remaining) {
                0 if out.width > DisplayCol::ZERO => {
                    out.break_line();
                    continue;
                }
                // Not even the first cluster fits an empty line: take it
                // anyway (wider than the row) so wrapping ends.
                0 => next_cluster(remaining, 0),
                n => n,
            };
            let break_at = match remaining[..fits].rfind(' ') {
                Some(pos) if pos > 0 => pos,
                _ => {
                    // No space to break at. If the line already has text and the
                    // next word fits on a fresh line, move it there whole instead
                    // of splitting it mid-word.
                    let next_word = remaining.split(' ').next().unwrap_or("");
                    if out.width > DisplayCol::ZERO
                        && !remaining.starts_with(' ')
                        && DisplayCol::of(next_word) <= width_for(false)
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
    if indent > DisplayCol::ZERO {
        let indent = " ".repeat(indent.get());
        for line in lines.iter_mut().skip(1) {
            line.spans.insert(0, Span::raw(indent.clone()));
        }
    }
    lines
}

/// The finished lines and the one being filled.
#[derive(Default)]
struct Wrapped {
    lines: Vec<Line<'static>>,
    current: Vec<Span<'static>>,
    /// The width of `current`.
    width: DisplayCol,
}

impl Wrapped {
    /// The first line has the full width; the others lose the indent.
    fn on_first_line(&self) -> bool {
        self.lines.is_empty()
    }

    fn push(&mut self, text: &str, style: Style) {
        self.width += DisplayCol::of(text);
        self.current.push(Span::styled(text.to_string(), style));
    }

    fn break_line(&mut self) {
        self.lines
            .push(Line::from(std::mem::take(&mut self.current)));
        self.width = DisplayCol::ZERO;
    }

    /// All lines; at least one, even for no text.
    fn finish(mut self) -> Vec<Line<'static>> {
        if !self.current.is_empty() || self.lines.is_empty() {
            self.break_line();
        }
        self.lines
    }
}
