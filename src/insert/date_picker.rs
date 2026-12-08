//! Due-date picker — calendar grid + parallel text buffer.

use chrono::{Datelike, NaiveDate};
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::line_input::has_ctrl_or_cmd;
use super::{InsertHandler, InsertOutcome, InsertSurface};
use crate::app::LoadedBoard;
use crate::command::Command;
use crate::model::id::CardId;

/// How the text buffer spells a date.
const DATE_FORMAT: &str = "%Y-%m-%d";

pub struct DatePicker {
    pub card_id: CardId,
    pub buffer: String,
    pub cursor: usize,
    pub picker_date: Option<NaiveDate>,
    pub surface: InsertSurface,
}

impl DatePicker {
    pub fn new(card_id: CardId, prefill: &str, surface: InsertSurface) -> Self {
        let initial = NaiveDate::parse_from_str(prefill, DATE_FORMAT).unwrap_or_else(|_| today());
        let buf = initial.format(DATE_FORMAT).to_string();
        Self {
            card_id,
            cursor: buf.len(),
            buffer: buf,
            picker_date: Some(initial),
            surface,
        }
    }
}

impl InsertHandler for DatePicker {
    fn handle_key(&mut self, key: KeyEvent, _b: Option<&LoadedBoard>) -> InsertOutcome {
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);

        match key.code {
            KeyCode::Esc => return InsertOutcome::Cancel,
            KeyCode::Enter => return self.confirm(),
            // `?` is never date input, so the picker can offer help.
            KeyCode::Char('?') => return InsertOutcome::Help,
            KeyCode::Left => self.shift_days(-1),
            KeyCode::Right => self.shift_days(1),
            KeyCode::Up => self.shift_days(-DAYS_PER_WEEK),
            KeyCode::Down => self.shift_days(DAYS_PER_WEEK),
            KeyCode::PageUp => self.shift_months(if shift { -MONTHS_PER_YEAR } else { -1 }),
            KeyCode::PageDown => self.shift_months(if shift { MONTHS_PER_YEAR } else { 1 }),
            // Year jump. Also reachable via Shift+PgUp/PgDn, but terminals
            // without modifier reporting (Linux console) need plain keys —
            // `,`/`.` are unshifted on every common layout (unlike `<`/`>`).
            KeyCode::Char(',') => self.shift_months(-MONTHS_PER_YEAR),
            KeyCode::Char('.') => self.shift_months(MONTHS_PER_YEAR),
            KeyCode::Char('t' | 'T') => self.set_date(today()),
            KeyCode::Home => {
                if let Some(d) = self.picker_date
                    && let Some(first) = d.with_day(1)
                {
                    self.set_date(first);
                }
            }
            KeyCode::End => {
                if let Some(d) = self.picker_date
                    && let Some(next) = first_of_next_month(d.year(), d.month())
                {
                    self.set_date(next.pred_opt().unwrap_or(d));
                }
            }
            KeyCode::Backspace if !self.buffer.is_empty() => {
                self.buffer.pop();
                self.cursor = self.buffer.len();
                self.sync_from_buffer();
            }
            KeyCode::Char('u') if has_ctrl_or_cmd(key.modifiers) => {
                self.buffer.clear();
                self.cursor = 0;
                self.picker_date = None;
            }
            KeyCode::Char(c) if c.is_ascii_digit() || c == '-' => {
                self.buffer.push(c);
                self.cursor = self.buffer.len();
                self.sync_from_buffer();
            }
            _ => {}
        }
        InsertOutcome::Stay
    }

    fn surface(&self) -> InsertSurface {
        self.surface
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

impl DatePicker {
    fn confirm(&mut self) -> InsertOutcome {
        let trimmed = self.buffer.trim().to_string();

        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
            return InsertOutcome::Confirm(Command::ClearDueDate {
                card_id: self.card_id.clone(),
            });
        }

        let parsed = self
            .picker_date
            .or_else(|| NaiveDate::parse_from_str(&trimmed, DATE_FORMAT).ok());

        match parsed {
            Some(date) => InsertOutcome::Confirm(Command::SetDueDate {
                card_id: self.card_id.clone(),
                date,
            }),
            None => {
                InsertOutcome::StayWithStatus(Some("Invalid date format. Use YYYY-MM-DD".into()))
            }
        }
    }

    /// The date the arrow keys move from: the picked one, else today (the text
    /// buffer may hold no valid date).
    fn base_date(&self) -> NaiveDate {
        self.picker_date.unwrap_or_else(today)
    }

    fn shift_days(&mut self, days: i64) {
        self.set_date(self.base_date() + chrono::Duration::days(days));
    }

    /// Move by whole months, clamping the day to the target month's length
    /// (Mar 31 − 1 month = Feb 28/29).
    fn shift_months(&mut self, delta_months: i32) {
        let base = self.base_date();
        let months = base.year() * MONTHS_PER_YEAR + base.month0() as i32 + delta_months;
        let year = months.div_euclid(MONTHS_PER_YEAR);
        let month = months.rem_euclid(MONTHS_PER_YEAR) as u32 + 1;
        let day = base.day().min(days_in_month(year, month));
        if let Some(date) = NaiveDate::from_ymd_opt(year, month, day) {
            self.set_date(date);
        }
    }

    /// Pick `date` and show it in the text buffer.
    fn set_date(&mut self, date: NaiveDate) {
        self.picker_date = Some(date);
        self.buffer = date.format(DATE_FORMAT).to_string();
        self.cursor = self.buffer.len();
    }

    /// Typed text picks a date once it parses; until then the old pick stays.
    fn sync_from_buffer(&mut self) {
        if let Ok(d) = NaiveDate::parse_from_str(&self.buffer, DATE_FORMAT) {
            self.picker_date = Some(d);
        }
    }
}

