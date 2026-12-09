//! A failed command leaves the board as the disk has it (ADR-0031).

use super::*;
use crate::test_support::block;

fn json(value: &impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

/// Every persisted field of `ed`'s board and cards equals a fresh load.
fn assert_matches_disk(ed: &BoardEditor) {
    let disk = BoardEditor::load(&ed.board().meta.id).unwrap();
    assert_eq!(json(&ed.board().meta), json(&disk.board().meta));
    assert_eq!(ed.board().cards.len(), disk.board().cards.len());
    for (id, card) in &ed.board().cards {
        assert_eq!(json(card), json(&disk.board().cards[id]), "card {id}");
    }
}

#[test]
fn a_failed_write_rolls_the_change_back() {
    with_temp_dir(|| {
        let (mut ed, _, ids) = editor_with_cards(&["a"]);
        let blocked = block(&paths::card_path(&ed.board().meta.id, &ids[0]));
        let err = ed.apply(Command::EditCardTitle {
            card_id: ids[0].clone(),
            title: "b".into(),
        });
        assert!(matches!(err, Err(BoardEditorError::Storage(_))), "{err:?}");
        let card = &ed.board().cards[&ids[0]];
        assert_eq!(card.title, "a");
        assert!(card.history.is_empty(), "no 'Edited title' entry");
        blocked.lift();
        assert_matches_disk(&ed);
    });
}

#[test]
fn a_failed_add_rolls_back_the_card_and_the_selection() {
    with_temp_dir(|| {
        let (mut ed, lid, _) = editor_with_cards(&["a", "b"]);
        ed.select_card_down(None);
        let blocked = block(&paths::board_dir(&ed.board().meta.id));
        let err = ed.apply(Command::AddCard {
            list_id: lid,
            title: "c".into(),
        });
        assert!(err.is_err());
        assert_eq!(ed.board().cards.len(), 2);
        assert_eq!(ed.board().lists[0].card_ids.len(), 2);
        assert_eq!(ed.board().selected_card, [1]);
        assert!(ed.last_added_card_id().is_none());
        blocked.lift();
        assert_matches_disk(&ed);
    });
}

#[test]
fn a_failed_validation_changes_nothing() {
    with_temp_dir(|| {
        let (mut ed, _, ids) = editor_with_cards(&["a"]);
        let before = json(&ed.board().cards[&ids[0]]);
        let err = ed.apply(Command::ToggleChecklistItem {
            card_id: ids[0].clone(),
            item_idx: 3,
        });
        assert!(matches!(err, Err(BoardEditorError::Invariant(_))));
        assert_eq!(json(&ed.board().cards[&ids[0]]), before);
    });
}

/// Unsets `TCT_SKIP_CORRUPT` again, also when the test fails.
struct SkipCorrupt;

impl SkipCorrupt {
    fn on() -> Self {
        // SAFETY: tests are single-threaded (`--test-threads=1`).
        unsafe { std::env::set_var("TCT_SKIP_CORRUPT", "1") };
        Self
    }
}

impl Drop for SkipCorrupt {
    fn drop(&mut self) {
        // SAFETY: as in `on`.
        unsafe { std::env::remove_var("TCT_SKIP_CORRUPT") };
    }
}

/// A merge writes every card carrying the label, then the board. When a
/// card write fails, an earlier one may have landed, so the board is
/// re-read rather than rolled back. `TCT_SKIP_CORRUPT` lets that re-read
/// pass over the blocked card.
#[test]
fn a_partly_written_command_is_re_read_from_disk() {
    with_temp_dir(|| {
        let (mut ed, _, ids) = editor_with_cards(&["a", "b"]);
        for name in ["x", "y"] {
            ed.apply(Command::DefineLabel {
                name: name.into(),
                color: LabelColor::Red,
            })
            .unwrap();
        }
        let x = ed.board().meta.labels[0].id.clone();
        for id in &ids {
            ed.apply(Command::ToggleLabel {
                card_id: id.clone(),
                label_id: x.clone(),
            })
            .unwrap();
        }
        let board_id = ed.board().meta.id.clone();
        let blocked = block(&paths::card_path(&board_id, &ids[1]));
        let _skip = SkipCorrupt::on();

        let err = ed.apply(Command::RenameLabel {
            label_id: x.clone(),
            name: "y".into(),
        });
        assert!(err.is_err());
        // The board write never ran: both labels stay. The blocked card is
        // unreadable, so the re-read board lacks it, as a fresh load does.
        assert_eq!(ed.board().meta.labels.len(), 2);
        assert!(!ed.board().cards.contains_key(&ids[1]));
        let on_disk = card_store::load_card(&board_id, &ids[0]).unwrap();
        assert_eq!(json(&ed.board().cards[&ids[0]]), json(&on_disk));
        assert_matches_disk(&ed);
        blocked.lift();
    });
}

#[test]
fn a_failed_archived_list_delete_keeps_the_list() {
    with_temp_dir(|| {
        let (mut ed, lid, ids) = editor_with_cards(&["a"]);
        ed.apply(Command::ArchiveList {
            list_id: lid.clone(),
        })
        .unwrap();
        let blocked = block(&paths::board_meta_path(&ed.board().meta.id));
        assert!(ed.delete_archived_list(&lid, &ids).is_err());
        assert_eq!(ed.archived_lists().len(), 1, "the board still has it");
        blocked.lift();
        assert_matches_disk(&ed);
    });
}
