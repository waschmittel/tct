use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::Context;
use ratatui::style::Color;

use crate::board_editor::BoardEditor;
use crate::command::Command;
use crate::dialog::Dialog;
use crate::export::Theme;
use crate::focus::FocusView;
use crate::insert::InsertHandler;
use crate::insert::markdown_editor::MarkdownEditor;
use crate::model::board::BoardMeta;
use crate::model::card::Card;
use crate::model::id::{BoardId, CardId, LabelId};
use crate::model::list::CardList;
use crate::storage::board_store;
use crate::term_caps::TermCaps;

mod clipboard;

pub(crate) use clipboard::base64_encode;
pub use clipboard::{copy_to_system_clipboard, get_from_system_clipboard};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppMode {
    BoardSelector,
    Normal,
    CardDetail,
    /// Insert mode. The active **Insert Handler** lives on `App.insert`.
    Insert,
    Command,
    /// Modal dialog mode. The active dialog itself lives on `App.dialog`.
    Dialog,
    Help,
    /// A card's description read full screen. Its state lives on
    /// `App.focus`.
    Focus,
}

impl AppMode {
    /// Base modes are full-screen views the user can rest in. Everything
    /// else (Insert/Command/Dialog/Help) is a transient *overlay* whose
    /// state lives on a companion `App` field, so an overlay mode must
    /// never be recorded as a return target: restoring it without its
    /// companion state swallows all input (UI freeze).
    pub fn is_base(&self) -> bool {
        matches!(
            self,
            AppMode::BoardSelector | AppMode::Normal | AppMode::CardDetail | AppMode::Focus
        )
    }
}

/// How long a status toast stays up.
const STATUS_TTL: Duration = Duration::from_secs(6);
/// Reload poll interval when no watcher reports changes (ADR-0021).
const POLL_RELOAD_INTERVAL: Duration = Duration::from_secs(15);
/// Safety-net poll interval while a watcher delivers the real changes.
const WATCHED_RELOAD_INTERVAL: Duration = Duration::from_secs(300);

#[derive(Clone)]
pub struct LoadedBoard {
    pub meta: BoardMeta,
    pub lists: Vec<CardList>,
    pub cards: HashMap<CardId, Card>,
    pub selected_list: usize,
    /// Per-list selection, as an ordinal into that list's *visible*
    /// (non-archived) cards — NOT a raw `card_ids` index. Archived cards remain
    /// in `card_ids` (ADR-0006) but are never selectable, so navigation,
    /// clamping, rendering, and `current_card_id` all index the visible
    /// sequence. Use `visible_cards(li, None)[ordinal]` to get the raw index.
    pub selected_card: Vec<usize>,
    /// Per-list viewport scroll offset (index of the topmost visible card),
    /// computed and updated by `list_widget::render` each frame based on list
    /// layout and selection. Interior-mutable because rendering takes `&App`.
    pub scroll_offset: Vec<Cell<usize>>,
    pub detail_item_idx: usize,
    pub detail_scroll: usize,
    /// Effective max scroll of the description pane, reported by the
    /// renderer each frame (it depends on the popup layout, which only the
    /// renderer knows). Interior-mutable because rendering takes `&App`.
    /// Input clamps `detail_scroll` against this so scrolling up responds
    /// immediately even if the stored value ran past the rendered max.
    pub detail_max_scroll: Cell<usize>,
    /// Label filter: only cards carrying this label are visible. Applies
    /// together with the search (see `App::search`); survives reloads.
    pub label_filter: Option<LabelId>,
}

impl LoadedBoard {
    /// A board view with the first Card of the first List selected, nothing
    /// scrolled and no label filter — one selection and scroll slot per List.
    pub fn new(meta: BoardMeta, lists: Vec<CardList>, cards: HashMap<CardId, Card>) -> Self {
        let num_lists = lists.len();
        Self {
            meta,
            lists,
            cards,
            selected_list: 0,
            selected_card: vec![0; num_lists],
            scroll_offset: (0..num_lists).map(|_| Cell::new(0)).collect(),
            detail_item_idx: 0,
            detail_scroll: 0,
            detail_max_scroll: Cell::new(0),
            label_filter: None,
        }
    }

