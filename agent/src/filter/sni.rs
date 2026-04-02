//! TLS SNI (Server Name Indication) extraction.
//!
//! Parses a raw TLS ClientHello to extract the SNI hostname extension
//! without consuming bytes from the TCP stream (uses `peek()`).
//!
//! # TLS ClientHello structure
//!
//! ```text
//! TLS Record (5 bytes):
//!   content_type  = 0x16  (handshake)
//!   version       = 0x03 0x01
//!   length        = u16
//!
//! Handshake header (4 bytes):
//!   msg_type      = 0x01  (client_hello)
//!   length        = u24
//!
//! ClientHello body:
//!   client_version  (2)
//!   random          (32)
//!   session_id      (1 + n)
//!   cipher_suites   (2 + n)
//!   compression     (1 + n)
//!   extensions      (2 + list)
//!     SNI extension (type=0x0000):
//!       ext_type    (2) = 0x0000
//!       ext_len     (2)
//!       list_len    (2)
//!       name_type   (1) = 0x00
//!       name_len    (2)
//!       hostname    (name_len bytes, ASCII)
//! ```

use tokio::net::TcpStream;

/// Peek at the TCP stream and extract the TLS SNI hostname.
///
/// Returns `None` if the data is not a valid TLS ClientHello or contains no
/// SNI extension. Does not consume bytes from the stream.
pub async fn peek_sni(stream: &TcpStream) -> Option<String> {
    let mut buf = vec![0u8; 1024];
    let n = stream.peek(&mut buf).await.ok()?;
    parse_sni(&buf[..n])
}

/// Parse raw bytes and return the SNI hostname, if present.
pub fn parse_sni(data: &[u8]) -> Option<String> {
    if data.len() < 5 || data[0] != 0x16 { return None; }

    let record_len = u16::from_be_bytes([data[3], data[4]]) as usize;
    if data.len() < 5 + record_len { return None; }

    let hs = &data[5..];
    if hs.is_empty() || hs[0] != 0x01 { return None; }
    if hs.len() < 4 { return None; }

    let body = &hs[4..];
    if body.len() < 34 { return None; }

    let mut pos = 34usize; // skip version(2) + random(32)

    // session_id
    if pos >= body.len() { return None; }
    pos += 1 + body[pos] as usize;

    // cipher_suites
    if pos + 2 > body.len() { return None; }
    let cs_len = u16::from_be_bytes([body[pos], body[pos+1]]) as usize;
    pos += 2 + cs_len;

    // compression
    if pos >= body.len() { return None; }
    pos += 1 + body[pos] as usize;

    // extensions total length
    if pos + 2 > body.len() { return None; }
    let ext_total = u16::from_be_bytes([body[pos], body[pos+1]]) as usize;
    pos += 2;
    let ext_end = pos + ext_total;
    if ext_end > body.len() { return None; }

    while pos + 4 <= ext_end {
        let ext_type = u16::from_be_bytes([body[pos], body[pos+1]]);
        let ext_len  = u16::from_be_bytes([body[pos+2], body[pos+3]]) as usize;
        pos += 4;

        if ext_type == 0x0000 {
            // SNI extension: list_len(2) + name_type(1) + name_len(2) + name
            if pos + 5 > body.len() { return None; }
            let name_len = u16::from_be_bytes([body[pos+3], body[pos+4]]) as usize;
            pos += 5;
            if pos + name_len > body.len() { return None; }
            return String::from_utf8(body[pos..pos+name_len].to_vec()).ok();
        }
        pos += ext_len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build a minimal but valid TLS ClientHello containing the given SNI.
    fn make_client_hello(hostname: &str) -> Vec<u8> {
        let name  = hostname.as_bytes();
        let nl    = name.len() as u16;
        // SNI extension contents: list_len(2) + type(1) + name_len(2) + name
        let sni_inner_len = (2 + 1 + 2 + name.len()) as u16;

        let mut sni = Vec::new();
        sni.extend_from_slice(&0x0000u16.to_be_bytes()); // ext type
        sni.extend_from_slice(&sni_inner_len.to_be_bytes());
        sni.extend_from_slice(&(nl + 3).to_be_bytes()); // list len
        sni.push(0x00);                                  // host_name
        sni.extend_from_slice(&nl.to_be_bytes());
        sni.extend_from_slice(name);

        let mut body = Vec::new();
        body.extend_from_slice(&[0x03, 0x03]);          // version TLS 1.2
        body.extend_from_slice(&[0u8; 32]);             // random
        body.push(0x00);                                // session_id len = 0
        body.extend_from_slice(&2u16.to_be_bytes());    // cipher suites len
        body.extend_from_slice(&[0xC0, 0x2C]);          // cipher suite
        body.push(0x01); body.push(0x00);               // compression
        body.extend_from_slice(&(sni.len() as u16).to_be_bytes()); // ext total
        body.extend_from_slice(&sni);

        let blen = body.len() as u32;
        let mut hs = vec![0x01, (blen>>16) as u8, (blen>>8) as u8, blen as u8];
        hs.extend_from_slice(&body);

        let hlen = hs.len() as u16;
        let mut rec = vec![0x16, 0x03, 0x01];
        rec.extend_from_slice(&hlen.to_be_bytes());
        rec.extend_from_slice(&hs);
        rec
    }

    #[test] fn extracts_simple_hostname() {
        assert_eq!(parse_sni(&make_client_hello("example.com")),
                   Some("example.com".to_string()));
    }

    #[test] fn extracts_www_hostname() {
        assert_eq!(parse_sni(&make_client_hello("www.tiktok.com")),
                   Some("www.tiktok.com".to_string()));
    }

    #[test] fn extracts_long_hostname() {
        let h = "deep.subdomain.example.education.gov.au";
        assert_eq!(parse_sni(&make_client_hello(h)), Some(h.to_string()));
    }

    #[test] fn rejects_non_tls() {
        assert_eq!(parse_sni(b"GET / HTTP/1.1\r\n"), None);
    }

    #[test] fn rejects_short_data() {
        assert_eq!(parse_sni(&[0x16, 0x03]), None);
    }

    #[test] fn rejects_non_handshake_record() {
        let mut d = make_client_hello("x.com");
        d[0] = 0x14; // change to ChangeCipherSpec
        assert_eq!(parse_sni(&d), None);
    }
}
