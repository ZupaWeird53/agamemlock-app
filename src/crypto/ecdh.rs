//! X25519 Diffie-Hellman and HKDF-SHA256 key derivation.

use hkdf::Hkdf;
use sha2::Sha256;
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::{Zeroize, ZeroizeOnDrop};

/// Ephemeral X25519 keypair — use once for forward secrecy, then drop.
pub struct EphemeralX25519 {
    secret: StaticSecret,
    /// Public half of the ephemeral keypair (send this to the recipient).
    pub public: [u8; 32],
}

impl EphemeralX25519 {
    /// Generates a fresh ephemeral keypair from the one fallible randomness
    /// source (`M-18`).
    ///
    /// `EphemeralSecret` can only be made by drawing from an RNG it is handed,
    /// so the 32 bytes are drawn first with `crypto::random::fill_random` and
    /// the secret is a `StaticSecret` built from them — the same clamped
    /// scalar, used once and dropped, which is all "ephemeral" means here.
    ///
    /// # Errors
    /// The operating system supplied no randomness; nothing was generated.
    pub fn generate() -> Result<Self, String> {
        let mut bytes = [0u8; 32];
        crate::crypto::random::fill_random(&mut bytes)?;
        let secret = StaticSecret::from(bytes);
        bytes.zeroize();
        let public = PublicKey::from(&secret).to_bytes();
        Ok(Self { secret, public })
    }

    /// Performs DH and returns the shared secret.
    pub fn diffie_hellman(self, recipient_public: &[u8; 32]) -> SharedSecret {
        let their_pk = PublicKey::from(*recipient_public);
        let shared = self.secret.diffie_hellman(&their_pk);
        SharedSecret {
            bytes: *shared.as_bytes(),
        }
    }
}

/// Static (long-term) X25519 secret key, zeroized on drop.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct StaticX25519Secret {
    bytes: [u8; 32],
}

// The exchange path uses `from_bytes`, `public_key` and `diffie_hellman`;
// `generate` and `as_bytes` are reached only from this module's tests.
// `generate` is what a caller would need the day a static X25519 key is
// created rather than loaded, so it is kept beside the loader it mirrors —
// see the same reasoning on `identity::IdentitySigningKey`.
#[allow(dead_code)]
impl StaticX25519Secret {
    /// Generates a fresh static secret from the one fallible randomness
    /// source (`M-18`).
    ///
    /// # Errors
    /// The operating system supplied no randomness; nothing was generated.
    pub fn generate() -> Result<Self, String> {
        let mut bytes = [0u8; 32];
        crate::crypto::random::fill_random(&mut bytes)?;
        Ok(Self { bytes })
    }

    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self { bytes }
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.bytes
    }

    /// Derives the corresponding X25519 public key.
    pub fn public_key(&self) -> [u8; 32] {
        let s = StaticSecret::from(self.bytes);
        PublicKey::from(&s).to_bytes()
    }

    /// Performs DH with a remote public key and returns the shared secret.
    pub fn diffie_hellman(&self, their_public: &[u8; 32]) -> SharedSecret {
        let s = StaticSecret::from(self.bytes);
        let their_pk = PublicKey::from(*their_public);
        let shared = s.diffie_hellman(&their_pk);
        SharedSecret {
            bytes: *shared.as_bytes(),
        }
    }
}

/// 32-byte Diffie-Hellman shared secret, zeroized on drop.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct SharedSecret {
    bytes: [u8; 32],
}

