//! Persistence roundtrips: apply(Command) → reload() → assert on disk.
//!
//! These guard the full mutate→persist→re-derive path (the gap that let the
//! archived-interleave move bug ship). Each loads a fresh editor, applies a
//! command, reloads from disk, and asserts the effect survived.

use super::*;

#[test]
fn new_card_position_command_persists_across_reload() {
    with_temp_dir(|| {
        let (mut ed, _, _) = editor_with_cards(&["t"]);
        assert_eq!(
            ed.board().meta.new_card_position,
            crate::model::board::NewCardPosition::Bottom
        );
        ed.apply(Command::SetNewCardPosition {
            position: crate::model::board::NewCardPosition::Top,
        })
        .unwrap();
        assert_eq!(
            ed.board().meta.new_card_position,
            crate::model::board::NewCardPosition::Top
        );
        ed.reload().unwrap();
        assert_eq!(
            ed.board().meta.new_card_position,
            crate::model::board::NewCardPosition::Top
        );
    });
}

#[test]
fn add_card_top_inserts_at_beginning_and_persists() {
    with_temp_dir(|| {
        let (mut ed, lid, _) = editor_with_cards(&["existing1", "existing2"]);
        ed.apply(Command::SetNewCardPosition {
            position: crate::model::board::NewCardPosition::Top,
        })
        .unwrap();
        ed.apply(Command::AddCard {
            list_id: lid.clone(),
            title: "fresh_top".into(),
        })
        .unwrap();
        let new_id = ed.last_added_card_id().cloned().unwrap();
        assert_eq!(ed.board().lists[0].card_ids.first(), Some(&new_id));
        assert_eq!(ed.board().selected_card[0], 0);

        ed.reload().unwrap();
        assert_eq!(ed.board().cards[&new_id].title, "fresh_top");
        assert_eq!(ed.board().lists[0].card_ids.first(), Some(&new_id));

        // Add another one at top
        ed.apply(Command::AddCard {
            list_id: lid.clone(),
            title: "even_newer".into(),
        })
        .unwrap();
        let newest_id = ed.last_added_card_id().cloned().unwrap();
        assert_eq!(ed.board().lists[0].card_ids.first(), Some(&newest_id));
        assert_eq!(ed.board().lists[0].card_ids[1], new_id);
        assert_eq!(ed.board().selected_card[0], 0);
    });
}

#[test]
fn add_card_persists_across_reload() {
    with_temp_dir(|| {
        let (mut ed, lid, _) = editor_with_cards(&["existing"]);
        ed.apply(Command::AddCard {
            list_id: lid.clone(),
            title: "fresh".into(),
        })
        .unwrap();
        let new_id = ed.last_added_card_id().cloned().unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().cards[&new_id].title, "fresh");
        assert_eq!(ed.board().cards[&new_id].list_id, lid);
        // Ordered after the existing card.
        assert_eq!(ed.board().lists[0].card_ids.last(), Some(&new_id));
    });
}

