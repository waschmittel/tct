use super::*;

// ── Card tests ────────────────────────────────────────────────────────────────

#[test]
fn cards_create_list_show_edit() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "To Do"]);
    ok(&tmp, &["lists", "Proj", "--create", "Done"]);

    let out = ok(&tmp, &["cards", "Proj", "--create", "To Do", "Fix the bug"]);
    assert!(
        out.contains("Created card 'Fix the bug' in list 'To Do' on board 'Proj'"),
        "{out}"
    );

    let out = ok(&tmp, &["cards", "Proj"]);
    assert!(out.contains("Fix the bug"), "{out}");

    let out = ok(&tmp, &["cards", "Proj", "--list", "To Do"]);
    assert!(out.contains("Fix the bug"), "{out}");

    let out = ok(&tmp, &["cards", "Proj", "--show", "Fix"]);
    assert!(out.contains("Card:"), "{out}");
    assert!(out.contains("Fix the bug"), "{out}");

    let out = ok(
        &tmp,
        &[
            "cards",
            "Proj",
            "--edit",
            "Fix",
            "--title",
            "Fix login bug",
            "--due",
            "2099-12-31",
        ],
    );
    assert!(out.contains("Updated card 'Fix login bug'"), "{out}");

    let out = ok(&tmp, &["cards", "Proj", "--show", "Fix"]);
    assert!(out.contains("Fix login bug"), "{out}");
    assert!(out.contains("2099-12-31"), "{out}");
}

#[test]
fn cards_archive_restore_delete() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Tasks"]);
    ok(&tmp, &["cards", "Proj", "--create", "Tasks", "Fix bug"]);

    let out = ok(&tmp, &["cards", "Proj", "--archive", "Fix bug"]);
    assert!(out.contains("Archived card 'Fix bug'"), "{out}");

    let out = ok(&tmp, &["cards", "Proj", "--archived"]);
    assert!(out.contains("Fix bug"), "{out}");

    let out = ok(&tmp, &["cards", "Proj", "--restore", "Fix bug"]);
    assert!(out.contains("Restored card 'Fix bug'"), "{out}");

    ok(&tmp, &["cards", "Proj", "--archive", "Fix bug"]);
    let out = ok(&tmp, &["cards", "Proj", "--delete", "Fix bug"]);
    assert!(out.contains("Permanently deleted card 'Fix bug'"), "{out}");
}

/// Archived cards are listed newest first, and active and archived lookups
/// each see only their own cards.
#[test]
fn archived_cards_order_and_lookups() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Tasks"]);
    for title in ["Old one", "Kept", "New one"] {
        ok(&tmp, &["cards", "Proj", "--create", "Tasks", title]);
    }
    ok(&tmp, &["cards", "Proj", "--archive", "Old"]);
    ok(&tmp, &["cards", "Proj", "--archive", "New"]);

    let out = ok(&tmp, &["cards", "Proj", "--archived"]);
    let titles: Vec<_> = out
        .lines()
        .skip(1)
        .map(|l| l.split("]  ").nth(1).unwrap().split("  (").next().unwrap())
        .collect();
    assert_eq!(titles, ["New one", "Old one"], "{out}");
    assert!(out.contains("(archived cards: 2)"), "{out}");

    let e = fail(&tmp, &["cards", "Proj", "--show", "Old"]);
    assert!(e.contains("No card matches 'Old'"), "{e}");
    let e = fail(&tmp, &["cards", "Proj", "--restore", "Kept"]);
    assert!(e.contains("No archived card matches 'Kept'"), "{e}");
    let e = fail(&tmp, &["cards", "Proj", "--delete", "one"]);
    assert!(e.contains("Multiple archived cards match 'one'"), "{e}");

    ok(&tmp, &["cards", "Proj", "--delete", "New"]);
    ok(&tmp, &["cards", "Proj", "--restore", "Old"]);
    let out = ok(&tmp, &["cards", "Proj", "--archived"]);
    assert!(out.contains("(archived cards: 0)"), "{out}");
    let out = ok(&tmp, &["cards", "Proj"]);
    assert!(
        out.contains("(2 active cards)") && !out.contains("New one"),
        "{out}"
    );
    assert_eq!(card_files(&tmp).len(), 2);
}

#[test]
fn cards_edit_no_fields_errors() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Tasks"]);
    ok(&tmp, &["cards", "Proj", "--create", "Tasks", "My card"]);

    let e = fail(&tmp, &["cards", "Proj", "--edit", "My card"]);
    assert!(
        e.contains("--title") || e.contains("--description") || e.contains("--due"),
        "{e}"
    );
}