impl SharedSecret {
    /// Derives a 32-byte message key via HKDF-SHA256.
    ///
    /// `salt` should be a domain-specific value (e.g. `sender_pk || recipient_pk`).
    /// `info` should be a unique value per message (e.g. the message id).
    ///
    /// # Errors
    /// Returns an error if the Diffie-Hellman result is the all-zero point.
    ///
    /// SECURITY: X25519 maps every low-order public key to an all-zero shared
    /// secret, so a peer who sends one makes both sides derive a message key that
    /// is a public constant — the ciphertext is then readable by anyone who knows
    /// the (public) HKDF salt and info. `x25519-dalek` reports this through
    /// `was_contributory`; the same check is a plain non-zero test on the raw
    /// output, which is what this does. Rejecting it costs nothing and closes the
    /// only way a remote party can steer the key derivation.
    pub fn derive_message_key(&self, salt: &[u8], info: &[u8]) -> Result<[u8; 32], String> {
        if self.bytes == [0u8; 32] {
            return Err("Diffie-Hellman produced a degenerate shared secret".to_string());
        }
        let hk = Hkdf::<Sha256>::new(Some(salt), &self.bytes);
        let mut output = [0u8; 32];
        hk.expand(info, &mut output)
            .map_err(|e| format!("HKDF expand failed: {e}"))?;
        Ok(output)
    }
}

// ── X25519 Known-Answer Test (KAT) ───────────────────────────────────────────
//
// `M-05`. X25519 is one of the six primitives a vault depends on and was one of
// the four the startup gate did not cover. The round-trip tests below prove
// only that this build agrees with itself: Alice and Bob both run this code, so
// a curve implementation that computed the wrong point would still have them
// agree, and every `.agasec` file this build wrote would still open here —
// while nothing else on earth could read one, and nothing written elsewhere
// could be read here.
//
// The vectors are RFC 7748's own. Unlike the Argon2id vectors in `crypto::kdf`,
// which have to be project-generated because no published suite covers a
// 256 MiB memory cost, X25519 is published in full: there was never a reason to
// generate one here.
//
// Two of them, and the pair is deliberate. §6.1 is a complete Diffie-Hellman
// exchange, so it pins **both** operations this module performs — the fixed-base
// multiplication that turns a secret into a public key, and the variable-base
// one that turns a peer's public key into a shared secret. §5.2 is a bare
// variable-base multiplication against a u-coordinate that is *not* the output
// of any base multiplication, which is the one case the exchange vector cannot
// reach by construction.
//
// These bytes MUST NOT be regenerated to make a failing test pass. See the
// matching note in `crypto::kdf`.

/// RFC 7748 §6.1 — Alice's private key.
const KAT_ALICE_SECRET: [u8; 32] = [
    0x77, 0x07, 0x6D, 0x0A, 0x73, 0x18, 0xA5, 0x7D, 0x3C, 0x16, 0xC1, 0x72, 0x51, 0xB2, 0x66, 0x45,
    0xDF, 0x4C, 0x2F, 0x87, 0xEB, 0xC0, 0x99, 0x2A, 0xB1, 0x77, 0xFB, 0xA5, 0x1D, 0xB9, 0x2C, 0x2A,
];

/// RFC 7748 §6.1 — Alice's public key, `X25519(a, 9)`.
const KAT_ALICE_PUBLIC: [u8; 32] = [
    0x85, 0x20, 0xF0, 0x09, 0x89, 0x30, 0xA7, 0x54, 0x74, 0x8B, 0x7D, 0xDC, 0xB4, 0x3E, 0xF7, 0x5A,
    0x0D, 0xBF, 0x3A, 0x0D, 0x26, 0x38, 0x1A, 0xF4, 0xEB, 0xA4, 0xA9, 0x8E, 0xAA, 0x9B, 0x4E, 0x6A,
];

/// RFC 7748 §6.1 — Bob's private key.
const KAT_BOB_SECRET: [u8; 32] = [
    0x5D, 0xAB, 0x08, 0x7E, 0x62, 0x4A, 0x8A, 0x4B, 0x79, 0xE1, 0x7F, 0x8B, 0x83, 0x80, 0x0E, 0xE6,
    0x6F, 0x3B, 0xB1, 0x29, 0x26, 0x18, 0xB6, 0xFD, 0x1C, 0x2F, 0x8B, 0x27, 0xFF, 0x88, 0xE0, 0xEB,
];

