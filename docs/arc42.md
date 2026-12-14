# arc42 Architecture Documentation — tct (Terminal Card Tracker)

**Version:** 0.1.0
**Date:** 2026-05-14
**Status:** Living document

---

## 1. Introduction and Goals

### 1.1 Requirements Overview

tct is a keyboard-driven terminal user interface (TUI) Kanban board application written in Rust. It provides Trello-like functionality entirely within a terminal, targeting developers and power users who prefer keyboard-centric workflows.

**Core functional requirements:**

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-1 | Multiple boards with CRUD operations | Must |
| FR-2 | Lists (columns) per board, reorderable | Must |
| FR-3 | Cards with title, description, checklist, labels, due date | Must |
| FR-4 | Keyboard-only navigation and editing | Must |
| FR-5 | Card movement within and across lists | Must |
| FR-6 | Inline Markdown description editor with syntax highlighting | Should |
| FR-7 | Search across cards (substring and regex) | Should |
| FR-8 | Card/board archiving and restoration | Should |
| FR-9 | CLI interface for scripting and AI agent use | Should |
| FR-10 | Periodic filesystem reload for background sync | Could |
| FR-11 | Per-board accent colors with auto-generated pastels | Could |
| FR-12 | Label management with color auto-differentiation | Should |
| FR-13 | Descriptions read and edited full screen (focus mode) with heading navigation | Could |

### 1.2 Quality Goals

| Priority | Quality Goal | Description |
|----------|-------------|-------------|
| 1 | Responsiveness | Sub-frame input latency; no blocking I/O on the main thread |
| 2 | Data safety | All writes are atomic (write-tmp-then-rename); no partial writes |
| 3 | Simplicity | Single binary, zero external services, no database |
| 4 | Keyboard efficiency | Every action reachable via keyboard, minimal keystrokes |
| 5 | Portability | Runs on macOS, Linux, Windows via crossterm |

### 1.3 Stakeholders

| Role | Expectations |
|------|-------------|
| Developer / Power user | Fast, keyboard-driven task management without leaving terminal |
| Automation / AI agent | Scriptable CLI for programmatic board manipulation |
| Team members (via shared fs) | Background sync via periodic filesystem reload |

---

## 2. Architecture Constraints

### 2.1 Technical Constraints

| Constraint | Rationale |
|-----------|-----------|
| Rust (2024 edition) | Performance, safety, single-binary distribution |
| No external services | Offline-first, zero deployment overhead |
| JSON file storage | Human-readable, git-friendly, no database dependency |
| Terminal-only UI | Target audience lives in terminals; no web/GUI |
| Atomic file writes | Data integrity on crash/power loss |

### 2.2 Organizational Constraints

| Constraint | Rationale |
|-----------|-----------|
| Single developer | Architecture must remain simple and maintainable |
| MIT License | Open source, minimal restrictions |

### 2.3 Conventions

| Convention | Details |
|-----------|---------|
| ID format | 8-char hex prefix of UUID v4 |
| File naming | `board.json` (incl. list defs), `card-<id>.json` |
| Storage resolution | `TCT_DATA_DIR` > `.tct/` ancestor walk > `~/.tct/` |
| Modal input | AppMode enum drives all input dispatch |

---

## 3. System Scope and Context

### 3.1 Business Context

```mermaid
graph LR
    User((User))
    AI((AI Agent /<br>Script))
    FS[(Local Filesystem<br>~/.tct/ or .tct/)]

    User -->|TUI interaction| TCT[tct]
    AI -->|CLI commands| TCT
    TCT -->|JSON read/write| FS
    FS -->|periodic reload| TCT

    style TCT fill:#2d5a88,stroke:#fff,color:#fff
    style FS fill:#3a6b35,stroke:#fff,color:#fff
```

| Actor | Channel | Description |
|-------|---------|-------------|
| User | Terminal (stdin/stdout) | Interactive TUI with modal keyboard input |
| AI Agent / Script | CLI (argv/stdout) | Headless CLI subcommands for CRUD operations |
| Filesystem | JSON files | Persistent storage, also serves as sync mechanism |

### 3.2 Technical Context

```mermaid
graph TD
    subgraph "tct process"
        MAIN[main.rs<br>Entry + event loop]
        CLI[cli/<br>CLI dispatch + subcommands]
        APP[app.rs<br>App state]
        INPUT[input/<br>Key handlers]
        UI[ui/<br>Rendering]
        MODEL[model/<br>Domain types]
        STORAGE[storage/<br>Persistence]
    end

    subgraph "External"
        TERM[Terminal Emulator<br>crossterm]
        FS[(Filesystem<br>JSON files)]
    end

    MAIN --> CLI
    MAIN --> APP
    MAIN --> INPUT
    MAIN --> UI
    INPUT --> APP
    INPUT --> STORAGE
    UI --> APP
    APP --> STORAGE
    STORAGE --> FS
    TERM <--> MAIN

    style MAIN fill:#2d5a88,stroke:#fff,color:#fff
    style APP fill:#2d5a88,stroke:#fff,color:#fff
```

---

## 4. Solution Strategy

| Decision | Rationale |
|----------|-----------|
| **Modal input architecture** | Mirrors Vim-style UX; each mode has isolated input handler, prevents accidental actions |
| **Immediate-mode rendering** | Full re-render each frame via ratatui; simple, no widget state management |
| **File-per-entity storage** | Each card/list/board is a separate JSON file; enables concurrent access and granular diffs |
| **Atomic writes** | Write to a random exclusive temp file (0600), sync, rename; prevents corruption on crash and symlink redirection (ADR-0026) |
| **Single-threaded event loop** | Crossterm polling with 250ms tick; simple, sufficient for TUI perf |
| **Dual interface (TUI + CLI)** | Same storage layer serves both; CLI enables automation |
| **Type-driven modes** | `AppMode` enum drives dispatch; `Dialog` / `InsertHandler` traits make each dialog/insert target a self-contained struct (ADR-0003) |
| **Single mutation chokepoint** | All domain writes go through the `Command` enum applied by the Board Editor aggregate (ADR-0001/0002) |

