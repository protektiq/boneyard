//! The room service against a real Redis server, which each test starts for
//! itself on a socket of its own. Needs `redis-server` on the path.

use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use boneyard_api::{Answer, CREATES_PER_HOUR, ROOM_SECONDS, Request, Service};
use engine::{Difficulty, GENERATOR_VERSION, generate};

struct Redis {
    server: Child,
    folder: PathBuf,
}

impl Redis {
    async fn start() -> Redis {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let folder = std::env::temp_dir().join(format!("boneyard-{}-{number}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let server = Command::new("redis-server")
            .args(["--port", "0", "--save", "", "--unixsocket"])
            .arg(folder.join("socket"))
            .arg("--dir")
            .arg(&folder)
            .stdout(Stdio::null())
            .spawn()
            .expect("redis-server must be installed to test the room service");
        let redis = Redis { server, folder };
        for _ in 0..200 {
            if Service::connect(&redis.url()).await.is_ok() {
                return redis;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        panic!("redis-server did not start");
    }

    fn url(&self) -> String {
        format!("redis+unix://{}", self.folder.join("socket").display())
    }

    async fn service(&self) -> Service {
        Service::connect(&self.url()).await.unwrap()
    }

    /// A connection beside the service's, to look at what it did.
    async fn look(&self) -> redis::aio::MultiplexedConnection {
        let client = redis::Client::open(self.url()).unwrap();
        client.get_multiplexed_async_connection().await.unwrap()
    }
}

impl Drop for Redis {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

async fn get(service: &Service, query: &str) -> Answer {
    service
        .handle(Request {
            method: "GET",
            query,
            token: None,
            address: "192.0.2.1",
        })
        .await
}

async fn post(service: &Service, query: &str, token: Option<&str>) -> Answer {
    service
        .handle(Request {
            method: "POST",
            query,
            token,
            address: "192.0.2.1",
        })
        .await
}

fn create_query() -> String {
    // The name is "Ann" in hexadecimal.
    format!(
        "action=create&seed=7&difficulty=easy&generator_version={GENERATOR_VERSION}&name=416e6e"
    )
}

/// A room with one player: its ID and that player's token.
async fn create(service: &Service) -> (String, String) {
    let answer = post(service, &create_query(), None).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    assert_eq!(answer.reply.seat, Some(0));
    (answer.reply.id.unwrap(), answer.reply.token.unwrap())
}

fn turn(id: &str, version: u64, domino: usize) -> String {
    format!("action=update&id={id}&version={version}&move=rotate&domino={domino}")
}

#[tokio::test]
async fn a_room_is_created_joined_read_and_updated() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, ann) = create(&service).await;
    assert_eq!(id.len(), 32);
    assert_eq!(ann.len(), 32);
    assert_ne!(id, create(&service).await.0);

    let joined = post(&service, &format!("action=join&id={id}&name=426f"), None).await;
    assert_eq!(joined.status, 200);
    assert_eq!(joined.reply.seat, Some(1));
    let bob = joined.reply.token.unwrap();
    assert_ne!(ann, bob);
    let full = post(&service, &format!("action=join&id={id}&name=426f"), None).await;
    assert_eq!(full.status, 409);
    assert!(full.reply.token.is_none());

    let updated = post(&service, &turn(&id, 2, 1), Some(&bob)).await;
    assert_eq!(updated.status, 200, "{updated:?}");
    assert_eq!(updated.reply.room.as_ref().unwrap().version, 3);

    let read = get(&service, &format!("id={id}")).await;
    assert_eq!(read.status, 200);
    let room = read.reply.room.unwrap();
    assert_eq!((room.version, room.names.len()), (3, 2));
    let puzzle = generate(7, Difficulty::Easy, GENERATOR_VERSION).unwrap();
    assert_eq!(
        room.game(&puzzle).unwrap().facing(1),
        Some(engine::Direction::Down)
    );
    assert!(read.reply.token.is_none());
}

#[tokio::test]
async fn a_read_of_the_version_held_says_no_change() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, _) = create(&service).await;
    let same = get(&service, &format!("id={id}&version=1")).await;
    assert_eq!(same.status, 200);
    assert!(same.reply.unchanged);
    assert!(same.reply.room.is_none());
    let older = get(&service, &format!("id={id}&version=0")).await;
    assert!(!older.reply.unchanged);
    assert!(older.reply.room.is_some());
}

#[tokio::test]
async fn a_read_costs_one_redis_command() {
    let redis = Redis::start().await;
    let (id, _) = create(&redis.service().await).await;
    let mut look = redis.look().await;

    // A cold function connects first, so that is counted with its read. A
    // warm one keeps the connection.
    for connection in ["a new", "an open"] {
        let kept = match connection {
            "an open" => {
                let service = redis.service().await;
                get(&service, &format!("id={id}")).await;
                Some(service)
            }
            _ => None,
        };
        let _: () = redis::cmd("CONFIG")
            .arg("RESETSTAT")
            .query_async(&mut look)
            .await
            .unwrap();
        for query in [format!("id={id}&version=1"), format!("id={id}")] {
            let service = match &kept {
                Some(service) => service.clone(),
                None => redis.service().await,
            };
            assert_eq!(get(&service, &query).await.status, 200);
        }
        let stats: String = redis::cmd("INFO")
            .arg("commandstats")
            .query_async(&mut look)
            .await
            .unwrap();
        let commands: Vec<(&str, u32)> = stats
            .lines()
            .filter_map(|line| line.strip_prefix("cmdstat_")?.split_once(":calls="))
            // The count's own reset.
            .filter(|(name, _)| !name.starts_with("config"))
            .map(|(name, rest)| (name, rest.split(',').next().unwrap().parse().unwrap()))
            .collect();
        println!("two reads on {connection} connection ran {commands:?}");
        assert_eq!(commands, [("get", 2)], "on {connection} connection");
    }
}

#[tokio::test]
async fn two_updates_sent_at_once_cannot_both_win() {
    let redis = Redis::start().await;
    let first = redis.service().await;
    let second = redis.service().await;
    let (id, token) = create(&first).await;
    for round in 0..50 {
        let version = 1 + round;
        let query = turn(&id, version, 0);
        let (a, b) = tokio::join!(
            post(&first, &query, Some(&token)),
            post(&second, &query, Some(&token)),
        );
        let mut statuses = [a.status, b.status];
        statuses.sort_unstable();
        assert_eq!(statuses, [200, 409], "round {round}");
        let lost = if a.status == 409 { a } else { b };
        assert_eq!(lost.reply.room.unwrap().version, version + 1);
    }
}

#[tokio::test]
async fn a_write_made_against_other_text_is_not_stored() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, _) = create(&service).await;
    let store = service.store();
    let old = store.get(&id).await.unwrap().unwrap();
    assert!(store.swap(&id, &old, "newer").await.unwrap());
    assert!(!store.swap(&id, &old, "late").await.unwrap());
    assert_eq!(store.get(&id).await.unwrap().as_deref(), Some("newer"));
    assert!(!store.swap("gone", &old, "late").await.unwrap());
}