    pub fn current_card_id(&self) -> Option<&CardId> {
        let list = self.lists.get(self.selected_list)?;
        let ordinal = *self.selected_card.get(self.selected_list)?;
        let raw = *self.visible_cards(self.selected_list, None).get(ordinal)?;
        list.card_ids.get(raw)
    }

    pub fn current_card(&self) -> Option<&Card> {
        let id = self.current_card_id()?;
        self.cards.get(id)
    }

    /// Indices (into `list.card_ids`) of the visible Cards of a List.
    /// Archived Cards are always hidden; with an active filter (`search`,
    /// see `App::search` — a label filter alone passes `""`), Cards outside
    /// the label filter or not matching the query are hidden too. This is
    /// the single source of truth for visibility — navigation, clamping,
    /// and rendering all consume it.
    pub fn visible_cards(&self, list_idx: usize, search: Option<&str>) -> Vec<usize> {
        let Some(list) = self.lists.get(list_idx) else {
            return vec![];
        };
        let is_visible = |card: &Card| {
            if card.archived {
                return false;
            }
            let Some(query) = search else { return true };
            self.label_filter
                .as_ref()
                .is_none_or(|label| card.label_ids.contains(label))
                && card.matches_search(query, &self.meta.labels)
        };
        list.card_ids
            .iter()
            .enumerate()
            .filter(|(_, id)| self.cards.get(*id).is_some_and(is_visible))
            .map(|(i, _)| i)
            .collect()
    }

    /// The board's archived Cards, newest first (ties by id, so the order is total).
    pub fn archived_cards(&self) -> Vec<&Card> {
        let mut cards: Vec<&Card> = self.cards.values().filter(|c| c.archived).collect();
        cards.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.id.cmp(&b.id)));
        cards
    }

    pub fn visible_card_count(&self, list_idx: usize) -> usize {
        self.visible_cards(list_idx, None).len()
    }

    pub fn clamp_selection(&mut self) {
        for i in 0..self.lists.len() {
            let last = self.visible_card_count(i).saturating_sub(1);
            self.selected_card[i] = self.selected_card[i].min(last);
        }
    }
}

pub struct App {
    pub mode: AppMode,
    pub previous_mode: Option<AppMode>,
    /// Folder of the last PDF export this session; the next export dialog starts there.
    pub export_dir: Option<PathBuf>,
    /// Set in a browser session (`TCT_WEB`, the Docker image): files written on
    /// the server are out of the user's reach, so exports go through this
    /// terminal stream to the page instead of a file dialog.
    pub web_sink: Option<crate::export::web::WebSink>,
    pub should_quit: bool,
    pub status_message: Option<(String, Instant)>,
    pub boards: Vec<BoardMeta>,
    pub selected_board_idx: usize,
    /// Board Editor for the currently open board (ADR-0001). Reads go via
    /// `App::board()`; mutations via `App::apply` or editor selection verbs.
    pub editor: Option<BoardEditor>,
    pub search_query: String,
    pub search_active: bool,
    pub last_reload: Instant,
    pub reload_interval: Duration,
    /// Data-directory watcher (ADR-0021); `None` means polling only.
    pub watcher: Option<crate::watch::Watcher>,
    /// A watcher event arrived that has not been applied yet (it may land
    /// while editing or in a dialog, where reloading is deferred).
    pub reload_pending: bool,
    /// Active modal **Dialog Kind** — present iff `mode == AppMode::Dialog`.
    pub dialog: Option<Box<dyn Dialog>>,
    /// Active **Insert Handler** — present iff `mode == AppMode::Insert`.
    pub insert: Option<Box<dyn InsertHandler>>,
    /// The focus view, while it is open (`AppMode::Focus` or an overlay
    /// returning to it).
    pub focus: Option<FocusView>,
    /// Build-stamped version string, shown in the help overlay. Defaults to
    /// the compile-time [`crate::VERSION`]; tests pin it for stable goldens.
    pub version: &'static str,
    /// Data directory shown bottom-right in the status bar, home-shortened
    /// (e.g. `~/.tct`). Pinned in test builds for stable goldens (the real
    /// value would be a per-test temp dir).
    pub data_dir_display: String,
    /// Terminal capabilities the renderer degrades to (colors, glyphs).
    /// Defaults to full so tests are environment-independent; `main` sets
    /// the detected value before the first frame.
    pub caps: TermCaps,
    /// Grab state in the board view (`m`): while set, plain arrow keys
    /// move the selected card and all other keys are swallowed — the
    /// shift-free move path for terminals that don't report Shift+arrows
    /// (Linux console). Only the board view's input (`input/normal/`) sets
    /// or clears it.
    pub grab_active: bool,
    /// Remembers the focused card for each board across board switches in the current session.
    pub focused_cards: HashMap<BoardId, CardId>,
    /// Remembers the scroll state of each list for each board across board switches in the current session.
    pub scroll_offsets: HashMap<BoardId, Vec<usize>>,
}

