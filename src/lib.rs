//! What the room function does, apart from HTTP. `api/rooms.rs` calls it, and
//! so do the tests.
//!
//! Every move goes through the engine's `Room`. A room is one Redis string, so
//! reading it is one `GET`, and it is written back only if the string is still
//! the one that was read.

use std::io::Read;
use std::time::Duration;

use engine::{
    Cell, Difficulty, GENERATOR_VERSION, Ghost, Move, NAME_LENGTH, Ping, Puzzle, Room, RoomError,
    RoomReply, World, generate, nickname,
};
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use redis::{Client, IntoConnectionInfo, RedisError};

/// How long a room is kept after it is made.
pub const ROOM_SECONDS: u64 = 24 * 60 * 60;

/// How long a finished attempt can be raced against.
pub const GHOST_SECONDS: u64 = 30 * 24 * 60 * 60;

/// The most rooms one network address may make in an hour.
pub const CREATES_PER_HOUR: u64 = 20;

const WAIT: Duration = Duration::from_secs(5);

/// The world a room's board may come from.
const CATACOMBS: &str = include_str!("../content/catacombs.json");

/// Where rooms are kept.
#[derive(Clone)]
pub struct Store {
    redis: ConnectionManager,
}

impl Store {
    async fn connect(url: &str) -> Result<Store, RedisError> {
        let info = url.into_connection_info()?;
        // Otherwise each new connection spends two commands naming itself.
        let settings = info.redis_settings().clone().set_skip_set_lib_name();
        let client = Client::open(info.set_redis_settings(settings))?;
        let config = ConnectionManagerConfig::new()
            .set_connection_timeout(Some(WAIT))
            .set_response_timeout(Some(WAIT))
            .set_number_of_retries(1);
        let redis = ConnectionManager::new_with_config(client, config).await?;
        Ok(Store { redis })
    }

    pub async fn get(&self, id: &str) -> Result<Option<String>, RedisError> {
        redis::cmd("GET")
            .arg(key(id))
            .query_async(&mut self.redis.clone())
            .await
    }

    /// Stores a new room. False if the ID is taken.
    async fn insert(&self, id: &str, text: &str) -> Result<bool, RedisError> {
        let stored: Option<String> = redis::cmd("SET")
            .arg(key(id))
            .arg(text)
            .arg("NX")
            .arg("EX")
            .arg(ROOM_SECONDS)
            .query_async(&mut self.redis.clone())
            .await?;
        Ok(stored.is_some())
    }

    /// Replaces a room only if it still reads `old`, so that of two changes
    /// made from the same room only one is kept. The room keeps its expiry.
    pub async fn swap(&self, id: &str, old: &str, new: &str) -> Result<bool, RedisError> {
        self.swap_and_keep(id, old, new, None).await
    }

    /// [`Store::swap`], storing the ghost of the room's attempt along with it,
    /// if there is one, under the room's ID.
    async fn swap_and_keep(
        &self,
        id: &str,
        old: &str,
        new: &str,
        ghost: Option<&Ghost>,
    ) -> Result<bool, RedisError> {
        let mut command = redis::cmd("EVAL");
        command
            .arg(
                "if redis.call('GET', KEYS[1]) ~= ARGV[1] then return 0 end \
                 redis.call('SET', KEYS[1], ARGV[2], 'KEEPTTL') \
                 if KEYS[2] then redis.call('SET', KEYS[2], ARGV[3], 'EX', ARGV[4]) end \
                 return 1",
            )
            .arg(if ghost.is_some() { 2 } else { 1 })
            .arg(key(id));
        if ghost.is_some() {
            command.arg(ghost_key(id));
        }
        command.arg(old).arg(new);
        if let Some(ghost) = ghost {
            command.arg(ghost.to_json()).arg(GHOST_SECONDS);
        }
        let swapped: u8 = command.query_async(&mut self.redis.clone()).await?;
        Ok(swapped == 1)
    }

    async fn get_ghost(&self, id: &str) -> Result<Option<String>, RedisError> {
        redis::cmd("GET")
            .arg(ghost_key(id))
            .query_async(&mut self.redis.clone())
            .await
    }

