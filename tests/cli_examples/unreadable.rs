//! Unreadable and damaged data: every CLI command fails with one `Error:`
//! line and exit code 1 (from `main`, the single exit point), writes nothing,
//! and `TCT_SKIP_CORRUPT=1` loads the rest. Repairable references are
//! repaired the way the TUI repairs them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::*;

/// Board `Proj` (list `Todo`, card `Card`, label `bug`) and board `Other`.
fn setup() -> TempDir {
    let tmp = TempDir::new().unwrap();
    ok(&tmp, &["boards", "--create", "Proj"]);
    ok(&tmp, &["boards", "--create", "Other"]);
    ok(&tmp, &["lists", "Proj", "--create", "Todo"]);
    ok(&tmp, &["cards", "Proj", "--create", "Todo", "Card"]);
    ok(&tmp, &["labels", "Proj", "--create", "bug"]);
    tmp
}

/// The directory of the board named `name`.
fn board_dir(tmp: &TempDir, name: &str) -> PathBuf {
    std::fs::read_dir(tmp.path().join("boards"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|dir| {
            let json = std::fs::read_to_string(dir.join("board.json")).unwrap();
            serde_json::from_str::<serde_json::Value>(&json).unwrap()["name"] == name
        })
        .unwrap_or_else(|| panic!("no board named {name}"))
}

/// Every file under `dir` with its content.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else {
                files.insert(path.clone(), std::fs::read(&path).unwrap());
            }
        }
    }
    files
}

/// Run `args`, expecting exit code 1 with exactly one `Error:` line that
/// starts stderr; returns (stdout, stderr).
fn fails_once(tmp: &TempDir, args: &[&str]) -> (String, String) {
    let out = tct(tmp, args);
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert_eq!(out.status.code(), Some(1), "tct {args:?}: {stderr}");
    assert!(stderr.starts_with("Error: "), "tct {args:?}: {stderr}");
    assert_eq!(
        stderr.matches("Error:").count(),
        1,
        "tct {args:?}: {stderr}"
    );
    (stdout, stderr)
}

/// A corrupt card file fails every command that reads the board's cards —
/// before printing anything of that board, and without writing anything.
#[test]
fn corrupt_card_fails_with_one_error_line_and_writes_nothing() {
    let tmp = setup();
    std::fs::write(board_dir(&tmp, "Proj").join("card-deadbeef.json"), "{bad").unwrap();
    let before = snapshot(tmp.path());

    let commands: &[(&[&str], &str)] = &[
        (&["cards", "Proj"], ""),
        (&["cards", "Proj", "--archived"], ""),
        (&["cards", "Proj", "--show", "Card"], ""),
        (&["cards", "Proj", "--list", "Todo"], ""),
        (&["cards", "Proj", "--create", "Todo", "New"], ""),
        (&["cards", "Proj", "--edit", "Card", "--title", "X"], ""),
        (&["cards", "Proj", "--archive", "Card"], ""),
        (&["cards", "Proj", "--restore", "Card"], ""),
        (&["cards", "Proj", "--delete", "Card"], ""),
        (&["cards", "Proj", "--export", "Card"], ""),
        (&["lists", "Proj"], ""),
        (&["lists", "Proj", "--archived"], ""),
        (&["lists", "Proj", "--create", "New"], ""),
        (&["lists", "Proj", "--rename", "Todo", "New"], ""),
        (&["lists", "Proj", "--archive", "Todo"], ""),
        (&["checklist", "Proj", "Card"], ""),
        (&["checklist", "Proj", "Card", "--add", "item"], ""),
        (&["labels", "Proj", "--create", "feature"], ""),
        (&["labels", "Proj", "--delete", "bug"], ""),
        (&["labels", "Proj", "--assign", "Card", "bug"], ""),
        // Listings print their header before reaching the corrupt board.
        (&["boards"], "Active boards (2):\n"),
        (
            &["search", "Card"],
            "Searching 2 boards for \"Card\" (substring):\n",
        ),
    ];
    for (args, stdout) in commands {
        let (out, err) = fails_once(&tmp, args);
        assert_eq!(out, *stdout, "tct {args:?}");
        assert!(
            err.starts_with("Error: corrupt file: ")
                && err.contains("card-deadbeef.json")
                && err.contains("TCT_SKIP_CORRUPT=1"),
            "tct {args:?}: {err}"
        );
    }
    // The TUI opens the board before it takes over the terminal: no escape
    // sequence (alternate screen) reaches stdout, and the cause is shown.
    let (out, err) = fails_once(&tmp, &["--board", "Proj"]);
    assert_eq!(out, "");
    assert!(
        err.starts_with("Error: Could not open board: corrupt file: ")
            && err.contains("card-deadbeef.json"),
        "{err}"
    );
    assert_eq!(snapshot(tmp.path()), before, "a failed command wrote");
}

