//! A shared game: seats, versions, and moves.

use engine::{
    COUNTDOWN_MS, Cell, Change, Difficulty, GENERATOR_VERSION, Ghost, JsonError, Move, MoveError,
    Ping, Pinged, Puzzle, RegionStatus, Room, RoomError, SEATS, World, generate, nickname, owner,
};

fn puzzle() -> Puzzle {
    generate(7, Difficulty::Easy, GENERATOR_VERSION).unwrap()
}

/// The move that puts one of the solution's dominoes where it belongs. A fresh
/// tray faces right, so the domino is turned until it faces the way it should.
fn solving_moves(puzzle: &Puzzle) -> Vec<Move> {
    let mut used = vec![false; puzzle.dominoes.len()];
    let mut moves = Vec::new();
    for placed in &puzzle.solution {
        let [(a, x), (b, y)] = placed.halves();
        let index = (0..puzzle.dominoes.len())
            .find(|&i| {
                let d = puzzle.dominoes[i];
                !used[i] && ((d.first(), d.second()) == (x, y) || (d.first(), d.second()) == (y, x))
            })
            .unwrap();
        used[index] = true;
        let domino = puzzle.dominoes[index];
        // Which cell takes the domino's first half.
        let (first, second) = if domino.first() == x { (a, b) } else { (b, a) };
        let turns = if second.col > first.col {
            0
        } else if second.row > first.row {
            1
        } else if second.col < first.col {
            2
        } else {
            3
        };
        moves.extend(std::iter::repeat_n(Move::Rotate { domino: index }, turns));
        moves.push(Move::Place {
            domino: index,
            at: first,
        });
    }
    moves
}

fn room() -> Room {
    Room::new(puzzle(), "ann".into(), "Ann").unwrap()
}

/// A room with both seats taken, at version 2.
fn pair() -> Room {
    let mut room = room();
    room.join("bob".into(), "Bo", 0).unwrap();
    room
}

fn domino_of(mv: Move) -> usize {
    match mv {
        Move::Place { domino, .. } | Move::Remove { domino } | Move::Rotate { domino } => domino,
    }
}

/// Makes each move as the player whose domino it is.
fn play(room: &mut Room, moves: &[Move]) {
    for &mv in moves {
        let token = ["ann", "bob"][owner(domino_of(mv))];
        let version = room.version();
        room.apply(token, version, mv, 0).unwrap();
    }
}

#[test]
fn a_new_room_seats_its_creator_at_version_one() {
    let room = room();
    assert_eq!(room.version(), 1);
    assert_eq!(room.seat_of("ann"), Some(0));
    assert_eq!(room.seat_of("bob"), None);
    assert!(room.game(0).placements().is_empty());
}

#[test]
fn joining_takes_the_next_seat_until_the_room_is_full() {
    let mut room = room();
    assert_eq!(room.join("bob".into(), "Bo", 0), Ok(1));
    assert_eq!(room.version(), 2);
    assert_eq!(SEATS, 2);
    assert_eq!(room.join("cat".into(), "Cat", 0), Err(RoomError::Full));
    assert_eq!(room.version(), 2);
}

#[test]
fn a_move_goes_through_the_game_and_raises_the_version() {
    let mut room = pair();
    play(&mut room, &solving_moves(&puzzle())[..1]);
    assert_eq!(room.version(), 3);
}

#[test]
fn a_move_against_an_old_version_is_refused() {
    let mut room = room();
    room.join("bob".into(), "Bo", 0).unwrap();
    let before = room.clone();
    let turn = Move::Rotate { domino: 0 };
    assert_eq!(room.apply("ann", 1, turn, 0), Err(RoomError::Stale));
    assert_eq!(room.apply("ann", 3, turn, 0), Err(RoomError::Stale));
    assert_eq!(room, before);
}

#[test]
fn only_a_seated_player_may_move() {
    let mut room = room();
    let turn = Move::Rotate { domino: 0 };
    assert_eq!(room.apply("eve", 1, turn, 0), Err(RoomError::NotSeated));
    assert_eq!(room.version(), 1);
}

