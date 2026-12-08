use super::*;
use crate::export::blocks::{Block, InAlert, Run};

/// Heading text sizes, level 1 to 6.
const HEADING_SIZES: [f32; 6] = [16.0, 14.0, 12.5, 11.0, 10.5, 10.0];
/// Vertical space of a blank line, as a multiple of `BODY` ...
const BLANK: f32 = 0.6;
/// ... plus this next to a quote or an alert ...
const BLANK_BY_QUOTE: f32 = 0.35;
/// ... or this next to a list item.
const BLANK_BY_LIST: f32 = 0.2;

/// Indent per list level, per quote level, and of an alert's body.
const LIST_INDENT: f32 = 14.0;
const QUOTE_INDENT: f32 = 12.0;
const ALERT_INDENT: f32 = 12.0;
/// Distance of quote and alert bars from the left edge of their indent.
const BAR_INSET: f32 = 3.0;
const QUOTE_BAR_WIDTH: f32 = 1.5;
const ALERT_BAR_WIDTH: f32 = 2.5;
/// List markers take their width plus a gap, but at least `MIN_MARKER_W`.
const MARKER_GAP: f32 = 5.0;
const MIN_MARKER_W: f32 = 16.0;
/// However deep the nesting, text keeps at least this width.
const MIN_TEXT_W: f32 = 40.0;
/// Horizontal padding of code inside its tinted block.
const CODE_PAD: f32 = 6.0;

/// The fields of a `Block::Text`, borrowed.
#[derive(Clone, Copy)]
struct TextBlock<'a> {
    level: usize,
    marker: Option<&'a str>,
    quote_depth: usize,
    alert: Option<InAlert>,
    runs: &'a [Run],
}

impl<'a> TextBlock<'a> {
    fn of(block: &'a Block) -> Option<Self> {
        let Block::Text {
            level,
            marker,
            quote_depth,
            alert,
            runs,
        } = block
        else {
            return None;
        };
        Some(TextBlock {
            level: *level,
            marker: marker.as_deref(),
            quote_depth: *quote_depth,
            alert: *alert,
            runs,
        })
    }

    /// Quotes are set in italics (the terminal style shows `>` instead).
    fn styled_runs(&self) -> Vec<Run> {
        let italic = self.quote_depth > 0;
        self.runs
            .iter()
            .map(|r| Run {
                style: Style {
                    italic: italic || r.style.italic,
                    ..r.style
                },
                ..r.clone()
            })
            .collect()
    }
}

/// Where a text block goes: the indent of its marker (or icon), and the x
/// and width of its text.
struct TextGeometry {
    indent: f32,
    x: f32,
    width: f32,
}

impl<'f> Flow<'f> {
    /// The description under its section title: the title is kept with the
    /// first heading's section, and a title is never left at a page bottom.
    pub(super) fn description(&mut self, blocks: &[Block]) {
        let first = &blocks[..section_end(blocks, 0).max(1).min(blocks.len())];
        self.keep_together(&|f| {
            f.section_title(f.lang.label(Label::Description));
            f.draw_blocks(first);
        });
        self.section_title(self.lang.label(Label::Description));
        self.draw_blocks(blocks);
    }

    /// Headings plan page breaks hierarchically: a heading's whole section
    /// starts on a fresh page if it would otherwise be split and fits one
    /// page; sections longer than a page are not broken early, but the
    /// sub-sections inside them get the same treatment one level down.
    pub(super) fn draw_blocks(&mut self, blocks: &[Block]) {
        let mut i = 0;
        while i < blocks.len() {
            let mut next = i + 1;
            match &blocks[i] {
                Block::Blank => self.y += BODY * blank_gap(blocks, i),
                Block::Heading { level, runs } => {
                    // The section of the first block is kept together by the
                    // caller (the description with its title, or the heading
                    // whose section this is).
                    if i > 0 {
                        let section = &blocks[i..section_end(blocks, i)];
                        self.keep_together(&|f| f.draw_blocks(section));
                    }
                    self.heading(*level, runs);
                }
                Block::Text { .. } => {
                    next = i + blocks[i..]
                        .iter()
                        .take_while(|b| matches!(b, Block::Text { .. }))
                        .count();
                    let paragraph = &blocks[i..next];
                    self.keep_together_up_to(KEEP_MAX, &|f| f.text_blocks(paragraph));
                    self.text_blocks(paragraph);
                }
                Block::Code(lines) => {
                    self.keep_together_up_to(KEEP_MAX, &|f| f.code_block(lines));
                    self.code_block(lines);
                }
                Block::Table(table) => {
                    self.keep_together_up_to(KEEP_MAX, &|f| f.table(table));
                    self.table(table);
                }
            }
            i = next;
        }
    }

