use crate::exchanges::exchange_error::ExchangeError;
use crate::exchanges::network::ws_adapter::WsAdapter;
use crate::exchanges::network::ws_connection::{WsConnection, WsConnectionImpl};
use tokio::spawn;

pub fn stream_data<A: WsAdapter>(adapter: A) {
    start_websocket_task::<A, WsConnectionImpl>(adapter);
}

fn start_websocket_task<A: WsAdapter, C: WsConnection>(adapter: A) {
    spawn(async move {
        loop {
            if let Err(ExchangeError::Dropped) = connect_and_process::<A, C>(&adapter).await {
                return;
            }
        }
    });
}

async fn connect_and_process<A: WsAdapter, C: WsConnection>(
    adapter: &A,
) -> Result<(), ExchangeError> {
    adapter.initialize();

    let mut connector =
        C::connect(adapter.get_ws_url(), adapter.get_subscription_message()).await?;

    let result: Result<(), ExchangeError> = async {
        loop {
            let msg = connector.next_event().await?;
            adapter.handle_message(&msg)?;
        }
    }
    .await;

    adapter.shutdown();

    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::network::types::WsMessage;
    use std::sync::{Arc, Mutex};

    const WS_URL: &str = "ws://test";
    const SUBSCRIPTION: &str = "subscription";

    const TEXT: &str = "text";
    const BINARY: &str = "binary";

    #[derive(Clone)]
    struct MockAdapter {
        initialize_count: Arc<Mutex<u32>>,
        shutdown_count: Arc<Mutex<u32>>,
        handle_message_results: Arc<Mutex<Vec<(WsMessage, Result<(), ExchangeError>)>>>,
    }

    impl MockAdapter {
        fn new(results: Vec<(WsMessage, Result<(), ExchangeError>)>) -> Self {
            Self {
                initialize_count: Arc::new(Mutex::new(0)),
                shutdown_count: Arc::new(Mutex::new(0)),
                handle_message_results: Arc::new(Mutex::new(results)),
            }
        }
    }

    impl WsAdapter for MockAdapter {
        fn initialize(&self) {
            *self.initialize_count.lock().unwrap() += 1;
        }

        fn shutdown(&self) {
            *self.shutdown_count.lock().unwrap() += 1;
        }

        fn get_ws_url(&self) -> String {
            WS_URL.to_string()
        }

        fn get_subscription_message(&self) -> Option<String> {
            Some(SUBSCRIPTION.to_string())
        }

        fn handle_message(&self, msg: &WsMessage) -> Result<(), ExchangeError> {
            let mut results = self.handle_message_results.lock().unwrap();
            let (expected_msg, result) = results.pop().unwrap();
            assert_eq!(&expected_msg, msg);
            result
        }
    }

    struct MockConnection {
        messages: Arc<Mutex<Vec<Result<WsMessage, ExchangeError>>>>,
    }

    impl WsConnection for MockConnection {
        async fn connect(url: String, subscription: Option<String>) -> Result<Self, ExchangeError> {
            assert_eq!(url, WS_URL);
            assert_eq!(subscription, Some(SUBSCRIPTION.to_string()));

            Ok(Self {
                messages: Arc::new(Mutex::new(vec![
                    Err(ExchangeError::Dropped),
                    Ok(WsMessage::Binary(BINARY.into())),
                    Ok(WsMessage::Text(TEXT.into())),
                ])),
            })
        }

        async fn next_event(&mut self) -> Result<WsMessage, ExchangeError> {
            self.messages.lock().unwrap().pop().unwrap()
        }
    }

    struct MockErroredConnection {
        messages: Arc<Mutex<Vec<Result<WsMessage, ExchangeError>>>>,
    }

    impl WsConnection for MockErroredConnection {
        async fn connect(url: String, subscription: Option<String>) -> Result<Self, ExchangeError> {
            assert_eq!(url, WS_URL);
            assert_eq!(subscription, Some(SUBSCRIPTION.to_string()));

            Ok(Self {
                messages: Arc::new(Mutex::new(vec![Err(ExchangeError::WsTimeout)])),
            })
        }

        async fn next_event(&mut self) -> Result<WsMessage, ExchangeError> {
            self.messages.lock().unwrap().pop().unwrap()
        }
    }

    #[tokio::test]
    async fn test_connection_succeeds_gets_2_messages_and_is_dropped() {
        let adapter = MockAdapter::new(vec![
            (WsMessage::Binary(BINARY.into()), Ok(())),
            (WsMessage::Text(TEXT.into()), Ok(())),
        ]);

        start_websocket_task::<_, MockConnection>(adapter.clone());

        // Allow the spawned task to run
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        assert_eq!(*adapter.initialize_count.lock().unwrap(), 1);
        assert_eq!(*adapter.shutdown_count.lock().unwrap(), 1);

        // All expected messages should have been consumed
        assert!(adapter.handle_message_results.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_adapter_is_dropped_as_first_error() {
        let adapter = MockAdapter::new(vec![(
            WsMessage::Text(TEXT.into()),
            Err(ExchangeError::Dropped),
        )]);

        start_websocket_task::<_, MockConnection>(adapter.clone());

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        // Only one connection attempt
        assert_eq!(*adapter.initialize_count.lock().unwrap(), 1);
        assert_eq!(*adapter.shutdown_count.lock().unwrap(), 1);

        assert!(adapter.handle_message_results.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_adapter_returns_error_then_drops() {
        let adapter = MockAdapter::new(vec![
            (WsMessage::Text(TEXT.into()), Err(ExchangeError::Dropped)),
            (WsMessage::Text(TEXT.into()), Err(ExchangeError::WsTimeout)),
        ]);

        start_websocket_task::<_, MockConnection>(adapter.clone());

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        assert_eq!(*adapter.initialize_count.lock().unwrap(), 2);
        assert_eq!(*adapter.shutdown_count.lock().unwrap(), 2);

        assert!(adapter.handle_message_results.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn test_connection_errors() {
        let adapter = MockAdapter::new(vec![]);

        let result = connect_and_process::<_, MockErroredConnection>(&adapter).await;

        assert!(matches!(result, Err(ExchangeError::WsTimeout)));

        assert_eq!(*adapter.initialize_count.lock().unwrap(), 1);
        assert_eq!(*adapter.shutdown_count.lock().unwrap(), 1);

        assert!(adapter.handle_message_results.lock().unwrap().is_empty());
    }
}
