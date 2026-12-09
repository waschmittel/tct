//! The browser export (`p`/`P` with `App.web_sink`): its failures reach the
//! failure policy, which toasts the whole chain; the session goes on.

use super::*;
use crate::export::web::WebSink;
use crate::export::web::tests::{BreakingSink, Chunk, SharedBuf, parse};
use crate::test_support::with_temp_dir;

/// Complete sequences, then what follows the last one (a cut sequence).
fn split_cut(stream: &[u8]) -> (Vec<Chunk>, &[u8]) {
    let end = stream.iter().rposition(|&b| b == 0x07).map_or(0, |i| i + 1);
    (parse(&stream[..end]), &stream[end..])
}

/// Every chunk of one transfer was written, and nothing else.
fn assert_whole_transfer(buf: &SharedBuf) {
    let stream = buf.0.borrow();
    let (whole, cut) = split_cut(&stream);
    assert_eq!(whole.len(), whole[0].1, "chunks of the transfer");
    assert!(cut.is_empty());
}

#[test]
fn a_failing_browser_export_toasts_instead_of_crashing() {
    with_temp_dir(|| {
        for in_detail in [false, true] {
            let buf = SharedBuf::default();
            let mut app = app_on_board();
            app.web_sink = Some(BreakingSink::sink(&buf, 0, false));
            if in_detail {
                press(&mut app, KeyCode::Enter);
            }
            press(&mut app, KeyCode::Char('p'));
            let mode = if in_detail {
                AppMode::CardDetail
            } else {
                AppMode::Normal
            };
            assert_mode(&app, mode);
            assert_eq!(status(&app), "Export failed: terminal hung up: broken pipe");
            assert!(buf.0.borrow().is_empty());
        }
    });
}

#[test]
fn a_stream_that_breaks_mid_transfer_leaves_it_unfinished() {
    with_temp_dir(|| {
        let mut app = app_on_board();
        let intact = SharedBuf::default();
        app.web_sink = Some(intact.sink());
        press(&mut app, KeyCode::Char('p'));
        let budget = intact.0.borrow().len() / 2;

        let buf = SharedBuf::default();
        app.web_sink = Some(BreakingSink::sink(&buf, budget, false));
        press(&mut app, KeyCode::Char('p'));
        assert_mode(&app, AppMode::Normal);
        assert_eq!(status(&app), "Export failed: terminal hung up: broken pipe");

        let stream = buf.0.borrow();
        assert_eq!(stream.len(), budget);
        let (whole, cut) = split_cut(&stream);
        if let Some(first) = whole.first() {
            assert!(whole.len() < first.1, "fewer chunks than the transfer has");
        }
        assert!(cut.starts_with(b"\x1b]7733;"), "a chunk is cut");
    });
}

#[test]
fn a_failed_flush_fails_the_export() {
    with_temp_dir(|| {
        let buf = SharedBuf::default();
        let mut app = app_on_board();
        app.web_sink = Some(BreakingSink::sink(&buf, usize::MAX, true));
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(status(&app), "Export failed: terminal hung up: broken pipe");
        assert_whole_transfer(&buf);
    });
}

#[test]
fn a_pdf_over_the_limit_is_refused_without_writing() {
    with_temp_dir(|| {
        let buf = SharedBuf::default();
        let mut app = app_on_board();
        app.web_sink = Some(WebSink::with_max_bytes(Box::new(buf.clone()), 1));
        shift(&mut app, 'P');
        assert_mode(&app, AppMode::Normal);
        assert_toast(&app, "Export failed: PDF is too large to send (");
        assert!(buf.0.borrow().is_empty());
    });
}

#[test]
fn the_session_goes_on_after_a_failed_export() {
    with_temp_dir(|| {
        let buf = SharedBuf::default();
        let mut app = app_on_board();
        app.web_sink = Some(BreakingSink::sink(&buf, 0, false));
        press(&mut app, KeyCode::Char('p'));
        app.web_sink = Some(buf.sink());
        press(&mut app, KeyCode::Char('p'));
        assert_eq!(status(&app), "Sent card.pdf to your browser");
        assert_whole_transfer(&buf);
    });
}

fn shift(app: &mut App, c: char) {
    key(app, KeyCode::Char(c), KeyModifiers::SHIFT);
}
