//! `/api/rooms`: create, join, read, and update a shared game. The work is in
//! `boneyard_api`; this turns HTTP into it and back.

use std::time::{SystemTime, UNIX_EPOCH};

use boneyard_api::{Answer, Refused, Request, Service, refuse};
use tokio::sync::OnceCell;
use vercel_runtime::{Error, Response, ResponseBody, run, service_fn};

/// Kept while the function instance lives, so a warm read is one command.
static SERVICE: OnceCell<Service> = OnceCell::const_new();

#[tokio::main]
async fn main() -> Result<(), Error> {
    run(service_fn(handler)).await
}

async fn handler(request: vercel_runtime::Request) -> Result<Response<ResponseBody>, Error> {
    let header = |name: &str| request.headers().get(name)?.to_str().ok();
    let address = header("x-real-ip")
        .or_else(|| header("x-forwarded-for")?.split(',').next())
        .unwrap_or("unknown");
    let answer = match service().await {
        Ok(service) => {
            service
                .handle(Request {
                    method: request.method().as_str(),
                    query: request.uri().query().unwrap_or_default(),
                    token: header("x-room-token"),
                    address,
                    now_ms: now_ms(),
                })
                .await
        }
        Err(refused) => *refused,
    };
    respond(answer)
}

async fn service() -> Result<&'static Service, Refused> {
    SERVICE
        .get_or_try_init(|| async {
            // The names Vercel's Upstash integration sets.
            let url = std::env::var("REDIS_URL")
                .or_else(|_| std::env::var("KV_URL"))
                .map_err(|_| refuse(503, "rooms are not set up on this server"))?;
            Ok(Service::connect(&url).await?)
        })
        .await
}

fn respond(answer: Answer) -> Result<Response<ResponseBody>, Error> {
    let body = serde_json::to_string(&answer.reply)?;
    Ok(Response::builder()
        .status(answer.status)
        .header("content-type", "application/json")
        .header("cache-control", "no-store")
        .body(ResponseBody::from(body))?)
}

/// Milliseconds since 1970.
fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_millis() as u64)
}
