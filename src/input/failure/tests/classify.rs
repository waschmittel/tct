use std::io;

use crate::input::failure::*;

fn io_error() -> StorageError {
    io::Error::from(io::ErrorKind::IsADirectory).into()
}

#[test]
fn storage_and_editor_errors_are_recoverable() {
    let cases: Vec<anyhow::Error> = vec![
        io_error().into(),
        BoardEditorError::from(io_error()).into(),
        BoardEditorError::Invariant("checklist index out of range").into(),
        BoardEditorError::NotFound {
            kind: "card",
            id: "x".into(),
        }
        .into(),
        StorageError::NotInitialized { path: "/d".into() }.into(),
        anyhow::anyhow!("git commit: nothing added"),
        anyhow::Error::from(io_error()).context("Not saved"),
    ];
    for err in cases {
        assert_eq!(severity(&err), Severity::Recoverable, "{err:#}");
    }
}

#[test]
fn data_dir_refusals_are_fatal_however_wrapped() {
    let refusals = || {
        [
            StorageError::VersionTooNew {
                found: 2,
                supported: 1,
            },
            StorageError::VersionTooOld {
                found: 0,
                supported: 1,
            },
            StorageError::VersionUnreadable { found: "x".into() },
            StorageError::ForeignOwner {
                path: "/d".into(),
                uid: 0,
            },
        ]
    };
    for refusal in refusals() {
        assert_eq!(severity(&refusal.into()), Severity::Fatal);
    }
    for refusal in refusals() {
        let wrapped = anyhow::Error::from(BoardEditorError::from(refusal)).context("Not saved");
        assert_eq!(severity(&wrapped), Severity::Fatal, "{wrapped:#}");
    }
}

#[test]
fn toast_text_joins_the_chain_without_repeats() {
    let err = anyhow::Error::from(BoardEditorError::from(io_error())).context("Not saved");
    assert_eq!(toast_text(&err), "Not saved: IO error: is a directory");
}

#[test]
fn toast_text_keeps_only_first_lines() {
    let err = anyhow::Error::from(StorageError::NotInitialized { path: "/d".into() })
        .context("Could not open board");
    assert_eq!(
        toast_text(&err),
        "Could not open board: tct data directory /d does not exist"
    );
}

#[test]
fn toast_text_of_a_plain_message_is_the_message() {
    assert_eq!(
        toast_text(&anyhow::anyhow!("no board loaded")),
        "no board loaded"
    );
}