// ── Additional gap-filling tests ──────────────────────────────────────────────

#[test]
fn cards_archive_nonexistent_errors() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Tasks"]);

    let e = fail(&tmp, &["cards", "Proj", "--archive", "ghost"]);
    assert!(e.contains("No card matches"), "{e}");
}

#[test]
fn cards_show_nonexistent_errors() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Tasks"]);

    let e = fail(&tmp, &["cards", "Proj", "--show", "ghost"]);
    assert!(e.contains("No card matches"), "{e}");
}

#[test]
fn cards_restore_nonexistent_errors() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);

    let e = fail(&tmp, &["cards", "Proj", "--restore", "ghost"]);
    assert!(e.contains("No archived card"), "{e}");
}

#[test]
fn cards_delete_nonexistent_errors() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);

    let e = fail(&tmp, &["cards", "Proj", "--delete", "ghost"]);
    assert!(e.contains("No archived card"), "{e}");
}

#[test]
fn cards_create_in_nonexistent_list_errors() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    let e = fail(&tmp, &["cards", "Proj", "--create", "ghost", "title"]);
    assert!(e.contains("No list matches"), "{e}");
}

#[test]
fn cards_edit_due_invalid_date_errors() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Tasks"]);
    ok(&tmp, &["cards", "Proj", "--create", "Tasks", "Card"]);

    let e = fail(
        &tmp,
        &["cards", "Proj", "--edit", "Card", "--due", "not-a-date"],
    );
    assert!(e.contains("Invalid date format"), "{e}");
}

#[test]
fn cards_edit_description() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Tasks"]);
    ok(&tmp, &["cards", "Proj", "--create", "Tasks", "Card"]);

    ok(
        &tmp,
        &[
            "cards",
            "Proj",
            "--edit",
            "Card",
            "--description",
            "new desc text",
        ],
    );
    let out = ok(&tmp, &["cards", "Proj", "--show", "Card"]);
    assert!(out.contains("new desc text"), "{out}");
}

#[test]
fn cards_edit_due_clear_via_none() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Tasks"]);
    ok(&tmp, &["cards", "Proj", "--create", "Tasks", "Card"]);

    ok(
        &tmp,
        &["cards", "Proj", "--edit", "Card", "--due", "2099-01-01"],
    );
    let out = ok(&tmp, &["cards", "Proj", "--show", "Card"]);
    assert!(out.contains("2099-01-01"), "{out}");

    ok(&tmp, &["cards", "Proj", "--edit", "Card", "--due", "none"]);
    let out = ok(&tmp, &["cards", "Proj", "--show", "Card"]);
    assert!(!out.contains("2099-01-01"), "{out}");
    assert!(!out.contains("Due:"), "{out}");
}

#[test]
fn cards_show_ambiguous_match_errors() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Tasks"]);
    ok(&tmp, &["cards", "Proj", "--create", "Tasks", "Alpha one"]);
    ok(&tmp, &["cards", "Proj", "--create", "Tasks", "Alpha two"]);

    let e = fail(&tmp, &["cards", "Proj", "--show", "Alpha"]);
    assert!(e.contains("Multiple cards match"), "{e}");
}

/// Tabs in titles and checklist items become spaces up to the next tab stop
/// (every 4 columns), whether they come in through the CLI or a file edited
/// outside tct — the same rule the editor, read view and PDF use (ADR-0030).
#[test]
fn tabs_in_titles_and_checklist_items_become_spaces() {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["lists", "Proj", "--create", "Todo"]);

    let out = ok(&tmp, &["cards", "Proj", "--create", "Todo", "ab\tc"]);
    assert!(out.contains("ab  c"), "{out}");
    let out = ok(
        &tmp,
        &["cards", "Proj", "--edit", "ab  c", "--title", "x\ty"],
    );
    assert!(out.contains("x   y"), "{out}");
    let out = ok(&tmp, &["checklist", "Proj", "x   y", "--add", "日\tz"]);
    assert_eq!(out, "Added checklist item '日  z' to card 'x   y'.\n");
    let out = ok(&tmp, &["checklist", "Proj", "x   y"]);
    assert!(out.contains("[ ] 日  z"), "{out}");
    assert!(!out.contains('\t'), "{out:?}");

    // Nothing tct wrote holds a tab (JSON would escape it as `\t`).
    let files = card_files(&tmp);
    assert!(!files.is_empty());
    for (_, json) in &files {
        assert!(!json.contains("\\t"), "{json}");
    }

    // A file edited outside tct: shown expanded, and reading leaves it as is.
    let (path, json) = &files[0];
    let edited = json.replace("x   y", "x\\ty").replace("日  z", "日\\tz");
    std::fs::write(path, &edited).unwrap();
    let out = ok(&tmp, &["cards", "Proj"]);
    assert!(out.contains("x   y"), "{out}");
    let out = ok(&tmp, &["checklist", "Proj", "x   y"]);
    assert!(out.contains("日  z") && !out.contains('\t'), "{out:?}");
    assert_eq!(std::fs::read_to_string(path).unwrap(), edited);
}

