//! Every path under the data directory is built here, and every id-bearing
//! component takes a [`BoardId`] or [`CardId`] rather than a `&str`. Ids come
//! from JSON the process does not control, so this signature is the guarantee
//! that a board or card file cannot be made to resolve outside the data
//! directory — the charset that would be needed (`/`, `..`) cannot exist in an
//! id.

use std::path::{Path, PathBuf};

use crate::model::id::{BoardId, CardId};

/// The data directory: `TCT_DATA_DIR`, else the nearest `.tct` walking up from
/// the cwd, else `~/.tct`.
///
/// The discovered `.tct` must be a real directory. `TCT_DATA_DIR` and `~/.tct`
/// are the user's own say-so about where their data lives and may well be
/// symlinks into cloud storage, but a discovered `.tct` is repository content —
/// a checked-out `.tct -> /etc` would otherwise silently make `/etc` the data
/// directory. One owned by another user is still found, but refused by
/// [`foreign_owner`] rather than skipped, so tct never silently falls back to
/// a different data directory.
pub fn base_dir() -> PathBuf {
    resolve().0
}

/// True when [`base_dir`] is the `~/.tct` fallback — neither `TCT_DATA_DIR`
/// nor a discovered `.tct` chose it. Only that one may be created implicitly;
/// any other missing directory needs `tct init`.
pub fn is_home_fallback() -> bool {
    resolve().1
}

/// The owner's uid when [`base_dir`] is a discovered `.tct` that belongs to
/// another user (Unix). Discovery walks up through shared directories like
/// `/tmp`, where another user could have planted a `.tct` to be adopted —
/// `board_store::open_data_dir` refuses it, as git refuses a repository owned
/// by someone else. `TCT_DATA_DIR` overrides: it is the user's explicit choice.
pub fn foreign_owner() -> Option<u32> {
    if std::env::var_os("TCT_DATA_DIR").is_some() {
        return None;
    }
    let (dir, home) = resolve();
    if home {
        return None;
    }
    let meta = std::fs::symlink_metadata(dir).ok()?;
    #[cfg(unix)]
    return owner_other_than(&meta, rustix::process::geteuid().as_raw());
    #[cfg(not(unix))]
    return None;
}

#[cfg(unix)]
fn owner_other_than(meta: &std::fs::Metadata, me: u32) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    (meta.uid() != me).then_some(meta.uid())
}

/// The data directory and whether it is the `~/.tct` fallback.
fn resolve() -> (PathBuf, bool) {
    let resolved = resolve_unchecked();
    #[cfg(test)]
    forbid_real_data_dir(&resolved.0);
    resolved
}

/// Unit tests must never read or write a real data dir (the project's own
/// `.tct`, found by walking up from the cwd, or `~/.tct`): anything outside
/// the system temp dir panics. Use `test_support::with_temp_dir`.
#[cfg(test)]
fn forbid_real_data_dir(dir: &Path) {
    // `dir` may not exist yet: resolve its deepest existing ancestor (macOS
    // /var → /private/var) and put the rest back.
    let mut rest = PathBuf::new();
    let mut base = dir;
    let mut real = loop {
        if let Ok(p) = base.canonicalize() {
            break p;
        }
        match (base.parent(), base.file_name()) {
            (Some(parent), Some(name)) => {
                rest = Path::new(name).join(&rest);
                base = parent;
            }
            _ => break dir.to_path_buf(),
        }
    };
    real.push(rest);
    let tmp = std::env::temp_dir().canonicalize().unwrap_or_default();
    assert!(
        real.starts_with(&tmp),
        "a unit test touched the real data dir {}: wrap it in with_temp_dir",
        dir.display()
    );
}

fn resolve_unchecked() -> (PathBuf, bool) {
    if let Ok(dir) = std::env::var("TCT_DATA_DIR") {
        return (PathBuf::from(dir), false);
    }
    if let Ok(cwd) = std::env::current_dir()
        && let Some(found) = cwd
            .ancestors()
            .map(|dir| dir.join(".tct"))
            .find(|candidate| is_real_dir(candidate))
    {
        return (found, false);
    }
    let home = dirs::home_dir()
        .expect("Cannot determine home directory")
        .join(".tct");
    (home, true)
}

/// A directory that is not a symlink (`symlink_metadata` does not follow).
fn is_real_dir(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir())
}

