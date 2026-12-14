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

/// `ViewOutline::notes` as (start, end) pairs.
fn notes(o: &ViewOutline, rows: Range<usize>) -> Vec<(usize, usize)> {
    o.notes(rows).iter().map(|r| (r.start, r.end)).collect()
}

/// Notes for the viewport `rows`: referenced there, defined out of them, in
/// the order first referenced, once each, trailing blank rows dropped; a
/// reference without a definition has none.
#[test]
fn notes_are_the_footnotes_referenced_in_view_and_defined_out_of_it() {
    let text = "b[^b] a[^a] b again[^b] none[^x]\nmore[^a]\n\n[^a]: A.\n[^b]: B.\n\n    B2.\n\n";
    let o = ViewOutline::of(text, DisplayCol::new(80));
    // Rows: 0 refs, 1 more, 2 blank, 3 [^a], 4 [^b], 5 blank, 6 B2, 7 blank.
    assert_eq!(notes(&o, 0..1), [(4, 7), (3, 4)]);
    assert_eq!(notes(&o, 1..2), [(3, 4)]);
    // A definition wholly in view is not repeated; a partly visible one is.
    assert_eq!(notes(&o, 0..5), [(4, 7)]);
    assert!(o.notes(0..8).is_empty());
    assert!(o.notes(2..3).is_empty(), "no reference in view");
    // A reference inside a note counts too.
    let nested = ViewOutline::of("x[^a]\n\n[^a]: see[^b]\n[^b]: B.", DisplayCol::new(80));
    assert_eq!(notes(&nested, 2..3), [(3, 4)]);
    assert!(
        ViewOutline::of("", DisplayCol::new(80))
            .notes(0..5)
            .is_empty()
    );
}

/// Find in the view: the bar opens on the last query and searches on from
/// the top of the viewport; the current match is brought into view, and
/// again by the next render once the bar and notes have taken their rows.
#[test]
fn find_searches_from_the_viewport_and_reveals_the_match() {
    let text: String = (0..30).map(|i| format!("line {i}\n")).collect();
    let mut v = view(10, 30);
    v.scroll(5);
    v.open_find(&text);
    assert!(v.find_bar());
    let typed = |v: &mut FocusView, s: &str| {
        v.find_mut().unwrap().query.paste(s);
        v.refind(&text);
    };
    typed(&mut v, "line 2");
    // From row 5: "line 20" is the first at or after it; shown on the last row.
    let f = v.find().unwrap();
    assert_eq!(f.matches[f.current.unwrap()].row, 20);
    assert_eq!(v.top(), 11);
    // The render's viewport is smaller (the bar): it scrolls on.
    v.layout.set(ViewLayout {
        viewport: 8,
        ..v.layout.get()
    });
    v.apply_reveal();
    assert_eq!(v.top(), 13);
    v.end_reveal();
    // Backwards wraps from "line 20" to "line 2", above: it goes to the top.
    assert!(v.find_step(&text, false));
    assert_eq!(v.top(), 2);
    // Closing the bar keeps the marks; `Esc` again drops them.
    v.close_find_bar();
    assert!(!v.find_bar() && v.find().is_some());
    v.clear_find();
    assert!(v.find().is_none());
    // `n` repeats the remembered query from the viewport's top.
    v.scroll(10);
    assert!(v.find_step(&text, true));
    let f = v.find().unwrap();
    assert_eq!(f.matches[f.current.unwrap()].row, 20);
    // Reopening keeps the query and options.
    v.open_find(&text);
    assert_eq!(v.find().unwrap().query.buffer, "line 2");
    // A scroll drops a pending reveal: the render does not undo it.
    v.find_step(&text, true);
    v.scroll(-5);
    let top = v.top();
    v.apply_reveal();
    assert_eq!(v.top(), top);
}

#[test]
fn find_step_without_a_search_or_match_finds_nothing() {
    let mut v = view(10, 30);
    assert!(!v.find_step("text", true), "nothing searched yet");
    v.open_find("text");
    v.find_mut().unwrap().query.paste("nope");
    v.refind("text");
    assert!(!v.find_step("text", true));
    assert_eq!(v.find().unwrap().status_label().as_deref(), Some("0/0"));
}