    /// Counts a room against an address, and returns how many it has made in
    /// the hour since its first.
    async fn count_create(&self, address: &str) -> Result<u64, RedisError> {
        redis::cmd("EVAL")
            .arg(
                "local made = redis.call('INCR', KEYS[1]) \
                 if made == 1 then redis.call('EXPIRE', KEYS[1], 3600) end return made",
            )
            .arg(1)
            .arg(format!("creates:{address}"))
            .query_async(&mut self.redis.clone())
            .await
    }
}

fn key(id: &str) -> String {
    format!("room:{id}")
}

fn ghost_key(id: &str) -> String {
    format!("ghost:{id}")
}

/// The parts of an HTTP request the service reads.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    pub method: &'a str,
    /// The part of the address after `?`. Every value is a number, a word, or
    /// hexadecimal, so none needs decoding.
    pub query: &'a str,
    /// The seat's secret, sent in a header so that it stays out of logs.
    pub token: Option<&'a str>,
    /// Where the request came from, for the rate limit.
    pub address: &'a str,
    /// The time, in milliseconds since 1970, which times the races.
    pub now_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub reply: RoomReply,
}

impl Answer {
    fn new(status: u16, reply: RoomReply) -> Answer {
        Answer { status, reply }
    }
}

/// An answer that turns a request down. Boxed, since it is the rare case and
/// an answer is large.
pub type Refused = Box<Answer>;

pub fn refuse(status: u16, message: impl ToString) -> Refused {
    let reply = RoomReply {
        error: Some(message.to_string()),
        ..RoomReply::default()
    };
    Box::new(Answer::new(status, reply))
}

impl From<RedisError> for Refused {
    fn from(error: RedisError) -> Refused {
        eprintln!("redis: {error}");
        refuse(503, "the room store is unavailable")
    }
}

#[derive(Clone)]
pub struct Service {
    store: Store,
}

