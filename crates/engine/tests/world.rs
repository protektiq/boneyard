//! World files: the format, and the boards of the Catacombs.

use std::collections::BTreeSet;

use engine::{Difficulty, GENERATOR_VERSION, Progress, Rating, Technique, World, WorldError};

const CATACOMBS: &str = include_str!("../../../content/catacombs.json");

fn catacombs() -> World {
    World::from_json(CATACOMBS).unwrap()
}

#[test]
fn the_catacombs_have_six_boards_and_a_boss() {
    let world = catacombs();
    assert_eq!(world.name, "Catacombs");
    assert_eq!(world.boards.len(), 6);
    let ids: BTreeSet<&str> = world.all().map(|board| board.id.as_str()).collect();
    assert_eq!(ids.len(), 7);
    assert!(world.boss.outline.is_some(), "the boss is shaped");
}

#[test]
fn every_catacombs_board_passes_the_fog_check() {
    for entry in catacombs().all() {
        let built = entry.build().unwrap();
        let puzzle = &built.puzzle;
        let hardest = puzzle.difficulty.steps().1;
        let deduction = puzzle
            .board
            .check_fog(&built.fog, &puzzle.dominoes, hardest)
            .unwrap_or_else(|error| panic!("{}: {error}", entry.id));
        assert!(deduction.solved, "{}", entry.id);

        let ruled = puzzle.board.regions().iter().filter(|r| r.rule.is_some());
        assert!(
            built.fog.lit().count() < ruled.count(),
            "{} hides nothing",
            entry.id
        );
    }
}

#[test]
fn difficulty_rises_from_the_first_board_to_the_boss() {
    let ratings: Vec<(String, Rating)> = catacombs()
        .all()
        .map(|entry| (entry.id.clone(), entry.build().unwrap().rating()))
        .collect();
    for pair in ratings.windows(2) {
        assert!(pair[0].1 < pair[1].1, "{pair:?}");
    }
}

#[test]
fn the_boss_is_larger_than_every_other_board_and_fits_a_phone() {
    let world = catacombs();
    let boss = world.boss.build().unwrap().puzzle;
    for entry in &world.boards {
        let dominoes = entry.build().unwrap().puzzle.dominoes.len();
        assert!(boss.dominoes.len() > dominoes, "{}", entry.id);
    }
    // Seven columns is the widest board the layout tests cover.
    let outline = world.boss.outline.unwrap();
    assert!(outline.cells().iter().all(|cell| cell.col < 7));
}

