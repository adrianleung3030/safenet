//! SafeNet Agent: on-device network filter.
//!
//! # Service topology
//!
//! ```text
//! main()
//!  ├── load AgentConfig from env
//!  ├── seed RuleCache with defaults
//!  ├── spawn: policy sync loop  (polls cloud every N secs)
//!  ├── spawn: activity reporter flush loop
//!  ├── spawn: axum control server on :9090
//!  │    ├── GET  /health
//!  │    ├── GET  /status   (metrics snapshot)
//!  │    └── PUT  /policies (cloud pushes rules here)
//!  └── platform::run()  (blocks on OS network hook)
//! ```
//!
//! # Running
//!
//! ```bash
//! # Dev mode (no OS privilege needed; TCP listener on :8080)
//! SAFENET_STUDENT_ID=stu-001 cargo run --features dev-mode
//!
//! # Linux production (requires CAP_NET_ADMIN + iptables rules)
//! sudo SAFENET_STUDENT_ID=stu-001 cargo run --no-default-features
//! ```

mod cache;
mod classifier;
mod config;
mod filter;
mod metrics;
mod platform;
mod reporter;
mod tls;

use std::sync::Arc;
use anyhow::Result;
use axum::{extract::State, routing::{get, put}, Json, Router};
use tower_http::trace::TraceLayer;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use cache::RuleCache;
use config::AgentConfig;
use filter::FilterEngine;
use metrics::Metrics;
use reporter::ActivityReporter;
use shared_types::PolicySync;

// ── Expose cache reference on FilterEngine for the macOS IPC handler ─────────

impl FilterEngine {
    pub fn cache_ref(&self) -> Arc<RuleCache> { Arc::clone(&self.cache) }
}

// ── Application state ─────────────────────────────────────────────────────────

#[derive(Clone)]
struct AppState {
    cache:   Arc<RuleCache>,
    metrics: Arc<Metrics>,
}

// ── Entry point ───────────────────────────────────────────────────────────────

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "safenet_agent=debug,tower_http=warn".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    tracing::info!(
        version  = env!("CARGO_PKG_VERSION"),
        platform = std::env::consts::OS,
        "SafeNet Agent starting"
    );

    let config   = AgentConfig::from_env()?;
    let cache    = Arc::new(RuleCache::new());
    let reporter = Arc::new(ActivityReporter::new(config.clone()));
    let metrics  = Arc::new(Metrics::new());

    // Seed default rules so the agent is useful before the first cloud sync.
    seed_defaults(&cache);

    // Background: poll cloud for policy updates.
    tokio::spawn(cache::sync_loop(Arc::clone(&cache), config.clone()));

    // Background: flush activity events on a timer.
    tokio::spawn(Arc::clone(&reporter).flush_loop());

    // Background: axum control server.
    {
        let state = AppState { cache: Arc::clone(&cache), metrics: Arc::clone(&metrics) };
        let port  = config.control_port;
        tokio::spawn(async move {
            if let Err(e) = control_server(state, port).await {
                tracing::error!(error = ?e, "Control server failed");
            }
        });
    }

    // Main: OS network hook (blocks until shutdown).
    let engine = FilterEngine::new(
        Arc::clone(&cache),
        Arc::clone(&reporter),
        Arc::clone(&metrics),
        config.clone(),
    );

    platform::run(engine, &config).await
}

// ── Axum control server ───────────────────────────────────────────────────────

async fn control_server(state: AppState, port: u16) -> Result<()> {
    let app = Router::new()
        .route("/health",   get(health_handler))
        .route("/status",   get(status_handler))
        .route("/policies", put(policies_handler))
        .layer(TraceLayer::new_for_http())
        .with_state(state);

    let addr     = format!("127.0.0.1:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("Control server on http://{addr}");
    axum::serve(listener, app).await?;
    Ok(())
}

async fn health_handler() -> &'static str { "ok" }

async fn status_handler(State(s): State<AppState>) -> Json<serde_json::Value> {
    Json(serde_json::json!({
        "version":    env!("CARGO_PKG_VERSION"),
        "platform":   std::env::consts::OS,
        "rule_count": s.cache.len(),
        "last_sync":  s.cache.last_sync().map(|t| t.to_rfc3339()),
        "metrics":    s.metrics.snapshot(),
    }))
}

async fn policies_handler(
    State(s):        State<AppState>,
    Json(payload):   Json<PolicySync>,
) -> Json<serde_json::Value> {
    let count = payload.rules.len();
    s.cache.sync(payload.rules, payload.synced_at);
    tracing::info!(count, "Rules updated via control server push");
    Json(serde_json::json!({ "synced": count }))
}

// ── Default rules ─────────────────────────────────────────────────────────────

fn seed_defaults(cache: &RuleCache) {
    use shared_types::{ContentCategory, FilterRule, RuleAction};
    use chrono::Utc;

    let defaults = vec![
        FilterRule {
            id: 1, name: "Block adult content".into(),
            category: ContentCategory::Adult,
            domains: vec!["pornhub.com".into(), "xvideos.com".into()],
            action: RuleAction::Block, enabled: true, updated_at: Utc::now(),
        },
        FilterRule {
            id: 2, name: "Inspect social media".into(),
            category: ContentCategory::Social,
            domains: vec!["tiktok.com".into(), "instagram.com".into(), "snapchat.com".into()],
            action: RuleAction::Inspect, enabled: true, updated_at: Utc::now(),
        },
        FilterRule {
            id: 3, name: "Flag gaming sites".into(),
            category: ContentCategory::Gaming,
            domains: vec!["roblox.com".into(), "miniclip.com".into()],
            action: RuleAction::Flag, enabled: true, updated_at: Utc::now(),
        },
        FilterRule {
            id: 4, name: "Allow education resources".into(),
            category: ContentCategory::Education,
            domains: vec!["khanacademy.org".into(), "education.gov.au".into()],
            action: RuleAction::Allow, enabled: true, updated_at: Utc::now(),
        },
    ];

    cache.sync(defaults, chrono::Utc::now());
    tracing::info!(count = cache.len(), "Default rules seeded");
}
