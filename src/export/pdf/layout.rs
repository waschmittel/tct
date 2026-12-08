use std::rc::Rc;

use super::*;
use crate::export::blocks::{self, Block, Run};
use crate::export::lang::{Label, Lang};
use crate::model::board::BoardMeta;
use crate::model::card::Card;

/// Separates the facts in the lines under the title.
const FACT_SEPARATOR: &str = "   ·   ";

/// End (exclusive) of the section starting at `start`: up to the next
/// heading of the same or a higher level; for non-heading content, up to the
/// next heading of any level.
pub(super) fn section_end(blocks: &[Block], start: usize) -> usize {
    const ANY_HEADING: u8 = 6;
    let level = match blocks.get(start) {
        Some(Block::Heading { level, .. }) => *level,
        _ => ANY_HEADING,
    };
    blocks[start + 1..]
        .iter()
        .position(|b| matches!(b, Block::Heading { level: l, .. } if *l <= level))
        .map_or(blocks.len(), |p| start + 1 + p)
}

/// Lay `card` out into pages of draw operations (without the page header and
/// footer); also returns the names of its labels.
pub(super) fn layout(
    fonts: &Fonts,
    board: &BoardMeta,
    list: &str,
    card: &Card,
    now: chrono::DateTime<chrono::Utc>,
) -> (Vec<Vec<Op>>, Vec<String>) {
    let lang = Lang::of(card);
    let doc = blocks::parse_doc(&card.description, lang);
    let mut flow = Flow::with_notes(fonts, Rc::new(doc.notes), lang);

    flow.title(board, card);
    flow.facts(board, list, card, now);
    let chips = label_chips(board, card);
    if !chips.is_empty() {
        flow.chips(&chips);
    }

    if !doc.blocks.is_empty() {
        flow.description(&doc.blocks);
    }
    if !card.checklist.is_empty() {
        let checklist = |f: &mut Flow<'_>| {
            f.section_title(lang.label(Label::Checklist));
            f.checklist(card);
        };
        flow.keep_together(&checklist);
        checklist(&mut flow);
    }

    let label_names: Vec<String> = chips.into_iter().map(|(name, _)| name).collect();
    (flow.finish(), label_names)
}

/// The card's labels as chips: name and color.
fn label_chips(board: &BoardMeta, card: &Card) -> Vec<(String, Rgb)> {
    card.label_ids
        .iter()
        .filter_map(|id| board.labels.iter().find(|l| &l.id == id))
        .map(|l| (l.name.clone(), l.color.to_rgb()))
        .collect()
}

impl Flow<'_> {
    /// The card title over a rule in the board's accent color.
    fn title(&mut self, board: &BoardMeta, card: &Card) {
        let title = [Run {
            text: card.title.clone(),
            style: Style::BOLD,
        }];
        self.paragraph(&title, 20.0, MARGIN, CONTENT_W, self.ink());
        self.y += 4.0;
        let accent = if self.mono() {
            BLACK
        } else {
            board.accent_color.to_rgb()
        };
        self.rule(accent, 2.0);
        self.y += 8.0;
    }

    /// Where the card is, its due date and checklist progress, then its
    /// dates and when the PDF was made.
    fn facts(
        &mut self,
        board: &BoardMeta,
        list: &str,
        card: &Card,
        now: chrono::DateTime<chrono::Utc>,
    ) {
        const SIZE: f32 = 9.0;
        let lang = self.lang;
        let mut facts = vec![format!("{} › {}", board.name, list)];
        if let Some(due) = card.due_date {
            facts.push(format!(
                "{} {}",
                lang.label(Label::Due),
                due.format("%Y-%m-%d")
            ));
        }
        if let Some((done, total)) = card.checklist_progress() {
            facts.push(format!("{} {done}/{total}", lang.label(Label::Checklist)));
        }
        let dates = [
            (Label::Created, card.created_at),
            (Label::Updated, card.updated_at),
            (Label::Status, now),
        ]
        .map(|(label, time)| format!("{} {}", lang.label(label), stamp(time)));
        for line in [facts.join(FACT_SEPARATOR), dates.join(FACT_SEPARATOR)] {
            self.paragraph(&[Run::plain(line)], SIZE, MARGIN, CONTENT_W, self.muted());
        }
        self.y += 6.0;
    }
}
