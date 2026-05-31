use crate::types::trading_pair::TradingPair;
use anyhow::{anyhow, Result};
use std::collections::HashMap;

#[derive(Clone)]
pub struct PairsConverter {
    string_to_trading_pair: HashMap<String, TradingPair>,
    trading_pair_to_string: HashMap<TradingPair, String>,
}

impl PairsConverter {
    pub fn new(trading_pairs: &[TradingPair], separator: &str) -> Self {
        let mut string_to_trading_pair = HashMap::with_capacity(trading_pairs.len());
        let mut trading_pair_to_string = HashMap::with_capacity(trading_pairs.len());

        for pair in trading_pairs {
            let key = format!(
                "{}{}{}",
                pair.base.to_uppercase(),
                separator,
                pair.quote.to_uppercase()
            );
            string_to_trading_pair.insert(key.clone(), pair.clone());
            trading_pair_to_string.insert(pair.clone(), key);
        }

        Self {
            string_to_trading_pair,
            trading_pair_to_string,
        }
    }

    pub fn get_all_symbols(&self) -> Vec<String> {
        self.string_to_trading_pair.keys().cloned().collect()
    }

    pub fn get_pair(&self, pair: &str) -> Result<TradingPair> {
        self.string_to_trading_pair
            .get(pair)
            .cloned()
            .ok_or_else(|| anyhow!("Unknown trading pair symbol: {}", pair))
    }

    pub fn get_pair_as_str(&self, pair: &TradingPair) -> Result<String> {
        self.trading_pair_to_string
            .get(pair)
            .cloned()
            .ok_or_else(|| anyhow!("Trading pair not registered: {:?}", pair))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── helpers ──────────────────────────────────────────────────────────────

    fn pair(base: &str, quote: &str) -> TradingPair {
        TradingPair {
            base: base.to_string(),
            quote: quote.to_string(),
        }
    }

    /// Build a converter with BTC/USDT and ETH/USDT using the given separator.
    fn default_converter(sep: &str) -> PairsConverter {
        PairsConverter::new(&[pair("btc", "usdt"), pair("eth", "usdt")], sep)
    }

    // ── new / round-trip ─────────────────────────────────────────────────────

    #[test]
    fn keys_are_uppercased() {
        let c = default_converter("-");
        assert!(c.get_pair("BTC-USDT").is_ok());
        assert!(c.get_pair("ETH-USDT").is_ok());
    }

    #[test]
    fn separator_is_respected() {
        assert!(default_converter("").get_pair("BTCUSDT").is_ok());
        assert!(default_converter("/").get_pair("BTC/USDT").is_ok());
        assert!(default_converter("-").get_pair("BTC-USDT").is_ok());
    }

    #[test]
    fn lowercase_input_is_normalised() {
        let c = PairsConverter::new(&[pair("BTC", "USDT")], "-");
        assert!(c.get_pair("BTC-USDT").is_ok());
    }

    // ── get_pair ─────────────────────────────────────────────────────────────

    #[test]
    fn get_pair_returns_correct_struct() {
        let c = default_converter("-");
        assert_eq!(c.get_pair("BTC-USDT").unwrap(), pair("btc", "usdt"));
    }

    #[test]
    fn get_pair_unknown_symbol_is_err() {
        let c = default_converter("-");
        assert!(c.get_pair("XRP-USDT").is_err());
    }

    // ── get_pair_as_str ───────────────────────────────────────────────────────

    #[test]
    fn get_pair_as_str_returns_correct_symbol() {
        let c = default_converter("-");
        assert_eq!(c.get_pair_as_str(&pair("btc", "usdt")).unwrap(), "BTC-USDT");
    }

    #[test]
    fn get_pair_as_str_unregistered_pair_is_err() {
        let c = default_converter("-");
        assert!(c.get_pair_as_str(&pair("xrp", "usdt")).is_err());
    }

    // ── get_all_symbols ───────────────────────────────────────────────────────

    #[test]
    fn get_all_symbols_returns_all_keys() {
        let c = default_converter("-");
        let mut symbols = c.get_all_symbols();
        symbols.sort();
        assert_eq!(symbols, vec!["BTC-USDT", "ETH-USDT"]);
    }

    #[test]
    fn empty_converter_has_no_symbols() {
        let c = PairsConverter::new(&[], "-");
        assert!(c.get_all_symbols().is_empty());
    }

    // ── round-trip consistency ────────────────────────────────────────────────

    #[test]
    fn string_to_pair_and_back_is_identity() {
        let c = default_converter("-");
        let original = pair("btc", "usdt");
        let sym = c.get_pair_as_str(&original).unwrap();
        let recovered = c.get_pair(&sym).unwrap();
        assert_eq!(original, recovered);
    }
}