#[tokio::test]
async fn two_players_joining_at_once_cannot_share_a_seat() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, _) = create(&service).await;
    let query = format!("action=join&id={id}&name=426f");
    let (a, b) = tokio::join!(post(&service, &query, None), post(&service, &query, None));
    let mut statuses = [a.status, b.status];
    statuses.sort_unstable();
    assert_eq!(statuses, [200, 409]);
}

#[tokio::test]
async fn illegal_and_unwelcome_moves_are_refused() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, ann) = create(&service).await;
    let update = format!("action=update&id={id}&version=1");
    for (query, token, status) in [
        (
            format!("{update}&move=place&domino=0&row=50&col=50"),
            Some(ann.as_str()),
            422,
        ),
        (
            format!("{update}&move=rotate&domino=99"),
            Some(ann.as_str()),
            422,
        ),
        (
            format!("{update}&move=remove&domino=0"),
            Some(ann.as_str()),
            422,
        ),
        (format!("{update}&move=rotate&domino=0"), None, 403),
        (format!("{update}&move=rotate&domino=0"), Some("guess"), 403),
        (
            format!("{update}&move=explode&domino=0"),
            Some(ann.as_str()),
            400,
        ),
        (
            format!("{update}&move=place&domino=0"),
            Some(ann.as_str()),
            400,
        ),
        (
            format!("{update}&move=rotate&domino=-1"),
            Some(ann.as_str()),
            400,
        ),
    ] {
        let answer = post(&service, &query, token).await;
        assert_eq!(answer.status, status, "{query}");
        assert!(answer.reply.error.is_some(), "{query}");
    }
    let read = get(&service, &format!("id={id}")).await;
    assert_eq!(read.reply.room.unwrap().version, 1);
}

