pub fn slug_byte_allowed(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
}

pub fn slug_allowed(bytes: &[u8]) -> bool {
    if bytes.is_empty() {
        return false;
    }
    for &byte in bytes {
        if !slug_byte_allowed(byte) {
            return false;
        }
    }
    true
}