    fn heading(&mut self, level: u8, runs: &[Run]) {
        let size = HEADING_SIZES[usize::from(level - 1)];
        let bold: Vec<Run> = runs.iter().map(Run::bold).collect();
        // Never alone at the bottom of a page: with two lines of what follows.
        self.need(size * LEADING + 2.0 * BODY * LEADING);
        self.y += size * 0.8;
        self.paragraph(&bold, size, MARGIN, CONTENT_W, self.ink());
        self.y += size * 0.15;
    }

    /// A run of text blocks, drawn as one paragraph for orphan and widow
    /// control (`lines_to_keep`).
    pub(super) fn text_blocks(&mut self, blocks: &[Block]) {
        let texts: Vec<TextBlock> = blocks.iter().filter_map(TextBlock::of).collect();
        let wrapped: Vec<Vec<Vec<Seg>>> = texts
            .iter()
            .map(|text| {
                let width = self.text_geometry(text).width;
                self.wrap(&text.styled_runs(), BODY, width)
            })
            .collect();
        let total: usize = wrapped.iter().map(Vec::len).sum();
        let mut before = 0;
        for (text, lines) in texts.iter().zip(&wrapped) {
            self.text_block(text, lines, (before, total));
            before += lines.len();
        }
    }

    fn text_geometry(&self, text: &TextBlock) -> TextGeometry {
        let indent = text.level as f32 * LIST_INDENT
            + text.quote_depth as f32 * QUOTE_INDENT
            + if text.alert.is_some() {
                ALERT_INDENT
            } else {
                0.0
            };
        let icon_w = if text.alert.is_some_and(|a| a.title) {
            ICON_SLOT
        } else {
            0.0
        };
        let marker_w = icon_w
            + text.marker.map_or(0.0, |m| {
                (self.fonts.sans.width(m, BODY) + MARKER_GAP).max(MIN_MARKER_W)
            });
        TextGeometry {
            indent,
            x: MARGIN + indent + marker_w,
            width: (CONTENT_W - indent - marker_w).max(MIN_TEXT_W),
        }
    }

    /// The wrapped `lines` of `text` with its marker, quote bars and alert
    /// bar and icon; `place` is (lines of the paragraph before this block,
    /// lines in the paragraph).
    fn text_block(&mut self, text: &TextBlock, lines: &[Vec<Seg>], place: (usize, usize)) {
        let TextGeometry { indent, x, .. } = self.text_geometry(text);
        let alert_color = text
            .alert
            .map(|a| if self.mono() { BLACK } else { a.kind.rgb() });
        let color = match (text.alert, alert_color) {
            (Some(InAlert { title: true, .. }), Some(c)) => c,
            _ if text.quote_depth > 0 => self.muted(),
            _ => self.ink(),
        };
        let height = BODY * LEADING;
        for (i, line) in lines.iter().enumerate() {
            let keep = Self::lines_to_keep(place.0 + i, place.1);
            let nums: Vec<usize> = lines[i..(i + keep).min(lines.len())]
                .iter()
                .flat_map(|l| self.refs(l))
                .collect();
            self.need_notes(keep as f32 * height, &nums);
            let y = self.y;
            for depth in 0..text.quote_depth {
                let bar_x = MARGIN + depth as f32 * QUOTE_INDENT + BAR_INSET;
                self.vertical_bar(bar_x, y, height, self.rule_color(), QUOTE_BAR_WIDTH);
            }
            if let (Some(alert), Some(bar)) = (text.alert, alert_color) {
                self.vertical_bar(MARGIN + BAR_INSET, y, height, bar, ALERT_BAR_WIDTH);
                if alert.title && i == 0 {
                    let size = BODY + 1.0;
                    self.push(Op::Icon {
                        kind: alert.kind,
                        x: MARGIN + indent,
                        y: y + (height - size) / 2.0,
                        size,
                        color: bar,
                    });
                }
            }
            if i == 0
                && let Some(marker) = text.marker
            {
                let marker_color = if text.quote_depth > 0 {
                    self.muted()
                } else {
                    self.ink()
                };
                let style = Style::default();
                self.draw_word(marker, style, MARGIN + indent, y, BODY, marker_color);
            }
            self.draw_line(line, x, y, BODY, color, 0.0);
            self.y += height;
        }
    }