---

## 5. Building Block View

### 5.1 Level 1 — Top-Level Decomposition

```mermaid
graph TB
    subgraph "tct"
        direction TB
        ENTRY["main.rs<br><i>Entry point, CLI dispatch, TUI event loop</i>"]
        subgraph "cli/"
            CLI_MOD["mod.rs<br>dispatch + help text"]
            CLI_BOARDS["boards.rs"]
            CLI_LISTS["lists.rs"]
            CLI_CARDS["cards.rs"]
            CLI_CHECKLIST["checklist.rs"]
            CLI_LABELS["labels.rs"]
            CLI_SEARCH["search.rs"]
            CLI_LOOKUP["lookup.rs<br>id/name resolution"]
            CLI_UTIL["util.rs<br>flags + formatting"]
        end
        APP_MOD["app.rs<br><i>App state, modes, board loading</i>"]
        EDITOR["board_editor/<br><i>Aggregate root for open board (ADR-0001/0002)</i>"]
        DIRECTORY["board_directory.rs<br><i>Board collection ops (ADR-0004)</i>"]
        COMMAND["command.rs<br><i>Command enum — mutation chokepoint (ADR-0002)</i>"]

        subgraph "model/"
            BOARD_M["board.rs<br>BoardMeta, ListMeta"]
            CARD_M["card.rs<br>Card, ChecklistItem"]
            LIST_M["list.rs<br>CardList (derived) + build_lists"]
            LABEL_M["label.rs<br>Label, LabelColor"]
            IDS_M["id.rs<br>BoardId, CardId, ListId, LabelId"]
        end

        subgraph "storage/"
            BOARD_S["board_store.rs<br>Board CRUD + ordering"]
            MIGRATE_S["version.rs<br>format version gate"]
            CARD_S["card_store.rs<br>Card CRUD + load_all_cards"]
            PATHS_S["paths.rs<br>Path resolution"]
            STORE_MOD["mod.rs<br>StorageError, atomic_write"]
        end

        subgraph "input/"
            INPUT_MOD["mod.rs<br>Input dispatch by AppMode"]
            KEYMAP_I["keymap.rs<br>Binding table + lookup + help_rows (ADR-0005)"]
            NORMAL_I["normal/<br>Board view keys"]
            DETAIL_I["card_detail_input.rs<br>Card detail keys"]
            FOCUS_I["focus_input.rs<br>Focus view keys (ADR-0039)"]
            INSERT_I["insert.rs<br>Insert dispatch to active InsertHandler + paste"]
            DIALOG_I["dialog_input.rs<br>Dialog dispatch + side effects"]
            REPORT_I["report.rs<br>Applies a Command, toasts its one text (ADR-0033)"]
            BSEL_I["board_selector_input.rs<br>Board selector keys"]
            CMD_I["command.rs<br>Search command"]
        end

        subgraph "insert/ (ADR-0003)"
            INS_MOD["mod.rs<br>InsertHandler trait + InsertOutcome"]
            INS_LINE["line_editor.rs<br>single-line inputs"]
            INS_MD["markdown_editor/<br>desc editor: copy/cut/paste / find & replace / nest / help (ADR-0011, ADR-0025)"]
            INS_DATE["date_picker.rs<br>due-date picker"]
        end

        subgraph "dialog/ (ADR-0003)"
            DLG_MOD["mod.rs<br>Dialog trait + DialogOutcome"]
            DLG_STRUCTS["confirm_* / label_picker / label_manager<br>archived_* / card_history / color_picker"]
        end

        subgraph "ui/"
            UI_MOD["mod.rs<br>Render dispatch + help overlay"]
            BSEL_UI["board_selector.rs<br>Board list screen"]
            BVIEW_UI["board_view.rs<br>Board columns"]
            CDETAIL_UI["card_detail.rs<br>Card detail overlay"]
            DIALOG_UI["dialog.rs<br>Confirmation + picker dialogs"]
            SEARCH_UI["search_bar.rs<br>Search input"]
            STATUS_UI["status_bar.rs<br>Mode hints + status"]
            MD_UI["markdown/<br>Markdown highlighting"]
            FOCUS_UI["focus/<br>Description full screen + outline (ADR-0039)"]
            subgraph "widgets/"
                CARD_W["card_widget.rs<br>Card rendering"]
                LIST_W["list_widget.rs<br>List column rendering"]
                TEXT_W["text_field.rs<br>Single-line input"]
            end
        end

        EVENT["event.rs<br>EventHandler (key, paste, tick polling)"]
        SYNTAX["syntax/<br>Markdown syntax tree, read by every consumer (ADR-0032)"]
        OUTLINE["outline.rs<br>Headings, heading stops, outline state (ADR-0039)"]
        FOCUS_S["focus.rs<br>Focus view state (App.focus)"]
    end

    MD_UI --> SYNTAX
    INS_MD --> SYNTAX
    INS_MD --> OUTLINE
    FOCUS_UI --> OUTLINE
    FOCUS_S --> OUTLINE
    OUTLINE --> SYNTAX
    ENTRY --> CLI_MOD
    ENTRY --> APP_MOD
    ENTRY --> EVENT
    ENTRY --> INPUT_MOD
    ENTRY --> UI_MOD
    APP_MOD --> EDITOR
    EDITOR --> COMMAND
    EDITOR --> BOARD_S
    EDITOR --> CARD_S
    DIRECTORY --> BOARD_S
    BOARD_S --> MIGRATE_S
    INPUT_MOD --> APP_MOD
    INPUT_MOD --> EDITOR
    INPUT_MOD --> DIRECTORY
    UI_MOD --> APP_MOD
```

