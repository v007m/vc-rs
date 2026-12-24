//! Copying text to the terminal's clipboard with OSC 52 (D1583). The sequence is written after
//! a frame is drawn, as `guide_link` writes its links, so the screens and their snapshots never
//! hold an escape.

/// The base64 alphabet.
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The OSC 52 sequence that puts `text` on the clipboard.
pub fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

/// `bytes` in standard base64, padded.
fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let word = chunk.iter().enumerate().fold(0_u32, |word, (at, byte)| word | u32::from(*byte) << (16 - 8 * at));
        for at in 0..4 {
            let shown = at <= chunk.len();
            let index = usize::try_from(word >> (18 - 6 * at) & 63).unwrap_or_default();
            out.push(ALPHABET.get(index).filter(|_| shown).map_or('=', |byte| char::from(*byte)));
        }
    }
    out
}

#[cfg(test)]
#[path = "clipboard_tests.rs"]
mod tests;
