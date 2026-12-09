//! Inline nodes of a text: footnote references and the spans of
//! `crate::inline_markup` (ADR-0029). Scanned left to right; at each char a
//! reference is tried first, then a span. A span's content is not scanned for
//! spans again, but references inside emphasis count (not inside code).

use std::ops::Range;

use super::line::ref_at;
use super::parse::Parser;
use super::{Kind, NodeId};
use crate::inline_markup::{Mark, span_at};

/// The inline children of `parent`, which spans `range`.
pub(super) fn inline(p: &mut Parser, parent: NodeId, range: Range<usize>) {
    let text = &p.text[range.clone()];
    let chars: Vec<char> = text.chars().collect();
    // Byte offset of every char, plus the end.
    let at: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| range.start + i)
        .chain([range.end])
        .collect();
    let mut plain = 0; // first char of the pending unmarked text
    let mut i = 0;
    while i < chars.len() {
        if let Some((len, label)) = ref_at(&chars[i..]) {
            p.leaf(Kind::Plain, at[plain]..at[i], parent);
            p.leaf(Kind::FootnoteRef { label }, at[i]..at[i + len], parent);
            i += len;
            plain = i;
            continue;
        }
        let Some(span) = span_at(&chars, i) else {
            i += 1;
            continue;
        };
        p.leaf(Kind::Plain, at[plain]..at[i], parent);
        let content = span.content();
        let id = p.push(Kind::Span(span.mark), at[i]..at[span.end()], Some(parent));
        p.leaf(Kind::Delim, at[i]..at[content.start], id);
        if span.mark == Mark::Code {
            p.leaf(Kind::Plain, at[content.start]..at[content.end], id);
        } else {
            references(
                p,
                id,
                &chars[content.clone()],
                &at[content.start..=content.end],
            );
        }
        p.leaf(Kind::Delim, at[content.end]..at[span.end()], id);
        i = span.end();
        plain = i;
    }
    p.leaf(Kind::Plain, at[plain]..at[chars.len()], parent);
}

/// The references in an emphasis span's content (`at`: byte offset of every
/// char, plus the end); code spans in it are skipped.
fn references(p: &mut Parser, parent: NodeId, chars: &[char], at: &[usize]) {
    let mut plain = 0;
    let mut i = 0;
    while i < chars.len() {
        if let Some((len, label)) = ref_at(&chars[i..]) {
            p.leaf(Kind::Plain, at[plain]..at[i], parent);
            p.leaf(Kind::FootnoteRef { label }, at[i]..at[i + len], parent);
            i += len;
            plain = i;
            continue;
        }
        i = match span_at(chars, i) {
            Some(span) if span.mark == Mark::Code => span.end(),
            _ => i + 1,
        };
    }
    p.leaf(Kind::Plain, at[plain]..at[chars.len()], parent);
}
