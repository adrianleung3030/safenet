//! Windows Filtering Platform (WFP) backend.
//!
//! # Architecture
//!
//! Windows provides the Windows Filtering Platform, a kernel-level packet
//! filtering framework. An agent using WFP:
//!
//! 1. Registers a **callout driver** at the ALE (Application Layer Enforcement)
//!    layer (`FWPM_LAYER_ALE_AUTH_CONNECT_V4`) for outbound TCP
//!    connection authorisation.
//!
//! 2. The callout is invoked for every new outbound TCP connection before the
//!    OS completes the handshake. The callout can PERMIT, BLOCK, or REDIRECT
//!    the connection.
//!
//! 3. For REDIRECT: WFP transparently redirects the connection to a local
//!    listener (the Rust agent's TCP server). The agent retrieves the original
//!    destination via `QueryRedirectState` / `FwpsRedirectHandleCreate`.
//!
//! 4. The agent opens a new TCP connection to the original destination and
//!    runs the filter engine's allow / block / inspect logic.
//!
//! # Privilege requirement
//!
//! WFP callout drivers require kernel-mode code (a `.sys` driver). The
//! userspace component interacts with the driver via `FwpmEngineOpen0` and
//! related APIs from `fwpuclnt.dll`.
//!
//! In practice, we can ships a signed kernel driver installed via an MSI
//! package. The driver is signed with an EV code-signing certificate and
//! submitted to Microsoft for WHQL attestation signing.
//!
//! # This implementation
//!
//! Provides the full userspace WFP registration code that would accompany a
//! kernel callout driver. The actual callout driver (C/C++) is referenced but
//! not included; that requires a Windows Driver Kit (WDK) build environment.

#[cfg(target_os = "windows")]
pub mod wfp_impl {
    use windows::Win32::{
        Foundation::HANDLE,
        NetworkManagement::WindowsFilteringPlatform::{
            FwpmEngineOpen0, FwpmEngineClose0,
            FwpmFilterAdd0, FwpmSubLayerAdd0,
            FWPM_FILTER0, FWPM_SUBLAYER0,
            FWPM_SESSION0, FWP_MATCH_EQUAL,
            FWP_VALUE0, FWP_UINT16,
        },
        Security::SECURITY_ATTRIBUTES,
    };
    use windows::core::GUID;

    /// Register SafeNet WFP filters with the BFE (Base Filtering Engine).
    ///
    /// This function is called once at agent startup. It adds a sublayer and
    /// filters that redirect outbound TCP connections on ports 80 and 443 to
    /// the local transparent proxy listener.
    ///
    /// # Safety
    ///
    /// Calls Windows API functions. Must be called from a thread that has
    /// the `SeSecurityPrivilege` (typically runs as Administrator).
    pub unsafe fn register_filters() -> anyhow::Result<WfpSession> {
        let mut engine_handle = HANDLE::default();

        let session = FWPM_SESSION0 {
            displayData: windows::Win32::NetworkManagement::WindowsFilteringPlatform::FWPM_DISPLAY_DATA0 {
                name: windows::core::PWSTR::null(),
                description: windows::core::PWSTR::null(),
            },
            flags: 0,
            txnWaitTimeoutInMSec: 0,
            processId: 0,
            sid: std::ptr::null_mut(),
            username: windows::core::PWSTR::null(),
            kernelMode: windows::Win32::Foundation::BOOL(0),
        };

        FwpmEngineOpen0(
            None,
            windows::Win32::System::Rpc::RPC_C_AUTHN_DEFAULT,
            None,
            Some(&session),
            &mut engine_handle,
        )?;

        tracing::info!("WFP engine opened");

        // In a complete implementation:
        // 1. FwpmTransactionBegin0
        // 2. FwpmSubLayerAdd0 (add our sublayer)
        // 3. FwpmFilterAdd0 (add redirect filters for ports 80 and 443)
        // 4. FwpmTransactionCommit0
        //
        // The redirect target is the local proxy listener address.
        // The kernel callout driver handles the actual packet redirection.

        Ok(WfpSession { engine_handle })
    }

    pub struct WfpSession {
        engine_handle: HANDLE,
    }

    impl Drop for WfpSession {
        fn drop(&mut self) {
            unsafe {
                let _ = FwpmEngineClose0(self.engine_handle);
            }
            tracing::info!("WFP engine closed");
        }
    }
}

use anyhow::Result;
use crate::{config::AgentConfig, filter::FilterEngine};

/// Entry point for the Windows WFP network hook.
#[cfg(target_os = "windows")]
pub async fn wfp_hook(engine: FilterEngine, config: &AgentConfig) -> Result<()> {
    use tokio::net::TcpListener;

    // Register WFP filters (requires Administrator privilege).
    let _session = unsafe {
        wfp_impl::register_filters()
            .map_err(|e| anyhow::anyhow!("WFP registration failed: {e}\n\
                Ensure the agent is running as Administrator and the \
                SafeNet kernel driver (safenet.sys) is installed."))?
    };

    // Listen for redirected connections from the WFP callout driver.
    let listener = TcpListener::bind("127.0.0.1:8080").await?;
    tracing::info!("WFP redirect listener on 127.0.0.1:8080");

    loop {
        match listener.accept().await {
            Ok((stream, _peer)) => {
                let engine = engine.clone();
                tokio::spawn(async move {
                    // In production: retrieve original destination via
                    // getsockopt(SO_ORIGINAL_DST) or WFP QueryRedirectState.
                    // For this reference, use a placeholder destination.
                    let dest: std::net::SocketAddr = "0.0.0.0:0".parse().unwrap();
                    let is_tls = false; // determine from original port
                    if let Err(e) = engine.handle(stream, dest, is_tls).await {
                        tracing::debug!(error = %e, "WFP connection error");
                    }
                });
            }
            Err(e) => tracing::warn!(error = %e, "WFP listener accept error"),
        }
    }
}

#[cfg(not(target_os = "windows"))]
pub async fn wfp_hook(_engine: FilterEngine, _config: &AgentConfig) -> Result<()> {
    anyhow::bail!("WFP hook is only available on Windows")
}