/// Home-shortened display form of [`base_dir`], e.g. `~/.tct`.
// Test builds pin the display in `app::data_dir_display`, so only the
// non-test binary calls this.
#[cfg_attr(test, allow(dead_code))]
pub fn display_base_dir() -> String {
    shorten_home(&base_dir(), dirs::home_dir().as_deref())
}

fn shorten_home(dir: &Path, home: Option<&Path>) -> String {
    if let Some(home) = home
        && let Ok(rest) = dir.strip_prefix(home)
    {
        return format!("~/{}", rest.display());
    }
    dir.display().to_string()
}

pub fn boards_dir() -> PathBuf {
    base_dir().join("boards")
}

pub fn version_path() -> PathBuf {
    base_dir().join(".version")
}

/// The empty id is legal as a Card's "unassigned" `list_id`, but it is not a
/// directory name — joining it yields the boards directory itself, which would
/// make `delete_board` a recursive delete of every board. No board or card id
/// can be empty (both come from a real path component), so this only guards
/// against a future caller inventing one.
pub fn board_dir(board_id: &BoardId) -> PathBuf {
    debug_assert!(
        !board_id.is_empty(),
        "the empty id does not name a board directory"
    );
    boards_dir().join(board_id.as_str())
}

pub fn board_meta_path(board_id: &BoardId) -> PathBuf {
    board_dir(board_id).join("board.json")
}

const CARD_FILE_PREFIX: &str = "card-";
const CARD_FILE_SUFFIX: &str = ".json";

pub fn card_path(board_id: &BoardId, card_id: &CardId) -> PathBuf {
    board_dir(board_id).join(format!("{CARD_FILE_PREFIX}{card_id}{CARD_FILE_SUFFIX}"))
}

