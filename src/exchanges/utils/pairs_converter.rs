use crate::types::pair_definition::PairDefinition;
use crate::types::trading_pair::TradingPair;
use anyhow::{anyhow, Result};
use std::collections::HashMap;

#[derive(Clone)]
pub struct PairsConverter {
    string_to_trading_pair: HashMap<String, TradingPair>,
    pair_to_definition: HashMap<TradingPair, PairDefinition>,
}

impl PairsConverter {
    pub fn new(pair_to_definition: HashMap<TradingPair, PairDefinition>) -> Self {
        let mut string_to_trading_pair = HashMap::with_capacity(pair_to_definition.len());

        for (key, value) in pair_to_definition.iter() {
            string_to_trading_pair.insert(value.symbol.clone(), key.clone());
        }

        Self {
            string_to_trading_pair,
            pair_to_definition,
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

    pub fn get_pair_definition(&self, pair: &TradingPair) -> Result<PairDefinition> {
        self.pair_to_definition
            .get(pair)
            .cloned()
            .ok_or_else(|| anyhow!("Unknown trading pair symbol: {}", pair))
    }

    pub fn get_pair_as_str(&self, pair: &TradingPair) -> Result<String> {
        self.pair_to_definition
            .get(pair)
            .cloned()
            .map(|def| def.symbol)
            .ok_or_else(|| anyhow!("Trading pair not registered: {:?}", pair))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::pair_definition::{TradingConstraints, TradingFees};
    use rust_decimal::Decimal;
    // ── helpers ──────────────────────────────────────────────────────────────

    fn pair(base: &str, quote: &str) -> TradingPair {
        TradingPair {
            base: base.to_string(),
            quote: quote.to_string(),
        }
    }

    fn definition(symbol: &str) -> PairDefinition {
        PairDefinition {
            symbol: symbol.to_string(),
            fees: TradingFees {
                taker_fee: Decimal::new(1, 3), // 0.001
            },
            constraints: TradingConstraints {
                base_min_size: Decimal::new(1, 4),
                quote_min_size: Decimal::new(1, 2),
                base_increment: Decimal::new(1, 8),
                quote_increment: Decimal::new(1, 2),
            },
        }
    }

    /// Build a converter with BTC/USDT and ETH/USDT.
    fn default_converter() -> PairsConverter {
        PairsConverter::new(HashMap::from([
            (pair("btc", "usdt"), definition("BTC-USDT")),
            (pair("eth", "usdt"), definition("ETH-USDT")),
        ]))
    }

    // ── get_pair ──────────────────────────────────────────────────────────────

    #[test]
    fn get_pair_returns_correct_struct() {
        let c = default_converter();
        assert_eq!(c.get_pair("BTC-USDT").unwrap(), pair("btc", "usdt"));
    }

    #[test]
    fn get_pair_unknown_symbol_is_err() {
        let c = default_converter();
        assert!(c.get_pair("XRP-USDT").is_err());
    }

    // ── get_pair_definition ─────────────────────────────────────────────────────

    #[test]
    fn get_pair_definition_returns_exact_match() {
        let c = default_converter();

        let expected = definition("BTC-USDT");
        let actual = c.get_pair_definition(&pair("btc", "usdt")).unwrap();

        assert_eq!(actual, expected);
    }

    #[test]
    fn get_pair_definition_unknown_pair_is_err() {
        let c = default_converter();
        assert!(c.get_pair_definition(&pair("xrp", "usdt")).is_err());
    }

    // ── get_pair_as_str ───────────────────────────────────────────────────────

    #[test]
    fn get_pair_as_str_returns_correct_symbol() {
        let c = default_converter();
        assert_eq!(c.get_pair_as_str(&pair("btc", "usdt")).unwrap(), "BTC-USDT");
    }

    #[test]
    fn get_pair_as_str_unregistered_pair_is_err() {
        let c = default_converter();
        assert!(c.get_pair_as_str(&pair("xrp", "usdt")).is_err());
    }

    // ── get_all_symbols ───────────────────────────────────────────────────────

    #[test]
    fn get_all_symbols_returns_all_keys() {
        let c = default_converter();
        let mut symbols = c.get_all_symbols();
        symbols.sort();
        assert_eq!(symbols, vec!["BTC-USDT", "ETH-USDT"]);
    }

    #[test]
    fn empty_converter_has_no_symbols() {
        let c = PairsConverter::new(HashMap::new());
        assert!(c.get_all_symbols().is_empty());
    }

    // ── round-trip consistency ────────────────────────────────────────────────

    #[test]
    fn string_to_pair_and_back_is_identity() {
        let c = default_converter();
        let original = pair("btc", "usdt");
        let sym = c.get_pair_as_str(&original).unwrap();
        let recovered = c.get_pair(&sym).unwrap();
        assert_eq!(original, recovered);
    }
}
