//! Shared helpers for unit tests across the crate.
//!
//! Only compiled in `cfg(test)` builds — never linked into release binaries.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::model::board::{BoardMeta, ListMeta};
use crate::model::card::Card;
use crate::model::id::{BoardId, ListId};
use crate::storage::{board_store, card_store};

/// Set `TCT_DATA_DIR` to a fresh `TempDir` for the duration of `f`.
///
/// The temp dir is cleaned up and the env var unset when `f` returns — or
/// panics, so a failing test cannot leave later ones pointing at a deleted
/// dir. Because `TCT_DATA_DIR` is process-global, tests using this helper
/// must run single-threaded (`--test-threads=1`, already required by the
/// project).
pub fn with_temp_dir<F: FnOnce()>(f: F) {
    let dir = tempfile::tempdir().unwrap();
    // SAFETY: tests are single-threaded; env mutation only races with
    // other tests we control.
    unsafe { env::set_var("TCT_DATA_DIR", dir.path()) };
    let _unset = UnsetDataDirOnDrop;
    board_store::open_data_dir().unwrap();
    f();
}

struct UnsetDataDirOnDrop;

impl Drop for UnsetDataDirOnDrop {
    fn drop(&mut self) {
        // SAFETY: as in `with_temp_dir`.
        unsafe { env::remove_var("TCT_DATA_DIR") };
    }
}

/// A path tct can neither read nor write through, from [`block`].
#[must_use = "lift() puts the original back"]
pub struct Blocked {
    path: PathBuf,
    aside: PathBuf,
}

/// Put a directory in a file's place or a file in a directory's, which
/// fails reads and writes of `path` even as root (unlike permissions). The
/// original waits next to it under a name that is no valid id.
pub fn block(path: &Path) -> Blocked {
    let aside = path.with_extension("aside");
    fs::rename(path, &aside).unwrap();
    if aside.is_dir() {
        fs::write(path, "").unwrap();
    } else {
        fs::create_dir(path).unwrap();
    }
    Blocked {
        path: path.to_path_buf(),
        aside,
    }
}

impl Blocked {
    pub fn lift(self) {
        if self.path.is_dir() {
            fs::remove_dir(&self.path).unwrap();
        } else {
            fs::remove_file(&self.path).unwrap();
        }
        fs::rename(&self.aside, &self.path).unwrap();
    }
}

/// Append a List to `meta` and persist the Board. Returns the List's id.
pub fn add_list(meta: &mut BoardMeta, name: &str) -> ListId {
    let id = ListId::generate();
    meta.lists.push(ListMeta {
        id: id.clone(),
        name: name.to_string(),
        archived: false,
    });
    board_store::save_board(meta).unwrap();
    id
}

/// Persist `cards` as the contents of `list_id`, in the given order.
///
/// Stamps membership and rank onto the caller's Cards too, so assertions can
/// compare against them without re-reading.
pub fn put_cards(board_id: &BoardId, list_id: &ListId, cards: &mut [Card]) {
    for (idx, card) in cards.iter_mut().enumerate() {
        card.list_id = list_id.clone();
        card.position = (idx + 1) as f64;
        card_store::save_card(board_id, card).unwrap();
    }
}

/// Documents that stress the markdown dialect: the user guide, the README and
/// 2000 random combinations of syntax fragments (deterministic). For property
/// tests of the parser and its consumers.
pub fn markdown_corpus() -> Vec<String> {
    const PIECES: &[&str] = &[
        "# ",
        "## ",
        "- ",
        "* ",
        "1. ",
        "  ",
        "\t",
        "> ",
        ">> ",
        ">>>",
        ">>> [!note]",
        "> [!warning]",
        "```",
        "|",
        "| a |",
        "|:-|-:|",
        "|  | x |",
        "\\|",
        "**",
        "*",
        "***",
        "~~",
        "`",
        "[^1]",
        "[^1]: ",
        "word",
        "日本語",
        "ä",
        "😀",
        "e\u{301}",
        "\u{3000}",
        ". ",
        "    ",
        "\u{a0}",
        "\r",
        "[!tip]",
        "[^a]",
    ];
    let mut docs = vec![
        include_str!("../docs/user-guide.md").to_string(),
        include_str!("../README.md").to_string(),
    ];
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    for _ in 0..2000 {
        let doc = (0..1 + next() % 8)
            .map(|_| {
                (0..next() % 9)
                    .map(|_| PIECES[next() % PIECES.len()])
                    .collect::<Vec<_>>()
                    .join(if next() % 3 == 0 { " " } else { "" })
            })
            .collect::<Vec<_>>()
            .join("\n");
        docs.push(doc);
    }
    docs
}

/// Every markdown kind the classifier styles (`ui::markdown::classify`), for
/// the highlighting tests and goldens of both the editor and the read view.
/// Lines stay under the wrap width; wrapping has its own fixture.
///
/// The text is in the form the editor saves (tables aligned, lists indented
/// and numbered — `variants_fixture_is_what_the_editor_saves` pins it), since
/// that is what users see: the editor shows the stored source, while the read
/// view re-aligns tables on its own. Unaligned tables only arrive from outside
/// the editor (CLI, hand-edited files); `an_unaligned_table_opens_unchanged_and_aligns_on_the_first_edit`
/// covers them.
pub const MARKDOWN_VARIANTS: &str = "\
# Heading 1
## Heading 2
### Heading 3
#### Heading 4
##### Heading 5
###### Heading 6
#not a heading

Inline **bold**, *italic*, ***both***, ~~struck~~ and `code`.
Unclosed **bold stays plain.
So does an unclosed *italic.
Markers in `code **stay**` are code.
A footnote[^1], a named one[^note] and a [^bad ref].

- bullet with **bold**
* star bullet
   - nested `code`
1. first
   12. nested number

> quote with *italic*
>> nested quote
> > spaced nested

> [!note]
> note body

> [!important]
> important body

> [!caution]
> caution body

> [!unknown]
> unknown tag stays a quote

>>> [!tip]
tip body
>>>

>>> [!warning]
warning body
>>>

>>>
multiline quote
>>>

```rust
let s = \"**not bold**\"; // [^1] neither
```

| Left  | Center | Right  |
| :---- | :----: | -----: |
| **b** |  `c`   | a \\| b |

|     |  x  |  y  |
| --- | --- | --- |
| row | 1   | 2   |

| no | delimiter |
| so | plain |

[^1]: Numbered *note*.
[^note]: Named note.";
