//! Insert mode handlers. Each insert target is a struct implementing
//! [`InsertHandler`]; the active handler lives on `App.insert`.
//!
//! Adding a new insert target: create the struct in the appropriate
//! widget-kind submodule:
//!
//! - `line_editor` for single-line text input (titles, names, items)
//! - `markdown_editor` for the multi-line description editor
//! - `date_picker` for the due-date picker
//!
//! Each handler returns an [`InsertOutcome`] (`Stay`, `Cancel`,
//! `Confirm(Command)`, …) that the dispatcher (`input::insert`) interprets.

use crossterm::event::KeyEvent;

use crate::app::LoadedBoard;
use crate::command::Command;
use crate::dialog::Dialog;
use line_input::LineInput;

pub mod alert_edit;
pub mod date_picker;
pub mod emphasis;
pub mod line_editor;
pub mod line_input;
pub mod markdown_editor;
pub mod table;
pub mod table_edit;
pub mod text_area_input;

/// Where in the UI an insert handler renders (drives background layer
/// selection in `ui::render`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertSurface {
    /// Inline popup over the **Board View** (most inserts).
    BoardView,
    /// Inline popup over the **Board Selector** (board name inserts).
    BoardSelector,
    /// Renders inside the open **Card Detail** popup.
    CardDetail,
}

/// Outcome of dispatching a key event to an insert handler.
pub enum InsertOutcome {
    /// Handler stays open with possibly updated state.
    Stay,
    /// Like `Stay`, and sets (`Some`) or clears (`None`) the status toast.
    StayWithStatus(Option<String>),
    /// Cancel insert; the dispatcher returns to the mode it was opened from.
    Cancel,
    /// Apply this command and keep insert active; once it landed, the
    /// dispatcher calls [`InsertHandler::saved`].
    Save(Command),
    /// Apply this command and keep insert active — a setting, not the
    /// handler's own work (nothing is marked saved).
    Apply(Command),
    /// Apply this command and close insert.
    Confirm(Command),
    /// Apply this command, close insert, then open a follow-up dialog.
    ConfirmAndOpenDialog(Command, Box<dyn Dialog>),
    /// Close insert (no command) then open a dialog.
    OpenDialog(Box<dyn Dialog>),
    /// Open a dialog *over* the still-active insert handler, keeping it
    /// alive (and the pre-insert return mode intact) so the dialog can
    /// resume editing or return to the originating mode. Used by the
    /// description editor's discard-changes prompt.
    OpenDialogOverInsert(Box<dyn Dialog>),
    /// Confirm via a generic side effect (e.g. board create — not
    /// expressible as `Command` since the board isn't loaded).
    ConfirmSideEffect(Box<InsertSideEffect>),
    /// Show the Help overlay while the handler stays alive on
    /// `App.insert`; Esc in Help returns to Insert mode. Emitted by
    /// handlers that offer help (`DatePicker` via `?`, `MarkdownEditor`
    /// via `F1` / `Ctrl+H`).
    Help,
}

/// Direct side effects an insert handler can request when the operation
/// isn't expressible as a `Command` (e.g. creating a new board file).
pub enum InsertSideEffect {
    /// Create a new board on disk with auto-pastel accent color.
    CreateBoard { name: String },
    /// Rename the board at the current selector index.
    RenameSelectedBoard { new_name: String },
}

/// A modal insert handler.
///
/// Rendering is read-only and is performed by `ui::board_view`,
/// `ui::board_selector`, or `ui::card_detail` by introspecting the
/// handler via [`InsertHandler::surface`], [`InsertHandler::title`],
/// [`InsertHandler::line_buffer`] / [`InsertHandler::line_cursor`], or
/// downcasting via [`InsertHandler::as_any`]. The trait exposes no
/// `render` method to keep handlers `Send`-friendly and rendering
/// concerns confined to `ui::`.
pub trait InsertHandler {
    /// Process a key event.
    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> InsertOutcome;

    /// Process a paste event (bracketed paste). A paste only ever edits the
    /// buffer, so the handler stays open. Default: into the
    /// [`line_input_mut`](Self::line_input_mut) as one line, so a line
    /// editor cannot forget it; handlers without one ignore it.
    fn handle_paste(&mut self, text: &str) {
        if let Some(input) = self.line_input_mut() {
            input.paste(text);
        }
    }

    /// The dispatcher's word that the command of the last `Save` landed. A
    /// handler tracking unsaved changes moves its baseline only here, so a
    /// failed save leaves them unsaved (ADR-0031).
    fn saved(&mut self) {}

    /// Called on every UI tick, for state that expires (default: none).
    fn tick(&mut self, _now: std::time::Instant) {}

    /// What background surface this handler overlays.
    fn surface(&self) -> InsertSurface;

    /// Optional title for the insert popup (for line editors etc.).
    fn title(&self) -> &str {
        ""
    }

    /// The single-line input, when the handler is a line editor. `None` for
    /// handlers that don't use one (markdown editor, date picker).
    fn line_input(&self) -> Option<&LineInput> {
        None
    }

    /// Mutable access to [`line_input`](Self::line_input) (paste goes there).
    fn line_input_mut(&mut self) -> Option<&mut LineInput> {
        None
    }

    /// The single-line buffer, when present.
    fn line_buffer(&self) -> Option<&str> {
        self.line_input().map(|input| input.buffer.as_str())
    }

    /// The single-line cursor position (byte offset), when present.
    fn line_cursor(&self) -> Option<usize> {
        self.line_input().map(|input| input.cursor)
    }

    /// Down-cast support: the UI and tests read handler-specific state.
    fn as_any(&self) -> &dyn std::any::Any;
}
