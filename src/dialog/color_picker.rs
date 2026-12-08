//! Color Picker / Board Configuration dialog — free HSL selection of a color,
//! plus board-level configuration (new item insertion position).
//!
//! Two targets: board configuration (opened from the Board Selector
//! with Shift+C, applied via `ConfigureSelectedBoard`) and a label color
//! (opened from the Label Manager with Shift+C, applied via
//! `Command::SetLabelColor`; returns to the Label Manager afterwards).

use crossterm::event::{KeyCode, KeyEvent};
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::label_manager::LabelManager;
use super::{
    Dialog, DialogBackground, DialogHelp, DialogOutcome, DialogSideEffect, Follow, common,
};
use crate::app::{AppMode, LoadedBoard};
use crate::command::Command;
use crate::model::board::NewCardPosition;
use crate::model::id::LabelId;
use crate::model::label::{self, LabelColor};

const HUE_STEP: f64 = 5.0;
/// Saturation / lightness step (both are fractions in `0.0..=1.0`).
const SL_STEP: f64 = 0.02;
const BAR_WIDTH: usize = 24;
/// Width of the field names column.
const NAME_WIDTH: usize = 11;

/// Rows of the dialog, in order (`ColorPicker::field`).
const HUE: usize = 0;
const SATURATION: usize = 1;
const LIGHTNESS: usize = 2;
/// Board configuration only.
const NEW_ITEMS: usize = 3;

/// What the picked color is applied to.
pub enum ColorTarget {
    /// Accent color and configuration of the board selected in the Board Selector.
    BoardAccent,
    /// A label in the open board's palette. Carries the Label Manager
    /// return state (`label_idx` selection, `from_picker` origin).
    Label {
        label_id: LabelId,
        label_idx: usize,
        from_picker: bool,
    },
}

pub struct ColorPicker {
    h: f64,
    s: f64,
    l: f64,
    /// Selected row: [`HUE`], [`SATURATION`], [`LIGHTNESS`] or [`NEW_ITEMS`].
    field: usize,
    target: ColorTarget,
    /// `Some` for the board configuration, which adds the [`NEW_ITEMS`] row.
    new_card_position: Option<NewCardPosition>,
}

impl ColorPicker {
    fn seeded(
        color: LabelColor,
        target: ColorTarget,
        new_card_position: Option<NewCardPosition>,
    ) -> Self {
        let (r, g, b) = color.to_rgb();
        let (h, s, l) = label::rgb_to_hsl(r, g, b);
        Self {
            h,
            s,
            l,
            field: HUE,
            target,
            new_card_position,
        }
    }

    pub fn for_board(color: LabelColor, new_card_position: NewCardPosition) -> Self {
        Self::seeded(color, ColorTarget::BoardAccent, Some(new_card_position))
    }

    pub fn for_label(
        color: LabelColor,
        label_id: LabelId,
        label_idx: usize,
        from_picker: bool,
    ) -> Self {
        Self::seeded(
            color,
            ColorTarget::Label {
                label_id,
                label_idx,
                from_picker,
            },
            None,
        )
    }

    fn last_field(&self) -> usize {
        if self.new_card_position.is_some() {
            NEW_ITEMS
        } else {
            LIGHTNESS
        }
    }

    /// Where the dialog goes once applied or cancelled: back to the Board
    /// Selector, or to the Label Manager it was opened from.
    fn back(&self) -> Follow {
        match &self.target {
            ColorTarget::BoardAccent => Follow::CloseTo(AppMode::BoardSelector),
            ColorTarget::Label {
                label_idx,
                from_picker,
                ..
            } => Follow::Open(Box::new(LabelManager {
                selected_idx: *label_idx,
                from_picker: *from_picker,
            })),
        }
    }

    fn current_color(&self) -> LabelColor {
        let (r, g, b) = label::hsl_to_rgb(self.h, self.s, self.l);
        LabelColor::Custom { r, g, b }
    }