/// Every `card-*.json` under the data dir, with its content.
fn card_files(tmp: &TempDir) -> Vec<(std::path::PathBuf, String)> {
    data_files(tmp, "card-")
}

/// Every file under the data dir whose name starts with `prefix`, with its content.
fn data_files(tmp: &TempDir, prefix: &str) -> Vec<(std::path::PathBuf, String)> {
    let mut files = Vec::new();
    let mut dirs = vec![tmp.path().to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with(prefix)
            {
                let json = std::fs::read_to_string(&path).unwrap();
                files.push((path, json));
            }
        }
    }
    files
}

/// Board, list and label names follow the same rule, and so does everything
/// the CLI shows or matches: lookups and search queries with a tab find the
/// names they expand to, and `--show` prints the description's tabs as spaces.
#[test]
fn tabs_in_names_queries_and_descriptions_are_spaces_in_the_cli() {
    let tmp = TempDir::new().unwrap();
    let out = ok(&tmp, &["boards", "--create", "Pro\tj"]);
    assert!(out.contains("Pro j"), "{out}");
    // Lookups expand the query like the stored name; the echo shows it so.
    let out = ok(&tmp, &["lists", "Pro\tj", "--create", "To\tDo"]);
    assert_eq!(out, "Created list 'To  Do' on board 'Pro j'.\n");
    let out = ok(&tmp, &["lists", "Pro j", "--rename", "To\tDo", "Do\tNow"]);
    assert_eq!(out, "Renamed list 'To  Do' to 'Do  Now'.\n");
    ok(&tmp, &["cards", "Pro j", "--create", "Do  Now", "Card"]);
    let out = ok(&tmp, &["labels", "Pro j", "--create", "日\tbug"]);
    assert_eq!(out, "Created label '日  bug' on board 'Pro j'.\n");
    ok(&tmp, &["labels", "Pro j", "--assign", "Card", "日\tbug"]);
    ok(
        &tmp,
        &[
            "cards",
            "Pro j",
            "--edit",
            "Card",
            "--description",
            "a\tb\n\tc",
        ],
    );

    for out in [
        ok(&tmp, &["boards"]),
        ok(&tmp, &["lists", "Pro j"]),
        ok(&tmp, &["labels", "Pro j"]),
        ok(&tmp, &["cards", "Pro j"]),
        ok(&tmp, &["cards", "Pro j", "--show", "Card"]),
    ] {
        assert!(!out.contains('\t'), "{out:?}");
    }
    let show = ok(&tmp, &["cards", "Pro j", "--show", "Card"]);
    assert!(
        show.contains("Do  Now") && show.contains("日  bug"),
        "{show}"
    );
    assert!(show.contains("  a   b\n      c"), "{show:?}");

    // Search matches the text as shown, with the query's tabs expanded.
    for query in [
        &["search", "a\tb"][..],
        &["search", "a   b"],
        &["search", "a {3}b", "--regex"],
    ] {
        let out = ok(&tmp, query);
        assert!(out.contains("Found 1 card"), "{query:?}: {out}");
    }
    let out = ok(
        &tmp,
        &["search", "Card", "--board", "Pro\tj", "--list", "Do\tNow"],
    );
    assert!(out.contains("Found 1 card"), "{out}");

    // No board file holds a tab (JSON would escape it as `\t`); a hand-edited
    // one is shown expanded and left as is.
    let board_json = data_files(&tmp, "board.json");
    let (path, json) = &board_json[0];
    assert!(!json.contains("\\t"), "{json}");
    let edited = json.replace("Do  Now", "Do\\tNow");
    std::fs::write(path, &edited).unwrap();
    let out = ok(&tmp, &["lists", "Pro j"]);
    assert!(out.contains("Do  Now") && !out.contains('\t'), "{out:?}");
    assert_eq!(std::fs::read_to_string(path).unwrap(), edited);
}