Mutations flow `input/` → `Command` → `BoardEditor::apply` → stores; the editor
is the only path to disk for the open board, and `board_directory` is the only
path for board-collection operations (ADR-0001/0002/0004).

### 5.2 Level 2 — Module Responsibilities

#### model/ — Domain Types (Pure Data)

| Module | Types | Purpose |
|--------|-------|---------|
| `board.rs` | `BoardMeta` | Board identity, name, list ordering, labels, accent color, archive flag |
| `card.rs` | `Card`, `ChecklistItem` | Card data: `list_id`, `position`, title, description (+ editor cursor), labels, due date, checklist, archive flag |
| `list.rs` | `CardList` | Derived in-memory view of a list; `build_lists`/`ordered_card_ids` assemble it from `ListMeta` + cards |
| `label.rs` | `Label`, `LabelColor` | Label identity + color; HSL-based pastel generation |
| `id.rs` | `BoardId`, `CardId`, `ListId`, `LabelId` | Validated id newtypes; 8-char UUID v4 prefix generator (ADR-0007) |

#### storage/ — Persistence Layer

| Module | Purpose |
|--------|---------|
| `paths.rs` | Resolves storage root: `TCT_DATA_DIR` > `.tct/` walk > `~/.tct/` |
| `board_store.rs` | Board CRUD; display order from each Board's `position` (ADR-0008) |
| `version.rs` | `.tct/.version` gate, checked once at startup (ADR-0009) |
| `card_store.rs` | Card CRUD, `load_all_cards` scan, archived listing |
| `mod.rs` | `StorageError` enum, `atomic_write` helper |

#### input/ — Input Handling (Controller)

| Module | Mode(s) Handled |
|--------|----------------|
| `board_selector_input.rs` | `BoardSelector` |
| `normal/` | `Normal` (board view) |
| `card_detail_input.rs` | `CardDetail` |
| `focus_input.rs` | `Focus` (focus view; state in `focus.rs` as `App.focus`, ADR-0039) |
| `keymap.rs` | Generic `Binding` table + `lookup`/`help_rows`, shared by the four table-driven modes (ADR-0005) |
| `insert.rs` | `Insert` — dispatches keys and bracketed paste to the active `Box<dyn InsertHandler>` (handlers live in `src/insert/`) |
| `dialog_input.rs` | `Dialog` — dispatches to the active `Box<dyn Dialog>`, applies side effects, toasts their reports and re-reads the listing it returns to (dialogs live in `src/dialog/`, ADR-0033) |
| `report.rs` | — `apply`: the TUI's only way to run a `Command`; toasts the command's one text once it landed, for keys, inserts and dialogs alike (ADR-0033) |
| `command.rs` | `Command` (search bar) |

#### ui/ — Rendering (View)

| Module | Renders |
|--------|---------|
| `board_selector.rs` | Board list with accent colors |
| `board_view.rs` | Kanban columns layout |
| `card_detail.rs` | Card detail overlay + description editor (with bottom help hint) |
| `dialog.rs` | Confirmation, label picker, label manager, archive dialogs |
| `search_bar.rs` | Search input bar |
| `status_bar.rs` | Mode indicators + keyboard hints |
| `markdown/` | Markdown classifier (the syntax tree as styled byte ranges per source line, shared with the editor highlighting, ADR-0028) + read-view layout; `EditorRows`, the editor's rows as the textarea draws them |
| `focus/` | Focus mode (ADR-0039): the focus view and focus editor full screen — title row, centered text column, dimmed fringe rows, scroll bar, hint row, the view's find bar, match marks and notes (ADR-0040); `toc.rs` the table of contents (pinned or a temporary panel, in the viewport rows with fringes) |
| `widgets/card_widget.rs` | Individual card rendering (title, labels, due, checklist progress) |
| `widgets/list_widget.rs` | List column with card stack |
| `widgets/date_picker.rs` | Calendar grid for the due-date picker |
| `widgets/text_field.rs` | Scrolled single-line input and centered input popup, grown to its text (ADR-0038) |
| `fit.rs` | The popup width rule shared by the card detail (wide tables) and line inputs |

---

## 6. Runtime View

### 6.1 TUI Event Loop

```mermaid
sequenceDiagram
    participant User
    participant Terminal as Terminal (crossterm)
    participant EventHandler
    participant Main as main::run_app
    participant Input as input::handle_input / handle_paste
    participant App as App State
    participant UI as ui::render
    participant Storage as storage/*

    loop while !should_quit
        Main->>UI: terminal.draw(render)
        UI->>App: read state
        UI-->>Terminal: frame buffer

        Main->>EventHandler: next()
        alt Key event
            EventHandler-->>Main: AppEvent::Key(key)
            Main->>Input: handle_input(app, key)
            Input->>App: mutate state
            opt data changed
                Input->>Storage: save_card / save_board
                Storage-->>Input: Result<()>
            end
            opt recoverable failure (ADR-0031)
                Input->>App: toast, board as on disk, input kept
            end
            Input-->>Main: Err only if fatal (ends the session)
        else Paste event (bracketed paste)
            EventHandler-->>Main: AppEvent::Paste(text)
            Main->>Input: handle_paste(app, text)
            Input->>App: mutate active insert handler / search query
        else Tick (250ms)
            EventHandler-->>Main: AppEvent::Tick
            Main->>App: on_tick()
            opt 15s elapsed + safe mode
                App->>Storage: reload board from disk
                Storage-->>App: updated data
            end
        end
    end
```

### 6.2 CLI Command Execution