#[tokio::test]
async fn bad_requests_and_missing_rooms_are_named() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let missing = "0".repeat(32);
    assert_eq!(get(&service, &format!("id={missing}")).await.status, 404);
    assert_eq!(
        post(
            &service,
            &format!("action=join&id={missing}&name=426f"),
            None
        )
        .await
        .status,
        404
    );
    for query in ["", "id=short", "id=../../etc", "action=join"] {
        assert_eq!(get(&service, query).await.status, 400, "{query}");
    }
    for query in [
        "action=create",
        "action=create&seed=1&difficulty=brutal&generator_version=2",
        "action=create&seed=1&difficulty=easy&generator_version=999",
        "action=dance",
    ] {
        assert_eq!(post(&service, query, None).await.status, 400, "{query}");
    }
    let deleted = service
        .handle(Request {
            method: "DELETE",
            query: "",
            token: None,
            address: "192.0.2.1",
        })
        .await;
    assert_eq!(deleted.status, 405);
}

#[tokio::test]
async fn rooms_last_a_day_and_an_update_does_not_extend_them() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, ann) = create(&service).await;
    let mut look = redis.look().await;
    let key = format!("room:{id}");
    let _: () = redis::cmd("EXPIRE")
        .arg(&key)
        .arg(1000)
        .query_async(&mut look)
        .await
        .unwrap();
    assert_eq!(
        post(&service, &turn(&id, 1, 0), Some(&ann)).await.status,
        200
    );
    let left: i64 = redis::cmd("TTL")
        .arg(&key)
        .query_async(&mut look)
        .await
        .unwrap();
    assert!((990..=1000).contains(&left), "{left}");

    let (other, _) = create(&service).await;
    let left: u64 = redis::cmd("TTL")
        .arg(format!("room:{other}"))
        .query_async(&mut look)
        .await
        .unwrap();
    assert_eq!(ROOM_SECONDS, 24 * 60 * 60);
    assert!(left > ROOM_SECONDS - 60 && left <= ROOM_SECONDS, "{left}");
}

#[tokio::test]
async fn creating_rooms_is_rate_limited_by_address() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    for _ in 0..CREATES_PER_HOUR {
        create(&service).await;
    }
    let refused = post(&service, &create_query(), None).await;
    assert_eq!(refused.status, 429);
    assert!(refused.reply.id.is_none());
    let elsewhere = service
        .handle(Request {
            method: "POST",
            query: &create_query(),
            token: None,
            address: "198.51.100.2",
        })
        .await;
    assert_eq!(elsewhere.status, 201);
}

#[tokio::test]
async fn a_tls_address_that_cannot_connect_is_an_error_not_a_crash() {
    // Nothing listens on port 1. What matters is that TLS is set up at all.
    assert!(
        Service::connect("rediss://user:secret@127.0.0.1:1")
            .await
            .is_err()
    );
    assert!(Service::connect("not a url").await.is_err());
}

#[tokio::test]
async fn players_are_named_and_a_token_says_which_seat_it_holds() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, ann) = create(&service).await;
    // "  Zoë " comes in trimmed.
    let joined = post(
        &service,
        &format!("action=join&id={id}&name=20205a6fc3ab20"),
        None,
    )
    .await;
    assert_eq!(joined.status, 200, "{joined:?}");
    assert_eq!(joined.reply.room.unwrap().names, ["Ann", "Zoë"]);
    let bo = joined.reply.token.unwrap();

    for (token, seat) in [
        (Some(ann.as_str()), Some(0)),
        (Some(bo.as_str()), Some(1)),
        (Some("guess"), None),
        (None, None),
    ] {
        for version in [0, 2] {
            let read = service
                .handle(Request {
                    method: "GET",
                    query: &format!("id={id}&version={version}"),
                    token,
                    address: "192.0.2.1",
                })
                .await;
            assert_eq!(read.reply.seat, seat);
        }
    }
}

#[tokio::test]
async fn a_bad_nickname_is_refused() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, _) = create(&service).await;
    let long = "41".repeat(21);
    // Missing, blank, odd, not hexadecimal, not text, a line break, too long.
    for name in ["", "2020", "4", "zz", "ff", "410a42", long.as_str()] {
        let join = format!("action=join&id={id}&name={name}");
        assert_eq!(post(&service, &join, None).await.status, 400, "{name}");
        let create =
            format!("action=create&seed=1&difficulty=easy&generator_version=2&name={name}");
        assert_eq!(post(&service, &create, None).await.status, 400, "{name}");
    }
    let read = get(&service, &format!("id={id}")).await;
    assert_eq!(read.reply.room.unwrap().names, ["Ann"]);
}

