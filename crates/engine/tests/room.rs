//! A shared game: seats, versions, and moves.

use engine::{
    Cell, Difficulty, GENERATOR_VERSION, JsonError, Move, MoveError, Puzzle, Room, RoomError,
    SEATS, generate, nickname,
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
    let mut room = room();
    let first = solving_moves(&puzzle())[0];
    room.apply("ann", 1, first).unwrap();
    assert_eq!(room.version(), 2);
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
    let mut room = room();
    let moves = solving_moves(&puzzle());
    let mut version = 1;
    let mut taken = None;
    for &mv in &moves {
        room.apply("ann", version, mv).unwrap();
        version += 1;
        if let Move::Place { domino, at } = mv {
            taken = Some((domino, at));
            break;
        }
    }
    let (placed, at) = taken.unwrap();
    let other = (placed + 1) % puzzle().dominoes.len();
    assert_eq!(
        room.apply("ann", version, Move::Place { domino: other, at }),
        Err(RoomError::Move(MoveError::Overlap(at)))
    );
}

#[test]
fn a_solved_room_takes_no_more_moves() {
    let mut room = room();
    for mv in solving_moves(&puzzle()) {
        let version = room.version();
        room.apply("ann", version, mv).unwrap();
    }
    assert!(room.game().is_solved());
    assert_eq!(
        room.apply("ann", room.version(), Move::Remove { domino: 0 }),
        Err(RoomError::Move(MoveError::Solved))
    );
}

#[test]
fn a_stored_room_reads_back_the_same() {
    let mut room = room();
    room.join("bob".into(), "Bo").unwrap();
    for mv in solving_moves(&puzzle()).into_iter().take(3) {
        let version = room.version();
        room.apply("bob", version, mv).unwrap();
    }
    assert_eq!(Room::from_json(&room.to_json()), Ok(room));
}

#[test]
fn damaged_room_text_is_an_error() {
    let text = room().to_json();
    for bad in ["", "[]", "{}", &text[..text.len() / 2]] {
        assert!(Room::from_json(bad).is_err(), "{bad}");
    }
    let newer = text.replacen("\"version\":2", "\"version\":9", 1);
    assert_eq!(Room::from_json(&newer), Err(JsonError::Version(9)));
    let crowded = text.replace("[\"ann\"]", "[\"ann\",\"bob\",\"cat\"]");
    assert!(Room::from_json(&crowded).is_err());
}

#[test]
fn a_view_rebuilds_the_game_without_naming_the_seats() {
    let mut room = room();
    for mv in solving_moves(&puzzle()).into_iter().take(3) {
        let version = room.version();
        room.apply("ann", version, mv).unwrap();
    }
    let view = room.view();
    assert_eq!(view.version, room.version());
    assert_eq!(view.names, ["Ann"]);
    assert_eq!(view.seed, 7);
    let text = serde_json::to_string(&view).unwrap();
    assert!(!text.contains("ann"), "{text}");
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