    /// Applies the picked color (and board configuration) to the target.
    fn confirm(&self) -> DialogOutcome {
        let color = self.current_color();
        match &self.target {
            ColorTarget::BoardAccent => {
                DialogOutcome::side_effect(DialogSideEffect::ConfigureSelectedBoard {
                    color,
                    new_card_position: self.new_card_position.unwrap_or_default(),
                })
                .with_status("Board configuration saved".to_string())
            }
            ColorTarget::Label { label_id, .. } => DialogOutcome::apply(Command::SetLabelColor {
                label_id: label_id.clone(),
                color,
            })
            .with_status(format!("Label color set to {}", color.display_name())),
        }
    }

    /// Moves the selected color slider one step; `dir` is `1.0` or `-1.0`.
    fn adjust(&mut self, dir: f64) {
        match self.field {
            HUE => self.h = (self.h + dir * HUE_STEP).rem_euclid(360.0),
            SATURATION => self.s = (self.s + dir * SL_STEP).clamp(0.0, 1.0),
            _ => self.l = (self.l + dir * SL_STEP).clamp(0.0, 1.0),
        }
    }

    fn update_new_card_position(
        &mut self,
        update: impl FnOnce(NewCardPosition) -> NewCardPosition,
    ) {
        if let Some(pos) = &mut self.new_card_position {
            *pos = update(*pos);
        }
    }

    /// Left / right: the new items position on its row, else the slider.
    fn step(&mut self, dir: f64, position: NewCardPosition) {
        if self.field == NEW_ITEMS {
            self.update_new_card_position(|_| position);
        } else {
            self.adjust(dir);
        }
    }

    /// Marker and name column of row `field`.
    fn field_name(&self, field: usize, name: &str, accent: Color) -> [Span<'static>; 2] {
        let selected = field == self.field;
        let style = if selected {
            common::selected_style(accent)
        } else {
            Style::default().fg(Color::White)
        };
        [
            Span::styled(common::row_marker(selected), style),
            Span::styled(format!("{name:<NAME_WIDTH$}"), style),
        ]
    }

    fn slider_line(
        &self,
        field: usize,
        name: &str,
        frac: f64,
        value: String,
        accent: Color,
    ) -> Line<'static> {
        let filled = ((frac * BAR_WIDTH as f64).round() as usize).min(BAR_WIDTH);
        let bar: String = "█".repeat(filled) + &"░".repeat(BAR_WIDTH - filled);
        let [marker, name] = self.field_name(field, name, accent);
        Line::from(vec![
            marker,
            name,
            Span::styled(bar, Style::default().fg(accent)),
            Span::styled(format!("  {value}"), Style::default().fg(Color::DarkGray)),
        ])
    }

    fn new_items_line(&self, pos: NewCardPosition, accent: Color) -> Line<'static> {
        let active_style = if self.field == NEW_ITEMS {
            common::selected_style(accent)
        } else {
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD)
        };
        let inactive_style = Style::default().fg(Color::DarkGray);
        let (top, top_style, bottom, bottom_style) = match pos {
            NewCardPosition::Top => ("● Top", active_style, "○ Bottom", inactive_style),
            NewCardPosition::Bottom => ("○ Top", inactive_style, "● Bottom", active_style),
        };
        let [marker, name] = self.field_name(NEW_ITEMS, "New items", accent);
        Line::from(vec![
            marker,
            name,
            Span::styled(top, top_style),
            Span::raw("    "),
            Span::styled(bottom, bottom_style),
        ])
    }
}

fn percent(fraction: f64) -> String {
    format!("{:>3}%", (fraction * 100.0).round() as i32)
}