fn file(boards: &str, boss: &str) -> String {
    format!(r#"{{"version":1,"name":"Test","boards":[{boards}],"boss":{boss}}}"#)
}

fn entry(id: &str) -> String {
    format!(r#"{{"id":"{id}","difficulty":"easy","seed":3,"generator_version":2}}"#)
}

#[test]
fn a_world_file_reads_back_what_it_says() {
    let boss = r#####"{"id":"b","difficulty":"medium","seed":18446744073709551615,
        "generator_version":2,"outline":["####","####"]}"#####;
    let world = World::from_json(&file(&entry("a"), boss)).unwrap();
    assert_eq!(world.boards[0].id, "a");
    assert_eq!(world.boards[0].difficulty, Difficulty::Easy);
    assert_eq!(world.boards[0].seed, 3);
    assert_eq!(world.boards[0].generator_version, 2);
    assert!(world.boards[0].outline.is_none());
    assert_eq!(world.boss.seed, u64::MAX);
    assert_eq!(world.boss.outline.as_ref().unwrap().cells().len(), 8);
}

#[test]
fn bad_world_files_are_errors() {
    let syntax = |text: &str| matches!(World::from_json(text), Err(WorldError::Syntax(_)));
    assert!(syntax(""));
    assert!(syntax("[1]"));
    assert!(syntax(&file(&entry("a"), "null")));
    // A misspelled field is not ignored.
    let typo = entry("b").replace("seed", "sede");
    assert!(syntax(&file(&entry("a"), &typo)));

    assert_eq!(
        World::from_json(r#"{"version":9}"#),
        Err(WorldError::Version(9))
    );
    assert_eq!(
        World::from_json(&file(&entry("a"), &entry("a"))),
        Err(WorldError::RepeatedId("a".into()))
    );
    let odd = entry("b").replace('}', r#####","outline":["###"]}"#####);
    assert!(matches!(
        World::from_json(&file(&entry("a"), &odd)),
        Err(WorldError::Outline { .. })
    ));
}

#[test]
fn a_board_that_cannot_be_built_is_an_error() {
    let newer = entry("b").replace(
        r#""generator_version":2"#,
        &format!(r#""generator_version":{}"#, GENERATOR_VERSION + 1),
    );
    let world = World::from_json(&file(&entry("a"), &newer)).unwrap();
    assert!(matches!(world.boss.build(), Err(WorldError::Board { .. })));
}

#[test]
fn the_rating_puts_the_hardest_step_before_the_amount_of_work() {
    let rating = |hardest, effort, dominoes| Rating {
        hardest,
        effort,
        dominoes,
    };
    assert!(rating(Technique::RegionLimit, 90, 14) < rating(Technique::OnlySpot, 10, 5));
    assert!(rating(Technique::OnlySpot, 10, 14) < rating(Technique::OnlySpot, 11, 5));
    assert!(rating(Technique::OnlySpot, 10, 5) < rating(Technique::OnlySpot, 10, 8));
}

fn solve(world: &World, progress: &mut Progress, ids: &[&str]) {
    for id in ids {
        assert!(world.is_open(id, progress), "{id} is locked");
        assert!(progress.record(world, id), "{id} was not recorded");
    }
}

fn open_boards(world: &World, progress: &Progress) -> Vec<String> {
    world
        .all()
        .filter(|board| world.is_open(&board.id, progress))
        .map(|board| board.id.replace("catacombs-", ""))
        .collect()
}

#[test]
fn only_the_first_board_is_open_at_the_start() {
    let world = catacombs();
    assert_eq!(open_boards(&world, &Progress::default()), ["1"]);
}

#[test]
fn solving_a_board_opens_the_next_path() {
    let world = catacombs();
    let mut progress = Progress::default();
    solve(&world, &mut progress, &["catacombs-1"]);
    assert_eq!(open_boards(&world, &progress), ["1", "2"]);
    solve(&world, &mut progress, &["catacombs-2"]);
    assert_eq!(open_boards(&world, &progress), ["1", "2", "3", "4"]);
}

#[test]
fn both_branches_lead_to_the_boss() {
    let world = catacombs();
    let branches = [
        ["catacombs-3", "catacombs-5"],
        ["catacombs-4", "catacombs-6"],
    ];
    for [first, second] in branches {
        let mut progress = Progress::default();
        solve(
            &world,
            &mut progress,
            &["catacombs-1", "catacombs-2", first],
        );
        assert!(!world.is_open("catacombs-boss", &progress));
        solve(&world, &mut progress, &[second, "catacombs-boss"]);
    }
}

#[test]
fn a_locked_or_unknown_board_cannot_be_recorded() {
    let world = catacombs();
    let mut progress = Progress::default();
    for id in ["catacombs-2", "catacombs-boss", "nowhere"] {
        assert!(!world.is_open(id, &progress), "{id}");
        assert!(!progress.record(&world, id), "{id}");
    }
    assert_eq!(progress, Progress::default());
    assert!(progress.record(&world, "catacombs-1"));
    assert!(!progress.record(&world, "catacombs-1"), "already solved");
}

#[test]
fn progress_survives_a_round_trip() {
    let world = catacombs();
    let mut progress = Progress::default();
    solve(&world, &mut progress, &["catacombs-1", "catacombs-2"]);
    let read = Progress::from_json(&progress.to_json()).unwrap();
    assert_eq!(read, progress);
    assert!(read.is_solved("catacombs-2"));
    assert!(!read.is_solved("catacombs-3"));
}

#[test]
fn damaged_progress_is_an_error() {
    for text in [
        "",
        "[1]",
        "{}",
        r#"{"version":1}"#,
        r#"{"version":1,"solved":[1]}"#,
        r#"{"version":9,"solved":[]}"#,
    ] {
        assert!(Progress::from_json(text).is_err(), "{text}");
    }
}

#[test]
fn a_path_must_come_from_an_earlier_board() {
    let after = |id: &str, from: &str| entry(id).replace('}', &format!(r#","after":["{from}"]}}"#));
    for boss in [after("b", "nowhere"), after("b", "b")] {
        assert!(matches!(
            World::from_json(&file(&entry("a"), &boss)),
            Err(WorldError::Path { .. })
        ));
    }
    let world = World::from_json(&file(&entry("a"), &after("b", "a"))).unwrap();
    assert_eq!(world.boss.after, ["a"]);
}

#[test]
fn a_board_knows_its_own_puzzle() {
    let world = catacombs();
    let boss = world.boss.build().unwrap().puzzle;
    assert!(world.boss.made(&boss));
    assert!(!world.boards[0].made(&boss));
    let mut plain = world.boss.clone();
    plain.outline = None;
    let square = plain.build().unwrap().puzzle;
    assert!(!world.boss.made(&square), "the outline differs");
}

#[test]
fn the_catacombs_tell_a_story_and_end_with_a_reward() {
    let world = catacombs();
    for board in world.all() {
        assert!(!board.story.is_empty(), "{} says nothing", board.id);
    }
    assert!(!world.ending.is_empty());
    assert!(!world.reward.is_empty());
}

#[test]
fn story_text_reads_back_and_may_be_left_out() {
    let boss = entry("b").replace('}', r#","story":"Down."}"#);
    let text = file(&entry("a"), &boss).replace(
        r#""name":"Test""#,
        r#""name":"Test","ending":["Up.","Out."],"reward":"A set.""#,
    );
    let world = World::from_json(&text).unwrap();
    assert_eq!(world.boards[0].story, "");
    assert_eq!(world.boss.story, "Down.");
    assert_eq!(world.ending, ["Up.", "Out."]);
    assert_eq!(world.reward, "A set.");

    let bare = World::from_json(&file(&entry("a"), &entry("b"))).unwrap();
    assert!(bare.ending.is_empty() && bare.reward.is_empty());
}

#[test]
fn the_reward_is_earned_by_solving_the_boss() {
    let world = catacombs();
    let mut progress = Progress::default();
    for id in ["catacombs-1", "catacombs-2", "catacombs-3", "catacombs-5"] {
        solve(&world, &mut progress, &[id]);
        assert!(!world.reward_earned(&progress), "{id}");
    }
    solve(&world, &mut progress, &["catacombs-boss"]);
    assert!(world.reward_earned(&progress));
}
