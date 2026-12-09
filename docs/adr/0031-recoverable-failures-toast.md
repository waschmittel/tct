# One failure policy: a failed operation toasts, the session goes on

Every key and paste runs through `input::handle_input` / `input::handle_paste`, and those two decide what a failure means (`input/failure/`, `settle`). Handlers keep returning `anyhow::Result` and use `?`; they no longer have to decide whether a failure is worth the session.

- **Recoverable** — the default: storage and I/O errors, `BoardEditorError` (also `NotFound`/`Invariant`, which mean a stale UI reference after the rollback below), git and export errors, and anything untyped. The error becomes a one-line toast (`failure::toast_text`: the chain's first lines joined by `: `, repeats dropped), the board list (`App.boards`) is re-read in case a Board Directory operation got only part way, and `handle_input` returns `Ok`.
- **Fatal** — typed, by `failure::severity`: the data dir gate's refusals (`StorageError::VersionTooNew`/`VersionTooOld`/`VersionUnreadable`/`ForeignOwner`, ADR-0009), wherever they sit in the chain. They mean another tct changed the format under this session or the directory is not the user's; writing on would damage what the gate protects. These are returned and end the session. Terminal I/O (`draw`, reading events) never passes through here: the event loop propagates its own errors.

Sites add `.context("Could not …")` where the operation's name helps the toast (`App::apply` → `Not saved`, `App::load_board`, the board selector's and the dialogs' board operations, the deletes). They do not toast failures themselves.

What a recoverable failure leaves behind:

- **The board as the disk has it.** `BoardEditor::apply` mutates in memory, then commits the staged writes. It now snapshots the `LoadedBoard` first: a command that fails before writing is rolled back; after a failed write the board is re-read (an earlier write of the same command — a label merge writes every card, then the board — may have landed), and rolled back only if the re-read fails too. `delete_archived_list` drops the list in memory only after the board file has.
- **Open input.** The insert dispatcher returns before closing the handler, so a failed confirm keeps its input with the text typed (line editors, date picker, `Ctrl+Q`). `Ctrl+S` no longer moves the description editor's unsaved-changes baseline itself: the dispatcher calls `InsertHandler::saved` once the save landed, so after a failed save Esc still asks before discarding. Board create/rename close their input once the disk has the change, before the re-listing, so a failed re-list cannot invite a second create.
- **Dialogs follow as answered.** The dialog dispatcher runs `follow` either way: confirmations and listings hold no typed work. A dialog that does (`Dialog::holds_input`: the export dialog's path) stays as it is instead, like an insert (ADR-0033). The toast says what failed. A listing is read after the effect, so it shows what is still there (ADR-0033).
- **Base mode.** `App::close_board` reaches the Board Selector before re-listing, so a failed listing cannot leave the board view without a board. `enforce_mode_invariants` runs after `settle`.

## Why

- Every `Err` out of a key used to end the session — a full disk, a permission, a file replaced by a directory or a git hiccup quit tct, and the description editor's unsaved text went with it. Three deletes had already grown their own `match … Err(e) => toast` to dodge this; each new fallible path would have needed the same.
- One policy cannot forget a site. The per-site rule documented in AGENTS.md ("a side effect that can fail for ordinary reasons toasts the outcome itself") is gone.
- Rolling back keeps `apply`'s "a failed command changes nothing" true in memory, not only on disk. The snapshot costs a clone of the board per command — less than the full reload from disk that the watcher already triggers after each of our own writes (ADR-0021).

## Considered and rejected

- **Fatal by default, recoverable by allow-list.** Git and export errors are untyped (`anyhow!`/`bail!`), and so is every future one; each would quit tct until someone typed it. The cost of a wrong "recoverable" is a toast; the cost of a wrong "fatal" is lost work.
- **Classifying by message text.** Breaks silently when a message changes.
- **Reload instead of a snapshot.** A failed write often makes the board unreadable too (that is how the tests inject failures), leaving nothing to show; the snapshot always exists.
- **Snapshot without re-reading after a failed write.** Leaves the board behind the disk when an earlier write of the command landed, until the next watcher reload — which waits while an insert or dialog is open.
- **Keeping dialogs open after a failure.** Leaves dialogs that already updated themselves showing a wrong list (and an emptied list dialog open). (Since ADR-0033 no dialog updates itself before its effect; only a dialog holding typed input stays.)