const DAYS_PER_WEEK: i64 = 7;
const MONTHS_PER_YEAR: i32 = 12;

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// The 1st of the month after `year`-`month` (`None` past chrono's range).
fn first_of_next_month(year: i32, month: u32) -> Option<NaiveDate> {
    if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let first_next = first_of_next_month(year, month).unwrap();
    first_next.pred_opt().unwrap().day()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_picker() -> DatePicker {
        DatePicker::new("card1".into(), "2026-05-18", InsertSurface::CardDetail)
    }

    #[test]
    fn days_in_month_handles_leap_years() {
        assert_eq!(days_in_month(2024, 2), 29);
        assert_eq!(days_in_month(2025, 2), 28);
        assert_eq!(days_in_month(2025, 4), 30);
        assert_eq!(days_in_month(2025, 12), 31);
    }

    #[test]
    fn left_arrow_subtracts_one_day() {
        let mut p = make_picker();
        p.handle_key(KeyEvent::new(KeyCode::Left, KeyModifiers::empty()), None);
        assert_eq!(p.picker_date, NaiveDate::from_ymd_opt(2026, 5, 17));
        assert_eq!(p.buffer, "2026-05-17");
    }

    #[test]
    fn down_arrow_advances_one_week() {
        let mut p = make_picker();
        p.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::empty()), None);
        assert_eq!(p.picker_date, NaiveDate::from_ymd_opt(2026, 5, 25));
    }

    #[test]
    fn pageup_subtracts_one_month_clamping_day() {
        let mut p = make_picker();
        p.picker_date = Some(NaiveDate::from_ymd_opt(2025, 3, 31).unwrap());
        p.buffer = "2025-03-31".into();
        p.handle_key(KeyEvent::new(KeyCode::PageUp, KeyModifiers::empty()), None);
        assert_eq!(p.picker_date, NaiveDate::from_ymd_opt(2025, 2, 28));
    }

    #[test]
    fn shift_pagedown_advances_one_year() {
        let mut p = make_picker();
        p.handle_key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::SHIFT), None);
        assert_eq!(p.picker_date, NaiveDate::from_ymd_opt(2027, 5, 18));
    }

    #[test]
    fn comma_and_period_jump_a_year() {
        let mut p = make_picker();
        p.handle_key(
            KeyEvent::new(KeyCode::Char('.'), KeyModifiers::empty()),
            None,
        );
        assert_eq!(p.picker_date, NaiveDate::from_ymd_opt(2027, 5, 18));
        p.handle_key(
            KeyEvent::new(KeyCode::Char(','), KeyModifiers::empty()),
            None,
        );
        p.handle_key(
            KeyEvent::new(KeyCode::Char(','), KeyModifiers::empty()),
            None,
        );
        assert_eq!(p.picker_date, NaiveDate::from_ymd_opt(2025, 5, 18));
        // The jump keys must never leak into the text buffer.
        assert_eq!(p.buffer, "2025-05-18");
    }

    #[test]
    fn t_jumps_to_today() {
        let mut p = make_picker();
        p.picker_date = Some(NaiveDate::from_ymd_opt(1999, 1, 1).unwrap());
        p.handle_key(
            KeyEvent::new(KeyCode::Char('t'), KeyModifiers::empty()),
            None,
        );
        let today = chrono::Local::now().date_naive();
        assert_eq!(p.picker_date, Some(today));
    }

    #[test]
    fn home_jumps_to_first_of_month() {
        let mut p = make_picker();
        p.handle_key(KeyEvent::new(KeyCode::Home, KeyModifiers::empty()), None);
        assert_eq!(p.picker_date, NaiveDate::from_ymd_opt(2026, 5, 1));
    }

    #[test]
    fn end_jumps_to_last_of_month() {
        let mut p = make_picker();
        p.picker_date = Some(NaiveDate::from_ymd_opt(2026, 2, 1).unwrap());
        p.handle_key(KeyEvent::new(KeyCode::End, KeyModifiers::empty()), None);
        assert_eq!(p.picker_date, NaiveDate::from_ymd_opt(2026, 2, 28));
    }

    #[test]
    fn enter_returns_setduedate_confirm() {
        let mut p = make_picker();
        let out = p.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()), None);
        match out {
            InsertOutcome::Confirm(Command::SetDueDate { date, .. }) => {
                assert_eq!(date, NaiveDate::from_ymd_opt(2026, 5, 18).unwrap());
            }
            _ => panic!("expected Confirm(SetDueDate)"),
        }
    }

    #[test]
    fn enter_with_empty_buffer_clears() {
        let mut p = make_picker();
        p.buffer.clear();
        p.picker_date = None;
        let out = p.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()), None);
        assert!(matches!(
            out,
            InsertOutcome::Confirm(Command::ClearDueDate { .. })
        ));
    }

    #[test]
    fn enter_with_invalid_buffer_stays_with_status() {
        let mut p = make_picker();
        p.buffer = "not-a-date".into();
        p.picker_date = None;
        let out = p.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::empty()), None);
        assert!(matches!(out, InsertOutcome::StayWithStatus(Some(_))));
    }

    #[test]
    fn typing_digits_reparses_picker() {
        let mut p = make_picker();
        p.buffer.clear();
        p.picker_date = None;
        for c in "2026-05-19".chars() {
            p.handle_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::empty()), None);
        }
        assert_eq!(p.buffer, "2026-05-19");
        assert_eq!(p.picker_date, NaiveDate::from_ymd_opt(2026, 5, 19));
    }
}
