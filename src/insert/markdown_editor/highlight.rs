//! Syntax highlighting: the read view's classifier (`ui::markdown::classify`)
//! applied to the buffer as textarea highlights, so the editor shows the
//! preview's colors on the unchanged source text.

use std::hash::{DefaultHasher, Hash, Hasher};

use ratatui::style::Style;

use super::MarkdownEditor;
use crate::ui::markdown::classify;

/// Below selection (10), search (20) and cursor (30): those layer on top
/// (`Style::patch`, vendor patch), so bold stays bold inside a selection.
const PRIORITY: u8 = 5;

impl MarkdownEditor {
    /// Re-highlight if the text changed since the last call. Runs after every
    /// key and paste; the render site checks it was not missed.
    pub(super) fn refresh_highlights(&mut self) {
        let hash = text_hash(self.input.textarea.lines());
        if self.highlighted == Some(hash) {
            return;
        }
        let ta = &mut self.input.textarea;
        // Every way text enters the buffer expands tabs (`crate::tabs`).
        debug_assert!(
            ta.lines().iter().all(|l| !l.contains('\t')),
            "tab in the editor buffer"
        );
        ta.clear_custom_highlight();
        let lines: Vec<&str> = ta.lines().iter().map(String::as_str).collect();
        let styled = classify(&lines, self.accent);
        for (row, line) in styled.iter().enumerate() {
            for run in &line.runs {
                if run.style != Style::default() && !run.range.is_empty() {
                    let range = ((row, run.range.start), (row, run.range.end));
                    ta.custom_highlight(range, run.style, PRIORITY);
                }
            }
        }
        self.highlighted = Some(hash);
    }

    /// The highlights were built for the current text.
    pub fn highlights_are_current(&self) -> bool {
        self.highlighted == Some(text_hash(self.input.textarea.lines()))
    }
}

fn text_hash(lines: &[String]) -> u64 {
    let mut hasher = DefaultHasher::new();
    lines.hash(&mut hasher);
    hasher.finish()
}