/// The Card id a `card-<id>.json` file name carries. `None` for any other
/// name, including one whose id part is not a valid [`CardId`] — such a file
/// was not written by tct and is not a Card.
pub fn card_id_from_file_name(name: &str) -> Option<CardId> {
    let id = name
        .strip_prefix(CARD_FILE_PREFIX)?
        .strip_suffix(CARD_FILE_SUFFIX)?;
    CardId::parse(id).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::with_temp_dir;

    #[test]
    fn base_dir_uses_env_override() {
        with_temp_dir(|| {
            let expected = std::env::var("TCT_DATA_DIR").unwrap();
            assert_eq!(base_dir(), PathBuf::from(expected));
        });
    }

    /// Run `f` with the cwd at `dir` and `TCT_DATA_DIR` unset, as discovery
    /// sees a shell started there; both are restored afterwards.
    #[cfg(unix)]
    fn in_cwd_without_data_dir_env<R>(dir: &Path, f: impl FnOnce() -> R) -> R {
        let restore = std::env::current_dir().unwrap();
        let data_dir = std::env::var("TCT_DATA_DIR").ok();
        // SAFETY: tests run single-threaded (`--test-threads=1`).
        unsafe { std::env::remove_var("TCT_DATA_DIR") };
        std::env::set_current_dir(dir).unwrap();

        let result = f();

        std::env::set_current_dir(restore).unwrap();
        if let Some(dir) = data_dir {
            unsafe { std::env::set_var("TCT_DATA_DIR", dir) };
        }
        result
    }

    #[test]
    fn shorten_home_replaces_only_a_home_prefix() {
        let home = Path::new("/home/me");
        assert_eq!(
            shorten_home(Path::new("/home/me/.tct"), Some(home)),
            "~/.tct"
        );
        assert_eq!(
            shorten_home(Path::new("/srv/data"), Some(home)),
            "/srv/data"
        );
        assert_eq!(
            shorten_home(Path::new("/home/me/.tct"), None),
            "/home/me/.tct"
        );
    }

    #[test]
    fn boards_dir_under_base() {
        with_temp_dir(|| {
            assert_eq!(boards_dir(), base_dir().join("boards"));
        });
    }

    #[test]
    fn version_path_under_base() {
        with_temp_dir(|| {
            assert_eq!(version_path(), base_dir().join(".version"));
        });
    }

    #[test]
    fn board_dir_uses_board_id() {
        with_temp_dir(|| {
            assert_eq!(board_dir(&"abc123".into()), boards_dir().join("abc123"));
        });
    }

    #[test]
    fn card_path_format() {
        with_temp_dir(|| {
            let p = card_path(&"brd1".into(), &"crd1".into());
            assert!(p.ends_with("card-crd1.json"));
        });
    }

    #[test]
    fn card_id_from_file_name_reads_back_card_path() {
        with_temp_dir(|| {
            let id: CardId = "crd1".into();
            let path = card_path(&"brd1".into(), &id);
            let name = path.file_name().unwrap().to_str().unwrap();
            assert_eq!(card_id_from_file_name(name), Some(id));
        });
        for not_a_card in [
            "board.json",
            "card-.DS_Store.json",
            "card-not an id.json",
            "card-x.json.tmp",
            "xcard-x.json",
        ] {
            assert_eq!(card_id_from_file_name(not_a_card), None, "{not_a_card}");
        }
    }

    #[test]
    fn board_meta_path_format() {
        with_temp_dir(|| {
            assert!(board_meta_path(&"brd1".into()).ends_with("board.json"));
        });
    }

    /// Both builders interpolate an id into a path, so an id able to carry a
    /// path separator would add components and escape. No id the id types
    /// admit can — including the awkward ones.
    #[test]
    fn no_constructible_id_adds_a_path_component() {
        with_temp_dir(|| {
            let board: BoardId = "brd1".into();
            for edge in ["-", "_", "a", &"z".repeat(crate::model::id::MAX_LEN)] {
                let card = CardId::parse(edge).unwrap();
                let board_edge = BoardId::parse(edge).unwrap();
                assert_eq!(board_dir(&board_edge).parent().unwrap(), boards_dir());
                assert_eq!(
                    card_path(&board, &card).parent().unwrap(),
                    board_dir(&board)
                );
            }
        });
    }

    /// A repository can carry symlinks, so a checked-out `.tct -> /etc` would
    /// otherwise make `/etc` the data directory.
    #[cfg(unix)]
    #[test]
    fn a_symlinked_tct_is_not_adopted_by_discovery() {
        let outside = tempfile::tempdir().unwrap();
        let repo = tempfile::tempdir().unwrap();
        // `current_dir` reports the resolved path (on macOS /var → /private/var),
        // so compare against the same form or the assertion holds vacuously.
        let repo_path = std::fs::canonicalize(repo.path()).unwrap();
        std::os::unix::fs::symlink(outside.path(), repo_path.join(".tct")).unwrap();

        // Unchecked: this only inspects which path discovery picks.
        let adopted = in_cwd_without_data_dir_env(&repo_path, || resolve_unchecked().0);

        assert!(
            !adopted.starts_with(&repo_path),
            "adopted the repo's symlinked .tct: {adopted:?}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn owner_other_than_flags_only_someone_elses_dir() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let tmp = tempfile::tempdir().unwrap();
        // Mode does not matter, world-writable included (ADR-0026).
        std::fs::set_permissions(tmp.path(), std::fs::Permissions::from_mode(0o777)).unwrap();
        let meta = std::fs::symlink_metadata(tmp.path()).unwrap();
        let me = rustix::process::geteuid().as_raw();
        assert_eq!(meta.uid(), me);
        assert_eq!(owner_other_than(&meta, me), None);
        assert_eq!(owner_other_than(&meta, me + 1), Some(me));
    }

    /// Discovery adopts the nearest real `.tct` whoever owns it — the owner
    /// check refuses it later instead of silently walking on to another one.
    #[cfg(unix)]
    #[test]
    fn discovery_adopts_own_tct_and_does_not_flag_it() {
        let repo = tempfile::tempdir().unwrap();
        let repo_path = std::fs::canonicalize(repo.path()).unwrap();
        std::fs::create_dir_all(repo_path.join(".tct")).unwrap();
        std::fs::create_dir_all(repo_path.join("sub/dir")).unwrap();

        let (adopted, foreign) = in_cwd_without_data_dir_env(&repo_path.join("sub/dir"), || {
            (resolve_unchecked(), foreign_owner())
        });

        assert_eq!(adopted, (repo_path.join(".tct"), false));
        assert_eq!(foreign, None);
    }

    /// The empty id is the one the id types admit that is not a path component:
    /// it names the boards directory rather than a board inside it.
    #[test]
    fn the_empty_id_does_not_name_a_board_directory() {
        with_temp_dir(|| {
            let empty = BoardId::default();
            assert_eq!(
                boards_dir().join(empty.as_str()).parent().unwrap(),
                base_dir()
            );
        });
    }
}
