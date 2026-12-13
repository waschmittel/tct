//! Modal dialog handlers. Each dialog kind is a struct implementing
//! [`Dialog`]; the active dialog lives on `App.dialog`.
//!
//! Adding a new dialog: create `src/dialog/<name>.rs` with a struct
//! holding the dialog's payload (raw IDs, not `Command`s — they are
//! built at confirm time so they refresh from the current Board Editor
//! state), implement [`Dialog`], and open it via `app.open_dialog(...)`.

use std::path::PathBuf;

use crossterm::event::KeyEvent;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;

use crate::app::{AppMode, LoadedBoard};
use crate::command::Command;
use crate::export::Theme;
use crate::model::board::NewCardPosition;
use crate::model::id::{BoardId, CardId, LabelId, ListId};
use crate::model::label::LabelColor;

pub mod archived_boards;
pub mod archived_cards;
pub mod archived_lists;
pub mod card_history;
pub mod color_picker;
pub(crate) mod common;
pub mod confirm_archive_board;
pub mod confirm_archive_card;
pub mod confirm_archive_list;
pub mod confirm_cancel_edit;
pub mod confirm_clear_due_date;
pub mod confirm_delete_board;
pub mod confirm_delete_label;
pub mod confirm_merge_label;
pub mod confirm_restore_board;
pub mod confirm_restore_card;
pub mod confirm_restore_list;
pub mod export_pdf;
pub mod label_filter_picker;
pub mod label_manager;
pub mod label_picker;
pub mod no_lists;

/// What rendering layer a dialog overlays.
///
/// Board-level dialogs (archive/restore/delete a board, board
/// configuration) are opened from the **Board Selector**, where no board
/// may be loaded, so they need it as background. Everything else overlays
/// the current view (whatever `App.previous_mode` resolves to).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogBackground {
    /// Use the current view as background (default).
    Auto,
    /// Force the **Board Selector** as background.
    BoardSelector,
}

/// Outcome of dispatching a key event to a dialog: what to do, never what
/// the screen looks like afterwards (ADR-0033).
///
/// Interpreted by the dispatcher (`input/dialog_input.rs`) in field order:
/// apply the command, run the side effect, then follow up. The dispatcher
/// toasts the effect's own report on success and leaves failures to the
/// failure policy (ADR-0031); a [`Follow::Listing`] is read from the state
/// the effect left behind. After a failure, a dialog that
/// [holds input](Dialog::holds_input) stays as it is instead of following.
pub struct DialogOutcome {
    pub apply: Option<Command>,
    pub side_effect: Option<DialogSideEffect>,
    pub follow: Follow,
}

/// What the dispatcher should do with the dialog after handling.
pub enum Follow {
    /// Dialog stays open.
    Stay,
    /// Close the dialog and restore `previous_mode`.
    Close,
    /// Close to a specific target mode (does not consume `previous_mode`).
    CloseTo(AppMode),
    /// Replace this dialog with another.
    Open(Box<dyn Dialog>),
    /// Replace this dialog with a listing read *after* the effect ran, so it
    /// shows what is there, whether the effect succeeded or not.
    Listing(Listing),
    /// Show the Help overlay for this dialog (the dialog stays alive on
    /// `App.dialog`; Esc in Help returns to it). Only meaningful for
    /// dialogs that implement [`Dialog::help`].
    Help,
}

/// A listing dialog to (re)open from the current state. Selection is a row
/// index, clamped to what is left; an emptied archive listing closes.
pub enum Listing {
    ArchivedBoards {
        selected: usize,
    },
    ArchivedLists {
        selected: usize,
    },
    ArchivedCards {
        selected: usize,
    },
    /// The Label Manager on the first label of `select` still there, else
    /// on row `row`.
    Labels {
        select: Vec<LabelId>,
        row: usize,
        from_picker: bool,
    },
}

impl From<Follow> for DialogOutcome {
    fn from(follow: Follow) -> Self {
        Self {
            apply: None,
            side_effect: None,
            follow,
        }
    }
}

impl DialogOutcome {
    pub fn stay() -> Self {
        Follow::Stay.into()
    }
    pub fn close() -> Self {
        Follow::Close.into()
    }
    pub fn close_to(mode: AppMode) -> Self {
        Follow::CloseTo(mode).into()
    }
    pub fn open(dialog: Box<dyn Dialog>) -> Self {
        Follow::Open(dialog).into()
    }
    pub fn listing(listing: Listing) -> Self {
        Follow::Listing(listing).into()
    }
    pub fn help() -> Self {
        Follow::Help.into()
    }
    /// Apply `cmd` and keep the dialog open.
    pub fn apply(cmd: Command) -> Self {
        Self {
            apply: Some(cmd),
            ..Self::stay()
        }
    }
    pub fn apply_and_close(cmd: Command) -> Self {
        Self::apply(cmd).with_close()
    }
    /// Run `effect` and keep the dialog open.
    pub fn side_effect(effect: DialogSideEffect) -> Self {
        Self {
            side_effect: Some(effect),
            ..Self::stay()
        }
    }
    pub fn with_follow(mut self, follow: Follow) -> Self {
        self.follow = follow;
        self
    }
    pub fn with_close(self) -> Self {
        self.with_follow(Follow::Close)
    }
    pub fn with_close_to(self, mode: AppMode) -> Self {
        self.with_follow(Follow::CloseTo(mode))
    }
    pub fn with_listing(self, listing: Listing) -> Self {
        self.with_follow(Follow::Listing(listing))
    }
}

