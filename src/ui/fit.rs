//! The width rule popups share: the card detail (growing to its widest
//! table) and the line-input popups (growing to their text).

/// Columns a popup keeps free of the terminal's edges, one on either side.
const SCREEN_MARGIN: u16 = 2;

/// A popup's width on a terminal `area_width` columns wide: `base`, grown to
/// `content` — what its text needs, borders included — but never wider than
/// the terminal minus its margin. Beyond that the popup wraps or scrolls.
pub fn fit_width(base: u16, content: u16, area_width: u16) -> u16 {
    let screen_max = area_width.saturating_sub(SCREEN_MARGIN);
    base.max(content.min(screen_max)).min(screen_max)
}

#[cfg(test)]
mod tests {
    use super::fit_width;

    #[test]
    fn content_within_the_base_keeps_the_base() {
        assert_eq!(fit_width(50, 0, 100), 50);
        assert_eq!(fit_width(50, 50, 100), 50);
    }

    #[test]
    fn wider_content_grows_the_popup_up_to_the_screen() {
        assert_eq!(fit_width(50, 51, 100), 51);
        assert_eq!(fit_width(50, 98, 100), 98);
        assert_eq!(fit_width(50, 99, 100), 98);
        assert_eq!(fit_width(50, u16::MAX, 100), 98);
    }

    #[test]
    fn the_screen_caps_the_base_too() {
        assert_eq!(fit_width(50, 0, 40), 38);
        assert_eq!(fit_width(50, 80, 40), 38);
        assert_eq!(fit_width(50, 3, 2), 0);
        assert_eq!(fit_width(50, 3, 0), 0);
        assert_eq!(fit_width(u16::MAX, u16::MAX, u16::MAX), u16::MAX - 2);
    }
}