impl Service {
    /// Connects to a `redis://`, `rediss://`, or `redis+unix://` address.
    pub async fn connect(url: &str) -> Result<Service, RedisError> {
        Ok(Service {
            store: Store::connect(url).await?,
        })
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    /// `GET ?id=&version=` reads a room, and `GET ?ghost=` describes a ghost.
    /// `POST ?action=` creates, joins, updates, pings, asks for a rematch, or
    /// challenges a ghost.
    pub async fn handle(&self, request: Request<'_>) -> Answer {
        let query = Query(request.query);
        let answer = match (request.method, query.get("action")) {
            ("GET", _) if query.get("ghost").is_some() => self.card(query).await,
            ("GET", _) => self.read(query, request).await,
            ("POST", Some("create")) => self.create(query, request).await,
            ("POST", Some("join")) => self.join(query, request.now_ms).await,
            ("POST", Some("update")) => self.update(query, request).await,
            ("POST", Some("rematch")) => self.rematch(query, request).await,
            ("POST", Some("ping")) => self.ping(query, request).await,
            ("POST", Some("challenge")) => self.challenge(query, request).await,
            ("POST", _) => Err(refuse(400, "unknown action")),
            _ => Err(refuse(405, "use GET or POST")),
        };
        answer.unwrap_or_else(|refused| *refused)
    }

    /// A room and the text it was read from.
    async fn load(&self, id: &str) -> Result<(Room, String), Refused> {
        let Some(text) = self.store.get(id).await? else {
            return Err(refuse(404, "there is no such room"));
        };
        let room = Room::from_json(&text).map_err(|error| {
            eprintln!("stored room: {error}");
            refuse(500, "the room cannot be read")
        })?;
        Ok((room, text))
    }

    /// A reader who sends a seat's token is also told which seat it holds.
    async fn read(&self, query: Query<'_>, request: Request<'_>) -> Result<Answer, Refused> {
        let id = query.id()?;
        let held: Option<u64> = query.optional("version")?;
        let (room, _) = self.load(id).await?;
        let seat = request.token.and_then(|token| room.seat_of(token));
        let mut reply = RoomReply {
            seat,
            ..RoomReply::default()
        };
        if held == Some(room.version()) {
            reply.unchanged = true;
        } else {
            reply.room = Some(room.view(seat, request.now_ms));
        }
        Ok(Answer::new(200, reply))
    }

    async fn load_ghost(&self, id: &str) -> Result<Ghost, Refused> {
        let Some(text) = self.store.get_ghost(id).await? else {
            return Err(refuse(404, "there is no such ghost"));
        };
        Ghost::from_json(&text).map_err(|error| {
            eprintln!("stored ghost: {error}");
            refuse(500, "the ghost cannot be read")
        })
    }

    /// Who left a ghost and how long they took, but not on which board.
    async fn card(&self, query: Query<'_>) -> Result<Answer, Refused> {
        let ghost = self.load_ghost(query.hex("ghost")?).await?;
        let reply = RoomReply {
            ghost: Some(ghost.card()),
            ..RoomReply::default()
        };
        Ok(Answer::new(200, reply))
    }

    /// On `board`, a world board's ID, or on a random board from `seed`,
    /// `difficulty`, and `generator_version`. `mode=race` makes a race, and
    /// `mode=solo` an attempt to leave a ghost, both on a random board.
    async fn create(&self, query: Query<'_>, request: Request<'_>) -> Result<Answer, Refused> {
        let mode = match query.get("mode") {
            None | Some("coop") => Mode::Coop,
            Some("race") => Mode::Race,
            Some("solo") => Mode::Solo(None, request.now_ms),
            Some(_) => return Err(refuse(400, "mode is coop, race, or solo")),
        };
        let wanted = Wanted::read(query)?;
        if !matches!(mode, Mode::Coop) && matches!(wanted, Wanted::World(..)) {
            return Err(refuse(400, "a race is on a random board"));
        }
        self.open(wanted, mode, query.name()?, request).await
    }

    /// A room to race a ghost in, on the ghost's board.
    async fn challenge(&self, query: Query<'_>, request: Request<'_>) -> Result<Answer, Refused> {
        let id = query.hex("ghost")?;
        let name = query.name()?;
        let ghost = self.load_ghost(id).await?;
        let wanted = Wanted::Random {
            seed: ghost.seed,
            difficulty: ghost.difficulty,
            version: ghost.generator_version,
        };
        let mode = Mode::Solo(Some(ghost), request.now_ms);
        self.open(wanted, mode, name, request).await
    }

    /// Makes and stores a room, with its creator in the first seat.
    async fn open(
        &self,
        wanted: Wanted,
        mode: Mode,
        name: String,
        request: Request<'_>,
    ) -> Result<Answer, Refused> {
        // Counted before the board is built, which is the costly part.
        if self.store.count_create(request.address).await? > CREATES_PER_HOUR {
            return Err(refuse(429, "too many new rooms; try again later"));
        }
        let (id, token) = (secret()?, secret()?);
        let room = wanted.room(token.clone(), &name, mode)?;
        if !self.store.insert(&id, &room.to_json()).await? {
            return Err(refuse(500, "could not make a room; try again"));
        }
        let reply = RoomReply {
            id: Some(id),
            token: Some(token),
            seat: Some(0),
            room: Some(room.view(Some(0), request.now_ms)),
            ..RoomReply::default()
        };
        Ok(Answer::new(201, reply))
    }

    async fn join(&self, query: Query<'_>, now: u64) -> Result<Answer, Refused> {
        let id = query.id()?;
        let name = query.name()?;
        let token = secret()?;
        // A move made in the meantime is no reason to turn a player away.
        for _ in 0..4 {
            let (mut room, old) = self.load(id).await?;
            let seat = room
                .join(token.clone(), &name, now)
                .map_err(|error| refusal(error, &room, None, now))?;
            if self.store.swap(id, &old, &room.to_json()).await? {
                let reply = RoomReply {
                    token: Some(token),
                    seat: Some(seat),
                    room: Some(room.view(Some(seat), now)),
                    ..RoomReply::default()
                };
                return Ok(Answer::new(200, reply));
            }
        }
        Err(refuse(409, "the room is busy; try again"))
    }

    async fn ping(&self, query: Query<'_>, request: Request<'_>) -> Result<Answer, Refused> {
        let id = query.id()?;
        let ping = query.ping()?;
        let token = request.token.unwrap_or_default();
        // Not made against a version, so a move in the meantime does not matter.
        self.change(id, request, |room| room.ping(token, ping))
            .await
    }

    async fn update(&self, query: Query<'_>, request: Request<'_>) -> Result<Answer, Refused> {
        let id = query.id()?;
        let version: u64 = query.number("version")?;
        let mv = query.mv()?;
        let token = request.token.unwrap_or_default();
        // If another change gets there between the read and the write, the move
        // is judged again against the room as it then is: a shared board's is
        // out of date, and a racer's is still good unless the race is over.
        self.change(id, request, |room| {
            room.apply(token, version, mv, request.now_ms)
        })
        .await
    }

    /// Deals a finished race a new board. `round` is the one that finished.
    async fn rematch(&self, query: Query<'_>, request: Request<'_>) -> Result<Answer, Refused> {
        let id = query.id()?;
        let round: u32 = query.number("round")?;
        let token = request.token.unwrap_or_default();
        let (room, _) = self.load(id).await?;
        // Only a player in the room may have a board built.
        if room.seat_of(token).is_none() {
            return Err(refusal(RoomError::NotSeated, &room, None, request.now_ms));
        }
        let (version, difficulty) = room.dealt_as();
        let mut seed = [0; 4];
        random(&mut seed)?;
        let puzzle = generate(u32::from_le_bytes(seed).into(), difficulty, version)
            .map_err(|error| refuse(500, error))?;
        self.change(id, request, |room| {
            room.rematch(token, round, puzzle.clone(), request.now_ms)
        })
        .await
    }

    /// Changes a stored room, starting again if someone else changes it first.
    async fn change(
        &self,
        id: &str,
        request: Request<'_>,
        make: impl Fn(&mut Room) -> Result<(), RoomError>,
    ) -> Result<Answer, Refused> {
        for _ in 0..8 {
            let (mut room, old) = self.load(id).await?;
            let seat = request.token.and_then(|token| room.seat_of(token));
            let before = room.version();
            make(&mut room).map_err(|error| refusal(error, &room, seat, request.now_ms))?;
            // A solved attempt takes no more changes, so this keeps its ghost
            // once.
            if room.version() == before
                || (self.store)
                    .swap_and_keep(id, &old, &room.to_json(), room.ghost().as_ref())
                    .await?
            {
                let reply = RoomReply {
                    room: Some(room.view(seat, request.now_ms)),
                    ..RoomReply::default()
                };
                return Ok(Answer::new(200, reply));
            }
        }
        Err(refuse(409, "the room is busy; try again"))
    }
}

/// How the players of a new room play.
enum Mode {
    Coop,
    Race,
    /// Alone from a time in milliseconds, against a ghost if one is given.
    Solo(Option<Ghost>, u64),
}

/// The board a new room is asked for.
enum Wanted {
    World(Box<World>, String),
    Random {
        seed: u64,
        difficulty: Difficulty,
        version: u32,
    },
}

impl Wanted {
    /// Checked without building anything.
    fn read(query: Query<'_>) -> Result<Wanted, Refused> {
        if let Some(id) = query.get("board") {
            let world = World::from_json(CATACOMBS).map_err(|error| {
                eprintln!("world: {error}");
                refuse(500, "the world cannot be read")
            })?;
            if world.board(id).is_none() {
                return Err(refuse(400, "there is no such board"));
            }
            return Ok(Wanted::World(Box::new(world), id.to_string()));
        }
        let seed: u64 = query.number("seed")?;
        let difficulty = match query.get("difficulty") {
            Some("easy") => Difficulty::Easy,
            Some("medium") => Difficulty::Medium,
            Some("hard") => Difficulty::Hard,
            _ => return Err(refuse(400, "difficulty is easy, medium, or hard")),
        };
        let version: u32 = query.number("generator_version")?;
        if !(1..=GENERATOR_VERSION).contains(&version) {
            return Err(refuse(400, "unknown generator version"));
        }
        Ok(Wanted::Random {
            seed,
            difficulty,
            version,
        })
    }