#[test]
fn an_illegal_move_is_refused_and_changes_nothing() {
    let mut room = room();
    let before = room.clone();
    let off = Move::Place {
        domino: 0,
        at: Cell { row: 55, col: 55 },
    };
    assert_eq!(
        room.apply("ann", 1, off, 0),
        Err(RoomError::Move(MoveError::OffBoard))
    );
    assert_eq!(
        room.apply("ann", 1, Move::Rotate { domino: 99 }, 0),
        Err(RoomError::Move(MoveError::NoSuchDomino(99)))
    );
    assert_eq!(
        room.apply("ann", 1, Move::Remove { domino: 0 }, 0),
        Err(RoomError::Move(MoveError::InTray(0)))
    );
    assert_eq!(room, before);
}

#[test]
fn a_domino_cannot_be_put_on_another() {
    let mut room = pair();
    let moves = solving_moves(&puzzle());
    let first = moves
        .iter()
        .position(|mv| matches!(mv, Move::Place { .. }))
        .unwrap();
    play(&mut room, &moves[..=first]);
    let Move::Place { domino, at } = moves[first] else {
        unreachable!();
    };
    // Another of the same player's, so that only the cell is in the way.
    let other = (domino + 2) % puzzle().dominoes.len();
    let token = ["ann", "bob"][owner(other)];
    let version = room.version();
    assert_eq!(
        room.apply(token, version, Move::Place { domino: other, at }, 0),
        Err(RoomError::Move(MoveError::Overlap(at)))
    );
}

#[test]
fn a_solved_room_takes_no_more_moves_or_pings() {
    let mut room = pair();
    play(&mut room, &solving_moves(&puzzle()));
    assert!(room.game(0).is_solved());
    assert_eq!(
        room.apply("ann", room.version(), Move::Remove { domino: 0 }, 0),
        Err(RoomError::Move(MoveError::Solved))
    );
    assert_eq!(
        room.ping("ann", Ping::Nice),
        Err(RoomError::Move(MoveError::Solved))
    );
}

#[test]
fn the_tray_is_split_in_two() {
    assert_eq!([0, 1, 2, 3].map(owner), [0, 1, 0, 1]);
}

#[test]
fn a_move_on_a_partners_domino_is_refused() {
    let mut room = pair();
    let before = room.clone();
    for (token, domino) in [("ann", 1), ("bob", 0)] {
        for mv in [Move::Rotate { domino }, Move::Remove { domino }] {
            assert_eq!(room.apply(token, 2, mv, 0), Err(RoomError::NotYours));
            // Whose it is does not depend on the version.
            assert_eq!(room.apply(token, 1, mv, 0), Err(RoomError::NotYours));
        }
    }
    assert_eq!(room, before);

    // Nor once it is on the board.
    let moves = solving_moves(&puzzle());
    play(&mut room, &moves);
    let mut room = pair();
    let first = moves
        .iter()
        .position(|mv| matches!(mv, Move::Place { .. }))
        .unwrap();
    play(&mut room, &moves[..=first]);
    let domino = domino_of(moves[first]);
    let partner = ["bob", "ann"][owner(domino)];
    let version = room.version();
    assert_eq!(
        room.apply(partner, version, Move::Remove { domino }, 0),
        Err(RoomError::NotYours)
    );
}

#[test]
fn a_ping_is_kept_for_each_seat_and_raises_the_version() {
    let mut room = pair();
    let cell = puzzle().board.regions()[0].cells[0];
    room.ping("ann", Ping::Look(cell)).unwrap();
    room.ping("bob", Ping::YourTurn).unwrap();
    room.ping("ann", Ping::Need(cell)).unwrap();
    assert_eq!(room.version(), 5);
    let pinged = |seat, number, ping| Pinged { seat, number, ping };
    assert_eq!(
        room.view(Some(0), 0).pings,
        [pinged(1, 4, Ping::YourTurn), pinged(0, 5, Ping::Need(cell))]
    );
    assert_eq!(Room::from_json(&room.to_json()), Ok(room));
}

