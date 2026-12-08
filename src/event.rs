use std::time::Duration;

use crossterm::event::{self, Event as CrosstermEvent, KeyEvent};

pub enum AppEvent {
    Key(KeyEvent),
    Paste(String),
    Tick,
}

pub struct EventHandler {
    tick_rate: Duration,
}

impl EventHandler {
    pub fn new(tick_rate: Duration) -> Self {
        Self { tick_rate }
    }

    /// Wait up to the tick rate for input. Events tct has no handler for
    /// (resize, focus, mouse) count as a tick: the next frame redraws anyway.
    pub fn next(&self) -> anyhow::Result<AppEvent> {
        if !event::poll(self.tick_rate)? {
            return Ok(AppEvent::Tick);
        }
        Ok(match event::read()? {
            CrosstermEvent::Key(key) => AppEvent::Key(key),
            CrosstermEvent::Paste(text) => AppEvent::Paste(text),
            _ => AppEvent::Tick,
        })
    }
}
