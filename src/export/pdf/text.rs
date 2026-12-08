use super::*;
use crate::export::blocks::{Run, Style};

/// Line width of a strike-through.
const STRIKE_WIDTH: f32 = 0.6;

impl<'f> Flow<'f> {
    /// `runs` as words and spaces, with the widths they are drawn at.
    pub(super) fn atoms(&self, runs: &[Run], size: f32) -> Vec<Atom> {
        let mut atoms = Vec::new();
        for run in runs {
            let face = self.fonts.face(run.style);
            let size = drawn_size(run.style, size);
            let text = face.clean(&run.text);
            let mut word = String::new();
            let flush = |word: &mut String, atoms: &mut Vec<Atom>| {
                if !word.is_empty() {
                    let w = face.width(word, size);
                    atoms.push(Atom::Word(std::mem::take(word), run.style, w));
                }
            };
            for c in text.chars() {
                if c == ' ' {
                    flush(&mut word, &mut atoms);
                    atoms.push(Atom::Space(run.style, face.advance(' ', size)));
                } else {
                    word.push(c);
                }
            }
            flush(&mut word, &mut atoms);
        }
        atoms
    }

    /// Break `runs` into lines at most `width` wide. Spaces at a break are
    /// dropped; a word wider than a whole line is broken per character.
    pub(super) fn wrap(&self, runs: &[Run], size: f32, width: f32) -> Vec<Vec<Seg>> {
        let mut lines: Vec<Vec<Seg>> = vec![Vec::new()];
        let mut x = 0.0_f32;
        // Spaces after the last word: drawn only if another word follows on the line.
        let mut pending: Vec<(Style, f32)> = Vec::new();

        let place = |lines: &mut Vec<Vec<Seg>>, x: &mut f32, text: &str, style: Style, w: f32| {
            let line = lines.last_mut().expect("a line always exists");
            match line.last_mut() {
                // Each reference stays a segment of its own: `refs` reads its marker.
                Some(seg) if seg.style == style && !style.sup => {
                    seg.text.push_str(text);
                    seg.w += w;
                }
                _ => line.push(Seg {
                    text: text.to_string(),
                    style,
                    x: *x,
                    w,
                }),
            }
            *x += w;
        };

        for atom in self.atoms(runs, size) {
            match atom {
                Atom::Space(style, w) => {
                    if x > 0.0 {
                        pending.push((style, w));
                    }
                }
                Atom::Word(word, style, w) => {
                    let gap: f32 = pending.iter().map(|(_, w)| w).sum();
                    if x > 0.0 && overflows(x + gap + w, width) {
                        pending.clear();
                        lines.push(Vec::new());
                        x = 0.0;
                    }
                    for (s, sw) in pending.drain(..) {
                        place(&mut lines, &mut x, " ", s, sw);
                    }
                    if !overflows(w, width) {
                        place(&mut lines, &mut x, &word, style, w);
                        continue;
                    }
                    let face = self.fonts.face(style);
                    for c in word.chars() {
                        let cw = face.advance(c, drawn_size(style, size));
                        if x > 0.0 && overflows(x + cw, width) {
                            lines.push(Vec::new());
                            x = 0.0;
                        }
                        place(&mut lines, &mut x, &c.to_string(), style, cw);
                    }
                }
            }
        }
        lines
    }

    /// Draw a laid-out line of text in `size` with its top at `top`, starting
    /// at `x + shift`.
    pub(super) fn draw_line(
        &mut self,
        segs: &[Seg],
        x: f32,
        top: f32,
        size: f32,
        color: Rgb,
        shift: f32,
    ) {
        let height = size * LEADING;
        let baseline = top + size * BASELINE;
        for seg in segs {
            let sx = x + shift + seg.x;
            if seg.style.code {
                self.push(Op::Rect {
                    x: sx - 1.0,
                    y: top + height * 0.08,
                    w: seg.w + 2.0,
                    h: height * 0.86,
                    fill: Some(TINT),
                    stroke: None,
                });
            }
            let lift = if seg.style.sup { size * SUP_LIFT } else { 0.0 };
            self.push(Op::Text {
                x: sx,
                y: baseline - lift,
                text: seg.text.clone(),
                style: seg.style,
                size: drawn_size(seg.style, size),
                color,
            });
            if seg.style.strike {
                let y = baseline - size * 0.3;
                self.push(Op::Line {
                    x1: sx,
                    y1: y,
                    x2: sx + seg.w,
                    y2: y,
                    color,
                    width: STRIKE_WIDTH,
                });
            }
        }
    }

    /// Draw `text` as a line of its own, unwrapped: list and note markers.
    pub(super) fn draw_word(
        &mut self,
        text: &str,
        style: Style,
        x: f32,
        top: f32,
        size: f32,
        color: Rgb,
    ) {
        let w = self.fonts.face(style).width(text, drawn_size(style, size));
        let seg = Seg {
            text: text.to_string(),
            style,
            x: 0.0,
            w,
        };
        self.draw_line(&[seg], x, top, size, color, 0.0);
    }

    /// Wrapped text in `size`, every line placed with the notes it references.
    pub(super) fn paragraph(&mut self, runs: &[Run], size: f32, x: f32, width: f32, color: Rgb) {
        let height = size * LEADING;
        for line in self.wrap(runs, size, width) {
            self.need_notes(height, &self.refs(&line));
            self.draw_line(&line, x, self.y, size, color, 0.0);
            self.y += height;
        }
    }

    /// A horizontal rule across the content width at the cursor.
    pub(super) fn rule(&mut self, color: Rgb, width: f32) {
        let y = self.y;
        self.push(Op::Line {
            x1: MARGIN,
            y1: y,
            x2: PAGE_W - MARGIN,
            y2: y,
            color,
            width,
        });
    }

    /// A section title ("DESCRIPTION", "CHECKLIST") over a light rule.
    pub(super) fn section_title(&mut self, title: &str) {
        const SIZE: f32 = 9.0;
        const RULE_WIDTH: f32 = 0.6;
        // Never alone at the bottom of a page: the title and a line or two below it.
        self.need(40.0);
        self.y += 14.0;
        let runs = [Run {
            text: title.to_uppercase(),
            style: Style::BOLD,
        }];
        self.paragraph(&runs, SIZE, MARGIN, CONTENT_W, self.muted());
        self.y += 1.0;
        self.rule(self.rule_color(), RULE_WIDTH);
        self.y += 8.0;
    }
}
