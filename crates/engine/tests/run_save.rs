//! Short runs, and keeping a run between visits.

use engine::{
    Cell, Difficulty, Direction, GENERATOR_VERSION, Game, Half, JsonError, POWERS, Power, Puzzle,
    RUN_BOARDS, RUN_SAVE_VERSION, Run, RunEnd, SavedRun, power_offer, run_boards,
};

/// The first board of a seed's run, with its puzzle.
fn board(seed: u64, number: usize) -> (Puzzle, Game) {
    let boards = run_boards(seed, GENERATOR_VERSION).expect("a run");
    let built = boards[number].build().expect("a board");
    let game = built.game();
    (built.puzzle, game)
}

/// Whether the domino, as it faces now, would go from `at` to `other`.
fn faces(game: &Game, index: usize, at: Cell, other: Cell) -> bool {
    let facing = game.facing(index).expect("a domino");
    let way = if at.row == other.row {
        if other.col > at.col {
            Direction::Right
        } else {
            Direction::Left
        }
    } else if other.row > at.row {
        Direction::Down
    } else {
        Direction::Up
    };
    facing == way
}

/// Sets every domino down where the generator had it, at no cost.
fn solve(run: &mut Run, puzzle: &Puzzle) {
    for placement in &puzzle.solution {
        let [(a, x), (b, y)] = placement.halves();
        let index = (0..puzzle.dominoes.len())
            .find(|&index| {
                let domino = run.game().dominoes()[index];
                let pair = (domino.first(), domino.second());
                run.game().placement(index).is_none() && (pair == (x, y) || pair == (y, x))
            })
            .expect("in the tray");
        let (at, other) = if run.game().dominoes()[index].first() == x {
            (a, b)
        } else {
            (b, a)
        };
        // Turning in the tray is free, and gets it facing the right way.
        while !faces(run.game(), index, at, other) {
            run.rotate(index).expect("turns in the tray");
        }
        run.place(index, at).expect("fits");
    }
    assert!(run.game().is_solved());
}

fn saved(run: Run, puzzle: Puzzle) -> SavedRun {
    SavedRun {
        run,
        puzzle,
        started: true,
        elapsed_ms: 4_200,
    }
}

fn round_trip(save: &SavedRun) {
    assert_eq!(SavedRun::from_json(&save.to_json()).as_ref(), Ok(save));
}

/// A seed whose first offer has `power`.
fn offering(power: Power) -> u64 {
    (0..100)
        .find(|&seed| power_offer(seed, 1).contains(&power))
        .expect("every power is offered")
}

/// A run on its second board, holding `power`.
fn holding(power: Power) -> (Run, Puzzle) {
    let seed = offering(power);
    let (first, game) = board(seed, 0);
    let mut run = Run::new(seed, game);
    solve(&mut run, &first);
    run.choose(power).expect("on offer");
    let (second, game) = board(seed, 1);
    run.next_board(game).expect("solved and chosen");
    (run, second)
}

#[test]
fn a_short_run_is_won_on_its_last_board() {
    let (first, game) = board(7, 0);
    let mut run = Run::short(7, game, 2);
    assert_eq!((run.seed(), run.length(), run.board_number()), (7, 2, 1));
    solve(&mut run, &first);
    assert_eq!(run.end(), None);
    run.choose(run.offer().expect("an offer")[0])
        .expect("taken");
    let (second, game) = board(7, 1);
    run.next_board(game).expect("goes on");
    solve(&mut run, &second);
    assert_eq!(run.end(), Some(RunEnd::Won));
    assert_eq!(run.offer(), None);
    round_trip(&saved(run, second));
}

#[test]
fn a_run_is_never_longer_than_the_full_one_or_shorter_than_a_board() {
    let (_, game) = board(1, 0);
    assert_eq!(Run::new(1, game.clone()).length(), RUN_BOARDS);
    assert_eq!(Run::short(1, game.clone(), 99).length(), RUN_BOARDS);
    assert_eq!(Run::short(1, game, 0).length(), 1);
}

#[test]
fn a_run_survives_a_round_trip_at_every_stage() {
    let (puzzle, game) = board(3, 0);
    let mut run = Run::new(3, game);
    round_trip(&saved(run.clone(), puzzle.clone()));

    // Dominoes down, one lifted.
    run.place(0, puzzle.solution[0].halves()[0].0).ok();
    run.rotate(1).expect("turns");
    round_trip(&saved(run.clone(), puzzle.clone()));

    let mut run = Run::new(3, board(3, 0).1);
    solve(&mut run, &puzzle);
    round_trip(&saved(run.clone(), puzzle.clone()));
    run.choose(run.offer().expect("an offer")[1])
        .expect("taken");
    round_trip(&saved(run.clone(), puzzle.clone()));

    run.give_up();
    let mut given_up = Run::new(3, board(3, 0).1);
    given_up.give_up();
    round_trip(&saved(given_up, puzzle));
}

