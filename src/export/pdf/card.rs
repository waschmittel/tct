use super::*;
use crate::export::blocks::{self, Run, Style};
use crate::model::card::Card;

impl<'f> Flow<'f> {
    /// Label chips, filled with the label's color (outlined in mono), in
    /// rows that wrap at the right margin. A name too long for a row of its
    /// own is cut with `…`.
    pub(super) fn chips(&mut self, chips: &[(String, Rgb)]) {
        const SIZE: f32 = 8.5;
        const H: f32 = 14.0;
        const PAD_X: f32 = 5.0;
        /// Between two chips, and between two rows of chips.
        const GAP: f32 = 4.0;
        let mut x = MARGIN;
        for (name, color) in chips {
            let text = chrome::fit(
                &self.fonts.sans,
                name,
                SIZE,
                PAGE_W - 2.0 * (MARGIN + PAD_X),
            );
            let w = self.fonts.sans.width(&text, SIZE) + 2.0 * PAD_X;
            if x > MARGIN && overflows(x + w, PAGE_W - MARGIN) {
                x = MARGIN;
                self.y += H + GAP;
            }
            self.need(H);
            let y = self.y;
            let (fill, stroke) = if self.mono() {
                (None, Some(BLACK))
            } else {
                (Some(*color), None)
            };
            self.push(Op::Rect {
                x,
                y,
                w,
                h: H,
                fill,
                stroke,
            });
            let lines = self.wrap(&[Run::plain(text)], SIZE, w);
            if let Some(line) = lines.first() {
                let top = y + (H - SIZE * LEADING) / 2.0;
                self.draw_line(line, x + PAD_X, top, SIZE, self.ink(), 0.0);
            }
            x += w + GAP;
        }
        self.y += H + 6.0;
    }

    /// The checklist: a box (ticked when done) in front of each item's first
    /// line; done items are gray.
    pub(super) fn checklist(&mut self, card: &Card) {
        const INDENT: f32 = 18.0;
        const ITEM_GAP: f32 = 1.5;
        let height = BODY * LEADING;
        let x = MARGIN + INDENT;
        for item in &card.checklist {
            let runs = blocks::inline(&item.text, Style::default(), self.lang);
            let color = if item.completed {
                self.muted()
            } else {
                self.ink()
            };
            for (i, line) in self
                .wrap(&runs, BODY, CONTENT_W - INDENT)
                .iter()
                .enumerate()
            {
                self.need(height);
                let top = self.y;
                if i == 0 {
                    self.check_box(MARGIN + 2.0, top + 2.5, item.completed);
                }
                self.draw_line(line, x, top, BODY, color, 0.0);
                self.y += height;
            }
            self.y += ITEM_GAP;
        }
    }

    /// An 8 pt square at (`x`, `y`), with a tick when `checked`.
    fn check_box(&mut self, x: f32, y: f32, checked: bool) {
        const SIDE: f32 = 8.0;
        const TICK_WIDTH: f32 = 1.1;
        self.push(Op::Rect {
            x,
            y,
            w: SIDE,
            h: SIDE,
            fill: None,
            stroke: Some(self.muted()),
        });
        if !checked {
            return;
        }
        // Down into the corner, then up to the right.
        let (corner_x, corner_y) = (x + 3.4, y + 6.0);
        self.push(Op::Line {
            x1: x + 1.8,
            y1: y + 4.2,
            x2: corner_x,
            y2: corner_y,
            color: self.ink(),
            width: TICK_WIDTH,
        });
        self.push(Op::Line {
            x1: corner_x,
            y1: corner_y,
            x2: x + 6.4,
            y2: y + 1.6,
            color: self.ink(),
            width: TICK_WIDTH,
        });
    }
}
