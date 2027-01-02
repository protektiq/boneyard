//! Keeping one player's board in step with the room's. A player's own move
//! shows at once and is then sent; the room has the last word. No browser
//! here: the caller does the sending.

use std::collections::VecDeque;

use engine::{Game, JsonError, Move, Pinged, Puzzle, RaceView, RoomView};

/// How often, in milliseconds, the room is read while the tab can be seen.
const PLAYING: f64 = 1_000.0;

/// And while it cannot.
const HIDDEN: f64 = 10_000.0;

/// How often a finished race is read, to hear of a rematch in time for its
/// countdown.
pub const RESULT: f64 = 2_000.0;

/// The longest wait between tries after a dropped connection, if the tab can
/// be seen.
const RETRY: f64 = 4_000.0;

/// How many times a move is sent again because the room had moved on.
const TRIES: u8 = 3;

/// How long to wait before reading again, after this many failures in a row.
pub fn pace(hidden: bool, failures: u32) -> f64 {
    let backed_off = (PLAYING * f64::from(1u32 << failures.min(8))).min(RETRY);
    if hidden {
        backed_off.max(HIDDEN)
    } else {
        backed_off
    }
}

/// [`pace`] while a race may be about to start, or to start again. A hidden
/// tab is not slowed past the countdown: a player who has gone to send the
/// link must still hear of it in time.
pub fn pace_for_start(hidden: bool, failures: u32) -> f64 {
    let seen = pace(false, failures);
    if hidden { seen.max(RESULT) } else { seen }
}

/// A seat's picture of its room: the room as last heard, and the player's
/// moves that it has not answered for.
#[derive(Clone, Debug)]
pub struct Sync {
    puzzle: Puzzle,
    version: u64,
    names: Vec<String>,
    pings: Vec<Pinged>,
    /// Given when the room is a race.
    race: Option<RaceView>,
    game: Game,
    /// Oldest first. The front one may be on its way.
    queue: VecDeque<Move>,
    sending: bool,
    /// How often the front move has been turned down as out of date.
    stale: u8,
}

impl Sync {
    pub fn new(puzzle: Puzzle, view: &RoomView) -> Result<Sync, JsonError> {
        let game = view.game(&puzzle)?;
        Ok(Sync {
            puzzle,
            version: view.version,
            names: view.names.clone(),
            pings: view.pings.clone(),
            race: view.race.clone(),
            game,
            queue: VecDeque::new(),
            sending: false,
            stale: 0,
        })
    }

    /// The version of the room as last heard.
    pub fn version(&self) -> u64 {
        self.version
    }

    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Each seat's latest ping, as last heard.
    pub fn pings(&self) -> &[Pinged] {
        &self.pings
    }

    /// The race, as last heard. How long is left to the start is as it was
    /// then.
    pub fn race(&self) -> Option<&RaceView> {
        self.race.as_ref()
    }

    /// Whether the room itself says it is finished: a shared board solved, or
    /// a race won. A racer's own solved board waits for the server's word.
    pub fn over(&self) -> bool {
        match &self.race {
            Some(race) => race.winner.is_some(),
            None => self.game.is_solved(),
        }
    }

    /// The board to show: the room's, with the unanswered moves made on it.
    pub fn shown(&self) -> Game {
        let mut game = self.game.clone();
        for mv in &self.queue {
            // One that no longer fits is left for the room to refuse.
            let _ = mv.make(&mut game);
        }
        game
    }

    /// Whether a move is waiting or on its way.
    pub fn busy(&self) -> bool {
        !self.queue.is_empty()
    }

    pub fn push(&mut self, mv: Move) {
        self.queue.push_back(mv);
    }

    /// The move to send now, with the version it is made against. Only one is
    /// on its way at a time.
    pub fn send(&mut self) -> Option<(u64, Move)> {
        if self.sending {
            return None;
        }
        let mv = *self.queue.front()?;
        self.sending = true;
        Some((self.version, mv))
    }

    /// What a read found. Ignored while a move is on its way, since the room
    /// may already hold that move and it would be shown twice.
    pub fn heard(&mut self, view: &RoomView) {
        if !self.sending {
            self.adopt(view);
        }
    }

    /// The room took the move that was sent.
    pub fn accepted(&mut self, view: &RoomView) {
        self.queue.pop_front();
        self.sending = false;
        self.stale = 0;
        self.adopt(view);
    }

    /// The room had changed since the move was made. It is sent again against
    /// the room as it is now, a few times at most.
    pub fn outdated(&mut self, view: &RoomView) {
        self.sending = false;
        self.stale += 1;
        if self.stale >= TRIES {
            self.give_up();
        }
        self.adopt(view);
    }

    /// The move was refused, or may or may not have arrived. It is not sent
    /// again, which could turn a domino twice, and neither are those behind
    /// it. The next read shows what the room holds.
    pub fn give_up(&mut self) {
        self.queue.clear();
        self.sending = false;
        self.stale = 0;
    }

