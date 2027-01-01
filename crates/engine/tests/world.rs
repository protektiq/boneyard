//! World files: the format, and the boards of the Catacombs.

use std::collections::BTreeSet;

use engine::{Difficulty, GENERATOR_VERSION, Rating, Technique, World, WorldError};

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
