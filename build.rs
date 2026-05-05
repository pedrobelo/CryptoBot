use std::io::Result;

fn main() -> Result<()> {
    let mut config = prost_build::Config::new();
    config.bytes(&["."]);

    config.compile_protos(
        &[
            "mexc-proto/PushDataV3ApiWrapper.proto",
            "mexc-proto/PublicBookTickerV3Api.proto",
            "mexc-proto/PrivateOrdersV3Api.proto",
        ],
        &["mexc-proto/"],
    )?;

    Ok(())
}
