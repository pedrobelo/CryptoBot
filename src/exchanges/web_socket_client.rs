use crate::exchanges::adapters::{TopOfBook, TradingPair, WebSocketAdapter};
use dashmap::DashMap;
use futures::{SinkExt, StreamExt};
use std::error::Error;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::spawn;
use tokio::task::JoinHandle;
use tokio::time::sleep;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
use tracing::{error, warn};
use tungstenite::Message;

pub struct WebSocketClient<T: WebSocketAdapter> {
    adapter: T,
    top_of_books: Arc<DashMap<TradingPair, TopOfBook>>,
    curr_handle: Option<JoinHandle<()>>,
}

impl<T: WebSocketAdapter + Clone + Send + Sync + 'static> WebSocketClient<T> {
    pub fn new(adapter: T) -> Self {
        Self {
            adapter,
            top_of_books: Arc::new(DashMap::new()),
            curr_handle: None,
        }
    }

    pub fn listen(&mut self) -> Arc<DashMap<TradingPair, TopOfBook>> {
        if self.curr_handle.is_some() {
            return self.top_of_books.clone();
        }

        let top_of_books_clone = self.top_of_books.clone();
        let adapter = self.adapter.clone();

        self.curr_handle = Some(spawn(async move {
            loop {
                if let Err(e) = Self::handle_connection(&top_of_books_clone, &adapter).await {
                    println!("Error handling connection: {}", e);
                    error!("WebSocket connection error: {e}. Reconnecting in 5s...");
                }
                sleep(Duration::from_secs(1)).await;
            }
        }));

        self.top_of_books.clone()
    }

    async fn handle_connection(
        tob: &Arc<DashMap<TradingPair, TopOfBook>>,
        adapter: &T,
    ) -> Result<(), Box<dyn Error>> {
        let (mut ws_stream, _) = connect_async(adapter.get_ws_url()).await?;
        if let Some(msg) = adapter.get_subscription_message() {
            ws_stream.send(msg.clone()).await?;
        }

        Self::process_messages(ws_stream, tob, adapter).await
    }

    async fn process_messages(
        mut ws_stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
        tob: &Arc<DashMap<TradingPair, TopOfBook>>,
        adapter: &T,
    ) -> Result<(), Box<dyn Error>> {
        while let Some(msg_result) = ws_stream.next().await {
            let msg: Message = msg_result?;

            match msg {
                Message::Text(txt) => {
                    let (pair, new_tob) = adapter.parse_message(&txt)?;
                    tob.insert(pair, new_tob);
                }
                Message::Close(_) => {
                    return Err("WebSocket closed by remote".into());
                }
                other => {
                    warn!("Unexpected WebSocket message: {:?}", other);
                }
            }
        }

        Err("WebSocket stream ended unexpectedly".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exchanges::adapters::OrderLevel;
    use futures::channel::mpsc::UnboundedSender;
    use futures::{channel::mpsc, SinkExt, StreamExt};
    use mockall::mock;
    use tokio::net::TcpListener;
    use tokio::time::{self, timeout, Duration};
    use tokio_tungstenite::accept_async;
    use tungstenite::Utf8Bytes;

    const BTC: &str = "BTC";
    const ETH: &str = "ETH";
    const USDT: &str = "USDT";

    mock! {
        pub Adapter {}

        impl Clone for Adapter {
            fn clone(&self) -> Self;
        }

        impl WebSocketAdapter for Adapter {
            fn get_ws_url(&self) -> String;
            fn get_subscription_message(&self) -> Option<Message>;
            fn parse_message(&self, msg: &Utf8Bytes) -> Result<(TradingPair, TopOfBook), Box<dyn Error>>;
        }
    }

    #[tokio::test]
    async fn test_new_creates_empty_client() {
        let mock_adapter = MockAdapter::new();
        let client = WebSocketClient::new(mock_adapter);

        assert!(client.curr_handle.is_none());
        assert_eq!(client.top_of_books.len(), 0);
    }

    #[tokio::test]
    async fn test_listen_starts_background_task() {
        let trading_pairs = vec![trading_pair(BTC, USDT)];

        let (_, mut client, _) = setup_mocks_without_parser(None).await;

        client.listen();

        assert!(client.curr_handle.is_some());
    }

    #[tokio::test]
    async fn test_listen_is_idempotent() {
        let trading_pairs = vec![trading_pair(BTC, USDT)];

        let (_, mut client, _) = setup_mocks_without_parser(None).await;

        client.listen();
        let handle1_id = client.curr_handle.as_ref().unwrap().id();

        client.listen();
        let handle2_id = client.curr_handle.as_ref().unwrap().id();

        assert_eq!(
            handle1_id, handle2_id,
            "Listen should not create a new task if one is already running"
        );
    }

    #[tokio::test]
    async fn test_listen_returns_shared_top_of_books() {
        let trading_pairs = vec![trading_pair(BTC, USDT)];

        let (_, mut client, _) = setup_mocks_without_parser(None).await;

        let _tob1 = client.listen();
        let _tob2 = client.listen();

        assert_eq!(Arc::strong_count(&client.top_of_books), 4); // client + spawned task + tob1 + tob2
    }

    #[tokio::test]
    async fn test_process_messages_handles_multiple_pairs() {
        let btc_usdt = trading_pair(BTC, USDT);
        let eth_usdt = trading_pair(ETH, USDT);

        let message_1 = message("message 1");
        let message_2 = message("message 2");

        let trading_pairs = vec![btc_usdt.clone(), eth_usdt.clone()];

        let (mut tx, mut client, _) = setup_mocks_with_parser(None, {
            let btc_usdt = btc_usdt.clone();
            let eth_usdt = eth_usdt.clone();

            let msg1 = message_1.clone();
            let msg2 = message_2.clone();

            move |message| match message {
                m if m == &msg1 => Ok((btc_usdt.clone(), top_of_book(1.0))),
                m if m == &msg2 => Ok((eth_usdt.clone(), top_of_book(2.0))),
                _ => panic!("Unexpected message!"),
            }
        })
        .await;

        let tob = client.listen();

        tx.send(Message::Text(message_1)).await.unwrap();

        sleep(Duration::from_millis(10)).await;
        assert_eq!(tob.len(), 1);
        assert!(tob.contains_key(&btc_usdt));

        tx.send(Message::Text(message_2)).await.unwrap();

        sleep(Duration::from_millis(10)).await;
        assert_eq!(tob.len(), 2);
        assert!(tob.contains_key(&btc_usdt));
        assert!(tob.contains_key(&eth_usdt));
    }

    #[tokio::test]
    async fn test_process_messages_updates_existing_entries() {
        let btc_usdt = trading_pair(BTC, USDT);

        let message_1 = message("message 1");
        let message_2 = message("message 2");

        let tob_1 = top_of_book(1.0);
        let tob_2 = top_of_book(2.0);

        let trading_pairs = vec![btc_usdt.clone()];

        let (mut tx, mut client, _) = setup_mocks_with_parser(None, {
            let btc_usdt = btc_usdt.clone();

            let tob_1 = tob_1.clone();
            let tob_2 = tob_2.clone();

            let msg1 = message_1.clone();
            let msg2 = message_2.clone();

            move |message| match message {
                m if m == &msg1 => Ok((btc_usdt.clone(), tob_1.clone())),
                m if m == &msg2 => Ok((btc_usdt.clone(), tob_2.clone())),
                _ => panic!("Unexpected message!"),
            }
        })
        .await;

        let tob = client.listen();

        tx.send(Message::Text(message_1)).await.unwrap();

        sleep(Duration::from_millis(10)).await;
        assert_eq!(tob.len(), 1);
        assert_eq!(tob.get(&btc_usdt).unwrap().clone(), tob_1);

        tx.send(Message::Text(message_2)).await.unwrap();

        sleep(Duration::from_millis(10)).await;
        assert_eq!(tob.len(), 1);
        assert_eq!(tob.get(&btc_usdt).unwrap().clone(), tob_2);
    }

    #[tokio::test]
    #[should_panic]
    async fn test_connection_sends_unexpected_subscription_message() {
        let sub_msg = Message::Text("random message".into());
        send_subscription_message(sub_msg).await;
    }

    #[tokio::test]
    async fn test_connection_sends_subscription_message() {
        let sub_msg = subscription_message();
        send_subscription_message(sub_msg).await;
    }

    async fn send_subscription_message(sub_msg: Message) {
        let (_tx, mut client, server_handle) = setup_mocks_with_parser(Some(sub_msg), |_| {
            Ok((trading_pair(BTC, USDT), top_of_book(1.0)))
        })
        .await;

        client.listen();

        if let Ok(join_result) = timeout(Duration::from_secs(1), server_handle).await {
            join_result.unwrap();
        }
    }

    // todo: test error messages and severed connections

    fn trading_pair(base: &str, quote: &str) -> TradingPair {
        TradingPair {
            base: base.into(),
            quote: quote.into(),
        }
    }

    fn top_of_book(idx: f64) -> TopOfBook {
        TopOfBook {
            best_bid: OrderLevel {
                price: idx,
                quantity: idx + 1.0,
            },
            best_ask: OrderLevel {
                price: idx + 2.0,
                quantity: idx + 3.0,
            },
        }
    }

    fn message(pair: &str) -> Utf8Bytes {
        pair.into()
    }

    fn subscription_message() -> Message {
        Message::Text("subscription_message".into())
    }

    async fn setup_mocks_without_parser(
        subscription_message: Option<Message>,
    ) -> (
        UnboundedSender<Message>,
        WebSocketClient<MockAdapter>,
        JoinHandle<()>,
    ) {
        setup_mocks(subscription_message, None).await
    }

    async fn setup_mocks_with_parser<F>(
        subscription_message: Option<Message>,
        parser: F,
    ) -> (
        UnboundedSender<Message>,
        WebSocketClient<MockAdapter>,
        JoinHandle<()>,
    )
    where
        F: Fn(&Utf8Bytes) -> Result<(TradingPair, TopOfBook), Box<dyn Error>>
            + Send
            + Sync
            + 'static,
    {
        setup_mocks(subscription_message, Some(Box::new(parser))).await
    }

    async fn setup_mocks(
        subscription_message: Option<Message>,
        parser: Option<
            Box<
                dyn Fn(&Utf8Bytes) -> Result<(TradingPair, TopOfBook), Box<dyn Error>>
                    + Send
                    + Sync
                    + 'static,
            >,
        >,
    ) -> (
        UnboundedSender<Message>,
        WebSocketClient<MockAdapter>,
        JoinHandle<()>,
    ) {
        let (ws_url, tx, server) = setup_test_server().await;

        let mut mock_adapter = MockAdapter::new();
        let mut mock_adapter_in_thread = MockAdapter::new();

        // WS URL
        mock_adapter_in_thread
            .expect_get_ws_url()
            .return_const(ws_url);

        // Subscription
        mock_adapter_in_thread
            .expect_get_subscription_message()
            .returning(move || subscription_message.clone());

        // Only set a parser expectation if provided
        if let Some(parser) = parser {
            mock_adapter_in_thread
                .expect_parse_message()
                .returning(move |msg| (parser)(msg));
        }

        // Clone behavior
        mock_adapter
            .expect_clone()
            .return_once(move || mock_adapter_in_thread);

        (tx, WebSocketClient::new(mock_adapter), server)
    }

    async fn setup_test_server() -> (String, UnboundedSender<Message>, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, mut rx) = mpsc::unbounded();

        let handle = spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let (mut ws_tx, mut ws_rx) = accept_async(stream).await.unwrap().split();

            // ----- RECEIVE TASK -----
            let recv_task = spawn(async move {
                let mut first = true;
                while let Some(msg) = ws_rx.next().await {
                    let msg = msg.unwrap();
                    if !first {
                        panic!("Received more than one message!!!");
                    }
                    assert_eq!(msg, subscription_message());
                    first = false;
                }
            });

            // ----- SEND TASK -----
            let send_task = spawn(async move {
                while let Some(msg) = rx.next().await {
                    ws_tx.send(msg).await.unwrap();
                }
            });

            tokio::try_join!(recv_task, send_task).unwrap();
        });

        (format!("ws://{}", addr), tx, handle)
    }
}
