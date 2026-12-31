//! `/api/health`: reports the engine version the server was built with.

use serde_json::{Value, json};
use vercel_runtime::{Error, Request, run, service_fn};

#[tokio::main]
async fn main() -> Result<(), Error> {
    run(service_fn(handler)).await
}

async fn handler(_request: Request) -> Result<Value, Error> {
    Ok(body())
}

fn body() -> Value {
    json!({ "version": engine::version() })
}

#[cfg(test)]
mod tests {
    #[test]
    fn health_reports_the_engine_version() {
        assert_eq!(super::body()["version"], engine::version());
    }
}