impl Dialog for ColorPicker {
    fn render(&self, frame: &mut Frame, area: Rect, _board: Option<&LoadedBoard>, accent: Color) {
        let height = if self.new_card_position.is_some() {
            10
        } else {
            9
        };
        let width = 48u16.min(area.width.saturating_sub(4));
        let title = match self.target {
            ColorTarget::BoardAccent => " Board Configuration ",
            ColorTarget::Label { .. } => " Label Color ",
        };
        let block = Block::bordered()
            .title(title)
            .border_style(Style::default().fg(accent));
        let inner = common::draw_popup(frame, common::centered(area, width, height), block);

        let (r, g, b) = label::hsl_to_rgb(self.h, self.s, self.l);
        let hue = format!("{:>3}°", self.h.round() as i32);
        let mut lines = vec![
            self.slider_line(HUE, "Hue", self.h / 360.0, hue, accent),
            self.slider_line(SATURATION, "Saturation", self.s, percent(self.s), accent),
            self.slider_line(LIGHTNESS, "Lightness", self.l, percent(self.l), accent),
            Line::raw(""),
            Line::from(vec![
                Span::styled("  Preview   ", Style::default().fg(Color::White)),
                Span::styled(
                    " ".repeat(BAR_WIDTH),
                    Style::default().bg(Color::Rgb(r, g, b)),
                ),
                Span::styled(
                    format!("  #{r:02X}{g:02X}{b:02X}"),
                    Style::default().fg(Color::DarkGray),
                ),
            ]),
        ];
        if let Some(pos) = self.new_card_position {
            lines.push(Line::raw(""));
            lines.push(self.new_items_line(pos, accent));
        }
        frame.render_widget(Paragraph::new(lines), inner);
    }

    fn handle_key(&mut self, key: KeyEvent, _board: Option<&LoadedBoard>) -> DialogOutcome {
        let on_new_items = self.field == NEW_ITEMS;
        match key.code {
            KeyCode::Up if self.field > HUE => self.field -= 1,
            KeyCode::Down if self.field < self.last_field() => self.field += 1,
            KeyCode::Left => self.step(-1.0, NewCardPosition::Top),
            KeyCode::Right => self.step(1.0, NewCardPosition::Bottom),
            KeyCode::Char(' ') if on_new_items => self.update_new_card_position(|p| p.toggle()),
            KeyCode::Char('t' | 'T') if on_new_items => {
                self.update_new_card_position(|_| NewCardPosition::Top)
            }
            KeyCode::Char('b' | 'B') if on_new_items => {
                self.update_new_card_position(|_| NewCardPosition::Bottom)
            }
            KeyCode::Enter => return self.confirm().with_follow(self.back()),
            KeyCode::Char('?') => return DialogOutcome::help(),
            KeyCode::Esc => return self.back().into(),
            _ => {}
        }
        DialogOutcome::stay()
    }

    fn help(&self) -> Option<DialogHelp> {
        match self.target {
            ColorTarget::BoardAccent => Some(DialogHelp {
                title: " Help — Board Configuration ",
                rows: vec![
                    (
                        "↑ / ↓",
                        "select field (hue, saturation, lightness, new items)",
                    ),
                    ("← / →", "adjust selected field"),
                    ("space", "toggle new items (when selected)"),
                    ("enter", "apply configuration"),
                    ("esc", "cancel"),
                ],
            }),
            ColorTarget::Label { .. } => Some(DialogHelp {
                title: " Help — Color Picker ",
                rows: vec![
                    ("↑ / ↓", "select field (hue, saturation, lightness)"),
                    ("← / →", "adjust selected field"),
                    ("enter", "apply color"),
                    ("esc", "cancel"),
                ],
            }),
        }
    }

    fn background(&self) -> DialogBackground {
        match self.target {
            ColorTarget::BoardAccent => DialogBackground::BoardSelector,
            ColorTarget::Label { .. } => DialogBackground::Auto,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::empty())
    }

    #[test]
    fn seeds_from_color_and_roundtrips() {
        let picker = ColorPicker::for_board(
            LabelColor::Custom {
                r: 170,
                g: 200,
                b: 255,
            },
            NewCardPosition::Bottom,
        );
        match picker.current_color() {
            LabelColor::Custom { r, g, b } => {
                // HSL roundtrip is lossy by at most 1 per channel.
                assert!((r as i32 - 170).abs() <= 1);
                assert!((g as i32 - 200).abs() <= 1);
                assert!((b as i32 - 255).abs() <= 1);
            }
            _ => unreachable!(),
        }
    }

