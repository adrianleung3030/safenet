//! Filter engine: central decision layer.
//!
//! Every intercepted TCP connection is handled by [`FilterEngine::handle`].
//! It extracts the hostname, evaluates the rule cache, then executes the
//! policy decision (allow / block / inspect / flag).

pub mod proxy;
pub mod sni;

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use anyhow::Result;
use chrono::Utc;
use tokio::net::TcpStream;
use uuid::Uuid;

use shared_types::{ActivityEvent, Protocol, RuleAction};
use crate::{
    cache::RuleCache,
    classifier::ClassifierClient,
    config::AgentConfig,
    metrics::Metrics,
    reporter::ActivityReporter,
    tls::TlsInterceptor,
};

#[derive(Clone)]
pub struct FilterEngine {
    pub cache:  Arc<RuleCache>,
    reporter:   Arc<ActivityReporter>,
    metrics:    Arc<Metrics>,
    classifier: ClassifierClient,
    tls:        Arc<TlsInterceptor>,
    config:     AgentConfig,
}

impl FilterEngine {
    pub fn new(
        cache:    Arc<RuleCache>,
        reporter: Arc<ActivityReporter>,
        metrics:  Arc<Metrics>,
        config:   AgentConfig,
    ) -> Self {
        let classifier = ClassifierClient::new(&config.classifier_url);
        let tls        = Arc::new(TlsInterceptor::new(&config));
        Self { cache, reporter, metrics, classifier, tls, config }
    }

    /// Handle one intercepted TCP connection.
    ///
    /// - `client`: stream from the OS hook (client side).
    /// - `dest`: original destination the client intended to connect to.
    /// - `is_tls`: true when `dest.port() == 443`.
    pub async fn handle(
        &self,
        client:  TcpStream,
        dest:    SocketAddr,
        is_tls:  bool,
    ) -> Result<()> {
        self.metrics.total.fetch_add(1, Ordering::Relaxed);

        let protocol  = if is_tls { Protocol::Https } else { Protocol::Http };
        let dest_port = dest.port();

        // ── 1. Extract hostname ───────────────────────────────────────────────
        let hostname = if is_tls {
            sni::peek_sni(&client).await
                .unwrap_or_else(|| dest.ip().to_string())
        } else {
            dest.ip().to_string()
        };

        tracing::debug!(hostname = %hostname, port = dest_port, tls = is_tls, "intercepted");

        // ── 2. Policy decision ────────────────────────────────────────────────
        let (action, matched_rule) = match self.cache.evaluate(&hostname) {
            Some((a, r)) => (a, Some(r)),
            None          => (RuleAction::Allow, None),
        };

        // ── 3. Execute ────────────────────────────────────────────────────────
        let (tls_inspected, category, confidence) = match &action {

            RuleAction::Block => {
                self.metrics.blocked.fetch_add(1, Ordering::Relaxed);
                tracing::info!(hostname = %hostname, "blocked");
                // Drop the stream to refuse the connection.
                drop(client);
                self.record(ActivityEvent {
                    id:            Uuid::new_v4().to_string(),
                    student_id:    self.config.student_id.clone(),
                    hostname,
                    url:           None,
                    protocol,
                    dest_port,
                    action:        RuleAction::Block,
                    matched_rule,
                    category:      None,
                    confidence:    None,
                    tls_inspected: false,
                    timestamp:     Utc::now(),
                    duration_ms:   None,
                }).await;
                return Ok(());
            }

            RuleAction::Inspect if is_tls && self.config.tls_inspection_enabled => {
                self.metrics.inspected.fetch_add(1, Ordering::Relaxed);
                match self.tls.intercept(client, &hostname, dest).await {
                    Ok(r) => {
                        tracing::info!(hostname = %hostname, alert = r.alert, "inspected");
                        (true, r.category, r.confidence)
                    }
                    Err(e) => {
                        // Fail open: inspection error should not break connectivity.
                        tracing::warn!(hostname = %hostname, error = %e, "inspection failed, failing open");
                        (false, None, None)
                    }
                }
            }

            _ => {
                self.metrics.allowed.fetch_add(1, Ordering::Relaxed);
                proxy::tunnel(client, dest).await?;
                (false, None, None)
            }
        };

        // ── 4. Record activity ────────────────────────────────────────────────
        self.record(ActivityEvent {
            id:            Uuid::new_v4().to_string(),
            student_id:    self.config.student_id.clone(),
            hostname,
            url:           None,
            protocol,
            dest_port,
            action,
            matched_rule,
            category,
            confidence,
            tls_inspected,
            timestamp:     Utc::now(),
            duration_ms:   None,
        }).await;

        Ok(())
    }

    async fn record(&self, event: ActivityEvent) {
        self.reporter.record(event).await;
    }
}
