pub struct RandomBytes;

impl RandomBytes {
    #[must_use]
    pub fn generate() -> [u8; 16] {
        std::array::from_fn(|_| fastrand::u8(..))
    }
}
