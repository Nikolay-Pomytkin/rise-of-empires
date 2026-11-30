//! Platform-independent state hashing.
//!
//! `std::hash::Hash` writes native-endian and pointer-width dependent bytes,
//! so native and WASM builds would disagree. This hasher takes explicit,
//! fixed-width little-endian values instead.

/// FNV-1a, 64 bit.
#[derive(Clone, Debug)]
pub struct StateHasher(u64);

impl Default for StateHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl StateHasher {
    pub fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub fn bytes(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= *byte as u64;
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    pub fn u8(&mut self, value: u8) {
        self.bytes(&[value]);
    }

    pub fn bool(&mut self, value: bool) {
        self.u8(value as u8);
    }

    pub fn u32(&mut self, value: u32) {
        self.bytes(&value.to_le_bytes());
    }

    pub fn i32(&mut self, value: i32) {
        self.bytes(&value.to_le_bytes());
    }

    pub fn u64(&mut self, value: u64) {
        self.bytes(&value.to_le_bytes());
    }

    /// Collection lengths, widened so 32 and 64 bit targets agree.
    pub fn len(&mut self, value: usize) {
        self.u64(value as u64);
    }

    /// Exact bit pattern. Any difference in a float is a desync.
    pub fn f32(&mut self, value: f32) {
        self.u32(value.to_bits());
    }

    pub fn str(&mut self, value: &str) {
        self.len(value.len());
        self.bytes(value.as_bytes());
    }

    /// Writes a presence tag, then the value if there is one.
    pub fn option<T>(&mut self, value: Option<T>, write: impl FnOnce(&mut Self, T)) {
        match value {
            Some(inner) => {
                self.u8(1);
                write(self, inner);
            }
            None => self.u8(0),
        }
    }

    pub fn finish(&self) -> u64 {
        self.0
    }
}
