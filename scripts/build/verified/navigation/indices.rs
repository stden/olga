pub fn neighbor_indices(index: usize, len: usize) -> (Option<usize>, Option<usize>) {
    if index >= len {
        return (None, None);
    }

    let previous = if index == 0 { None } else { Some(index - 1) };
    let next = index + 1;
    (previous, if next < len { Some(next) } else { None })
}
