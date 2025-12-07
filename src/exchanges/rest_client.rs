use crate::exchanges::adapters::{RestAdapter, TradingPair};
use std::error::Error;
use std::marker::PhantomData;

pub struct RestClient<T: RestAdapter> {
    phantom: PhantomData<T>,
}

impl<T: RestAdapter> RestClient<T> {
    pub async fn fetch_pairs(&self) -> Result<Vec<TradingPair>, Box<dyn Error>> {
        let request_details = T::build_fetch_pairs_request()?;

        let fake_response_body = r#"[{"symbol": "BTCUSDT"}, {"symbol": "ETHUSDT"}]"#; // Fake Binance response

        let pairs = T::parse_fetch_pairs_response(fake_response_body)?;

        Ok(pairs)
    }
}
