use super::*;
use crate::export::blocks::{self, Run};
use crate::insert::table::{Align, Table};

/// Type size and horizontal cell padding to try, roomiest first: a crowded
/// table gives up padding, then type size, before it breaks words.
const FITS: [(f32, f32); 4] = [(9.5, 5.0), (9.5, 3.0), (8.5, 2.5), (7.5, 2.0)];
/// Vertical cell padding.
const PAD_Y: f32 = 2.5;

/// A table row laid out: the wrapped lines of each cell, and the row's height.
pub(super) struct TableRow {
    cells: Vec<Vec<Vec<Seg>>>,
    height: f32,
}

impl<'f> Flow<'f> {
    /// Column widths: the full text where it fits; otherwise every column
    /// keeps its longest word and the rest of the width is shared out in
    /// proportion to how much more each column would like. The flag says
    /// whether every column got at least its longest word.
    pub(super) fn table_widths(
        &self,
        cells: &[Vec<Vec<Run>>],
        cols: usize,
        size: f32,
        pad: f32,
    ) -> (Vec<f32>, bool) {
        let column = |c: usize, measure: &dyn Fn(&[Run]) -> f32| {
            cells.iter().map(|row| measure(&row[c])).fold(0.0, f32::max) + 2.0 * pad
        };
        let unwrapped = |runs: &[Run]| {
            self.wrap(runs, size, f32::MAX)
                .iter()
                .map(|l| l.last().map_or(0.0, |g| g.x + g.w))
                .fold(0.0, f32::max)
        };
        let natural: Vec<f32> = (0..cols).map(|c| column(c, &unwrapped)).collect();
        if !overflows(natural.iter().sum(), CONTENT_W) {
            return (natural, true);
        }
        let longest_word = |runs: &[Run]| {
            self.atoms(runs, size)
                .iter()
                .map(|a| if let Atom::Word(_, _, w) = a { *w } else { 0.0 })
                .fold(0.0, f32::max)
        };
        let minimum: Vec<f32> = (0..cols)
            .map(|c| column(c, &longest_word).min(natural[c]))
            .collect();
        let min_total: f32 = minimum.iter().sum();
        if min_total >= CONTENT_W {
            return (
                minimum.iter().map(|w| w * CONTENT_W / min_total).collect(),
                false,
            );
        }
        let wanted: f32 = natural.iter().zip(&minimum).map(|(n, m)| n - m).sum();
        let spare = CONTENT_W - min_total;
        (
            minimum
                .iter()
                .zip(&natural)
                .map(|(m, n)| m + (n - m) * spare / wanted)
                .collect(),
            true,
        )
    }

    /// The first of `FITS` that keeps every word whole, else the tightest:
    /// type size, horizontal padding and column widths.
    fn fit_columns(&self, cells: &[Vec<Vec<Run>>], cols: usize) -> (f32, f32, Vec<f32>) {
        let mut tightest = None;
        for (size, pad_x) in FITS {
            let (widths, whole_words) = self.table_widths(cells, cols, size, pad_x);
            if whole_words {
                return (size, pad_x, widths);
            }
            tightest = Some((size, pad_x, widths));
        }
        tightest.expect("FITS is not empty")
    }

    pub(super) fn rule_across(&mut self, y: f32, x: f32, width: f32, thickness: f32) {
        self.push(Op::Line {
            x1: x,
            y1: y,
            x2: x + width,
            y2: y,
            color: self.ink(),
            width: thickness,
        });
    }

    /// Booktabs-like: heavy rules above and below, a light rule under the
    /// centered bold header; tables with more than 7 rows or 3 columns also get
    /// thin vertical lines between columns and at both edges. No row separators.
    ///
    /// A *matrix* (empty top-left cell, `Table::is_matrix`) has labels on the
    /// left too, so it differs in these ways:
    /// - the first column is bold like the header;
    /// - it has no top or bottom border and no outer vertical lines, so the
    ///   corner cell is open above and to its left;
    /// - heavy lines (`HEAVY_RULE`) always separate the labels from the
    ///   contents: under the header row and right of the first column;
    /// - column lines follow the *content* columns: only with more than 3 of
    ///   them (so more than 4 columns in all);
    /// - thin row separators appear with more than 7 rows (as column lines do
    ///   in normal tables), whatever the column count.
    pub(super) fn table(&mut self, table: &Table) {
        let matrix = table.is_matrix();
        let cells = self.cell_runs(table);
        let (size, pad_x, widths) = self.fit_columns(&cells, table.cols());
        let width: f32 = widths.iter().sum();
        let (col_lines, row_lines) = if matrix {
            (table.cols() - 1 > 3, table.rows.len() > 7)
        } else {
            (table.rows.len() > 7 || table.cols() > 3, false)
        };
        let layout = TableLayout {
            widths: &widths,
            aligns: &table.aligns,
            left: MARGIN + (CONTENT_W - width) / 2.0,
            width,
            size,
            pad_x,
            pad_y: PAD_Y,
            col_lines,
            row_lines,
            matrix,
        };
        let rows: Vec<TableRow> = cells
            .iter()
            .map(|row| self.lay_out_row(row, &layout))
            .collect();
        let (header, body) = rows.split_first().expect("a table has a header row");

        // The header stays with the first body row.
        let first_rows = rows.iter().take(2).map(|r| r.height).sum::<f32>();
        let first_refs: Vec<usize> = rows.iter().take(2).flat_map(|r| self.row_refs(r)).collect();
        self.need_notes(first_rows + 2.0, &first_refs);
        self.y += 2.0;
        self.table_header(header, &layout);
        for (i, row) in body.iter().enumerate() {
            if layout.row_lines && i > 0 {
                self.rule_across(self.y, layout.left, width, MIDRULE);
            }
            let nums = self.row_refs(row);
            if !self.fits(row.height, &nums) && self.y > MARGIN {
                if !layout.open_ends() {
                    self.rule_across(self.y, layout.left, width, MIDRULE);
                }
                self.new_page();
                self.y = MARGIN + 2.0;
                let header_refs = self.row_refs(header);
                self.register(header.height, &header_refs);
                self.table_header(header, &layout);
            }
            self.register(row.height, &nums);
            self.table_row(row, false, &layout);
        }
        if !layout.open_ends() {
            self.rule_across(self.y, layout.left, width, HEAVY_RULE);
        }
        self.y += 6.0;
    }

