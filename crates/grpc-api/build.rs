fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_build::configure()
        .build_server(true)
        .build_client(true)
        .compile(
            &[
                "proto/transaction.proto",
                "proto/account.proto",
                "proto/audit.proto",
            ],
            &["proto"],
        )?;
    Ok(())
}
