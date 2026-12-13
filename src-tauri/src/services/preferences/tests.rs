
use super::*;

#[test]
fn preferences_round_trip_through_the_store() {
    let mut store = SqliteStore::in_memory().unwrap();
    let preferences = Preferences {
        default_exclusions: vec!["dist".into(), "target".into()],
        reduce_motion: true,
        theme: "dark".into(),
    };
    save_preferences(&mut store, &preferences).unwrap();
    assert_eq!(load_preferences(&store).unwrap(), preferences);
}

#[test]
fn missing_or_corrupt_values_fall_back_safely() {
    let mut store = SqliteStore::in_memory().unwrap();
    store
        .set_preferences(&[
            ("default_exclusions", "{not json"),
            ("reduce_motion", "maybe"),
        ])
        .unwrap();
    assert_eq!(load_preferences(&store).unwrap(), Preferences::default());
}

fn preferences_with(entries: Vec<String>) -> Preferences {
    Preferences {
        default_exclusions: entries,
        reduce_motion: false,
        theme: default_theme(),
    }
}

#[test]
fn invalid_preferences_are_rejected() {
    let too_many = preferences_with((0..33).map(|index| format!("skip-{index}")).collect());
    assert!(validate_preferences(&too_many).is_err());
    let control = preferences_with(vec!["bad\u{1}".into()]);
    assert!(validate_preferences(&control).is_err());
    let long = preferences_with(vec!["x".repeat(129)]);
    assert!(validate_preferences(&long).is_err());
    let backslash = preferences_with(vec!["logs\\private".into()]);
    assert!(validate_preferences(&backslash).is_err());
    let drive = preferences_with(vec!["C:cache".into()]);
    assert!(validate_preferences(&drive).is_err());
    let absolute = preferences_with(vec!["/etc".into()]);
    assert!(validate_preferences(&absolute).is_err());
    let dot_segment = preferences_with(vec!["docs/../private".into()]);
    assert!(validate_preferences(&dot_segment).is_err());
    let empty_segment = preferences_with(vec!["docs//private".into()]);
    assert!(validate_preferences(&empty_segment).is_err());
    let untrimmed = preferences_with(vec![" dist ".into()]);
    assert!(validate_preferences(&untrimmed).is_err());
    let blank = preferences_with(vec!["   ".into()]);
    assert!(validate_preferences(&blank).is_err());
}

#[test]
fn boundaries_of_the_exclusion_contract_are_accepted() {
    let longest = preferences_with(vec!["x".repeat(128)]);
    assert_eq!(validate_preferences(&longest), Ok(()));
    let nested = preferences_with(vec!["packages/app/build".into()]);
    assert_eq!(validate_preferences(&nested), Ok(()));
}

#[test]
fn stored_values_that_the_scan_engine_would_reject_are_dropped() {
    let mut store = SqliteStore::in_memory().unwrap();
    let stored = serde_json::json!([
        "dist",
        " dist ",
        "DIST",
        "C:\\temp",
        "/etc",
        "docs/../private",
        "bad\u{1}name",
        "x".repeat(129),
        42,
        "target",
        "Ä",
        "ä"
    ]);
    store
        .set_preferences(&[
            ("default_exclusions", stored.to_string().as_str()),
            ("reduce_motion", "true"),
            ("theme", "light"),
        ])
        .unwrap();

    let loaded = load_preferences(&store).unwrap();
    assert_eq!(
        loaded,
        Preferences {
            default_exclusions: vec!["dist".into(), "target".into(), "Ä".into()],
            reduce_motion: true,
            theme: "light".into(),
        }
    );
}

#[test]
fn stored_values_are_capped_at_the_scan_limit() {
    let mut store = SqliteStore::in_memory().unwrap();
    let stored = serde_json::to_string(
        &(0..40)
            .map(|index| format!("skip-{index}"))
            .collect::<Vec<_>>(),
    )
    .unwrap();
    store
        .set_preferences(&[("default_exclusions", stored.as_str())])
        .unwrap();

    assert_eq!(
        load_preferences(&store).unwrap().default_exclusions.len(),
        MAX_EXCLUSIONS
    );
}
