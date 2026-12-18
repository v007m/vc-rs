//! The seeded steps every draw in vc shares (D1458): `SplitMix64` (Steele, Lea and Flood 2014),
//! for the run's `--seed` source, `shuffleChoices`' content-keyed shuffles and `vc import dataset
//! --sample` alike, and FNV-1a, which keys a draw by text. Held in `vc-model` so adapters share it
//! too (D1494); `vc-template` re-exports it.

/// The state moves by this odd constant (the golden ratio's fraction) on every draw.
pub const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;

/// The output mix of a state that has already moved by [`SPLITMIX_GAMMA`].
#[must_use]
pub const fn splitmix_mix(state: u64) -> u64 {
    let mut mixed = (state ^ (state >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    mixed ^ (mixed >> 31)
}

/// The 64-bit FNV-1a hash of `text`, the same on every build and platform (unlike
/// `DefaultHasher`).
#[must_use]
pub fn fnv1a(text: &str) -> u64 {
    let step = |hash: u64, byte: u8| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    text.bytes().fold(0xcbf2_9ce4_8422_2325, step)
}

/// A `SplitMix64` stream from a seed, for draws that one owner makes in order.
#[derive(Clone, Copy, Debug)]
pub struct SplitMix {
    state: u64,
}

impl SplitMix {
    /// A stream seeded by `seed`.
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// The next draw.
    pub const fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(SPLITMIX_GAMMA);
        splitmix_mix(self.state)
    }

    /// A draw from `0` up to, but not including, `bound`; `0` when `bound` is `0`.
    pub fn below(&mut self, bound: usize) -> usize {
        let draw = self.next_u64().checked_rem(u64::try_from(bound).unwrap_or(u64::MAX));
        draw.and_then(|draw| usize::try_from(draw).ok()).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::SplitMix;

    #[test]
    fn gives_splitmix64_s_reference_stream() {
        let mut stream = SplitMix::new(1_234_567);
        assert_eq!(stream.next_u64(), 6_457_827_717_110_365_317);
        assert_eq!(stream.next_u64(), 3_203_168_211_198_807_973);
        assert_eq!(SplitMix::new(7).below(0), 0);
    }
}