/// Resolved once at startup; the data dir cannot change mid-session.
#[cfg(not(test))]
fn data_dir_display() -> String {
    crate::storage::paths::display_base_dir()
}

/// Test builds run under per-test `TCT_DATA_DIR` temp dirs — pin the display
/// so golden screens stay deterministic.
#[cfg(test)]
fn data_dir_display() -> String {
    "~/.tct".into()
}

impl App {
    pub fn new(open_board_id: Option<BoardId>) -> anyhow::Result<Self> {
        board_store::open_data_dir()?;
        let mut app = Self::with_boards(board_store::list_boards()?);
        if let Some(board_id) = open_board_id {
            app.load_board(&board_id)?;
        }
        Ok(app)
    }

    /// The Board Selector over `boards`, nothing open, touching no disk.
    fn with_boards(boards: Vec<BoardMeta>) -> Self {
        Self {
            mode: AppMode::BoardSelector,
            previous_mode: None,
            export_dir: None,
            web_sink: None,
            should_quit: false,
            status_message: None,
            boards,
            selected_board_idx: 0,
            editor: None,
            search_query: String::new(),
            search_active: false,
            last_reload: Instant::now(),
            reload_interval: POLL_RELOAD_INTERVAL,
            watcher: None,
            reload_pending: false,
            dialog: None,
            insert: None,
            focus: None,
            version: crate::VERSION,
            data_dir_display: data_dir_display(),
            caps: TermCaps::full(),
            grab_active: false,
            focused_cards: HashMap::new(),
            scroll_offsets: HashMap::new(),
        }
    }

    /// The board highlighted in the board selector, if any.
    pub fn selected_board(&self) -> Option<&BoardMeta> {
        self.boards.get(self.selected_board_idx)
    }

    pub fn selected_board_mut(&mut self) -> Option<&mut BoardMeta> {
        self.boards.get_mut(self.selected_board_idx)
    }

    /// Read-only view of the currently loaded board, if any.
    pub fn board(&self) -> Option<&LoadedBoard> {
        self.editor.as_ref().map(|e| e.board())
    }

    /// The active filter, if any: the search query, or `""` (matches all)
    /// when only a label filter is on.
    pub fn search(&self) -> Option<&str> {
        if self.search_active {
            Some(self.search_query.as_str())
        } else {
            self.board()?.label_filter.is_some().then_some("")
        }
    }

    /// Test-only mutable access to the Loaded Board.
    #[cfg(test)]
    pub fn board_mut(&mut self) -> Option<&mut LoadedBoard> {
        self.editor.as_mut().map(|e| e.board_mut())
    }

    pub fn accent_color(&self) -> Color {
        self.board()
            .map(|b| b.meta.accent_color.to_ratatui_color())
            .unwrap_or(Color::Cyan)
    }

    /// Route a Command through the Board Editor. The result is the id of a
    /// card created by `AddCard`, if any. On failure the board is as the disk
    /// has it (ADR-0031).
    pub fn apply(&mut self, cmd: Command) -> anyhow::Result<Option<CardId>> {
        let editor = self
            .editor
            .as_mut()
            .ok_or_else(|| anyhow::anyhow!("no board loaded"))?;
        editor.apply(cmd).context("Not saved")?;
        Ok(editor.last_added_card_id().cloned())
    }

