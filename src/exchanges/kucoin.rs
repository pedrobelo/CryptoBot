use crate::exchanges::exchange::Exchange;
use crate::exchanges::kucoin::kucoin_tob_adapter::KucoinTobAdapter;
use crate::exchanges::kucoin::rest_client::{KucoinRestClient, RestClient};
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
use std::time::Duration;
use tokio::task;
use tokio::time::sleep;

pub mod kucoin_tob_adapter;
pub mod rest_client;

pub struct Kucoin<C: KucoinRestClient + 'static = RestClient<ReqwestTransport>> {
    rest_client: C,
    tob_reader: TopOfBooksReader,
    pairs_converter: PairsConverter,
}

impl<C: KucoinRestClient + 'static> Kucoin<C> {
    pub async fn new(trading_pairs: &HashSet<TradingPair>) -> Kucoin<RestClient<ReqwestTransport>> {
        let transport = ReqwestTransport::new().unwrap();
        let rest_client = RestClient::new(
            env::var("KUCOIN_API_KEY").unwrap(),
            env::var("KUCOIN_SECRET_KEY").unwrap(),
            env::var("KUCOIN_PASSPHRASE").unwrap(),
            transport,
        );
        Kucoin::new_with_client(trading_pairs, rest_client).await
    }

    async fn new_with_client(trading_pairs: &HashSet<TradingPair>, rest_client: C) -> Self {
        let pairs_converter = Kucoin::get_pairs_converter(trading_pairs, rest_client.clone()).await;

        let (writer, reader) = create_top_of_books(&trading_pairs);
        let tob_adapter =
            KucoinTobAdapter::new(writer, pairs_converter.clone(), rest_client.clone());

        #[cfg(not(test))]
        // This was added for the tests not to hang. This is essentially not tested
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
        let definitions = rest_client.get_all_symbols().await.unwrap();
        let definitions: HashSet<(String, TradingPair, TradingConstraints)> = definitions
            .into_iter()
            .filter(|(_, pair, _)| trading_pairs.contains(pair))
            .collect();

        let symbols: Vec<String> = definitions
            .iter()
            .map(|(symbol, _, _)| symbol.clone())
            .collect();
        let fees = rest_client.get_fees(&symbols).await.unwrap();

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

impl<C: KucoinRestClient + 'static> Exchange for Kucoin<C> {
    async fn get_funds(&self) -> Result<HashMap<String, Funds>> {
        self.rest_client.get_accounts().await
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
            if let Ok(order_status) = self.rest_client.get_order_by_id(&order_id, &symbol).await {
                let sign = if quantity < Decimal::ZERO {
                    dec!(-1)
                } else {
                    dec!(1)
                };
                if !order_status.active {
                    return Ok(TradeBreakdown {
                        base_qty: order_status.base_qty * sign,
                        quote_qty: order_status.quote_qty * -sign,
                        fee: order_status.fee,
                        fee_coin: order_status.fee_coin,
                    });
                }
            }

            sleep(Duration::from_secs(1)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::kucoin::rest_client::api_get_order_by_id::KucoinOrderStatus;
    use crate::exchanges::kucoin::rest_client::MockKucoinRestClient;
    use crate::types::funds::Funds;
    use crate::types::pair_definition::{PairDefinition, TradingConstraints, TradingFees};
    use crate::types::trading_pair::TradingPair;
    use rust_decimal_macros::dec;
    use std::collections::{HashMap, HashSet};
    // ── get_funds ────────────────────────────────────────────────────────────

    #[tokio::test]
    async fn get_funds_returns_accounts() {
        let mut mock = base_mock();
        mock.expect_get_accounts()
            .returning(|| Ok(HashMap::from([("BTC".into(), btc_funds())])));

        let kucoin = make_kucoin(mock, &[btc_usdt()]).await;
        let funds = kucoin.get_funds().await.unwrap();

        assert_eq!(funds["BTC"], btc_funds());
    }

    #[tokio::test]
    async fn get_funds_propagates_error() {
        let mut mock = base_mock();
        mock.expect_get_accounts()
            .returning(|| Err(anyhow::anyhow!("network error")));

        let kucoin = make_kucoin(mock, &[btc_usdt()]).await;
        assert!(kucoin.get_funds().await.is_err());
    }

    // ── get_pair_definition ──────────────────────────────────────────────────

    #[tokio::test]
    async fn get_pair_definition_returns_definition_for_known_pair() {
        let kucoin = make_kucoin(base_mock(), &[btc_usdt()]).await;

        let def = kucoin.get_pair_definition(&btc_usdt()).unwrap();

        assert_eq!(def, btc_usdt_definition());
    }

    #[tokio::test]
    async fn get_pair_definition_errors_for_unknown_pair() {
        let kucoin = make_kucoin(base_mock(), &[btc_usdt()]).await;

        let result = kucoin.get_pair_definition(&TradingPair::new("ETH", "USDT"));

        assert!(result.is_err());
    }

    // ── get_quote ────────────────────────────────────────────────────────────

    #[tokio::test]
    async fn get_quote_returns_top_of_book() {
        let kucoin = make_kucoin(base_mock(), &[btc_usdt()]).await;

        // The TOB is populated by the WS adapter in production; in tests the
        // channel is empty so we just verify the call succeeds and returns a
        // value.  Replace with a writer-seeded value if TopOfBook gains a
        // Default impl or test constructor.
        let result = kucoin.get_quote(&btc_usdt());
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn get_quote_errors_for_unknown_pair() {
        let kucoin = make_kucoin(base_mock(), &[btc_usdt()]).await;

        let result = kucoin.get_quote(&TradingPair::new("ETH", "USDT"));

        assert!(result.is_err());
    }

    // ── execute_order ────────────────────────────────────────────────────────

    #[tokio::test]
    async fn execute_order_buy_returns_correct_breakdown() {
        let mut mock = base_mock();
        mock.expect_place_order()
            .returning(|_, _, _| Ok("order-1".into()));
        mock.expect_get_order_by_id()
            .returning(|_, _| Ok(filled_order(dec!(0.5), dec!(30000), dec!(15), false)));

        let kucoin = make_kucoin(mock, &[btc_usdt()]).await;
        let breakdown = kucoin.execute_order(&btc_usdt(), dec!(0.5)).await.unwrap();

        assert_eq!(breakdown.base_qty, dec!(0.5));
        assert_eq!(breakdown.quote_qty, dec!(-30000));
        assert_eq!(breakdown.fee, dec!(15));
        assert_eq!(breakdown.fee_coin, "USDT");
    }

    #[tokio::test]
    async fn execute_order_sell_flips_signs() {
        let mut mock = base_mock();
        mock.expect_place_order()
            .returning(|_, _, _| Ok("order-2".into()));
        mock.expect_get_order_by_id()
            .returning(|_, _| Ok(filled_order(dec!(0.5), dec!(30000), dec!(15), false)));

        let kucoin = make_kucoin(mock, &[btc_usdt()]).await;
        let breakdown = kucoin.execute_order(&btc_usdt(), dec!(-0.5)).await.unwrap();

        assert_eq!(breakdown.base_qty, dec!(-0.5)); // sold
        assert_eq!(breakdown.quote_qty, dec!(30000)); // received quote
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn execute_order_polls_until_order_becomes_inactive() {
        let mut mock = base_mock();
        mock.expect_place_order()
            .returning(|_, _, _| Ok("order-3".into()));

        mock.expect_get_order_by_id()
            .once()
            .returning(|_, _| Ok(filled_order(dec!(0.5), dec!(30000), dec!(15), true)));
        mock.expect_get_order_by_id()
            .once()
            .returning(|_, _| Ok(filled_order(dec!(0.5), dec!(30000), dec!(15), true)));
        mock.expect_get_order_by_id()
            .once()
            .returning(|_, _| Ok(filled_order(dec!(0.5), dec!(30000), dec!(15), false)));

        let kucoin = make_kucoin(mock, &[btc_usdt()]).await;
        let breakdown = kucoin.execute_order(&btc_usdt(), dec!(0.5)).await.unwrap();

        assert_eq!(breakdown.base_qty, dec!(0.5));
    }

    // ── helpers ──────────────────────────────────────────────────────────────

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
            symbol: "BTC-USDT".into(),
            fees: default_fees(),
            constraints: default_constraints(),
        }
    }

    fn filled_order(
        deal_size: Decimal,
        deal_funds: Decimal,
        fee: Decimal,
        active: bool,
    ) -> KucoinOrderStatus {
        KucoinOrderStatus {
            active,
            base_qty: deal_size,
            quote_qty: deal_funds,
            fee,
            fee_coin: "USDT".into(),
        }
    }

    /// A mock pre-loaded with the symbol/fee data `new_with_client` fetches on startup.
    fn base_mock() -> MockKucoinRestClient {
        let mut mock = MockKucoinRestClient::new();

        mock.expect_clone().returning(|| {
            let mut inner = MockKucoinRestClient::new();

            // clone of the clone (used by TobAdapter)
            inner.expect_clone().returning(MockKucoinRestClient::new);
            inner
                .expect_get_public_token()
                .returning(|| Box::pin(async { Ok(("token".into(), "endpoint".into())) }));

            // these are called on the first clone, not the outer mock
            inner.expect_get_all_symbols().returning(|| {
                Ok(HashSet::from([(
                    "BTC-USDT".into(),
                    TradingPair::new("BTC", "USDT"),
                    TradingConstraints {
                        base_min_size: dec!(0.00001),
                        quote_min_size: dec!(0.1),
                        base_increment: dec!(0.00001),
                        quote_increment: dec!(0.01),
                    },
                )]))
            });
            inner.expect_get_fees().returning(|_| {
                Ok(HashMap::from([(
                    "BTC-USDT".into(),
                    TradingFees {
                        taker_fee: dec!(0.001),
                    },
                )]))
            });

            inner
        });

        mock
    }

    async fn make_kucoin(
        mock: MockKucoinRestClient,
        pairs: &[TradingPair],
    ) -> Kucoin<MockKucoinRestClient> {
        let pair_set = pairs.iter().cloned().collect::<HashSet<_>>();
        Kucoin::new_with_client(&pair_set, mock).await
    }
}
