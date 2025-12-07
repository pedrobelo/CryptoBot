use crate::exchanges::adapters::{TopOfBook, TradingPair, WebSocketAdapter};
use crate::exchanges::connectivity::error::WsError;
use crate::exchanges::connectivity::error::WsError::TopOfBooksDropped;
use crate::exchanges::connectivity::web_socket_handler::WebSocketWrapper;
use dashmap::DashMap;
use std::marker::PhantomData;
use std::sync::{Arc, Weak};
use tokio::spawn;
use tracing::{error, warn};

pub struct WsClient<A: WebSocketAdapter, W: WebSocketWrapper> {
    adapter: A,
    top_of_books: Weak<DashMap<TradingPair, TopOfBook>>,
    _connector: PhantomData<W>,
}

impl<A: WebSocketAdapter, W: WebSocketWrapper> WsClient<A, W> {
    pub fn listen(adapter: A) -> Arc<DashMap<TradingPair, TopOfBook>> {
        let top_of_books = Arc::new(DashMap::new());
        let top_of_books_clone = top_of_books.clone();

        let this = Self {
            adapter,
            top_of_books: Arc::downgrade(&top_of_books),
            _connector: PhantomData,
        };

        spawn(async move {
            loop {
                if let Err(TopOfBooksDropped) = this.connect_and_listen().await {
                    return;
                }
            }
        });

        top_of_books_clone
    }

    async fn connect_and_listen(&self) -> Result<(), WsError> {
        let mut connector = W::connect(
            self.adapter.get_ws_url(),
            self.adapter.get_subscription_message(),
        )
        .await?;

        loop {
            let msg = connector.next_event().await?;
            match self.adapter.parse_message(&msg) {
                Ok(Some((trading_pair, top_of_book))) => {
                    let top_of_books = self.get_top_of_books()?;
                    top_of_books.insert(trading_pair, top_of_book);
                }
                Ok(None) => {
                    warn!("Discarded message from ws {msg:?}");
                }
                Err(e) => {
                    error!("ws task exited: {e}");
                    break;
                }
            }
        }

        let top_of_books = self.get_top_of_books()?;
        top_of_books.clear();

        Ok(())
    }

    fn get_top_of_books(&self) -> Result<Arc<DashMap<TradingPair, TopOfBook>>, WsError> {
        self.top_of_books.upgrade().ok_or(TopOfBooksDropped)
    }
}
