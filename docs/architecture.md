# Architecture

Source tree overview. For system context, runtime views, and quality scenarios
see the [arc42 document](arc42.md); for design decisions see [docs/adr/](adr/).

```
src/
  footnote.rs        # Footnotes `[^x]` / `[^x]: …`: numbering, renumbering, labels; found by the syntax tree (ADR-0017)
  alert.rs           # Alert kinds (`[!note]` …): parsing, colors, icons (ADR-0016)
  tabs.rs            # Tabs -> spaces to the next stop, one rule for editor, read view, PDF (ADR-0030)
  text_units/        # Bytes vs `CharCol` vs `DisplayCol` (per grapheme cluster, as ratatui draws), `Pos`; the textarea's cursor in those units (ADR-0034)
  syntax/            # The markdown dialect as one lossless syntax tree; every consumer reads it (ADR-0032)
    mod.rs           # `Tree`, `Node`, `Kind`; queries (row, enclosing, in_code, references, footnotes, position)
    parse.rs         # Block parser: precedence, containers (code, `>>>` quotes, citations, tables, footnotes)
    inline.rs        # Inline nodes: spans (inline_markup.rs) and footnote references
    line.rs          # Line recognizers: fences, quote fences, citations, alerts, list markers, headings, footnotes
    table.rs         # Table line syntax: cells, delimiter rows, pipes, matrix headers
    tests.rs         # Lossless/nesting invariants over a random corpus, outline golden, structure cases
  outline.rs         # A description's headings: heading navigation stops (PgUp/PgDn), outline state `TocPeek` (ADR-0039)
  focus.rs           # Focus view state (`App.focus`): reading line, return mode, last layout (ADR-0039); find and notes (ADR-0040)
  inline_markup.rs   # Inline spans (`**`, `*`, `~~`, `` ` ``): one matcher for terminal and PDF (ADR-0029)
  main.rs            # Entry point, CLI dispatch, TUI event loop (bracketed paste)
  app.rs             # App state, AppMode, LoadedBoard, on_tick reload
  app/clipboard.rs   # Internal clipboard buffer, system clipboard, OSC 52
  board_editor/      # Aggregate root for the open board (ADR-0001/0002)
    mod.rs           # BoardEditor, errors, load/reload
    apply.rs         # `apply(Command)`: all domain mutations
    selection.rs     # Selection + card-detail cursor verbs (ADR-0002)
    accessors.rs     # Archived-card access, `last_added_card_id`
    moves.rs         # Card/list moves
    helpers.rs       # Positions, `card_mut`, `commit_pending`
    invariants.rs    # Debug-build structural invariants
    repair.rs        # Load-time repair of dangling references
    tests/           # basics, history, persistence, invariants
  board_directory.rs # Board collection: create/archive/rename/order (ADR-0004)
  command.rs         # Command enum — sole chokepoint for domain mutations (ADR-0002)
  event.rs           # Crossterm event polling (key, paste, tick)
  term_caps.rs       # Terminal capability detection + color/glyph degradation; `dim` for the focus fringes (ADR-0039)
  term_out.rs        # outln!/errln! — control-char-safe output for the CLI surfaces
  terminal_guard.rs  # TUI terminal, restored on every exit from the session
  plural.rs          # Counted nouns ("1 card", "2 cards") for TUI and CLI text
  text_diff.rs       # Line diff for the history detail pane
  export/
    mod.rs           # Card export entry point (`card_pdf`)
    lang.rs          # Language detection (whichlang): quotes, fixed texts, alert titles (ADR-0018)
    blocks.rs        # Syntax tree -> blocks/runs and notes for the PDF layout (`>>>` quotes, ADR-0015; alerts, ADR-0016; footnotes, ADR-0017)
    pdf/             # Layout + PDF/A-2b emission (krilla, bundled DejaVu fonts); Mono/Color themes (ADR-0014), matrix tables (ADR-0013)
      mod.rs         # Constants, draw ops, `Flow` state, `render`/`render_at`
      fonts.rs       # Bundled faces, glyph metrics
      flow.rs        # Flow core: palette, page breaks, keep-together
      notes.rs       # Footnote areas per page, `finish` (ADR-0017)
      text.rs        # Atoms, wrapping, paragraphs, rules
      body.rs        # Block dispatch: text blocks, code blocks, sections
      table.rs       # Table layout and drawing (ADR-0013)
      card.rs        # Label chips, checklist
      chrome.rs      # Running header and footer
      layout.rs      # Whole-card layout
      emit.rs        # Ops -> krilla PDF
      tests/         # basics, pagination, tables, text, themes, alerts, footnotes, corner_cases (+ example PDFs)
    path.rs          # Default file name, typed-path resolution, directory suggestions
    web.rs           # Browser sessions: `WebSink`, PDF sent through the terminal stream (OSC 7733, ADR-0035)
  cli/
    mod.rs           # CLI dispatch; commands return errors to main (the only exit)
    help.rs          # `tct --help [topic]`: overview, cli/examples/env, embedded README + user guide (`--toc`, `--section`)
    boards.rs        # `tct boards`
    lists.rs         # `tct lists`
    cards.rs         # `tct cards`
    checklist.rs     # `tct checklist`
    labels.rs        # `tct labels`
    search.rs        # `tct search`
    lookup.rs        # ID/name resolution; open_board: find + load once via BoardEditor
    util.rs          # Flag parsing + output formatting helpers
  model/
    board.rs         # BoardMeta (id derived from its directory), ListMeta (inline in board.json)
    card.rs          # Card (id derived from its file name; list_id, position), ChecklistItem, history
    id.rs            # BoardId/CardId/ListId/LabelId — validated id newtypes
    label.rs         # Label, LabelColor (pastel generation)
    list.rs          # CardList (derived view) + build_lists/ordered_card_ids
    rank.rs          # Fractional ranking shared by Cards in a List and Boards
  git_sync/
    mod.rs           # Only module that runs `git`: commit .tct (pathspec `.`), opt-in config (ADR-0019)
    message.rs       # Commit subject/body from board/card changes (pure)
  storage/
    mod.rs           # StorageError, atomic_write
    paths.rs         # Data-dir resolution + path helpers (only BoardId/CardId build paths)
    board_store.rs   # Board CRUD + display order by position
    card_store.rs    # Card CRUD + load_all_cards
    version.rs       # .tct/.version gate; no on-load migrations (ADR-0009)
  input/
    mod.rs           # Input dispatch by AppMode, bracketed paste routing, `settle` (failure policy)
    failure/         # Which failures end the session: `severity`, `toast_text` (ADR-0031)
    keymap.rs        # Generic Binding table + lookup/action_for + help_rows (ADR-0005)
    shared_actions.rs# Actions several keymaps share (help, title/description, labels, due date, date toggles)
    normal/          # Board view: `bindings.rs` (Action + KEYMAP), `actions.rs` (`run`), `mod.rs` (`handle`)
    card_detail_input.rs   # Card detail keybindings
    focus_input.rs   # Focus view keybindings (ADR-0039), its Find bar's keys (ADR-0040)
    board_selector_input.rs# Board selector keybindings
    insert.rs        # Insert-mode dispatch over the active InsertHandler, Help outcome
    dialog_input.rs  # Dialog-mode dispatch + side effects; listings read after the effect (ADR-0033)
    report.rs        # `apply`: the TUI's only way to run a Command, toasting its one text on success (ADR-0033)
    command.rs       # `/` search command-mode input
  insert/            # InsertHandler trait, one struct per target (ADR-0003)
    mod.rs           # InsertHandler trait + InsertOutcome
    line_editor.rs   # Single-line text inputs (share LineInput)
    table.rs           # Pipe-table model: parse / render / row+column edits, `is_matrix` (ADR-0013) (pure)
    table_edit.rs      # (tests in `table_edit/tests.rs`) Table editing glue on the textarea: live reformat, Tab/Enter, Ctrl+T chord (incl. `t` = transpose matrix), Alt ops
    # Ctrl+N footnote insert/jump lives in markdown_editor/footnotes.rs (ADR-0017)
    alert_edit.rs      # Ctrl+G chord: quote -> alert / change kind / plain quote (ADR-0016)
    emphasis.rs        # Bold/italic toggling by XOR on the `*` run around the text (ADR-0012)
    markdown_editor/   # Description editor (over TextAreaInput): copy/cut/paste, selection (ADR-0011)
      mod.rs           # Handler + key dispatch
      find.rs          # In-editor Find and Find & Replace bar (state + the editor's keys while it is open), Tab-focusable chips, undo-grouped replace (ADR-0025); the search over plain lines is the focus view's too (ADR-0040)
      lists.rs         # Autocontinue, nest/unnest, renumber
      footnotes.rs     # Footnote insert/jump/renumber (ADR-0017)
      normalize.rs     # Normalization (every save, paste-mode exit)
      highlight.rs     # Syntax highlighting: read-view classifier -> textarea highlights (ADR-0028)
      headings.rs      # PgUp/PgDn heading jumps, Ctrl+O outline navigator, F2 pins it full screen (ADR-0039)
      tests/           # basics, enter, find, numbered, nesting, renumber, quotes, session, footnotes, highlight, headings, help (every handled key is on the help page)
    date_picker.rs   # Due-date picker
    line_input.rs    # Shared single-line buffer/cursor base
    text_area_input.rs # Shared multi-line buffer base; `soft_wrap`: the editor's rows of a line, which the read view breaks with (ADR-0015)
  dialog/            # Dialog trait, one struct per dialog kind (ADR-0003)
    mod.rs           # Dialog trait + DialogOutcome (what to do; `Follow::Listing` re-read after the effect)
    common.rs        # Shared popup/row/confirm helpers (`draw_popup`, `Answer`, `confirm_help`, `render_label_marks`)
    confirm_*.rs     # Yes/no confirmations: archive, restore, delete, merge, clear due date, cancel edit
    label_picker.rs  # Assign/remove labels on a card
    label_manager.rs # Board label CRUD
    archived_*.rs    # Archived boards/lists/cards browsers
    export_pdf.rs    # Save-path input + directory browser for the PDF export
    card_history.rs  # Card history: summary list + per-field diff, delete entries
    color_picker.rs  # Free HSL accent/label color picker
  ui/
    mod.rs           # Render dispatch + help overlay (reads keymap tables + editor help)
    board_view.rs    # Board columns layout
    board_selector.rs# Board list screen
    card_detail.rs   # Card detail overlay + description editor renderer (modal help hint)
    dialog.rs        # Dialog frame helpers
    search_bar.rs    # Search input bar
    status_bar.rs    # Mode + hints + status messages
    focus/           # Focus mode: description full screen, read or edited (ADR-0039)
      mod.rs         # Layout: title row, text column (centered, or beside a pinned outline), three dimmed fringe rows, scroll bar at the right edge, hint row; the view's find bar, match marks and notes (ADR-0040)
      toc.rs         # The outline: pinned beside the text or a panel over the left side, in the viewport rows with fringes, with its scroll bar
    fit.rs           # Popup width rule: base, grown to the content up to the screen (detail tables, line inputs; ADR-0038)
    markdown/        # Markdown read view; never moves characters (ADR-0015)
      mod.rs         # MarkdownRenderer: layout of classified lines (the editor's soft-wrap rows, glyph substitution), `Rendered::cells` (source bytes → drawn columns, for the focus view's Find); `EditorRows`: the editor's rows as the textarea draws them (focus fringes)
      classify.rs    # Syntax tree line -> styled byte ranges (`Run`, `Glyph`, `Layout`); also drives editor highlighting
      table.rs       # Pipe tables, matrix tables
      wrap.rs        # Span wrapping with hanging indent (checklist items, card titles)
      inline.rs      # Inline runs of a text node (spans, footnote references)
    snapshot_tests/  # Golden-screen tests (insta + TestBackend), grouped by screen; goldens in snapshot_tests/snapshots/; line_breaks.rs: read view vs editor, row by row
    widgets/
      card_widget.rs # Individual card rendering
      list_widget.rs # List column rendering and viewport scroll reconciliation (ADR-0010)
      date_picker.rs # Calendar grid for the due-date picker
      text_field.rs  # Scrolled single-line input + centered input popup grown to its text (line editors, find bar)
