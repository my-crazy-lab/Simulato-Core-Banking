use rest_api::{RestApiServer, RestApiConfig};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Initialize tracing
    tracing_subscriber::fmt()
        .with_target(false)
        .compact()
        .init();

    let config = RestApiConfig {
        host: "127.0.0.1".to_string(),
        port: 8080,
    };

    let server = RestApiServer::new(config);
    
    println!("Starting REST API server on http://127.0.0.1:8080");
    println!("Health check: http://127.0.0.1:8080/health");
    
    server.serve().await?;
    
    Ok(())
}