```mermaid
sequenceDiagram
    participant Script as Script / User
    participant Main as main()
    participant CLI as cli::run()
    participant Dir as board_directory
    participant Editor as BoardEditor

    Script->>Main: tct cards "Board" --create "To Do" "Fix bug"
    Main->>CLI: run(args)
    CLI->>Dir: list()
    Dir-->>CLI: BoardMeta (matched by name)
    CLI->>Editor: from_meta(meta) (loads the cards once)
    CLI->>CLI: find_list("To Do") in editor.board()
    CLI->>Editor: apply(AddCard)
    Editor-->>CLI: Ok (card saved with list_id + position)
    CLI-->>Script: stdout: "Created card 'Fix bug'..."
    CLI-->>Main: Err(e) on any failure
    Main-->>Script: stderr: "Error: …", exit 1
```

A command resolves its Board once from the directory listing and loads it once
through the Board Editor: reads use `editor.board()`, changes `editor.apply`.
Errors are returned, never exit the process; `main` prints the one `Error:` line
and exits 1.

### 6.3 Modal Input State Machine

```mermaid
stateDiagram-v2
    [*] --> BoardSelector: startup

    BoardSelector --> Normal: Enter (open board)
    BoardSelector --> Insert_NewBoardName: n (new board)
    BoardSelector --> Dialog_ConfirmArchiveBoard: a (archive board)
    BoardSelector --> Dialog_ArchivedBoards: v (view archived)
    BoardSelector --> Help: ? (help)

    Insert_NewBoardName --> BoardSelector: Enter/Esc

    Normal --> CardDetail: Enter (open card)
    Normal --> Insert_NewCardTitle: n (new card)
    Normal --> Insert_EditCardTitleInline: e (quick edit)
    Normal --> Insert_NewListName: N (new list)
    Normal --> Insert_RenameList: r (rename list)
    Normal --> Dialog_ConfirmArchiveList: A (archive list)
    Normal --> Dialog_ConfirmArchiveCard: a (archive card)
    Normal --> Dialog_ArchivedCards: v (view archived)
    Normal --> Dialog_LabelManager: L (manage labels)
    Normal --> Command: / (search)
    Normal --> Help: ? (help)
    Normal --> BoardSelector: b (back)

    CardDetail --> Normal: Esc (close)
    CardDetail --> Insert_EditCardTitle: t (edit title)
    CardDetail --> Insert_EditCardDescription: e (edit desc)
    CardDetail --> Insert_NewChecklistItem: a (add item)
    CardDetail --> Insert_EditChecklistItem: Enter (edit item)
    CardDetail --> Insert_EditDueDate: u (set due date)
    CardDetail --> Dialog_LabelPicker: l (label picker)
    CardDetail --> Dialog_LabelManager: L (label manager)
    CardDetail --> Help: ? (help)
    CardDetail --> Focus: z (focus view)
    Normal --> Focus: z (focus view)

    Focus --> CardDetail: Esc (back where opened)
    Focus --> Normal: Esc (back where opened)
    Focus --> Insert_EditCardDescription: e (focus editor)
    Focus --> Help: ? (help)
    Insert_EditCardDescription --> Focus: Ctrl+W/Ctrl+Q/Esc (opened from Focus)

    Command --> Normal: Enter/Esc

    Help --> Normal: Esc/q/?
    Help --> CardDetail: Esc/q/?
    Help --> BoardSelector: Esc/q/?
    Help --> Focus: Esc/q/?
    Help --> Insert_EditCardDescription: Esc/q/?/F1/Ctrl+H
    Insert_EditCardDescription --> Help: F1 / Ctrl+H (help)

    Dialog_ConfirmArchiveList --> Normal: y/n
    Dialog_ConfirmArchiveCard --> Normal: y/n
    Dialog_ConfirmArchiveBoard --> BoardSelector: y/n
    Dialog_ArchivedCards --> Normal: Esc
    Dialog_ArchivedBoards --> BoardSelector: Esc
    Dialog_LabelPicker --> CardDetail: Esc
    Dialog_LabelManager --> Normal: Esc
    Dialog_ConfirmCancelEdit --> CardDetail: y/n
    Dialog_ConfirmDeleteLabel --> Dialog_LabelManager: y/n

    Insert_EditCardTitle --> CardDetail: Enter/Esc
    Insert_EditCardDescription --> CardDetail: Ctrl+W/Ctrl+Q/Esc
    Insert_NewChecklistItem --> CardDetail: Enter/Esc
    Insert_EditChecklistItem --> CardDetail: Enter/Esc
    Insert_EditDueDate --> CardDetail: Enter/Esc
    Insert_NewCardTitle --> Normal: Enter/Esc
    Insert_EditCardTitleInline --> Normal: Enter/Esc
    Insert_NewListName --> Normal: Enter/Esc
    Insert_RenameList --> Normal: Enter/Esc
```

---

## 7. Deployment View

```mermaid
graph TB
    subgraph "User Machine"
        subgraph "Terminal Emulator"
            TCT["tct binary<br>(single static binary)"]
        end

        subgraph "Filesystem"
            DATA_DIR[".tct/ or ~/.tct/"]
            BOARDS["boards/"]
            BOARD_DIR["<board-id>/"]
            BOARD_JSON["board.json<br>(incl. list defs)"]
            CARD_JSON["card-*.json"]
            VERSION[".version"]

            DATA_DIR --> BOARDS
            DATA_DIR --> VERSION
            BOARDS --> BOARD_DIR
            BOARD_DIR --> BOARD_JSON
            BOARD_DIR --> CARD_JSON
        end

        TCT <-->|read/write JSON| DATA_DIR
    end

    style TCT fill:#2d5a88,stroke:#fff,color:#fff
    style DATA_DIR fill:#3a6b35,stroke:#fff,color:#fff
```

### 7.1 Installation

```sh
cargo install --path .   # Produces single binary: tct
```

### 7.2 Storage Location Resolution

