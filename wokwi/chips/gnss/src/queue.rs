use std::collections::VecDeque;

/// The longest piece handed to one `uart_write`.
const MAX_PIECE: usize = 256;

/// Bytes waiting for the UART. Wokwi refuses `uart_write` while a write runs,
/// so the glue takes one piece, writes it and asks for the next from the
/// `write_done` callback.
#[derive(Default)]
pub struct WriteQueue {
    waiting: VecDeque<u8>,
    piece: Vec<u8>,
    busy: bool,
}

impl WriteQueue {
    pub fn push(&mut self, bytes: &[u8]) {
        self.waiting.extend(bytes);
    }

    /// The next piece, only when no write runs. The queue keeps the piece
    /// until [`WriteQueue::done`].
    pub fn next_piece(&mut self) -> Option<&[u8]> {
        if self.busy || self.waiting.is_empty() {
            return None;
        }
        let len = self.waiting.len().min(MAX_PIECE);
        self.piece.clear();
        self.piece.extend(self.waiting.drain(..len));
        self.busy = true;
        Some(&self.piece)
    }

    /// Takes the piece back to the front of the queue, after a `uart_write`
    /// that the UART refused.
    pub fn cancel(&mut self) {
        if self.busy {
            for byte in self.piece.drain(..).rev() {
                self.waiting.push_front(byte);
            }
            self.busy = false;
        }
    }

    pub fn done(&mut self) {
        self.busy = false;
        self.piece.clear();
    }

    pub fn is_busy(&self) -> bool {
        self.busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pieces_keep_their_order_while_busy() {
        let mut queue = WriteQueue::default();
        queue.push(b"AAA");
        assert_eq!(queue.next_piece(), Some(&b"AAA"[..]));
        assert!(queue.is_busy());
        queue.push(b"BBB");
        assert_eq!(queue.next_piece(), None);
        queue.done();
        assert!(!queue.is_busy());
        assert_eq!(queue.next_piece(), Some(&b"BBB"[..]));
        queue.done();
        assert_eq!(queue.next_piece(), None);
    }

    #[test]
    fn cancelled_piece_comes_again_first() {
        let mut queue = WriteQueue::default();
        queue.push(b"AAA");
        assert_eq!(queue.next_piece(), Some(&b"AAA"[..]));
        queue.push(b"BBB");
        queue.cancel();
        assert!(!queue.is_busy());
        assert_eq!(queue.next_piece(), Some(&b"AAABBB"[..]));
    }

    #[test]
    fn long_data_comes_in_pieces_without_loss() {
        let bytes: Vec<u8> = (0..700u32).map(|n| n as u8).collect();
        let mut queue = WriteQueue::default();
        queue.push(&bytes);
        let mut out = Vec::new();
        while let Some(piece) = queue.next_piece() {
            assert!(piece.len() <= MAX_PIECE);
            out.extend_from_slice(piece);
            queue.done();
        }
        assert_eq!(out, bytes);
    }

    #[test]
    fn empty_queue_has_no_piece() {
        let mut queue = WriteQueue::default();
        assert_eq!(queue.next_piece(), None);
        assert!(!queue.is_busy());
    }
}
