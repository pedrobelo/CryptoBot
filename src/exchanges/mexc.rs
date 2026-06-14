use crate::exchanges::exchange::Exchange;
use crate::exchanges::mexc::mexc_tob_adapter::MexcTobAdapter;
use crate::exchanges::mexc::rest_client::{MexcRestClient, RestClient};
use crate::exchanges::network::rest::rest_http::ReqwestTransport;
use crate::exchanges::network::websockets::ws_listener::listen_to_ws;
use crate::exchanges::types::top_of_book::TopOfBook;
use crate::exchanges::types::top_of_books::{create_top_of_books, TopOfBooksReader};
use crate::exchanges::utils::pairs_converter::PairsConverter;
use crate::types::funds::Funds;
use crate::types::pair_definition::{PairDefinition, TradingConstraints};
use crate::types::trade::TradeBreakdown;
use crate::types::trading_pair::TradingPair;
use anyhow::Result;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use std::collections::{HashMap, HashSet};
use std::env;
use tokio::task;

pub mod mexc_proto;
pub mod mexc_tob_adapter;
pub mod rest_client;

pub struct Mexc<C: MexcRestClient + Clone + Send + Sync = RestClient<ReqwestTransport>> {
    rest_client: C,
    tob_reader: TopOfBooksReader,
    pairs_converter: PairsConverter,
}

impl<C: MexcRestClient + Clone + Send + Sync> Mexc<C> {
    pub async fn new(trading_pairs: &HashSet<TradingPair>) -> Mexc<RestClient<ReqwestTransport>> {
        let transport = ReqwestTransport::new().unwrap();
        let rest_client = RestClient::new(
            env::var("MEXC_API_KEY").unwrap(),
            env::var("MEXC_SECRET_KEY").unwrap(),
            transport,
        );
        Mexc::new_with_client(trading_pairs, rest_client).await
    }

    async fn new_with_client(trading_pairs: &HashSet<TradingPair>, rest_client: C) -> Self {
        let pairs_converter = Mexc::get_pairs_converter(trading_pairs, rest_client.clone()).await;

        let (writer, reader) = create_top_of_books(&trading_pairs);
        let tob_adapter = MexcTobAdapter::new(writer, pairs_converter.clone());

        task::spawn(async {
            listen_to_ws(tob_adapter).await;
        });

        Self {
            rest_client,
            tob_reader: reader,
            pairs_converter,
        }
    }

    async fn get_pairs_converter(
        trading_pairs: &HashSet<TradingPair>,
        rest_client: C,
    ) -> PairsConverter {
        let definitions = rest_client.get_exchange_information().await.unwrap();
        let definitions: HashSet<(String, TradingPair, TradingConstraints)> = definitions
            .into_iter()
            .filter(|(_, pair, _)| trading_pairs.contains(pair))
            .collect();

        let symbols: Vec<String> = definitions
            .iter()
            .map(|(symbol, _, _)| symbol.clone())
            .collect();
        let fees = rest_client
            .query_symbol_commissions(&symbols)
            .await
            .unwrap();

        let pair_to_definition = definitions
            .into_iter()
            .map(|(symbol, pair, constraints)| {
                (
                    pair,
                    PairDefinition {
                        fees: fees.get(&symbol).unwrap().clone(),
                        symbol,
                        constraints,
                    },
                )
            })
            .collect();
        PairsConverter::new(pair_to_definition)
    }
}
impl<C: MexcRestClient + Clone + Send + Sync> Exchange for Mexc<C> {
    async fn get_funds(&self) -> Result<HashMap<String, Funds>> {
        self.rest_client.get_account_information().await
    }

    fn get_pair_definition(&self, trading_pair: &TradingPair) -> Result<PairDefinition> {
        self.pairs_converter.get_pair_definition(trading_pair)
    }

    fn get_quote(&self, pair: &TradingPair) -> Result<TopOfBook> {
        Ok(self.tob_reader.read(&pair)?)
    }

