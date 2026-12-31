use engine::{Board, BoardError, Cell, JsonError, Region, Rule};

/// A board with one region for each kind of rule, and one with none.
fn every_rule() -> Board {
    let rules = [
        Some(Rule::Sum(7)),
        Some(Rule::GreaterThan(3)),
        Some(Rule::LessThan(4)),
        Some(Rule::AllEqual),
        Some(Rule::AllDifferent),
        None,
    ];
    let regions = (0u8..)
        .zip(rules)
        .map(|(row, rule)| Region {
            cells: vec![Cell { row, col: 0 }, Cell { row, col: 1 }],
            rule,
        })
        .collect();
    Board::new(regions).unwrap()
}

#[test]
fn a_board_survives_a_round_trip() {
    let board = every_rule();
    assert_eq!(Board::from_json(&board.to_json()).unwrap(), board);
}

#[test]
fn the_format_is_stable_and_carries_its_version() {
    // Saved boards depend on this exact text. A change needs a new version.
    let board = Board::new(vec![
        Region {
            cells: vec![Cell { row: 0, col: 0 }],
            rule: Some(Rule::Sum(5)),
        },
        Region {
            cells: vec![Cell { row: 0, col: 1 }],
            rule: None,
        },
    ])
    .unwrap();
    assert_eq!(
        board.to_json(),
        r#"{"version":1,"regions":[{"cells":[{"row":0,"col":0}],"rule":{"kind":"sum","value":5}},{"cells":[{"row":0,"col":1}]}]}"#
    );
}

#[test]
fn another_format_version_is_refused_by_number() {
    // A later format may look nothing like this one.
    let result = Board::from_json(r#"{"version":2,"shape":"something new"}"#);
    assert!(matches!(result, Err(JsonError::Version(2))), "{result:?}");
}

#[test]
fn damaged_json_returns_an_error() {
    for text in [
        "",
        "not json",
        "[]",
        "{}",
        r#"{"version":1}"#,
        r#"{"regions":[{"cells":[{"row":0,"col":0}]}]}"#,
        r#"{"version":1,"regions":[{"cells":[{"row":0,"col":256}]}]}"#,
        r#"{"version":1,"regions":[{"cells":[{"row":0,"col":0}],"rul":{"kind":"all_equal"}}]}"#,
        r#"{"version":1,"regions":[{"cells":[{"row":0,"col":0}],"rule":{"kind":"odd"}}]}"#,
    ] {
        let result = Board::from_json(text);
        assert!(
            matches!(result, Err(JsonError::Syntax(_))),
            "{text}: {result:?}"
        );
    }
}

#[test]
fn a_loaded_board_is_checked_like_a_built_one() {
    let result = Board::from_json(r#"{"version":1,"regions":[{"cells":[]}]}"#);
    assert!(
        matches!(result, Err(JsonError::Board(BoardError::EmptyRegion))),
        "{result:?}"
    );
}
