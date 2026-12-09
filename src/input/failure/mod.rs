//! Which failures end the TUI session (ADR-0031).
//!
//! A key or paste runs one operation on the data dir (or git, or an export).
//! When it fails, that operation is refused, not the session: the Board
//! Editor leaves the board as the disk has it, and an open editor keeps its
//! text. Only an error saying the data dir must not be used any more ends the
//! session. Terminal I/O never passes through here — the event loop
//! propagates its own errors.

use std::error::Error;

use crate::board_editor::BoardEditorError;
use crate::storage::StorageError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// Toast it and go on.
    Recoverable,
    /// End the session.
    Fatal,
}

pub fn severity(err: &anyhow::Error) -> Severity {
    if err.chain().filter_map(storage_error).any(refuses_data_dir) {
        Severity::Fatal
    } else {
        Severity::Recoverable
    }
}

/// The data dir gate's refusals (ADR-0009): another tct changed the format
/// under this session, or the directory is not the user's. Writing on would
/// damage what the gate protects.
fn refuses_data_dir(err: &StorageError) -> bool {
    matches!(
        err,
        StorageError::VersionTooNew { .. }
            | StorageError::VersionTooOld { .. }
            | StorageError::VersionUnreadable { .. }
            | StorageError::ForeignOwner { .. }
    )
}

/// `BoardEditorError::Storage` is transparent, so its `StorageError` is not a
/// link of its own in the chain.
fn storage_error<'a>(cause: &'a (dyn Error + 'static)) -> Option<&'a StorageError> {
    match cause.downcast_ref::<BoardEditorError>() {
        Some(BoardEditorError::Storage(e)) => Some(e),
        _ => cause.downcast_ref::<StorageError>(),
    }
}

/// One toast line: the chain's messages, each cut to its first line (hints
/// do not fit a toast), joined by `: `. A message the text already ends with
/// is skipped — wrappers like `StorageError::Io` repeat their source's.
pub fn toast_text(err: &anyhow::Error) -> String {
    let mut text = String::new();
    for cause in err.chain() {
        let msg = cause.to_string();
        let line = msg.lines().next().unwrap_or_default();
        if line.is_empty() || text.ends_with(line) {
            continue;
        }
        if !text.is_empty() {
            text.push_str(": ");
        }
        text.push_str(line);
    }
    text
}

#[cfg(test)]
mod tests;
