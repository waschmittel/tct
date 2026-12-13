# Description editor: Ctrl+Q leaves like Esc, Ctrl+W saves and closes

The description editor closes with:

- **`Esc` / `Ctrl+Q`**: leave; ask before discarding unsaved changes (`ConfirmCancelEdit`), never save. With the Find bar open, both close the bar first.
- **`Ctrl+W`** ("write and close"): save and close, normalizing like `Ctrl+S`; with untouched text nothing is written. With the Find bar open it closes the bar and saves too.

## Why

`q` quits or closes everywhere else in tct (board view, card detail, selector, dialogs, help), never saving anything. `Ctrl+Q` meaning save-and-close made the one key that otherwise means "leave" commit changes, which surprised users.

## Considered and rejected

- **Keep `Ctrl+Q` as save-and-close.** Inconsistent with every other `q`.
- **`Ctrl+Q` discards without asking.** Losing typed text on one key is worse than an extra `y`; Esc already asks.
- **Leave `Ctrl+W` to the textarea** (upstream `tui-textarea` deletes the word before the cursor). `Alt+Backspace` / `Alt+H` still do; a mnemonic save-and-close is worth more.
