use crate::exchanges::ExchangeName;
use crate::types::trading_pair::TradingPair;
use derive_more::Display;
use rust_decimal::Decimal;

#[derive(Clone, Debug, Display, Eq, Hash, PartialEq)]
#[display("Trade({market_id}, {trade_breakdown})")]
pub struct Trade {
    pub market_id: MarketId,
    pub trade_breakdown: TradeBreakdown,
}

#[derive(Clone, Debug, Display, Eq, Hash, PartialEq)]
#[display("{exchange}:{pair}")]
pub struct MarketId {
    pub exchange: ExchangeName,
    pub pair: TradingPair,
}

#[derive(Clone, Debug, Display, Eq, Hash, PartialEq)]
#[display("base={base_qty}, quote={quote_qty}, fee={fee} {fee_coin}")]
pub struct TradeBreakdown {
    pub base_qty: Decimal,
    pub quote_qty: Decimal,
    pub fee: Decimal,
    pub fee_coin: String,
}

impl TradeBreakdown {
    pub fn new(base_qty: Decimal, quote_qty: Decimal, fee: Decimal, fee_coin: String) -> Self {
        assert_ne!(base_qty, Decimal::ZERO, "base_qty must not be zero");
        assert_ne!(quote_qty, Decimal::ZERO, "quote_qty must not be zero");
        assert_ne!(
            base_qty > Decimal::ZERO,
            quote_qty > Decimal::ZERO,
            "base_qty and quote_qty must have opposite signs, got base={base_qty} quote={quote_qty}"
        );
        Self {
            base_qty,
            quote_qty,
            fee,
            fee_coin,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::Decimal;
    use rust_decimal_macros::dec;

    // ── TradeBreakdown::new happy paths ──────────────────────────────────────

    #[test]
    fn new_buy_trade_positive_base_negative_quote() {
        // Buying: receive base (+), spend quote (-)
        let tb = TradeBreakdown::new(dec!(1.5), dec!(-300.0), dec!(0.5), "USDT".into());
        assert_eq!(tb.base_qty, dec!(1.5));
        assert_eq!(tb.quote_qty, dec!(-300.0));
        assert_eq!(tb.fee, dec!(0.5));
        assert_eq!(tb.fee_coin, "USDT");
    }

    #[test]
    fn new_sell_trade_negative_base_positive_quote() {
        // Selling: spend base (-), receive quote (+)
        let tb = TradeBreakdown::new(dec!(-1.5), dec!(300.0), dec!(0.3), "BTC".into());
        assert_eq!(tb.base_qty, dec!(-1.5));
        assert_eq!(tb.quote_qty, dec!(300.0));
    }

    #[test]
    fn new_allows_zero_fee() {
        // Fee of zero is explicitly allowed
        let tb = TradeBreakdown::new(dec!(1.0), dec!(-100.0), Decimal::ZERO, "ETH".into());
        assert_eq!(tb.fee, Decimal::ZERO);
    }

    #[test]
    fn new_allows_negative_fee() {
        // Negative fee (rebate) should be accepted
        let tb = TradeBreakdown::new(dec!(1.0), dec!(-100.0), dec!(-0.1), "USDC".into());
        assert_eq!(tb.fee, dec!(-0.1));
    }

    // ── assert: base_qty must not be zero ────────────────────────────────────

    #[test]
    #[should_panic(expected = "base_qty must not be zero")]
    fn panics_when_base_qty_is_zero() {
        TradeBreakdown::new(Decimal::ZERO, dec!(-100.0), dec!(0.1), "USDT".into());
    }

    // ── assert: quote_qty must not be zero ───────────────────────────────────

    #[test]
    #[should_panic(expected = "quote_qty must not be zero")]
    fn panics_when_quote_qty_is_zero() {
        TradeBreakdown::new(dec!(1.0), Decimal::ZERO, dec!(0.1), "USDT".into());
    }

    // ── assert: base and quote must have opposite signs ──────────────────────

    #[test]
    #[should_panic(expected = "base_qty and quote_qty must have opposite signs")]
    fn panics_when_both_positive() {
        TradeBreakdown::new(dec!(1.0), dec!(100.0), dec!(0.1), "USDT".into());
    }

    #[test]
    #[should_panic(expected = "base_qty and quote_qty must have opposite signs")]
    fn panics_when_both_negative() {
        TradeBreakdown::new(dec!(-1.0), dec!(-100.0), dec!(0.1), "USDT".into());
    }

    // ── Display formatting ───────────────────────────────────────────────────

    #[test]
    fn trade_breakdown_display() {
        let tb = TradeBreakdown::new(dec!(2.0), dec!(-400.0), dec!(0.5), "USDT".into());
        assert_eq!(tb.to_string(), "base=2.0, quote=-400.0, fee=0.5 USDT");
    }
}
