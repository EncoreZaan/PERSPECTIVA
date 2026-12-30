//! Stands for `ring` where it cannot be compiled: the `digest` module, SHA-256 only.

pub mod digest {
    use sha2::Digest as _;

    pub struct Algorithm(());

    pub static SHA256: Algorithm = Algorithm(());

    #[derive(Clone, Copy, Debug)]
    pub struct Digest([u8; 32]);

    impl AsRef<[u8]> for Digest {
        fn as_ref(&self) -> &[u8] {
            &self.0
        }
    }

    #[derive(Clone)]
    pub struct Context(sha2::Sha256);

    impl Context {
        pub fn new(_: &'static Algorithm) -> Self {
            Self(sha2::Sha256::new())
        }

        pub fn update(&mut self, data: &[u8]) {
            self.0.update(data);
        }

        pub fn finish(self) -> Digest {
            Digest(self.0.finalize().into())
        }
    }

    pub fn digest(_: &'static Algorithm, data: &[u8]) -> Digest {
        Digest(sha2::Sha256::digest(data).into())
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn the_known_digest_of_abc() {
            let d = super::digest(&super::SHA256, b"abc");
            assert_eq!(d.as_ref()[..4], [0xba, 0x78, 0x16, 0xbf]);
        }
    }
}
