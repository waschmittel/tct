# Editor syntax highlighting: the read view's classifier as layered textarea highlights

The description editor highlights its buffer with the same styles as the read view. `ui/markdown/` is split into a *classifier* (`classify.rs`: every source line — since ADR-0032 every line node of the syntax tree — becomes gapless `Run`s, i.e. styled byte ranges over the unchanged text, plus a `Glyph` for same-width substitutes and a `Layout`) and the read view's *layout* (`mod.rs`: wrapping, glyph substitution). `MarkdownEditor` (`insert/markdown_editor/highlight.rs`) re-classifies after every key and paste when the text changed and applies the non-default runs as `TextArea::custom_highlight`s (priority 5). The vendored `tui-textarea-2` layers overlapping highlights (vendor patch, `highlight.rs`) so selection, search matches and the cursor show on top of them.

## Why

1. **One dialect.** The read view, the editor and the PDF must agree on the syntax (`>>>` quotes, alerts, footnotes, matrix tables are tct's own). A second tokenizer for the editor would drift; reusing the read view's code makes "editor colors = preview colors" true by construction. ADR-0015 already guarantees the read view never moves characters, so its styling maps 1:1 onto source positions — only tables (re-aligned) and code blocks (indented by two) differ, and those are layout, not classification.
2. **Fix the vendored crate rather than work around it.** Upstream resolves cursor/search/selection/custom ranges with a push/pop style stack that mis-styles partial overlaps (a selection crossing a bold word lost its selection color past the word's end). The fix — cut the line at every range edge, patch the covering layers by rank, cursor opaque — is small, has a clear contract and is worth upstreaming; the patch is already maintained.
3. **Rebuild on text change only.** Selection, search and cursor stay with the textarea, so highlights depend on the text alone: a hash of the lines skips unchanged keys, and the render site `debug_assert!`s the highlights are current (`highlights_are_current`), so a new text-changing path that misses the refresh fails tests instead of showing stale colors.

## Considered and rejected

- **A separate editor tokenizer.** Simplest to start, but a second markdown dialect to keep in step with the read view and the PDF.
- **`pulldown-cmark` offsets, `syntect`, `tree-sitter-md`.** None knows tct's dialect, so the editor would disagree with the read view and PDF; `syntect` and tree-sitter add heavy dependencies (regex engines, C grammars) for "basic" highlighting.
- **Client-side pre-combined segments without a vendor change.** Cut a gapless partition at every token, selection, search and cursor edge and give each segment its final style (priority between search and cursor): works, but depends on undocumented internals (ranks 10/20/30, sort order at equal positions) and must be rebuilt on every cursor move.
- **Restyling the rendered buffer via `cursor_at_position`.** Documented API, but padding cells need heuristics and the hanging-indent patch's extra span is not accounted for in the screen-to-text mapping.

## Consequences

- `MarkdownEditor::new` takes the board accent (headings, list markers).
- New markdown syntax goes into the classifier; both views pick it up. Tests pin the gapless invariant, classifier = read view char for char (`ui/markdown/tests.rs`), editor cells = classifier (`markdown_editor/tests/highlight.rs`), and text + style goldens of both views (`ui/snapshot_tests/highlight.rs`: the `test_support::MARKDOWN_VARIANTS` fixture in all three color tiers, wrapping, scrolling, selection, Find, paste mode).
- The vendor patch grows by the layering fix; `scripts/vendor-textarea.sh check` now also runs the fork's own tests, which `cargo test` never does.
