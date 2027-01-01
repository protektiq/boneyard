//! Saved games and puzzles, as text.

use engine::{
    Difficulty, GENERATOR_VERSION, Game, History, JsonError, Puzzle, SAVE_VERSION, SavedGame,
    generate,
};

fn puzzle(difficulty: Difficulty, seed: u64) -> Puzzle {
    generate(seed, difficulty, GENERATOR_VERSION).expect("a board")
}

/// A game with a turn in the tray, dominoes on the board, and a removal.
fn played(difficulty: Difficulty) -> SavedGame {
    let mut saved = SavedGame::new(puzzle(difficulty, 7));
    let cells: Vec<_> = saved
        .history
        .game()
        .board()
        .regions()
        .iter()
        .flat_map(|region| region.cells.clone())
        .collect();
    saved.history.act(|game| game.rotate(1)).expect("turns");
    for index in 0..saved.puzzle.dominoes.len() {
        for &cell in &cells {
            if saved.history.act(|game| game.place(index, cell)) == Ok(true) {
                break;
            }
        }
    }
    saved.history.act(|game| game.remove(0)).expect("removes");
    saved.started = true;
    saved.elapsed_ms = 83_456;
    saved
}

#[test]
fn a_puzzle_survives_a_round_trip() {
    for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
        for seed in [0, 1, u64::MAX] {
            let puzzle = puzzle(difficulty, seed);
            assert_eq!(Puzzle::from_json(&puzzle.to_json()), Ok(puzzle));
        }
    }
}

#[test]
fn a_saved_game_comes_back_exactly_with_its_moves() {
    for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
        let saved = played(difficulty);
        let mut back = SavedGame::from_json(&saved.to_json()).expect("reads");
        assert_eq!(back, saved);

        let mut original = saved.history;
        while original.undo() {
            assert!(back.history.undo());
            assert_eq!(back.history.game(), original.game());
        }
        assert!(!back.history.can_undo());
    }
}

#[test]
fn a_solved_game_stays_solved() {
    let mut saved = SavedGame::new(puzzle(Difficulty::Easy, 1));
    let mut game = Game::new(saved.puzzle.board.clone(), saved.puzzle.dominoes.clone());
    for placement in &saved.puzzle.solution {
        let [(a, x), (b, _)] = placement.halves();
        let index = game
            .dominoes()
            .iter()
            .position(|d| {
                *d == placement.domino()
                    || (d.second(), d.first()) == (x, placement.domino().second())
            })
            .expect("in the tray");
        // Turn until the halves lie as the solution has them.
        let at = if game.dominoes()[index].first() == x {
            (a, b)
        } else {
            (b, a)
        };
        for _ in 0..4 {
            if game.place(index, at.0).is_ok()
                && game.placement(index).expect("placed").halves()[1].0 == at.1
            {
                break;
            }
            let _ = game.remove(index);
            game.rotate(index).expect("turns");
        }
    }
    assert!(game.is_solved());
    saved.history = History::new(game);
    let back = SavedGame::from_json(&saved.to_json()).expect("reads");
    assert!(back.history.game().is_solved());
}

#[test]
fn another_format_version_is_named() {
    let text = played(Difficulty::Easy).to_json().replacen(
        &format!("\"version\":{SAVE_VERSION}"),
        "\"version\":99",
        1,
    );
    assert_eq!(SavedGame::from_json(&text), Err(JsonError::Version(99)));
}

#[test]
fn damaged_saves_are_refused_without_a_panic() {
    let saved = played(Difficulty::Easy);
    let text = saved.to_json();
    for bad in ["", "{", "null", "[]", "7", "{}", "{\"version\":1}"] {
        assert!(SavedGame::from_json(bad).is_err(), "{bad}");
    }
    // Cut off anywhere.
    for end in 0..text.len() {
        assert!(SavedGame::from_json(&text[..end]).is_err(), "cut at {end}");
    }
    // Any one character changed: refused, or a game that still holds together.
    for at in 0..text.len() {
        for byte in [b'0', b'9', b'x', b']'] {
            let mut bytes = text.clone().into_bytes();
            bytes[at] = byte;
            let bad = String::from_utf8(bytes).expect("ascii");
            if let Ok(read) = SavedGame::from_json(&bad) {
                let game = read.history.game();
                assert_eq!(game.board(), &read.puzzle.board);
                assert_eq!(game.dominoes(), read.puzzle.dominoes);
                game.board().check(&game.placements()).expect("legal");
            }
        }
    }
}

#[test]
fn pieces_that_could_not_be_there_are_refused() {
    let saved = played(Difficulty::Easy);
    let text = saved.to_json();
    let mut value: serde_json::Value = serde_json::from_str(&text).expect("JSON");
    let refused = |value: &serde_json::Value| SavedGame::from_json(&value.to_string()).is_err();
    assert!(!refused(&value));

    let mut off_board = value.clone();
    off_board["pieces"][1]["at"] = serde_json::json!({"row": 40, "col": 40});
    assert!(refused(&off_board));

    let mut overlapping = value.clone();
    overlapping["pieces"][2] = overlapping["pieces"][1].clone();
    assert!(refused(&overlapping));

    let mut huge = value.clone();
    huge["puzzle"]["regions"][0]["cells"][0] = serde_json::json!({"row": 255, "col": 255});
    assert!(refused(&huge));

    let mut short = value.clone();
    short["pieces"].as_array_mut().expect("a list").pop();
    assert!(refused(&short));

    value["past"][0][0]["at"] = serde_json::json!({"row": 40, "col": 40});
    assert!(refused(&value));
}

/// A fog game with one domino down and taken back, so that what is revealed
/// differs from what lies around the dominoes.
fn fog_played(difficulty: Difficulty) -> SavedGame {
    let mut saved = SavedGame::fogged(puzzle(difficulty, 7));
    let cell = saved.puzzle.solution[0].halves()[0].0;
    let placed = (0..saved.puzzle.dominoes.len())
        .any(|index| saved.history.act(|game| game.place(index, cell)) == Ok(true));
    assert!(placed);
    assert!(saved.history.undo());
    saved
}

fn hidden(game: &Game) -> Vec<usize> {
    (0..game.board().regions().len())
        .filter(|&region| !game.is_revealed(region))
        .collect()
}

#[test]
fn a_fog_game_starts_with_the_puzzles_fog() {
    let puzzle = puzzle(Difficulty::Medium, 7);
    let fog = puzzle.fog().expect("a fair board");
    let saved = SavedGame::fogged(puzzle);
    let game = saved.history.game();
    for region in 0..game.board().regions().len() {
        assert_eq!(game.is_revealed(region), fog.is_lit(region));
    }
    assert!(!hidden(game).is_empty());
}

#[test]
fn a_fog_game_comes_back_with_the_same_rules_showing() {
    for difficulty in [Difficulty::Easy, Difficulty::Medium, Difficulty::Hard] {
        let saved = fog_played(difficulty);
        let back = SavedGame::from_json(&saved.to_json()).expect("reads");
        assert_eq!(back, saved);
        assert_eq!(hidden(back.history.game()), hidden(saved.history.game()));
    }
}

#[test]
fn a_hidden_region_that_does_not_exist_is_damage() {
    let text = fog_played(Difficulty::Easy).to_json();
    let bad = text.replacen("\"hidden\":[", "\"hidden\":[99,", 1);
    assert_ne!(bad, text);
    assert!(matches!(
        SavedGame::from_json(&bad),
        Err(JsonError::Damaged(_))
    ));
}
