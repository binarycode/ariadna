//! Line endings for serial terminals.

/// Passes `bytes` to `write` in pieces, with `\r\n` in place of each `\n`.
///
/// Some serial terminals, such as the one of the Wokwi extension for VS Code,
/// go down one line on `\n` but stay in the same column. Lines that end with
/// `\n` only then show as a staircase.
pub fn write_crlf(bytes: &[u8], mut write: impl FnMut(&[u8])) {
    for (index, line) in bytes.split(|&byte| byte == b'\n').enumerate() {
        if index > 0 {
            write(b"\r\n");
        }
        if !line.is_empty() {
            write(line);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::write_crlf;

    fn converted(bytes: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        write_crlf(bytes, |piece| out.extend_from_slice(piece));
        out
    }

    #[test]
    fn replaces_each_line_feed_with_carriage_return_and_line_feed() {
        assert_eq!(converted(b"boot ok\nalive\n"), b"boot ok\r\nalive\r\n");
    }

    #[test]
    fn keeps_text_without_line_feed() {
        assert_eq!(converted(b"heap free: 8454144 bytes"), b"heap free: 8454144 bytes");
    }

    #[test]
    fn replaces_consecutive_line_feeds() {
        assert_eq!(converted(b"\n\n"), b"\r\n\r\n");
    }

    #[test]
    fn writes_nothing_for_empty_input() {
        let mut calls = 0;
        write_crlf(b"", |_| calls += 1);
        assert_eq!(calls, 0);
    }
}