#[test]
fn a_ping_from_a_stranger_or_off_the_board_is_refused() {
    let mut room = pair();
    let before = room.clone();
    assert_eq!(room.ping("eve", Ping::Nice), Err(RoomError::NotSeated));
    assert_eq!(
        room.ping("ann", Ping::Look(Cell { row: 55, col: 55 })),
        Err(RoomError::Move(MoveError::OffBoard))
    );
    assert_eq!(room, before);
}

#[test]
fn a_room_on_a_world_board_is_fogged_and_named() {
    let world = World::from_json(include_str!("../../../content/catacombs.json")).unwrap();
    let built = world.boards[0].build().unwrap();
    let room = Room::in_world("catacombs-1", &built, "ann".into(), "Ann").unwrap();
    assert!((0..built.puzzle.board.regions().len()).any(|r| !room.game(0).is_revealed(r)));
    let view = room.view(Some(0), 0);
    assert_eq!(view.world.as_deref(), Some("catacombs-1"));
    assert_eq!(&view.game(&built.puzzle).unwrap(), room.game(0));
    assert_eq!(Room::from_json(&room.to_json()), Ok(room));
}

#[test]
fn a_stored_room_reads_back_the_same() {
    let mut room = pair();
    play(&mut room, &solving_moves(&puzzle())[..3]);
    assert_eq!(Room::from_json(&room.to_json()), Ok(room));
}

#[test]
fn damaged_room_text_is_an_error() {
    let text = room().to_json();
    for bad in ["", "[]", "{}", &text[..text.len() / 2]] {
        assert!(Room::from_json(bad).is_err(), "{bad}");
    }
    let newer = text.replacen("\"version\":5", "\"version\":9", 1);
    assert_eq!(Room::from_json(&newer), Err(JsonError::Version(9)));
    let crowded = text.replace("[\"ann\"]", "[\"ann\",\"bob\",\"cat\"]");
    assert!(Room::from_json(&crowded).is_err());
}

#[test]
fn a_view_rebuilds_the_game_without_naming_the_seats() {
    let mut room = pair();
    play(&mut room, &solving_moves(&puzzle())[..3]);
    let view = room.view(Some(0), 0);
    assert_eq!(view.version, room.version());
    assert_eq!(view.names, ["Ann", "Bo"]);
    assert_eq!(view.seed, Some(7));
    let text = serde_json::to_string(&view).unwrap();
    assert!(!text.contains("ann") && !text.contains("bob"), "{text}");
    assert!(!text.contains("solution"), "{text}");
    let read: engine::RoomView = serde_json::from_str(&text).unwrap();
    assert_eq!(&read.game(&puzzle()).unwrap(), room.game(0));
}

#[test]
fn a_nickname_is_short_plain_text() {
    assert_eq!(nickname("  Zoë\t"), Ok("Zoë".to_string()));
    assert_eq!(nickname(&"é".repeat(20)), Ok("é".repeat(20)));
    for bad in ["", "   ", "a\nb", &"a".repeat(21)] {
        assert_eq!(nickname(bad), Err(RoomError::Name), "{bad:?}");
    }
    let mut room = room();
    assert_eq!(room.join("bob".into(), " ", 0), Err(RoomError::Name));
    assert_eq!((room.version(), room.seat_of("bob")), (1, None));
}

/// A race with both seats taken at `JOINED`, at version 2.
fn racing() -> Room {
    let mut room = Room::race(puzzle(), "ann".into(), "Ann").unwrap();
    room.join("bob".into(), "Bo", JOINED).unwrap();
    room
}

const JOINED: u64 = 1_000_000;
const START: u64 = JOINED + COUNTDOWN_MS;

/// Makes moves on one player's own board in a race.
fn race_moves(room: &mut Room, token: &str, moves: &[Move], now: u64) {
    for &mv in moves {
        let version = room.version();
        room.apply(token, version, mv, now).unwrap();
    }
}