/// The updates that put each of the solution's dominoes where it belongs, each
/// with the seat whose domino it is.
fn solving_updates(puzzle: &engine::Puzzle) -> Vec<(usize, String)> {
    let mut used = vec![false; puzzle.dominoes.len()];
    let mut updates = Vec::new();
    for placed in &puzzle.solution {
        let [(a, x), (b, y)] = placed.halves();
        let index = (0..puzzle.dominoes.len())
            .find(|&i| {
                let d = puzzle.dominoes[i];
                !used[i] && ((d.first(), d.second()) == (x, y) || (d.first(), d.second()) == (y, x))
            })
            .unwrap();
        used[index] = true;
        let (first, second) = if puzzle.dominoes[index].first() == x {
            (a, b)
        } else {
            (b, a)
        };
        let turns = if second.col > first.col {
            0
        } else if second.row > first.row {
            1
        } else if second.col < first.col {
            2
        } else {
            3
        };
        let seat = engine::owner(index);
        for _ in 0..turns {
            updates.push((seat, format!("move=rotate&domino={index}")));
        }
        let (row, col) = (first.row, first.col);
        updates.push((
            seat,
            format!("move=place&domino={index}&row={row}&col={col}"),
        ));
    }
    updates
}

/// A room with both seats taken, and their tokens.
async fn pair(service: &Service) -> (String, [String; 2]) {
    let (id, ann) = create(service).await;
    let joined = post(service, &format!("action=join&id={id}&name=426f"), None).await;
    (id, [ann, joined.reply.token.unwrap()])
}

#[tokio::test]
async fn two_players_solve_a_board_and_neither_moves_the_others_dominoes() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, tokens) = pair(&service).await;
    let puzzle = generate(7, Difficulty::Easy, GENERATOR_VERSION).unwrap();
    let updates = solving_updates(&puzzle);
    assert!([0, 1].iter().all(|s| updates.iter().any(|u| u.0 == *s)));

    let mut version = 2;
    for (seat, mv) in updates {
        let query = format!("action=update&id={id}&version={version}&{mv}");
        let refused = post(&service, &query, Some(&tokens[1 - seat])).await;
        assert_eq!(refused.status, 403, "{refused:?}");
        let taken = post(&service, &query, Some(&tokens[seat])).await;
        assert_eq!(taken.status, 200, "{taken:?}");
        version = taken.reply.room.unwrap().version;
    }
    let read = get(&service, &format!("id={id}")).await;
    assert!(read.reply.room.unwrap().solved);
}

#[tokio::test]
async fn pings_reach_the_other_player() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let (id, [ann, bo]) = pair(&service).await;
    let puzzle = generate(7, Difficulty::Easy, GENERATOR_VERSION).unwrap();
    let at = puzzle.board.regions()[0].cells[0];
    let ping = format!("action=ping&id={id}");
    let cell = format!("&row={}&col={}", at.row, at.col);

    let looked = post(&service, &format!("{ping}&ping=look{cell}"), Some(&ann)).await;
    assert_eq!(looked.status, 200, "{looked:?}");
    for kind in ["turn", "nice"] {
        let sent = post(&service, &format!("{ping}&ping={kind}"), Some(&bo)).await;
        assert_eq!(sent.status, 200, "{sent:?}");
    }
    let read = get(&service, &format!("id={id}&version=2")).await;
    let pings: Vec<_> = (read.reply.room.unwrap().pings.into_iter())
        .map(|sent| (sent.seat, sent.ping))
        .collect();
    assert_eq!(
        pings,
        [(0, engine::Ping::Look(at)), (1, engine::Ping::Nice)]
    );

    for (query, token, status) in [
        (format!("{ping}&ping=nice"), None, 403),
        (format!("{ping}&ping=shout"), Some(ann.as_str()), 400),
        (format!("{ping}&ping=cell"), Some(ann.as_str()), 400),
        (format!("{ping}&ping=look&row=50&col=50"), Some(&ann), 422),
    ] {
        assert_eq!(
            post(&service, &query, token).await.status,
            status,
            "{query}"
        );
    }
}

#[tokio::test]
async fn a_room_can_be_made_on_a_world_board() {
    let redis = Redis::start().await;
    let service = redis.service().await;
    let query = "action=create&board=catacombs-1&name=416e6e";
    let answer = post(&service, query, None).await;
    assert_eq!(answer.status, 201, "{answer:?}");
    let room = answer.reply.room.unwrap();
    assert_eq!(room.world.as_deref(), Some("catacombs-1"));
    let unknown = "action=create&board=nowhere&name=416e6e";
    assert_eq!(post(&service, unknown, None).await.status, 400);
}
