/// Select a word boundary only past 60% of the limit, reserving one character for ‘…’.
pub fn ellipsis_cut(limit: usize, space: Option<usize>) -> usize {
    let fallback = limit.saturating_sub(1);
    match space {
        Some(i) if i < fallback && i as u128 * 5 > limit as u128 * 3 => i,
        _ => fallback,
    }
}
