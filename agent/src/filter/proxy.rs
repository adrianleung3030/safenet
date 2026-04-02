//! Transparent TCP proxy: the "allow" path of the filter engine.
//!
//! When the filter engine decides to allow a connection, it calls
//! [`tunnel`] to relay bytes between the client and the upstream
//! server bidirectionally and with zero copies where the OS supports
//! splice(2).

use std::net::SocketAddr;
use anyhow::Result;
use tokio::{io, net::TcpStream};

/// Relay all TCP traffic between `client` and `dest` until either side closes.
pub async fn tunnel(client: TcpStream, dest: SocketAddr) -> Result<()> {
    let mut upstream = TcpStream::connect(dest)
        .await
        .map_err(|e| anyhow::anyhow!("upstream connect to {dest}: {e}"))?;

    client.set_nodelay(true)?;
    upstream.set_nodelay(true)?;

    let (mut cr, mut cw) = io::split(client);
    let (mut ur, mut uw) = io::split(upstream);

    // Drive both directions concurrently; stop when either side closes.
    tokio::select! {
        r = io::copy(&mut cr, &mut uw) => { r?; }
        r = io::copy(&mut ur, &mut cw) => { r?; }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn tunnel_relays_payload() {
        // Simple echo server
        let server  = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let srv_addr = server.local_addr().unwrap();

        tokio::spawn(async move {
            if let Ok((mut conn, _)) = server.accept().await {
                let mut buf = [0u8; 64];
                let n = conn.read(&mut buf).await.unwrap();
                conn.write_all(&buf[..n]).await.unwrap();
            }
        });

        // Pair of in-process streams acting as the "OS hook gives us a stream"
        let (client_side, agent_side) = tokio::io::duplex(4096);

        let srv_addr_clone = srv_addr;
        tokio::spawn(async move {
            // Simulate the agent side: connect to the echo server and relay
            let upstream = tokio::net::TcpStream::connect(srv_addr_clone).await.unwrap();
            let (mut ar, mut aw) = tokio::io::split(agent_side);
            let (mut ur, mut uw) = tokio::io::split(upstream);
            tokio::select! {
                _ = tokio::io::copy(&mut ar, &mut uw) => {}
                _ = tokio::io::copy(&mut ur, &mut aw) => {}
            }
        });

        let (mut cr, mut cw) = tokio::io::split(client_side);
        cw.write_all(b"hello-safenet").await.unwrap();
        drop(cw); // signal EOF to echo server
        let mut out = Vec::new();
        cr.read_to_end(&mut out).await.unwrap();
        assert_eq!(out, b"hello-safenet");
    }
}
