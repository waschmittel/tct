use std::time::Instant;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::syntax::Tree;

fn outline(text: &str) -> Vec<Heading> {
    headings(&Tree::parse(text))
}

fn h(row: usize, level: u8, title: &str) -> Heading {
    Heading {
        row,
        level,
        title: title.into(),
    }
}

#[test]
fn headings_are_document_level_with_markup_and_refs_dropped() {
    let text = "\
# Intro
text
## **Bold** and `code`[^1]
```
# not a heading
```
> # quoted
>>>
# in a quote
>>>
### Deep ###
[^1]: # note";
    assert_eq!(
        outline(text),
        vec![
            h(0, 1, "Intro"),
            h(2, 2, "Bold and code"),
            h(10, 3, "Deep ###"),
        ]
    );
}

#[test]
fn no_headings_no_outline() {
    assert!(outline("text\n- list\n#hashtag").is_empty());
    assert!(outline("").is_empty());
}

#[test]
fn current_is_the_last_heading_at_or_above() {
    let rows = [2, 5, 9];
    assert_eq!(current(&rows, 0), None);
    assert_eq!(current(&rows, 2), Some(0));
    assert_eq!(current(&rows, 4), Some(0));
    assert_eq!(current(&rows, 5), Some(1));
    assert_eq!(current(&rows, 100), Some(2));
    assert_eq!(current(&[], 3), None);
}

#[test]
fn next_stops_at_every_heading_then_the_end() {
    let rows = [2, 5, 9];
    assert_eq!(next(&rows, 0), Stop::Heading(0));
    assert_eq!(next(&rows, 2), Stop::Heading(1));
    assert_eq!(next(&rows, 6), Stop::Heading(2));
    assert_eq!(next(&rows, 9), Stop::End);
    assert_eq!(next(&[], 0), Stop::End);
}

#[test]
fn previous_goes_to_the_section_start_first() {
    let rows = [2, 5, 9];
    assert_eq!(previous(&rows, 7), Stop::Heading(1), "section start");
    assert_eq!(
        previous(&rows, 5),
        Stop::Heading(0),
        "on a heading: the one before"
    );
    assert_eq!(previous(&rows, 3), Stop::Heading(0));
    assert_eq!(previous(&rows, 2), Stop::Start, "on the first heading");
    assert_eq!(previous(&rows, 1), Stop::Start, "above the first heading");
    assert_eq!(previous(&[], 4), Stop::Start);
}

#[test]
fn ancestors_are_the_shallower_headings_above() {
    let hs = vec![
        h(0, 1, "a"),
        h(1, 2, "b"),
        h(2, 3, "c"),
        h(3, 2, "d"),
        h(4, 4, "e"),
    ];
    assert_eq!(ancestors(&hs, 4), vec![3, 0]);
    assert_eq!(ancestors(&hs, 2), vec![1, 0]);
    assert!(ancestors(&hs, 0).is_empty());
}

#[test]
fn peek_shows_for_a_while_and_the_navigator_until_closed() {
    let now = Instant::now();
    let mut peek = TocPeek::default();
    assert!(!peek.visible());
    peek.show(now);
    peek.tick(now + PEEK_TTL / 2);
    assert!(peek.visible());
    peek.tick(now + PEEK_TTL);
    assert!(!peek.visible());

    peek.show(now);
    assert!(peek.pops_up(true), "pinned but without room: after a jump");
    assert!(!peek.pops_up(false), "not pinned: only on request");
    peek.hide();

    peek.navigate();
    assert!(peek.pops_up(false));
    peek.tick(now + PEEK_TTL * 10);
    assert!(peek.visible() && peek.navigating());
    peek.hide();
    assert!(!peek.visible() && !peek.navigating());
}

#[test]
fn scroll_keeps_the_current_entry_off_the_edges() {
    // Fits: never scrolls.
    assert_eq!(scroll(5, Some(3), 4, 10), 0);
    // Moving down: scrolls once the entry is within 3 of the bottom.
    assert_eq!(scroll(0, Some(6), 20, 10), 0);
    assert_eq!(scroll(0, Some(7), 20, 10), 1);
    assert_eq!(scroll(1, Some(8), 20, 10), 2);
    // Moving up again keeps the offset until the top margin.
    assert_eq!(scroll(2, Some(5), 20, 10), 2);
    assert_eq!(scroll(2, Some(4), 20, 10), 1);
    // Clamped at either end.
    assert_eq!(scroll(0, Some(19), 20, 10), 10);
    assert_eq!(scroll(10, Some(0), 20, 10), 0);
    assert_eq!(scroll(50, None, 20, 10), 10);
    // Tiny heights: the margin shrinks so the entry stays visible.
    for height in 1..4 {
        for cur in 0..20 {
            let top = scroll(0, Some(cur), 20, height);
            assert!(
                (top..top + height).contains(&cur),
                "h{height} cur{cur} top{top}"
            );
        }
    }
}

#[test]
fn the_navigator_takes_plain_and_shifted_arrows_only() {
    let k = |code, m| nav_key(KeyEvent::new(code, m), false);
    assert_eq!(k(KeyCode::Up, KeyModifiers::NONE), Some(NavKey::Up));
    assert_eq!(
        k(KeyCode::PageDown, KeyModifiers::SHIFT),
        Some(NavKey::Down)
    );
    assert_eq!(k(KeyCode::Up, KeyModifiers::ALT), None);
    assert_eq!(k(KeyCode::Down, KeyModifiers::CONTROL), None);
    assert_eq!(
        k(KeyCode::Char('o'), KeyModifiers::CONTROL),
        Some(NavKey::Close)
    );
    assert_eq!(
        k(KeyCode::Char('o'), KeyModifiers::NONE),
        None,
        "typed text"
    );
    assert_eq!(k(KeyCode::Char('j'), KeyModifiers::NONE), None);
    let v = |code| nav_key(KeyEvent::new(code, KeyModifiers::NONE), true);
    assert_eq!(v(KeyCode::Char('j')), Some(NavKey::Down));
    assert_eq!(v(KeyCode::Char('[')), Some(NavKey::Up));
    assert_eq!(v(KeyCode::Char('o')), Some(NavKey::Close));
    assert_eq!(v(KeyCode::Enter), Some(NavKey::Close));
}
