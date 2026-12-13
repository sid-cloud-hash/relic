//! Scan options: user exclusion patterns and their validation.

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Exclusion {
    /// Lowercased path segments. Matching is case-insensitive so a Windows
    /// scan behaves the same as it does on a case-sensitive filesystem.
    segments: Vec<String>,
}

impl ScanOptions {
    /// Build options from user-provided names or root-relative paths.
    ///
    /// A single segment (`generated`) matches that name at any depth. A
    /// multi-segment entry (`docs/generated`) matches from the scan root.
    /// Entries are names only: globs and separators other than `/` are not
    /// interpreted.
    pub fn from_exclusions(entries: Vec<String>) -> Result<Self, ScanOptionsError> {
        if entries.len() > MAX_EXCLUSIONS {
            return Err(ScanOptionsError::TooManyExclusions);
        }

        let mut exclusions = Vec::new();
        let mut seen = HashSet::new();
        for entry in entries {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                return Err(ScanOptionsError::EmptyExclusion);
            }
            if trimmed.chars().count() > MAX_EXCLUSION_CHARS {
                return Err(ScanOptionsError::ExclusionTooLong);
            }
            if trimmed.contains('\\') || trimmed.contains(':') {
                return Err(ScanOptionsError::UnsupportedCharacter);
            }
            if trimmed.chars().any(char::is_control) {
                return Err(ScanOptionsError::UnsupportedCharacter);
            }
            if trimmed.starts_with('/') || Path::new(trimmed).is_absolute() {
                return Err(ScanOptionsError::AbsoluteExclusion);
            }

            let mut segments = Vec::new();
            for segment in trimmed.split('/') {
                if segment.is_empty() || segment == "." || segment == ".." {
                    return Err(ScanOptionsError::InvalidSegment);
                }
                segments.push(segment.to_lowercase());
            }
            if seen.insert(segments.join("/")) {
                exclusions.push(Exclusion { segments });
            }
        }

        Ok(Self { exclusions })
    }

    pub(crate) fn excludes(&self, relative_path: &str) -> bool {
        if self.exclusions.is_empty() {
            return false;
        }
        let lower = relative_path.to_lowercase();
        let components: Vec<&str> = lower.split('/').collect();
        self.exclusions.iter().any(|exclusion| {
            if exclusion.segments.len() == 1 {
                return components
                    .iter()
                    .any(|component| *component == exclusion.segments[0].as_str());
            }
            components.len() >= exclusion.segments.len()
                && components
                    .iter()
                    .zip(exclusion.segments.iter())
                    .all(|(component, segment)| *component == segment.as_str())
        })
    }
}

/// Path-free validation failures for `ScanOptions`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanOptionsError {
    TooManyExclusions,
    EmptyExclusion,
    ExclusionTooLong,
    AbsoluteExclusion,
    UnsupportedCharacter,
    InvalidSegment,
}

impl fmt::Display for ScanOptionsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ScanOptionsError::TooManyExclusions => {
                formatter.write_str("At most 32 exclusions can be applied to one scan.")
            }
            ScanOptionsError::EmptyExclusion => {
                formatter.write_str("An exclusion cannot be empty.")
            }
            ScanOptionsError::ExclusionTooLong => {
                formatter.write_str("An exclusion is longer than 128 characters.")
            }
            ScanOptionsError::AbsoluteExclusion => {
                formatter.write_str("Exclusions must be relative to the selected folder.")
            }
            ScanOptionsError::UnsupportedCharacter => {
                formatter.write_str("An exclusion contains an unsupported character.")
            }
            ScanOptionsError::InvalidSegment => {
                formatter.write_str("An exclusion contains an empty or dot path segment.")
            }
        }
    }
}

impl std::error::Error for ScanOptionsError {}
