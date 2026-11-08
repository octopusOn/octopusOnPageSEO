//! The API units left on a Semrush key ([`crate::Client::units_left`]). Asking costs nothing.

/// The units in a `countapiunits` answer (`12000`, `12,000` or `1, 000`).
pub fn units_from_text(text: &str) -> Option<u64> {
    let digits: String = text
        .trim()
        .chars()
        .filter(|c| !matches!(c, ',' | ' ' | '.' | '\u{a0}'))
        .collect();
    (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()))
        .then(|| digits.parse().ok())
        .flatten()
}
