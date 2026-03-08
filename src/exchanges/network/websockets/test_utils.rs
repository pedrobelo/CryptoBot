#[cfg(test)]
pub mod test_utils {
    use futures_util::{SinkExt, StreamExt};
    use std::time::Duration;
    use tokio::net::TcpListener;
    use tokio::sync::mpsc;
    use tokio::time::sleep;
    use tokio_tungstenite::accept_async;
    use tungstenite::Message;

    pub struct WebSocketServer {
        pub rx: mpsc::UnboundedReceiver<Message>,
        pub tx: mpsc::UnboundedSender<Message>,
    }

    impl WebSocketServer {
        pub async fn new() -> (String, WebSocketServer) {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let url = format!("ws://{}", addr);

            let (msg_tx, msg_rx) = mpsc::unbounded_channel();
            let (send_tx, mut send_rx) = mpsc::unbounded_channel();

            tokio::spawn(async move {
                let (stream, _) = listener.accept().await.unwrap();
                let ws = accept_async(stream).await.unwrap();
                let (mut tx, mut rx) = ws.split();

                tokio::spawn(async move {
                    while let Some(Ok(msg)) = rx.next().await {
                        let _ = msg_tx.send(msg);
                    }
                });

                tokio::spawn(async move {
                    while let Some(msg) = send_rx.recv().await {
                        let _ = tx.send(msg).await;
                    }
                });
            });

            (
                url,
                Self {
                    rx: msg_rx,
                    tx: send_tx,
                },
            )
        }

        pub async fn assert_received(&mut self, msg: Message) {
            sleep(Duration::from_millis(100)).await;
            assert_eq!(1, self.rx.len());
            assert_eq!(msg, self.rx.try_recv().unwrap());
        }

        pub async fn send(&mut self, msg: Message) {
            let _ = self.tx.send(msg);
            sleep(Duration::from_millis(100)).await;
        }
    }
}
