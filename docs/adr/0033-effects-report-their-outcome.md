# Effects report their outcome; dialogs never announce it

A dialog's `DialogOutcome { apply, side_effect, follow }` says *what to do*, never what the screen looks like afterwards. The dispatcher (`input/dialog_input.rs`) runs it and derives everything else from the result:

- **The toast is the effect's own report.** A command's toast comes from `input/report.rs` — one text per `Command`, looked up on the board as it is before the command (a deleted label has no name afterwards) and shown once `App::apply` returned `Ok`. `report::apply` is the TUI's only way to run a command: the insert dispatcher and the keys that apply one directly (date-stamp toggles, checklist toggle/reorder/delete, card and list moves, grab mode) use it too, and a test fails if `input/`, `dialog/`, `insert/`, `ui/` or `app/` call `.apply(` anywhere else. The table's `match` has no `_` arm, so a new command must choose its text — or `None`, for one whose effect shows for itself (toggles, moves, reorders). Board Directory commands (archive/restore/rename a board, accent color, new-card position) run on a board the App has not loaded and report as side effects. A side effect's handler returns `Option<String>`, built from what it did (`board_directory::archive`/`restore` return the board's name). Failures are the failure policy's (ADR-0031) — the PDF export too, which used to toast its own. There is no `status` field any more.
- **Side effects carry only their target.** `DeleteArchived{Board,List,Card}` hold an id; the handler looks the name up in the current state for its toast and its failure context, and `BoardEditor::delete_archived_list` finds the list's cards itself (refusing a list that is not archived).
- **A listing is read after the effect.** `Follow::Listing(Listing)` names the dialog to show — `ArchivedBoards`/`ArchivedLists`/`ArchivedCards { selected }`, `Labels { select, row, from_picker }` — and the dispatcher builds it from the state the effect left: the board's listings from the Board Editor (memory is as the disk has it, ADR-0031), archived boards from disk. A row index is clamped; an emptied archive listing closes. The Label Manager selects the first of `select` still there (the moved label after a reorder, the renamed label — or, once merged, the survivor), else the row. A listing that cannot be read closes as if empty and its error is toasted (the effect's, if both failed).
- **Nothing is staged.** Archived cards are on the loaded board already (`card_store::load_all_cards`), so the Archived Cards listing comes from memory (`LoadedBoard::archived_cards`, shared with the CLI) and a restore is a plain `Command::RestoreCard`. `with_extra_card` and the disk listing of archived cards are gone.

Other follows (`Close`, `CloseTo`, `Open`) still run whatever the result, as ADR-0031 has it: they show no state the effect changes, and a dialog holds no typed work.

## Why

- Dialogs used to set a success `status` and compute their `follow` before anything ran. On failure the dispatcher skipped the status but followed anyway, and the archived listings had already dropped the row (`without_selected`, `reopen_or_close` on the pre-effect list): after a failed delete or restore, the listing showed a board, list or card as gone that was still there.
- Restoring a card staged it into memory before the command ran, so the command's rollback snapshot already held it.
- The delete variants carried names only so their handlers could build toasts; the same text lived in two places.
- One table makes the same command say the same thing wherever it comes from.

## Considered and rejected

- **`Follow::OnResult { ok, err }`.** The dialog would still predict both screens (e.g. the survivor's index after a merge) instead of the dispatcher reading one.
- **Listings that read their content at render time.** The trait gets the loaded board only; archived boards live on disk, and reading the boards directory per frame is wasteful.
- **Keeping a dialog open after a failure.** For listings it makes no difference now (they show what is there); for confirmations it would re-ask a question the toast already answered.
- **Per-call-site toasts.** `SetLabelColor` toasted from the color picker but not from `c` in the Label Manager; both now say "Label color set to …".