```

Modal input dispatch: the `AppMode` enum (`app.rs`) selects the active input
handler. `Insert` and `Dialog` are parameterless — the live handler is a
`Box<dyn InsertHandler>` / `Box<dyn Dialog>` on `App` (ADR-0003). Other modes
dispatch through per-mode keymap tables (ADR-0005); `Focus` (the focus view)
keeps its state on `App.focus` (ADR-0039). Description editing supports
intra-app clipboard fallback, bracketed paste, and non-destructive shortcut
help (ADR-0011). Line inputs take a bracketed paste as one line, never as a
confirm (ADR-0036).

Failures: handlers return `anyhow::Result` and use `?`; `input::handle_input` /
`handle_paste` decide in one place (`settle`, `input/failure/`) that a
recoverable failure becomes a toast and the session goes on — only the data dir
gate's refusals are fatal (ADR-0031). `BoardEditor::apply` rolls the board back
(or re-reads it after a partly landed write), so the open board always shows
what the disk has; an insert whose confirm failed stays open with its text.
Dialog outcomes say what to do, not how it went: the dispatcher toasts the
effect's own report (`input/report.rs` for commands) and builds a listing it
returns to from the state after the effect; a dialog holding typed input
(`Dialog::holds_input`, the PDF export) stays as typed after a failure (ADR-0033).
