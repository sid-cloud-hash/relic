use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use crate::discovery::ScanCancellation;
use crate::services::archaeology::ArchaeologyService;

/// The SQLite connection is single-threaded, so command access is serialized.
/// Scan generations live outside that lock so `cancel_scan` can respond while
/// a scan holds the service.
pub struct AppState {
    pub service: Mutex<ArchaeologyService>,
    scan_sequence: AtomicU64,
    cancelled_through: AtomicU64,
}

impl AppState {
    pub fn new(service: ArchaeologyService) -> Self {
        Self {
            service: Mutex::new(service),
            scan_sequence: AtomicU64::new(0),
            cancelled_through: AtomicU64::new(0),
        }
    }

    /// Allocates the generation for an incoming scan request. This happens
    /// before the service lock is taken, so a cancel aimed at a request that
    /// is still queued is not erased when that request starts.
    pub fn begin_scan(&self) -> ScanCancellation<'_> {
        let generation = self.scan_sequence.fetch_add(1, Ordering::SeqCst) + 1;
        ScanCancellation::new(generation, &self.cancelled_through)
    }

    /// Cancels the newest scan request and any older one still winding down.
    /// Later requests allocate higher generations and are unaffected.
    pub fn request_cancel(&self) {
        let latest = self.scan_sequence.load(Ordering::SeqCst);
        self.cancelled_through.fetch_max(latest, Ordering::SeqCst);
    }
}
