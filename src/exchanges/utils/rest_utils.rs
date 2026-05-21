use base64::prelude::BASE64_STANDARD;
use base64::Engine;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn hmac_sha256(input: &str, secret_key: &str) -> String {
    let mut mac: Hmac<Sha256> =
        Hmac::new_from_slice(secret_key.as_bytes()).expect("HMAC can take key of any size");
    mac.update(input.as_bytes());
    hex::encode(mac.finalize().into_bytes())
}

pub fn hmac_sha256_base64(input: &str, secret_key: &str) -> String {
    let mut mac: Hmac<Sha256> =
        Hmac::new_from_slice(secret_key.as_bytes()).expect("HMAC can take key of any size");
    mac.update(input.as_bytes());
    BASE64_STANDARD.encode(mac.finalize().into_bytes())
}

pub fn get_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("Time went backwards")
        .as_millis() as u64
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── helpers ───────────────────────────────────────────────────────────────

    // Known-good vectors generated with: `echo -n "message" | openssl dgst -sha256 -hmac "secret"`
    const INPUT: &str = "message";
    const KEY: &str = "secret";
    const EXPECTED_HEX: &str = "8b5f48702995c1598c573db1e21866a9b825d4a794d169d7060a03605796360b";
    const EXPECTED_B64: &str = "i19IcCmVwVmMVz2x4hhmqbgl1KeU0WnXBgoDYFeWNgs=";

    // ── hmac_sha256 ───────────────────────────────────────────────────────────

    #[test]
    fn hmac_sha256_known_vector() {
        assert_eq!(hmac_sha256(INPUT, KEY), EXPECTED_HEX);
    }

    #[test]
    fn hmac_sha256_output_is_lowercase_hex() {
        let result = hmac_sha256(INPUT, KEY);
        assert!(result.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(result.len(), 64); // SHA-256 → 32 bytes → 64 hex chars
    }

    #[test]
    fn hmac_sha256_different_keys_produce_different_results() {
        assert_ne!(hmac_sha256(INPUT, "key1"), hmac_sha256(INPUT, "key2"));
    }

    #[test]
    fn hmac_sha256_different_inputs_produce_different_results() {
        assert_ne!(hmac_sha256("msg1", KEY), hmac_sha256("msg2", KEY));
    }

    #[test]
    fn hmac_sha256_empty_input_and_key_are_accepted() {
        let result = hmac_sha256("", "");
        assert_eq!(result.len(), 64);
    }

    // ── hmac_sha256_base64 ────────────────────────────────────────────────────

    #[test]
    fn hmac_sha256_base64_known_vector() {
        assert_eq!(hmac_sha256_base64(INPUT, KEY), EXPECTED_B64);
    }

    #[test]
    fn hmac_sha256_base64_output_is_valid_base64() {
        let result = hmac_sha256_base64(INPUT, KEY);
        assert!(BASE64_STANDARD.decode(&result).is_ok());
    }

    #[test]
    fn hmac_sha256_base64_decodes_to_same_bytes_as_hex() {
        let hex_bytes = hex::decode(hmac_sha256(INPUT, KEY)).unwrap();
        let b64_bytes = BASE64_STANDARD
            .decode(hmac_sha256_base64(INPUT, KEY))
            .unwrap();
        assert_eq!(hex_bytes, b64_bytes);
    }

    // ── get_timestamp ─────────────────────────────────────────────────────────

    #[test]
    fn timestamp_is_plausible() {
        // 2024-01-01 00:00:00 UTC in milliseconds
        const LOWER_BOUND: u64 = 1_704_067_200_000;
        assert!(get_timestamp() > LOWER_BOUND);
    }

    #[test]
    fn timestamp_is_non_decreasing() {
        let t1 = get_timestamp();
        let t2 = get_timestamp();
        assert!(t2 >= t1);
    }
}
