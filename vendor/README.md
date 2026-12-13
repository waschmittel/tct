# Vendored crates

## `tui-textarea-2` (fork)

Upstream `tui-textarea-2` has no hanging indent for soft-wrapped lines. Our fork adds
`TextArea::set_wrap_continuation_indent(Some(fn(&str) -> usize))`: continuation rows of a
logical line wrap to `width - indent` and render/navigate with that indent (used by the
description editor so list items wrap like the markdown preview).

It also adds undo grouping: `TextArea::undo_mark()` / `undo_group_since(mark, key)` make the edits since `mark` one undo/redo step (equal keys in quick succession join), and `break_undo_run()` ends a typing run. The description editor uses it so table and list operations undo as one step.

It also fixes overlapping highlights: upstream resolves cursor, search, selection and
`custom_highlight` ranges with a push/pop style stack, which mis-styles ranges that overlap
without nesting (a selection crossing a custom highlight lost its selection color). The patched
`LineHighlighter::into_spans` (`highlight.rs`) cuts the line at every range edge and layers each
segment's ranges by rank (cursor 30, search 20, selection 10, custom = its priority; equal ranks
in insertion order), each patching the ones below (`Style::patch`) — except the cursor, which
stays opaque. tct-side tests: `insert::text_area_input::tests::*_crossing_a_custom_highlight_*`.

It also measures text per grapheme cluster, as ratatui draws it (ADR-0034): upstream summed
char widths, so `❤️` took one column and a ZWJ family six while ratatui draws both in two cells —
soft wrap spilled past the edge and the cursor column drifted. `util::cluster_width` is ratatui's
own `CellWidth` (0 for a cluster with a control char, which ratatui skips); wrap, screen map, tab
stops (`insert_tab`, the tab display) and alignment use it. The cursor never stops inside a
cluster: `Forward`/`Back` step over whole clusters, every other move, `Jump` and search snap to
the cluster edge in the direction moved (`snap_to_cluster`), Backspace/Delete remove the whole
cluster, and highlight layers widen to whole clusters (`snap_byte_to_cluster`), so a span edge
never splits one (ratatui draws the parts at other widths). Upstream tests that pinned per-char
positions inside clusters are adjusted; tests: `tests/clusters.rs`, `wrap.rs`'s
`glyph_wrap_measures_grapheme_clusters`.

It also exposes the soft wrap: `tui_textarea::soft_wrap(line, mode, width, tab_len, indent)` returns
the rows (byte range + hanging indent) the widget wraps a line into, so the read view breaks lines
exactly where the editor does (ADR-0015, `insert::text_area_input::soft_wrap`). And a no-break space
(U+00A0, U+2007, U+202F) is part of its word, not a break opportunity — upstream broke at every
`char::is_whitespace`; other spaces (U+3000 included) still break. Tests: `wrap.rs`'s
`no_break_spaces_do_not_break`, tct's `insert::text_area_input::tests::a_no_break_space_keeps_its_words_on_one_row`
and `ui::snapshot_tests::line_breaks`.

It also exposes the viewport's scroll position: `TextArea::viewport_top_row()` is the screen row
(soft-wrapped rows count) at the top of the viewport as of the last render, and
`set_viewport_top_row(row)` moves it for the next render, which clamps it as ever (cursor in view,
last page full). Focus mode (ADR-0039) puts a heading jumped to at the top and draws its scroll bar
and fringe rows from it. Test: `textarea.rs`'s `viewport_top_row_is_set_and_clamped_by_the_render`.

The fork is **upstream + one patch**: `vendor/patches/tui-textarea-2.patch`
(touches `wrap.rs`, `lib.rs`, `screen_map.rs`, `widget.rs`, `textarea.rs`, `history.rs`, `highlight.rs`, `util.rs`,
`Cargo.toml` (`ratatui-core` ≥ 0.1.2 for `CellWidth`, the `clusters` test) and four upstream tests; all
additions are marked `TCT patch`). Never edit `vendor/tui-textarea-2` without regenerating the patch.

```sh
scripts/vendor-textarea.sh check            # vendor/ == upstream + patch? its tests pass? newer upstream?
scripts/vendor-textarea.sh refresh-patch    # after editing vendor/tui-textarea-2/src
scripts/vendor-textarea.sh update [VER]     # bump: re-vendor VER (default latest) + re-apply patch
```

Bumping upstream: `update` → resolve any `*.rej` → `refresh-patch` → `check` → `cargo test` → commit.
The vendored crate is not a workspace member, so `cargo test` never runs its own tests (including
the patch's); `check` runs them on a copy (`--features search`, as tct uses it). Run it after
every edit under `vendor/`.

If upstream ever ships hanging indent, undo grouping, the highlight fix, cluster widths, a public soft wrap, no-break spaces and the viewport accessors, drop the fork: delete `vendor/`, restore the registry
dependency in `Cargo.toml`, and remove the `set_wrap_continuation_indent` call in
`src/insert/text_area_input.rs`.
