# tct — Terminal Card Tracker

<img src="docker/pwa/icon.svg" align="left" width="110" alt="tct logo: a Kanban board with three columns">

**Kanban for people who live in the terminal.**

Think Trello, but keyboard-first and made of plain files. Fast, efficient and distraction-free: every action is a keystroke away, and nothing is on screen but your work.

One binary, no server, no account — boards sync through **git**, Dropbox or whatever you already use.

**📖 [Website](https://waschmittel.github.io/tct/) · [User guide](https://waschmittel.github.io/tct/guide/)**

![demo](docs/vhs/demo.gif)

## Why tct?

- **Plain files** — every board and card is a readable JSON file. Diff it, grep it, commit it.
- **Sync-friendly** — one file per card, so edits to different cards never clash, and the board reloads when files change. Works with git, Dropbox, Syncthing or any file sync.
- **Keyboard-first** — every action is a keystroke away, and `?` always shows the keys that work right now.
- **Safe to share** — open a board from someone else's repository without worry: its files can't reach outside the board or garble your terminal.
- **Two interfaces, one board** — a TUI for people, a CLI for scripts and AI agents.
- **Zero infrastructure** — one binary for macOS, Linux and Windows. No database, no server, no account.

## Features

- **Boards, lists and cards** with labels (rename or merge them in one go), due dates, checklists, search and label filters; every board in its own accent color. Archive and restore instead of delete, with a change history per card.
- **Markdown descriptions** with live highlighting, find & replace, lists that continue themselves, tables that realign as you type, matrices, footnotes and alerts.
- **Focus mode** — read and write a long description full screen, with an outline of its headings and jumps between them.
- **PDF export** — a card as a PDF/A, in black and gray for monochrome printers or in color, with sensible page breaks and quotes and dashes set for the card's language ([examples](docs/export-examples/)).
- **Git integration** — `tct commit` records `.tct/` (and only it) and writes the message for you, naming what changed; optionally on quit.
- **Runs anywhere** — looks right in any terminal down to the bare Linux console, with emoji, flags and wide characters lined up.
- **In your browser** — [host it yourself](docs/docker/README.md) and reach your boards from any browser, installable as an app on phone and desktop; PDFs arrive as downloads.

## Installation

### Homebrew (macOS Apple Silicon, Linux x86_64)

```sh
brew install waschmittel/tct/tct
```

### Prebuilt binary

Download a prebuilt binary for your platform from the
[GitHub releases page](https://github.com/waschmittel/tct/releases), then put it
on your `PATH`:

```sh
chmod +x tct
mv tct /usr/local/bin/
```

### From source

Requires a Rust toolchain.

```sh
git clone https://github.com/waschmittel/tct
cd tct
cargo install --path .
```

## Getting started

```sh
tct           # board selector: n creates a board, ? shows the keys
tct init      # optional: keep a project's boards next to its code in ./.tct, like git init
```

Boards live in `~/.tct/` unless there is a `.tct/` in the current directory or one of its parents — see [where data lives](docs/user-guide.md#where-data-lives) and [sync workflows](docs/user-guide.md#workflows).

## From the command line

Everything you do on a board also works from the command line, for scripts, CI and AI agents. Names match case-insensitively and partially.

```sh
tct boards --create "My Project"
tct lists "My Project" --create "To Do"
tct cards "My Project" --create "To Do" "Fix login bug"
tct checklist "My Project" "Fix login" --add "Write a failing test"
tct labels "My Project" --create bug
tct labels "My Project" --assign "Fix login" bug
tct cards "My Project" --show "Fix login"
tct cards "My Project" --export "Fix login" --style color    # fix-login-bug.pdf
```

`tct --help cli` is the full reference and `tct --help examples` a longer workflow. This README and the user guide are built into the binary: `tct --help user-guide --toc`, then `--section <heading>`.

An AI agent can share a board with you: you work in the TUI, the agent uses the CLI, and its changes show up on your screen as it makes them. See [Humans and AI agents](docs/user-guide.md#humans-and-ai-agents), including a snippet for your `AGENTS.md`.

## Documentation

- **[User guide](docs/user-guide.md)** ([on the website](https://waschmittel.github.io/tct/guide/)) — the TUI, the editor, the CLI, workflows, storage and troubleshooting
- **[Self-hosting & browser PWA (Docker)](docs/docker/README.md)** — run tct in a browser as an installable PWA with Basic Auth or OAuth
- **[Architecture (arc42)](docs/arc42.md)** — context, building blocks, runtime views, quality scenarios
- **[Architecture (source tree)](docs/architecture.md)** — module layout and modal input dispatch
- **[Architecture decisions](docs/adr/)** — the ADRs

## License

[MIT](LICENSE). Third-party components are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
