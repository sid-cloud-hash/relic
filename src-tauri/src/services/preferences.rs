//! Local-only user preferences.
//!
//! Preferences live in the existing `preference` table and never leave the
//! device. Corrupt or missing values fall back to defaults instead of
//! preventing the app from starting; writes are validated strictly.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::persistence::sqlite::{SqliteStore, StoreError};

pub const DEFAULT_EXCLUSIONS_KEY: &str = "default_exclusions";
pub const REDUCE_MOTION_KEY: &str = "reduce_motion";
pub const THEME_KEY: &str = "theme";
pub const MAX_EXCLUSIONS: usize = 32;
pub const MAX_EXCLUSION_LENGTH: usize = 128;
pub const MAX_PREFERENCES_BYTES: usize = 8 * 1024;

fn default_theme() -> String {
    "system".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub default_exclusions: Vec<String>,
    pub reduce_motion: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            default_exclusions: Vec::new(),
            reduce_motion: false,
            theme: default_theme(),
        }
    }
}

fn normalize_theme(value: Option<&str>) -> String {
    match value {
        Some("light") => "light".to_string(),
        Some("dark") => "dark".to_string(),
        _ => default_theme(),
    }
}

fn has_control_characters(value: &str) -> bool {
    value.chars().any(char::is_control)
}

/// Mirrors the scan exclusion contract so a saved default can never pre-fill
/// the consent screen with an entry the scan engine will reject.
fn normalize_exclusion(value: &str) -> Option<String> {
    let trimmed = value.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > MAX_EXCLUSION_LENGTH
        || has_control_characters(trimmed)
        || trimmed.contains('\\')
        || trimmed.contains(':')
        || trimmed.starts_with('/')
        || Path::new(trimmed).is_absolute()
        || trimmed
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// Best-effort read of stored values. Unknown JSON shapes, non-string entries,
/// over-long entries, and unreadable motion values are discarded rather than
/// surfaced as errors, so a corrupt row can never block the UI.
pub fn parse_preferences(
    exclusions_json: Option<&str>,
    motion: Option<&str>,
    theme: Option<&str>,
) -> Preferences {
    let mut default_exclusions: Vec<String> = Vec::new();
    if let Some(values) =
        exclusions_json.and_then(|raw| serde_json::from_str::<Vec<serde_json::Value>>(raw).ok())
    {
        for value in values {
            let Some(candidate) = value.as_str() else {
                continue;
            };
            let Some(trimmed) = normalize_exclusion(candidate) else {
                continue;
            };
            let key = trimmed.to_lowercase();
            if default_exclusions
                .iter()
                .any(|entry| entry.to_lowercase() == key)
            {
                continue;
            }
            default_exclusions.push(trimmed);
            if default_exclusions.len() == MAX_EXCLUSIONS {
                break;
            }
        }
    }

    Preferences {
        default_exclusions,
        reduce_motion: motion == Some("true"),
        theme: normalize_theme(theme),
    }
}

/// Strict validation for a value that is about to be persisted.
pub fn validate_preferences(preferences: &Preferences) -> Result<(), String> {
    if !matches!(preferences.theme.as_str(), "system" | "light" | "dark") {
        return Err("Theme must be system, light, or dark.".to_string());
    }
    if preferences.default_exclusions.len() > MAX_EXCLUSIONS {
        return Err(format!(
            "At most {MAX_EXCLUSIONS} default exclusions can be saved."
        ));
    }
    if preferences
        .default_exclusions
        .iter()
        .any(|entry| entry.trim() != entry || entry.trim().is_empty())
    {
        return Err("Default exclusions must be trimmed, non-empty relative paths.".to_string());
    }
    if preferences
        .default_exclusions
        .iter()
        .any(|entry| has_control_characters(entry))
    {
        return Err("Default exclusions cannot contain control characters.".to_string());
    }
    if preferences
        .default_exclusions
        .iter()
        .any(|entry| entry.chars().count() > MAX_EXCLUSION_LENGTH)
    {
        return Err(format!(
            "Keep each default exclusion under {MAX_EXCLUSION_LENGTH} characters."
        ));
    }
    if preferences
        .default_exclusions
        .iter()
        .any(|entry| entry.contains('\\') || entry.contains(':'))
    {
        return Err("Default exclusions cannot contain backslashes or drive letters.".to_string());
    }
    if preferences
        .default_exclusions
        .iter()
        .any(|entry| entry.starts_with('/') || Path::new(entry).is_absolute())
    {
        return Err("Default exclusions must be relative to the selected folder.".to_string());
    }
    if preferences.default_exclusions.iter().any(|entry| {
        entry
            .split('/')
            .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    }) {
        return Err("Default exclusions cannot contain empty, “.”, or “..” segments.".to_string());
    }
    let serialized = serde_json::to_string(preferences)
        .map_err(|_| "Preferences could not be serialized.".to_string())?;
    if serialized.len() > MAX_PREFERENCES_BYTES {
        return Err("Preferences are too large to save.".to_string());
    }
    Ok(())
}

pub fn load_preferences(store: &SqliteStore) -> Result<Preferences, StoreError> {
    let exclusions = store.get_preference(DEFAULT_EXCLUSIONS_KEY)?;
    let motion = store.get_preference(REDUCE_MOTION_KEY)?;
    let theme = store.get_preference(THEME_KEY)?;
    Ok(parse_preferences(
        exclusions.as_deref(),
        motion.as_deref(),
        theme.as_deref(),
    ))
}

pub fn save_preferences(store: &mut SqliteStore, preferences: &Preferences) -> Result<(), String> {
    validate_preferences(preferences)?;
    let exclusions = serde_json::to_string(&preferences.default_exclusions)
        .map_err(|_| "Preferences could not be serialized.".to_string())?;
    let motion = if preferences.reduce_motion {
        "true"
    } else {
        "false"
    };
    store
        .set_preferences(&[
            (DEFAULT_EXCLUSIONS_KEY, exclusions.as_str()),
            (REDUCE_MOTION_KEY, motion),
            (THEME_KEY, preferences.theme.as_str()),
        ])
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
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
}
