use serde::Deserialize;

pub fn de_f64_str<'de, D: serde::Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    let s = String::deserialize(d)?;
    s.parse::<f64>().map_err(serde::de::Error::custom)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    // ── helper ────────────────────────────────────────────────────────────────

    /// Wraps the custom deserializer in a minimal struct so serde_json can drive it.
    #[derive(Deserialize)]
    struct Wrapper(#[serde(deserialize_with = "de_f64_str")] f64);

    fn parse(s: &str) -> Result<f64, serde_json::Error> {
        // Wrap the value in a JSON string and deserialize via the newtype.
        let json = format!(r#""{}""#, s);
        serde_json::from_str::<Wrapper>(&json).map(|w| w.0)
    }

    // ── valid inputs ──────────────────────────────────────────────────────────

    #[test]
    fn parses_integer_string() {
        assert_eq!(parse("42").unwrap(), 42.0);
    }

    #[test]
    fn parses_decimal_string() {
        assert_eq!(parse("3.14").unwrap(), 3.14);
    }

    #[test]
    fn parses_negative() {
        assert_eq!(parse("-1.5").unwrap(), -1.5);
    }

    #[test]
    fn parses_scientific_notation() {
        assert_eq!(parse("1e3").unwrap(), 1000.0);
    }

    #[test]
    fn parses_zero() {
        assert_eq!(parse("0").unwrap(), 0.0);
    }

    // ── invalid inputs ────────────────────────────────────────────────────────

    #[test]
    fn rejects_empty_string() {
        assert!(parse("").is_err());
    }

    #[test]
    fn rejects_non_numeric_string() {
        assert!(parse("abc").is_err());
    }

    #[test]
    fn rejects_numeric_with_trailing_garbage() {
        assert!(parse("1.0x").is_err());
    }
}
