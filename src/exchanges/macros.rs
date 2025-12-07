#[macro_export]
macro_rules! define_exchange {
    ($name:ident) => {
        #[derive(Clone)]
        pub struct $name {
            trading_pairs: Vec<TradingPair>,
            string_to_trading_pair: HashMap<String, TradingPair>,
        }

        impl $name {
            pub fn new(trading_pairs: Vec<TradingPair>) -> Self {
                let string_to_trading_pair = trading_pairs
                    .iter()
                    .map(|pair| {
                        (
                            format!("{}{}", pair.base.to_uppercase(), pair.quote),
                            pair.clone(),
                        )
                    })
                    .collect();

                Self {
                    trading_pairs,
                    string_to_trading_pair,
                }
            }
        }
    };
}