    /// Builds the board, and a room on it.
    fn room(self, token: String, name: &str, mode: Mode) -> Result<Room, Refused> {
        let room = match self {
            Wanted::World(world, id) => {
                let entry = world.board(&id).ok_or_else(|| refuse(400, "no board"))?;
                let built = entry.build().map_err(|error| {
                    eprintln!("world board: {error}");
                    refuse(500, "the board cannot be built")
                })?;
                Room::in_world(&id, &built, token, name)
            }
            Wanted::Random {
                seed,
                difficulty,
                version,
            } => {
                let puzzle: Puzzle =
                    generate(seed, difficulty, version).map_err(|error| refuse(400, error))?;
                match mode {
                    Mode::Coop => Room::new(puzzle, token, name),
                    Mode::Race => Room::race(puzzle, token, name),
                    Mode::Solo(ghost, now) => Room::solo(puzzle, token, name, ghost, now),
                }
            }
        };
        room.map_err(|error| refuse(400, error))
    }
}

/// A refused change. One made against an old version or board gets the room as
/// it is now, which saves the player in `seat` a read.
fn refusal(error: RoomError, room: &Room, seat: Option<usize>, now: u64) -> Refused {
    let status = match error {
        RoomError::Full | RoomError::Stale | RoomError::Round => 409,
        RoomError::NotSeated | RoomError::NotYours => 403,
        RoomError::Name => 400,
        RoomError::NotStarted
        | RoomError::Over
        | RoomError::Running
        | RoomError::NotRace
        | RoomError::NoPings
        | RoomError::OtherBoard
        | RoomError::Move(_) => 422,
    };
    let mut answer = refuse(status, error);
    if matches!(error, RoomError::Stale | RoomError::Round) {
        answer.reply.room = Some(room.view(seat, now));
    }
    answer
}

/// 128 random bits as hexadecimal, too many to guess.
fn secret() -> Result<String, Refused> {
    let mut bytes = [0; 16];
    random(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn random(bytes: &mut [u8]) -> Result<(), Refused> {
    std::fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(bytes))
        .map_err(|error| {
            eprintln!("random numbers: {error}");
            refuse(500, "could not get random numbers")
        })
}

#[derive(Clone, Copy)]
struct Query<'a>(&'a str);

impl<'a> Query<'a> {
    fn get(self, name: &str) -> Option<&'a str> {
        self.0
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .find_map(|(key, value)| (key == name).then_some(value))
    }