    fn adopt(&mut self, view: &RoomView) {
        // Answers can arrive out of order.
        if view.version < self.version {
            return;
        }
        let Ok(game) = view.game(&self.puzzle) else {
            return;
        };
        self.game = game;
        self.version = view.version;
        self.names = view.names.clone();
        self.pings = view.pings.clone();
        self.race = view.race.clone();
    }
}

#[cfg(test)]
mod tests {
    use engine::{COUNTDOWN_MS, Difficulty, GENERATOR_VERSION, Room, generate};

    use super::*;

    const TURN: Move = Move::Rotate { domino: 0 };

    fn seated() -> (Room, Sync) {
        let puzzle = generate(7, Difficulty::Easy, GENERATOR_VERSION).expect("a board");
        let mut room = Room::new(puzzle.clone(), "ann".into(), "Ann").expect("a room");
        room.join("bo".into(), "Bo", 0).expect("a seat");
        let sync = Sync::new(puzzle, &room.view(Some(0), 0)).expect("the same board");
        (room, sync)
    }

    #[test]
    fn a_move_shows_at_once_and_is_sent_once() {
        let (mut room, mut sync) = seated();
        let before = sync.shown();
        sync.push(TURN);
        let shown = sync.shown();
        assert_ne!(shown, before);
        assert_eq!(sync.send(), Some((2, TURN)));
        assert_eq!(sync.send(), None);

        // A read that already has the move does not turn the domino again.
        room.apply("ann", 2, TURN, 0).expect("taken");
        sync.heard(&room.view(Some(0), 0));
        assert_eq!(sync.shown(), shown);

        sync.accepted(&room.view(Some(0), 0));
        assert_eq!(sync.shown(), shown);
        assert_eq!((sync.version(), sync.busy()), (3, false));
    }

    #[test]
    fn a_move_made_against_an_old_room_is_sent_again() {
        let (mut room, mut sync) = seated();
        sync.push(TURN);
        sync.send();
        room.apply("bo", 2, Move::Rotate { domino: 1 }, 0)
            .expect("taken");
        sync.outdated(&room.view(Some(0), 0));
        assert_eq!(sync.send(), Some((3, TURN)));
        sync.outdated(&room.view(Some(0), 0));
        sync.send();
        sync.outdated(&room.view(Some(0), 0));
        assert_eq!(sync.send(), None);
        assert_eq!(&sync.shown(), room.game(0));
    }

    #[test]
    fn a_move_that_is_lost_or_refused_is_taken_back() {
        let (room, mut sync) = seated();
        sync.push(TURN);
        sync.push(TURN);
        sync.send();
        sync.give_up();
        assert_eq!(&sync.shown(), room.game(0));
        assert_eq!(sync.send(), None);
    }

    #[test]
    fn an_old_answer_changes_nothing() {
        let (mut room, mut sync) = seated();
        let old = room.view(Some(0), 0);
        room.apply("bo", 2, Move::Rotate { domino: 1 }, 0)
            .expect("taken");
        sync.heard(&room.view(Some(0), 0));
        sync.heard(&old);
        assert_eq!(sync.version(), 3);
        assert_eq!(&sync.shown(), room.game(0));
    }

    #[test]
    fn a_ping_is_heard() {
        let (mut room, mut sync) = seated();
        room.ping("bo", engine::Ping::Nice).expect("sent");
        sync.heard(&room.view(Some(0), 0));
        assert_eq!(sync.pings(), room.view(Some(0), 0).pings);
        assert_eq!(sync.version(), 3);
    }

    #[test]
    fn reads_slow_down_when_hidden_or_cut_off() {
        assert_eq!(pace(false, 0), 1_000.0);
        assert_eq!(pace(true, 0), 10_000.0);
        assert_eq!(pace(false, 1), 2_000.0);
        assert_eq!(pace(false, 40), 4_000.0);
        assert_eq!(pace(true, 40), 10_000.0);
    }

    #[test]
    fn a_start_is_heard_of_within_the_countdown() {
        assert_eq!(pace_for_start(false, 0), 1_000.0);
        assert_eq!(pace_for_start(true, 0), RESULT);
        assert!(pace_for_start(true, 0) < COUNTDOWN_MS as f64);
    }

    #[test]
    fn a_solved_race_is_not_over_until_the_server_says() {
        let puzzle = generate(7, Difficulty::Easy, GENERATOR_VERSION).expect("a board");
        let mut room = Room::race(puzzle.clone(), "ann".into(), "Ann").expect("a room");
        room.join("bo".into(), "Bo", 0).expect("a seat");
        let mut sync = Sync::new(puzzle, &room.view(Some(0), 0)).expect("the same board");
        assert!(!sync.over());
        room.apply("bo", 2, TURN, COUNTDOWN_MS).expect("taken");
        sync.heard(&room.view(Some(0), COUNTDOWN_MS));
        // The other racer's move is not on this board.
        assert_eq!(sync.shown().facing(0), Some(engine::Direction::Right));
        assert_eq!(sync.race().map(|race| race.round), Some(1));
    }
}