#[test]
fn edit_title_and_description_persist_across_reload() {
    with_temp_dir(|| {
        let (mut ed, _, c) = editor_with_cards(&["orig"]);
        let id = c[0].clone();
        ed.apply(Command::EditCardTitle {
            card_id: id.clone(),
            title: "renamed".into(),
        })
        .unwrap();
        ed.apply(Command::EditCardDescription {
            card_id: id.clone(),
            body: "body text".into(),
            cursor: None,
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().cards[&id].title, "renamed");
        assert_eq!(ed.board().cards[&id].description, "body text");
    });
}

#[test]
fn due_date_set_then_clear_persists_across_reload() {
    with_temp_dir(|| {
        let (mut ed, _, c) = editor_with_cards(&["task"]);
        let id = c[0].clone();
        let date = chrono::NaiveDate::from_ymd_opt(2026, 7, 1).unwrap();
        ed.apply(Command::SetDueDate {
            card_id: id.clone(),
            date,
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().cards[&id].due_date, Some(date));
        ed.apply(Command::ClearDueDate {
            card_id: id.clone(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().cards[&id].due_date, None);
    });
}

#[test]
fn archive_then_restore_card_persists_across_reload() {
    with_temp_dir(|| {
        let (mut ed, lid, c) = editor_with_cards(&["task"]);
        let id = c[0].clone();
        ed.apply(Command::ArchiveCard {
            card_id: id.clone(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert!(ed.board().cards[&id].archived);
        ed.apply(Command::RestoreCard {
            card_id: id.clone(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert!(!ed.board().cards[&id].archived);
        // Still a member of its original list, hence visible again.
        assert_eq!(ed.board().cards[&id].list_id, lid);
        assert!(ed.board().lists[0].card_ids.contains(&id));
    });
}

#[test]
fn checklist_lifecycle_persists_across_reload() {
    with_temp_dir(|| {
        let (mut ed, _, c) = editor_with_cards(&["task"]);
        let id = c[0].clone();
        ed.apply(Command::AddChecklistItem {
            card_id: id.clone(),
            text: "one".into(),
        })
        .unwrap();
        ed.apply(Command::AddChecklistItem {
            card_id: id.clone(),
            text: "two".into(),
        })
        .unwrap();
        ed.apply(Command::AddChecklistItem {
            card_id: id.clone(),
            text: "three".into(),
        })
        .unwrap();
        ed.apply(Command::ToggleChecklistItem {
            card_id: id.clone(),
            item_idx: 0,
        })
        .unwrap();
        ed.apply(Command::EditChecklistItem {
            card_id: id.clone(),
            item_idx: 1,
            text: "TWO".into(),
        })
        .unwrap();
        ed.apply(Command::ReorderChecklistItem {
            card_id: id.clone(),
            from: 2,
            to: 0,
        })
        .unwrap();
        ed.reload().unwrap();
        let cl = &ed.board().cards[&id].checklist;
        let names: Vec<&str> = cl.iter().map(|i| i.text.as_str()).collect();
        assert_eq!(names, vec!["three", "one", "TWO"], "order after reorder");
        // "one" was completed; it is now at index 1 after the reorder.
        assert!(cl[1].completed);
        ed.apply(Command::RemoveChecklistItem {
            card_id: id.clone(),
            item_idx: 0,
        })
        .unwrap();
        ed.reload().unwrap();
        let names: Vec<&str> = ed.board().cards[&id]
            .checklist
            .iter()
            .map(|i| i.text.as_str())
            .collect();
        assert_eq!(names, vec!["one", "TWO"]);
    });
}

#[test]
fn toggle_label_assignment_persists_across_reload() {
    with_temp_dir(|| {
        let (mut ed, _, c) = editor_with_cards(&["task"]);
        let id = c[0].clone();
        ed.apply(Command::DefineLabel {
            name: "urgent".into(),
            color: LabelColor::Red,
        })
        .unwrap();
        let lbl = ed.board().meta.labels[0].id.clone();
        ed.apply(Command::ToggleLabel {
            card_id: id.clone(),
            label_id: lbl.clone(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().cards[&id].label_ids, vec![lbl.clone()]);
        ed.apply(Command::ToggleLabel {
            card_id: id.clone(),
            label_id: lbl.clone(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert!(ed.board().cards[&id].label_ids.is_empty());
    });
}

#[test]
fn delete_label_prunes_from_card_on_next_save() {
    with_temp_dir(|| {
        let (mut ed, _, c) = editor_with_cards(&["task"]);
        let id = c[0].clone();
        ed.apply(Command::DefineLabel {
            name: "temp".into(),
            color: LabelColor::Green,
        })
        .unwrap();
        let lbl = ed.board().meta.labels[0].id.clone();
        ed.apply(Command::ToggleLabel {
            card_id: id.clone(),
            label_id: lbl.clone(),
        })
        .unwrap();
        ed.apply(Command::DeleteLabel {
            label_id: lbl.clone(),
        })
        .unwrap();
        // Lazy prune: the dead id is shed on the card's next save.
        ed.apply(Command::EditCardTitle {
            card_id: id.clone(),
            title: "touched".into(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert!(ed.board().meta.labels.is_empty());
        assert!(
            ed.board().cards[&id].label_ids.is_empty(),
            "dead label id pruned on save"
        );
    });
}

#[test]
fn label_meta_commands_persist_across_reload() {
    with_temp_dir(|| {
        let (mut ed, _, _) = editor_with_cards(&["task"]);
        ed.apply(Command::DefineLabel {
            name: "a".into(),
            color: LabelColor::Red,
        })
        .unwrap();
        ed.apply(Command::DefineLabel {
            name: "b".into(),
            color: LabelColor::Green,
        })
        .unwrap();
        let a = ed.board().meta.labels[0].id.clone();
        ed.apply(Command::RenameLabel {
            label_id: a.clone(),
            name: "alpha".into(),
        })
        .unwrap();
        ed.apply(Command::SetLabelColor {
            label_id: a.clone(),
            color: LabelColor::Blue,
        })
        .unwrap();
        ed.apply(Command::ReorderLabels { from: 0, to: 1 }).unwrap();
        ed.reload().unwrap();
        // After reorder, "alpha" (the renamed/recolored one) is last.
        let labels = &ed.board().meta.labels;
        assert_eq!(labels.len(), 2);
        assert_eq!(labels[1].name, "alpha");
        assert_eq!(labels[1].color, LabelColor::Blue);
        assert_eq!(labels[0].name, "b");
    });
}

#[test]
fn renaming_a_label_to_an_existing_name_merges_them() {
    with_temp_dir(|| {
        let (mut ed, _, ids) = editor_with_cards(&["both", "only-b", "only-a"]);
        for (n, c) in [("a", LabelColor::Red), ("b", LabelColor::Green)] {
            ed.apply(Command::DefineLabel {
                name: n.into(),
                color: c,
            })
            .unwrap();
        }
        let a = ed.board().meta.labels[0].id.clone();
        let b = ed.board().meta.labels[1].id.clone();
        let toggle = |ed: &mut BoardEditor, i: usize, l: &_| {
            ed.apply(Command::ToggleLabel {
                card_id: ids[i].clone(),
                label_id: Clone::clone(l),
            })
            .unwrap()
        };
        toggle(&mut ed, 0, &a);
        toggle(&mut ed, 0, &b);
        toggle(&mut ed, 1, &b);
        toggle(&mut ed, 2, &a);
        ed.apply(Command::RenameLabel {
            label_id: b.clone(),
            name: "a".into(),
        })
        .unwrap();
        ed.reload().unwrap();
        let labels = &ed.board().meta.labels;
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].id, a);
        for id in &ids {
            assert_eq!(ed.board().cards[id].label_ids, vec![a.clone()]);
        }
        let last = ed.board().cards[&ids[1]].history.last().unwrap();
        assert_eq!(last.action, "Merged label 'b' into 'a'");
    });
}

#[test]
fn list_commands_persist_across_reload() {
    with_temp_dir(|| {
        let (mut ed, lid, _) = editor_with_cards(&["task"]);
        ed.apply(Command::AddList {
            name: "Second".into(),
        })
        .unwrap();
        ed.apply(Command::RenameList {
            list_id: lid.clone(),
            name: "First".into(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().lists.len(), 2);
        assert_eq!(ed.board().lists[0].name, "First");
        assert_eq!(ed.board().lists[1].name, "Second");

        // Reorder: move "First" right (down the meta order).
        ed.apply(Command::MoveList {
            list_id: lid.clone(),
            direction: MoveDir::Right,
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().lists[0].name, "Second");
        assert_eq!(ed.board().lists[1].name, "First");
    });
}

#[test]
fn archive_then_restore_list_persists_across_reload() {
    with_temp_dir(|| {
        let (mut ed, lid, _) = editor_with_cards(&["task"]);
        ed.apply(Command::AddList {
            name: "Keep".into(),
        })
        .unwrap();
        ed.apply(Command::ArchiveList {
            list_id: lid.clone(),
        })
        .unwrap();
        ed.reload().unwrap();
        // Active view excludes the archived list.
        assert_eq!(ed.board().lists.len(), 1);
        assert_eq!(ed.board().lists[0].name, "Keep");

        ed.apply(Command::RestoreList {
            list_id: lid.clone(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().lists.len(), 2);
        assert!(ed.board().lists.iter().any(|l| l.id == lid));
    });
}

#[test]
fn board_commands_persist_across_reload() {
    with_temp_dir(|| {
        let (mut ed, _, _) = editor_with_cards(&["task"]);
        let bid = ed.board().meta.id.clone();
        ed.apply(Command::RenameBoard {
            name: "Renamed Board".into(),
        })
        .unwrap();
        ed.apply(Command::SetAccentColor {
            color: LabelColor::Blue,
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().meta.name, "Renamed Board");
        assert_eq!(ed.board().meta.accent_color, LabelColor::Blue);

        ed.apply(Command::ArchiveBoard {
            board_id: bid.clone(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert!(ed.board().meta.archived);
        ed.apply(Command::RestoreBoard {
            board_id: bid.clone(),
        })
        .unwrap();
        ed.reload().unwrap();
        assert!(!ed.board().meta.archived);
    });
}

#[test]
fn description_cursor_is_stored_with_the_save_and_left_alone_by_cli_edits() {
    with_temp_dir(|| {
        let (mut ed, _, c) = editor_with_cards(&["t"]);
        let id = c[0].clone();
        ed.apply(Command::EditCardDescription {
            card_id: id.clone(),
            body: "a\nb".into(),
            cursor: Some((1, 1)),
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().cards[&id].description_cursor, Some((1, 1)));
        ed.apply(Command::EditCardDescription {
            card_id: id.clone(),
            body: "a\nb".into(),
            cursor: Some((0, 0)),
        })
        .unwrap();
        assert_eq!(ed.board().cards[&id].description_cursor, Some((0, 0)));
        // No cursor (CLI): the stored one stays, whatever the new text.
        ed.apply(Command::EditCardDescription {
            card_id: id.clone(),
            body: "other".into(),
            cursor: None,
        })
        .unwrap();
        ed.reload().unwrap();
        assert_eq!(ed.board().cards[&id].description_cursor, Some((0, 0)));
    });
}

#[test]
fn deleting_the_filtered_label_clears_the_filter() {
    with_temp_dir(|| {
        let (mut ed, _, _) = editor_with_cards(&["task"]);
        for name in ["keep", "gone"] {
            ed.apply(Command::DefineLabel {
                name: name.into(),
                color: LabelColor::Green,
            })
            .unwrap();
        }
        let keep = ed.board().meta.labels[0].id.clone();
        let gone = ed.board().meta.labels[1].id.clone();

        // Deleting another label leaves the filter alone.
        ed.set_label_filter(Some(keep.clone()));
        ed.apply(Command::DeleteLabel {
            label_id: gone.clone(),
        })
        .unwrap();
        assert_eq!(ed.board().label_filter, Some(keep.clone()));

        ed.apply(Command::DeleteLabel { label_id: keep }).unwrap();
        assert!(ed.board().label_filter.is_none());
    });
}

#[test]
fn reload_drops_a_filter_whose_label_vanished() {
    with_temp_dir(|| {
        let (mut ed, _, _) = editor_with_cards(&["task"]);
        ed.apply(Command::DefineLabel {
            name: "x".into(),
            color: LabelColor::Green,
        })
        .unwrap();
        let id = ed.board().meta.labels[0].id.clone();
        ed.set_label_filter(Some(id));
        // Simulate a deletion on disk by another process.
        let mut meta = ed.board().meta.clone();
        meta.labels.clear();
        crate::storage::board_store::save_board(&meta).unwrap();
        ed.reload().unwrap();
        assert!(ed.board().label_filter.is_none());
    });
}

/// Titles and checklist items never hold a tab (`crate::tabs`, ADR-0030):
/// every command that sets them expands it, and so does loading.
#[test]
fn commands_store_titles_and_checklist_items_with_tabs_expanded() {
    with_temp_dir(|| {
        let (mut ed, lid, ids) = editor_with_cards(&["t"]);
        let id = ids[0].clone();
        ed.apply(Command::AddCard {
            list_id: lid,
            title: "new\tcard".into(),
        })
        .unwrap();
        let added = ed.last_added_card_id().cloned().unwrap();
        ed.apply(Command::EditCardTitle {
            card_id: id.clone(),
            title: "ab\tc".into(),
        })
        .unwrap();
        ed.apply(Command::AddChecklistItem {
            card_id: id.clone(),
            text: "x\ty".into(),
        })
        .unwrap();
        ed.apply(Command::AddChecklistItem {
            card_id: id.clone(),
            text: "z".into(),
        })
        .unwrap();
        ed.apply(Command::EditChecklistItem {
            card_id: id.clone(),
            item_idx: 1,
            text: "日\tz".into(),
        })
        .unwrap();
        for _ in 0..2 {
            let card = &ed.board().cards[&id];
            assert_eq!(ed.board().cards[&added].title, "new card");
            assert_eq!(card.title, "ab  c");
            assert_eq!(card.checklist[0].text, "x   y");
            assert_eq!(card.checklist[1].text, "日  z");
            let history = format!("{:?}", card.history);
            assert!(!history.contains('\t'), "{history}");
            ed.reload().unwrap();
        }

        // Renaming to the same text with a tab is no change: no history entry.
        let before = ed.board().cards[&id].history.len();
        ed.apply(Command::EditCardTitle {
            card_id: id.clone(),
            title: "ab\tc".into(),
        })
        .unwrap();
        assert_eq!(ed.board().cards[&id].history.len(), before);
    });
}

/// Board, list and label names never hold a tab either: every command that
/// sets one expands it (`crate::tabs`).
#[test]
fn commands_store_board_list_and_label_names_with_tabs_expanded() {
    with_temp_dir(|| {
        let (mut ed, lid, _) = editor_with_cards(&["t"]);
        ed.apply(Command::RenameBoard {
            name: "Pro\tj".into(),
        })
        .unwrap();
        ed.apply(Command::RenameList {
            list_id: lid.clone(),
            name: "To\tDo".into(),
        })
        .unwrap();
        ed.apply(Command::AddList {
            name: "Do\tne".into(),
        })
        .unwrap();
        ed.apply(Command::DefineLabel {
            name: "a\tb".into(),
            color: crate::model::label::LabelColor::Red,
        })
        .unwrap();
        ed.apply(Command::DefineLabel {
            name: "c".into(),
            color: crate::model::label::LabelColor::Red,
        })
        .unwrap();
        let c = ed.board().meta.labels[1].id.clone();
        ed.apply(Command::RenameLabel {
            label_id: c.clone(),
            name: "日\tc".into(),
        })
        .unwrap();
        for _ in 0..2 {
            let b = ed.board();
            assert_eq!(b.meta.name, "Pro j");
            assert_eq!(b.meta.lists[0].name, "To  Do");
            assert_eq!(b.lists[0].name, "To  Do");
            assert_eq!(b.meta.lists[1].name, "Do  ne");
            assert_eq!(b.meta.labels[0].name, "a   b");
            assert_eq!(b.meta.labels[1].name, "日  c");
            ed.reload().unwrap();
        }

        // Renaming onto an existing name typed with a tab merges, as with spaces.
        ed.apply(Command::RenameLabel {
            label_id: c,
            name: "a\tb".into(),
        })
        .unwrap();
        let names: Vec<&str> = ed
            .board()
            .meta
            .labels
            .iter()
            .map(|l| l.name.as_str())
            .collect();
        assert_eq!(names, ["a   b"]);
    });
}

#[test]
fn deleting_an_archived_list_deletes_its_cards() {
    with_temp_dir(|| {
        let (mut ed, lid, ids) = editor_with_cards(&["a", "b"]);
        ed.apply(Command::ArchiveList {
            list_id: lid.clone(),
        })
        .unwrap();
        ed.delete_archived_list(&lid).unwrap();
        let board_id = ed.board().meta.id.clone();
        assert!(
            ids.iter()
                .all(|id| !paths::card_path(&board_id, id).exists())
        );
        let reloaded = BoardEditor::load(&board_id).unwrap();
        assert!(reloaded.board().meta.lists.iter().all(|l| l.id != lid));
        assert!(reloaded.board().cards.is_empty());
    });
}

/// The card leaves its list's derived membership too, as a reload has it.
#[test]
fn deleting_an_archived_card_drops_it_from_its_list() {
    with_temp_dir(|| {
        let (mut ed, _, ids) = editor_with_cards(&["keep", "gone"]);
        ed.apply(Command::ArchiveCard {
            card_id: ids[1].clone(),
        })
        .unwrap();
        ed.delete_archived_card(&ids[1]).unwrap();
        assert_eq!(ed.board().lists[0].card_ids, [ids[0].clone()]);
        let reloaded = BoardEditor::load(&ed.board().meta.id).unwrap();
        assert_eq!(
            reloaded.board().lists[0].card_ids,
            ed.board().lists[0].card_ids
        );
    });
}

/// The hard delete is for archived lists only; it finds their cards itself.
#[test]
fn an_active_list_is_not_deleted() {
    with_temp_dir(|| {
        let (mut ed, lid, ids) = editor_with_cards(&["a"]);
        let err = ed.delete_archived_list(&lid).unwrap_err();
        assert!(matches!(err, BoardEditorError::NotFound { .. }), "{err}");
        let board_id = ed.board().meta.id.clone();
        assert!(paths::card_path(&board_id, &ids[0]).exists());
        assert_eq!(ed.board().lists.len(), 1);
    });
}

#[test]
fn a_card_file_that_cannot_be_deleted_keeps_its_archived_list() {
    with_temp_dir(|| {
        let (mut ed, lid, ids) = editor_with_cards(&["gone", "stuck"]);
        ed.apply(Command::ArchiveList {
            list_id: lid.clone(),
        })
        .unwrap();
        let board_id = ed.board().meta.id.clone();
        // A directory in the card file's place: removing it as a file fails,
        // even as root.
        let stuck = paths::card_path(&board_id, &ids[1]);
        std::fs::remove_file(&stuck).unwrap();
        std::fs::create_dir(&stuck).unwrap();

        assert!(ed.delete_archived_list(&lid).is_err());
        let meta = board_store::load_board(&board_id).unwrap();
        let list = meta.lists.iter().find(|l| l.id == lid);
        assert!(list.is_some_and(|l| l.archived), "the list stays archived");
        assert!(!paths::card_path(&board_id, &ids[0]).exists());
    });
}
