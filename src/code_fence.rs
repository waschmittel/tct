//! Fenced code in tct's markdown dialect: a line that starts with ```` ``` ````
//! opens or closes a code block. Indented fences and `~~~` are not fences
//! (unlike CommonMark), so the editor, the read view and the PDF agree on
//! what is code — every site asks this module.

/// Does `line` open or close a fenced code block?
pub fn is_fence(line: &str) -> bool {
    line.starts_with("```")
}

/// Rows that are fenced code, the fence lines included. An unclosed fence
/// runs to the end.
pub fn fenced_rows<S: AsRef<str>>(lines: &[S]) -> Vec<bool> {
    let mut open = false;
    lines
        .iter()
        .map(|line| {
            let fence = is_fence(line.as_ref());
            let inside = open || fence;
            open ^= fence;
            inside
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_backtick_fences_at_the_line_start_count() {
        assert!(is_fence("```"));
        assert!(is_fence("```rust"));
        assert!(!is_fence("  ```"));
        assert!(!is_fence("~~~"));
        assert!(!is_fence("``"));
    }

    #[test]
    fn fenced_rows_include_the_fences_and_run_to_the_end_when_unclosed() {
        let lines = ["a", "```", "b", "```", "c", "```", "d"];
        assert_eq!(
            fenced_rows(&lines),
            [false, true, true, true, false, true, true]
        );
        assert_eq!(fenced_rows(&["  ```", "~~~", "x"]), [false; 3]);
    }
}