    pub fn set_status(&mut self, msg: String) {
        self.status_message = Some((msg, Instant::now()));
    }

    pub fn on_tick(&mut self) {
        if let Some((_, shown_at)) = &self.status_message
            && shown_at.elapsed() > STATUS_TTL
        {
            self.status_message = None;
        }
        let now = Instant::now();
        if let Some(handler) = &mut self.insert {
            handler.tick(now);
        }
        if let Some(view) = &mut self.focus {
            view.toc.tick(now);
        }

        self.poll_watcher();
        let interval = if self.watcher.is_some() {
            WATCHED_RELOAD_INTERVAL
        } else {
            self.reload_interval
        };
        let due = self.reload_pending || self.last_reload.elapsed() >= interval;
        if due && self.should_reload() {
            self.reload_pending = false;
            self.last_reload = Instant::now();
            self.try_reload_board();
        }
    }

    fn poll_watcher(&mut self) {
        use crate::watch::Poll;
        let Some(watcher) = &self.watcher else { return };
        match watcher.poll() {
            Poll::Idle => {}
            Poll::Changed => self.reload_pending = true,
            Poll::Failed => {
                self.watcher = None;
                self.reload_pending = true;
                self.set_status("File watching stopped; polling instead".into());
            }
        }
    }

    /// Reloading replaces the board under the user's feet, so it waits
    /// while an edit, a dialog or a card move (grab) is in flight.
    fn should_reload(&self) -> bool {
        self.editor.is_some()
            && matches!(
                self.mode,
                AppMode::Normal | AppMode::Help | AppMode::CardDetail | AppMode::Focus
            )
            && self.insert.is_none()
            && !self.grab_active
    }

    fn try_reload_board(&mut self) {
        let Some(editor) = self.editor.as_mut() else {
            return;
        };
        if editor.reload().is_err() {
            // Board file gone — drop the editor and return to the selector.
            self.editor = None;
            let _ = self.reload_boards();
            self.mode = AppMode::BoardSelector;
        }
        self.settle_focus();
    }

    /// The focus view reads one card: after a reload that card stays
    /// selected (the selection is kept by position), and the view closes
    /// when the card is gone or archived, or its board is.
    fn settle_focus(&mut self) {
        let Some(view) = &self.focus else { return };
        let id = view.card().clone();
        let back = view.back();
        let search = self.search().map(str::to_owned);
        if let Some(editor) = self.editor.as_mut()
            && editor.board().cards.get(&id).is_some_and(|c| !c.archived)
        {
            editor.focus_card(&id, search.as_deref());
            return;
        }
        self.focus = None;
        let back = if self.editor.is_some() {
            back
        } else {
            AppMode::BoardSelector
        };
        if self.mode == AppMode::Focus {
            self.mode = back.clone();
        }
        if self.previous_mode == Some(AppMode::Focus) {
            self.previous_mode = Some(back);
        }
    }

    /// The card the focus view reads, if it is open and the card exists.
    pub fn focus_card(&self) -> Option<&Card> {
        let id = self.focus.as_ref()?.card();
        self.board()?.cards.get(id)
    }

    fn remember_current_board_focus(&mut self) {
        let Some(board) = self.board() else { return };
        let board_id = board.meta.id.clone();
        let card_id = board.current_card_id().cloned();
        let offsets: Vec<usize> = board.scroll_offset.iter().map(Cell::get).collect();
        match card_id {
            Some(card_id) => self.focused_cards.insert(board_id.clone(), card_id),
            None => self.focused_cards.remove(&board_id),
        };
        self.scroll_offsets.insert(board_id, offsets);
    }

    pub fn load_board(&mut self, board_id: &BoardId) -> anyhow::Result<()> {
        self.remember_current_board_focus();
        let mut editor = BoardEditor::load(board_id).context("Could not open board")?;
        if let Some(card_id) = self.focused_cards.get(board_id) {
            editor.focus_card(card_id, self.search());
        }
        if let Some(offsets) = self.scroll_offsets.get(board_id) {
            for (cell, &offset) in editor.board().scroll_offset.iter().zip(offsets) {
                cell.set(offset);
            }
        }
        let repaired = editor.diagnostics.len();
        self.editor = Some(editor);
        self.mode = AppMode::Normal;
        if repaired > 0 {
            self.set_status(format!(
                "Repaired {} on load — see card order/labels",
                crate::plural::count(repaired, "reference issue")
            ));
        }
        Ok(())
    }

