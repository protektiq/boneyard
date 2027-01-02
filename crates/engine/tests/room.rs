//! A shared game: seats, versions, and moves.

use engine::{
    Cell, Difficulty, GENERATOR_VERSION, JsonError, Move, MoveError, Ping, Pinged, Puzzle, Room,
    RoomError, SEATS, World, generate, nickname, owner,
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
    room.join("bob".into(), "Bo").unwrap();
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
        room.apply(token, version, mv).unwrap();
    }
}

#[test]
fn a_new_room_seats_its_creator_at_version_one() {
    let room = room();
    assert_eq!(room.version(), 1);
    assert_eq!(room.seat_of("ann"), Some(0));
    assert_eq!(room.seat_of("bob"), None);
    assert!(room.game().placements().is_empty());
}

#[test]
fn joining_takes_the_next_seat_until_the_room_is_full() {
    let mut room = room();
    assert_eq!(room.join("bob".into(), "Bo"), Ok(1));
    assert_eq!(room.version(), 2);
    assert_eq!(SEATS, 2);
    assert_eq!(room.join("cat".into(), "Cat"), Err(RoomError::Full));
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
    room.join("bob".into(), "Bo").unwrap();
    let before = room.clone();
    let turn = Move::Rotate { domino: 0 };
    assert_eq!(room.apply("ann", 1, turn), Err(RoomError::Stale));
    assert_eq!(room.apply("ann", 3, turn), Err(RoomError::Stale));
    assert_eq!(room, before);
}

#[test]
fn only_a_seated_player_may_move() {
    let mut room = room();
    let turn = Move::Rotate { domino: 0 };
    assert_eq!(room.apply("eve", 1, turn), Err(RoomError::NotSeated));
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
        room.apply("ann", 1, off),
        Err(RoomError::Move(MoveError::OffBoard))
    );
    assert_eq!(
        room.apply("ann", 1, Move::Rotate { domino: 99 }),
        Err(RoomError::Move(MoveError::NoSuchDomino(99)))
    );
    assert_eq!(
        room.apply("ann", 1, Move::Remove { domino: 0 }),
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
        room.apply(token, version, Move::Place { domino: other, at }),
        Err(RoomError::Move(MoveError::Overlap(at)))
    );
}

#[test]
fn a_solved_room_takes_no_more_moves_or_pings() {
    let mut room = pair();
    play(&mut room, &solving_moves(&puzzle()));
    assert!(room.game().is_solved());
    assert_eq!(
        room.apply("ann", room.version(), Move::Remove { domino: 0 }),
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
            assert_eq!(room.apply(token, 2, mv), Err(RoomError::NotYours));
            // Whose it is does not depend on the version.
            assert_eq!(room.apply(token, 1, mv), Err(RoomError::NotYours));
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
        room.apply(partner, version, Move::Remove { domino }),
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
        room.view().pings,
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
    assert!((0..built.puzzle.board.regions().len()).any(|r| !room.game().is_revealed(r)));
    let view = room.view();
    assert_eq!(view.world.as_deref(), Some("catacombs-1"));
    assert_eq!(&view.game(&built.puzzle).unwrap(), room.game());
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
    let newer = text.replacen("\"version\":3", "\"version\":9", 1);
    assert_eq!(Room::from_json(&newer), Err(JsonError::Version(9)));
    let crowded = text.replace("[\"ann\"]", "[\"ann\",\"bob\",\"cat\"]");
    assert!(Room::from_json(&crowded).is_err());
}

#[test]
fn a_view_rebuilds_the_game_without_naming_the_seats() {
    let mut room = pair();
    play(&mut room, &solving_moves(&puzzle())[..3]);
    let view = room.view();
    assert_eq!(view.version, room.version());
    assert_eq!(view.names, ["Ann", "Bo"]);
    assert_eq!(view.seed, 7);
    let text = serde_json::to_string(&view).unwrap();
    assert!(!text.contains("ann") && !text.contains("bob"), "{text}");
    assert!(!text.contains("solution"), "{text}");
    let read: engine::RoomView = serde_json::from_str(&text).unwrap();
    assert_eq!(&read.game(&puzzle()).unwrap(), room.game());
}

#[test]
fn a_nickname_is_short_plain_text() {
    assert_eq!(nickname("  Zoë\t"), Ok("Zoë".to_string()));
    assert_eq!(nickname(&"é".repeat(20)), Ok("é".repeat(20)));
    for bad in ["", "   ", "a\nb", &"a".repeat(21)] {
        assert_eq!(nickname(bad), Err(RoomError::Name), "{bad:?}");
    }
    let mut room = room();
    assert_eq!(room.join("bob".into(), " "), Err(RoomError::Name));
    assert_eq!((room.version(), room.seat_of("bob")), (1, None));
}