```mermaid
flowchart TD
    START([Resolve data dir]) --> ENV{TCT_DATA_DIR<br>env var set?}
    ENV -->|Yes| USE_ENV[Use TCT_DATA_DIR]
    ENV -->|No| WALK{Walk up from CWD:<br>.tct/ exists?}
    WALK -->|Found| USE_LOCAL[Use found .tct/]
    WALK -->|Not found| USE_HOME[Use ~/.tct/]
```

### 7.3 File Layout

```
.tct/                          # or ~/.tct/
  .version                     # Persistence format version (a single integer)
  boards/
    a1b2c3d4/                  # Board directory (8-char ID) — the directory name IS the board id
      board.json               # BoardMeta: name, position, lists[] (id/name/archived), labels, accent_color
      card-11223344.json       # Card: list_id, position, title, description, description_cursor (optional), checklist, label_ids, due_date
      card-55667788.json
    b2c3d4e5/                  # Another board
      board.json
      ...
```

---

## 8. Cross-cutting Concepts

### 8.1 Data Integrity — Atomic Writes

All file mutations go through `storage::atomic_write()`:

```
1. Create a random exclusive temp file next to <path> (O_EXCL, 0600) and write + sync it
2. Rename it → <path>    (atomic on POSIX)
```

This ensures no partial writes are visible even on crash.

### 8.1a Failed Operations Do Not End the Session

`input::handle_input` / `handle_paste` decide in one place what a failure means (`input/failure/`, ADR-0031). Handlers propagate with `?`; a recoverable error — the default: storage, I/O, Board Editor, git, export — becomes a one-line toast and the session goes on. Only the data dir gate's refusals (newer/older/unreadable format, foreign owner) are fatal; terminal I/O ends the session from the event loop itself. After a failure the open board is as the disk has it (`BoardEditor::apply` rolls back, or re-reads after a partly landed write), an open insert keeps its text (the description editor counts a save as done only once it landed), a dialog that returns to a listing reads it after the effect, so a failed delete or restore still lists its row, a dialog holding typed input (the PDF export's path) stays as it was (ADR-0033), and the board list is re-read.

### 8.2 Modal Input Architecture

The `AppMode` enum is the single source of truth for what key handler and renderer are active:

```mermaid
graph LR
    AppMode -->|BoardSelector| BSI[board_selector_input]
    AppMode -->|Normal| NI[normal]
    AppMode -->|CardDetail| CDI[card_detail_input]
    AppMode -->|Focus| FI[focus_input]
    AppMode -->|Insert| II[insert → Box dyn InsertHandler]
    AppMode -->|Dialog| DI[dialog_input → Box dyn Dialog]
    AppMode -->|Command| CI[command]
    AppMode -->|Help| HI[inline handler]
```

`Insert` and `Dialog` are parameterless modes: the active handler is a `Box<dyn InsertHandler>` / `Box<dyn Dialog>` stored on `App`, each a self-contained struct that owns its render, input handling, and state (ADR-0003). The other modes dispatch through per-mode keymap tables (ADR-0005).

### 8.3 ID Generation

IDs are 8-character hex strings: first 8 chars of a UUID v4. Compact for display, sufficient entropy for single-user local storage.

```rust
impl CardId {
    pub fn generate() -> Self { /* first 8 chars of a UUID v4 */ }
}
```

A Board's id is the directory holding its `board.json` and a Card's id is its
file name, so neither is stored inside the file (ADR-0007). List and Label ids
are references into `board.json` and have their own types, which `storage::paths`
does not accept.

### 8.4 Label Color System

Labels use a `LabelColor` enum with 8 named pastel variants plus `Custom { r, g, b }`. New labels auto-generate maximally distant hues from existing labels using HSL color space:

```mermaid
flowchart TD
    NEW[Generate new pastel color]
    NEW --> CHECK{Existing<br>colors?}
    CHECK -->|None| HUE210["Use hue 210 (blue)"]
    CHECK -->|One| OPPOSITE["Opposite hue (+180)"]
    CHECK -->|Many| GAP["Find largest hue gap,<br>pick midpoint"]
    HUE210 --> HSL["Convert HSL(hue, 0.55, 0.78)<br>→ RGB"]
    OPPOSITE --> HSL
    GAP --> HSL
    HSL --> RESULT["Custom { r, g, b }"]
```

### 8.5 Search Architecture

- **TUI search:** Filters visible cards in real-time; non-matching cards are hidden (not dimmed), navigation skips them, first match auto-selected
- **CLI search:** Full-text search across all boards with optional board/list filters and regex support
- **Search targets:** Card title, description, checklist item text, label names

### 8.6 Periodic Reload

`App::on_tick()` reloads board data when the data-directory watcher (`notify`, ADR-0021) reports a change, or every 15 seconds (configurable via `reload_interval`) without a watcher (`--no-watch`, or start/runtime failure). Reload is skipped during editing, dialog, or grab modes to prevent data loss. Selection state (selected list, card index, scroll offset) is preserved across reloads.

### 8.6a Git Integration

`src/git_sync/` is the only module that spawns `git` (ADR-0019). It commits the data directory — and by pathspec nothing else — on `tct commit`, on `C` in the board view, and on TUI quit when `tct --git enable` was run (local git config `tct.autocommit`). Commit messages are generated from the staged diff (`message.rs`, pure): titles of the boards, lists and cards that changed, old versions from `HEAD`, new ones from the index. Nothing commits in the background and the CLI's other commands never commit.

### 8.7 Format Versioning

`.tct/.version` holds a single integer, checked once at startup by
`board_store::open_data_dir`. A directory newer than `version::CURRENT` is
refused rather than half-read; an older one is refused rather than silently
converted. There are no on-load migrations — the loaders parse exactly one
shape (ADR-0009). Absent means "current", and is stamped.

