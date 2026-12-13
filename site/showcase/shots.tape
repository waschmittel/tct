# vhs tape: screenshots for the website (run via site/showcase/build.sh).
# Every group relaunches tct so state (selection, toasts) is deterministic.
Output "/tmp/tct-site-shots.gif"
Set Shell bash
Set Theme { "name": "tct-black", "background": "#000000", "foreground": "#dddddd", "selection": "#283457", "cursor": "#dddddd", "black": "#282a2e", "brightBlack": "#4d4d4d", "red": "#D74E6F", "brightRed": "#FE5F86", "green": "#31BB71", "brightGreen": "#00D787", "yellow": "#D3E561", "brightYellow": "#EBFF71", "blue": "#8056FF", "brightBlue": "#9B79FF", "magenta": "#ED61D7", "brightMagenta": "#FF7AEA", "cyan": "#04D7D7", "brightCyan": "#00FEFE", "white": "#bfbfbf", "brightWhite": "#e6e6e6" }
Set FontSize 14
Set Width 1200
Set Height 700
Set Padding 10
Set TypingSpeed 60ms

Hide
Type "cd /tmp/tct-site-home/Projects && clear" Enter
Show

# Board selector with per-board accent colors
Type "tct" Enter
Sleep 1.5s
Down
Type "c"
Down
Type "c"
Up
Up
Sleep 1s
Screenshot "site/img/shot-selector.png"
Sleep 500ms
Type "q"
Sleep 500ms

# Board view, card detail (top, matrix, footnotes)
Type "clear" Enter
Type "tct --board release" Enter
Sleep 1.5s
Right
Sleep 1s
Screenshot "site/img/shot-board.png"
Sleep 500ms
Enter
Sleep 1s
Screenshot "site/img/shot-detail.png"
Sleep 500ms
PageDown 17
Sleep 1s
Screenshot "site/img/shot-detail-scrolled.png"
Sleep 500ms
PageDown 60
Sleep 1s
Screenshot "site/img/shot-detail-end.png"
Sleep 500ms
Type "q"
Sleep 500ms

# Search hides non-matching cards
Type "clear" Enter
Type "tct --board release" Enter
Sleep 1.5s
Type "/login"
Enter
Sleep 1s
Screenshot "site/img/shot-search.png"
Sleep 500ms
Type "q"
Sleep 500ms

# Label filter
Type "clear" Enter
Type "tct --board release" Enter
Sleep 1.5s
Type "f"
Sleep 1s
Screenshot "site/img/shot-filter.png"
Sleep 500ms
Escape
Type "q"
Sleep 500ms

# Help overlay
Type "clear" Enter
Type "tct --board release" Enter
Sleep 1.5s
Type "?"
Sleep 1.5s
Screenshot "site/img/shot-help.png"
Sleep 500ms
Escape
Type "q"
Sleep 500ms

# PDF export dialog
Type "clear" Enter
Type "tct --board release" Enter
Sleep 1.5s
Right
Type "P"
Sleep 1.5s
Screenshot "site/img/shot-pdf-dialog.png"
Sleep 500ms
Escape
Type "q"
Sleep 500ms

# Markdown editor
Type "clear" Enter
Type "tct --board release" Enter
Sleep 1.5s
Right
Type "e"
Sleep 1.5s
Screenshot "site/img/shot-editor.png"
Sleep 500ms
Ctrl+q
Type "q"
Sleep 500ms

# Focus mode (last: pinning the outline is a board setting): the runbook full
# screen, jumped to a heading, outline pinned (wait out its toast); then the
# focus editor at that line, jumped further with PgDn
Type "clear" Enter
Type "tct --board Ops" Enter
Sleep 1.5s
Type "z"
Sleep 1s
Type "]]]"
Type "t"
Sleep 7s
Screenshot "site/img/shot-focus.png"
Sleep 500ms
Type "e"
Sleep 1s
PageDown 4
Down 2
Sleep 1.5s
Screenshot "site/img/shot-focus-editor.png"
Sleep 500ms
Ctrl+q
Sleep 500ms
Escape
Type "q"
Sleep 500ms
