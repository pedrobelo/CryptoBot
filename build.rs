use std::io::Result;

fn main() -> Result<()> {
    // Explicitly set PROTOC path for Windows
    std::env::set_var("PROTOC", r"C:\ProgramData\chocolatey\bin\protoc.exe");

    // Verify it's set
    println!("cargo:warning=PROTOC set to: {:?}", std::env::var("PROTOC"));

    // Configure prost-build
    let mut config = prost_build::Config::new();

    // Optional: customize the generated code
    config.bytes(&["."]);

    // Compile all proto files
    config.compile_protos(
        &[
            "mexc-proto/PushDataV3ApiWrapper.proto",
            "mexc-proto/PublicBookTickerV3Api.proto",
        ],
        &["mexc-proto/"],
    )?;

    Ok(())
}