    /// The runs of every cell: the header row bold, and in a matrix the
    /// first column too.
    fn cell_runs(&self, table: &Table) -> Vec<Vec<Vec<Run>>> {
        let matrix = table.is_matrix();
        table
            .rows
            .iter()
            .enumerate()
            .map(|(r, row)| {
                row.iter()
                    .enumerate()
                    .map(|(c, text)| {
                        let bold = r == 0 || (matrix && c == 0);
                        let base = if bold { Style::BOLD } else { Style::default() };
                        blocks::inline(text, base, self.lang)
                    })
                    .collect()
            })
            .collect()
    }

    fn lay_out_row(&self, row: &[Vec<Run>], t: &TableLayout) -> TableRow {
        let cells: Vec<Vec<Vec<Seg>>> = row
            .iter()
            .zip(t.widths)
            .map(|(runs, w)| self.wrap(runs, t.size, w - 2.0 * t.pad_x))
            .collect();
        let lines = cells.iter().map(Vec::len).max().unwrap_or(1).max(1);
        TableRow {
            cells,
            height: lines as f32 * (t.size * LEADING) + 2.0 * t.pad_y,
        }
    }

    /// Footnote numbers referenced in a table row.
    pub(super) fn row_refs(&self, row: &TableRow) -> Vec<usize> {
        row.cells
            .iter()
            .flatten()
            .flat_map(|l| self.refs(l))
            .collect()
    }

    /// The header row between its rules; also repeated on each new page.
    fn table_header(&mut self, header: &TableRow, t: &TableLayout) {
        self.top_rule(t);
        self.table_row(header, true, t);
        self.header_rule(t);
    }

    /// Rule above the header; a matrix has none.
    pub(super) fn top_rule(&mut self, t: &TableLayout) {
        if t.open_ends() {
            return;
        }
        self.rule_across(self.y, t.left, t.width, HEAVY_RULE);
    }

    /// Rule under the header: light, but heavy in a matrix where it separates
    /// the column labels from the contents.
    pub(super) fn header_rule(&mut self, t: &TableLayout) {
        let thickness = if t.matrix { HEAVY_RULE } else { MIDRULE };
        self.rule_across(self.y, t.left, t.width, thickness);
    }

    pub(super) fn table_row(&mut self, row: &TableRow, header: bool, t: &TableLayout) {
        let top = self.y;
        let mut x = t.left;
        for (c, lines) in row.cells.iter().enumerate() {
            let align = if header { Align::Center } else { t.aligns[c] };
            for (l, line) in lines.iter().enumerate() {
                let used = line.last().map_or(0.0, |s| s.x + s.w);
                let room = t.widths[c] - 2.0 * t.pad_x - used;
                let shift = match align {
                    Align::Right => room,
                    Align::Center => room / 2.0,
                    _ => 0.0,
                };
                let line_top = top + t.pad_y + l as f32 * t.size * LEADING;
                self.draw_line(
                    line,
                    x + t.pad_x,
                    line_top,
                    t.size,
                    self.ink(),
                    shift.max(0.0),
                );
            }
            x += t.widths[c];
        }
        self.column_lines(top, row.height, t);
        self.y += row.height;
    }

    /// The vertical lines of a row: left of each column and right of the last.
    fn column_lines(&mut self, top: f32, height: f32, t: &TableLayout) {
        let mut x = t.left;
        for (i, w) in std::iter::once(&0.0).chain(t.widths).enumerate() {
            x += w;
            let divider = t.matrix && i == 1; // labels | contents
            let outer = i == 0 || i == t.widths.len();
            if !(t.col_lines || divider) || (t.matrix && outer) {
                continue;
            }
            let width = if divider { HEAVY_RULE } else { MIDRULE };
            self.push(Op::Line {
                x1: x,
                y1: top,
                x2: x,
                y2: top + height,
                color: self.ink(),
                width,
            });
        }
    }
}
