use crate::exchanges::types::TradingPair;
#[cfg(test)]
use mockall::automock;
use tokio::sync::mpsc::Receiver;

enum FillType {
    PARTIAL,
    FINISHED,
}

pub struct Fill {
    fill_type: FillType,
    price: f32,
    quantity: f32,
}

#[cfg_attr(test, automock)]
pub trait Exchange {
    async fn get_quote(pair: TradingPair);
    async fn submit_transaction(pair: TradingPair, quantity: f32) -> Receiver<Fill>;
    async fn get_transaction(order_id: String);
}