#[test]
fn a_race_names_no_board_until_both_are_seated() {
    let mut room = Room::race(puzzle(), "ann".into(), "Ann").unwrap();
    let alone = room.view(Some(0), JOINED);
    assert_eq!(alone.seed, None);
    assert_eq!(alone.race.unwrap().starts_in_ms, None);
    room.join("bob".into(), "Bo", JOINED).unwrap();
    for seat in [0, 1] {
        let view = room.view(Some(seat), JOINED + 2_000);
        assert_eq!(view.seed, Some(7));
        assert_eq!(view.race.unwrap().starts_in_ms, Some(COUNTDOWN_MS - 2_000));
    }
    let later = room.view(Some(0), START + 9);
    assert_eq!(later.race.unwrap().starts_in_ms, Some(0));
}

#[test]
fn no_move_is_taken_before_the_countdown_ends() {
    let mut alone = Room::race(puzzle(), "ann".into(), "Ann").unwrap();
    let turn = Move::Rotate { domino: 0 };
    assert_eq!(
        alone.apply("ann", 1, turn, START),
        Err(RoomError::NotStarted)
    );
    let mut room = racing();
    assert_eq!(
        room.apply("ann", 2, turn, START - 1),
        Err(RoomError::NotStarted)
    );
    assert_eq!(room.version(), 2);
    room.apply("ann", 2, turn, START).unwrap();
}

#[test]
fn each_racer_has_a_board_and_moves_any_domino_on_it() {
    let mut room = racing();
    race_moves(
        &mut room,
        "ann",
        &[Move::Rotate { domino: 0 }, Move::Rotate { domino: 1 }],
        START,
    );
    let puzzle = puzzle();
    let theirs = room.view(Some(1), START).game(&puzzle).unwrap();
    assert_eq!(
        theirs,
        engine::Game::new(puzzle.board.clone(), puzzle.dominoes.clone())
    );
}

#[test]
fn a_racer_is_told_only_how_many_regions_the_other_has_completed() {
    let mut room = racing();
    let puzzle = puzzle();
    let fresh = room.view(Some(1), START);
    let mut most = 0;
    let moves = solving_moves(&puzzle);
    for &mv in &moves[..moves.len() - 1] {
        race_moves(&mut room, "ann", &[mv], START);
        let mut view = room.view(Some(1), START);
        most = most.max(view.race.as_ref().unwrap().their_met);
        // Apart from the count and the version, nothing has changed for Bo.
        view.version = fresh.version;
        view.race.as_mut().unwrap().their_met = 0;
        assert_eq!(view, fresh);
    }
    assert!(most > 0);
    assert_eq!(room.view(Some(0), START).race.unwrap().their_met, 0);
    // A reader with no seat is shown no board at all.
    assert!(room.view(None, START).game(&puzzle).is_err());
}

#[test]
fn another_players_move_does_not_make_a_racers_stale() {
    let mut room = racing();
    room.apply("ann", 2, Move::Rotate { domino: 0 }, START)
        .unwrap();
    room.apply("bob", 2, Move::Rotate { domino: 0 }, START)
        .unwrap();
    // But one made against their own older board is refused.
    let again = room.apply("ann", 2, Move::Rotate { domino: 0 }, START);
    assert_eq!(again, Err(RoomError::Stale));
    let ahead = room.apply("ann", 99, Move::Rotate { domino: 0 }, START);
    assert_eq!(ahead, Err(RoomError::Stale));
}

#[test]
fn the_first_valid_solution_wins_and_ends_the_race() {
    let mut room = racing();
    let moves = solving_moves(&puzzle());
    let (last, before) = moves.split_last().unwrap();
    race_moves(&mut room, "bob", before, START);
    race_moves(&mut room, "ann", before, START);
    race_moves(&mut room, "bob", &[*last], START + 42_000);
    let won = room.view(Some(0), START).race.unwrap().winner.unwrap();
    assert_eq!((won.seat, won.ms), (1, 42_000));
    let version = room.version();
    let late = room.apply("ann", version, *last, START + 42_001);
    assert_eq!(late, Err(RoomError::Over));
    assert_eq!(room.view(Some(0), START).race.unwrap().winner, Some(won));
}

#[test]
fn a_race_takes_no_pings() {
    let mut room = racing();
    assert_eq!(room.ping("ann", Ping::Nice), Err(RoomError::NoPings));
}

