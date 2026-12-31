#[test]
fn version_matches_the_engine_package() {
    assert_eq!(engine::version(), "0.1.0");
}
