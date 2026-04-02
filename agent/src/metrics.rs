//! Atomic runtime counters for the agent control server /status endpoint.

use std::sync::atomic::{AtomicU64, Ordering};
use serde_json::json;

#[derive(Debug, Default)]
pub struct Metrics {
    pub total:     AtomicU64,
    pub allowed:   AtomicU64,
    pub blocked:   AtomicU64,
    pub inspected: AtomicU64,
    pub flagged:   AtomicU64,
}

impl Metrics {
    pub fn new() -> Self { Self::default() }

    pub fn snapshot(&self) -> serde_json::Value {
        json!({
            "total":     self.total.load(Ordering::Relaxed),
            "allowed":   self.allowed.load(Ordering::Relaxed),
            "blocked":   self.blocked.load(Ordering::Relaxed),
            "inspected": self.inspected.load(Ordering::Relaxed),
            "flagged":   self.flagged.load(Ordering::Relaxed),
        })
    }
}
