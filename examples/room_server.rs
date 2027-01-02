//! The room service over plain HTTP on this machine, for the browser tests and
//! `trunk serve`. It starts a Redis server of its own, so `redis-server` must
//! be installed. Not deployed: Vercel runs `api/rooms.rs`.
//!
//! `cargo run --example room_server`, then it listens on 127.0.0.1:8787.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use boneyard_api::{Request, Service};
use tokio::runtime::Handle;

const ADDRESS: &str = "127.0.0.1:8787";

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Taken first, so a second copy stops before it starts a Redis server.
    let listener = TcpListener::bind(ADDRESS)?;
    let folder = std::env::temp_dir().join(format!("boneyard-rooms-{}", std::process::id()));
    std::fs::create_dir_all(&folder)?;
    let socket = folder.join("socket");
    // It is told to stop when this program does, by its input closing.
    let _redis = Command::new("sh")
        .args([
            "-c",
            "redis-server --port 0 --save '' --unixsocket \"$1\" --dir \"$2\" & \
             read _; kill $!; rm -rf \"$2\"",
        ])
        .arg("sh")
        .arg(&socket)
        .arg(&folder)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()?;
    let url = format!("redis+unix://{}", socket.display());
    let mut service = Service::connect(&url).await;
    for _ in 0..200 {
        if service.is_ok() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
        service = Service::connect(&url).await;
    }
    let service = service?;
    println!("rooms at http://{ADDRESS}/api/rooms");

    let runtime = Handle::current();
    for stream in listener.incoming().flatten() {
        let (service, runtime) = (service.clone(), runtime.clone());
        std::thread::spawn(move || {
            // A browser that gives up is no concern of the server's.
            let _ = answer(stream, &service, &runtime);
        });
    }
    Ok(())
}

/// Reads one request, answers it, and closes the connection.
fn answer(stream: TcpStream, service: &Service, runtime: &Handle) -> std::io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut reader = BufReader::new(stream.try_clone()?).take(16 * 1024);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut words = line.split_whitespace();
    let method = words.next().unwrap_or_default().to_string();
    let target = words.next().unwrap_or_default().to_string();
    let mut token = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("x-room-token")
        {
            token = Some(value.trim().to_string());
        }
    }

    let (status, body) = if method == "OPTIONS" {
        (204, String::new())
    } else {
        // Each request counts as from somewhere new, so that tests are never
        // refused for opening many rooms.
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let address = NEXT.fetch_add(1, Ordering::Relaxed).to_string();
        let answer = runtime.block_on(service.handle(Request {
            method: &method,
            query: target.split_once('?').map_or("", |(_, query)| query),
            token: token.as_deref(),
            address: &address,
            now_ms: now_ms(),
        }));
        (answer.status, serde_json::to_string(&answer.reply)?)
    };
    // The browser tests are served from another port, so it must be allowed.
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status} Answer\r\n\
         content-type: application/json\r\n\
         content-length: {}\r\n\
         cache-control: no-store\r\n\
         access-control-allow-origin: *\r\n\
         access-control-allow-methods: GET, POST\r\n\
         access-control-allow-headers: x-room-token\r\n\
         connection: close\r\n\r\n{body}",
        body.len()
    )
}

/// Milliseconds since 1970.
fn now_ms() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |time| time.as_millis() as u64)
}
