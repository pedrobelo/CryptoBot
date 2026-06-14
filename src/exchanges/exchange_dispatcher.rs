use crate::exchanges::exchange::Exchange;
use crate::exchanges::kucoin::Kucoin;
use crate::exchanges::mexc::Mexc;
use crate::exchanges::types::top_of_book::TopOfBook;
use crate::exchanges::ExchangeName;
use crate::types::funds::Funds;
use crate::types::pair_definition::PairDefinition;
use crate::types::trade::{MarketId, TradeBreakdown};
use anyhow::Result;
use rust_decimal::Decimal;
use std::collections::HashMap;

macro_rules! define_dispatcher {
    ( $( $variant:ident => $field:ident : $type:ty ),* $(,)? ) => {

        pub struct ExchangeDispatcher {
            $( $field: $type, )*
        }

        impl ExchangeDispatcher {
            pub async fn get_funds(&self, market_id: MarketId) -> Result<HashMap<String, Funds>> {
                match market_id.exchange {
                    $( ExchangeName::$variant => self.$field.get_funds().await, )*
                }
            }

            pub fn get_pair_definition(&self, market_id: MarketId) -> Result<PairDefinition> {
                match market_id.exchange {
                    $( ExchangeName::$variant => self.$field.get_pair_definition(&market_id.pair), )*
                }
            }

            pub fn get_quote(&self, market_id: MarketId) -> Result<TopOfBook> {
                match market_id.exchange {
                    $( ExchangeName::$variant => self.$field.get_quote(&market_id.pair), )*
                }
            }

            pub async fn execute_order(
                &self,
                market_id: MarketId,
                quantity: Decimal,
            ) -> Result<TradeBreakdown> {
                match market_id.exchange {
                    $( ExchangeName::$variant => self.$field.execute_order(&market_id.pair, quantity).await, )*
                }
            }
        }
    };
}

define_dispatcher! {
    Kucoin => kucoin: Kucoin,
    Mexc   => mexc:   Mexc,
}