    #[test]
    fn down_up_moves_field_including_new_items() {
        let mut p = ColorPicker::for_board(LabelColor::Cyan, NewCardPosition::Bottom);
        assert_eq!(p.field, 0);
        p.handle_key(key(KeyCode::Down), None);
        assert_eq!(p.field, 1);
        p.handle_key(key(KeyCode::Down), None);
        assert_eq!(p.field, 2);
        p.handle_key(key(KeyCode::Down), None);
        assert_eq!(p.field, 3);
        // Clamp at bottom.
        p.handle_key(key(KeyCode::Down), None);
        assert_eq!(p.field, 3);
        p.handle_key(key(KeyCode::Up), None);
        assert_eq!(p.field, 2);
    }

    #[test]
    fn new_items_position_controls() {
        let mut p = ColorPicker::for_board(LabelColor::Cyan, NewCardPosition::Bottom);
        p.field = 3;
        assert_eq!(p.new_card_position, Some(NewCardPosition::Bottom));

        // Left sets Top
        p.handle_key(key(KeyCode::Left), None);
        assert_eq!(p.new_card_position, Some(NewCardPosition::Top));

        // Right sets Bottom
        p.handle_key(key(KeyCode::Right), None);
        assert_eq!(p.new_card_position, Some(NewCardPosition::Bottom));

        // Space toggles
        p.handle_key(key(KeyCode::Char(' ')), None);
        assert_eq!(p.new_card_position, Some(NewCardPosition::Top));
        p.handle_key(key(KeyCode::Char(' ')), None);
        assert_eq!(p.new_card_position, Some(NewCardPosition::Bottom));

        // 't' sets Top, 'b' sets Bottom
        p.handle_key(key(KeyCode::Char('t')), None);
        assert_eq!(p.new_card_position, Some(NewCardPosition::Top));
        p.handle_key(key(KeyCode::Char('b')), None);
        assert_eq!(p.new_card_position, Some(NewCardPosition::Bottom));
    }

    #[test]
    fn right_left_adjusts_selected_field() {
        let mut p = ColorPicker::for_board(LabelColor::Cyan, NewCardPosition::Bottom);
        let h0 = p.h;
        p.handle_key(key(KeyCode::Right), None);
        assert_eq!(p.h, (h0 + HUE_STEP).rem_euclid(360.0));
        p.handle_key(key(KeyCode::Left), None);
        assert!((p.h - h0).abs() < 1e-9);
    }

    #[test]
    fn saturation_clamps_at_bounds() {
        let mut p = ColorPicker::for_board(LabelColor::Cyan, NewCardPosition::Bottom);
        p.field = 1;
        for _ in 0..100 {
            p.handle_key(key(KeyCode::Left), None);
        }
        assert_eq!(p.s, 0.0);
        for _ in 0..100 {
            p.handle_key(key(KeyCode::Right), None);
        }
        assert_eq!(p.s, 1.0);
    }

    #[test]
    fn enter_emits_configure_selected_board_side_effect() {
        let mut p = ColorPicker::for_board(LabelColor::Cyan, NewCardPosition::Top);
        let out = p.handle_key(key(KeyCode::Enter), None);
        match out.side_effect {
            Some(DialogSideEffect::ConfigureSelectedBoard {
                color,
                new_card_position,
            }) => {
                assert_eq!(color, p.current_color());
                assert_eq!(new_card_position, NewCardPosition::Top);
            }
            _ => panic!("Expected ConfigureSelectedBoard side effect"),
        }
        assert_eq!(out.status.as_deref(), Some("Board configuration saved"));
    }

    #[test]
    fn board_dialog_has_board_configuration_help() {
        let p = ColorPicker::for_board(LabelColor::Cyan, NewCardPosition::Bottom);
        let help = p.help().unwrap();
        assert_eq!(help.title, " Help — Board Configuration ");
    }

    #[test]
    fn label_picker_clamps_at_field_two() {
        let mut p = ColorPicker::for_label(LabelColor::Cyan, LabelId::generate(), 0, false);
        p.handle_key(key(KeyCode::Down), None);
        p.handle_key(key(KeyCode::Down), None);
        assert_eq!(p.field, 2);
        p.handle_key(key(KeyCode::Down), None);
        assert_eq!(p.field, 2);
        let help = p.help().unwrap();
        assert_eq!(help.title, " Help — Color Picker ");
    }
}
