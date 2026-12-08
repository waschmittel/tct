use anyhow::{Context, anyhow};
use chrono::{Datelike, Timelike};
use krilla::configure::{Archival, ConfigurationBuilder};
use krilla::geom::{PathBuilder, Point, Rect};
use krilla::metadata::Metadata;
use krilla::page::PageSettings;
use krilla::paint::{Fill, Stroke};
use krilla::text::TextDirection;
use krilla::{Document, SerializeSettings};

use super::*;
use crate::model::board::BoardMeta;
use crate::model::card::Card;

/// The laid-out `pages` as a PDF/A-2b document, with each page's header and
/// footer, and the card's metadata (`labels` become its keywords).
pub(super) fn emit(
    pages: &[Vec<Op>],
    fonts: &Fonts,
    board: &BoardMeta,
    list: &str,
    card: &Card,
    labels: &[String],
    (now, version): (chrono::DateTime<chrono::Utc>, &str),
) -> anyhow::Result<Vec<u8>> {
    let configuration = ConfigurationBuilder::new()
        .with_archival_validator(Archival::A2_B)
        .finish()
        .map_err(|e| anyhow!("PDF/A configuration: {e:?}"))?;
    let mut document = Document::new_with(SerializeSettings {
        compress_content_streams: true,
        configuration,
        ..SerializeSettings::default()
    });
    let location = format!("{} › {}", board.name, list);
    let mut metadata = Metadata::new()
        .creation_date(pdf_date(now))
        .title(card.title.clone())
        .creator("tct".to_string())
        .producer(format!("tct {version}"))
        .description(format!("{} / {}", board.name, list));
    if !labels.is_empty() {
        metadata = metadata.keywords(labels.to_vec());
    }
    document.set_metadata(metadata);

    let total = pages.len();
    let status = format!("{} {}", Lang::of(card).label(Label::Status), stamp(now));
    for (n, ops) in pages.iter().enumerate() {
        let mut page = document.start_page_with(
            PageSettings::from_wh(PAGE_W, PAGE_H).ok_or_else(|| anyhow!("invalid page size"))?,
        );
        let mut surface = page.surface();
        let chrome = page_chrome(fonts, card, &location, &status, n, total);
        for op in ops.iter().chain(&chrome) {
            draw_op(&mut surface, fonts, op)?;
        }
        surface.finish();
        page.finish();
    }
    document
        .finish()
        .map_err(|e| anyhow!("PDF generation failed: {e:?}"))
}

fn pdf_date(t: chrono::DateTime<chrono::Utc>) -> krilla::metadata::DateTime {
    krilla::metadata::DateTime::new(t.year() as u16)
        .month(t.month() as u8)
        .day(t.day() as u8)
        .hour(t.hour() as u8)
        .minute(t.minute() as u8)
        .second(t.second() as u8)
}

/// Line width of rectangle outlines (mono label chips, checkboxes).
const OUTLINE_WIDTH: f32 = 0.6;
/// Octicons are drawn on a 16 × 16 grid.
const OCTICON_GRID: f64 = 16.0;

fn fill((r, g, b): Rgb) -> Fill {
    Fill {
        paint: krilla::color::rgb::Color::new(r, g, b).into(),
        ..Fill::default()
    }
}

fn stroke((r, g, b): Rgb, width: f32) -> Stroke {
    Stroke {
        paint: krilla::color::rgb::Color::new(r, g, b).into(),
        width,
        ..Stroke::default()
    }
}

fn draw_op(surface: &mut krilla::surface::Surface, fonts: &Fonts, op: &Op) -> anyhow::Result<()> {
    match op {
        Op::Text {
            x,
            y,
            text,
            style,
            size,
            color,
        } => {
            surface.set_stroke(None);
            surface.set_fill(Some(fill(*color)));
            surface.draw_text(
                Point::from_xy(*x, *y),
                fonts.face(*style).pdf.clone(),
                *size,
                text,
                false,
                TextDirection::Auto,
            );
        }
        Op::Rect {
            x,
            y,
            w,
            h,
            fill: fill_color,
            stroke: stroke_color,
        } => {
            let rect =
                Rect::from_xywh(*x, *y, *w, *h).ok_or_else(|| anyhow!("degenerate rectangle"))?;
            let mut path = PathBuilder::new();
            path.push_rect(rect);
            let path = path
                .finish()
                .ok_or_else(|| anyhow!("degenerate rectangle"))?;
            surface.set_fill(fill_color.map(fill));
            surface.set_stroke(stroke_color.map(|c| stroke(c, OUTLINE_WIDTH)));
            surface.draw_path(&path);
        }
        Op::Icon {
            kind,
            x,
            y,
            size,
            color,
        } => {
            let path = icon_path(*kind, *x, *y, *size)?;
            surface.set_stroke(None);
            surface.set_fill(Some(fill(*color)));
            surface.draw_path(&path);
        }
        Op::Line {
            x1,
            y1,
            x2,
            y2,
            color,
            width,
        } => {
            let mut path = PathBuilder::new();
            path.move_to(*x1, *y1);
            path.line_to(*x2, *y2);
            let path = path.finish().ok_or_else(|| anyhow!("degenerate line"))?;
            surface.set_fill(None);
            surface.set_stroke(Some(stroke(*color, *width)));
            surface.draw_path(&path);
        }
    }
    Ok(())
}

/// The Octicon of `kind`, scaled into the `size` square at (`x`, `y`).
fn icon_path(kind: Alert, x: f32, y: f32, size: f32) -> anyhow::Result<krilla::geom::Path> {
    let svg = kurbo::BezPath::from_svg(kind.octicon_path()).context("bundled icon is unusable")?;
    let scale = f64::from(size) / OCTICON_GRID;
    let (ox, oy) = (f64::from(x), f64::from(y));
    let place = |pt: kurbo::Point| ((ox + pt.x * scale) as f32, (oy + pt.y * scale) as f32);
    let mut path = PathBuilder::new();
    for el in svg.elements() {
        match *el {
            kurbo::PathEl::MoveTo(a) => {
                let (ax, ay) = place(a);
                path.move_to(ax, ay);
            }
            kurbo::PathEl::LineTo(a) => {
                let (ax, ay) = place(a);
                path.line_to(ax, ay);
            }
            kurbo::PathEl::QuadTo(a, b) => {
                let ((ax, ay), (bx, by)) = (place(a), place(b));
                path.quad_to(ax, ay, bx, by);
            }
            kurbo::PathEl::CurveTo(a, b, c) => {
                let ((ax, ay), (bx, by), (cx, cy)) = (place(a), place(b), place(c));
                path.cubic_to(ax, ay, bx, by, cx, cy);
            }
            kurbo::PathEl::ClosePath => path.close(),
        }
    }
    path.finish().ok_or_else(|| anyhow!("degenerate icon"))
}