    fn optional<T: std::str::FromStr>(self, name: &str) -> Result<Option<T>, Refused> {
        self.get(name)
            .map(|value| {
                value
                    .parse()
                    .map_err(|_| refuse(400, format!("{name} is not a number")))
            })
            .transpose()
    }

    fn number<T: std::str::FromStr>(self, name: &str) -> Result<T, Refused> {
        self.optional(name)?
            .ok_or_else(|| refuse(400, format!("{name} is missing")))
    }

    /// A room ID, checked so that nothing else reaches the store as a key.
    fn id(self) -> Result<&'a str, Refused> {
        self.hex("id")
    }

    /// A room's ID, or a ghost's, which is the ID of the room it was made in.
    fn hex(self, name: &str) -> Result<&'a str, Refused> {
        self.get(name)
            .filter(|id| id.len() == 32 && id.bytes().all(|byte| byte.is_ascii_hexdigit()))
            .ok_or_else(|| refuse(400, format!("{name} is not an ID")))
    }

    /// A nickname, sent as the hexadecimal of its UTF-8 bytes.
    fn name(self) -> Result<String, Refused> {
        let bad = || refuse(400, RoomError::Name);
        let hex = self.get("name").ok_or_else(bad)?.as_bytes();
        // No character is longer than four bytes.
        if hex.len() > NAME_LENGTH * 8 || hex.len() % 2 != 0 {
            return Err(bad());
        }
        let digit = |byte: u8| char::from(byte).to_digit(16);
        let bytes = (hex.as_chunks::<2>().0.iter())
            .map(|&[high, low]| u8::try_from(digit(high)? * 16 + digit(low)?).ok())
            .collect::<Option<Vec<u8>>>()
            .ok_or_else(bad)?;
        let text = String::from_utf8(bytes).map_err(|_| bad())?;
        nickname(&text).map_err(|_| bad())
    }

    /// `look` and `cell` point at `row` and `col`.
    fn ping(self) -> Result<Ping, Refused> {
        let cell = || {
            Ok::<_, Refused>(Cell {
                row: self.number("row")?,
                col: self.number("col")?,
            })
        };
        match self.get("ping") {
            Some("look") => Ok(Ping::Look(cell()?)),
            Some("cell") => Ok(Ping::Need(cell()?)),
            Some("turn") => Ok(Ping::YourTurn),
            Some("nice") => Ok(Ping::Nice),
            _ => Err(refuse(400, "ping is look, cell, turn, or nice")),
        }
    }

    fn mv(self) -> Result<Move, Refused> {
        let domino = self.number("domino")?;
        match self.get("move") {
            Some("place") => Ok(Move::Place {
                domino,
                at: Cell {
                    row: self.number("row")?,
                    col: self.number("col")?,
                },
            }),
            Some("remove") => Ok(Move::Remove { domino }),
            Some("rotate") => Ok(Move::Rotate { domino }),
            _ => Err(refuse(400, "move is place, remove, or rotate")),
        }
    }
}