#[test]
fn a_swap_and_its_original_are_kept() {
    let (mut run, puzzle) = holding(Power::SwapValue);
    let old = run.game().dominoes()[0];
    let value = (old.first() + 1) % 7;
    run.swap_value(0, Half::First, value).expect("held");
    let save = saved(run, puzzle);
    round_trip(&save);
    let back = SavedRun::from_json(&save.to_json()).expect("reads");
    assert_eq!(back.run.swapped_from(0), Some(old));
    assert_eq!(back.run.game().dominoes()[0].first(), value);
}

#[test]
fn a_relaxed_rule_is_kept() {
    let (mut run, puzzle) = holding(Power::Relax);
    let regions = run.game().board().regions().len();
    assert!((0..regions).any(|region| run.relax(region).is_ok()));
    assert_ne!(run.game().board(), &puzzle.board);
    round_trip(&saved(run, puzzle));
}

#[test]
fn an_unlocked_board_and_a_held_power_are_kept() {
    let (mut run, puzzle) = holding(Power::Unlock);
    assert_eq!(run.held(Power::Unlock), 1);
    round_trip(&saved(run.clone(), puzzle.clone()));
    let [a, b] = [puzzle.solution[0], puzzle.solution[1]].map(|p| p.halves()[0].0);
    let _ = run.place(0, a);
    let _ = run.place(1, b);
    if run.unlock_board().is_ok() {
        assert!(!run.is_locked(0));
    }
    round_trip(&saved(run, puzzle));
}

#[test]
fn damaged_and_altered_saves_are_refused() {
    let (puzzle, game) = board(3, 0);
    let text = saved(Run::new(3, game), puzzle).to_json();
    assert!(text.starts_with(&format!("{{\"version\":{RUN_SAVE_VERSION},")));
    for bad in ["", "[]", "{}", "{\"version\":1,", &text[..text.len() / 2]] {
        assert!(SavedRun::from_json(bad).is_err(), "{bad}");
    }
    assert_eq!(
        SavedRun::from_json("{\"version\":99}"),
        Err(JsonError::Version(99))
    );
    for (from, to) in [
        ("\"number\":1", "\"number\":0"),
        ("\"number\":1", "\"number\":9"),
        ("\"length\":8", "\"length\":9"),
        ("\"newest\":null", "\"newest\":0"),
        ("\"freed\":[]", "\"freed\":[0]"),
        ("\"swapped\":[]", "\"swapped\":[[99,[0,0]]]"),
        ("\"end\":null", "\"end\":\"won\""),
    ] {
        let altered = text.replace(from, to);
        assert_ne!(altered, text, "{from}");
        assert!(SavedRun::from_json(&altered).is_err(), "{to}");
    }
}

#[test]
fn a_rule_no_power_could_have_made_is_refused() {
    let (puzzle, game) = board(3, 0);
    let text = saved(Run::new(3, game), puzzle).to_json();
    let start = text.find("\"rules\":[").expect("rules") + "\"rules\":[".len();
    let end = start + text[start..].find(']').expect("the end of the rules");
    let blank = vec!["null"; text[start..end].split(',').count()].join(",");
    let altered = format!("{}{blank}{}", &text[..start], &text[end..]);
    assert!(SavedRun::from_json(&altered).is_err());
}

#[test]
fn every_power_has_a_name_in_a_save() {
    for power in POWERS {
        let (run, puzzle) = match power {
            // Gained at once, so never held.
            Power::GainLifts => continue,
            _ => holding(power),
        };
        round_trip(&saved(run, puzzle));
    }
}

#[test]
fn a_built_board_deals_the_same_game() {
    for fogged in [false, true] {
        let boards = run_boards(11, GENERATOR_VERSION).expect("a run");
        let entry = boards
            .iter()
            .find(|board| board.fogged == fogged && board.difficulty == Difficulty::Medium)
            .expect("both kinds");
        let built = entry.build().expect("a board");
        let dealt = built.saved();
        assert_eq!(dealt.history.game(), &built.game());
        assert_eq!(dealt.puzzle, built.puzzle);
    }
}
