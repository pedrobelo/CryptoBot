use crate::exchanges::exchange_error::ExchangeError;
use crate::exchanges::network::rest_client::RestClient;
use crate::exchanges::transaction_lock::Error::{
    DroppedTransaction, PairAlreadyLocked, UnknownPair,
};
use crate::exchanges::types::TradingPair;
use std::collections::HashMap;
use std::marker::PhantomData;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::{channel, Receiver, Sender};

#[derive(Debug, Clone, PartialEq)]
struct Fill {
    price: f64,
    quantity: f64,
    is_finished: bool,
}

struct OngoingTransaction {
    order_id: String,
    sender: Sender<Fill>,
}

pub struct Locked;
pub struct OrderMade;

pub struct TransactionManager<T: RestClient> {
    rest_client: Arc<T>,
    ongoing_transactions: HashMap<TradingPair, Mutex<Option<OngoingTransaction>>>,
}

struct Transaction<'a, T: RestClient, State> {
    trading_pair: TradingPair,
    rest_client: Arc<T>,
    transaction_lock: TransactionLock<'a>,
    receiver: Receiver<Fill>,
    _state: PhantomData<State>,
}

impl<'a, T: RestClient> TransactionManager<T> {
    pub fn new(rest_client: Arc<T>, trading_pairs: Vec<TradingPair>) -> Self {
        let mut map = HashMap::new();
        for pair in trading_pairs {
            map.insert(pair, Mutex::new(None::<OngoingTransaction>));
        }

        Self {
            rest_client,
            ongoing_transactions: map,
        }
    }

    async fn acquire_lock(
        &'_ self,
        order_id: String,
        trading_pair: TradingPair,
    ) -> Result<Transaction<'_, T, Locked>, Error> {
        let guard = self
            .ongoing_transactions
            .get(&trading_pair)
            .ok_or(UnknownPair)?;

        // Will panic if lock is poisoned
        let mut lock = guard.lock().unwrap();

        if !lock.is_none() {
            return Err(PairAlreadyLocked);
        }

        let (sender, receiver) = channel::<Fill>(100);
        let ongoing_transaction = OngoingTransaction { order_id, sender };

        *lock = Some(ongoing_transaction);

        Ok(Transaction::<T, Locked> {
            trading_pair,
            rest_client: self.rest_client.clone(),
            transaction_lock: TransactionLock { guard },
            receiver,
            _state: Default::default(),
        })
    }
}

impl<'a, T: RestClient> Transaction<'a, T, Locked> {
    async fn perform_transaction(self, qty: f64) -> Result<Transaction<'a, T, OrderMade>, Error> {
        self.rest_client
            .submit_transaction(&self.trading_pair, qty)
            .await
            .map_err(|err| Error::ExchangeError(err))?;

        let Transaction {
            trading_pair,
            rest_client,
            transaction_lock,
            receiver,
            ..
        } = self;

        Ok(Transaction {
            trading_pair,
            rest_client,
            transaction_lock,
            receiver,
            _state: Default::default(),
        })
    }
}

impl<T: RestClient> Transaction<'_, T, OrderMade> {
    async fn get_next_partial_fill(&mut self) -> Result<Fill, Error> {
        // Should not be possible as we hold the write lock the whole time
        self.receiver.recv().await.ok_or(DroppedTransaction)
    }
}

struct TransactionLock<'a> {
    guard: &'a Mutex<Option<OngoingTransaction>>,
}

impl Drop for TransactionLock<'_> {
    fn drop(&mut self) {
        *self.guard.lock().unwrap() = None;
    }
}

#[derive(Debug)]
pub enum Error {
    UnknownPair,
    PairAlreadyLocked,
    DroppedTransaction,
    ExchangeError(ExchangeError),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::exchange_error::ExchangeError;
    use crate::exchanges::exchange_error::ExchangeError::Dropped;
    use crate::exchanges::network::rest_client::RestClient;
    use crate::exchanges::types::TradingPair;
    use std::sync::Arc;

    struct MockRestClient {
        /// When Some, submit_transaction returns that error. When None, it succeeds.
        fail_with: Option<ExchangeError>,
    }

    impl MockRestClient {
        fn succeeding() -> Self {
            Self { fail_with: None }
        }

        fn failing(err: ExchangeError) -> Self {
            Self {
                fail_with: Some(err),
            }
        }
    }

    impl RestClient for MockRestClient {
        async fn submit_transaction(
            &self,
            _pair: &TradingPair,
            _qty: f64,
        ) -> Result<String, ExchangeError> {
            match &self.fail_with {
                Some(err) => Err(Dropped),
                None => Ok("".into()),
            }
        }

