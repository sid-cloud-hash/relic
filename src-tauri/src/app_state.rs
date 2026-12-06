use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use uuid::Uuid;

use crate::discovery::ScanCancellation;
use crate::services::archaeology::ArchaeologyService;

/// Enough handles to cover a picker result, a retry, and a second window
/// interaction without keeping a growing list of user folders in memory.
const MAX_SOURCE_TOKENS: usize = 8;

/// The service owns the single SQLite connection behind its own mutex, so a
/// scan never blocks vault reads. `scan_gate` serializes expensive scans
/// without holding the store. Both are shared through `Arc` so a scan can move
/// onto a blocking worker thread while the commands keep serving.
pub struct AppState {
    pub service: Arc<ArchaeologyService>,
    pub scan_gate: Arc<Mutex<()>>,
    scan_sequence: Arc<AtomicU64>,
    cancelled_through: Arc<AtomicU64>,
    source_tokens: Mutex<SourceTokens>,
    pending_drop: Mutex<Option<PathBuf>>,
}

/// The renderer receives an opaque token for a folder chosen in the native
/// picker. The absolute path stays in the Rust process, so a compromised
/// renderer cannot request an arbitrary directory by inventing a path string;
/// it can only replay a folder the user already selected.
#[derive(Default)]
struct SourceTokens {
    paths: HashMap<String, PathBuf>,
    order: VecDeque<String>,
}

impl AppState {
    pub fn new(service: ArchaeologyService) -> Self {
        Self {
            service: Arc::new(service),
            scan_gate: Arc::new(Mutex::new(())),
            scan_sequence: Arc::new(AtomicU64::new(0)),
            cancelled_through: Arc::new(AtomicU64::new(0)),
            source_tokens: Mutex::new(SourceTokens::default()),
            pending_drop: Mutex::new(None),
        }
    }

    /// Records a folder dropped onto the window. The path stays here; the
    /// renderer polls [`take_dropped_source`] and receives an opaque token
    /// instead. Anything other than exactly one existing folder is ignored.
    pub fn stage_drop(&self, paths: &[PathBuf]) -> bool {
        let [path] = paths else {
            return false;
        };
        if !path.is_absolute() || !path.is_dir() {
            return false;
        }
        let mut pending = self
            .pending_drop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *pending = Some(path.clone());
        true
    }

    /// Exchanges the staged folder, if any, for a fresh source token.
    pub fn take_dropped_source(&self) -> Option<String> {
        let path = self
            .pending_drop
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()?;
        Some(self.register_source(path))
    }

    /// Issues a fresh handle for one picker selection. The token is a random
    /// UUID, not a derived value, and the oldest handle is evicted once the
    /// bounded registry is full.
    pub fn register_source(&self, path: PathBuf) -> String {
        let token = Uuid::new_v4().to_string();
        let mut registry = self
            .source_tokens
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while registry.order.len() >= MAX_SOURCE_TOKENS {
            if let Some(oldest) = registry.order.pop_front() {
                registry.paths.remove(&oldest);
            }
        }
        registry.order.push_back(token.clone());
        registry.paths.insert(token.clone(), path);
        token
    }

    /// Resolves a handle only when it is a well-formed token that this process
    /// issued. Unknown or malformed values are treated identically.
    pub fn resolve_source(&self, token: &str) -> Option<PathBuf> {
        if Uuid::parse_str(token).is_err() {
            return None;
        }
        let registry = self
            .source_tokens
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        registry.paths.get(token).cloned()
    }

    /// Allocates the generation for an incoming scan request. This happens
    /// before the scan gate is taken, so a cancel aimed at a request that is
    /// still queued is not erased when that request starts.
    pub fn begin_scan(&self) -> ScanCancellation {
        let generation = self.scan_sequence.fetch_add(1, Ordering::SeqCst) + 1;
        ScanCancellation::new(generation, Arc::clone(&self.cancelled_through))
    }

    /// Cancels the newest scan request and any older one still winding down.
    /// Later requests allocate higher generations and are unaffected.
    pub fn request_cancel(&self) {
        let latest = self.scan_sequence.load(Ordering::SeqCst);
        self.cancelled_through.fetch_max(latest, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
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
}
