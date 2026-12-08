use chrono::Local;

use super::*;
use crate::export::blocks::Style;
use crate::model::card::Card;

/// Text size of the running header and the footer.
const SIZE: f32 = 8.0;
/// Least room between the two texts of a header or footer line.
const GAP: f32 = 16.0;

/// `text` cut to fit `max` points, ending in `…` when it had to be cut.
pub(super) fn fit(face: &Face, text: &str, size: f32, max: f32) -> String {
    let mut text = face.clean(text);
    if !overflows(face.width(&text, size), max) {
        return text;
    }
    let ellipsis = face.width("…", size);
    while overflows(face.width(&text, size) + ellipsis, max) && text.pop().is_some() {}
    format!("{}…", text.trim_end())
}

/// A time as printed in the PDF, in the local time zone.
pub(super) fn stamp(t: chrono::DateTime<chrono::Utc>) -> String {
    t.with_timezone(&Local).format("%Y-%m-%d %H:%M").to_string()
}

/// Running header (from the second page on) and footer of page `n` of
/// `total`. `status` is the "Status" stamp: when the PDF was made.
pub(super) fn page_chrome(
    fonts: &Fonts,
    card: &Card,
    location: &str,
    status: &str,
    n: usize,
    total: usize,
) -> Vec<Op> {
    let small = |x: f32, y: f32, text: String| Op::Text {
        x,
        y,
        text,
        style: Style::default(),
        size: SIZE,
        color: MUTED,
    };
    let right_aligned = |text: &str| PAGE_W - MARGIN - fonts.sans.width(text, SIZE);
    let mut chrome = Vec::new();
    if n > 0 {
        let status_x = right_aligned(status);
        let room = status_x - MARGIN - GAP;
        chrome.push(small(
            MARGIN,
            HEADER_BASELINE,
            fit(&fonts.sans, &card.title, SIZE, room),
        ));
        chrome.push(small(status_x, HEADER_BASELINE, status.to_string()));
        chrome.push(Op::Line {
            x1: MARGIN,
            y1: HEADER_BASELINE + 5.0,
            x2: PAGE_W - MARGIN,
            y2: HEADER_BASELINE + 5.0,
            color: RULE,
            width: 0.6,
        });
    }
    let counter = format!("{} / {}", n + 1, total);
    let room = CONTENT_W - fonts.sans.width(&counter, SIZE) - GAP;
    chrome.push(small(
        MARGIN,
        FOOTER_BASELINE,
        fit(&fonts.sans, location, SIZE, room),
    ));
    chrome.push(small(right_aligned(&counter), FOOTER_BASELINE, counter));
    chrome
}