        async fn get_completed_transaction(&self, order_id: &str) -> crate::exchanges::types::Fill {
            todo!()
        }
    }

    impl Clone for MockRestClient {
        fn clone(&self) -> Self {
            todo!()
        }
    }

    // --- Test Helpers ---

    fn manager_for(pairs: Vec<TradingPair>) -> TransactionManager<MockRestClient> {
        TransactionManager::new(Arc::new(MockRestClient::succeeding()), pairs)
    }

    fn default_manager() -> TransactionManager<MockRestClient> {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let eth_usd: TradingPair = TradingPair::new("ETH", "USD");
        manager_for(vec![btc_usd, eth_usd])
    }

    // --- acquire_lock ---

    #[tokio::test]
    async fn acquire_lock_succeeds_for_known_pair() {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let manager = default_manager();

        let result = manager.acquire_lock("order-1".to_string(), btc_usd).await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn acquire_lock_fails_for_unknown_pair() {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let manager = manager_for(vec![]);

        let result = manager.acquire_lock("order-1".to_string(), btc_usd).await;

        assert!(matches!(result, Err(UnknownPair)));
    }

    #[tokio::test]
    async fn acquire_lock_fails_when_pair_already_locked() {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let manager = default_manager();
        let _held = manager
            .acquire_lock("order-1".to_string(), btc_usd.clone())
            .await
            .unwrap();

        let result = manager.acquire_lock("order-2".to_string(), btc_usd).await;

        assert!(matches!(result, Err(PairAlreadyLocked)));
    }

    #[tokio::test]
    async fn acquire_lock_succeeds_on_different_pairs_simultaneously() {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let eth_usd: TradingPair = TradingPair::new("ETH", "USD");
        let manager = default_manager();
        let _btc = manager
            .acquire_lock("order-1".to_string(), btc_usd)
            .await
            .unwrap();

        let result = manager.acquire_lock("order-2".to_string(), eth_usd).await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn acquire_lock_succeeds_after_previous_transaction_is_dropped() {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let manager = default_manager();
        let first = manager
            .acquire_lock("order-1".to_string(), btc_usd.clone())
            .await
            .unwrap();
        drop(first);

        let result = manager.acquire_lock("order-2".to_string(), btc_usd).await;

        assert!(result.is_ok());
    }

    // --- perform_transaction ---

    #[tokio::test]
    async fn perform_transaction_succeeds() {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let manager = default_manager();

        let result = manager
            .acquire_lock("order-1".to_string(), btc_usd)
            .await
            .unwrap()
            .perform_transaction(1.0)
            .await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn perform_transaction_returns_exchange_error_on_failure() {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let client = MockRestClient::failing(Dropped); // substitute a real variant
        let manager = TransactionManager::new(Arc::new(client), vec![btc_usd.clone()]);

        let result = manager
            .acquire_lock("order-1".to_string(), btc_usd)
            .await
            .unwrap()
            .perform_transaction(1.0)
            .await;

        assert!(matches!(result, Err(Error::ExchangeError(_))));
    }

    // --- get_next_partial_fill ---

    #[tokio::test]
    async fn get_next_partial_fill_returns_fill() {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let fill = Fill {
            price: 1.0,
            quantity: 1.0,
            is_finished: true,
        };
        let manager = default_manager();
        let mut order = manager
            .acquire_lock("order-1".to_string(), btc_usd.clone())
            .await
            .unwrap()
            .perform_transaction(1.0)
            .await
            .unwrap();
        let guard = manager
            .ongoing_transactions
            .get(&btc_usd)
            .unwrap()
            .lock()
            .unwrap();

        let ongoing = guard.as_ref().unwrap();

        ongoing
            .sender
            .send(fill.clone())
            .await
            .expect("TODO: panic message");

        let result = order.get_next_partial_fill().await;

        assert_eq!(result.unwrap(), fill);
    }

    #[tokio::test]
    async fn get_next_partial_fill_drops_sender_returns_err() {
        let btc_usd: TradingPair = TradingPair::new("BTC", "USD");
        let manager = default_manager();
        let mut order = manager
            .acquire_lock("order-1".to_string(), btc_usd.clone())
            .await
            .unwrap()
            .perform_transaction(1.0)
            .await
            .unwrap();
        let mut guard = manager
            .ongoing_transactions
            .get(&btc_usd)
            .unwrap()
            .lock()
            .unwrap();

        *guard = None;

        let result = order.get_next_partial_fill().await;

        assert!(matches!(result, Err(DroppedTransaction)));
    }
}
