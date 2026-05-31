use crate::exchanges::ExchangeName;
use crate::types::trading_pair::TradingPair;
use rust_decimal::Decimal;

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct Trade {
    pub market_id: MarketId,
    pub trade_breakdown: TradeBreakdown,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MarketId {
    pub exchange: ExchangeName,
    pub trading_pair: TradingPair,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct TradeBreakdown {
    pub base_qty: Decimal,
    pub quote_qty: Decimal,
    pub fee: Decimal,
    pub fee_coin: String,
}
