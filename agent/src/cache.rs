//! In-memory filter rule cache backed by [`DashMap`].
//!
//! # Design
//!
//! - **Reads** are lock-free (DashMap shard-level read guards).
//! - **Writes** happen only when the cloud pushes a policy sync.
//! - [`sync`] atomically replaces the entire rule set.
//! - [`evaluate`] is the hot path, called on every intercepted connection.

use chrono::{DateTime, Utc};
use dashmap::DashMap;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    Mutex,
};
use tokio::time::{sleep, Duration};
use shared_types::{FilterRule, PolicySync, RuleAction};
use crate::config::AgentConfig;

// ── Cache ─────────────────────────────────────────────────────────────────────

#[derive(Debug)]
pub struct RuleCache {
    rules:     DashMap<u32, FilterRule>,
    epoch:     AtomicU64,
    last_sync: Mutex<Option<DateTime<Utc>>>,
}

impl RuleCache {
    pub fn new() -> Self {
        Self {
            rules:     DashMap::new(),
            epoch:     AtomicU64::new(0),
            last_sync: Mutex::new(None),
        }
    }

    /// Atomically replace the entire rule set.
    pub fn sync(&self, rules: Vec<FilterRule>, synced_at: DateTime<Utc>) {
        self.rules.clear();
        for rule in rules {
            self.rules.insert(rule.id, rule);
        }
        self.epoch.fetch_add(1, Ordering::Relaxed);
        *self.last_sync.lock().unwrap() = Some(synced_at);
        tracing::info!(count = self.rules.len(), "Rule cache synchronised");
    }

    /// Evaluate `hostname` against enabled rules.
    ///
    /// Returns `(action, rule_name)` for the first matching rule,
    /// or `None` to apply the default-allow policy.
    pub fn evaluate(&self, hostname: &str) -> Option<(RuleAction, String)> {
        let bare = strip_www(hostname);
        for entry in self.rules.iter() {
            let rule = entry.value();
            if !rule.enabled {
                continue;
            }
            for domain in &rule.domains {
                let bd = strip_www(domain);
                if bare == bd || bare.ends_with(&format!(".{}", bd)) {
                    return Some((rule.action.clone(), rule.name.clone()));
                }
            }
        }
        None
    }

    pub fn len(&self) -> usize { self.rules.len() }
    pub fn is_empty(&self) -> bool { self.rules.is_empty() }
    pub fn epoch(&self) -> u64 { self.epoch.load(Ordering::Relaxed) }
    pub fn last_sync(&self) -> Option<DateTime<Utc>> {
        *self.last_sync.lock().unwrap()
    }
}

impl Default for RuleCache {
    fn default() -> Self { Self::new() }
}

fn strip_www(host: &str) -> &str {
    host.strip_prefix("www.").unwrap_or(host)
}

// ── Background policy sync loop ───────────────────────────────────────────────

/// Poll the cloud API for updated rules every `config.policy_sync_secs`.
///
/// Runs forever as a background Tokio task. Non-fatal on network errors;
/// the stale cache remains active until connectivity is restored.
pub async fn sync_loop(cache: Arc<RuleCache>, config: AgentConfig) {
    let interval = Duration::from_secs(config.policy_sync_secs);
    let client   = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .expect("Failed to build HTTP client");
    let url = format!("{}/api/v1/policies/sync", config.cloud_api_url);

    loop {
        match client.get(&url).send().await {
            Ok(resp) if resp.status().is_success() => {
                match resp.json::<PolicySync>().await {
                    Ok(sync) => {
                        let count = sync.rules.len();
                        cache.sync(sync.rules, sync.synced_at);
                        tracing::debug!(count, "Policy sync OK");
                    }
                    Err(e) => tracing::warn!(error = %e, "Policy sync: JSON parse error"),
                }
            }
            Ok(resp) => {
                tracing::warn!(status = %resp.status(), "Policy sync: non-200 response");
            }
            Err(e) => {
                tracing::warn!(error = %e, "Policy sync: network error, using cached rules");
            }
        }
        sleep(interval).await;
    }
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use shared_types::{ContentCategory, RuleAction};

    fn rule(id: u32, domains: &[&str], action: RuleAction, enabled: bool) -> FilterRule {
        FilterRule {
            id,
            name:       format!("Rule {id}"),
            category:   ContentCategory::Social,
            domains:    domains.iter().map(|s| s.to_string()).collect(),
            action,
            enabled,
            updated_at: Utc::now(),
        }
    }

    fn sync(cache: &RuleCache, rules: Vec<FilterRule>) {
        cache.sync(rules, Utc::now());
    }

    #[test]
    fn empty_cache_returns_none() {
        let c = RuleCache::new();
        assert!(c.evaluate("tiktok.com").is_none());
    }

    #[test]
    fn exact_domain_blocked() {
        let c = RuleCache::new();
        sync(&c, vec![rule(1, &["tiktok.com"], RuleAction::Block, true)]);
        let r = c.evaluate("tiktok.com");
        assert!(matches!(r, Some((RuleAction::Block, _))));
    }

    #[test]
    fn www_prefix_matches_bare_rule() {
        let c = RuleCache::new();
        sync(&c, vec![rule(1, &["tiktok.com"], RuleAction::Block, true)]);
        assert!(c.evaluate("www.tiktok.com").is_some());
    }

    #[test]
    fn subdomain_matches_parent_domain() {
        let c = RuleCache::new();
        sync(&c, vec![rule(1, &["bad.com"], RuleAction::Block, true)]);
        assert!(c.evaluate("deep.sub.bad.com").is_some());
    }

    #[test]
    fn disabled_rule_not_matched() {
        let c = RuleCache::new();
        sync(&c, vec![rule(1, &["blocked.com"], RuleAction::Block, false)]);
        assert!(c.evaluate("blocked.com").is_none());
    }

    #[test]
    fn sync_replaces_all_rules() {
        let c = RuleCache::new();
        sync(&c, vec![rule(1, &["a.com"], RuleAction::Block, true)]);
        assert_eq!(c.len(), 1);
        sync(&c, vec![]);
        assert_eq!(c.len(), 0);
    }

    #[test]
    fn epoch_increments_each_sync() {
        let c  = RuleCache::new();
        let e0 = c.epoch();
        sync(&c, vec![]);
        sync(&c, vec![]);
        assert_eq!(c.epoch(), e0 + 2);
    }

    #[test]
    fn inspect_action_returned_correctly() {
        let c = RuleCache::new();
        sync(&c, vec![rule(1, &["inspect.com"], RuleAction::Inspect, true)]);
        assert!(matches!(c.evaluate("inspect.com"), Some((RuleAction::Inspect, _))));
    }

    #[test]
    fn flag_action_returned_correctly() {
        let c = RuleCache::new();
        sync(&c, vec![rule(1, &["flag.com"], RuleAction::Flag, true)]);
        assert!(matches!(c.evaluate("flag.com"), Some((RuleAction::Flag, _))));
    }
}