    async fn execute_order(&self, pair: &TradingPair, quantity: Decimal) -> Result<TradeBreakdown> {
        let symbol = self.pairs_converter.get_pair_as_str(pair)?;
        let client_order_id = uuid::Uuid::new_v4().simple().to_string();
        let order_id = self
            .rest_client
            .place_order(&symbol, quantity, &client_order_id)
            .await?;

        loop {
            let is_complete = self
                .rest_client
                .is_order_complete(&symbol, &order_id)
                .await?;

            if is_complete {
                let fills = self.rest_client.get_fills(&symbol, &order_id).await?;

                let (total_base_qty, total_quote_qty, total_commission) = fills.iter().fold(
                    (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO),
                    |(base_qty, quote_qty, commission), fill| {
                        (
                            base_qty + fill.base_qty,
                            quote_qty + fill.quote_qty,
                            commission + fill.commission,
                        )
                    },
                );

                let sign = if quantity < Decimal::ZERO {
                    dec!(-1)
                } else {
                    dec!(1)
                };
                return Ok(TradeBreakdown {
                    base_qty: total_base_qty * sign,
                    quote_qty: total_quote_qty * -sign,
                    fee: total_commission,
                    fee_coin: fills[0].commission_asset.clone(),
                });
            }

            tokio::time::sleep(tokio::time::Duration::from_secs(2)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::mexc::rest_client::api_get_fills::TradeFill;
    use crate::exchanges::mexc::rest_client::MockMexcRestClient;
    use crate::types::funds::Funds;
    use crate::types::pair_definition::{PairDefinition, TradingConstraints, TradingFees};
    use crate::types::trading_pair::TradingPair;
    use rust_decimal_macros::dec;
    use std::collections::{HashMap, HashSet};
    // ── get_funds ─────────────────────────────────────────────────────────────

    #[tokio::test]
    async fn get_funds_returns_accounts() {
        let mut mock = base_mock();
        mock.expect_get_account_information()
            .returning(|| Ok(HashMap::from([("BTC".into(), btc_funds())])));

        let mexc = make_mexc(mock, &[btc_usdt()]).await;
        let funds = mexc.get_funds().await.unwrap();

        assert_eq!(funds["BTC"], btc_funds());
    }

    #[tokio::test]
    async fn get_funds_propagates_error() {
        let mut mock = base_mock();
        mock.expect_get_account_information()
            .returning(|| Err(anyhow::anyhow!("network error")));

        let mexc = make_mexc(mock, &[btc_usdt()]).await;
        assert!(mexc.get_funds().await.is_err());
    }

    // ── get_pair_definition ───────────────────────────────────────────────────

    #[tokio::test]
    async fn get_pair_definition_returns_definition_for_known_pair() {
        let mexc = make_mexc(base_mock(), &[btc_usdt()]).await;

        let def = mexc.get_pair_definition(&btc_usdt()).unwrap();

        assert_eq!(def, btc_usdt_definition());
    }

    #[tokio::test]
    async fn get_pair_definition_errors_for_unknown_pair() {
        let mexc = make_mexc(base_mock(), &[btc_usdt()]).await;

        let result = mexc.get_pair_definition(&TradingPair::new("ETH", "USDT"));

        assert!(result.is_err());
    }

    // ── get_quote ─────────────────────────────────────────────────────────────

    #[tokio::test]
    async fn get_quote_returns_top_of_book() {
        let mexc = make_mexc(base_mock(), &[btc_usdt()]).await;

        let result = mexc.get_quote(&btc_usdt());

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn get_quote_errors_for_unknown_pair() {
        let mexc = make_mexc(base_mock(), &[btc_usdt()]).await;

        let result = mexc.get_quote(&TradingPair::new("ETH", "USDT"));

        assert!(result.is_err());
    }

    // ── execute_order ─────────────────────────────────────────────────────────

    #[tokio::test]
    async fn execute_order_buy_aggregates_fills_correctly() {
        let mut mock = base_mock();
        mock.expect_place_order()
            .returning(|_, _, _| Ok("order-1".into()));
        mock.expect_is_order_complete().returning(|_, _| Ok(true));
        mock.expect_get_fills().returning(|_, _| Ok(two_fills()));

        let mexc = make_mexc(mock, &[btc_usdt()]).await;
        let breakdown = mexc.execute_order(&btc_usdt(), dec!(1.0)).await.unwrap();

        // two fills: (0.6 base, 18000 quote, 9 fee) + (0.4 base, 12000 quote, 6 fee)
        assert_eq!(breakdown.base_qty, dec!(1.0));
        assert_eq!(breakdown.quote_qty, dec!(-30000));
        assert_eq!(breakdown.fee, dec!(15));
        assert_eq!(breakdown.fee_coin, "USDT");
    }

    #[tokio::test]
    async fn execute_order_sell_flips_signs() {
        let mut mock = base_mock();
        mock.expect_place_order()
            .returning(|_, _, _| Ok("order-2".into()));
        mock.expect_is_order_complete().returning(|_, _| Ok(true));
        mock.expect_get_fills().returning(|_, _| Ok(two_fills()));

        let mexc = make_mexc(mock, &[btc_usdt()]).await;
        let breakdown = mexc.execute_order(&btc_usdt(), dec!(-1.0)).await.unwrap();

        assert_eq!(breakdown.base_qty, dec!(-1.0)); // sold
        assert_eq!(breakdown.quote_qty, dec!(30000)); // received quote
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn execute_order_polls_until_complete() {
        let mut mock = base_mock();
        mock.expect_place_order()
            .returning(|_, _, _| Ok("order-3".into()));

        mock.expect_is_order_complete()
            .once()
            .returning(|_, _| Ok(false));
        mock.expect_is_order_complete()
            .once()
            .returning(|_, _| Ok(false));
        mock.expect_is_order_complete()
            .once()
            .returning(|_, _| Ok(true));

        mock.expect_get_fills().returning(|_, _| Ok(two_fills()));

        let mexc = make_mexc(mock, &[btc_usdt()]).await;
        let breakdown = mexc.execute_order(&btc_usdt(), dec!(1.0)).await.unwrap();

        assert_eq!(breakdown.base_qty, dec!(1.0));
    }

    #[tokio::test]
    async fn execute_order_propagates_place_order_error() {
        let mut mock = base_mock();
        mock.expect_place_order()
            .returning(|_, _, _| Err(anyhow::anyhow!("rejected")));

        let mexc = make_mexc(mock, &[btc_usdt()]).await;
        assert!(mexc.execute_order(&btc_usdt(), dec!(0.5)).await.is_err());
    }

    #[tokio::test]
    async fn execute_order_propagates_is_order_complete_error() {
        let mut mock = base_mock();
        mock.expect_place_order()
            .returning(|_, _, _| Ok("order-4".into()));
        mock.expect_is_order_complete()
            .returning(|_, _| Err(anyhow::anyhow!("timeout")));

        let mexc = make_mexc(mock, &[btc_usdt()]).await;
        assert!(mexc.execute_order(&btc_usdt(), dec!(0.5)).await.is_err());
    }

    #[tokio::test]
    async fn execute_order_propagates_get_fills_error() {
        let mut mock = base_mock();
        mock.expect_place_order()
            .returning(|_, _, _| Ok("order-5".into()));
        mock.expect_is_order_complete().returning(|_, _| Ok(true));
        mock.expect_get_fills()
            .returning(|_, _| Err(anyhow::anyhow!("fill fetch failed")));

        let mexc = make_mexc(mock, &[btc_usdt()]).await;
        assert!(mexc.execute_order(&btc_usdt(), dec!(0.5)).await.is_err());
    }

    // ── helpers ───────────────────────────────────────────────────────────────

    fn btc_usdt() -> TradingPair {
        TradingPair::new("BTC", "USDT")
    }

    fn btc_funds() -> Funds {
        Funds {
            free: dec!(1.5),
            locked: dec!(0),
        }
    }

    fn default_fees() -> TradingFees {
        TradingFees {
            taker_fee: dec!(0.001),
        }
    }

    fn default_constraints() -> TradingConstraints {
        TradingConstraints {
            base_min_size: dec!(0.00001),
            quote_min_size: dec!(0.1),
            base_increment: dec!(0.00001),
            quote_increment: dec!(0.01),
        }
    }

    fn btc_usdt_definition() -> PairDefinition {
        PairDefinition {
            symbol: "BTCUSDT".into(), // MEXC uses no separator
            fees: default_fees(),
            constraints: default_constraints(),
        }
    }

    /// Two partial fills that together total 1.0 BTC / 30000 USDT / 15 USDT fee.
    fn two_fills() -> Vec<TradeFill> {
        vec![
            TradeFill {
                base_qty: dec!(0.6),
                quote_qty: dec!(18000),
                commission: dec!(9),
                commission_asset: "USDT".into(),
            },
            TradeFill {
                base_qty: dec!(0.4),
                quote_qty: dec!(12000),
                commission: dec!(6),
                commission_asset: "USDT".into(),
            },
        ]
    }

    /// A mock pre-loaded with the symbol/fee data `new_with_client` fetches on startup.
    fn base_mock() -> MockMexcRestClient {
        let mut mock = MockMexcRestClient::new();

        mock.expect_clone().returning(|| {
            let mut inner = MockMexcRestClient::new();

            inner.expect_get_exchange_information().returning(|| {
                Ok(HashSet::from([(
                    "BTCUSDT".into(),
                    TradingPair::new("BTC", "USDT"),
                    TradingConstraints {
                        base_min_size: dec!(0.00001),
                        quote_min_size: dec!(0.1),
                        base_increment: dec!(0.00001),
                        quote_increment: dec!(0.01),
                    },
                )]))
            });
            inner.expect_query_symbol_commissions().returning(|_| {
                Ok(HashMap::from([(
                    "BTCUSDT".into(),
                    TradingFees {
                        taker_fee: dec!(0.001),
                    },
                )]))
            });

            inner
        });

        mock
    }

    async fn make_mexc(
        mock: MockMexcRestClient,
        pairs: &[TradingPair],
    ) -> Mexc<MockMexcRestClient> {
        let pair_set = pairs.iter().cloned().collect::<HashSet<_>>();
        Mexc::new_with_client(&pair_set, mock).await
    }
}