/// A missing data dir fails the TUI before it takes over the terminal,
/// with the same one-line error as the CLI.
#[test]
fn missing_data_dir_fails_the_tui_on_the_shell() {
    let tmp = TempDir::new().unwrap();
    let missing = tmp.path().join("nope");
    let out = tct_env(
        &tmp,
        &[("TCT_DATA_DIR", missing.to_str().unwrap())],
        &["--no-watch"],
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(out.stdout.is_empty(), "{:?}", out.stdout);
    assert!(
        stderr.starts_with("Error: tct data directory ")
            && stderr.contains("tct init")
            && stderr.matches("Error:").count() == 1,
        "{stderr}"
    );
}

/// What does not read the damaged board's cards still works: its labels
/// (they live in `board.json`), other boards, and lookups that fail first.
#[test]
fn corrupt_card_spares_what_does_not_read_it() {
    let tmp = setup();
    std::fs::write(board_dir(&tmp, "Proj").join("card-deadbeef.json"), "{bad").unwrap();

    let out = ok(&tmp, &["labels", "Proj"]);
    assert!(out.contains("bug"), "{out}");
    let out = ok(&tmp, &["cards", "Other"]);
    assert_eq!(out.lines().count(), 1, "{out}");
    let out = ok(&tmp, &["search", "Card", "--board", "Other"]);
    assert!(out.contains("No cards found."), "{out}");
    let (_, err) = fails_once(&tmp, &["cards", "Nope"]);
    assert!(err.contains("No active board matches 'Nope'"), "{err}");
    let (_, err) = fails_once(&tmp, &["labels", "Proj", "--delete", "nope"]);
    assert!(err.contains("No label matches 'nope'"), "{err}");
}

/// `TCT_SKIP_CORRUPT=1`: one warning per unreadable card, the rest loads,
/// reads and writes alike.
#[test]
fn skip_corrupt_warns_and_loads_the_rest() {
    let tmp = setup();
    let bad = board_dir(&tmp, "Proj").join("card-deadbeef.json");
    std::fs::write(&bad, "{bad").unwrap();
    let skip = [("TCT_SKIP_CORRUPT", "1")];

    for args in [
        &["cards", "Proj"][..],
        &["cards", "Proj", "--create", "Todo", "New"],
        &["boards"],
        &["search", "Card"],
    ] {
        let out = tct_env(&tmp, &skip, args);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "tct {args:?}: {stderr}");
        assert_eq!(
            stderr.matches("tct: skipping ").count(),
            1,
            "tct {args:?}: {stderr}"
        );
        assert!(!stderr.contains("Error:"), "tct {args:?}: {stderr}");
        assert!(!stdout.is_empty(), "tct {args:?}");
    }
    let out = ok(&tmp, &["cards", "Other"]);
    assert!(!out.contains("New"), "{out}");
    let out = String::from_utf8_lossy(&tct_env(&tmp, &skip, &["cards", "Proj"]).stdout).to_string();
    assert!(out.contains("Card") && out.contains("New"), "{out}");
    assert_eq!(std::fs::read_to_string(&bad).unwrap(), "{bad");
}

/// A corrupt `board.json` fails every command that lists boards — which is
/// every board command, since boards are found by name in the listing.
#[test]
fn corrupt_board_file_fails_with_one_error_line() {
    let tmp = setup();
    std::fs::write(board_dir(&tmp, "Other").join("board.json"), "[]").unwrap();
    let before = snapshot(tmp.path());

    for args in [
        &["boards"][..],
        &["boards", "--archived"],
        &["cards", "Proj"],
        &["lists", "Proj", "--create", "New"],
        &["labels", "Proj"],
        &["checklist", "Proj", "Card"],
        &["search", "Card"],
    ] {
        let (out, err) = fails_once(&tmp, args);
        assert_eq!(out, "", "tct {args:?}");
        assert!(
            err.starts_with("Error: corrupt file: ") && err.contains("board.json"),
            "tct {args:?}: {err}"
        );
    }
    assert_eq!(snapshot(tmp.path()), before, "a failed command wrote");

    let out = tct_env(&tmp, &[("TCT_SKIP_CORRUPT", "1")], &["cards", "Proj"]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("Card"));
}

/// A card pointing at a missing list or label is repaired on load, as when
/// the TUI opens the board: the CLI shows it in the first list, without the
/// unknown label, and stores the repair.
#[test]
fn dangling_references_are_repaired_on_load() {
    let tmp = setup();
    ok(&tmp, &["lists", "Proj", "--create", "Later"]);
    let card_id = extract_id(&ok(&tmp, &["cards", "Proj", "--list", "Todo"]));
    let card_file = board_dir(&tmp, "Proj").join(format!("card-{card_id}.json"));
    let mut card: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&card_file).unwrap()).unwrap();
    let todo = card["list_id"].clone();
    card["list_id"] = "gone".into();
    card["label_ids"] = serde_json::json!(["nolabel"]);
    std::fs::write(&card_file, card.to_string()).unwrap();

    let out = ok(&tmp, &["cards", "Proj", "--list", "Todo"]);
    assert!(
        out.contains("(1 active card)") && out.contains("Card"),
        "{out}"
    );
    let repaired: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&card_file).unwrap()).unwrap();
    assert_eq!(repaired["list_id"], todo);
    assert_eq!(repaired["label_ids"], serde_json::json!([]));
    // The repaired card is found and changed like any other.
    ok(&tmp, &["labels", "Proj", "--assign", "Card", "bug"]);
    let out = ok(&tmp, &["cards", "Proj", "--show", "Card"]);
    assert!(
        out.contains("List:        Todo") && out.contains("Labels:      bug"),
        "{out}"
    );
}