### 8.8 Viewport Scrolling and Session Navigation

Card heights and available column height depend on terminal dimensions and text
wrapping known only at render time. The UI renderer reconciles and records
per-list scroll offsets via interior mutability (`scroll_offset: Vec<Cell<usize>>`),
ensuring focus moves through visible cards before scrolling begins when moving
either up or down (ADR-0010). Session navigation state (`App.focused_cards` and
`App.scroll_offsets`) preserves cursor position and viewport scroll offsets across
board switches.

### 8.9 Clipboard Architecture and Bracketed Paste

Clipboard access across terminal sessions follows a resilient multi-tier fallback architecture:
1. **Application Fallback Buffer:** `app::INTERNAL_CLIPBOARD` maintains a thread-safe `Mutex<Option<String>>` storing the most recently copied or cut text. Any internal copy or cut updates this buffer immediately.
2. **System Clipboard Synchronization:** Operations attempt to synchronize with the OS desktop clipboard via `arboard` (and terminal OSC 52 escape sequences where supported). If the system clipboard is unavailable (headless Linux, remote SSH, Docker, sandboxes), paste gracefully and transparently retrieves from the internal buffer.
3. **Bracketed Paste Handling:** Terminal emulators wrapping external multi-line pastes in bracketed escape sequences emit `CrosstermEvent::Paste(text)`. The event loop maps this to `AppEvent::Paste` and routes it through `input::handle_paste` to the active `InsertHandler`, `Dialog` or command search query, avoiding dropped pastes and bypassing single-keystroke interpretation (ADR-0011). The description editor inserts it as typed text; line inputs (line editors by default via `InsertHandler::line_input_mut`, the export dialog's path, the search query) insert it as one line — line breaks become spaces, tabs expand, control characters drop — and never confirm (ADR-0036).

### 8.10 Description Editor Shortcut Discoverability

Card description editing operates over `MarkdownEditor` with rich formatting, nesting, selection, and clipboard capabilities. Because static keymap tables cannot cleanly capture full text-editing semantics (ADR-0005), editor shortcuts remain self-contained on the insert handler. Discoverability is provided without disrupting user editing context:
- **Non-Destructive Help:** Pressing `F1` or `Ctrl+H` returns `InsertOutcome::Help`, transitioning to `AppMode::Help` while preserving editor text, cursor offset, and undo stack on `app.insert`. Closing help immediately returns to `AppMode::Insert`.
- **Border and Status Bar Hints:** The bottom border of the card detail modal displays ` F1 / Ctrl+H:help ` during description editing, placing the shortcut hint directly beneath the editor viewport. The status bar similarly displays mode and help guidance (ADR-0011).

### 8.11 Description Emphasis, Tables and PDF Export

The description is Markdown text in tct's own dialect, parsed once into a lossless syntax tree (`src/syntax/`, ADR-0032) that every consumer reads: `ui/markdown/` styles its byte ranges (the classifier styles both the editor buffer and the read view, ADR-0028), the PDF (`export/blocks.rs`) maps its blocks, and the editor's list, table, alert and footnote operations ask it what surrounds the cursor. Emphasis is toggled by `insert/emphasis.rs` (`Ctrl+B` bold, `Ctrl+E` italic, ADR-0012) as an XOR on the run of `*` around the text (1 italic, 2 bold, 3 both); `***x***` renders as bold italic everywhere, in the PDF with the bundled `DejaVuSans-BoldOblique`.

Pipe tables are modelled by `insert/table.rs` (`Table`), shared by the editor (live reformatting), the read view and the PDF. A table whose top-left cell is empty is a *matrix* (`Table::is_matrix`, ADR-0013): its first column is bold, the corner is open, and the PDF draws it with heavier label/content separators and its own thresholds for column and row lines.

PDF export (`export::card_pdf`, PDF/A-2b via krilla, fonts embedded) has two themes (ADR-0014): `Mono` (default; black text and rules, shared grays, outlined label chips) and `Color`. The layout is identical; a test compares text positions across themes. Browser sessions (`TCT_WEB`) stream the PDF through the terminal instead of writing a file (`export/web.rs`); their failures toast through the failure policy, and the page delivers only a whole PDF (ADR-0035). Sample output lives in `docs/export-examples/` (`cargo test write_example_pdfs -- --ignored`).

---

## 9. Architecture Decisions

The numbered, dated decision records live in [`docs/adr/`](adr/). Summary:

| ADR | Decision |
|-----|----------|
| [0001](adr/0001-board-editor-aggregate.md) | Board Editor aggregate root — the only write path to disk for the open board |
| [0002](adr/0002-command-enum-scope.md) | `Command` enum is the sole chokepoint for domain mutations |
| [0003](adr/0003-dialog-and-insert-as-traits.md) | `Dialog` / `InsertHandler` traits replace flat `DialogKind` / `InsertTarget` enums |
| [0004](adr/0004-board-directory.md) | Board Directory owns board-collection operations |
| [0005](adr/0005-keymap-tables.md) | Keymap tables drive both dispatch and the help overlay |
| [0006](adr/0006-card-owned-list-membership.md) | Cards own their list membership (`list_id` + `position`); no `list-*.json` files |
| [0007](adr/0007-paths-are-ids.md) | Path is the id: directories are BoardIds, file names are CardIds |
| [0008](adr/0008-board-order-as-rank.md) | Board display order as fractional rank (`BoardMeta.position`) |
| [0009](adr/0009-versioned-format-no-migrations.md) | Versioned data directory (`.tct/.version`) and no on-load migrations |
| [0010](adr/0010-viewport-scroll-and-session-state.md) | Viewport scroll reconciliation via interior mutability and session navigation persistence |
| [0011](adr/0011-editor-shortcuts-and-clipboard-fallback.md) | Multi-tier clipboard fallback, bracketed paste routing, and description editor shortcut discoverability |
| [0012](adr/0012-italic-on-ctrl-e.md) | Italic is `Ctrl+E` (not `Ctrl+I`, which terminals send as Tab); `Ctrl+B` toggles bold |
| [0013](adr/0013-matrix-tables.md) | A pipe table with an empty top-left cell is a *matrix*: labels left and top, rendered differently in the read view and the PDF |
| [0014](adr/0014-pdf-themes-share-grays.md) | The monochrome PDF theme keeps the color theme's grays; only chromatic elements differ |
| [0015](adr/0015-preview-preserves-text-and-multiline-quotes.md) | The read view never moves characters (restyling and same-width glyphs only) and breaks every line where the editor's soft wrap does (one algorithm, pinned by a differential test); `>>>` opens and closes a multiline quote |
| [0016](adr/0016-alerts.md) | Alerts: a quote tagged `[!note]` … `[!warning]`, shown in its color with the kind in capitals (icons PDF-only); `Ctrl+G` chord |
| [0017](adr/0017-footnotes.md) | Footnotes in GitHub syntax, one parser for all views; in the PDF every note is on its reference's page; `Ctrl+N` inserts one |
| [0018](adr/0018-pdf-language-detection.md) | The PDF's language is detected from the card's text (English when unsure) and drives quotes, alert titles and fixed texts |
| [0019](adr/0019-git-integration.md) | Git integration: explicit commits of the data directory only (`tct commit`, `C`, optional commit-on-quit); opt-in in local git config |
| [0020](adr/0020-module-layout.md) | Directory modules for large files; tests beside, not inside a big file |
| [0021](adr/0021-file-watching.md) | A native file watcher reloads the board on external changes; polling stays as fallback and safety net |
| [0022](adr/0022-pdf-dashes.md) | PDF-only typographic dashes: `--`, `---` and a spaced hyphen |
| [0023](adr/0023-testing-caveats.md) | Unit tests never touch a real data dir (`with_temp_dir`, enforced by a `cfg(test)` guard) and other testing caveats |
| [0024](adr/0024-website-no-horizontal-scroll.md) | Website invariant: never allow horizontal page scroll at any viewport width (down to 320px) |
| [0025](adr/0025-editor-find-and-replace.md) | In-editor Find and Find & Replace: docked bar, regex default, Tab-focusable chips, zero vendor patch |
| [0026](adr/0026-symlink-safe-writes-and-trusted-discovery.md) | Symlink-safe writes (random exclusive 0600 temp file, 0700 dirs) and trusted data-dir discovery (no symlinked or foreign-owned `.tct`) |
| [0027](adr/0027-pdf-fonts-dejavu.md) | PDF fonts are the bundled DejaVu faces, chosen for glyph coverage in one font (no per-character fallback) |
| [0028](adr/0028-editor-syntax-highlighting.md) | The description editor is highlighted by the read view's classifier, applied as layered textarea highlights |
| [0029](adr/0029-shared-inline-markup-rules.md) | One inline-markup matcher for terminal and PDF, with CommonMark-like delimiter rules and no nesting |
| [0030](adr/0030-tabs-become-spaces.md) | Tabs become spaces to the next tab stop (every 4 columns) in every view; the editor buffer, titles and names never hold a tab |
| [0031](adr/0031-recoverable-failures-toast.md) | One failure policy: a failed operation toasts and leaves board and input intact; only data dir gate refusals end the session |
| [0032](adr/0032-one-syntax-tree-for-the-markdown-dialect.md) | One lossless syntax tree of tct's own markdown dialect; read view, PDF and editor all read it |
| [0033](adr/0033-effects-report-their-outcome.md) | Dialog outcomes say what to do: effects report their own toast, listings are re-read after the effect, a dialog holding typed input stays after a failure, nothing is staged |
| [0034](adr/0034-text-units.md) | Bytes, char columns and display columns are distinct types; they convert only in `text_units`, the textarea is reached through its typed wrapper; display width is per grapheme cluster as ratatui draws, and the caret never stops inside a cluster |
| [0035](adr/0035-browser-export-failures.md) | The browser export reports failures through the failure policy; the page delivers a transfer only from `%PDF-` to `%%EOF`, so a cut one is never downloaded |
| [0036](adr/0036-paste-into-a-line-input-is-one-line.md) | A bracketed paste into a line input (title, name, checklist item, export path, search) is inserted as one line and never confirms; line editors take it by default via `line_input_mut` |
| [0037](adr/0037-editor-close-keys.md) | Description editor: `Ctrl+Q` leaves like `Esc` (asks before discarding, never saves), `Ctrl+W` saves and closes |
| [0038](adr/0038-line-inputs-grow-like-wide-tables.md) | Line inputs grow to their text like the detail popup to a wide table (`ui::fit`): base width while it fits, up to the terminal width, scrolling beyond |
| [0039](adr/0039-focus-mode.md) | Focus mode: a description read (`z`) or edited (board setting) full screen; three dimmed fringe rows the cursor never enters (dark background assumed), PgUp/PgDn jump between headings (popup editor too, `Ctrl+O` navigator as fallback), outline pinned (focus mode only), popping up on jumps only when pinned without room, else on `Ctrl+O`; the outline scrolls in the text's viewport rows with its own fringes |
| [0040](adr/0040-find-and-notes-in-the-focus-view.md) | Focus view without a cursor: the editor's Find bar (no Replace) over the laid-out text, matches marked where drawn, the current one the only marker; `Esc` closes the bar, then unmarks; footnotes referenced in the viewport shown as notes at the bottom |

Foundational decisions not captured as ADRs:

- **JSON files over SQLite** — human-readable, git-friendly diffs, no native linking; trade-off is no transactions/indexing and linear-scan search.
- **Single-threaded event loop** (250ms poll) — crossterm polling is non-blocking and all I/O is local; no async needed.
- **Immediate-mode rendering** — full re-render each frame via ratatui; no retained widget state to keep in sync.
- **Modal input** — Vim-style `AppMode` lets one key mean different things per mode and guards destructive actions.
- **Dual interface (TUI + CLI)** — single binary, shared storage layer; CLI enables scripting and AI-agent use.

---

## 10. Quality Requirements

### 10.1 Quality Tree

```mermaid
mindmap
  root((Quality))
    Performance
      Sub-frame input latency
      Instant local file I/O
      250ms tick rate
    Reliability
      Atomic writes
      Crash-safe storage
      Refuses unknown formats
    Usability
      Keyboard-only operation
      Modal input with hints
      Search with live filtering
      Confirmation dialogs for destructive ops
    Maintainability
      Type-driven mode dispatch
      Clear module boundaries
      ~15k lines total (incl. tests)
    Portability
      crossterm abstraction
      No platform-specific deps
      macOS Cmd key support
```

### 10.2 Quality Scenarios

| ID | Quality | Scenario | Metric |
|----|---------|----------|--------|
| QS-1 | Reliability | App crashes during card save | No data corruption (atomic write) |
| QS-1a | Reliability | A save fails (disk full, permissions) while editing a description | Session and editor text survive; the board shows what the disk has (ADR-0031) |
| QS-2 | Usability | User presses wrong key in Normal mode | Destructive actions require confirmation dialog |
| QS-3 | Performance | User navigates 100+ cards on a board | Render completes within single frame |
| QS-4 | Portability | User runs on macOS with kitty terminal | Cmd+S works via `has_ctrl_or_cmd()` helper |
| QS-5 | Maintainability | Developer adds new card field | Follow documented 5-step recipe in AGENTS.md |
| QS-6 | Data safety | Two tct instances access same board | File watching (poll every 15s as fallback) picks up external changes |

---

## 11. Technical Risks and Debt

| Risk | Impact | Mitigation |
|------|--------|-----------|
| **No file locking** | Concurrent writes from TUI + CLI could race | Atomic writes limit corruption window; periodic reload detects external changes |
| **Linear search** | Search scans all cards across all boards | Acceptable for single-user local use; no index needed at expected scale |
| **8-char ID collisions** | ~1 in 4 billion; collision means data overwrite | Acceptable for single-user; UUIDs could be extended if needed |
| **No undo for destructive actions** | Deleted cards/lists are gone | Confirmation dialogs guard all destructive ops; archive as soft-delete |
| **Synchronous I/O on main thread** | Large boards could cause frame drops | Local FS is fast; could move to async if networked storage needed |
| **JSON schema evolution** | Old files may lack new fields | `serde(default)` on optional fields for forward compatibility; a `.version` gate refuses formats this binary cannot read (ADR-0009) |

---

## 12. Glossary

| Term | Definition |
|------|-----------|
| **Board** | Top-level container holding lists, labels, and an accent color. Stored as `BoardMeta`. |
| **List** | A column within a board. Defined by a `ListMeta` entry in `board.json`; its cards are those whose `list_id` matches, ordered by `position`. Assembled in memory as `CardList`. |
| **Card** | A task item with title, description, checklist, labels, due date, and archive flag. |
| **Label** | A board-level named tag with a color, assignable to cards via `label_ids`. |
| **BoardId / CardId** | Identifier that *is* a location: the board's directory name, the card's file name (ADR-0007). |
| **ListId / LabelId** | Identifier that is a reference into `board.json`, where Lists and Labels live inline. |
| **Focus view / focus editor** | A card's description full screen: read (`AppMode::Focus`, `z`) or edited (`MarkdownEditor` drawn full screen, board setting `focus_editor`) (ADR-0039). |
| **Notes** | In the focus view: the footnotes referenced in the viewport, shown at the bottom under a short rule (ADR-0040). |
| **Fringe** | The three dimmed rows above and below the focus mode's viewport (fewer on short terminals): neighbouring text the cursor never enters; empty at the text's start and end (ADR-0039). |
| **Outline** | A description's document-level headings, pinned beside the focus mode's text (board setting `toc_pinned`) or popping up over it (`Ctrl+O`; after jumps only when pinned without room); `toc` in code (ADR-0039). |
| **Matrix** | A pipe table whose top-left cell is empty: labels on the left as well as on top (ADR-0013). |
| **Theme** | PDF export look: `Mono` (black and gray, for monochrome printers; default) or `Color` (ADR-0014). |
| **AppMode** | Enum controlling which input handler and renderer are active. |
| **InsertHandler** | Trait; one struct per insert target owns its render + input + buffer state (ADR-0003). |
| **Dialog** | Trait; one struct per dialog kind owns its render + input + state (ADR-0003). |
| **Board Editor** | Aggregate root for the open board; only write path to disk (ADR-0001). |
| **Command** | Enum covering every domain mutation; applied via `BoardEditor::apply` (ADR-0002). |
| **Atomic write** | Write to a random exclusive temp file, then rename; ensures no partial file content and no symlink redirection. |
| **Accent color** | Per-board `LabelColor` used for all UI highlights instead of hardcoded Cyan. |
| **Pastel generation** | HSL-based algorithm that picks maximally distant hue from existing colors. |
| **Periodic reload** | `on_tick()` reloads the board on watcher events (poll every 15s as fallback) for external-change detection. |
| **Card archiving** | Soft-delete: card's `archived` flag set to true, removed from list but file kept. |
| **Internal clipboard** | In-memory fallback buffer (`INTERNAL_CLIPBOARD`) enabling within-app copy/cut/paste even when system clipboard services are absent (ADR-0011). |
| **Bracketed paste** | Terminal escape sequence capturing external multi-line pastes atomically into `AppEvent::Paste` (ADR-0011). |
