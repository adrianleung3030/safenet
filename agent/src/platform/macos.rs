//! macOS Network Extension backend.
//!
//! # Architecture
//!
//! macOS provides the Network Extension framework for building content filters.
//! The key class is `NEFilterDataProvider`, a system extension that intercepts
//! network flows at the kernel level.
//!
//! # How it works
//!
//! 1. The agent ships as a **System Extension**, a privileged binary that runs
//!    outside the app sandbox, approved by the user via System Preferences.
//!
//! 2. The extension subclasses `NEFilterDataProvider` and implements:
//!    - `handleNewFlow(_:)`: called for every new TCP/UDP flow.
//!      Returns `.filterDataVerdict(passBytes:peekBytes:)` to request data.
//!    - `handleInboundData(from:readBytesStartOffset:readBytes:)`: called with
//!      each data chunk for inspection.
//!    - `handleOutboundData(from:readBytesStartOffset:readBytes:)`: same for outbound.
//!
//! 3. The `NEFilterDataProvider` runs in a separate process (`com.apple.networkextension`
//!    entitlement required). It communicates with the main agent process via IPC
//!    (XPC or a Unix domain socket).
//!
//! 4. For HTTPS, macOS provides the SNI hostname via `NEFilterFlow.hostname`.
//!    No TLS MITM is required for hostname-based blocking; macOS hands the
//!    hostname to the extension before the TLS handshake completes.
//!
//! 5. For content inspection (decrypted body), TLS MITM via a local CA is
//!    still required (same as Linux/Windows).
//!
//! # This implementation
//!
//! Provides the Rust-side IPC listener that receives flow decisions from the
//! Objective-C/Swift `NEFilterDataProvider` extension and applies the filter
//! engine's policy. The extension itself is written in Swift (standard practice).
//!
//! # Entitlements required
//!
//! ```xml
//! <key>com.apple.developer.network-extension.content-filter</key>
//! <true/>
//! <key>com.apple.security.system-extension</key>
//! <true/>
//! ```
//!
//! These require a paid Apple Developer account with the Network Extension
//! capability enabled.

use anyhow::Result;
use tokio::net::TcpListener;
use crate::{config::AgentConfig, filter::FilterEngine};

/// IPC message sent from the Swift NEFilterDataProvider to the Rust agent.
#[derive(Debug, serde::Deserialize)]
pub struct FlowMessage {
    /// Hostname from `NEFilterFlow.hostname` (SNI or HTTP Host).
    pub hostname:  String,
    /// Destination port.
    pub port:      u16,
    /// Whether this is a TLS flow.
    pub is_tls:    bool,
    /// Flow identifier for correlating allow/block responses.
    pub flow_id:   String,
}

/// Response sent back to the NEFilterDataProvider.
#[derive(Debug, serde::Serialize)]
pub struct FlowVerdict {
    pub flow_id: String,
    pub action:  String,  // "allow" | "block" | "inspect"
}

/// Start the macOS Network Extension IPC listener.
///
/// The Swift `NEFilterDataProvider` connects here via Unix domain socket (or
/// TCP on the loopback). For each flow it sends a [`FlowMessage`]; the agent
/// responds with a [`FlowVerdict`].
///
/// In production the Unix domain socket path is fixed in the app bundle's
/// Info.plist and shared between the extension and the main agent binary.
pub async fn network_extension_hook(engine: FilterEngine, _config: &AgentConfig) -> Result<()> {
    // For cross-platform CI, use TCP loopback. In production, use a Unix socket.
    let listener = TcpListener::bind("127.0.0.1:9191").await?;
    tracing::info!("macOS NEFilterDataProvider IPC listener on 127.0.0.1:9191");

    loop {
        match listener.accept().await {
            Ok((stream, _)) => {
                let engine = engine.clone();
                tokio::spawn(async move {
                    if let Err(e) = handle_ne_ipc(stream, engine).await {
                        tracing::debug!(error = %e, "NE IPC session error");
                    }
                });
            }
            Err(e) => tracing::warn!(error = %e, "NE IPC accept error"),
        }
    }
}

async fn handle_ne_ipc(
    mut stream: tokio::net::TcpStream,
    engine:     FilterEngine,
) -> Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    let (reader, mut writer) = stream.split();
    let mut lines = BufReader::new(reader).lines();

    while let Some(line) = lines.next_line().await? {
        let msg: FlowMessage = serde_json::from_str(&line)?;

        // Evaluate against the rule cache (no real stream here, just the verdict).
        let action = match engine.cache_ref().evaluate(&msg.hostname) {
            Some((shared_types::RuleAction::Block, _)) => "block",
            Some((shared_types::RuleAction::Inspect, _)) if msg.is_tls => "inspect",
            _ => "allow",
        };

        let verdict = FlowVerdict {
            flow_id: msg.flow_id,
            action:  action.to_string(),
        };

        let mut response = serde_json::to_string(&verdict)?;
        response.push('\n');
        writer.write_all(response.as_bytes()).await?;
    }
    Ok(())
}