/// RFC 7748 §6.1 — Bob's public key, `X25519(b, 9)`.
const KAT_BOB_PUBLIC: [u8; 32] = [
    0xDE, 0x9E, 0xDB, 0x7D, 0x7B, 0x7D, 0xC1, 0xB4, 0xD3, 0x5B, 0x61, 0xC2, 0xEC, 0xE4, 0x35, 0x37,
    0x3F, 0x83, 0x43, 0xC8, 0x5B, 0x78, 0x67, 0x4D, 0xAD, 0xFC, 0x7E, 0x14, 0x6F, 0x88, 0x2B, 0x4F,
];

/// RFC 7748 §6.1 — the shared secret `K`, which both sides must compute.
const KAT_SHARED: [u8; 32] = [
    0x4A, 0x5D, 0x9D, 0x5B, 0xA4, 0xCE, 0x2D, 0xE1, 0x72, 0x8E, 0x3B, 0xF4, 0x80, 0x35, 0x0F, 0x25,
    0xE0, 0x7E, 0x21, 0xC9, 0x47, 0xD1, 0x9E, 0x33, 0x76, 0xF0, 0x9B, 0x3C, 0x1E, 0x16, 0x17, 0x42,
];

/// RFC 7748 §5.2 — the input scalar of the first scalar-multiplication vector.
const KAT_SCALAR: [u8; 32] = [
    0xA5, 0x46, 0xE3, 0x6B, 0xF0, 0x52, 0x7C, 0x9D, 0x3B, 0x16, 0x15, 0x4B, 0x82, 0x46, 0x5E, 0xDD,
    0x62, 0x14, 0x4C, 0x0A, 0xC1, 0xFC, 0x5A, 0x18, 0x50, 0x6A, 0x22, 0x44, 0xBA, 0x44, 0x9A, 0xC4,
];

/// RFC 7748 §5.2 — the input u-coordinate.
const KAT_U_IN: [u8; 32] = [
    0xE6, 0xDB, 0x68, 0x67, 0x58, 0x30, 0x30, 0xDB, 0x35, 0x94, 0xC1, 0xA4, 0x24, 0xB1, 0x5F, 0x7C,
    0x72, 0x66, 0x24, 0xEC, 0x26, 0xB3, 0x35, 0x3B, 0x10, 0xA9, 0x03, 0xA6, 0xD0, 0xAB, 0x1C, 0x4C,
];

/// RFC 7748 §5.2 — the output u-coordinate.
const KAT_U_OUT: [u8; 32] = [
    0xC3, 0xDA, 0x55, 0x37, 0x9D, 0xE9, 0xC6, 0x90, 0x8E, 0x94, 0xEA, 0x4D, 0xF2, 0x8D, 0x08, 0x4F,
    0x32, 0xEC, 0xCF, 0x03, 0x49, 0x1C, 0x71, 0xF7, 0x54, 0xB4, 0x07, 0x55, 0x77, 0xA2, 0x85, 0x52,
];