/// Direct side effects a dialog can request when the operation can't be
/// expressed as a `Command` (e.g. hard-deleting an archived board file).
/// Each carries only what identifies its target: the dispatcher reports
/// what the effect did, from the effect's own result.
pub enum DialogSideEffect {
    /// Filter the board view by a label (`None` clears the label filter).
    SetLabelFilter { label_id: Option<LabelId> },
    /// Hard-delete an archived board's directory.
    DeleteArchivedBoard { board_id: BoardId },
    /// Hard-delete an archived list and all its cards.
    DeleteArchivedList { list_id: ListId },
    /// Write the PDF of a card to `path` and remember its folder for the
    /// next export.
    ExportCardPdf {
        card_id: CardId,
        path: PathBuf,
        theme: Theme,
    },
    /// Hard-delete an archived card.
    DeleteArchivedCard { card_id: CardId },
    /// Restore an archived board: apply the RestoreBoard command via a
    /// fresh editor (board is not loaded) AND re-add to board order.
    RestoreArchivedBoard { board_id: BoardId },
    /// Archive the currently-selected board (in Board Selector context):
    /// load editor for that board, apply ArchiveBoard, remove from order.
    ArchiveSelectedBoard,
    /// Configure the currently-selected board (Board Selector context,
    /// no board loaded): load editor for that board, apply SetAccentColor
    /// and SetNewCardPosition, sync `app.boards`.
    ConfigureSelectedBoard {
        color: LabelColor,
        new_card_position: NewCardPosition,
    },
    /// Discard the in-progress description edit and return to the
    /// previous mode. Used by ConfirmCancelEdit on `Yes`.
    DiscardDescriptionEdit,
    /// Resume the in-progress description edit (close cancel dialog,
    /// go back to Insert mode).
    ResumeDescriptionEdit,
    /// Start an Insert handler for a new label name. Opens the
    /// Insert mode; the resulting label will trigger a follow-up
    /// LabelManager dialog on confirm. `from_picker` is threaded
    /// through so the reopened manager still returns to the
    /// LabelPicker on close.
    StartNewLabelInsert { from_picker: bool },
    /// Close the dialog and start the Insert handler for a new list name.
    StartNewListInsert,
    /// Start an Insert handler for renaming a label at the given index.
    StartRenameLabelInsert {
        label_idx: usize,
        current_name: String,
        from_picker: bool,
    },
}

/// A modal dialog with render and input handling.
pub trait Dialog {
    /// Draw the dialog. The dialog reads (read-only) state from the
    /// [`LoadedBoard`] when relevant; some dialogs (e.g. archived-boards)
    /// don't need it and may receive a `None` from the caller — those
    /// dialogs render purely from their own state.
    fn render(&self, frame: &mut Frame, area: Rect, board: Option<&LoadedBoard>, accent: Color);

    /// Process a key event. The dialog may read the loaded board to
    /// resolve current selections (e.g. ConfirmArchiveCard looks up
    /// the currently selected card id at confirm time).
    fn handle_key(&mut self, key: KeyEvent, board: Option<&LoadedBoard>) -> DialogOutcome;

    /// Process a paste event (bracketed paste). A paste only ever edits what
    /// the dialog holds, so it stays open. Default: ignored (no text input).
    fn handle_paste(&mut self, _text: &str) {}

    /// Background layer this dialog overlays. Default: `Auto`.
    fn background(&self) -> DialogBackground {
        DialogBackground::Auto
    }

    /// Keybinding reference shown in the Help overlay when `?` is pressed
    /// inside this dialog (return `DialogOutcome::help()` from
    /// `handle_key`). `None` (default) = dialog has no help page.
    fn help(&self) -> Option<DialogHelp> {
        None
    }

    /// The dialog holds what the user typed: when its effect fails it stays
    /// as it is, with the failure toasted, instead of following up — like a
    /// failed insert confirm (ADR-0031, ADR-0033). Default `false`: a
    /// confirmation or listing loses nothing, and reopening it would re-ask
    /// what the toast answered.
    fn holds_input(&self) -> bool {
        false
    }
}

/// Help-overlay content for a dialog: dialogs don't have keymap tables
/// (keys live in `handle_key`), so they declare their reference rows here.
pub struct DialogHelp {
    /// Overlay title, e.g. `" Help — Label Manager "`.
    pub title: &'static str,
    pub rows: Vec<(&'static str, &'static str)>,
}
