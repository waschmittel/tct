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

The fork is **upstream + one patch**: `vendor/patches/tui-textarea-2.patch`
(touches `wrap.rs`, `screen_map.rs`, `widget.rs`, `textarea.rs`, `history.rs`, `highlight.rs`; all additions are marked
`TCT patch`). Never edit `vendor/tui-textarea-2` without regenerating the patch.

```sh
scripts/vendor-textarea.sh check            # vendor/ == upstream + patch? its tests pass? newer upstream?
scripts/vendor-textarea.sh refresh-patch    # after editing vendor/tui-textarea-2/src
scripts/vendor-textarea.sh update [VER]     # bump: re-vendor VER (default latest) + re-apply patch
```

Bumping upstream: `update` → resolve any `*.rej` → `refresh-patch` → `check` → `cargo test` → commit.
The vendored crate is not a workspace member, so `cargo test` never runs its own tests (including
the patch's); `check` runs them on a copy (`--features search`, as tct uses it). Run it after
every edit under `vendor/`.

If upstream ever ships hanging indent, undo grouping and the highlight fix, drop the fork: delete `vendor/`, restore the registry
dependency in `Cargo.toml`, and remove the `set_wrap_continuation_indent` call in
`src/insert/text_area_input.rs`.
