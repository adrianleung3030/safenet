//! Agent configuration loaded from environment variables.

use anyhow::{Context, Result};

#[derive(Debug, Clone)]
pub struct AgentConfig {
    pub cloud_api_url:           String,
    pub classifier_url:          String,
    pub student_id:              String,
    pub control_port:            u16,
    pub policy_sync_secs:        u64,
    pub batch_size:              usize,
    pub flush_interval_secs:     u64,
    pub tls_inspection_enabled:  bool,
    pub ca_cert_pem:             Option<String>,
    pub ca_key_pem:              Option<String>,
}

impl AgentConfig {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            cloud_api_url: std::env::var("SAFENET_CLOUD_URL")
                .unwrap_or_else(|_| "http://localhost:8000".into()),
            classifier_url: std::env::var("SAFENET_CLASSIFIER_URL")
                .unwrap_or_else(|_| "http://localhost:8001".into()),
            student_id: std::env::var("SAFENET_STUDENT_ID")
                .unwrap_or_else(|_| "dev-student-001".into()),
            control_port: std::env::var("SAFENET_CONTROL_PORT")
                .unwrap_or_else(|_| "9090".into())
                .parse()
                .context("SAFENET_CONTROL_PORT must be a valid u16")?,
            policy_sync_secs: std::env::var("SAFENET_POLICY_SYNC_SECS")
                .unwrap_or_else(|_| "60".into())
                .parse()
                .context("SAFENET_POLICY_SYNC_SECS must be a number")?,
            batch_size: std::env::var("SAFENET_BATCH_SIZE")
                .unwrap_or_else(|_| "100".into())
                .parse()
                .context("SAFENET_BATCH_SIZE must be a number")?,
            flush_interval_secs: std::env::var("SAFENET_FLUSH_SECS")
                .unwrap_or_else(|_| "5".into())
                .parse()
                .context("SAFENET_FLUSH_SECS must be a number")?,
            tls_inspection_enabled: std::env::var("SAFENET_TLS_INSPECT")
                .map(|v| v == "true" || v == "1")
                .unwrap_or(false),
            ca_cert_pem: std::env::var("SAFENET_CA_CERT_PEM").ok(),
            ca_key_pem:  std::env::var("SAFENET_CA_KEY_PEM").ok(),
        })
    }
}
