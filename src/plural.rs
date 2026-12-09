//! Counted nouns for user-facing text: "1 card", "2 cards", "0 cards".

/// `n` and `noun`, plural unless `n` is 1. Only for nouns with a regular
/// `-s` plural — which all of tct's are.
pub fn count(n: usize, noun: &str) -> String {
    match n {
        1 => format!("1 {noun}"),
        n => format!("{n} {noun}s"),
    }
}

#[cfg(test)]
mod tests {
    use super::count;

    #[test]
    fn singular_only_for_one() {
        assert_eq!(count(0, "card"), "0 cards");
        assert_eq!(count(1, "card"), "1 card");
        assert_eq!(count(2, "card"), "2 cards");
        assert_eq!(count(11, "list"), "11 lists");
    }
}
