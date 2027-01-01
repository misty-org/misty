const OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;

const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

#[derive(Clone, Copy, Debug)]
pub struct ContentHasher(u128);

impl Default for ContentHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl ContentHasher {
    #[must_use]
    pub const fn new() -> Self {
        Self(OFFSET_BASIS)
    }

    pub fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u128::from(*byte);
            self.0 = self.0.wrapping_mul(PRIME);
        }
    }

    pub fn write_str(&mut self, value: &str) {
        self.write_u64(value.len() as u64);
        self.write(value.as_bytes());
    }

    pub fn write_u64(&mut self, value: u64) {
        self.write(&value.to_le_bytes());
    }

    pub fn write_u128(&mut self, value: u128) {
        self.write(&value.to_le_bytes());
    }

    pub fn write_tag(&mut self, tag: u8) {
        self.write(&[tag]);
    }

    #[must_use]
    pub const fn finish(self) -> u128 {
        self.0
    }
}

#[must_use]
pub fn hash_str(value: &str) -> u128 {
    let mut hasher = ContentHasher::new();
    hasher.write_str(value);
    hasher.finish()
}