    fn vertical_bar(&mut self, x: f32, top: f32, height: f32, color: Rgb, width: f32) {
        self.push(Op::Line {
            x1: x,
            y1: top,
            x2: x,
            y2: top + height,
            color,
            width,
        });
    }

    /// Lines that must fit before line `i` of `n` may be drawn: no single
    /// line is left alone at the top or bottom of a page.
    pub(super) fn lines_to_keep(i: usize, n: usize) -> usize {
        if i == 0 || (n >= 4 && i + 2 == n) {
            n.min(2)
        } else {
            1
        }
    }

    /// Code keeps its line structure; lines wider than the block are broken
    /// at the margin rather than clipped, so no content is lost. The block is
    /// tinted gray in both themes.
    pub(super) fn code_block(&mut self, lines: &[String]) {
        let size = CODE;
        let height = size * LEADING;
        let rows = self.code_rows(lines, size);
        self.y += 2.0;
        for (i, text) in rows.iter().enumerate() {
            self.need(Self::lines_to_keep(i, rows.len()) as f32 * height);
            let y = self.y;
            self.push(Op::Rect {
                x: MARGIN,
                y,
                w: CONTENT_W,
                h: height,
                fill: Some(TINT),
                stroke: None,
            });
            self.push(Op::Text {
                x: MARGIN + CODE_PAD,
                y: y + size * BASELINE,
                text: text.clone(),
                style: Style {
                    code: true,
                    ..Style::default()
                },
                size,
                color: self.ink(),
            });
            self.y += height;
        }
        self.y += 2.0;
    }

    /// `lines` broken into rows that fit the code block.
    fn code_rows(&self, lines: &[String], size: f32) -> Vec<String> {
        let mono = &self.fonts.mono;
        let room = CONTENT_W - 2.0 * CODE_PAD;
        let mut rows = Vec::new();
        for line in lines {
            let mut row = String::new();
            for c in mono.clean(line).chars() {
                if overflows(mono.width(&row, size) + mono.advance(c, size), room) {
                    rows.push(std::mem::take(&mut row));
                }
                row.push(c);
            }
            rows.push(row);
        }
        rows
    }
}

/// Space of the blank line `blocks[i]`, in `BODY`s: more next to quotes,
/// alerts and lists, which would otherwise look glued to their neighbors.
fn blank_gap(blocks: &[Block], i: usize) -> f32 {
    let extra = |b: Option<&Block>| match b {
        Some(Block::Text { alert: Some(_), .. }) => BLANK_BY_QUOTE,
        Some(Block::Text { quote_depth, .. }) if *quote_depth > 0 => BLANK_BY_QUOTE,
        Some(Block::Text {
            marker: Some(_), ..
        }) => BLANK_BY_LIST,
        _ => 0.0,
    };
    let before = i.checked_sub(1).map(|j| &blocks[j]);
    BLANK + extra(before).max(extra(blocks.get(i + 1)))
}
