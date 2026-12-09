//! The TUI's terminal, restored on every way out of the session.

use std::ops::{Deref, DerefMut};

/// Owns the terminal and restores it (bracketed paste and raw mode off,
/// alternate screen left) when dropped: on return, on an early `?` and while unwinding. A panic
/// is restored before its message prints by the hook `ratatui::try_init`
/// installs; restoring twice is harmless.
pub struct TerminalGuard<T = ratatui::DefaultTerminal> {
    terminal: T,
    restore: fn(),
}

impl TerminalGuard {
    /// Take over the terminal. A half-done takeover (raw mode on, alternate
    /// screen failed) is undone before the error is returned.
    pub fn init() -> std::io::Result<Self> {
        Self::try_new(take_over, give_back)
    }
}

/// Raw mode, alternate screen and bracketed paste: without it a terminal
/// types a paste in as keys, so every newline is an Enter that continues
/// lists and reflows tables (`AppEvent::Paste` never arrives).
fn take_over() -> std::io::Result<ratatui::DefaultTerminal> {
    let terminal = ratatui::try_init()?;
    bracketed_paste(&mut std::io::stdout(), true)?;
    Ok(terminal)
}

fn give_back() {
    // Best effort, like `ratatui::restore`: a terminal that never enabled
    // bracketed paste ignores the request.
    let _ = bracketed_paste(&mut std::io::stdout(), false);
    ratatui::restore();
}

fn bracketed_paste(out: &mut impl std::io::Write, on: bool) -> std::io::Result<()> {
    use crossterm::event::{DisableBracketedPaste, EnableBracketedPaste};
    if on {
        crossterm::execute!(out, EnableBracketedPaste)
    } else {
        crossterm::execute!(out, DisableBracketedPaste)
    }
}

impl<T> TerminalGuard<T> {
    fn try_new(init: impl FnOnce() -> std::io::Result<T>, restore: fn()) -> std::io::Result<Self> {
        match init() {
            Ok(terminal) => Ok(Self { terminal, restore }),
            Err(e) => {
                restore();
                Err(e)
            }
        }
    }
}

impl<T> Drop for TerminalGuard<T> {
    fn drop(&mut self) {
        (self.restore)();
    }
}

impl<T> Deref for TerminalGuard<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.terminal
    }
}

impl<T> DerefMut for TerminalGuard<T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.terminal
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::io;

    use super::{TerminalGuard, bracketed_paste};

    thread_local! {
        static RESTORES: Cell<usize> = const { Cell::new(0) };
    }

    fn count_restore() {
        RESTORES.set(RESTORES.get() + 1);
    }

    /// Restores counted while `f` runs.
    fn restores_during(f: impl FnOnce()) -> usize {
        RESTORES.set(0);
        f();
        RESTORES.get()
    }

    fn guard() -> io::Result<TerminalGuard<()>> {
        TerminalGuard::try_new(|| Ok(()), count_restore)
    }

    #[test]
    fn an_early_error_return_restores_once() {
        fn session() -> io::Result<()> {
            let _terminal = guard()?;
            Err(io::Error::other("draw failed"))?;
            unreachable!()
        }
        assert_eq!(restores_during(|| assert!(session().is_err())), 1);
    }

    #[test]
    fn a_normal_end_restores_once() {
        assert_eq!(restores_during(|| drop(guard().unwrap())), 1);
    }

    #[test]
    fn a_panic_restores_while_unwinding() {
        let n = restores_during(|| {
            let unwound = std::panic::catch_unwind(|| {
                let _terminal = guard().unwrap();
                panic!("render bug");
            });
            assert!(unwound.is_err());
        });
        assert_eq!(n, 1);
    }

    #[test]
    fn a_failed_takeover_is_undone() {
        let n = restores_during(|| {
            let failed =
                TerminalGuard::<()>::try_new(|| Err(io::Error::other("no tty")), count_restore);
            assert!(failed.is_err());
        });
        assert_eq!(n, 1);
    }

    #[test]
    fn nothing_restores_while_the_guard_lives() {
        let n = restores_during(|| {
            let mut terminal = guard().unwrap();
            *terminal = ();
            assert_eq!(RESTORES.get(), 0);
        });
        assert_eq!(n, 1);
    }

    #[test]
    fn bracketed_paste_is_switched_with_the_dec_2004_sequences() {
        let written = |on| {
            let mut out = Vec::new();
            bracketed_paste(&mut out, on).unwrap();
            String::from_utf8(out).unwrap()
        };
        assert_eq!(written(true), "\x1b[?2004h");
        assert_eq!(written(false), "\x1b[?2004l");
    }
}
