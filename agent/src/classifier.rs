//! HTTP client for the Python FastAPI classifier service.
//!
//! The agent calls [`ClassifierClient::classify`] when a connection is in the
//! Inspect path. The call is fire-and-continue: if the classifier is slow or
//! unavailable the agent fails open (allows the connection) and logs a warning.

use shared_types::{ClassificationTarget, ClassifyRequest, ClassifyResponse};
use uuid::Uuid;

/// Async HTTP client wrapping the classifier REST API.
#[derive(Clone)]
pub struct ClassifierClient {
    client:  reqwest::Client,
    base_url: String,
}

impl ClassifierClient {
    pub fn new(base_url: &str) -> Self {
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(3))
            .build()
            .expect("Failed to build classifier HTTP client");
        Self { client, base_url: base_url.to_string() }
    }

    /// Classify a URL or content fragment.
    ///
    /// Returns `None` if the classifier is unreachable or returns an error;
    /// callers should treat `None` as "unknown, allow".
    pub async fn classify(
        &self,
        student_id: &str,
        target:     ClassificationTarget,
        content:    &str,
        hostname:   Option<&str>,
    ) -> Option<ClassifyResponse> {
        let request = ClassifyRequest {
            request_id: Uuid::new_v4().to_string(),
            student_id: student_id.to_string(),
            target,
            content:    content.to_string(),
            hostname:   hostname.map(|s| s.to_string()),
        };

        let url = format!("{}/api/v1/classify", self.base_url);
        match self.client.post(&url).json(&request).send().await {
            Ok(resp) if resp.status().is_success() => {
                match resp.json::<ClassifyResponse>().await {
                    Ok(r)  => Some(r),
                    Err(e) => {
                        tracing::warn!(error = %e, "Classifier: JSON parse error");
                        None
                    }
                }
            }
            Ok(resp) => {
                tracing::warn!(status = %resp.status(), "Classifier: non-200 response");
                None
            }
            Err(e) => {
                tracing::warn!(error = %e, "Classifier: unreachable");
                None
            }
        }
    }
}