    /// Close the open board and return to the Board Selector — also when the
    /// board list cannot be re-read: the board view needs a board.
    pub fn close_board(&mut self) -> anyhow::Result<()> {
        self.remember_current_board_focus();
        self.editor = None;
        self.mode = AppMode::BoardSelector;
        self.settle_focus();
        self.reload_boards().context("Could not list boards")
    }

    pub fn reload_boards(&mut self) -> anyhow::Result<()> {
        self.boards = board_store::list_boards()?;
        if self.selected_board_idx >= self.boards.len() && !self.boards.is_empty() {
            self.selected_board_idx = self.boards.len() - 1;
        }
        Ok(())
    }

    /// Record the current mode as the overlay return target. Only *base*
    /// modes are recorded: when one overlay opens another (dialog → insert
    /// → dialog), the originally recorded base mode stays put, so closing
    /// the last overlay always lands on solid ground.
    pub fn remember_return_mode(&mut self) {
        if self.mode.is_base() {
            self.previous_mode = Some(self.mode.clone());
        }
    }

    /// Take the recorded return target. Guaranteed to be a base mode —
    /// anything else falls back to `Normal` (board loaded) or
    /// `BoardSelector`.
    pub fn take_return_mode(&mut self) -> AppMode {
        match self.previous_mode.take() {
            Some(mode) if mode.is_base() => mode,
            _ if self.editor.is_some() => AppMode::Normal,
            _ => AppMode::BoardSelector,
        }
    }

    /// Mode ↔ companion-state consistency. Violations froze the UI before
    /// (e.g. `mode == Insert` with no insert handler swallows every key),
    /// so this panics in debug/test builds and self-heals to the return
    /// target in release builds. Called after every input event.
    pub fn enforce_mode_invariants(&mut self) {
        if self.previous_mode.as_ref().is_some_and(|m| !m.is_base()) {
            debug_assert!(
                false,
                "overlay mode {:?} recorded as return target",
                self.previous_mode
            );
            self.previous_mode = None;
        }
        let stale_focus = self.focus.is_some()
            && self.mode != AppMode::Focus
            && self.previous_mode != Some(AppMode::Focus);
        if stale_focus {
            debug_assert!(false, "focus view kept in mode {:?}", self.mode);
            self.focus = None;
        }
        let orphaned = match self.mode {
            AppMode::Insert => self.insert.is_none(),
            AppMode::Dialog => self.dialog.is_none(),
            AppMode::Focus => self.focus.is_none(),
            _ => false,
        };
        if orphaned {
            debug_assert!(
                false,
                "mode {:?} active without its companion handler",
                self.mode
            );
            self.mode = self.take_return_mode();
        }
    }

    /// Ask where to save the PDF of the selected card — or, in a browser
    /// session, send it to the browser straight away.
    pub fn open_export_dialog(&mut self, theme: Theme) -> anyhow::Result<()> {
        let Some(card) = self.board().and_then(|b| b.current_card()) else {
            return Ok(());
        };
        let card_id = card.id.clone();
        if self.web_sink.is_some() {
            let report = self.export_to_browser(&card_id, theme)?;
            self.set_status(report);
            return Ok(());
        }
        let title = card.title.clone();
        let language = crate::export::lang::Lang::describe(card);
        let cwd = std::env::current_dir().unwrap_or_default();
        let start = self.export_dir.clone().unwrap_or_else(|| cwd.clone());
        self.open_dialog(Box::new(crate::dialog::export_pdf::ExportPdf::new(
            card_id, title, language, theme, &start, cwd,
        )));
        Ok(())
    }

