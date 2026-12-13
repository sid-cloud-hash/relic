
use super::*;
use crate::{discovery::ScanLimits, persistence::sqlite::SqliteStore};

fn state() -> AppState {
    AppState::new(ArchaeologyService::new(
        SqliteStore::in_memory().unwrap(),
        ScanLimits::for_test(),
    ))
}

#[test]
fn malformed_tokens_are_rejected_without_a_lookup() {
    let state = state();
    assert!(state.resolve_source("").is_none());
    assert!(state.resolve_source("C:\\Windows").is_none());
    assert!(state.resolve_source("../").is_none());
}

#[test]
fn registered_sources_resolve_and_evict_oldest_first() {
    let state = state();
    let mut tokens = Vec::new();
    for index in 0..=MAX_SOURCE_TOKENS {
        tokens.push(state.register_source(PathBuf::from(format!("/tmp/source-{index}"))));
    }

    assert!(state.resolve_source(&tokens[0]).is_none());
    assert_eq!(
        state.resolve_source(&tokens[1]),
        Some(PathBuf::from("/tmp/source-1"))
    );
    assert_eq!(
        state.resolve_source(tokens.last().unwrap()),
        Some(PathBuf::from(format!("/tmp/source-{MAX_SOURCE_TOKENS}")))
    );
}
