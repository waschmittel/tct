use super::*;
use crate::outline::Stop;

fn view(viewport: usize, rows: usize) -> FocusView {
    let v = FocusView::new(AppMode::Normal, "c".into());
    v.layout.set(ViewLayout {
        width: DisplayCol::new(80),
        viewport,
        rows,
    });
    v
}

#[test]
fn scrolling_stays_within_the_text() {
    let mut v = view(10, 25);
    v.scroll(-3);
    assert_eq!(v.top(), 0);
    v.scroll(v.page());
    assert_eq!(v.top(), 10);
    v.scroll(100);
    assert_eq!(v.top(), 15, "the last page stays full");
    v.home();
    assert_eq!(v.top(), 0);
    v.end();
    assert_eq!(v.top(), 15);
    // Shorter than the viewport: nothing to scroll.
    let mut short = view(10, 4);
    short.scroll(3);
    short.end();
    assert_eq!(short.top(), 0);
}

#[test]
fn a_heading_past_the_last_page_is_the_reading_line_but_not_the_top() {
    let text = "# A\n\n\n\n\n\n# B\nx\n# C\ny";
    let mut v = view(6, 10);
    let outline = v.outline(text);
    assert_eq!(outline.rows, vec![0, 6, 8]);
    v.jump(Stop::Heading(2), &outline);
    assert_eq!((v.reading(), v.top()), (8, 4));
    // Scrolling moves from what is shown, so no key is dead.
    v.scroll(-1);
    assert_eq!((v.reading(), v.top()), (3, 3));
    v.jump(Stop::End, &outline);
    assert_eq!(v.top(), 4);
    v.jump(Stop::Start, &outline);
    assert_eq!(v.top(), 0);
}

#[test]
fn outline_maps_rendered_rows_back_to_source_rows() {
    // The paragraph wraps onto two rows at width 20; a table keeps one row
    // per line.
    let text = "# Head\nword word word word word word word word\n| a |\n|---|\n| b |\n## Sub";
    let outline = ViewOutline::of(text, DisplayCol::new(20));
    assert_eq!(outline.starts, vec![0, 1, 3, 4, 5, 6]);
    assert_eq!(outline.rows, vec![0, 6]);
    assert_eq!(outline.source_row(0), 0);
    assert_eq!(outline.source_row(2), 1, "a wrapped row");
    assert_eq!(outline.source_row(5), 4);
    assert_eq!(outline.source_row(99), 5);
}

#[test]
fn follow_reads_on_at_the_editors_line() {
    let text = "# Head\nword word word word word word word word\nlast";
    let mut v = view(2, 6);
    v.layout.set(ViewLayout {
        width: DisplayCol::new(20),
        ..v.layout.get()
    });
    v.follow(text, 2);
    assert_eq!(v.reading(), 3);
    // A row past the end (the editor's trailing empty line): the last one.
    v.follow(text, 9);
    assert_eq!(v.reading(), 3);
    v.follow("", 3);
    assert_eq!(v.reading(), 0);
}