#[test]
fn one_rematch_deals_a_new_board_and_counts_down_again() {
    let mut room = racing();
    let next = generate(8, Difficulty::Easy, GENERATOR_VERSION).unwrap();
    let early = room.rematch("ann", 1, next.clone(), START);
    assert_eq!(early, Err(RoomError::Running));
    race_moves(&mut room, "ann", &solving_moves(&puzzle()), START);
    let stranger = room.rematch("eve", 1, next.clone(), START);
    assert_eq!(stranger, Err(RoomError::NotSeated));
    let old = room.version();
    room.rematch("bob", 1, next.clone(), START).unwrap();
    // The other player's tap, made at the same result, starts nothing more.
    assert_eq!(
        room.rematch("ann", 1, next.clone(), START),
        Err(RoomError::Round)
    );
    let view = room.view(Some(0), START);
    assert_eq!(view.seed, Some(8));
    let race = view.race.clone().unwrap();
    assert_eq!((race.round, race.winner), (2, None));
    assert_eq!(race.starts_in_ms, Some(COUNTDOWN_MS));
    assert!(view.game(&next).unwrap().placements().is_empty());
    // A move left over from the last board is not made on this one.
    let left = room.apply("ann", old, Move::Rotate { domino: 0 }, START + COUNTDOWN_MS);
    assert_eq!(left, Err(RoomError::Stale));
}

#[test]
fn a_shared_room_cannot_be_rematched() {
    let mut room = pair();
    let refused = room.rematch("ann", 1, puzzle(), 0);
    assert_eq!(refused, Err(RoomError::NotRace));
}

#[test]
fn a_stored_race_reads_back_the_same() {
    let mut room = racing();
    race_moves(&mut room, "ann", &solving_moves(&puzzle()), START);
    let text = room.to_json();
    assert_eq!(Room::from_json(&text), Ok(room));
    // A winner whose board is not solved is damage.
    let wrong = text.replace("\"seat\":0", "\"seat\":1");
    assert_ne!(wrong, text);
    assert!(Room::from_json(&wrong).is_err());
}

/// A solo attempt made at `JOINED`, so under way at `START`.
fn alone(against: Option<Ghost>) -> Room {
    Room::solo(puzzle(), "ann".into(), "Ann", against, JOINED).unwrap()
}

/// Solves a solo room, one move each second, and returns what was completed
/// when.
fn timed_solve(room: &mut Room) -> Vec<Change> {
    let mut changes = Vec::new();
    let mut last = 0;
    for (second, mv) in (1..).zip(solving_moves(&puzzle())) {
        race_moves(room, "ann", &[mv], START + second * 1_000);
        let met = (room.game(0).statuses().iter())
            .filter(|&&status| status == RegionStatus::Met)
            .count();
        if met != last {
            changes.push(Change {
                ms: second * 1_000,
                met,
            });
            last = met;
        }
    }
    changes
}

fn ghost() -> Ghost {
    let mut room = alone(None);
    timed_solve(&mut room);
    room.ghost().unwrap()
}

#[test]
fn a_solo_attempt_counts_down_at_once_and_takes_no_one_else() {
    let mut room = alone(None);
    let view = room.view(Some(0), JOINED);
    assert_eq!(view.seed, Some(7));
    let race = view.race.unwrap();
    assert!(race.alone);
    assert_eq!(race.starts_in_ms, Some(COUNTDOWN_MS));
    assert_eq!(race.ran_ms, 0);
    assert_eq!(room.join("bob".into(), "Bo", JOINED), Err(RoomError::Full));
    let turn = Move::Rotate { domino: 0 };
    assert_eq!(
        room.apply("ann", 1, turn, START - 1),
        Err(RoomError::NotStarted)
    );
    // A page that reloads is told how long the clock has run.
    let later = room.view(Some(0), START + 2_500).race.unwrap();
    assert_eq!((later.starts_in_ms, later.ran_ms), (Some(0), 2_500));
}