/// Runs the X25519 Known-Answer Tests and reports whether all of them matched.
///
/// Called from `main` — and from `agamemlock-decrypt`'s `main` — before any
/// application state exists, so like the other self-tests it has no side
/// effects, touches no file and never panics.
///
/// Four checks: each side's public key from its private key, the shared secret
/// computed from Alice's secret and Bob's public key, and the bare
/// scalar multiplication of RFC 7748 §5.2.
#[must_use]
pub fn selftest() -> bool {
    let alice = StaticX25519Secret::from_bytes(KAT_ALICE_SECRET);
    let bob = StaticX25519Secret::from_bytes(KAT_BOB_SECRET);

    alice.public_key() == KAT_ALICE_PUBLIC
        && bob.public_key() == KAT_BOB_PUBLIC
        && alice.diffie_hellman(&KAT_BOB_PUBLIC).bytes == KAT_SHARED
        && bob.diffie_hellman(&KAT_ALICE_PUBLIC).bytes == KAT_SHARED
        && StaticX25519Secret::from_bytes(KAT_SCALAR)
            .diffie_hellman(&KAT_U_IN)
            .bytes
            == KAT_U_OUT
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 7748's X25519 vectors reproduce, byte for byte.
    ///
    /// `M-05`. The symmetry tests below cannot see a wrong curve: both sides
    /// run this code. This can.
    #[test]
    fn x25519_matches_the_rfc_7748_vectors() {
        assert!(
            selftest(),
            "X25519 no longer reproduces RFC 7748's published vectors. Do NOT \
             update the expected bytes: they are the specification. A changed \
             output means this build cannot read a `.agasec` file written by \
             any other implementation, or by any earlier build of this one."
        );
    }

    /// The §6.1 vector really is a complete exchange: both sides reach the same
    /// secret, and it is the published one rather than merely a shared one.
    #[test]
    fn the_x25519_vector_pins_both_directions() {
        let alice = StaticX25519Secret::from_bytes(KAT_ALICE_SECRET);
        let bob = StaticX25519Secret::from_bytes(KAT_BOB_SECRET);
        assert_eq!(alice.public_key(), KAT_ALICE_PUBLIC);
        assert_eq!(bob.public_key(), KAT_BOB_PUBLIC);
        let from_alice = alice.diffie_hellman(&KAT_BOB_PUBLIC);
        let from_bob = bob.diffie_hellman(&KAT_ALICE_PUBLIC);
        assert_eq!(from_alice.bytes, KAT_SHARED);
        assert_eq!(from_bob.bytes, KAT_SHARED);
        // …and the §5.2 vector's u-coordinate is not a public key either side
        // produced, which is the case the exchange vector cannot reach.
        assert_ne!(KAT_U_IN, KAT_ALICE_PUBLIC);
        assert_ne!(KAT_U_IN, KAT_BOB_PUBLIC);
    }

    #[test]
    fn ecdh_shared_secret_symmetric() {
        // Alice's ephemeral key + Bob's static key  ↔  Bob's static key + Alice's ephemeral key
        let alice_eph = EphemeralX25519::generate().unwrap();
        let alice_pub = alice_eph.public;

        let bob_static = StaticX25519Secret::generate().unwrap();
        let bob_pub = bob_static.public_key();

        let alice_shared = alice_eph.diffie_hellman(&bob_pub);
        let bob_shared = bob_static.diffie_hellman(&alice_pub);

        let salt = b"test_salt";
        let info = b"test_info";
        let key_a = alice_shared.derive_message_key(salt, info).unwrap();
        let key_b = bob_shared.derive_message_key(salt, info).unwrap();
        assert_eq!(key_a, key_b, "DH must be symmetric");
    }

    #[test]
    fn hkdf_different_info_gives_different_keys() {
        let alice_eph = EphemeralX25519::generate().unwrap();
        let alice_pub = alice_eph.public;
        let bob = StaticX25519Secret::generate().unwrap();
        let bob_pub = bob.public_key();

        let alice_shared = alice_eph.diffie_hellman(&bob_pub);
        let bob_shared = bob.diffie_hellman(&alice_pub);

        let salt = b"same_salt";
        let key_a = alice_shared.derive_message_key(salt, b"info_1").unwrap();
        let key_b = bob_shared.derive_message_key(salt, b"info_2").unwrap();
        assert_ne!(key_a, key_b, "different info must produce different keys");
    }

    #[test]
    fn low_order_public_key_is_rejected() {
        // The all-zero point is the canonical low-order X25519 public key: every
        // secret DH's with it to an all-zero shared secret, so the derived
        // message key would be a constant anyone could compute.
        let bob = StaticX25519Secret::generate().unwrap();
        let shared = bob.diffie_hellman(&[0u8; 32]);
        assert!(
            shared.derive_message_key(b"salt", b"info").is_err(),
            "a degenerate shared secret must not be turned into a message key"
        );
    }

    #[test]
    fn static_secret_public_key_roundtrip() {
        let s = StaticX25519Secret::generate().unwrap();
        let pk = s.public_key();
        let s2 = StaticX25519Secret::from_bytes(*s.as_bytes());
        assert_eq!(pk, s2.public_key());
    }
}
