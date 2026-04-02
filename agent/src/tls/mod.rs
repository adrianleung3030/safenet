//! TLS MITM interceptor using rustls + rcgen 0.14.
//!
//! Per-connection flow:
//!   1. Generate a leaf cert for the hostname signed by our local CA.
//!   2. TLS handshake with the client (we appear as the target site).
//!   3. TLS handshake with the real upstream server.
//!   4. Relay decrypted plaintext between both sides.

use std::net::SocketAddr;
use std::sync::Arc;
use anyhow::{Context, Result};
use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType,
    IsCa, Issuer, KeyPair, KeyUsagePurpose,
};
use rustls::{ClientConfig, RootCertStore, ServerConfig};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName};
use tokio::net::TcpStream;
use tokio_rustls::{TlsAcceptor, TlsConnector};
use shared_types::ContentCategory;
use crate::config::AgentConfig;

pub struct InspectionResult {
    pub category:   Option<ContentCategory>,
    pub confidence: Option<f64>,
    pub alert:      bool,
}

struct LocalCa {
    params: CertificateParams,
    key:    KeyPair,
    der:    Vec<u8>,
}

pub struct TlsInterceptor {
    ca:            Arc<LocalCa>,
    client_config: Arc<ClientConfig>,
}

impl TlsInterceptor {
    pub fn new(config: &AgentConfig) -> Self {
        let ca = match (&config.ca_cert_pem, &config.ca_key_pem) {
            (Some(cert_pem), Some(key_pem)) => {
                load_ca(cert_pem, key_pem).expect("Failed to load CA from PEM")
            }
            _ => {
                tracing::warn!("No CA configured, using ephemeral in-memory CA (dev only)");
                generate_ca().expect("Failed to generate CA")
            }
        };

        let mut root_store = RootCertStore::empty();
        root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let client_config = ClientConfig::builder()
            .with_root_certificates(root_store)
            .with_no_client_auth();

        Self {
            ca: Arc::new(ca),
            client_config: Arc::new(client_config),
        }
    }

    pub async fn intercept(
        &self,
        client:   TcpStream,
        hostname: &str,
        dest:     SocketAddr,
    ) -> Result<InspectionResult> {
        let (leaf_cert_der, leaf_key_der) =
            make_leaf_cert(hostname, &self.ca).context("leaf cert")?;

        let server_cfg = ServerConfig::builder()
            .with_no_client_auth()
            .with_single_cert(
                vec![leaf_cert_der, CertificateDer::from(self.ca.der.clone())],
                leaf_key_der,
            )
            .context("ServerConfig")?;

        let client_tls = TlsAcceptor::from(Arc::new(server_cfg))
            .accept(client).await.context("client TLS handshake")?;

        let upstream_tcp = TcpStream::connect(dest).await
            .context("upstream TCP connect")?;

        let sn = ServerName::try_from(hostname.to_string())
            .map_err(|e| anyhow::anyhow!("bad server name: {e}"))?;

        let upstream_tls = TlsConnector::from(Arc::clone(&self.client_config))
            .connect(sn, upstream_tcp).await.context("upstream TLS handshake")?;

        let (mut cr, mut cw) = tokio::io::split(client_tls);
        let (mut ur, mut uw) = tokio::io::split(upstream_tls);
        tokio::select! {
            r = tokio::io::copy(&mut cr, &mut uw) => { r.ok(); }
            r = tokio::io::copy(&mut ur, &mut cw) => { r.ok(); }
        }

        Ok(InspectionResult { category: None, confidence: None, alert: false })
    }
}

fn generate_ca() -> Result<LocalCa> {
    let key = KeyPair::generate()?;
    let mut params = CertificateParams::default();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    params.distinguished_name = {
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, "SafeNet Local CA");
        dn.push(DnType::OrganizationName, "SafeNet");
        dn
    };
    let cert = params.self_signed(&key)?;
    let der  = cert.der().to_vec();
    Ok(LocalCa { params, key, der })
}

fn load_ca(cert_pem: &str, key_pem: &str) -> Result<LocalCa> {
    let key = KeyPair::from_pem(key_pem)?;
    let mut params = CertificateParams::default();
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    params.distinguished_name = {
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, "SafeNet Local CA");
        dn
    };
    let pem_bytes: Vec<_> = rustls_pemfile::certs(&mut cert_pem.as_bytes())
        .filter_map(|r| r.ok()).collect();
    let der = pem_bytes.into_iter().next()
        .map(|c| c.to_vec())
        .ok_or_else(|| anyhow::anyhow!("No cert in SAFENET_CA_CERT_PEM"))?;
    Ok(LocalCa { params, key, der })
}

fn make_leaf_cert(
    hostname: &str,
    ca: &LocalCa,
) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>)> {
    let leaf_key = KeyPair::generate()?;
    let mut params = CertificateParams::new(vec![hostname.to_string()])?;
    params.distinguished_name = {
        let mut dn = DistinguishedName::new();
        dn.push(DnType::CommonName, hostname);
        dn
    };
    let issuer   = Issuer::from_params(&ca.params, &ca.key);
    let cert     = params.signed_by(&leaf_key, &issuer)?;
    let cert_der = CertificateDer::from(cert.der().to_vec());
    let key_der  = PrivateKeyDer::try_from(leaf_key.serialize_der())
        .map_err(|e| anyhow::anyhow!("key: {e}"))?;
    Ok((cert_der, key_der))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_ca_ok() {
        let ca = generate_ca().unwrap();
        assert!(!ca.der.is_empty());
    }

    #[test]
    fn leaf_cert_for_hostname() {
        let ca = generate_ca().unwrap();
        let (cert, key) = make_leaf_cert("example.com", &ca).unwrap();
        assert!(!cert.is_empty());
        assert!(!key.secret_der().is_empty());
    }

    #[test]
    fn leaf_cert_for_subdomain() {
        let ca = generate_ca().unwrap();
        let (cert, _) = make_leaf_cert("www.tiktok.com", &ca).unwrap();
        assert!(!cert.is_empty());
    }
}