#[test]
fn a_finished_attempt_is_a_list_of_timed_progress_changes() {
    let mut room = alone(None);
    assert_eq!(room.ghost(), None);
    let changes = timed_solve(&mut room);
    let ghost = room.ghost().unwrap();
    assert_eq!(ghost.changes, changes);
    assert_eq!(ghost.name, "Ann");
    assert_eq!(
        (ghost.seed, ghost.difficulty, ghost.generator_version),
        (7, Difficulty::Easy, GENERATOR_VERSION)
    );
    let won = room.view(Some(0), START).race.unwrap().winner.unwrap();
    assert_eq!(ghost.ms(), won.ms);
    let regions = puzzle().board.regions().len();
    assert_eq!(ghost.changes.last().unwrap().met, regions);
    // A live race leaves none.
    let mut raced = racing();
    race_moves(&mut raced, "ann", &solving_moves(&puzzle()), START);
    assert_eq!(raced.ghost(), None);
    let next = generate(8, Difficulty::Easy, GENERATOR_VERSION).unwrap();
    assert_eq!(room.rematch("ann", 1, next, START), Err(RoomError::NotRace));
}

#[test]
fn a_ghost_replays_at_its_original_pace() {
    let ghost = ghost();
    assert_eq!(ghost.met_at(0), 0);
    let mut held = 0;
    for change in &ghost.changes {
        assert_eq!(ghost.met_at(change.ms - 1), held, "not early");
        assert_eq!(ghost.met_at(change.ms), change.met, "not late");
        held = change.met;
    }
    assert_eq!(ghost.met_at(u64::MAX), held);
}

#[test]
fn a_ghost_of_endless_dithering_stays_small() {
    let mut room = alone(None);
    let moves = solving_moves(&puzzle());
    let placing = moves
        .iter()
        .position(|mv| matches!(mv, Move::Place { .. }))
        .unwrap();
    race_moves(&mut room, "ann", &moves[..placing], START);
    let domino = domino_of(moves[placing]);
    // Each placing and lifting may complete a region and undo it.
    for turn in 0..700 {
        race_moves(&mut room, "ann", &[moves[placing]], START + turn);
        race_moves(&mut room, "ann", &[Move::Remove { domino }], START + turn);
    }
    assert!(room.to_json().len() < 40_000);
    assert_eq!(Room::from_json(&room.to_json()), Ok(room));
}

#[test]
fn a_ghost_is_raced_on_its_own_board() {
    let ghost = ghost();
    let mut room = Room::solo(puzzle(), "bob".into(), "Bo", Some(ghost.clone()), JOINED).unwrap();
    let race = room.view(Some(0), JOINED).race.unwrap();
    assert_eq!(race.ghost.as_ref(), Some(&ghost));
    // The challenger's own attempt can be raced in turn.
    race_moves(&mut room, "bob", &solving_moves(&puzzle()), START + 7);
    assert_eq!(room.ghost().unwrap().name, "Bo");
    assert_eq!(room.ghost().unwrap().ms(), 7);
    let other = generate(8, Difficulty::Easy, GENERATOR_VERSION).unwrap();
    let wrong = Room::solo(other, "bob".into(), "Bo", Some(ghost), JOINED);
    assert_eq!(wrong, Err(RoomError::OtherBoard));
}

#[test]
fn a_stored_ghost_and_solo_room_read_back_the_same() {
    let ghost = ghost();
    assert_eq!(Ghost::from_json(&ghost.to_json()), Ok(ghost.clone()));
    let mut room = alone(Some(ghost.clone()));
    assert_eq!(Room::from_json(&room.to_json()), Ok(room.clone()));
    timed_solve(&mut room);
    assert_eq!(Room::from_json(&room.to_json()), Ok(room));
    let text = ghost.to_json();
    for (from, to) in [
        ("\"version\":1", "\"version\":9"),
        ("\"name\":\"Ann\"", "\"name\":\"\""),
        ("\"changes\":[", "\"changes\":[{\"ms\":99999999,\"met\":1},"),
    ] {
        let damaged = text.replace(from, to);
        assert_ne!(damaged, text);
        assert!(Ghost::from_json(&damaged).is_err(), "{to}");
    }
    assert!(Ghost::from_json("[]").is_err());
}
