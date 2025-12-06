pub mod error;
pub mod handlers;
pub mod metrics;
pub mod middleware;
pub mod observability;
pub mod routes;
pub mod server;

pub use error::{ApiError, ApiResult};
pub use metrics::{init_metrics, metrics_router};
pub use observability::{init_tracing, shutdown_tracing};
pub use server::RestApiServer;
