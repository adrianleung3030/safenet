//! Activity event reporter: batches events and flushes to the cloud API.
//!
//! Events are collected into a local [`Mutex<Vec>`] buffer. A background task
//! drains the buffer every `flush_interval_secs` seconds or when it reaches
//! `batch_size`, whichever comes first. Flushing is best-effort: if the cloud
//! API is unreachable the events are dropped with a warning (not retried).
//!
//! # Production hardening
//!
//! In production, add a local SQLite write-ahead log so events survive an
//! agent crash or temporary network outage:
//! - Write to WAL on `record()`.
//! - Delete from WAL on successful cloud flush.
//! - Replay WAL on agent startup.

use std::sync::{Arc, Mutex};
use tokio::time::{sleep, Duration};

use shared_types::{ActivityBatch, ActivityEvent};
use crate::config::AgentConfig;

pub struct ActivityReporter {
    buffer:  Mutex<Vec<ActivityEvent>>,
    config:  AgentConfig,
    client:  reqwest::Client,
}

impl ActivityReporter {
    pub fn new(config: AgentConfig) -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(10))
            .build()
            .expect("Failed to build reporter HTTP client");
        Self {
            buffer: Mutex::new(Vec::new()),
            config,
            client,
        }
    }

    /// Buffer one activity event for the next flush.
    pub async fn record(&self, event: ActivityEvent) {
        let len = {
            let mut buf = self.buffer.lock().unwrap();
            buf.push(event);
            buf.len()
        }; // MutexGuard dropped here, safe to await below

        if len >= self.config.batch_size {
            self.flush().await;
        }
    }

    /// Drain the buffer and POST to the cloud events API.
    pub async fn flush(&self) {
        let events: Vec<ActivityEvent> = {
            let mut buf = self.buffer.lock().unwrap();
            std::mem::take(&mut *buf)
        };

        if events.is_empty() {
            return;
        }

        let batch = ActivityBatch {
            agent_version: env!("CARGO_PKG_VERSION").to_string(),
            platform:      std::env::consts::OS.to_string(),
            events,
        };

        let url = format!("{}/api/v1/events", self.config.cloud_api_url);
        match self.client.post(&url).json(&batch).send().await {
            Ok(r) if r.status().is_success() => {
                tracing::debug!(count = batch.events.len(), "Events flushed");
            }
            Ok(r) => {
                tracing::warn!(status = %r.status(), count = batch.events.len(), "Event flush: non-200");
            }
            Err(e) => {
                tracing::warn!(error = %e, count = batch.events.len(), "Event flush: network error");
            }
        }
    }

    /// Background task: flush on a timer.
    pub async fn flush_loop(self: Arc<Self>) {
        let interval = Duration::from_secs(self.config.flush_interval_secs);
        loop {
            sleep(interval).await;
            self.flush().await;
        }
    }
}