    /// Render the card and hand the PDF to the page over the terminal stream.
    /// Nothing is written on the server. Returns the toast; failures go to
    /// the failure policy (ADR-0031), as the export dialog's do.
    fn export_to_browser(&mut self, card_id: &CardId, theme: Theme) -> anyhow::Result<String> {
        let board = self.board().context("no board is open")?;
        let card = board.cards.get(card_id).context("the card is gone")?;
        let list = board
            .lists
            .iter()
            .find(|l| l.id == card.list_id)
            .map_or("", |l| l.name.as_str());
        let file_name = crate::export::path::default_file_name(&card.title);
        let pdf =
            crate::export::card_pdf(&board.meta, list, card, theme).context("Export failed")?;
        let sink = self.web_sink.as_mut().context("not a browser session")?;
        sink.send(&file_name, &pdf).context("Export failed")?;
        Ok(format!("Sent {file_name} to your browser"))
    }

    pub fn open_dialog(&mut self, dialog: Box<dyn Dialog>) {
        self.remember_return_mode();
        self.dialog = Some(dialog);
        self.mode = AppMode::Dialog;
    }

    /// Open a modal **Dialog** while the **Insert** handler stays alive on
    /// `self.insert`. Unlike [`Self::open_dialog`], this does *not* overwrite
    /// `previous_mode` (which still points at the mode the editor was
    /// opened from), so the dialog can either resume editing (back to
    /// Insert) or discard and return to the originating mode.
    pub fn open_dialog_over_insert(&mut self, dialog: Box<dyn Dialog>) {
        self.dialog = Some(dialog);
        self.mode = AppMode::Dialog;
    }

    /// Close the active dialog, restoring `previous_mode` if set, else
    /// falling back to `Normal` (or `BoardSelector` when no board loaded).
    pub fn close_dialog(&mut self) {
        self.dialog = None;
        self.mode = self.take_return_mode();
    }

    /// Close the active dialog to an explicit target mode (does not
    /// consume `previous_mode`).
    pub fn close_dialog_to(&mut self, target: AppMode) {
        self.dialog = None;
        self.mode = target;
    }

    /// Open the description editor on `card` — full screen when `focus` —
    /// where its last save left the cursor. From the focus view it opens full
    /// screen at the reading line instead.
    pub fn edit_description(&mut self, card: &Card, focus: bool) {
        let mut editor =
            MarkdownEditor::new(card.id.clone(), &card.description, self.accent_color());
        match &self.focus {
            Some(view) if self.mode == AppMode::Focus => {
                let row = view.outline(&card.description).source_row(view.reading());
                editor.open_at(row);
                editor.set_focus(true);
            }
            _ => {
                if let Some(cursor) = card.description_cursor {
                    editor.restore(cursor);
                }
                editor.set_focus(focus);
            }
        }
        self.start_insert(Box::new(editor));
    }

    /// `z`: read the selected card's description full screen; `Esc` returns
    /// to the current (base) mode.
    pub fn open_focus_view(&mut self) {
        let Some(card) = self.board().and_then(|b| b.current_card_id()).cloned() else {
            return;
        };
        let back = if self.mode.is_base() && self.mode != AppMode::Focus {
            self.mode.clone()
        } else {
            AppMode::Normal
        };
        self.focus = Some(FocusView::new(back, card));
        self.mode = AppMode::Focus;
    }

    pub fn close_focus_view(&mut self) {
        if let Some(view) = self.focus.take() {
            self.mode = view.back();
        }
    }

    /// Enter **Insert** mode with the given handler, remembering the
    /// current mode for cancel-return.
    pub fn start_insert(&mut self, handler: Box<dyn InsertHandler>) {
        self.remember_return_mode();
        self.insert = Some(handler);
        self.mode = AppMode::Insert;
    }

    /// Cancel insert and restore the return mode. The focus view, if the
    /// editor was opened from it, reads on where the editor's cursor was.
    pub fn cancel_insert(&mut self) {
        let cursor_row = self.insert.take().and_then(|h| {
            h.as_any()
                .downcast_ref::<MarkdownEditor>()
                .map(|e| e.cursor_row())
        });
        self.mode = self.take_return_mode();
        if self.mode == AppMode::Focus
            && let Some(row) = cursor_row
            && let Some(description) = self.focus_card().map(|c| c.description.clone())
            && let Some(view) = &mut self.focus
        {
            view.follow(&description, row);
        }
    }
}

#[cfg(test)]
mod tests;
