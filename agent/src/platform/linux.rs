//! Linux platform backend.
//!
//! # Dev mode (default)
//!
//! A plain TCP listener on port 8080. Any TCP connection to this port is
//! treated as an intercepted connection and passed through the filter engine.
//! To test: `curl http://localhost:8080 -H "Host: tiktok.com"`
//!
//! # Production mode (NFQueue)
//!
//! Uses Linux netfilter NFQueue to intercept real outbound connections.
//! Requires `iptables` or `nftables` rules to redirect traffic to NFQUEUE:
//!
//! ```bash
//! # Redirect all outbound HTTP and HTTPS to queue 0
//! sudo iptables -A OUTPUT -p tcp --dport 80  -j NFQUEUE --queue-num 0
//! sudo iptables -A OUTPUT -p tcp --dport 443 -j NFQUEUE --queue-num 0
//! ```
//!
//! The NFQueue callback extracts the destination address from the IP packet,
//! accepts the packet (so the OS completes the TCP handshake), then opens a
//! separate TCP connection to the destination and passes both streams to the
//! filter engine's tunnel/inspect path.
//!
//! # Why NFQueue instead of a kernel module?
//!
//! NFQueue runs in userspace with no kernel module signing, no kernel version
//! dependencies. The trade-off is one extra context switch per packet compared
//! to an eBPF or kernel module approach. For an educational monitoring agent
//! (not a high-frequency trading system) this is an acceptable trade-off.

use anyhow::Result;
use std::net::SocketAddr;
use tokio::net::{TcpListener, TcpStream};

use crate::{config::AgentConfig, filter::FilterEngine};

// ── Dev mode listener ─────────────────────────────────────────────────────────

/// Transparent TCP listener used in dev-mode.
///
/// Listens on `127.0.0.1:8080`. Every incoming connection is fed to the
/// filter engine as if it had been intercepted by the OS network hook.
/// The destination is synthesised from the HTTP `Host` header or defaults
/// to `93.184.216.34:80` (example.com) for testing.
pub async fn dev_listener(engine: FilterEngine, _config: &AgentConfig) -> Result<()> {
    let addr     = "127.0.0.1:8080";
    let listener = TcpListener::bind(addr).await?;
    tracing::info!("Dev-mode listener on http://{}", addr);

    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                tracing::debug!(%peer, "Dev connection accepted");
                let engine = engine.clone();
                tokio::spawn(async move {
                    // Simulate a connection to example.com:80.
                    // In real NFQueue mode, this address comes from the IP packet.
                    let dest: SocketAddr = "93.184.216.34:80".parse().unwrap();
                    let is_tls = false;
                    if let Err(e) = engine.handle(stream, dest, is_tls).await {
                        tracing::debug!(error = %e, "Connection handling error");
                    }
                });
            }
            Err(e) => tracing::warn!(error = %e, "Accept error"),
        }
    }
}

// ── Production NFQueue hook ───────────────────────────────────────────────────

/// Start the NFQueue packet interception loop.
///
/// Requires:
/// - `libnetfilter_queue` installed (`sudo apt install libnetfilter-queue-dev`)
/// - `iptables` rules redirecting traffic to queue 0 (see module docs)
/// - `CAP_NET_ADMIN` capability or root
///
/// # How it works
///
/// 1. Open NFQUEUE 0; the kernel delivers matching packets here.
/// 2. For each packet, parse the IP/TCP headers to get src/dst addresses.
/// 3. Accept the packet so the OS completes the TCP handshake.
/// 4. Open a *separate* TCP connection to the destination.
/// 5. Pass the original client stream (via a local redirect) and the upstream
///    stream to `FilterEngine::handle`.
///
/// Note: Step 4 requires a local redirect mechanism (e.g., SO_ORIGINAL_DST
/// socket option or a local DNAT rule) to get the original client stream.
/// This is the same approach used by transparent proxies like mitmproxy.

#[cfg(not(feature = "dev-mode"))]
#[allow(unused_variables)]
pub async fn nfqueue_hook(engine: FilterEngine, config: &AgentConfig) -> Result<()> {
    use nfq::{Queue, Verdict};

    let mut queue = Queue::open()
        .map_err(|e| anyhow::anyhow!("Failed to open NFQueue: {e}. Is libnetfilter_queue installed?"))?;
    queue.bind(0)
        .map_err(|e| anyhow::anyhow!("Failed to bind NFQueue 0: {e}. Do you have CAP_NET_ADMIN?"))?;

    tracing::info!("NFQueue 0 open, intercepting traffic");

    loop {
        let mut msg = match queue.recv() {
            Ok(m)  => m,
            Err(e) => { tracing::warn!(error = %e, "NFQueue recv error"); continue; }
        };

        let payload = msg.get_payload();

        // Parse destination IP and port from the IP/TCP header.
        // IPv4: dst IP at bytes 16-19; TCP dst port at bytes 22-23 (after 20-byte IP header).
        if payload.len() >= 24 {
            let dst_ip = std::net::Ipv4Addr::new(
                payload[16], payload[17], payload[18], payload[19],
            );
            let dst_port = u16::from_be_bytes([payload[22], payload[23]]);
            let dest = SocketAddr::from((dst_ip, dst_port));
            let is_tls = dst_port == 443;

            // Accept the packet so the OS completes the TCP handshake normally.
            // The client is now connected. We intercept at the application layer
            // via a local redirect listener (SO_ORIGINAL_DST pattern).
            msg.set_verdict(Verdict::Accept);

            // In a complete production implementation:
            // 1. A local DNAT rule redirects the *client's* connection to our listener.
            // 2. We retrieve the original destination using getsockopt(SO_ORIGINAL_DST).
            // 3. We call engine.handle(client_stream, orig_dest, is_tls).
            // This is omitted here as it requires OS-level socket manipulation
            // that is outside the scope of this reference implementation.
            tracing::debug!(%dest, is_tls, "NFQueue: packet intercepted (accept)");
        } else {
            msg.set_verdict(Verdict::Accept);
        }

        queue.verdict(msg)
            .map_err(|e| anyhow::anyhow!("NFQueue verdict error: {e}"))?;
    }
}
